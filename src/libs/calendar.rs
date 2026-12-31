//! Which days are worked, and how many hours that comes to.
//!
//! A weekday is worked and a weekend is not, except where somebody said
//! otherwise: a calendar with the year's holidays and moved days, which
//! [`parse`] reads out of a file, or a person taking a day off. What is left
//! is the norm of a week and of a month.
//!
//! No country is built in. A year's holidays are an act of a government,
//! revised by later ones; a program carrying last year's would be wrong with
//! an air of knowing.
//!
//! ```rust
//! use chrono::{Duration, NaiveDate};
//! use kasl::libs::calendar::Calendar;
//!
//! let monday = NaiveDate::from_ymd_opt(2026, 11, 2).unwrap();
//! assert_eq!(Calendar::default().norm(monday, Duration::hours(8)), Duration::hours(8));
//! ```

use crate::db::calendar::CalendarDays;
use crate::libs::config::Config;
use anyhow::{Context, Result, bail};
use chrono::{Datelike, Days, Duration, NaiveDate};
use lacodda_toast::quiet;
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a short day is shorter by.
const SHORT_BY_HOURS: i64 = 1;

/// How a date differs from its weekday.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exception {
    /// A weekday nobody works.
    Holiday,
    /// An hour less: the eve of a holiday.
    ShortDay,
    /// A day of the weekend that is worked.
    WorkingWeekend,
}

impl Exception {
    /// The name in the database, in documents and in a team server's calendar.
    pub fn as_str(self) -> &'static str {
        match self {
            Exception::Holiday => "holiday",
            Exception::ShortDay => "short_day",
            Exception::WorkingWeekend => "working_weekend",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Exception::Holiday, Exception::ShortDay, Exception::WorkingWeekend]
            .into_iter()
            .find(|kind| kind.as_str() == name)
    }

    /// The name as a person reads it.
    pub fn words(self) -> &'static str {
        match self {
            Exception::Holiday => "holiday",
            Exception::ShortDay => "short day",
            Exception::WorkingWeekend => "working day",
        }
    }
}

/// One date the calendar has something to say about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unlike {
    pub date: NaiveDate,
    pub kind: Exception,
    /// The holiday's name.
    pub note: Option<String>,
}

/// Why a person is off, as a timesheet and a team server name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    Vacation,
    Sick,
    DayOff,
}

impl Leave {
    /// The name in the database, in documents and in what a team server is sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Leave::Vacation => "vacation",
            Leave::Sick => "sick",
            Leave::DayOff => "day_off",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        [Leave::Vacation, Leave::Sick, Leave::DayOff].into_iter().find(|leave| leave.as_str() == name)
    }

    /// The name as a person reads it.
    pub fn words(self) -> &'static str {
        match self {
            Leave::Vacation => "vacation",
            Leave::Sick => "sick leave",
            Leave::DayOff => "day off",
        }
    }
}

/// One day somebody took off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenOff {
    pub date: NaiveDate,
    pub leave: Leave,
    pub note: Option<String>,
}

/// The days of a stretch of time, and what is asked of each.
#[derive(Debug, Clone)]
pub struct Calendar {
    /// Which weekdays are worked, Monday first.
    weekdays: [bool; 7],
    unlike: BTreeMap<NaiveDate, Unlike>,
    off: BTreeMap<NaiveDate, TakenOff>,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            weekdays: [true, true, true, true, true, false, false],
            unlike: BTreeMap::new(),
            off: BTreeMap::new(),
        }
    }
}

impl Calendar {
    /// The days from `from` to `to`, both included, as this machine knows them.
    pub fn read(config: &Config, from: NaiveDate, to: NaiveDate) -> Result<Calendar> {
        let days = CalendarDays::new()?;
        let workdays = config.productivity.clone().unwrap_or_default().workdays;
        Ok(Calendar {
            weekdays: weekdays(&workdays).unwrap_or(Self::default().weekdays),
            unlike: days.exceptions(from, to)?.into_iter().map(|day| (day.date, day)).collect(),
            off: days.taken_off(from, to)?.into_iter().map(|day| (day.date, day)).collect(),
        })
    }

    /// What the calendar says of a date its weekday does not.
    pub fn unlike(&self, date: NaiveDate) -> Option<&Unlike> {
        self.unlike.get(&date)
    }

    /// The day off somebody took on it.
    pub fn off(&self, date: NaiveDate) -> Option<&TakenOff> {
        self.off.get(&date)
    }

    /// Whether the date is worked, whoever is off.
    pub fn is_worked(&self, date: NaiveDate) -> bool {
        match self.unlike(date).map(|day| day.kind) {
            Some(Exception::Holiday) => false,
            Some(Exception::ShortDay | Exception::WorkingWeekend) => true,
            None => self.weekdays[date.weekday().num_days_from_monday() as usize],
        }
    }

    /// The hours asked of a date when a full day is `full`.
    pub fn norm(&self, date: NaiveDate, full: Duration) -> Duration {
        if self.off(date).is_some() || !self.is_worked(date) {
            return Duration::zero();
        }
        match self.unlike(date).map(|day| day.kind) {
            Some(Exception::ShortDay) => (full - Duration::hours(SHORT_BY_HOURS)).max(Duration::zero()),
            _ => full,
        }
    }

    /// Whether nothing is asked of the rest of the month once `date` is over,
    /// which is when the month's report goes.
    ///
    /// Days off count: whoever leaves on the 29th will not be there to send it
    /// on the 31st.
    pub fn is_last_worked_of_month(&self, date: NaiveDate) -> bool {
        let asks = |date| self.off(date).is_none() && self.is_worked(date);
        asks(date) && !date.iter_days().skip(1).take_while(|day| day.month() == date.month()).any(asks)
    }

    /// Why a date asks for no work when its weekday would: a day off, or a
    /// holiday by its name.
    pub fn free(&self, date: NaiveDate) -> Option<Free> {
        if let Some(day) = self.off(date) {
            return Some(Free {
                kind: day.leave.as_str(),
                words: day.leave.words().to_string(),
                note: day.note.clone(),
            });
        }
        self.unlike(date).filter(|day| day.kind == Exception::Holiday).map(|day| Free {
            kind: day.kind.as_str(),
            words: day.note.clone().unwrap_or_else(|| day.kind.words().to_string()),
            note: day.note.clone(),
        })
    }

    /// What the calendar says of its dates, in order.
    pub fn exceptions(&self) -> impl Iterator<Item = &Unlike> {
        self.unlike.values()
    }

    /// The days off, each run of them once, in order.
    pub fn leaves(&self) -> Vec<Away<'_>> {
        let mut leaves: Vec<Away> = Vec::new();
        for day in self.off.values() {
            match leaves.last_mut() {
                Some(leave)
                    if leave.first.leave == day.leave
                        && leave.first.note == day.note
                        && !dates(leave.last, day.date).any(|between| self.off(between).is_none() && self.is_worked(between)) =>
                {
                    leave.last = day.date;
                    leave.days += 1;
                }
                _ => leaves.push(Away {
                    first: day,
                    last: day.date,
                    days: 1,
                }),
            }
        }
        leaves
    }

    /// The days off, in order.
    pub fn days_off(&self) -> impl Iterator<Item = &TakenOff> {
        self.off.values()
    }
}

/// Days off one after another for one reason, with nothing but free days
/// between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Away<'a> {
    pub first: &'a TakenOff,
    pub last: NaiveDate,
    /// The days taken off, without the weekends and holidays among them.
    pub days: usize,
}

/// Why a date is free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Free {
    /// `vacation`, `sick`, `day_off` or `holiday`.
    pub kind: &'static str,
    /// The same as a person reads it; a holiday by its name.
    pub words: String,
    /// The holiday's name, or what was said when the day was taken off.
    pub note: Option<String>,
}

/// Reads `productivity.workdays`: `mon-fri`, `mon,tue,thu`, or nothing at all
/// for somebody with no days of their own.
pub fn weekdays(text: &str) -> Result<[bool; 7]> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        Ok([false; 7])
    } else {
        quiet::parse_days(&text).map_err(anyhow::Error::msg)
    }
}

/// The dates from `from` to `to`, both included.
pub fn dates(from: NaiveDate, to: NaiveDate) -> impl Iterator<Item = NaiveDate> {
    from.iter_days().take_while(move |date| *date <= to)
}

/// A calendar read out of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub days: Vec<Unlike>,
    /// Events that repeat by a rule this reader does not follow, by name.
    pub skipped: Vec<String>,
}

/// Reads a year's exceptions out of one of three files:
///
/// - an iCalendar file (`.ics`), as Google, Outlook and holiday sites publish;
/// - a team server's calendar, `{"days": [{"date": …, "kind": …}]}`;
/// - a production calendar listing the free days of each month,
///   `{"year": 2026, "months": [{"month": 1, "days": "1,2,9+,30*"}]}`, where
///   `*` is a short day and `+` a day off moved here.
///
/// A holiday on a day nobody works changes nothing and is left out.
pub fn parse(text: &str) -> Result<Parsed> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let mut parsed = if text.starts_with("BEGIN:VCALENDAR") {
        parse_ics(text)?
    } else {
        let days = match serde_json::from_str(text).context("neither an iCalendar file nor a calendar in JSON")? {
            Document::Months { year, months } => parse_months(year, &months)?,
            Document::Days { days } => days.into_iter().map(ServerDay::read).collect::<Result<_>>()?,
        };
        Parsed { days, skipped: Vec::new() }
    };
    parsed.days.retain(|day| day.kind != Exception::Holiday || !on_weekend(day.date));
    parsed.days.sort_by_key(|day| day.date);
    // Two holidays on one date are one day off.
    parsed.days.dedup_by_key(|day| day.date);
    Ok(parsed)
}

fn on_weekend(date: NaiveDate) -> bool {
    date.weekday().num_days_from_monday() >= 5
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Document {
    Months { year: i32, months: Vec<Month> },
    Days { days: Vec<ServerDay> },
}

#[derive(Deserialize)]
struct Month {
    month: u32,
    days: String,
}

#[derive(Deserialize)]
struct ServerDay {
    date: NaiveDate,
    kind: String,
    #[serde(default)]
    note: Option<String>,
}

impl ServerDay {
    fn read(self) -> Result<Unlike> {
        let Some(kind) = Exception::parse(&self.kind) else {
            bail!("{}: '{}' is not one of holiday, short_day and working_weekend", self.date, self.kind);
        };
        Ok(Unlike {
            date: self.date,
            kind,
            note: self.note.filter(|note| !note.trim().is_empty()),
        })
    }
}

/// The free days of every month, weekends included: a weekend that is not
/// among them is worked.
fn parse_months(year: i32, months: &[Month]) -> Result<Vec<Unlike>> {
    let unlike = |date, kind| Unlike { date, kind, note: None };
    let mut days = Vec::new();
    for month in months {
        let mut free = Vec::new();
        for word in month.days.split(',').map(str::trim).filter(|word| !word.is_empty()) {
            let number = word.trim_end_matches(['*', '+']);
            let date = number.parse().ok().and_then(|day| NaiveDate::from_ymd_opt(year, month.month, day));
            let Some(date) = date else {
                bail!("'{word}' is not a day of month {} of {year}", month.month);
            };
            if word.ends_with('*') {
                days.push(unlike(date, Exception::ShortDay));
            } else {
                free.push(date);
                days.push(unlike(date, Exception::Holiday));
            }
        }
        let Some(first) = NaiveDate::from_ymd_opt(year, month.month, 1) else {
            bail!("{year} has no month {}", month.month);
        };
        let short: Vec<NaiveDate> = days.iter().filter(|day| day.kind == Exception::ShortDay).map(|day| day.date).collect();
        days.extend(
            first
                .iter_days()
                .take_while(|date| date.month() == month.month)
                .filter(|date| on_weekend(*date) && !free.contains(date) && !short.contains(date))
                .map(|date| unlike(date, Exception::WorkingWeekend)),
        );
    }
    Ok(days)
}

/// The all-day events of an iCalendar file, each a holiday.
///
/// Holiday feeds list observances beside the holidays, days with a name that
/// everybody works; Google says which in the event's description.
fn parse_ics(text: &str) -> Result<Parsed> {
    let mut days = Vec::new();
    let mut skipped = Vec::new();
    let mut event: Option<BTreeMap<String, String>> = None;
    for line in unfolded(text) {
        match line.as_str() {
            "BEGIN:VEVENT" => event = Some(BTreeMap::new()),
            "END:VEVENT" => {
                let Some(event) = event.take() else { continue };
                let name = event.get("SUMMARY").map(|name| unescaped(name)).filter(|name| !name.is_empty());
                let observed = event.get("DESCRIPTION").is_some_and(|text| text.starts_with("Observance"));
                // An event with a time of day is a meeting, not a holiday.
                let Some(first) = event.get("DTSTART").and_then(|date| ics_date(date)).filter(|_| !observed) else {
                    continue;
                };
                if event.contains_key("RRULE") {
                    skipped.push(name.unwrap_or_else(|| first.to_string()));
                    continue;
                }
                // The end is the day after the last one.
                let end = event
                    .get("DTEND")
                    .and_then(|date| ics_date(date))
                    .filter(|end| *end > first)
                    .unwrap_or(first + Days::new(1));
                days.extend(first.iter_days().take_while(|date| *date < end).map(|date| Unlike {
                    date,
                    kind: Exception::Holiday,
                    note: name.clone(),
                }));
            }
            line => {
                if let Some(event) = &mut event
                    && let Some((name, value)) = line.split_once(':')
                {
                    let name = name.split(';').next().unwrap_or(name).to_uppercase();
                    event.entry(name).or_insert_with(|| value.to_string());
                }
            }
        }
    }
    Ok(Parsed { days, skipped })
}

/// The lines of an iCalendar file, each put together from its folded parts.
fn unfolded(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.trim_end().to_string()),
        }
    }
    lines
}

fn ics_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y%m%d").ok()
}

fn unescaped(text: &str) -> String {
    text.replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\n", " ")
        .replace("\\\\", "\\")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn of(days: &[(&str, Exception)]) -> Calendar {
        let unlike = days
            .iter()
            .map(|(day, kind)| Unlike {
                date: date(day),
                kind: *kind,
                note: None,
            })
            .map(|day| (day.date, day))
            .collect();
        Calendar { unlike, ..Calendar::default() }
    }

    fn said(parsed: &Parsed) -> Vec<(String, &str, Option<&str>)> {
        parsed
            .days
            .iter()
            .map(|day| (day.date.to_string(), day.kind.as_str(), day.note.as_deref()))
            .collect()
    }

    #[test]
    fn a_date_asks_for_what_the_calendar_says() {
        // 2026-04-30 is a Thursday; the Saturday after next is worked instead.
        let calendar = of(&[
            ("2026-04-30", Exception::ShortDay),
            ("2026-05-01", Exception::Holiday),
            ("2026-05-16", Exception::WorkingWeekend),
        ]);
        let norm = |day: &str| calendar.norm(date(day), Duration::minutes(450)).num_minutes();
        assert_eq!(norm("2026-04-29"), 450);
        assert_eq!(norm("2026-04-30"), 390);
        assert_eq!(norm("2026-05-01"), 0);
        assert_eq!(norm("2026-05-02"), 0, "a Saturday");
        assert_eq!(norm("2026-05-16"), 450);
    }

    #[test]
    fn a_day_off_asks_for_nothing_and_a_holiday_goes_by_its_name() {
        let mut calendar = of(&[("2026-05-01", Exception::Holiday)]);
        calendar.unlike.get_mut(&date("2026-05-01")).unwrap().note = Some("May Day".to_string());
        calendar.off.insert(
            date("2026-05-04"),
            TakenOff {
                date: date("2026-05-04"),
                leave: Leave::Sick,
                note: None,
            },
        );
        assert_eq!(calendar.norm(date("2026-05-04"), Duration::hours(8)), Duration::zero());
        let free = |day: &str| calendar.free(date(day)).map(|free| (free.kind, free.words));
        assert_eq!(free("2026-05-04"), Some(("sick", "sick leave".to_string())));
        assert_eq!(free("2026-05-01"), Some(("holiday", "May Day".to_string())));
        assert_eq!(free("2026-05-05"), None);
        assert_eq!(free("2026-05-02"), None, "a weekend needs no reason");
    }

    #[test]
    fn a_leave_is_one_over_the_weekends_and_two_over_a_day_of_work() {
        let mut calendar = of(&[("2026-05-11", Exception::Holiday)]);
        for (day, leave) in [
            ("2026-05-07", Leave::Vacation),
            ("2026-05-08", Leave::Vacation),
            ("2026-05-12", Leave::Vacation), // over a weekend and a holiday
            ("2026-05-14", Leave::Vacation), // the 13th was worked
            ("2026-05-15", Leave::Sick),
        ] {
            let off = TakenOff {
                date: date(day),
                leave,
                note: None,
            };
            calendar.off.insert(off.date, off);
        }
        let leaves: Vec<_> = calendar
            .leaves()
            .iter()
            .map(|leave| (leave.first.date.to_string(), leave.last.to_string(), leave.days))
            .collect();
        let of = |first: &str, last: &str, days| (first.to_string(), last.to_string(), days);
        assert_eq!(
            leaves,
            [
                of("2026-05-07", "2026-05-12", 3),
                of("2026-05-14", "2026-05-14", 1),
                of("2026-05-15", "2026-05-15", 1)
            ]
        );
    }

    #[test]
    fn a_month_ends_on_its_last_day_of_work() {
        let last = |calendar: &Calendar, day: &str| calendar.is_last_worked_of_month(date(day));
        let weekdays = Calendar::default();
        assert!(last(&weekdays, "2026-12-31"), "a Thursday, and December has a month after it");
        assert!(!last(&weekdays, "2026-12-01"));
        assert!(last(&weekdays, "2026-10-30"), "the 31st is a Saturday");
        assert!(!last(&weekdays, "2026-10-31"));

        let mut calendar = of(&[("2026-12-31", Exception::Holiday), ("2026-10-31", Exception::WorkingWeekend)]);
        assert!(last(&calendar, "2026-12-30"));
        assert!(!last(&calendar, "2026-12-31"));
        assert!(!last(&calendar, "2026-10-30"));
        assert!(last(&calendar, "2026-10-31"));

        calendar.off.insert(
            date("2026-12-30"),
            TakenOff {
                date: date("2026-12-30"),
                leave: Leave::Vacation,
                note: None,
            },
        );
        assert!(last(&calendar, "2026-12-29"));
    }

    #[test]
    fn a_holiday_feed_is_its_holidays() {
        let feed = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260514\r\nDTEND;VALUE=DATE:20260516\r\nDESCRIPTION:Public holiday\r\nSUMMARY:Independence\\, bo\r\n th days\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20260214\r\nDESCRIPTION:Observance\\nTo hide observances\r\nSUMMARY:Valentine's Day\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART:20260601T090000Z\r\nSUMMARY:Standup\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nSUMMARY:Christmas\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nSUMMARY:Christmas again\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261226\r\nSUMMARY:A Saturday\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20000101\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:New Year\r\nEND:VEVENT\r\n\
            END:VCALENDAR\r\n";
        let parsed = parse(feed).unwrap();
        assert_eq!(
            said(&parsed),
            [
                ("2026-05-14".to_string(), "holiday", Some("Independence, both days")),
                ("2026-05-15".to_string(), "holiday", Some("Independence, both days")),
                ("2026-12-25".to_string(), "holiday", Some("Christmas")),
            ]
        );
        assert_eq!(parsed.skipped, ["New Year"]);
    }

    #[test]
    fn a_production_calendar_adds_as_well_as_it_takes_away() {
        // May 2026: Saturday the 16th is not among the free days.
        let year = r#"{"year": 2026, "months": [{"month": 5, "days": "1,2,3,8*,9,10,11+,17,23,24,30,31"}], "transitions": []}"#;
        assert_eq!(
            said(&parse(year).unwrap()),
            [
                ("2026-05-01".to_string(), "holiday", None),
                ("2026-05-08".to_string(), "short_day", None),
                ("2026-05-11".to_string(), "holiday", None),
                ("2026-05-16".to_string(), "working_weekend", None),
            ]
        );
    }

    #[test]
    fn a_team_servers_calendar_is_taken_as_it_is() {
        let year = r#"{"year": 2026, "standard_hours": 8, "days": [
            {"date": "2026-11-07", "kind": "working_weekend", "note": "transferred"},
            {"date": "2026-01-01", "kind": "holiday", "note": ""}]}"#;
        assert_eq!(
            said(&parse(year).unwrap()),
            [
                ("2026-01-01".to_string(), "holiday", None),
                ("2026-11-07".to_string(), "working_weekend", Some("transferred")),
            ]
        );
    }

    #[test]
    fn a_file_that_is_no_calendar_says_what_is_wrong() {
        for (text, why) in [
            ("hello", "neither an iCalendar file nor a calendar in JSON"),
            (r#"{"holidays": []}"#, "neither an iCalendar file nor a calendar in JSON"),
            (r#"{"days": [{"date": "2026-01-01", "kind": "party"}]}"#, "'party' is not one of"),
            (
                r#"{"year": 2026, "months": [{"month": 2, "days": "30"}]}"#,
                "'30' is not a day of month 2 of 2026",
            ),
        ] {
            let error = format!("{:#}", parse(text).unwrap_err());
            assert!(error.contains(why), "{text}: {error}");
        }
    }
}
