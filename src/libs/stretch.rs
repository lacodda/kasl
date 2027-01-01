//! Stretches: how long the work went on without a break.
//!
//! Not the intervals of the daily report. The report asks how the day is to be
//! accounted for and slices it at long pauses only (`monitor.min_pause_duration`,
//! twenty minutes unless set); this asks how long somebody sat there, and five
//! minutes away from the keyboard is a break however the day is accounted for.
//!
//! The break's nudge, the week's figures and the MCP `week` tool all count
//! stretches here.

use crate::db::day_bounds::DayBounds;
use crate::db::pauses::Pauses;
use crate::db::workdays::Workday;
use crate::libs::pause::Pause;
use crate::libs::report::{WorkInterval, calculate_work_intervals, workday_end_time};
use anyhow::Result;
use chrono::{Duration, NaiveDateTime};

/// The shortest pause that is a break. One recorded with `--keep` is a break
/// whatever its length: somebody took the trouble to say so.
pub const BREAK_MINUTES: i64 = 5;

/// A stretch this long is worth a word at the end of the week.
pub const LONG_HOURS: i64 = 3;

/// The stretches of a recorded day, in order.
pub fn of_day(workday: &Workday) -> Result<Vec<WorkInterval>> {
    let pauses = Pauses::new()?.get_workday_pauses(workday)?;
    Ok(between_breaks(workday, &pauses, workday_end_time(workday, &pauses, &DayBounds::read()?)))
}

/// The day up to `end`, sliced at the pauses that are breaks.
pub fn between_breaks(workday: &Workday, pauses: &[Pause], end: NaiveDateTime) -> Vec<WorkInterval> {
    let breaks: Vec<Pause> = pauses.iter().filter(|pause| is_break(pause)).cloned().collect();
    calculate_work_intervals(workday, end, &breaks)
}

fn is_break(pause: &Pause) -> bool {
    // An hour in a meeting is an hour without a break.
    if pause.work {
        return false;
    }
    pause.protected || pause.end.is_some_and(|end| end - pause.start >= Duration::minutes(BREAK_MINUTES))
}

/// Whether a stretch is one of the long ones.
pub fn is_long(stretch: &WorkInterval) -> bool {
    stretch.duration > Duration::hours(LONG_HOURS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    fn pause(start: NaiveDateTime, minutes: i64, protected: bool) -> Pause {
        Pause {
            protected,
            ..Pause::detected(1, start, Some(start + Duration::minutes(minutes)), Some(Duration::minutes(minutes)))
        }
    }

    #[test]
    fn five_minutes_away_is_a_break_and_four_are_not() {
        let workday = Workday {
            id: 1,
            date: at(9, 0).date(),
            start: at(9, 0),
            end: Some(at(18, 0)),
        };
        let pauses = [pause(at(10, 0), 4, false), pause(at(12, 30), 5, false), pause(at(15, 0), 2, true)];

        let stretches = between_breaks(&workday, &pauses, at(18, 0));

        let found: Vec<(NaiveDateTime, NaiveDateTime)> = stretches.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(found, [(at(9, 0), at(12, 30)), (at(12, 35), at(15, 0)), (at(15, 2), at(18, 0))]);
        assert_eq!(stretches.iter().filter(|s| is_long(s)).count(), 1, "9:00-12:30 alone is over three hours");
    }

    #[test]
    fn a_meeting_is_no_break() {
        let workday = Workday {
            id: 1,
            date: at(9, 0).date(),
            start: at(9, 0),
            end: Some(at(13, 0)),
        };
        let meeting = Pause {
            work: true,
            ..pause(at(10, 0), 60, true)
        };

        let stretches = between_breaks(&workday, &[meeting], at(13, 0));

        assert_eq!(stretches.len(), 1);
        assert_eq!((stretches[0].start, stretches[0].end), (at(9, 0), at(13, 0)));
    }
}
