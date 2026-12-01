//! Reading another tracker's export into time entries.
//!
//! Toggl Track and Clockify both export a detailed report as CSV, one time
//! entry per row, and the columns that matter here are the same in both
//! under nearly the same names: when an entry started and ended, its
//! description, project, task and tags. They differ in the rest - how the
//! duration is written, money, the person's own date and time format - and
//! the rest is what this module reads around.
//!
//! - **Columns by name**, in any order and letter case. A file without a
//!   start date, a start time or an end time is not a time export and is
//!   refused naming the column it lacks; the duration columns are never read,
//!   because the start and the end already say it.
//! - **`,`, `;` or a tab** between fields, whichever the header line uses: a
//!   spreadsheet saving CSV in a European locale writes `;`.
//! - **UTF-8**, with or without a byte order mark, or UTF-16 with one.
//! - **Dates** year first (`2026-11-03`), day first with dots (`03.11.2026`),
//!   and with slashes or dashes in either order (`11/03/2026`, `03/11/2026`).
//!   The order is the one the file's own dates allow - a 25 can only be a
//!   day - and a file whose every date reads both ways is refused, asking
//!   for `--date-order`, rather than guessed at.
//! - **Times** with or without seconds, in 24 hours or with AM/PM.
//!
//! A team's report holds several people; one is chosen with `--user`, by
//! name or email, and a file of several without it is refused with their
//! names. An entry still running and an entry of no length are left out and
//! counted, never guessed at.

use super::Source;
use crate::libs::task::collapse_whitespace;
use anyhow::{Context, Result, anyhow, bail};
use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::BTreeSet;

/// One time entry: a stretch of work with what it was on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub start: NaiveDateTime,
    pub end: NaiveDateTime,
    /// What the entry says was done; may be empty.
    pub description: String,
    pub project: String,
    /// The tracker's own task, a level below the project; may be empty.
    pub task: String,
    pub tags: Vec<String>,
}

/// Which number comes first in a date written with slashes or dashes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOrder {
    /// `03/11/2026` is November 3.
    DayFirst,
    /// `11/03/2026` is November 3.
    MonthFirst,
}

/// What the person told the import about the file.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Whose entries to take from a team's report: a name or an email.
    pub user: Option<String>,
    /// The order of a date's numbers, for a file whose dates read both ways.
    pub date_order: Option<DateOrder>,
}

/// An export, read.
#[derive(Debug, Clone)]
pub struct Export {
    pub source: Source,
    /// In the order of the file.
    pub entries: Vec<Entry>,
    /// Entries left out because they have no end yet.
    pub running: usize,
    /// Entries left out because they end where, or before, they start.
    pub empty: usize,
    /// Whose entries these are, when the file names a person.
    pub person: Option<String>,
}

/// Turns the bytes of a file into text, or says why they are not text kasl reads.
pub fn decode(bytes: &[u8]) -> Result<String> {
    if let Some((encoding, bom)) = encoding_rs::Encoding::for_bom(bytes) {
        let (text, had_errors) = encoding.decode_without_bom_handling(&bytes[bom..]);
        if had_errors {
            bail!("the file is not {} text throughout", encoding.name());
        }
        return Ok(text.into_owned());
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| anyhow!("the file is not UTF-8 text: save it as \"CSV UTF-8\" and import that"))
}

/// The header names a column may go by, lowercased.
const START_DATE: &[&str] = &["start date"];
const START_TIME: &[&str] = &["start time"];
const END_DATE: &[&str] = &["end date"];
const END_TIME: &[&str] = &["end time"];
const DESCRIPTION: &[&str] = &["description"];
const PROJECT: &[&str] = &["project"];
const TASK: &[&str] = &["task"];
const TAGS: &[&str] = &["tags"];
const USER: &[&str] = &["user", "member"];
const EMAIL: &[&str] = &["email"];

/// Where each column is in a row.
struct Columns {
    start_date: usize,
    start_time: usize,
    end_date: Option<usize>,
    end_time: usize,
    description: Option<usize>,
    project: Option<usize>,
    task: Option<usize>,
    tags: Option<usize>,
    user: Option<usize>,
    email: Option<usize>,
}

impl Columns {
    fn find(headers: &[String]) -> Result<Columns> {
        let optional = |names: &[&str]| headers.iter().position(|header| names.contains(&header.as_str()));
        let required = |names: &[&str]| {
            optional(names).ok_or_else(|| {
                anyhow!(
                    "this is not a Toggl Track or Clockify export: it has no \"{}\" column. \
                     Export the Detailed report as CSV - in either tracker it is under Reports",
                    title_case(names[0])
                )
            })
        };
        Ok(Columns {
            start_date: required(START_DATE)?,
            start_time: required(START_TIME)?,
            end_date: optional(END_DATE),
            end_time: required(END_TIME)?,
            description: optional(DESCRIPTION),
            project: optional(PROJECT),
            task: optional(TASK),
            tags: optional(TAGS),
            user: optional(USER),
            email: optional(EMAIL),
        })
    }
}

fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Which tracker wrote the header, by the columns only one of them has.
///
/// Clockify writes its durations as `Duration (h)` and `Duration (decimal)`
/// and its money as `Billable Rate (USD)`; Toggl Track writes one plain
/// `Duration`. A file with neither is some other tracker's, and is refused
/// rather than read on the hope that its columns mean the same.
fn source(headers: &[String]) -> Result<Source> {
    let clockify = headers
        .iter()
        .any(|header| header.starts_with("duration (") || header.starts_with("billable rate") || header.starts_with("billable amount"));
    if clockify {
        Ok(Source::Clockify)
    } else if headers.iter().any(|header| header == "duration") {
        Ok(Source::Toggl)
    } else {
        bail!("this is not a Toggl Track or Clockify export: it has no duration column of either")
    }
}

/// The separator the header line uses; a comma when it is undecided.
fn delimiter(text: &str) -> u8 {
    let header = text.lines().next().unwrap_or_default();
    // `max_by_key` keeps the last of equals, so the comma goes last to win a tie.
    b"\t;,"
        .iter()
        .copied()
        .max_by_key(|separator| header.bytes().filter(|byte| byte == separator).count())
        .unwrap_or(b',')
}

/// A row as text, before any of it is read as a date or a time.
struct Row {
    line: u64,
    start_date: String,
    start_time: String,
    end_date: String,
    end_time: String,
    description: String,
    project: String,
    task: String,
    tags: String,
    user: String,
    email: String,
}

impl Row {
    /// Whether the row is the entry of `wanted`, by name or by email.
    fn belongs_to(&self, wanted: &str) -> bool {
        let wanted = wanted.trim().to_lowercase();
        self.user.to_lowercase() == wanted || self.email.to_lowercase() == wanted
    }

    /// The person the row names: the user's name, or the email when there is no name.
    fn person(&self) -> Option<&str> {
        [self.user.as_str(), self.email.as_str()].into_iter().find(|name| !name.is_empty())
    }
}

/// Reads an export's text into entries.
pub fn read(text: &str, options: &Options) -> Result<Export> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter(text))
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());

    let headers: Vec<String> = reader
        .headers()
        .context("cannot read the header line")?
        .iter()
        .map(|header| collapse_whitespace(header.trim_start_matches('\u{feff}')).to_lowercase())
        .collect();
    let columns = Columns::find(&headers)?;
    let source = source(&headers)?;

    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.context("cannot read the file as CSV")?;
        if record.iter().all(str::is_empty) {
            continue;
        }
        let cell = |at: Option<usize>| at.and_then(|at| record.get(at)).unwrap_or_default().to_string();
        rows.push(Row {
            line: record.position().map_or(0, |position| position.line()),
            start_date: cell(Some(columns.start_date)),
            start_time: cell(Some(columns.start_time)),
            end_date: cell(columns.end_date),
            end_time: cell(Some(columns.end_time)),
            description: collapse_whitespace(&cell(columns.description)),
            project: collapse_whitespace(&cell(columns.project)),
            task: collapse_whitespace(&cell(columns.task)),
            tags: cell(columns.tags),
            user: collapse_whitespace(&cell(columns.user)),
            email: cell(columns.email),
        });
    }

    let rows = whose(rows, options.user.as_deref())?;
    let person = rows.iter().find_map(|row| row.person().map(str::to_string));

    let dates = rows
        .iter()
        .flat_map(|row| [row.start_date.as_str(), row.end_date.as_str()])
        .filter(|date| !date.is_empty());
    let order = date_order(dates, options.date_order)?;

    let mut export = Export {
        source,
        entries: Vec::new(),
        running: 0,
        empty: 0,
        person,
    };
    for row in &rows {
        match entry(row, order).with_context(|| format!("line {}", row.line))? {
            Read::Entry(entry) => export.entries.push(entry),
            Read::Running => export.running += 1,
            Read::Empty => export.empty += 1,
        }
    }
    Ok(export)
}

/// Keeps the rows of one person: the one named, or the only one there is.
fn whose(rows: Vec<Row>, wanted: Option<&str>) -> Result<Vec<Row>> {
    let people: BTreeSet<&str> = rows.iter().filter_map(Row::person).collect();
    match wanted {
        Some(wanted) => {
            let listed = people.iter().copied().collect::<Vec<_>>().join(", ");
            let kept: Vec<Row> = rows.into_iter().filter(|row| row.belongs_to(wanted)).collect();
            if kept.is_empty() {
                if listed.is_empty() {
                    bail!("the file names nobody, so there is no \"{wanted}\" to choose: import it without --user");
                }
                bail!("the file has no entries of \"{wanted}\"; it has the entries of: {listed}");
            }
            Ok(kept)
        }
        None if people.len() > 1 => {
            let listed = people.iter().copied().collect::<Vec<_>>().join(", ");
            bail!(
                "the file holds the entries of {} people - {listed}; choose yours with --user NAME or --user EMAIL",
                people.len()
            )
        }
        None => Ok(rows),
    }
}

/// A date's three numbers, before the order of the first two is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Parts {
    /// `2026-11-03`: year, month, day.
    YearFirst(i32, u32, u32),
    /// `03.11.2026`: day, month, year.
    DayFirst(u32, u32, i32),
    /// `03/11/2026` or `03-11-2026`: two numbers in either order, then the year.
    Either(u32, u32, i32),
}

fn parts(text: &str) -> Result<Parts> {
    let unreadable = || anyhow!("\"{text}\" is not a date kasl reads: it reads 2026-11-03, 03.11.2026, 11/03/2026 and 03/11/2026");
    let separator = text.chars().find(|c| matches!(c, '-' | '/' | '.')).ok_or_else(unreadable)?;
    let numbers: Vec<&str> = text.split(separator).collect();
    let [first, second, third] = numbers.as_slice() else {
        return Err(unreadable());
    };
    if [first, second, third]
        .iter()
        .any(|number| number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(unreadable());
    }
    let number = |text: &str| text.parse::<u32>().map_err(|_| unreadable());
    if first.len() == 4 {
        Ok(Parts::YearFirst(number(first)? as i32, number(second)?, number(third)?))
    } else if third.len() == 4 {
        let year = number(third)? as i32;
        Ok(if separator == '.' {
            Parts::DayFirst(number(first)?, number(second)?, year)
        } else {
            Parts::Either(number(first)?, number(second)?, year)
        })
    } else {
        Err(unreadable())
    }
}

/// The order the file's dates are written in, when it matters.
///
/// `None` when no date needs it: every date is year first or dotted, or
/// reads the same both ways (`03/03/2026`).
fn date_order<'a>(dates: impl Iterator<Item = &'a str>, asked: Option<DateOrder>) -> Result<Option<DateOrder>> {
    let mut day_first: Option<&str> = None;
    let mut month_first: Option<&str> = None;
    let mut either: Option<&str> = None;
    for date in dates {
        if let Parts::Either(first, second, _) = parts(date)? {
            if first > 12 {
                day_first.get_or_insert(date);
            }
            if second > 12 {
                month_first.get_or_insert(date);
            }
            if first != second {
                either.get_or_insert(date);
            }
        }
    }
    let flag = |order: DateOrder| match order {
        DateOrder::DayFirst => "dmy",
        DateOrder::MonthFirst => "mdy",
    };
    match (day_first, month_first) {
        (Some(day), Some(month)) => bail!("the dates in the file read neither day first nor month first: it has both {day} and {month}"),
        (Some(day), None) => match asked {
            Some(DateOrder::MonthFirst) => bail!("--date-order mdy does not fit the file: {day} has no such month"),
            _ => Ok(Some(DateOrder::DayFirst)),
        },
        (None, Some(month)) => match asked {
            Some(DateOrder::DayFirst) => bail!("--date-order dmy does not fit the file: {month} has no such month"),
            _ => Ok(Some(DateOrder::MonthFirst)),
        },
        (None, None) => match (either, asked) {
            (None, _) => Ok(None),
            (Some(_), Some(order)) => Ok(Some(order)),
            (Some(date), None) => bail!(
                "every date in the file reads both ways - {date} is a day of either month - so say which comes first: \
                 --date-order {} (day first) or --date-order {} (month first)",
                flag(DateOrder::DayFirst),
                flag(DateOrder::MonthFirst)
            ),
        },
    }
}

fn date(text: &str, order: Option<DateOrder>) -> Result<NaiveDate> {
    let (year, month, day) = match parts(text)? {
        Parts::YearFirst(year, month, day) => (year, month, day),
        Parts::DayFirst(day, month, year) => (year, month, day),
        Parts::Either(first, second, year) => match order {
            Some(DateOrder::MonthFirst) => (year, first, second),
            // `None` only when both numbers are the same.
            Some(DateOrder::DayFirst) | None => (year, second, first),
        },
    };
    NaiveDate::from_ymd_opt(year, month, day).ok_or_else(|| anyhow!("\"{text}\" is not a day of the calendar"))
}

fn time(text: &str) -> Result<NaiveTime> {
    let unreadable = || anyhow!("\"{text}\" is not a time kasl reads: it reads 14:05, 14:05:30 and 2:05 PM");
    let lower = text.trim().to_lowercase();
    let (clock, afternoon) = [("a.m.", false), ("am", false), ("p.m.", true), ("pm", true)]
        .into_iter()
        .find_map(|(suffix, afternoon)| lower.strip_suffix(suffix).map(|clock| (clock.trim(), Some(afternoon))))
        .unwrap_or((lower.as_str(), None));
    let numbers: Vec<u32> = clock
        .split(':')
        .map(|number| number.parse::<u32>().map_err(|_| unreadable()))
        .collect::<Result<_>>()?;
    let (hour, minute, second) = match numbers.as_slice() {
        [hour, minute] => (*hour, *minute, 0),
        [hour, minute, second] => (*hour, *minute, *second),
        _ => return Err(unreadable()),
    };
    let hour = match afternoon {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return Err(unreadable()),
        Some(afternoon) => hour % 12 + if afternoon { 12 } else { 0 },
    };
    NaiveTime::from_hms_opt(hour, minute, second).ok_or_else(unreadable)
}

/// What one row turned out to be.
enum Read {
    Entry(Entry),
    /// No end yet: the timer was still running when the report was made.
    Running,
    /// No length, or less than none.
    Empty,
}

fn entry(row: &Row, order: Option<DateOrder>) -> Result<Read> {
    if row.start_date.is_empty() || row.start_time.is_empty() {
        bail!("the entry has no start");
    }
    let started_on = date(&row.start_date, order)?;
    let start = started_on.and_time(time(&row.start_time)?);
    if row.end_time.is_empty() {
        return Ok(Read::Running);
    }
    let end_time = time(&row.end_time)?;
    let end = if row.end_date.is_empty() {
        // Without an end date an end earlier than the start is past midnight.
        let end = started_on.and_time(end_time);
        if end < start { end + Duration::days(1) } else { end }
    } else {
        date(&row.end_date, order)?.and_time(end_time)
    };
    if end <= start {
        return Ok(Read::Empty);
    }

    let mut tags: Vec<String> = Vec::new();
    for tag in row.tags.split(',').map(collapse_whitespace) {
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    Ok(Read::Entry(Entry {
        start,
        end,
        description: row.description.clone(),
        project: row.project.clone(),
        task: row.task.clone(),
        tags,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(date: &str, time: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M:%S").unwrap()
    }

    fn read_ok(text: &str) -> Export {
        read(text, &Options::default()).unwrap_or_else(|error| panic!("{error:#}"))
    }

    fn read_err(text: &str, options: &Options) -> String {
        format!("{:#}", read(text, options).unwrap_err())
    }

    const TOGGL: &str = "User,Email,Client,Project,Task,Description,Billable,Start date,Start time,End date,End time,Duration,Tags,Amount ()
Ann Lee,ann@example.com,Acme,Website,,Fix the login form,No,2026-11-03,09:12:00,2026-11-03,10:40:00,01:28:00,\"frontend, bug\",
Ann Lee,ann@example.com,Acme,Website,,Code review,No,2026-11-03,10:41:00,2026-11-03,11:30:00,00:49:00,,
";

    #[test]
    fn a_toggl_export_reads_into_entries() {
        let export = read_ok(TOGGL);
        assert_eq!(export.source, Source::Toggl);
        assert_eq!(export.person.as_deref(), Some("Ann Lee"));
        assert_eq!(export.entries.len(), 2);
        let first = &export.entries[0];
        assert_eq!(first.start, at("2026-11-03", "09:12:00"));
        assert_eq!(first.end, at("2026-11-03", "10:40:00"));
        assert_eq!(first.description, "Fix the login form");
        assert_eq!(first.project, "Website");
        assert_eq!(first.tags, ["frontend", "bug"]);
        assert!(export.entries[1].tags.is_empty());
    }

    #[test]
    fn a_clockify_export_with_a_bom_month_first_dates_and_am_pm_reads() {
        let text = "\u{feff}\"Project\",\"Client\",\"Description\",\"Task\",\"User\",\"Group\",\"Email\",\"Tags\",\"Billable\",\"Start Date\",\"Start Time\",\"End Date\",\"End Time\",\"Duration (h)\",\"Duration (decimal)\",\"Billable Rate (USD)\",\"Billable Amount (USD)\"
\"Backend\",\"\",\"Retry uploads\",\"\",\"Sam Roe\",\"\",\"sam@example.com\",\"api\",\"No\",\"11/25/2026\",\"09:05:00 AM\",\"11/25/2026\",\"12:30:00 PM\",\"03:25:00\",\"3.42\",\"0.00\",\"0.00\"
\"Backend\",\"\",\"Retry uploads\",\"\",\"Sam Roe\",\"\",\"sam@example.com\",\"api\",\"No\",\"11/25/2026\",\"01:15:00 PM\",\"11/25/2026\",\"05:45:00 PM\",\"04:30:00\",\"4.50\",\"0.00\",\"0.00\"
";
        let export = read_ok(text);
        assert_eq!(export.source, Source::Clockify);
        assert_eq!(export.entries[0].start, at("2026-11-25", "09:05:00"));
        assert_eq!(export.entries[0].end, at("2026-11-25", "12:30:00"));
        assert_eq!(export.entries[1].start, at("2026-11-25", "13:15:00"));
        assert_eq!(export.entries[1].end, at("2026-11-25", "17:45:00"));
    }

    #[test]
    fn semicolons_and_dotted_dates_from_a_european_spreadsheet_read() {
        let text = "Project;Description;Start date;Start time;End date;End time;Duration;Tags
Website;Fix the login form;03.11.2026;9:12;03.11.2026;10:40;01:28:00;
";
        let export = read_ok(text);
        assert_eq!(export.entries[0].start, at("2026-11-03", "09:12:00"));
        assert_eq!(export.entries[0].end, at("2026-11-03", "10:40:00"));
    }

    #[test]
    fn the_order_of_slashed_dates_is_the_one_the_file_allows() {
        let header = "Description,Start date,Start time,End date,End time,Duration\n";
        let day_first = format!("{header}A,03/11/2026,09:00,03/11/2026,10:00,01:00:00\nB,25/11/2026,09:00,25/11/2026,10:00,01:00:00\n");
        let export = read_ok(&day_first);
        assert_eq!(export.entries[0].start.date(), NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());

        let month_first = format!("{header}A,11/03/2026,09:00,11/03/2026,10:00,01:00:00\nB,11/25/2026,09:00,11/25/2026,10:00,01:00:00\n");
        let export = read_ok(&month_first);
        assert_eq!(export.entries[0].start.date(), NaiveDate::from_ymd_opt(2026, 11, 3).unwrap());
    }

    #[test]
    fn dates_that_read_both_ways_are_asked_about_not_guessed() {
        let text = "Description,Start date,Start time,End date,End time,Duration\nA,03/11/2026,09:00,03/11/2026,10:00,01:00:00\n";
        let said = read_err(text, &Options::default());
        assert!(said.contains("--date-order dmy"), "{said}");

        let options = Options {
            date_order: Some(DateOrder::MonthFirst),
            ..Options::default()
        };
        let export = read(text, &options).unwrap();
        assert_eq!(export.entries[0].start.date(), NaiveDate::from_ymd_opt(2026, 3, 11).unwrap());

        // A day the same in both readings needs no answer.
        let same = "Description,Start date,Start time,End date,End time,Duration\nA,03/03/2026,09:00,03/03/2026,10:00,01:00:00\n";
        assert_eq!(read_ok(same).entries.len(), 1);
    }

    #[test]
    fn an_order_the_file_contradicts_is_refused() {
        let text = "Description,Start date,Start time,End date,End time,Duration\nA,25/11/2026,09:00,25/11/2026,10:00,01:00:00\n";
        let options = Options {
            date_order: Some(DateOrder::MonthFirst),
            ..Options::default()
        };
        assert!(read_err(text, &options).contains("does not fit"));
    }

    #[test]
    fn a_team_report_needs_the_person_named() {
        let text = "User,Email,Description,Start date,Start time,End date,End time,Duration
Ann Lee,ann@example.com,A,2026-11-03,09:00:00,2026-11-03,10:00:00,01:00:00
Sam Roe,sam@example.com,B,2026-11-03,09:30:00,2026-11-03,11:00:00,01:30:00
";
        let said = read_err(text, &Options::default());
        assert!(said.contains("2 people") && said.contains("Ann Lee") && said.contains("Sam Roe"), "{said}");

        let by_email = Options {
            user: Some("SAM@example.com".into()),
            ..Options::default()
        };
        let export = read(text, &by_email).unwrap();
        assert_eq!(export.entries.len(), 1);
        assert_eq!(export.entries[0].description, "B");
        assert_eq!(export.person.as_deref(), Some("Sam Roe"));

        let nobody = Options {
            user: Some("Kim".into()),
            ..Options::default()
        };
        assert!(read_err(text, &nobody).contains("no entries of \"Kim\""));
    }

    #[test]
    fn running_and_empty_entries_are_counted_not_imported() {
        let text = "Description,Start date,Start time,End date,End time,Duration
Running,2026-11-03,09:00:00,,,
Nothing,2026-11-03,10:00:00,2026-11-03,10:00:00,00:00:00
Real,2026-11-03,11:00:00,2026-11-03,12:00:00,01:00:00
";
        let export = read_ok(text);
        assert_eq!((export.entries.len(), export.running, export.empty), (1, 1, 1));
    }

    #[test]
    fn an_entry_past_midnight_ends_the_next_day() {
        let with_end_date = "Description,Start date,Start time,End date,End time,Duration\nLate,2026-11-03,23:30:00,2026-11-04,00:45:00,01:15:00\n";
        assert_eq!(read_ok(with_end_date).entries[0].end, at("2026-11-04", "00:45:00"));
        let without = "Description,Start date,Start time,End time,Duration\nLate,2026-11-03,23:30:00,00:45:00,01:15:00\n";
        assert_eq!(read_ok(without).entries[0].end, at("2026-11-04", "00:45:00"));
    }

    #[test]
    fn a_file_that_is_no_time_export_says_what_it_lacks() {
        let summary = "Project,Duration\nWebsite,12:00:00\n";
        let said = read_err(summary, &Options::default());
        assert!(said.contains("\"Start date\""), "{said}");
        let other = "Description,Start date,Start time,End date,End time,Hours\nA,2026-11-03,09:00,2026-11-03,10:00,1\n";
        assert!(read_err(other, &Options::default()).contains("not a Toggl Track or Clockify export"));
    }

    #[test]
    fn a_bad_cell_is_named_with_its_line() {
        let text = "Description,Start date,Start time,End date,End time,Duration\nA,2026-11-03,09:00,2026-11-03,10:00,01:00:00\nB,2026-13-40,09:00,2026-13-40,10:00,01:00:00\n";
        let said = read_err(text, &Options::default());
        assert!(said.contains("line 3") && said.contains("2026-13-40"), "{said}");
    }

    #[test]
    fn times_read_in_every_spelling_the_trackers_use() {
        assert_eq!(time("09:05").unwrap(), NaiveTime::from_hms_opt(9, 5, 0).unwrap());
        assert_eq!(time("9:05:30").unwrap(), NaiveTime::from_hms_opt(9, 5, 30).unwrap());
        assert_eq!(time("12:10 AM").unwrap(), NaiveTime::from_hms_opt(0, 10, 0).unwrap());
        assert_eq!(time("12:10 pm").unwrap(), NaiveTime::from_hms_opt(12, 10, 0).unwrap());
        assert_eq!(time("2:05 p.m.").unwrap(), NaiveTime::from_hms_opt(14, 5, 0).unwrap());
        assert!(time("13:00 PM").is_err());
        assert!(time("noon").is_err());
    }

    #[test]
    fn text_is_utf8_or_carries_a_bom() {
        assert_eq!(decode("Zoë".as_bytes()).unwrap(), "Zoë");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("Zoë".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(decode(&utf16).unwrap(), "Zoë");
        assert!(decode(&[0x5A, 0x6F, 0xEB]).unwrap_err().to_string().contains("CSV UTF-8"));
    }
}
