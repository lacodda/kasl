//! Reports on their way to SiServer, for when it cannot be reached.
//!
//! SiServer lives inside the company's network, and a laptop is often outside
//! it: `kasl report --send` from home with the VPN off used to fail, and the
//! report went when somebody remembered it, if they did. Now it waits
//! ([`ReportOutbox`]), the watcher tries again every few minutes, and says in
//! a toast that it went.
//!
//! Three rules keep that from doing harm with nobody looking:
//!
//! * **Only what somebody sent goes.** A report is here because `--send` was
//!   said of it. It goes as the day stands then, by the rules it was sent by:
//!   a day that has lost its tasks since is not sent.
//! * **A refusal ends the trying.** A password SiServer does not accept is
//!   tried once, not every five minutes: behind it is an account that locks.
//!   The same for a report it answers and will not take. Both wait for a
//!   person, and say so.
//! * **SiServer is asked something first.** Somebody else may answer at its
//!   address, the sign-in page of a hotel's network for one, and answers
//!   "fine" to everything ([`Si::check_sign_in`]).
//!
//! The decisions are in `docs/adr/0034-a-report-waits-for-siserver.md`.

use crate::api::SignIn;
use crate::api::si::{Posted, Si};
use crate::db::day_bounds;
use crate::db::report_deliveries::{ReportDeliveries, SI};
use crate::db::report_outbox::{Report, ReportOutbox, Waiting};
use crate::libs::calendar::Calendar;
use crate::libs::config::Config;
use crate::libs::daemon;
use crate::libs::formatter::format_duration;
use crate::libs::messages::Message;
use crate::libs::pulse::StatusLine;
use crate::libs::report::{DayReport, WorkInterval};
use crate::libs::report_due;
use crate::libs::task::{FormatTasks, Task};
use anyhow::Result;
use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime, Timelike};
use serde_json::json;
use std::time::{Duration, Instant};
use tracing::{info, warn};

/// How often the watcher looks.
const TICK: Duration = Duration::from_secs(60);

/// How long it leaves a SiServer it could not reach.
const RETRY: Duration = Duration::from_secs(5 * 60);

/// What came of trying one report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// SiServer took it.
    Went,
    /// It was not reached: why. The report goes on waiting.
    Waits(String),
    /// It waits for a person from now on: why.
    Held(String),
}

/// Why a day cannot be sent as it stands, or `None` when it can: it has no
/// tasks, or its productivity is under the configured minimum.
pub fn unready(day: &DayReport) -> Option<Message> {
    if day.tasks.is_empty() {
        return Some(Message::TasksNotFoundForDate(day.date.format("%B %-d, %Y").to_string()));
    }
    match (day.productivity, day.threshold) {
        (Some(current), Some(threshold)) if current < threshold => Some(Message::ProductivityTooLowToSend { current, threshold }),
        _ => None,
    }
}

/// Keeps that `channel` took the day's report.
///
/// The day has gone out by now, so a record that cannot be written is worth a
/// line in the log and not a failed command.
pub fn note_delivery(date: NaiveDate, channel: &str) {
    if let Err(error) = ReportDeliveries::new().and_then(|deliveries| deliveries.record(date, channel)) {
        warn!("{date} went to {channel}, and it could not be recorded: {error:#}");
    }
}

/// Whether the month's report goes with the report of `date`: it is the last
/// day of the month that is worked.
pub fn ends_month(date: NaiveDate) -> Result<bool> {
    let calendar = Calendar::read(&Config::read()?, date, date + Days::new(31))?;
    Ok(calendar.is_last_worked_of_month(date))
}

/// Tries each waiting report once, asking nobody anything, and keeps what came
/// of it. One that went is still on the record: the caller says so to somebody
/// and then files it.
///
/// `held` has the ones that wait for a person among them, for when a person
/// has just shown that SiServer takes reports again.
pub async fn carry(si: &mut Si, now: NaiveDateTime, held: bool) -> Result<Vec<(Report, Outcome)>> {
    let outbox = ReportOutbox::new()?;
    let mut outcomes = Vec::new();

    let mut days = Vec::new();
    for waiting in outbox.waiting()?.iter().filter(|waiting| held || !waiting.held) {
        let Report::Day(date) = waiting.report else { continue };
        match form(date, now)? {
            Form::Ready(tasks) => days.push((date, tasks)),
            Form::StillOpen => {}
            Form::Never(why) => outcomes.push((waiting.report, Outcome::Held(why))),
        }
    }
    for (report, outcome) in &outcomes {
        keep(&outbox, *report, outcome, now)?;
    }
    if days.is_empty() && months(&outbox, held)?.is_empty() {
        return Ok(outcomes);
    }

    let stopped = match si.check_sign_in().await {
        SignIn::Accepted(_) => None,
        SignIn::Unreachable(why) => Some(Outcome::Waits(why)),
        SignIn::NothingStored => Some(Outcome::Held("no password for SiServer is stored here".to_string())),
        SignIn::Refused => Some(Outcome::Held("SiServer refused the stored password".to_string())),
    };
    for (date, tasks) in days {
        let outcome = match &stopped {
            Some(stopped) => stopped.clone(),
            None => si.send_unattended(&tasks, &date).await?.into(),
        };
        keep(&outbox, Report::Day(date), &outcome, now)?;
        if outcome == Outcome::Went {
            note_delivery(date, SI);
            // The month goes after its last day, whenever that one goes.
            if ends_month(date)? {
                outbox.wait(Report::month_of(date), "its last day had not gone", now)?;
            }
        }
        outcomes.push((Report::Day(date), outcome));
    }
    for first in months(&outbox, held)? {
        let outcome = match &stopped {
            Some(stopped) => stopped.clone(),
            None => si.send_monthly_unattended(&first).await?.into(),
        };
        keep(&outbox, Report::Month(first), &outcome, now)?;
        outcomes.push((Report::Month(first), outcome));
    }
    Ok(outcomes)
}

/// The months to send: the waiting ones whose days have all gone.
fn months(outbox: &ReportOutbox, held: bool) -> Result<Vec<NaiveDate>> {
    let waiting = outbox.waiting()?;
    let has_days = |first: NaiveDate| {
        waiting
            .iter()
            .any(|other| matches!(other.report, Report::Day(date) if (date.year(), date.month()) == (first.year(), first.month())))
    };
    let months = waiting
        .iter()
        .filter(|waiting| held || !waiting.held)
        .filter_map(|waiting| match waiting.report {
            Report::Month(first) if !has_days(first) => Some(first),
            _ => None,
        });
    Ok(months.collect())
}

fn keep(outbox: &ReportOutbox, report: Report, outcome: &Outcome, now: NaiveDateTime) -> Result<()> {
    match outcome {
        Outcome::Went => outbox.went(report, now),
        Outcome::Waits(why) => outbox.wait(report, why, now),
        Outcome::Held(why) => outbox.hold(report, why, now),
    }
}

impl From<Posted> for Outcome {
    fn from(posted: Posted) -> Outcome {
        match posted {
            Posted::Taken => Outcome::Went,
            Posted::Unreached(why) => Outcome::Waits(why),
            Posted::Refused(status) => Outcome::Held(format!("SiServer answered {status}")),
        }
    }
}

enum Form {
    /// The `tasks` of the form, as `--send` would post them now.
    Ready(String),
    /// Somebody is at work again on the day that was sent.
    StillOpen,
    Never(String),
}

fn form(date: NaiveDate, now: NaiveDateTime) -> Result<Form> {
    let day = DayReport::read(date)?;
    let Some(workday) = &day.workday else {
        return Ok(Form::Never(Message::WorkdayNotFoundForDate(date.to_string()).to_string()));
    };
    if workday.end.is_none() && date == day_bounds::day_of(now)? {
        return Ok(Form::StillOpen);
    }
    Ok(match unready(&day) {
        Some(why) => Form::Never(why.to_string()),
        None => Form::Ready(tasks_field(&day)?),
    })
}

/// How the waiting reports stand, in sentences. Nothing when none waits.
pub fn lines(today: NaiveDate) -> Result<Vec<StatusLine>> {
    let waiting = ReportOutbox::new()?.waiting()?;
    let (held, trying): (Vec<_>, Vec<_>) = waiting.into_iter().partition(|waiting| waiting.held);
    let mut lines: Vec<StatusLine> = held.iter().map(|waiting| StatusLine::warning(line(waiting, today))).collect();
    if let Some(last) = trying.last() {
        lines.push(StatusLine::info(Message::ReportsOnTheirWay {
            reports: trying.iter().map(|waiting| waiting.report.name()).collect::<Vec<_>>().join("; "),
            why: last.why.clone(),
            watched: daemon::is_running(),
        }));
    }
    Ok(lines)
}

/// How one report stands.
pub fn line(waiting: &Waiting, today: NaiveDate) -> Message {
    if waiting.held {
        return Message::ReportHeld {
            report: waiting.report.name(),
            why: waiting.why.clone(),
            command: report_due::command_for(waiting.report, today),
            withdraw: report_due::withdrawing(waiting.report, today),
        };
    }
    Message::ReportsOnTheirWay {
        reports: waiting.report.name(),
        why: waiting.why.clone(),
        watched: daemon::is_running(),
    }
}

/// The watcher's side of it, one look at a time.
#[derive(Default)]
pub struct Courier {
    /// Nothing is tried before this: SiServer has just been out of reach.
    waits_until: Option<Instant>,
    last_failure: Option<String>,
}

impl Courier {
    /// One look: tries what waits, and returns what came of each.
    pub async fn look(&mut self, now: NaiveDateTime) -> Result<Vec<(Report, Outcome)>> {
        if self.waits_until.is_some_and(|until| Instant::now() < until) {
            return Ok(Vec::new());
        }
        self.waits_until = None;
        let Some(config) = Config::read()?.si else {
            return Ok(Vec::new());
        };
        let outcomes = carry(&mut Si::new(&config), now, false).await;
        let waits = |outcomes: &Vec<(Report, Outcome)>| outcomes.iter().any(|(_, outcome)| matches!(outcome, Outcome::Waits(_)));
        if outcomes.as_ref().map_or(true, waits) {
            self.waits_until = Some(Instant::now() + RETRY);
        }
        let outcomes = outcomes?;
        self.note(&outcomes);
        Ok(outcomes)
    }

    /// Writes down what came of it, a failure once for as long as it stays the same.
    fn note(&mut self, outcomes: &[(Report, Outcome)]) {
        let mut failure = None;
        for (report, outcome) in outcomes {
            match outcome {
                Outcome::Went => info!("The report of {} went to SiServer", report.name()),
                Outcome::Held(why) => warn!("The report of {} waits for somebody: {why}", report.name()),
                Outcome::Waits(why) => failure = Some(why.clone()),
            }
        }
        if failure != self.last_failure
            && let Some(why) = &failure
        {
            warn!("SiServer could not be reached for a report: {why}");
        }
        self.last_failure = failure;
    }
}

/// Carries reports for as long as the watcher runs.
pub async fn run() {
    let mut courier = Courier::default();
    loop {
        let now = Local::now().naive_local();
        if let Err(error) = courier.look(now.with_nanosecond(0).unwrap_or(now)).await {
            warn!("Reports to SiServer: {error:#}");
        }
        tokio::time::sleep(TICK).await;
    }
}

/// The form's `tasks` for a day: its intervals with its tasks laid over them.
pub fn tasks_field(day: &DayReport) -> Result<String> {
    Ok(serde_json::to_string(&payload(&day.tasks, &day.intervals))?)
}

/// The same as JSON: each interval with its share of the tasks.
pub fn payload(tasks: &[Task], intervals: &[WorkInterval]) -> serde_json::Value {
    let num_tasks = tasks.len();
    let num_intervals = intervals.len();

    // Handle edge case of no work intervals
    if num_intervals == 0 {
        return json!([]);
    }

    let mut report_items = Vec::new();

    // Distribute tasks across intervals based on relative quantities
    if num_tasks >= num_intervals {
        // More tasks than intervals: multiple tasks per interval
        let mut task_iter = tasks.iter();
        let base_tasks_per_interval = num_tasks / num_intervals;
        let mut extra_tasks = num_tasks % num_intervals;

        for (i, interval) in intervals.iter().enumerate() {
            // Calculate number of tasks for this interval
            let count = base_tasks_per_interval + if extra_tasks > 0 { 1 } else { 0 };
            extra_tasks = extra_tasks.saturating_sub(1);

            // Collect tasks for this interval
            let mut assigned_tasks: Vec<Task> = task_iter.by_ref().take(count).cloned().collect();

            report_items.push(json!({
                "from": interval.start.format("%H:%M").to_string(),
                "index": i + 1,
                "result": "",
                "task": assigned_tasks.format(),
                "time": "",
                "to": interval.end.format("%H:%M").to_string(),
                "total_ts": format_duration(&interval.duration)
            }));
        }
    } else {
        // More intervals than tasks: multiple intervals per task
        let mut interval_iter = intervals.iter();
        let base_intervals_per_task = num_intervals / num_tasks;
        let mut extra_intervals = num_intervals % num_tasks;

        for task in tasks.iter() {
            // Calculate number of intervals for this task
            let count = base_intervals_per_task + if extra_intervals > 0 { 1 } else { 0 };
            extra_intervals = extra_intervals.saturating_sub(1);

            // Create entries for each interval assigned to this task
            for _ in 0..count {
                if let Some(interval) = interval_iter.next() {
                    let index = report_items.len() + 1;
                    report_items.push(json!({
                        "from": interval.start.format("%H:%M").to_string(),
                        "index": index,
                        "result": "",
                        "task": vec![task.clone()].format(),
                        "time": "",
                        "to": interval.end.format("%H:%M").to_string(),
                        "total_ts": format_duration(&interval.duration)
                    }));
                }
            }
        }
    }

    json!(report_items)
}
