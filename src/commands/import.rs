//! `kasl import`: bring the history of Toggl Track or Clockify in.
//!
//! ```bash
//! kasl import toggl-detailed.csv              # import every finished day in it
//! kasl import clockify.csv --dry-run          # show the days first, write nothing
//! kasl import team.csv --user ann@example.com # one person's entries from a team's report
//! ```
//!
//! What is read and how it becomes days is [`crate::libs::import`]; this
//! module reads the file, says what was done, and points at where to see it.

use crate::db::day_bounds;
use crate::db::db::Db;
use crate::libs::config::{Config, MonitorConfig};
use crate::libs::import::entries::{self, DateOrder, Export};
use crate::libs::import::plan::Why;
use crate::libs::import::{self, Imported};
use crate::libs::view::View;
use crate::{msg_info, msg_print, msg_success};
use anyhow::{Context, Result, bail};
use chrono::{Duration, NaiveDate};
use clap::{Args, ValueEnum};
use std::path::PathBuf;

/// Command-line arguments for the import command.
#[derive(Debug, Args)]
pub struct ImportArgs {
    /// The export to read: a detailed report saved as CSV by Toggl Track or Clockify
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Whose entries to import from a team's report: a name or an email as the file has it
    #[arg(long, value_name = "NAME")]
    user: Option<String>,

    /// Which number comes first in dates like 03/11/2026, when every date in the file reads both ways
    #[arg(long, value_enum, value_name = "ORDER")]
    date_order: Option<DateOrderArg>,

    /// Show the days the import would write, and write nothing
    #[arg(long)]
    dry_run: bool,
}

/// `--date-order`: day first or month first.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum DateOrderArg {
    /// Day first: 03/11/2026 is November 3
    Dmy,
    /// Month first: 11/03/2026 is November 3
    Mdy,
}

impl From<DateOrderArg> for DateOrder {
    fn from(order: DateOrderArg) -> Self {
        match order {
            DateOrderArg::Dmy => DateOrder::DayFirst,
            DateOrderArg::Mdy => DateOrder::MonthFirst,
        }
    }
}

/// How many dates a line names before it says how many more there are.
const DATES_NAMED: usize = 5;

pub fn cmd(args: ImportArgs) -> Result<()> {
    let shown = args.file.display().to_string();
    // The name goes into the database; where the person keeps the file does not.
    let name = args
        .file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| shown.clone());

    let bytes = std::fs::read(&args.file).with_context(|| format!("cannot read {shown}"))?;
    let options = entries::Options {
        user: args.user,
        date_order: args.date_order.map(DateOrder::from),
    };
    let export = entries::decode(&bytes)
        .and_then(|text| entries::read(&text, &options))
        .with_context(|| format!("cannot import {shown}"))?;
    if export.entries.is_empty() {
        bail!("{shown} has no finished entries to import");
    }

    let monitor = Config::read()?.monitor.unwrap_or_default();
    let pause = i64::try_from(monitor.pause_threshold)
        .ok()
        .and_then(Duration::try_seconds)
        .unwrap_or(Duration::MAX);
    let today = day_bounds::today()?;
    let mut db = Db::new()?;
    let done = import::import(&mut db.conn, &export, &name, today, pause, args.dry_run)?;

    tell(&export, &done, &monitor, args.dry_run)
}

/// Says what was read, what was imported or would be, and what was left out.
fn tell(export: &Export, done: &Imported, monitor: &MonitorConfig, dry_run: bool) -> Result<()> {
    let first = export.entries.iter().map(|entry| entry.start.date()).min().unwrap_or_default();
    let last = export.entries.iter().map(|entry| entry.start.date()).max().unwrap_or_default();
    let whose = export.person.as_ref().map(|person| format!(" of {person}")).unwrap_or_default();
    msg_print!(format!(
        "Read {}{whose} from the {} export, {}.",
        count(export.entries.len(), "entry", "entries"),
        export.source.name(),
        span(first, last)
    ));

    let plan = &done.plan;
    if dry_run && !plan.days.is_empty() {
        msg_print!("");
        View::import_days(plan, monitor)?;
        msg_print!("");
    }

    if !plan.days.is_empty() {
        let mut what = format!("{} with {}", count(plan.days.len(), "day", "days"), count(plan.tasks.len(), "task", "tasks"));
        if !done.new_tags.is_empty() {
            what += &format!(" and {}", count(done.new_tags.len(), "new tag", "new tags"));
        }
        if done.written {
            msg_success!(format!("Imported {what}."));
        } else {
            msg_print!(format!("Would import {what}."));
        }
    }

    let recorded: Vec<NaiveDate> = plan.skipped.iter().filter(|s| s.why == Why::Recorded).map(|s| s.date).collect();
    if !recorded.is_empty() {
        msg_info!(format!(
            "Left out {} kasl already holds records of: {}.",
            count(recorded.len(), "day", "days"),
            dates(&recorded)
        ));
    }
    let not_over: Vec<NaiveDate> = plan.skipped.iter().filter(|s| s.why == Why::NotOver).map(|s| s.date).collect();
    match not_over.as_slice() {
        [] => {}
        [only] if *only == day_bounds::today()? => msg_info!("Left out today: a day is imported once it is over, and today's belongs to the watcher."),
        _ => msg_info!(format!(
            "Left out {} from today on: a day is imported once it is over.",
            count(not_over.len(), "day", "days")
        )),
    }
    if export.running > 0 {
        msg_info!(format!("Left out {} still running.", count(export.running, "entry", "entries")));
    }
    if export.empty > 0 {
        msg_info!(format!("Left out {} of no length.", count(export.empty, "entry", "entries")));
    }

    if plan.days.is_empty() {
        msg_print!("Nothing to import: kasl holds every finished day in the file already.");
        return Ok(());
    }
    if dry_run {
        msg_print!("Nothing was written: run it again without --dry-run to import.");
        return Ok(());
    }
    let latest = plan.days.last().map(|day| day.date).unwrap_or(last);
    msg_print!(format!(
        "See them with `kasl sum --month {}` and `kasl report --date {}`.",
        latest.format("%Y-%m"),
        latest.format("%Y-%m-%d")
    ));
    Ok(())
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// `November 3 to 27, 2026`, `October 6 to November 27, 2026`, `November 3, 2026`.
fn span(first: NaiveDate, last: NaiveDate) -> String {
    use chrono::Datelike;
    if first == last {
        first.format("%B %-d, %Y").to_string()
    } else if first.year() != last.year() {
        format!("{} to {}", first.format("%B %-d, %Y"), last.format("%B %-d, %Y"))
    } else if first.month() != last.month() {
        format!("{} to {}", first.format("%B %-d"), last.format("%B %-d, %Y"))
    } else {
        format!("{} to {}", first.format("%B %-d"), last.format("%-d, %Y"))
    }
}

/// The first few dates, then how many more.
fn dates(all: &[NaiveDate]) -> String {
    let named: Vec<String> = all.iter().take(DATES_NAMED).map(|date| date.format("%B %-d").to_string()).collect();
    match all.len().saturating_sub(DATES_NAMED) {
        0 => named.join(", "),
        more => format!("{} and {more} more", named.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_span_names_each_part_once() {
        assert_eq!(span(date("2026-11-03"), date("2026-11-03")), "November 3, 2026");
        assert_eq!(span(date("2026-11-03"), date("2026-11-27")), "November 3 to 27, 2026");
        assert_eq!(span(date("2026-10-06"), date("2026-11-27")), "October 6 to November 27, 2026");
        assert_eq!(span(date("2025-12-29"), date("2026-01-09")), "December 29, 2025 to January 9, 2026");
    }

    #[test]
    fn a_long_list_of_dates_says_how_many_more() {
        let all: Vec<NaiveDate> = (1..=7).map(|day| date(&format!("2026-11-0{day}"))).collect();
        assert_eq!(dates(&all[..2]), "November 1, November 2");
        assert_eq!(dates(&all), "November 1, November 2, November 3, November 4, November 5 and 2 more");
    }
}
