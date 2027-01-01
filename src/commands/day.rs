//! One day: what kind of day it is, with `kasl day off` and `kasl day on`, and
//! what was recorded of it, with `kasl day edit` ([`crate::commands::day_edit`]).
//!
//! A vacation, an illness, a day off for moving house: days on which a
//! recorded hour would be a mistake and a missing one is none. The watcher
//! leaves such a day alone, the week and the month ask nothing of it, and a
//! team server hears why nobody is there.
//!
//! ## Usage
//!
//! ```bash
//! kasl day off                                       # today
//! kasl day off --sick
//! kasl day off 2026-08-03 --to 2026-08-14 --vacation
//! kasl day on 2026-08-14                             # back a day early
//! kasl day edit yesterday                            # what was recorded wrong
//! ```

use crate::commands::day_edit::{self, EditArgs};
use crate::db::calendar::CalendarDays;
use crate::db::day_bounds;
use crate::db::workdays::Workdays;
use crate::libs::calendar::{self, Calendar, Leave};
use crate::libs::config::Config;
use crate::libs::day_courier;
use crate::libs::day_delivery;
use crate::libs::day_end::{self, Closed};
use crate::libs::formatter::parse_date;
use crate::libs::messages::Message;
use crate::{msg_error_anyhow, msg_info, msg_success};
use anyhow::{Result, bail};
use chrono::{Days, NaiveDate};
use clap::{Args, Subcommand};

/// What an upload queued by these commands is explained with.
const QUEUED_BECAUSE: &str = "the kind of day changed";

/// The longest stretch one command takes off: a slip in the year is not a leave.
const LONGEST_LEAVE_DAYS: u64 = 366;

/// Arguments for the day command.
#[derive(Debug, Args)]
pub struct DayArgs {
    #[command(subcommand)]
    command: DayCommand,
}

#[derive(Debug, Subcommand)]
enum DayCommand {
    /// Take a day off, or a stretch of days
    ///
    /// Today, unless another date is given. With `--to`, every working day
    /// from the one to the other: weekends and holidays are free as they are.
    #[command(about = "Take a day off, or a stretch of days")]
    Off(OffArgs),

    /// Make days off working days again
    #[command(about = "Make days off working days again")]
    On(OnArgs),

    /// Put a recorded day right: its times, its pauses, their reasons
    ///
    /// Shows the day stretch by stretch and asks about the one you choose.
    /// With `--start` or `--end` nothing is asked.
    #[command(about = "Put a recorded day right: its times, its pauses, their reasons")]
    Edit(EditArgs),
}

#[derive(Debug, Args)]
struct OffArgs {
    #[command(flatten)]
    days: Stretch,

    /// It is a vacation
    #[arg(long, conflicts_with = "sick")]
    vacation: bool,

    /// It is an illness
    #[arg(long)]
    sick: bool,

    /// A word about it, for yourself: it stays on this machine
    #[arg(long, value_name = "TEXT")]
    note: Option<String>,
}

#[derive(Debug, Args)]
struct OnArgs {
    #[command(flatten)]
    days: Stretch,
}

/// The days a command is about.
#[derive(Debug, Args)]
struct Stretch {
    /// The day, or the first of them (YYYY-MM-DD, `today`, `tomorrow` or `yesterday`)
    #[arg(value_name = "DATE", default_value = "today")]
    from: String,

    /// The last of them
    #[arg(long, value_name = "DATE")]
    to: Option<String>,
}

impl Stretch {
    fn read(&self) -> Result<(NaiveDate, NaiveDate)> {
        let from = parse_date(&self.from)?;
        let to = self.to.as_deref().map(parse_date).transpose()?.unwrap_or(from);
        if to < from {
            bail!("--to {to} is before {from}");
        }
        if to > from + Days::new(LONGEST_LEAVE_DAYS) {
            bail!("{from} to {to} is more than a year; is the year right?");
        }
        Ok((from, to))
    }
}

/// Executes the day command.
pub fn cmd(args: DayArgs) -> Result<()> {
    match args.command {
        DayCommand::Off(args) => off(args),
        DayCommand::On(args) => on(args),
        DayCommand::Edit(args) => day_edit::cmd(args),
    }
}

fn off(args: OffArgs) -> Result<()> {
    let (from, to) = args.days.read()?;
    let leave = match (args.vacation, args.sick) {
        (true, _) => Leave::Vacation,
        (_, true) => Leave::Sick,
        _ => Leave::DayOff,
    };
    // One day named is that day, a Saturday too: somebody has a reason.
    let dates = if args.days.to.is_none() {
        vec![from]
    } else {
        let calendar = Calendar::read(&Config::read()?, from, to)?;
        calendar::dates(from, to).filter(|date| calendar.is_worked(*date)).collect()
    };
    if dates.is_empty() {
        return Err(msg_error_anyhow!(Message::NothingToTakeOff { from, to }));
    }

    let note = args.note.as_deref().map(str::trim).filter(|note| !note.is_empty());
    CalendarDays::new()?.take_off(&dates, leave, note)?;
    msg_success!(Message::DaysTakenOff {
        days: spoken(&dates),
        leave: leave.words(),
    });

    // Somebody who falls ill at noon has worked until noon.
    let today = day_bounds::today()?;
    if dates.contains(&today)
        && let Closed::Ended(end) = day_end::close_open(today)?
    {
        msg_info!(Message::DayOffEndsTheDay(end.format("%H:%M").to_string()));
        day_end::tell(today);
    }
    queue(&dates)
}

fn on(args: OnArgs) -> Result<()> {
    let (from, to) = args.days.read()?;
    let told = Config::read()?.kasl_server.is_some();
    let dates = CalendarDays::new()?.take_back(from, to, told)?;
    if dates.is_empty() {
        msg_info!(Message::NoDaysOff { from, to });
        return Ok(());
    }
    msg_success!(Message::DaysTakenBack {
        days: spoken(&dates),
        one: dates.len() == 1,
    });

    // Taking today off ended its workday; back at work, it goes on.
    let today = day_bounds::today()?;
    if dates.contains(&today) {
        let mut workdays = Workdays::new()?;
        if workdays.fetch(today)?.is_some_and(|workday| workday.end.is_some()) {
            workdays.update_end(today, None)?;
            msg_info!(Message::DayIsOpenAgain);
        }
    }
    queue(&dates)
}

/// Has the team server told, when there is one.
fn queue(dates: &[NaiveDate]) -> Result<()> {
    let queued = day_delivery::queue_changed_days(dates, QUEUED_BECAUSE)?;
    if !queued.is_empty() {
        msg_info!(day_courier::queued(&queued, spoken(&queued))?);
    }
    Ok(())
}

/// `August 3`, or `August 3 - August 14 (10 days)`.
fn spoken(dates: &[NaiveDate]) -> String {
    let day = |date: &NaiveDate| date.format("%B %-d").to_string();
    match dates {
        [] => String::new(),
        [one] => day(one),
        [first, .., last] => format!("{} - {} ({} days)", day(first), day(last), dates.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stretch(from: &str, to: Option<&str>) -> Result<(NaiveDate, NaiveDate)> {
        Stretch {
            from: from.to_string(),
            to: to.map(str::to_string),
        }
        .read()
    }

    #[test]
    fn a_stretch_runs_forward_and_not_for_ever() {
        let (from, to) = stretch("2026-08-03", None).unwrap();
        assert_eq!(from, to);
        assert!(stretch("2026-08-03", Some("2026-08-14")).is_ok());
        assert!(stretch("2026-08-03", Some("2026-08-02")).unwrap_err().to_string().contains("is before"));
        assert!(stretch("2026-08-03", Some("2028-08-14")).unwrap_err().to_string().contains("more than a year"));
    }

    #[test]
    fn days_are_spoken_of_by_their_ends() {
        let day = |text: &str| -> NaiveDate { text.parse().unwrap() };
        assert_eq!(spoken(&[day("2026-08-03")]), "August 3");
        assert_eq!(
            spoken(&[day("2026-08-03"), day("2026-08-04"), day("2026-08-07")]),
            "August 3 - August 7 (3 days)"
        );
    }
}
