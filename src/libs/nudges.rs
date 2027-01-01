//! The day's own toasts: a break is due, the day is open, the report was not
//! sent, a day did not reach the team server, the week in one sentence.
//!
//! And the one question it has: whether a long time away was a break.
//!
//! A part of the watcher looks once a minute ([`run`]) and says at most one
//! thing at a time, only to somebody who is there: the watcher sees no pause,
//! and today's workday has been opened by activity. What each nudge waits for
//! is one function here, so a rule can be read - and tested - on its own:
//!
//! - [`came_back`] - back within the last half an hour from
//!   `notifications.away_after` minutes away that nobody has named;
//! - [`break_due`] - the stretch without a break has reached
//!   `notifications.break_after`, and again after as many more minutes;
//! - the day open - today's work, as the report counts it, has reached
//!   `productivity.workday_hours`;
//! - [`unsent_day`] - the last day worked went to no report channel, said at
//!   the start of the next one;
//! - [`nudge_waiting`] - a report SiServer could not be reached for has gone
//!   by itself, or waits for a person, or has been tried for an hour;
//! - a day the team server would not take, and days it has not answered for
//!   in more than a day;
//! - [`week_due`] - Friday, 17:00.
//!
//! On a day taken off none is said, and in the quiet hours none. A break and an open day are then not worth
//! saying later; the report and the week are, and come once the hours end.

use crate::db::calendar::CalendarDays;
use crate::db::day_bounds;
use crate::db::nudges::Nudges;
use crate::db::pauses::Pauses;
use crate::db::report_outbox::{Report, ReportOutbox, Waiting};
use crate::db::server_days::ServerDays;
use crate::db::server_outbox::ServerOutbox;
use crate::db::workdays::{Workday, Workdays};
use crate::libs::by_hand;
use crate::libs::config::{Config, KaslServerConfig, NotificationsConfig};
use crate::libs::day_courier;
use crate::libs::formatter::format_span;
use crate::libs::pause::Pause;
use crate::libs::report::DayWork;
use crate::libs::report_due;
use crate::libs::stretch;
use crate::libs::summary::week_bounds;
use crate::libs::toast::{self, Card};
use crate::libs::toast_action::{Ask, ToastAction};
use crate::libs::week::Week;
use anyhow::Result;
use chrono::{Datelike, Duration, Local, NaiveDate, NaiveDateTime, Weekday};
use lacodda_toast::Stay;
use lacodda_toast::quiet::{QuietHours, QuietProblem};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::{debug, warn};

/// How often the watcher looks. Nothing here is due to the second.
const TICK: std::time::Duration = std::time::Duration::from_secs(60);

/// When the week is summed up.
const WEEK_DAY: Weekday = Weekday::Fri;
const WEEK_HOUR: u32 = 17;

/// How long after that the week is still news, for somebody who was not there:
/// on a Friday off, Monday is the first moment to say it.
const WEEK_IS_NEWS: Duration = Duration::days(4);

/// How long after coming back the time away is still fresh enough to ask about.
const BACK_IS_NEWS: Duration = Duration::minutes(30);

/// How long a day may be on its way to the team server before it is said: a
/// day, and then an hour of trying at this desk. A laptop opened on Monday has
/// owed Friday for two days, and a minute later it may not any more.
const OWED_IS_NEWS: Duration = Duration::days(1);
const OWED_TRIED_FOR: Duration = Duration::hours(1);

/// How long SiServer is tried at this desk before a waiting report is spoken
/// of: time enough to have switched the VPN on.
const REPORT_TRIED_FOR: Duration = Duration::minutes(30);

/// The kinds of nudge given once about one thing, as the record files them.
const AWAY: &str = "away";
const DAY_OPEN: &str = "day-open";
const REPORT: &str = "report";
const REPORT_WENT: &str = "report-went";
const REPORT_HELD: &str = "report-held";
const REPORT_WAITS: &str = "report-waits";
const OWED: &str = "server-owed";
const REFUSED: &str = "server-refused";
const WEEK: &str = "week";

/// What the nudges are decided by and said to, between one look and the next.
pub struct Nudger {
    /// Whether nobody is at the desk: a pause, or a meeting.
    away: Arc<AtomicBool>,
    /// The last look; a gap after it is the machine having slept.
    looked_at: Option<NaiveDateTime>,
    /// When it last woke from a sleep long enough to be a break.
    woke_at: Option<NaiveDateTime>,
    /// When the break was last suggested.
    break_said: Option<NaiveDateTime>,
    /// The day the question of an unsent report was settled on: asking it
    /// starts the plugins, so once a day is enough.
    report_settled: Option<NaiveDate>,
    /// Since when reports have been on their way to SiServer, seen from here.
    report_since: Option<NaiveDateTime>,
    /// Since when days have been on their way to the team server, seen from here.
    owed_since: Option<NaiveDateTime>,
    /// The quiet hours already named in the log as unreadable.
    named: Vec<QuietProblem>,
}

impl Nudger {
    pub fn new(away: Arc<AtomicBool>) -> Self {
        Self {
            away,
            looked_at: None,
            woke_at: None,
            break_said: None,
            report_settled: None,
            report_since: None,
            owed_since: None,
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
        if quiet.cover(now) || self.away.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let date = day_bounds::day_of(now)?;
        let Some(today) = Workdays::new()?.fetch(date)? else {
            return Ok(None);
        };

        // The day ended when it was taken off; what is left to say can wait.
        if CalendarDays::new()?.off(date)?.is_some() {
            return Ok(None);
        }

        // First, while whoever came back remembers where from.
        if today.end.is_none() && nudge_away(&wanted, &today, now)? {
            return Ok(Some(AWAY));
        }
        if wanted.report_unsent
            && let Some(kind) = self.nudge_waiting(now, date)?
        {
            return Ok(Some(kind));
        }
        if wanted.report_unsent && self.nudge_report(&config, date).await? {
            return Ok(Some(REPORT));
        }
        if wanted.report_unsent
            && let Some(server) = &config.kasl_server
            && let Some(kind) = self.nudge_server(server, now)?
        {
            return Ok(Some(kind));
        }
        if wanted.week && nudge_week(now, date)? {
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

    /// Says what became of a report that was sent with SiServer out of reach.
    ///
    /// That it went is the one worth the toast most: whoever sent it has had
    /// it on their mind since.
    fn nudge_waiting(&mut self, now: NaiveDateTime, today: NaiveDate) -> Result<Option<&'static str>> {
        let outbox = ReportOutbox::new()?;
        // All of them in one: after a week away there is one for each day.
        let mut given = Nudges::new()?;
        let about = |gone: &Waiting| format!("{} {}", gone.report.name(), gone.queued_at);
        let mut gone = Vec::new();
        for report in outbox.went_since(now - WEEK_IS_NEWS)? {
            if !given.given(REPORT_WENT, &about(&report))? {
                gone.push(report);
            }
        }
        if let Some((last, others)) = gone.split_last() {
            for other in others {
                given.give(REPORT_WENT, &about(other))?;
            }
            let at = last.sent_at.unwrap_or(now).format("%H:%M");
            let (title, body) = if others.is_empty() {
                (
                    format!("The report of {} has gone", last.report.name()),
                    format!("SiServer took it at {at}. Nothing is left to send by hand."),
                )
            } else {
                let names: Vec<String> = gone.iter().map(|gone| gone.report.name()).collect();
                (
                    format!("{} reports have gone", gone.len()),
                    format!("SiServer took them at {at}: {}.", names.join("; ")),
                )
            };
            return Ok(say_once(REPORT_WENT, &about(last), &title, &body, &[])?.then_some(REPORT_WENT));
        }

        let (held, trying): (Vec<_>, Vec<_>) = outbox.waiting()?.into_iter().partition(|waiting| waiting.held);
        for waiting in held {
            let said = say_once(
                REPORT_HELD,
                &format!("{} {} {}", waiting.report.name(), waiting.queued_at, waiting.why),
                &format!("The report of {} waits for you", waiting.report.name()),
                &format!(
                    "{}. `{}` sends it.",
                    waiting.why.trim_end_matches('.'),
                    report_due::command_for(waiting.report, today)
                ),
                &[],
            )?;
            if said {
                return Ok(Some(REPORT_HELD));
            }
        }

        let Some(longest) = trying.iter().min_by_key(|waiting| waiting.queued_at) else {
            self.report_since = None;
            return Ok(None);
        };
        if now - *self.report_since.get_or_insert(now) < REPORT_TRIED_FOR {
            return Ok(None);
        }
        let title = match trying.len() {
            1 => format!("The report of {} has not gone yet", longest.report.name()),
            n => format!("{n} reports have not gone yet"),
        };
        let said = say_once(
            REPORT_WAITS,
            &format!("{} {today}", longest.queued_at),
            &title,
            &format!(
                "SiServer cannot be reached: {}. It goes by itself once it can.",
                longest.why.trim_end_matches('.')
            ),
            &[],
        )?;
        Ok(said.then_some(REPORT_WAITS))
    }

    async fn nudge_report(&mut self, config: &Config, today: NaiveDate) -> Result<bool> {
        if self.report_settled == Some(today) {
            return Ok(false);
        }
        let listens = report_due::has_a_channel(config).await;
        let unsent = if listens { unsent_day(today, config.si.is_some())? } else { None };
        self.report_settled = Some(today);
        let Some(day) = unsent else {
            return Ok(false);
        };
        let command = report_due::command(day, today);
        say_once(
            REPORT,
            &day.to_string(),
            &format!("{}'s report was not sent", day.format("%A")),
            &format!("{} is recorded here and nowhere else. `{command}` sends it.", day.format("%B %-d")),
            &[],
        )
    }

    /// Says that a day did not get to the team server: one it would not take,
    /// or ones it has not answered for in a long time. They go without anybody
    /// watching, so nobody would find out otherwise.
    fn nudge_server(&mut self, server: &KaslServerConfig, now: NaiveDateTime) -> Result<Option<&'static str>> {
        for day in ServerDays::new()?.refused(&server.url)? {
            if now - day.answered_at > WEEK_IS_NEWS {
                continue;
            }
            let said = say_once(
                REFUSED,
                &format!("{} {}", day.date, day.content),
                &format!("{} did not reach the team server", day.date.format("%A, %B %-d")),
                &format!(
                    "It was refused: {}. The day goes again once that is put right here.",
                    day.refused.unwrap_or_default().trim_end_matches('.')
                ),
                &[],
            )?;
            if said {
                return Ok(Some(REFUSED));
            }
        }

        let mut owed = Vec::new();
        for day in ServerOutbox::new()?.pending()? {
            if day.asked && day_courier::takes(day.date)? {
                owed.push(day);
            }
        }
        let Some(longest) = owed.iter().min_by_key(|day| day.queued_at) else {
            self.owed_since = None;
            return Ok(None);
        };
        let since = *self.owed_since.get_or_insert(now);
        if now - longest.queued_at < OWED_IS_NEWS || now - since < OWED_TRIED_FOR {
            return Ok(None);
        }
        let title = match owed.len() {
            1 => format!("{} has not reached the team server", longest.date.format("%A, %B %-d")),
            n => format!("{n} days have not reached the team server"),
        };
        let said = say_once(
            OWED,
            &longest.queued_at.to_string(),
            &title,
            "Nothing is lost, and the watcher goes on trying. `kasl server status` says what is in the way.",
            &[],
        )?;
        Ok(said.then_some(OWED))
    }

    fn nudge_break(&mut self, wanted: &NotificationsConfig, today: &Workday, now: NaiveDateTime) -> Result<bool> {
        if wanted.break_after == 0 {
            return Ok(false);
        }
        let pauses = Pauses::new()?.get_workday_pauses(today)?;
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
            asks: Vec::new(),
            stay: Stay::Short,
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
/// Only the last one: a nudge is for the report that slipped, not a list of debts.
fn unsent_day(today: NaiveDate, si: bool) -> Result<Option<NaiveDate>> {
    let Some(last) = report_due::last_worked(today)? else {
        return Ok(None);
    };
    // Sent, and on its way: that has a toast of its own.
    if ReportOutbox::new()?.find(Report::Day(last.date))?.is_some() {
        return Ok(None);
    }
    Ok(report_due::is_owed(last.date, si)?.then_some(last.date))
}

fn nudge_week(now: NaiveDateTime, today: NaiveDate) -> Result<bool> {
    let Some(friday) = week_due(now) else { return Ok(false) };
    let (monday, sunday) = week_bounds(friday);
    if Nudges::new()?.given(WEEK, &monday.to_string())? {
        return Ok(false);
    }
    let week = Week::read_local(friday)?;
    if !week.has_work() {
        return Ok(false);
    }
    let (title, command) = if today > sunday {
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

/// Asks whether a long time away was a break or work.
///
/// Left alone, it stays the pause it is: the question is worth asking only
/// because a meeting looks like lunch from here.
fn nudge_away(wanted: &NotificationsConfig, today: &Workday, now: NaiveDateTime) -> Result<bool> {
    if wanted.away_after == 0 {
        return Ok(false);
    }
    let pauses = Pauses::new()?.get_workday_pauses(today)?;
    let Some((pause, end)) = came_back(&pauses, now, Duration::minutes(wanted.away_after as i64)) else {
        return Ok(false);
    };
    let about = pause.id.to_string();
    let mut given = Nudges::new()?;
    if given.given(AWAY, &about)? {
        return Ok(false);
    }
    let asks = by_hand::asks(i64::from(pause.id))?;
    if asks.is_empty() {
        return Ok(false);
    }
    given.give(AWAY, &about)?;
    Ok(toast::show(&Card {
        title: &format!("Away for {}", format_span(&(end - pause.start))),
        body: &format!(
            "{} - {}. Recorded as a break, unless you were working.",
            pause.start.format("%H:%M"),
            end.format("%H:%M")
        ),
        url: "",
        about: &about,
        asks,
        stay: Stay::Long,
    }))
}

/// The pause somebody has just come back from, and when, if it was `long`
/// enough and nobody has said what it was.
fn came_back(pauses: &[Pause], now: NaiveDateTime, long: Duration) -> Option<(&Pause, NaiveDateTime)> {
    let last = pauses.last().filter(|pause| !pause.protected)?;
    let end = last.end.filter(|end| *end <= now && now - *end < BACK_IS_NEWS)?;
    (end - last.start >= long).then_some((last, end))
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
    let sends = if report_due::has_a_channel(config).await {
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
        asks: Ask::each(actions, about),
        stay: Stay::Short,
    }))
}

/// Looks once a minute, for as long as the watcher runs.
///
/// Nothing that goes wrong here ends it: a toast is not worth the day's record.
pub async fn run(away: Arc<AtomicBool>) {
    let mut nudger = Nudger::new(away);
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
}
