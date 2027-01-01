//! Whether a day's report is still owed, and where it would go.
//!
//! Three places ask: the watcher's morning toast ([`crate::libs::nudges`]),
//! `kasl morning`, and `kasl end`, which offers to send the day it closes.
//! They ask here, so no two of them can disagree about a day.

use crate::db::imports;
use crate::db::report_deliveries::{ReportDeliveries, SI, UNKNOWN};
use crate::db::report_outbox::Report;
use crate::db::workdays::{Workday, Workdays};
use crate::libs::config::Config;
use crate::libs::plugin::events;
use crate::libs::plugin::manifest::Event;
use anyhow::Result;
use chrono::{Duration, NaiveDate};

/// How far back the last day worked is looked for: a week covers a weekend and
/// a short absence, and beyond it the report is somebody's decision.
const RECENT_DAYS: i64 = 7;

/// The last day worked before `today`, when there was one lately.
pub fn last_worked(today: NaiveDate) -> Result<Option<Workday>> {
    let last = Workdays::new()?.last_before(today)?;
    Ok(last.filter(|workday| today - workday.date <= Duration::days(RECENT_DAYS)))
}

/// Whether a report has anywhere to go: SiServer, or a plugin that hears
/// `report_ready`. Finding out about the plugins starts each of them.
pub async fn has_a_channel(config: &Config) -> bool {
    config.si.is_some()
        || tokio::task::spawn_blocking(|| !events::listeners(Event::ReportReady).is_empty())
            .await
            .unwrap_or(false)
}

/// Whether `date`'s report went to no channel it should have gone to.
///
/// A day brought in by `kasl import` was another tool's to report. With
/// SiServer configured (`si`) it is SiServer that has to have taken the day - a
/// plugin's copy in a chat is not the report; without it, any plugin will do.
pub fn is_owed(date: NaiveDate, si: bool) -> Result<bool> {
    let deliveries = ReportDeliveries::new()?;
    if went_out(&deliveries.channels(date)?, si) {
        return Ok(false);
    }
    Ok(imports::source_of(&Workdays::new()?.conn, date)?.is_none())
}

/// Whether a day with these deliveries counts as reported.
fn went_out(channels: &[String], si: bool) -> bool {
    if si {
        channels.iter().any(|channel| channel == SI || channel == UNKNOWN)
    } else {
        !channels.is_empty()
    }
}

/// The command that sends `date`'s report, as somebody would type it on `today`.
pub fn command(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        "kasl report --send".to_string()
    } else if Some(date) == today.pred_opt() {
        "kasl report --last --send".to_string()
    } else {
        format!("kasl report --date {date} --send")
    }
}

/// The same for a report that may be a month's.
pub fn command_for(report: Report, today: NaiveDate) -> String {
    match report {
        Report::Day(date) => command(date, today),
        Report::Month(_) => named(report, today),
    }
}

/// The command that takes `report` back from the ones waiting for SiServer.
pub fn withdrawing(report: Report, today: NaiveDate) -> String {
    format!("{} --withdraw", named(report, today))
}

/// `kasl report` with the flags that name `report`.
fn named(report: Report, today: NaiveDate) -> String {
    match report {
        Report::Day(date) => command(date, today).trim_end_matches(" --send").to_string(),
        Report::Month(_) if Report::month_of(today) == report => "kasl report --month".to_string(),
        Report::Month(first) => format!("kasl report --date {first} --month"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_s_copy_is_not_the_report_where_siserver_takes_it() {
        let plugin = vec!["plugin:mail".to_string()];
        assert!(!went_out(&plugin, true));
        assert!(went_out(&plugin, false));
        assert!(went_out(&[SI.to_string()], true));
        assert!(went_out(&[UNKNOWN.to_string()], true), "a day from before the record is not asked after");
        assert!(!went_out(&[], false));
    }

    #[test]
    fn the_command_is_the_shortest_that_names_the_day() {
        let day = |text: &str| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let today = day("2026-10-14");
        assert_eq!(command(today, today), "kasl report --send");
        assert_eq!(command(day("2026-10-13"), today), "kasl report --last --send");
        assert_eq!(command(day("2026-10-09"), today), "kasl report --date 2026-10-09 --send");

        let back = |report| withdrawing(report, today);
        assert_eq!(back(Report::Day(today)), "kasl report --withdraw");
        assert_eq!(back(Report::Day(day("2026-10-13"))), "kasl report --last --withdraw");
        assert_eq!(back(Report::month_of(today)), "kasl report --month --withdraw");
        let september = Report::month_of(day("2026-09-30"));
        assert_eq!(command_for(september, today), "kasl report --date 2026-09-01 --month");
    }
}
