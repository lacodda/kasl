//! The day's own toasts: a break is due, the day is open, the report was not
//! sent, the week in one sentence.
//!
//! A part of the watcher looks once a minute ([`run`]) and says at most one
//! thing at a time, only to somebody who is there: the watcher sees no pause,
//! and today's workday has been opened by activity. What each nudge waits for
//! is one function here, so a rule can be read - and tested - on its own:
//!
//! - [`break_due`] - the stretch without a break has reached
//!   `notifications.break_after`, and again after as many more minutes;
//! - the day open - today's work, as the report counts it, has reached
//!   `productivity.workday_hours`;
//! - [`unsent_day`] - the last day worked went to no report channel, said at
//!   the start of the next one;
//! - [`week_due`] - Friday, 17:00.
//!
//! In the quiet hours none is said. A break and an open day are then not worth
//! saying later; the report and the week are, and come once the hours end.

use crate::db::imports;
use crate::db::nudges::Nudges;
use crate::db::report_deliveries::{ReportDeliveries, SI, UNKNOWN};
use crate::db::workdays::{Workday, Workdays};
use crate::libs::config::{Config, NotificationsConfig};
use crate::libs::formatter::format_span;
use crate::libs::plugin::events;
use crate::libs::plugin::manifest::Event;
use crate::libs::quiet_hours::{QuietHours, QuietProblem};
use crate::libs::report::DayWork;
use crate::libs::stretch;
use crate::libs::summary::week_bounds;
use crate::libs::toast::{self, Card};
use crate::libs::toast_action::ToastAction;
use crate::libs::week::Week;
use anyhow::Result;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Weekday};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{debug, warn};

/// How often the watcher looks. Nothing here is due to the second.
const TICK: std::time::Duration = std::time::Duration::from_secs(60);

/// How far back an unsent report is asked after: a week covers a weekend and
/// a short absence, and beyond it the report is somebody's decision.
const UNSENT_DAYS: i64 = 7;

/// When the week is summed up.
const WEEK_DAY: Weekday = Weekday::Fri;
const WEEK_HOUR: u32 = 17;

/// How long after that the week is still news, for somebody who was not there:
/// on a Friday off, Monday is the first moment to say it.
const WEEK_IS_NEWS: Duration = Duration::days(4);

/// The kinds of nudge given once about one thing, as the record files them.
const DAY_OPEN: &str = "day-open";
const REPORT: &str = "report";
const WEEK: &str = "week";

/// What the nudges are decided by and said to, between one look and the next.
pub struct Nudger {
    /// What the monitor sees: whether a pause is on.
    in_pause: Arc<AtomicBool>,
    /// The last look; a gap after it is the machine having slept.
    looked_at: Option<NaiveDateTime>,
    /// When it last woke from a sleep long enough to be a break.
    woke_at: Option<NaiveDateTime>,
    /// When the break was last suggested.
    break_said: Option<NaiveDateTime>,
    /// The day the question of an unsent report was settled on: asking it
    /// starts the plugins, so once a day is enough.
    report_settled: Option<NaiveDate>,
    /// The quiet hours already named in the log as unreadable.
    named: Vec<QuietProblem>,
}

impl Nudger {
    pub fn new(in_pause: Arc<AtomicBool>) -> Self {
        Self {
            in_pause,
            looked_at: None,
            woke_at: None,
            break_said: None,
            report_settled: None,
            named: Vec::new(),
        }
    }

    /// One look: says the first nudge that is due, and returns its kind.
    pub async fn look(&mut self, now: NaiveDateTime) -> Result<Option<&'static str>> {
        if let Some(before) = self.looked_at.replace(now)
            && slept(before, now)
        {
            self.woke_at = Some(now);
        }

        let config = Config::read()?;
        let wanted = config.notifications.clone().unwrap_or_default();
        let (quiet, problems) = QuietHours::read(&wanted.quiet_hours);
        self.name(problems);
        if quiet.cover(now) || self.in_pause.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let Some(today) = Workdays::new()?.fetch(now.date())? else {
            return Ok(None);
        };

        if wanted.report_unsent && self.nudge_report(&config, now.date()).await? {
            return Ok(Some(REPORT));
        }
        if wanted.week && nudge_week(now)? {
            return Ok(Some(WEEK));
        }
        if today.end.is_some() {
            return Ok(None);
        }
        if wanted.day_open && nudge_day_open(&config, &today, now).await? {
            return Ok(Some(DAY_OPEN));
        }
        if self.nudge_break(&wanted, &today, now)? {
            return Ok(Some("break"));
        }
        Ok(None)
    }

    async fn nudge_report(&mut self, config: &Config, today: NaiveDate) -> Result<bool> {
        if self.report_settled == Some(today) {
            return Ok(false);
        }
        let listens = config.si.is_some() || report_listeners().await;
        let unsent = if listens { unsent_day(today, config.si.is_some())? } else { None };
        let Some(day) = unsent else {
            self.report_settled = Some(today);
            return Ok(false);
        };
        let command = if Some(day) == today.pred_opt() {
            "kasl report --last --send".to_string()
        } else {
            format!("kasl report --date {day} --send")
        };
        say_once(
            REPORT,
            &day.to_string(),
            &format!("{}'s report was not sent", day.format("%A")),
            &format!("{} is recorded here and nowhere else. `{command}` sends it.", day.format("%B %-d")),
            &[],
        )
    }

    fn nudge_break(&mut self, wanted: &NotificationsConfig, today: &Workday, now: NaiveDateTime) -> Result<bool> {
        if wanted.break_after == 0 {
            return Ok(false);
        }
        let pauses = crate::db::pauses::Pauses::new()?.get_workday_pauses(today)?;
        let Some(stretch) = stretch::between_breaks(today, &pauses, now).pop() else {
            return Ok(false);
        };
        let since = self.woke_at.map_or(stretch.start, |woke| woke.max(stretch.start));
        if !break_due(since, self.break_said, now, Duration::minutes(wanted.break_after as i64)) {
            return Ok(false);
        }
        self.break_said = Some(now);
        Ok(toast::show(&Card {
            title: "Time for a break",
            body: &format!(
                "{} without one. Get up, stretch, look at something far away: {} minutes will do.",
                format_span(&(now - since)),
                stretch::BREAK_MINUTES
            ),
            url: "",
            about: "break",
            actions: &[],
            urgent: false,
        }))
    }

    /// Says in the log, once, which quiet hours do not read.
    fn name(&mut self, problems: Vec<QuietProblem>) {
        if problems != self.named {
            for problem in &problems {
                warn!("notifications.quiet_hours.{} is skipped: {}", problem.index, problem.reason);
            }
            self.named = problems;
        }
    }
}

/// Whether the machine was off between two looks long enough for a break.
fn slept(before: NaiveDateTime, now: NaiveDateTime) -> bool {
    now - before >= Duration::minutes(stretch::BREAK_MINUTES) + Duration::seconds(TICK.as_secs() as i64)
}

/// Whether a break is due, `every` so often.
///
/// `since` is when the stretch began and `said` when a break was last
/// suggested; a suggestion from before the stretch was about another one.
pub fn break_due(since: NaiveDateTime, said: Option<NaiveDateTime>, now: NaiveDateTime, every: Duration) -> bool {
    let counted_from = said.map_or(since, |said| said.max(since));
    now - counted_from >= every
}

/// The week to sum up at `now`: a day in it, or `None` when none is due.
///
/// Due from Friday 17:00, and still news for [`WEEK_IS_NEWS`] after it.
pub fn week_due(now: NaiveDateTime) -> Option<NaiveDate> {
    let days_since = now.weekday().days_since(WEEK_DAY);
    let mut due = (now.date() - Duration::days(i64::from(days_since))).and_hms_opt(WEEK_HOUR, 0, 0)?;
    if due > now {
        due -= Duration::days(7);
    }
    (now - due < WEEK_IS_NEWS).then_some(due.date())
}

/// The last day worked before `today`, when its report went to no channel.
///
/// Only the last one: a nudge is for the report that slipped, not a list of
/// debts. A day brought in by `kasl import` was another tool's to report. With
/// SiServer configured it is SiServer that has to have taken the day - a
/// plugin's copy in a chat is not the report; without it, any plugin will do.
fn unsent_day(today: NaiveDate, si: bool) -> Result<Option<NaiveDate>> {
    let mut workdays = Workdays::new()?;
    let Some(yesterday) = today.pred_opt() else { return Ok(None) };
    let Some(last) = workdays.fetch_range(today - Duration::days(UNSENT_DAYS), yesterday)?.pop() else {
        return Ok(None);
    };
    if imports::source_of(&workdays.conn, last.date)?.is_some() {
        return Ok(None);
    }
    let sent = went_out(&ReportDeliveries::new()?.channels(last.date)?, si);
    Ok((!sent).then_some(last.date))
}

/// Whether a day with these deliveries counts as reported.
fn went_out(channels: &[String], si: bool) -> bool {
    if si {
        channels.iter().any(|channel| channel == SI || channel == UNKNOWN)
    } else {
        !channels.is_empty()
    }
}

/// Whether a plugin takes reports. Finding out runs the plugins' manifests.
async fn report_listeners() -> bool {
    tokio::task::spawn_blocking(|| !events::listeners(Event::ReportReady).is_empty())
        .await
        .unwrap_or(false)
}

fn nudge_week(now: NaiveDateTime) -> Result<bool> {
    let Some(friday) = week_due(now) else { return Ok(false) };
    let (monday, sunday) = week_bounds(friday);
    if Nudges::new()?.given(WEEK, &monday.to_string())? {
        return Ok(false);
    }
    let week = Week::read_local(friday)?;
    if !week.has_work() {
        return Ok(false);
    }
    let (title, command) = if now.date() > sunday {
        ("Last week", "kasl week --last")
    } else {
        ("This week", "kasl week")
    };
    say_once(
        WEEK,
        &monday.to_string(),
        title,
        &format!("{}. `{command}` has the days.", week.sentence()),
        &[],
    )
}

async fn nudge_day_open(config: &Config, today: &Workday, now: NaiveDateTime) -> Result<bool> {
    let hours = config.productivity.clone().unwrap_or_default().workday_hours;
    let enough = Duration::seconds((hours * 3600.0) as i64);
    // The clock alone rules most of the day out, without reading its pauses.
    if now - today.start < enough || Nudges::new()?.given(DAY_OPEN, &today.date.to_string())? {
        return Ok(false);
    }
    let work = DayWork::of(today, &config.monitor.clone().unwrap_or_default())?.work;
    if work < enough {
        return Ok(false);
    }
    let sends = if config.si.is_some() || report_listeners().await {
        ", and `kasl report --send` ends it and sends it"
    } else {
        ""
    };
    say_once(
        DAY_OPEN,
        &today.date.to_string(),
        "The day is still open",
        &format!(
            "{} worked since {}. `kasl end` ends the day{sends}.",
            format_span(&work),
            today.start.format("%H:%M")
        ),
        &[ToastAction::EndDay],
    )
}

/// Says something once about one thing, and keeps that it was said.
///
/// Kept before it is shown, and whether or not it appears: a desktop that
/// refuses toasts refuses the next one too, and asking it once a minute would
/// only fill the log.
fn say_once(kind: &'static str, about: &str, title: &str, body: &str, actions: &[ToastAction]) -> Result<bool> {
    let mut given = Nudges::new()?;
    if given.given(kind, about)? {
        return Ok(false);
    }
    given.give(kind, about)?;
    Ok(toast::show(&Card {
        title,
        body,
        url: "",
        about,
        actions,
        urgent: false,
    }))
}

/// Looks once a minute, for as long as the watcher runs.
///
/// Nothing that goes wrong here ends it: a toast is not worth the day's record.
pub async fn run(in_pause: Arc<AtomicBool>) {
    let mut nudger = Nudger::new(in_pause);
    loop {
        match nudger.look(Local::now().naive_local()).await {
            Ok(Some(kind)) => debug!("Nudged: {}", kind),
            Ok(None) => {}
            Err(error) => warn!("Nudges: {:#}", error),
        }
        tokio::time::sleep(TICK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// December 2026: the 7th is a Monday, the 11th a Friday.
    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    #[test]
    fn a_break_is_due_after_so_long_and_again_after_as_long() {
        let every = Duration::minutes(120);
        assert!(!break_due(at(7, 9, 0), None, at(7, 10, 59), every));
        assert!(break_due(at(7, 9, 0), None, at(7, 11, 0), every));
        assert!(!break_due(at(7, 9, 0), Some(at(7, 11, 0)), at(7, 12, 59), every));
        assert!(break_due(at(7, 9, 0), Some(at(7, 11, 0)), at(7, 13, 0), every));
        // A break taken starts the count anew, whenever the last word was.
        assert!(!break_due(at(7, 11, 30), Some(at(7, 11, 0)), at(7, 13, 15), every));
        assert!(break_due(at(7, 11, 30), Some(at(7, 11, 0)), at(7, 13, 30), every));
    }

    #[test]
    fn a_gap_between_looks_is_the_machine_asleep() {
        assert!(!slept(at(7, 12, 0), at(7, 12, 1)));
        assert!(!slept(at(7, 12, 0), at(7, 12, 5)), "a slow minute is not a break");
        assert!(slept(at(7, 12, 0), at(7, 12, 6)));
    }

    #[test]
    fn the_week_is_due_from_friday_evening_to_tuesday() {
        let friday = at(11, 0, 0).date();
        assert_eq!(week_due(at(11, 16, 59)), None, "the week before is old news by now");
        assert_eq!(week_due(at(11, 17, 0)), Some(friday));
        assert_eq!(week_due(at(13, 23, 0)), Some(friday));
        assert_eq!(week_due(at(14, 9, 0)), Some(friday), "a Friday off is said on Monday");
        assert_eq!(week_due(at(15, 16, 59)), Some(friday));
        assert_eq!(week_due(at(15, 17, 0)), None);
        assert_eq!(week_due(at(16, 9, 0)), None);
    }

    #[test]
    fn a_plugins_copy_is_the_report_only_without_siserver() {
        let plugin = ["plugin:chat".to_string()];
        assert!(!went_out(&plugin, true));
        assert!(went_out(&plugin, false));
        assert!(went_out(&[SI.to_string()], true));
        assert!(went_out(&[UNKNOWN.to_string()], true), "a day from before the record is not asked after");
        assert!(!went_out(&[], false));
    }
}
