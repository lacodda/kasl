//! Monthly working hours summary command.
//!
//! Generates comprehensive monthly reports showing daily work hours, productivity metrics, and calendar integration with company rest days.
//!
//! ## Usage
//!
//! ```bash
//! # Generate current month summary
//! kasl sum
//!
//! # The same month as JSON
//! kasl sum --json
//!
//! # Another month, and the one before this
//! kasl sum --month 2026-10
//! kasl sum --last
//! ```
//!
//! The month is sent with `kasl report --month`. `sum` had a `--send` flag
//! until 1.21 that was parsed and never read; it is gone rather than wired
//! up, so there is one command that sends a month.

use crate::{
    db::day_bounds,
    libs::{
        messages::Message,
        output::{self, Format},
        summary::Summary,
        view::View,
    },
    msg_print,
};
use anyhow::{Result, bail};
use chrono::{Datelike, Months, NaiveDate};
use clap::Args;

/// Command-line arguments for the monthly summary command.
#[derive(Debug, Args)]
pub struct SumArgs {
    /// Another month than this one, YYYY-MM: one recorded, or brought in by `kasl import`
    #[arg(long, value_name = "YYYY-MM")]
    month: Option<String>,

    /// The month before this one
    #[arg(long, short, conflicts_with = "month")]
    last: bool,

    #[command(flatten)]
    format: Format,
}

/// The first day of the month the flags name.
fn first_day(args: &SumArgs, today: NaiveDate) -> Result<NaiveDate> {
    let this_month = today.with_day(1).unwrap_or(today);
    match (&args.month, args.last) {
        (Some(text), _) => match NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d") {
            Ok(first) => Ok(first),
            Err(_) => bail!("--month is a month, YYYY-MM as 2026-10; got '{text}'"),
        },
        (None, true) => Ok(this_month - Months::new(1)),
        (None, false) => Ok(this_month),
    }
}

/// Generates and displays a comprehensive monthly working hours summary.
///
/// Creates a detailed analysis of work patterns for the current month, including
/// productivity calculations, rest day integration, and daily breakdowns.
///
pub async fn cmd(args: SumArgs) -> Result<()> {
    let first = first_day(&args, day_bounds::today()?)?;
    let month = Summary::month(first).await?;
    if args.format.json {
        return output::print_json(&month.to_month_json());
    }

    msg_print!(Message::WorkingHoursForMonth(first.format("%B, %Y").to_string()), true);
    View::sum(&month)?;
    let productivity = month.productivity.map(|average| Message::MonthlyProductivity(average).to_string());
    let closing: Vec<String> = productivity.into_iter().chain(month.norm.sentence()).collect();
    if !closing.is_empty() {
        msg_print!(Message::MonthClosing(closing.join("\n")), true);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(month: Option<&str>, last: bool) -> SumArgs {
        SumArgs {
            month: month.map(str::to_string),
            last,
            format: Format { json: false },
        }
    }

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn the_flags_name_a_month_by_its_first_day() {
        let today = date("2026-01-15");
        assert_eq!(first_day(&args(None, false), today).unwrap(), date("2026-01-01"));
        assert_eq!(first_day(&args(None, true), today).unwrap(), date("2025-12-01"));
        assert_eq!(first_day(&args(Some("2025-10"), false), today).unwrap(), date("2025-10-01"));
        assert!(first_day(&args(Some("October"), false), today).unwrap_err().to_string().contains("YYYY-MM"));
    }
}
