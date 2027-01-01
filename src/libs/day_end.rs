//! Writing a day's end, the one way it is written.
//!
//! Two commands close a day - `kasl end`, and `kasl report --send` before it
//! sends the day - and both come here, so a day's end follows one rule:
//!
//! * **Today ends now.** The person saying they stop is the end, and saying
//!   it again later moves it: they kept working. A pause taken by hand ends
//!   with the day: there is nothing left to come back to.
//! * **A past day ends at its last observed activity** - the end of its last
//!   pause, whatever its length, as the report already counts an unclosed
//!   past day ([`crate::libs::report::workday_end_time`]). Not at the moment
//!   it is closed: sending yesterday this morning must not stretch yesterday
//!   to this morning.
//! * **A past day already closed keeps its end.** Re-sending it is not a
//!   reason to move it.
//!
//! A day taken off in the middle ends when it is taken off, by the same rule.
//!
//! An end newly written is a `workday_end` for the plugins that hear it.

use crate::db::day_bounds::DayBounds;
use crate::db::pauses::Pauses;
use crate::db::workdays::Workdays;
use crate::libs::plugin::manifest::Event;
use crate::libs::plugin::{Plugin, events};
use crate::libs::report::{DayReport, workday_end_time};
use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};
use tracing::debug;

/// What closing a day came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// The end was written, at this moment.
    Ended(NaiveDateTime),
    /// A past day already had an end, and kept it.
    Kept(NaiveDateTime),
    /// No workday was recorded on the date; nothing was written.
    NeverStarted,
}

/// Writes the end of `date`'s workday by the rule above.
///
/// Says nothing to plugins: a command that closes a day says so first, then
/// calls [`tell`] when an end was written, so the plugins' lines follow its own.
pub fn close(date: NaiveDate) -> Result<Closed> {
    let mut workdays = Workdays::new()?;
    let Some(workday) = workdays.fetch(date)? else {
        return Ok(Closed::NeverStarted);
    };
    let now = Local::now().naive_local().with_nanosecond(0).unwrap_or_else(|| Local::now().naive_local());
    let bounds = DayBounds::read()?;
    let end = if date == bounds.of(now) {
        let pauses = Pauses::new()?;
        if let Some(pause) = pauses.by_hand()? {
            pauses.end_by_hand(&pause, now)?;
        }
        // A start stamped a moment ahead of the clock - a corrected system
        // time - must not give the day an end before its start.
        now.max(workday.start)
    } else if let Some(end) = workday.end {
        return Ok(Closed::Kept(end));
    } else {
        workday_end_time(&workday, &Pauses::new()?.get_workday_pauses(&workday)?, &bounds)
    };
    workdays.update_end(date, Some(end))?;
    Ok(Closed::Ended(end))
}

/// Ends today's workday now if it is still open; a day already ended keeps its
/// end, which [`close`] would move.
pub fn close_open(today: NaiveDate) -> Result<Closed> {
    match Workdays::new()?.fetch(today)?.and_then(|workday| workday.end) {
        Some(end) => Ok(Closed::Kept(end)),
        None => close(today),
    }
}

/// Tells the plugins that hear `workday_end` that `date` ended.
///
/// The day they are handed is read now, after the end is in place, so it is
/// the day as `kasl report --json` prints it, its end included.
pub fn tell(date: NaiveDate) {
    tell_those(&events::installed(), date);
}

/// [`tell`] to plugins found earlier, by a caller that needs them again.
pub fn tell_those(plugins: &[Plugin], date: NaiveDate) {
    let listeners = events::hearing(plugins, Event::WorkdayEnd);
    if listeners.is_empty() {
        return;
    }
    match day_document(date) {
        Ok(subject) => events::announce(Event::WorkdayEnd, &events::fire_to(&listeners, Event::WorkdayEnd, &subject)),
        Err(error) => debug!("plugins: could not read {date} for workday_end: {error:#}"),
    }
}

/// The day as `kasl report --json` prints it: what every event about a day hands over.
pub fn day_document(date: NaiveDate) -> Result<serde_json::Value> {
    Ok(serde_json::to_value(DayReport::read(date)?.to_json())?)
}
