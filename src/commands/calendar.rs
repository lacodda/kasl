//! The year's holidays, moved days and days off: `kasl calendar`.
//!
//! kasl knows weekdays and nothing else: the year's holidays come from a file,
//! an iCalendar feed saved to disk or a production calendar. With them the
//! week and the month have a norm that is right in May.
//!
//! ## Usage
//!
//! ```bash
//! kasl calendar                          # this year
//! kasl calendar 2027 --json
//! kasl calendar import holidays.ics
//! kasl calendar set 2026-12-24 short --note "Christmas Eve"
//! kasl calendar unset 2026-12-24
//! ```

use crate::db::calendar::{CalendarDays, first_of, last_of};
use crate::libs::calendar::{self, Calendar, Exception, Unlike};
use crate::libs::config::Config;
use crate::libs::formatter::parse_date;
use crate::libs::json;
use crate::libs::messages::Message;
use crate::libs::output::{self, Format};
use crate::libs::view::View;
use crate::{msg_info, msg_print, msg_success, msg_warning};
use anyhow::{Context, Result, bail};
use chrono::{Datelike, Duration, Local, NaiveDate};
use clap::{Args, Subcommand, ValueEnum};
use std::path::PathBuf;

/// How many events a reader could not follow are named one by one.
const NAMED_SKIPPED: usize = 3;

/// Arguments for the calendar command.
#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct CalendarArgs {
    #[command(subcommand)]
    command: Option<CalendarCommand>,

    /// The year to show; this one when not given
    #[arg(value_name = "YEAR", value_parser = clap::value_parser!(i32).range(1970..=9999))]
    year: Option<i32>,

    #[command(flatten)]
    format: Format,
}

#[derive(Debug, Subcommand)]
enum CalendarCommand {
    /// Read the holidays out of a file
    ///
    /// An iCalendar file (`.ics`), a production calendar in JSON, or a
    /// kasl-server's calendar. Each year the file covers is replaced whole.
    #[command(about = "Read the year's holidays out of a file")]
    Import {
        /// The file
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },

    /// Say what one date is
    #[command(about = "Say what one date is")]
    Set {
        /// The date (YYYY-MM-DD)
        #[arg(value_name = "DATE")]
        date: String,

        /// What it is
        #[arg(value_name = "KIND")]
        kind: Kind,

        /// The holiday's name
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },

    /// Make a date what its weekday says again
    #[command(about = "Make a date what its weekday says again")]
    Unset {
        /// The date (YYYY-MM-DD)
        #[arg(value_name = "DATE")]
        date: String,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Kind {
    /// Nobody works
    Holiday,
    /// An hour less than a full day
    Short,
    /// A weekend day that is worked
    Working,
}

/// Executes the calendar command.
pub fn cmd(args: CalendarArgs) -> Result<()> {
    match args.command {
        Some(CalendarCommand::Import { file }) => import(&file),
        Some(CalendarCommand::Set { date, kind, note }) => set(&date, kind, note),
        Some(CalendarCommand::Unset { date }) => {
            let date = parse_date(&date)?;
            if CalendarDays::new()?.unset(date)? {
                msg_success!(Message::CalendarDayUnset(date.to_string()));
            } else {
                msg_info!(Message::CalendarDayNotSet(date.to_string()));
            }
            Ok(())
        }
        None => show(args.year.unwrap_or_else(|| Local::now().year()), args.format.json),
    }
}

fn import(file: &PathBuf) -> Result<()> {
    let text = std::fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))?;
    let parsed = calendar::parse(&text).with_context(|| format!("cannot use {}", file.display()))?;
    if !parsed.skipped.is_empty() {
        let named = parsed.skipped.iter().take(NAMED_SKIPPED).cloned().collect::<Vec<_>>().join(", ");
        msg_warning!(Message::CalendarEventsSkipped {
            count: parsed.skipped.len(),
            named,
        });
    }
    if parsed.days.is_empty() {
        bail!("{} has no holidays on a working day", file.display());
    }
    let years = CalendarDays::new()?.replace_years(&parsed.days)?;
    msg_success!(Message::CalendarImported {
        years: match years.as_slice() {
            [first, .., last] => format!("{first} - {last}"),
            years => years.iter().map(ToString::to_string).collect(),
        },
        found: found(&parsed.days),
    });
    Ok(())
}

/// `11 holidays on working days, 3 short days`: what there is none of is not said.
fn found(days: &[Unlike]) -> String {
    [
        (Exception::Holiday, "holiday on a working day", "holidays on working days"),
        (Exception::ShortDay, "short day", "short days"),
        (Exception::WorkingWeekend, "weekend day worked", "weekend days worked"),
    ]
    .into_iter()
    .filter_map(|(kind, one, many)| match days.iter().filter(|day| day.kind == kind).count() {
        0 => None,
        1 => Some(format!("1 {one}")),
        count => Some(format!("{count} {many}")),
    })
    .collect::<Vec<_>>()
    .join(", ")
}

fn set(date: &str, kind: Kind, note: Option<String>) -> Result<()> {
    let day = Unlike {
        date: parse_date(date)?,
        kind: match kind {
            Kind::Holiday => Exception::Holiday,
            Kind::Short => Exception::ShortDay,
            Kind::Working => Exception::WorkingWeekend,
        },
        note: note.map(|note| note.trim().to_string()).filter(|note| !note.is_empty()),
    };
    CalendarDays::new()?.set(&day)?;
    msg_success!(Message::CalendarDaySet {
        date: day.date.to_string(),
        kind: day.kind.words(),
    });
    Ok(())
}

/// A year: what is unlike its weekday, who is off when, and what is left.
pub struct Year {
    pub year: i32,
    pub calendar: Calendar,
    /// The days that ask for work, and the hours of them all.
    pub working_days: usize,
    pub norm: Duration,
}

impl Year {
    pub fn read(year: i32) -> Result<Year> {
        let config = Config::read()?;
        let (from, to) = (first_of(year), last_of(year));
        let calendar = Calendar::read(&config, from, to)?;
        let full = Duration::seconds((config.productivity.unwrap_or_default().workday_hours * 3600.0) as i64);
        let asked: Vec<Duration> = calendar::dates(from, to)
            .map(|date| calendar.norm(date, full))
            .filter(|asked| !asked.is_zero())
            .collect();
        Ok(Year {
            year,
            calendar,
            working_days: asked.len(),
            norm: asked.into_iter().sum(),
        })
    }

    /// The year as `kasl calendar --json` prints it.
    pub fn to_json(&self) -> json::Calendar {
        let day = |date: NaiveDate, kind, note: &Option<String>| json::CalendarDay {
            date,
            kind,
            note: note.clone(),
        };
        json::Calendar {
            year: self.year,
            days: self
                .calendar
                .exceptions()
                .map(|unlike| day(unlike.date, unlike.kind.as_str(), &unlike.note))
                .collect(),
            days_off: self.calendar.days_off().map(|off| day(off.date, off.leave.as_str(), &off.note)).collect(),
            working_days: self.working_days,
            norm_seconds: json::seconds(&self.norm),
        }
    }
}

fn show(year: i32, json: bool) -> Result<()> {
    let year = Year::read(year)?;
    if json {
        return output::print_json(&year.to_json());
    }
    msg_print!(Message::CalendarHeader(year.year), true);
    let nothing_known = year.calendar.exceptions().next().is_none();
    if !nothing_known || year.calendar.days_off().next().is_some() {
        View::calendar(&year.calendar)?;
    }
    msg_print!(Message::CalendarNorm {
        days: year.working_days,
        hours: year.norm.num_minutes() as f64 / 60.0,
    });
    if nothing_known {
        msg_info!(Message::CalendarEmpty(year.year));
    }
    Ok(())
}
