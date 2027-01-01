//! Ending the workday, and what is left to do about it.
//!
//! `kasl end` writes the end, says what the day came to, and goes through what
//! an evening leaves behind: the tasks still open, and a report that has not
//! been sent. On a terminal it asks about both, and how long a task that was
//! estimated took; anywhere else it names them, so a script or a scheduled
//! task runs through.
//!
//! Where this machine reports to a team server, the day goes there without
//! being asked about: that was agreed to when it was connected
//! ([`crate::libs::day_courier`]).
//!
//! The end is written first, before any question: whoever closes the terminal
//! on a question has still ended the day. The questions about tasks come
//! before the plugins are told, so what they are handed is the day as it was
//! left.
//!
//! `--date` closes a day that was forgotten, by the same rule as everywhere
//! ([`crate::libs::day_end`]): at the last activity seen on it.

use crate::commands::report::{self, Channels};
use crate::commands::task::finished_issue_key;
use crate::db::day_bounds;
use crate::db::report_outbox::{Report, ReportOutbox};
use crate::db::tasks::Tasks;
use crate::db::workdays::Workdays;
use crate::libs::day_courier;
use crate::libs::day_end::{self, Closed};
use crate::libs::formatter::{format_span, parse_date};
use crate::libs::messages::Message;
use crate::libs::plugin::events;
use crate::libs::prompt::is_interactive;
use crate::libs::report::DayReport;
use crate::libs::task::{Task, TaskFilter};
use crate::libs::week::Week;
use crate::libs::{effort, jira_bridge, pick, report_courier, report_due};
use crate::{msg_error_anyhow, msg_info, msg_print, msg_success, msg_warning};
use anyhow::{Result, bail};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use clap::Args;
use dialoguer::{Confirm, Input, theme::ColorfulTheme};
use std::cell::LazyCell;

/// Arguments for the end command.
#[derive(Debug, Args)]
pub struct EndArgs {
    /// The day to close, for one that was forgotten (YYYY-MM-DD or `yesterday`)
    ///
    /// Today ends now. An earlier day ends at the last activity seen on it,
    /// and one that was closed already keeps its end.
    #[arg(long, short, value_name = "DATE", default_value = "today")]
    date: String,

    /// Send the day's report as well, without asking about it
    #[arg(long)]
    send: bool,

    /// Ask nothing: name what is left open, as a run outside a terminal does
    #[arg(long)]
    no_ask: bool,
}

/// Executes the end command.
pub async fn cmd(args: EndArgs) -> Result<()> {
    let today = day_bounds::today()?;
    let date = parse_date(&args.date)?;
    // Finding the plugins starts each of them, which takes a second or two:
    // done beside the rest, it is not waited for before the day ends.
    let finding = std::thread::spawn(events::installed);
    let plugins = LazyCell::new(move || finding.join().unwrap_or_default());
    // Except by a send. As `report --send` has it, one with nowhere to go
    // must not close the day on its way to saying so.
    if args.send && Channels::among(&plugins)?.is_empty() {
        return Err(msg_error_anyhow!(Message::ReportHasNowhereToGo));
    }

    let before = Workdays::new()?.fetch(date)?.and_then(|workday| workday.end);
    let closed = close(date, today)?;
    say_ended(date, today, closed, before)?;

    let asks = !args.no_ask && is_interactive();
    settle_tasks(date, asks).await?;
    if asks {
        ask_time_spent(date)?;
    }
    if matches!(closed, Closed::Ended(_)) {
        day_end::tell_those(&plugins, date);
    }
    // After the questions, so the team gets the day as it was left.
    day_courier::after_an_end().await;

    let channels = Channels::among(&plugins)?;
    if args.send {
        return report::send_closed(date, channels).await;
    }
    offer_report(date, today, channels, asks).await
}

/// Ends a day for somebody who cannot be asked about it, and says so in a line.
///
/// What `kasl end --no-ask` does, without its words about what is left: the
/// plugins and the team server hear of it, and the report is not sent.
pub(crate) async fn close_unasked(date: NaiveDate) -> Result<String> {
    let today = day_bounds::today()?;
    let before = Workdays::new()?.fetch(date)?.and_then(|workday| workday.end);
    let closed = close(date, today)?;
    let day = DayReport::read(date)?;
    if matches!(closed, Closed::Ended(_)) {
        day_end::tell(date);
    }
    day_courier::after_an_end().await;
    let said = [
        ended_line(&day, today, closed).map(|line| line.to_string()),
        end_moved(before, closed).map(|line| line.to_string()),
        day.sentence().map(|sentence| format!("{sentence}.")),
    ];
    Ok(said.into_iter().flatten().collect::<Vec<_>>().join(" "))
}

/// Writes the end of `date`, or says why there is none to write.
///
/// A day that was never opened is a refusal, not a success: saying "ended"
/// over an empty database taught users to trust a stamp that is not there.
fn close(date: NaiveDate, today: NaiveDate) -> Result<Closed> {
    if date > today {
        bail!("{date} has not begun yet, so there is nothing to end");
    }
    match day_end::close(date)? {
        Closed::NeverStarted => Err(msg_error_anyhow!(Message::WorkdayNeverStarted(date.to_string()))),
        closed => Ok(closed),
    }
}

/// When the day ended, in a line.
fn ended_line(day: &DayReport, today: NaiveDate, closed: Closed) -> Option<Message> {
    let workday = day.workday.as_ref()?;
    let (Closed::Ended(end) | Closed::Kept(end)) = closed else {
        return None;
    };
    let span = format!("{} - {}", workday.start.format("%H:%M"), end.format("%H:%M"));
    let named = workday.date.format("%A, %B %-d").to_string();
    Some(match closed {
        Closed::Kept(_) => Message::DayWasEnded { day: named, span },
        _ if workday.date == today => Message::WorkdayEnded(span),
        _ => Message::DayEndedWhereSeen { day: named, span },
    })
}

/// Ending a day twice moves its end, which is worth saying once it shows.
fn end_moved(before: Option<NaiveDateTime>, closed: Closed) -> Option<Message> {
    match (before, closed) {
        (Some(before), Closed::Ended(end)) if end - before >= Duration::minutes(1) => Some(Message::WorkdayEndMoved(before.format("%H:%M").to_string())),
        _ => None,
    }
}

/// Says when the day ended and what it came to.
fn say_ended(date: NaiveDate, today: NaiveDate, closed: Closed, before: Option<NaiveDateTime>) -> Result<()> {
    let day = DayReport::read(date)?;
    let (Some(line), Some(sentence)) = (ended_line(&day, today, closed), day.sentence()) else {
        return Ok(());
    };
    if matches!(closed, Closed::Kept(_)) {
        msg_info!(line);
    } else {
        msg_success!(line);
    }
    if let Some(line) = end_moved(before, closed) {
        msg_info!(line);
    }
    msg_print!(format!("{sentence}."));

    if date == today {
        let week = Week::read_local(today)?;
        let norm = week.norm.sentence().map(|norm| format!(" {norm}.")).unwrap_or_default();
        msg_print!(format!("This week: {} worked.{norm}", format_span(&week.worked)));
    }
    Ok(())
}

/// Goes through the day's tasks that are not finished: asks which of them are,
/// or names them.
///
/// A question that cannot be asked, or is left unanswered, changes nothing:
/// the day has ended either way.
async fn settle_tasks(date: NaiveDate, asks: bool) -> Result<()> {
    let mut tasks = Tasks::new()?;
    let open = tasks.fetch(TaskFilter::LeftOpen(date))?;
    if open.is_empty() {
        return Ok(());
    }
    if !asks {
        msg_info!(Message::TasksLeftOpen);
        for task in &open {
            msg_print!(format!("  {}", pick::task_label(task)));
        }
        return Ok(());
    }

    let done = match pick::done_tasks(&open, &Message::PromptTasksDone.to_string()) {
        Ok(done) => done,
        Err(error) => {
            msg_warning!(Message::TasksLeftAsTheyAre(error.to_string()));
            return Ok(());
        }
    };
    for before in &done {
        let after = Task {
            completeness: Some(100),
            ..before.clone()
        };
        tasks.update(&after)?;
        msg_success!(Message::TaskUpdatedWithName(before.name.clone()));
        if let Some(key) = finished_issue_key(before, &after) {
            jira_bridge::offer_after_done(&key).await;
        }
    }
    Ok(())
}

/// Asks how long the day's planned tasks took, where nobody has said.
///
/// Only of a task with an estimate: a plan without the fact tells nothing, and
/// whoever does not estimate is asked nothing. Enter leaves it unsaid.
fn ask_time_spent(date: NaiveDate) -> Result<()> {
    let mut tasks = Tasks::new()?;
    for mut task in tasks.fetch(TaskFilter::Date(date))? {
        let (Some(estimate), None) = (task.estimate, task.spent) else {
            continue;
        };
        let question = Message::PromptTaskSpent {
            name: task.name.clone(),
            estimate: effort::said(estimate),
        };
        let answer = Input::<String>::with_theme(&ColorfulTheme::default())
            .with_prompt(question.to_string())
            .allow_empty(true)
            .validate_with(|said: &String| match said.trim() {
                "" => Ok(()),
                said => effort::spent(said).map(drop),
            })
            .interact_text();
        // Left unanswered, it changes nothing: the day has ended either way.
        let Ok(answer) = answer else { return Ok(()) };
        if let Ok(spent) = effort::spent(&answer) {
            task.spent = Some(spent);
            tasks.update(&task)?;
        }
    }
    Ok(())
}

/// Offers to send the report of a day that has none on record, where there is
/// somewhere to send it.
///
/// Leaving it is the default: Enter on a question about sending something out
/// should send nothing. `--send` is the answer for whoever always sends.
async fn offer_report(date: NaiveDate, today: NaiveDate, channels: Channels, asks: bool) -> Result<()> {
    if channels.is_empty() || !report_due::is_owed(date, channels.si())? {
        return Ok(());
    }
    // It was sent, and is on its way.
    if let Some(waiting) = ReportOutbox::new()?.find(Report::Day(date))? {
        msg_info!(report_courier::line(&waiting, today));
        return Ok(());
    }
    if let Some(reason) = report_courier::unready(&DayReport::read(date)?) {
        msg_warning!(reason);
        return Ok(());
    }
    if !asks {
        msg_info!(Message::ReportNotSentYet(report_due::command(date, today)));
        return Ok(());
    }
    let answer = Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt(Message::PromptSendReport(channels.names()).to_string())
        .default(false)
        .interact_opt()?;
    if answer == Some(true) {
        report::send_closed(date, channels).await?;
    }
    Ok(())
}
