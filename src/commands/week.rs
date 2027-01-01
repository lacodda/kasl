//! The week at a glance: hours, tasks, and the stretches that ran too long.
//!
//! ## Usage
//!
//! ```bash
//! kasl week                      # this week, Monday to Sunday
//! kasl week --last               # the one before
//! kasl week --date 2026-11-12    # the week that day is in
//! kasl week --json
//! ```
//!
//! What was done in the week, task by task, is `kasl standup --week`; a month
//! is `kasl sum`.

use crate::{
    db::day_bounds,
    libs::{
        formatter::parse_date,
        messages::Message,
        output::{self, Format},
        view::View,
        week::Week,
    },
    msg_info, msg_print,
};
use anyhow::{Context, Result};
use chrono::{Datelike, Duration, NaiveDate};
use clap::Args;

/// Command-line arguments for the week.
#[derive(Debug, Args)]
pub struct WeekArgs {
    /// The week before this one
    #[arg(long, short, conflicts_with = "date")]
    last: bool,

    /// The week this day is in (YYYY-MM-DD or 'today')
    #[arg(long, short)]
    date: Option<String>,

    #[command(flatten)]
    format: Format,
}

/// A day of the week the flags name.
fn day_in_week(args: &WeekArgs, today: NaiveDate) -> Result<NaiveDate> {
    match &args.date {
        Some(text) => parse_date(text).with_context(|| format!("--date is a day, YYYY-MM-DD as 2026-11-12; got '{text}'")),
        None if args.last => Ok(today - Duration::days(7)),
        None => Ok(today),
    }
}

/// Prints the week's days, its totals, and what it came to in one sentence.
pub async fn cmd(args: WeekArgs) -> Result<()> {
    let week = Week::read(day_in_week(&args, day_bounds::today()?)?).await?;
    if args.format.json {
        return output::print_json(&week.to_json());
    }

    let number = week.from.iso_week().week();
    if week.days.is_empty() {
        msg_info!(Message::WeekNothingRecorded {
            number,
            from: week.from,
            to: week.to
        });
        return Ok(());
    }
    msg_print!(
        Message::WeekHeader {
            number,
            from: week.from,
            to: week.to
        },
        true
    );
    View::week(&week)?;
    let mut sentence = week.sentence();
    if let Some(productivity) = week.productivity {
        sentence.push_str(&format!(". Productivity {productivity:.1}% on average"));
    }
    if let Some(norm) = week.norm.sentence() {
        sentence.push_str(&format!("\n{norm}"));
    }
    msg_print!(Message::WeekSentence(sentence), true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_name_a_week_by_a_day_in_it() {
        let args = |date: Option<&str>, last| WeekArgs {
            last,
            date: date.map(str::to_string),
            format: Format { json: false },
        };
        let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let today = day("2026-01-02");
        assert_eq!(day_in_week(&args(None, false), today).unwrap(), today);
        assert_eq!(day_in_week(&args(None, true), today).unwrap(), day("2025-12-26"));
        assert_eq!(day_in_week(&args(Some("2025-11-12"), false), today).unwrap(), day("2025-11-12"));
        let error = day_in_week(&args(Some("November"), false), today).unwrap_err();
        assert!(format!("{error:#}").contains("YYYY-MM-DD"), "{error:#}");
    }
}
