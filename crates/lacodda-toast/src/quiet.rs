//! Quiet hours: when no toast appears, whatever it is about.
//!
//! The words a person writes them in, and whether a moment is inside. Holding
//! a toast back is the program's to do, since only it knows which one is an
//! answer to somebody who is there.
//!
//! An entry is days, a span of time, or both:
//!
//! * `22:00-08:00` - every day, across midnight;
//! * `mon-fri 18:00-09:00` - the evenings of the working week. A span across
//!   midnight belongs to the day it starts on, so Friday's ends on Saturday
//!   morning and Sunday evening is not quiet;
//! * `mon,wed 14:00-15:00` - a meeting;
//! * `sat-sun` - whole days.
//!
//! An entry that does not read is left out and named, and the others still hold.
//!
//! ```rust
//! use chrono::NaiveDate;
//! use lacodda_toast::quiet::QuietHours;
//!
//! let (quiet, problems) = QuietHours::read(&["mon-fri 18:00-09:00".to_string()]);
//! assert!(problems.is_empty());
//! let friday = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
//! assert!(quiet.cover(friday.and_hms_opt(19, 30, 0).unwrap()));
//! assert!(!quiet.cover(friday.and_hms_opt(12, 0, 0).unwrap()));
//! ```

use chrono::{Datelike, NaiveDateTime, Timelike};

/// Read, or the reason it does not read, as a sentence for whoever wrote it.
type Result<T> = std::result::Result<T, String>;

/// The days as an entry writes them, Monday first as chrono counts them.
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

const DAY_MINUTES: u32 = 24 * 60;

/// One entry: the days it starts on, and its minutes of those days.
///
/// `to` at or before `from` is the next day's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Span {
    days: [bool; 7],
    from: u32,
    to: u32,
}

impl Span {
    fn parse(entry: &str) -> Result<Self> {
        let words: Vec<String> = entry.split_whitespace().map(str::to_lowercase).collect();
        let (days, time) = match words.as_slice() {
            [only] if only.contains(':') => (None, Some(only)),
            [only] => (Some(only), None),
            [days, time] => (Some(days), Some(time)),
            _ => return Err(format!("'{entry}' is not quiet hours; write days, a span, or both: `mon-fri 18:00-09:00`")),
        };
        let days = match days {
            Some(days) => parse_days(days)?,
            None => [true; 7],
        };
        let (from, to) = match time {
            Some(time) => parse_span(time)?,
            None => (0, DAY_MINUTES),
        };
        Ok(Self { days, from, to })
    }

    fn covers(&self, at: NaiveDateTime) -> bool {
        let minute = at.hour() * 60 + at.minute();
        let today = at.weekday().num_days_from_monday() as usize;
        if self.from < self.to {
            return self.days[today] && (self.from..self.to).contains(&minute);
        }
        let yesterday = (today + 6) % 7;
        (self.days[today] && minute >= self.from) || (self.days[yesterday] && minute < self.to)
    }
}

/// Reads days alone, Monday first: `mon`, `mon-fri`, `mon,wed`, `fri-sun,tue`.
/// A range may run over the weekend.
///
/// ```rust
/// let days = lacodda_toast::quiet::parse_days("mon-wed,sat").unwrap();
/// assert_eq!(days, [true, true, true, false, false, true, false]);
/// ```
pub fn parse_days(text: &str) -> Result<[bool; 7]> {
    let mut days = [false; 7];
    for part in text.split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let (first, last) = (parse_day(first)?, parse_day(last)?);
        let mut day = first;
        days[day] = true;
        while day != last {
            day = (day + 1) % 7;
            days[day] = true;
        }
    }
    Ok(days)
}

fn parse_day(text: &str) -> Result<usize> {
    match DAYS.iter().position(|day| *day == text) {
        Some(day) => Ok(day),
        None => Err(format!("'{text}' is not a day; days are {}", DAYS.join(", "))),
    }
}

/// `18:00-09:00`, as minutes of the day.
fn parse_span(text: &str) -> Result<(u32, u32)> {
    let Some((from, to)) = text.split_once('-') else {
        return Err(format!("'{text}' is not a span of time; write it as 18:00-09:00"));
    };
    let (from, to) = (parse_time(from)?, parse_time(to)?);
    if from == to || from == DAY_MINUTES {
        return Err(format!("'{text}' covers no time; a whole day is its name alone, such as `sat`"));
    }
    Ok((from, to))
}

/// `9:00`, `09:00`, and `24:00` for the end of a day.
fn parse_time(text: &str) -> Result<u32> {
    let parsed = text.split_once(':').and_then(|(hours, minutes)| {
        let digits = |part: &str| part.chars().all(|c| c.is_ascii_digit());
        if !(1..=2).contains(&hours.len()) || minutes.len() != 2 || !digits(hours) || !digits(minutes) {
            return None;
        }
        Some((hours.parse::<u32>().ok()?, minutes.parse::<u32>().ok()?))
    });
    match parsed {
        Some((hours, minutes)) if minutes < 60 && hours * 60 + minutes <= DAY_MINUTES => Ok(hours * 60 + minutes),
        _ => Err(format!("'{text}' is not a time of day; write it as 09:00")),
    }
}

/// An entry that does not read: its place in the list, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietProblem {
    pub index: usize,
    pub reason: String,
}

/// The quiet hours somebody asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuietHours {
    spans: Vec<Span>,
}

impl QuietHours {
    /// Reads the entries; one that does not read is left out and named.
    pub fn read(entries: &[String]) -> (Self, Vec<QuietProblem>) {
        let mut spans = Vec::new();
        let mut problems = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            match Span::parse(entry) {
                Ok(span) => spans.push(span),
                Err(error) => problems.push(QuietProblem { index, reason: error }),
            }
        }
        (Self { spans }, problems)
    }

    /// Whether no toast should appear at `at`, local time.
    pub fn cover(&self, at: NaiveDateTime) -> bool {
        self.spans.iter().any(|span| span.covers(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    /// December 2026: the 7th is a Monday, the 11th a Friday, the 13th a Sunday.
    fn at(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(hour, minute, 0).unwrap()
    }

    fn quiet(entry: &str) -> QuietHours {
        let (quiet, problems) = QuietHours::read(&[entry.to_string()]);
        assert_eq!(problems, [], "{entry} must read");
        quiet
    }

    #[test]
    fn a_span_holds_its_start_and_not_its_end() {
        let meeting = quiet("mon,wed 14:00-15:00");
        assert!(!meeting.cover(at(7, 13, 59)));
        assert!(meeting.cover(at(7, 14, 0)));
        assert!(meeting.cover(at(9, 14, 59)));
        assert!(!meeting.cover(at(7, 15, 0)));
        assert!(!meeting.cover(at(8, 14, 30)), "Tuesday was not asked for");
    }

    #[test]
    fn a_night_belongs_to_the_day_it_starts_on() {
        let evenings = quiet("mon-fri 18:00-09:00");
        assert!(evenings.cover(at(11, 18, 0)), "Friday evening");
        assert!(evenings.cover(at(12, 8, 59)), "and the Saturday morning it ends on");
        assert!(!evenings.cover(at(12, 18, 0)), "Saturday evening starts no span");
        assert!(!evenings.cover(at(13, 20, 0)), "nor does Sunday's");
        assert!(!evenings.cover(at(7, 8, 0)), "so Monday morning is not the end of one");
        assert!(evenings.cover(at(8, 8, 0)), "while Tuesday's is");
    }

    #[test]
    fn days_alone_are_whole_days_and_a_range_may_cross_the_week() {
        let weekend = quiet("Sat-Sun");
        assert!(weekend.cover(at(12, 0, 0)));
        assert!(weekend.cover(at(13, 23, 59)));
        assert!(!weekend.cover(at(14, 0, 0)));
        let long = quiet("sun-mon");
        assert!(long.cover(at(13, 12, 0)) && long.cover(at(14, 12, 0)) && !long.cover(at(15, 12, 0)));
        assert!(!long.cover(at(12, 12, 0)), "sun-mon is two days, not the whole week");
    }

    #[test]
    fn the_end_of_the_day_is_24_00() {
        let evening = quiet("fri 17:00-24:00");
        assert!(evening.cover(at(11, 23, 59)));
        assert!(!evening.cover(at(12, 0, 0)));
    }

    #[test]
    fn an_entry_that_does_not_read_is_named_and_the_rest_hold() {
        let entries = ["someday 10:00-11:00", "10:00-10:00", "10-11", "25:00-26:00", "mon 9:60-10:00", "", "9:00-10:00"];
        let (quiet, problems) = QuietHours::read(&entries.map(str::to_string));
        assert_eq!(problems.iter().map(|p| p.index).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5], "{problems:?}");
        assert!(problems[0].reason.contains("someday"), "{problems:?}");
        assert!(quiet.cover(at(7, 9, 30)));
        assert!(!quiet.cover(at(7, 10, 30)));
    }
}
