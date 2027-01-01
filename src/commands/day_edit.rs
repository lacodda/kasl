//! `kasl day edit`: a recorded day put right, stretch by stretch.
//!
//! On a terminal the day is a list - when it began, every stretch of work and
//! time away, when it ended - and choosing a line asks what was wrong with it.
//! The list comes back after each answer with the new sum, until Esc.
//!
//! The day's own times can be said without a terminal, with `--start` and
//! `--end`; pauses are `kasl pauses add` and `kasl pauses remove` there.

use crate::db::report_deliveries::ReportDeliveries;
use crate::libs::by_hand::this_second;
use crate::libs::day_edit::{self, Corrected, Row, Timeline, Times, clock, said, stretch};
use crate::libs::formatter::{format_span, parse_date};
use crate::libs::messages::Message;
use crate::libs::pause::Pause;
use crate::libs::prompt::ensure_interactive;
use crate::libs::report::DayReport;
use crate::libs::{day_courier, day_delivery, day_end, report_due};
use crate::{msg_info, msg_print, msg_success};
use anyhow::{Result, bail};
use chrono::{Duration, NaiveDate, NaiveTime};
use clap::Args;
use dialoguer::{Input, Select, theme::ColorfulTheme};

/// What an upload queued by an edit is explained with.
const QUEUED_BECAUSE: &str = "the day was edited";

/// Arguments for the edit subcommand.
#[derive(Debug, Args)]
pub struct EditArgs {
    /// The day (YYYY-MM-DD, `today` or `yesterday`)
    #[arg(value_name = "DATE", default_value = "today")]
    date: String,

    /// When the day began
    ///
    /// Said here or with `--end`, it is the whole edit: nothing is asked.
    #[arg(long, value_name = "HH:MM", value_parser = clock)]
    start: Option<NaiveTime>,

    /// When the day ended
    #[arg(long, value_name = "HH:MM", value_parser = clock)]
    end: Option<NaiveTime>,
}

/// What the edits so far have to be followed by.
#[derive(Debug, Default)]
struct Edited {
    any: bool,
    /// The day has got the end it had none of.
    ended: bool,
}

/// Executes `kasl day edit`.
pub fn cmd(args: EditArgs) -> Result<()> {
    let date = parse_date(&args.date)?;
    if date > this_second().date() {
        bail!("{date} has not begun yet, so there is nothing to edit");
    }

    let mut edited = Edited::default();
    if args.start.is_some() || args.end.is_some() {
        times_said(date, &day_edit::set_times(date, args.start, args.end)?, &mut edited);
    } else {
        ensure_interactive(
            "what to change is asked on a terminal; outside one, --start and --end say the day's times, and `kasl pauses add` and `remove` do its pauses",
        )?;
        go_through(date, &mut edited)?;
    }
    follow(date, &edited)
}

/// One line of the list, and what choosing it asks about.
enum Line {
    Began,
    Stretch(Row),
    Ended,
    Done,
}

/// Shows the day and asks, until there is nothing more to say.
fn go_through(date: NaiveDate, edited: &mut Edited) -> Result<()> {
    let mut at = 0;
    loop {
        let Some(day) = Timeline::read(date)? else {
            if !record(date, edited)? {
                return Ok(());
            }
            continue;
        };
        let lines = lines(&day);
        let labels: Vec<String> = lines.iter().map(|line| label(line, &day)).collect();
        let heading = format!("{}: {} worked", date.format("%A, %B %-d"), format_span(&day.worked));
        let chosen = Select::with_theme(&ColorfulTheme::default())
            .with_prompt(heading)
            .items(&labels)
            .default(at.min(labels.len() - 1))
            .report(false)
            .interact_opt()?;
        let Some(chosen) = chosen else { return Ok(()) };
        at = chosen;
        match &lines[chosen] {
            Line::Began => began(&day, edited)?,
            Line::Stretch(row) => match row {
                Row::Work { .. } => was_away(&day, row, edited)?,
                Row::Away { pause, on } => was_otherwise(&day, row, pause, *on, edited)?,
            },
            Line::Ended => ended(&day, edited)?,
            Line::Done => return Ok(()),
        }
    }
}

fn lines(day: &Timeline) -> Vec<Line> {
    let mut lines = vec![Line::Began];
    lines.extend(day.rows.iter().cloned().map(Line::Stretch));
    if day.ended.is_some() || day.date != this_second().date() {
        lines.push(Line::Ended);
    }
    lines.push(Line::Done);
    lines
}

fn label(line: &Line, day: &Timeline) -> String {
    match line {
        Line::Began => format!("Began at {}", day.start.format("%H:%M")),
        Line::Stretch(row) => {
            let (what, inside) = match row {
                Row::Work { counted: true, .. } => ("work".to_string(), ""),
                Row::Work { .. } => ("work, too short to count".to_string(), ""),
                Row::Away { pause, on } => {
                    let why = match pause.because() {
                        because if because.is_empty() => "pause".to_string(),
                        because => because,
                    };
                    let on = if *on { ", still on" } else { "" };
                    // Time away that was work is inside the stretch above it.
                    (format!("{why}{on}"), if pause.work { "  " } else { "" })
                }
            };
            let length = row.end() - row.start();
            let span = if length < Duration::minutes(1) {
                "<1m".to_string()
            } else {
                format_span(&length)
            };
            format!("{inside}{} - {}  {span:>7}  {what}", row.start().format("%H:%M"), row.end().format("%H:%M"))
        }
        Line::Ended => match day.ended {
            Some(end) => format!("Ended at {}", end.format("%H:%M")),
            None => format!("Never ended; last seen at {}", day.until.format("%H:%M")),
        },
        Line::Done => "Done".to_string(),
    }
}

/// Offers to record a day nothing was recorded on; `false` when there is none.
fn record(date: NaiveDate, edited: &mut Edited) -> Result<bool> {
    msg_print!(Message::NothingRecordedOn(date.format("%A, %B %-d").to_string()));
    let (start, end) = if date == this_second().date() {
        let Some(start) = ask("When did it begin? HH:MM, or nothing", "", clock, |start| {
            day_edit::check_times(date, Some(*start), None)
        })?
        else {
            return Ok(false);
        };
        (start, None)
    } else {
        let Some(typed) = ask("When did you work? HH:MM-HH:MM, or nothing", "", stretch, |typed| {
            day_edit::check_times(date, Some(typed.from), Some(typed.to))
        })?
        else {
            return Ok(false);
        };
        (typed.from, Some(typed.to))
    };
    times_said(date, &day_edit::set_times(date, Some(start), end)?, edited);
    Ok(true)
}

fn began(day: &Timeline, edited: &mut Edited) -> Result<()> {
    let known = day.start.format("%H:%M").to_string();
    let typed = ask("When did the day begin?", &known, clock, |start| {
        day_edit::check_times(day.date, Some(*start), None)
    })?;
    if let Some(start) = typed {
        times_said(day.date, &day_edit::set_times(day.date, Some(start), None)?, edited);
    }
    Ok(())
}

fn ended(day: &Timeline, edited: &mut Edited) -> Result<()> {
    if day.date == this_second().date() {
        match choose("The day has ended", &["Change the time", "It goes on"])? {
            Some(0) => {}
            Some(_) => {
                day_edit::reopen(day.date)?;
                edited.any = true;
                msg_success!(Message::DayIsOpenAgain);
                return Ok(());
            }
            None => return Ok(()),
        }
    }
    let known = day.until.format("%H:%M").to_string();
    let typed = ask("When did the day end?", &known, clock, |end| day_edit::check_times(day.date, None, Some(*end)))?;
    if let Some(end) = typed {
        // A day that was never ended is, even at the minute it was last seen.
        let end = if day.ended.is_none() && end.format("%H:%M").to_string() == known {
            day.until.time()
        } else {
            end
        };
        times_said(day.date, &day_edit::set_times(day.date, None, Some(end))?, edited);
    }
    Ok(())
}

/// Part of a stretch of work was not.
fn was_away(day: &Timeline, row: &Row, edited: &mut Edited) -> Result<()> {
    let whole = format!("{}-{}", row.start().format("%H:%M"), row.end().format("%H:%M"));
    let prompt = format!("Away when? {whole} or a part of it, or nothing");
    let Some(typed) = ask(&prompt, "", stretch, |typed| day.place(row, *typed).map(drop))? else {
        return Ok(());
    };
    let (from, to) = day.place(row, typed).map_err(anyhow::Error::msg)?;
    let pause = day_edit::away(from, to, &ask_why("")?)?;
    changed(&Corrected { pause, worked: vec![] }, edited);
    Ok(())
}

/// Something about time away was not as the record has it.
fn was_otherwise(day: &Timeline, row: &Row, pause: &Pause, on: bool, edited: &mut Edited) -> Result<()> {
    const WHY: &str = "Say why";
    const WORK: &str = "It was work";
    const NOT_WORK: &str = "It was not work";
    const WHEN: &str = "Change the times";
    const NEVER: &str = "It never was: take it off";

    let mut actions = vec![WHY, if pause.work { NOT_WORK } else { WORK }];
    if !on {
        actions.push(WHEN);
        // What the watcher saw is not taken off, it is said to be work.
        if pause.protected {
            actions.push(NEVER);
        }
    }
    let Some(chosen) = choose(&said(pause), &actions)? else {
        return Ok(());
    };
    match actions[chosen] {
        WHY => {
            let known = pause.reason.clone().unwrap_or_default();
            let reason = ask_why(&known)?;
            if reason.trim() != known {
                changed(&day_edit::say_why(pause, on, &reason)?, edited);
            }
        }
        WHEN => {
            let known = format!("{}-{}", row.start().format("%H:%M"), row.end().format("%H:%M"));
            let Some(typed) = ask("When was it?", &known, stretch, |typed| day.place(row, *typed).map(drop))? else {
                return Ok(());
            };
            let (from, to) = day.place(row, typed).map_err(anyhow::Error::msg)?;
            if (from, to) != (row.start(), row.end()) {
                changed(&day_edit::move_to(pause, from, to)?, edited);
            }
        }
        NEVER => {
            day_edit::take_back(pause)?;
            edited.any = true;
            msg_success!(Message::ManualPauseRemoved(said(pause)));
        }
        _ => changed(&day_edit::count_as_work(pause, on, !pause.work)?, edited),
    }
    Ok(())
}

/// Asks for something with a form; nothing typed is no answer.
fn ask<T>(prompt: &str, known: &str, read: fn(&str) -> Result<T, String>, check: impl Fn(&T) -> Result<(), String>) -> Result<Option<T>> {
    let typed: String = Input::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .with_initial_text(known)
        .allow_empty(true)
        .report(false)
        .validate_with(|typed: &String| {
            if typed.trim().is_empty() {
                Ok(())
            } else {
                read(typed).and_then(|read| check(&read))
            }
        })
        .interact_text()?;
    if typed.trim().is_empty() {
        return Ok(None);
    }
    read(&typed).map(Some).map_err(anyhow::Error::msg)
}

fn ask_why(known: &str) -> Result<String> {
    Ok(Input::with_theme(&ColorfulTheme::default())
        .with_prompt("Why? A word or a few, or nothing")
        .with_initial_text(known)
        .allow_empty(true)
        .report(false)
        .interact_text()?)
}

fn choose(prompt: &str, actions: &[&str]) -> Result<Option<usize>> {
    Ok(Select::with_theme(&ColorfulTheme::default())
        .with_prompt(prompt)
        .items(actions)
        .default(0)
        .report(false)
        .interact_opt()?)
}

fn changed(corrected: &Corrected, edited: &mut Edited) {
    edited.any = true;
    msg_success!(Message::StretchNow(said(&corrected.pause)));
    for (from, to) in &corrected.worked {
        msg_info!(Message::StretchCountsAsWork {
            from: from.format("%H:%M").to_string(),
            to: to.format("%H:%M").to_string(),
        });
    }
}

fn times_said(date: NaiveDate, times: &Times, edited: &mut Edited) {
    let span = |start: chrono::NaiveDateTime, end: Option<chrono::NaiveDateTime>| {
        let start = start.format("%H:%M");
        end.map_or_else(|| format!("since {start}"), |end| format!("{start} - {}", end.format("%H:%M")))
    };
    let day = date.format("%A, %B %-d").to_string();
    let now = span(times.start, times.end);
    if !times.changed() {
        msg_info!(Message::DayTimesKept { day, span: now });
        return;
    }
    edited.any = true;
    edited.ended |= times.ended();
    let before = times.before.map(|(start, end)| span(start, end));
    msg_success!(Message::DayTimesNow { day, span: now, before });
}

/// Says what the day comes to, and lets everybody who was told of it before know.
fn follow(date: NaiveDate, edited: &Edited) -> Result<()> {
    if !edited.any {
        return Ok(());
    }
    if let Some(sentence) = DayReport::read(date)?.sentence() {
        msg_print!(format!("{sentence}."));
    }
    if edited.ended {
        day_end::tell(date);
    }
    for date in day_delivery::queue_changed_days(&[date], QUEUED_BECAUSE)? {
        msg_info!(day_courier::queued(&[date], date.to_string())?);
    }
    if !ReportDeliveries::new()?.channels(date)?.is_empty() {
        msg_info!(Message::ReportWentBefore(report_due::command(date, this_second().date())));
    }
    Ok(())
}
