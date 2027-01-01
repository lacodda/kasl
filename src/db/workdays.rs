//! Workday records: one row per calendar date, start and optional end.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::workdays::Workdays;
//! use chrono::Local;
//!
//! let mut workdays = Workdays::new()?;
//! let today = Local::now().date_naive();
//!
//! workdays.insert_start(today)?;
//! workdays.update_end(today, Some(chrono::Local::now().naive_local()))?; // errors when the day was never started
//! # Ok(())
//! # }
//! ```

use crate::{
    db::{db::Db, pauses::stamp},
    libs::messages::Message,
    msg_error_anyhow,
};
use anyhow::{Context, Result};
use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension};

const SCHEMA_WORKDAYS: &str = "CREATE TABLE IF NOT EXISTS workdays (
    id INTEGER PRIMARY KEY,
    date DATE NOT NULL UNIQUE,
    start TIMESTAMP NOT NULL,
    end TIMESTAMP
);";

const INSERT_START: &str = "INSERT INTO workdays (date, start) VALUES (?1, datetime(CURRENT_TIMESTAMP, 'localtime'))";
const SELECT_BY_DATE: &str = "SELECT id, date, start, end FROM workdays WHERE date = ?1";
/// Compared as text, like [`SELECT_RECORDED_DATES`]: `YYYY-MM-DD` sorts as the dates it spells.
const SELECT_LAST_BEFORE: &str = "SELECT id, date, start, end FROM workdays WHERE date < ?1 ORDER BY date DESC LIMIT 1";
const SELECT_BY_RANGE: &str = "SELECT id, date, start, end FROM workdays WHERE date >= ?1 AND date <= ?2 ORDER BY date";
/// Every recorded date, oldest first, optionally bounded on either side.
///
/// The bounds are compared as text because `date` is stored as `YYYY-MM-DD`,
/// which sorts and compares identically to the dates it spells. A NULL bound
/// means "no bound on this side", so one statement answers a range, an open
/// end, and the whole history without branching in SQL.
const SELECT_RECORDED_DATES: &str = "SELECT date FROM workdays
    WHERE (?1 IS NULL OR date >= ?1) AND (?2 IS NULL OR date <= ?2)
    ORDER BY date";

const UPDATE_START: &str = "UPDATE workdays SET start = ?1 WHERE date = ?2";
const UPDATE_END_TIME: &str = "UPDATE workdays SET end = ?1 WHERE date = ?2";
const UNSET_END_TIME: &str = "UPDATE workdays SET end = NULL WHERE date = ?1";

/// One day's work session. Timestamps are local time; `end: None` means the
/// session is still open.
#[derive(Debug, Clone)]
pub struct Workday {
    /// Database primary key.
    pub id: i32,

    /// Calendar date; unique per row.
    pub date: NaiveDate,

    /// When the session began.
    pub start: NaiveDateTime,

    /// When the session ended; `None` while it is open.
    pub end: Option<NaiveDateTime>,
}

/// One `SELECT id, date, start, end` row.
///
/// The moments are read through rusqlite's own conversion, which takes the
/// `YYYY-MM-DD HH:MM:SS` kasl writes and also a fraction of a second or a `T`
/// separator - what a row edited by hand or written by another tool holds. A
/// value that is none of these is an error naming the column, never a panic:
/// a reader that dies on one row takes the MCP session down with it.
fn workday_from_row(row: &rusqlite::Row) -> rusqlite::Result<Workday> {
    Ok(Workday {
        id: row.get(0)?,
        date: row.get(1)?,
        start: row.get(2)?,
        end: row.get(3)?,
    })
}

/// Workday table access.
pub struct Workdays {
    pub conn: Connection,
}

impl Workdays {
    /// Opens the database and ensures the workdays table exists.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::db::workdays::Workdays;
    ///
    /// let mut workdays = Workdays::new()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Result<Self> {
        let db = Db::new()?;
        db.conn.execute(SCHEMA_WORKDAYS, [])?;
        Ok(Workdays { conn: db.conn })
    }

    /// Starts a workday at the current time; a no-op if the date already has
    /// one, so repeated calls from the monitor are safe.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::Local;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    /// let today = Local::now().date_naive();
    /// workdays.insert_start(today)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn insert_start(&mut self, date: NaiveDate) -> Result<()> {
        let date_str = date.format("%Y-%m-%d").to_string();
        if self.fetch(date)?.is_none() {
            self.conn.execute(INSERT_START, [&date_str])?;
        }
        Ok(())
    }

    /// Starts a workday at a moment that has passed; a no-op if the date
    /// already has one.
    pub fn insert_start_at(&mut self, date: NaiveDate, start: NaiveDateTime) -> Result<()> {
        self.conn
            .execute("INSERT OR IGNORE INTO workdays (date, start) VALUES (?1, ?2)", [date.to_string(), stamp(start)])
            .with_context(|| format!("cannot begin {date}"))?;
        Ok(())
    }

    /// Fetches the workday for a date, or `None` if the date has none.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::Local;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    /// let today = Local::now().date_naive();
    ///
    /// if let Some(workday) = workdays.fetch(today)? {
    ///     println!("Work started at: {}", workday.start);
    ///     if let Some(end_time) = workday.end {
    ///         println!("Work ended at: {}", end_time);
    ///     } else {
    ///         println!("Work session is still active");
    ///     }
    /// } else {
    ///     println!("No work session recorded for today");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn fetch(&mut self, date: NaiveDate) -> Result<Option<Workday>> {
        let date_str = date.format("%Y-%m-%d").to_string();

        let workday = self
            .conn
            .query_row(SELECT_BY_DATE, [&date_str], workday_from_row)
            .optional()
            .with_context(|| format!("cannot read the workday of {date_str}"))?;

        Ok(workday)
    }

    /// The last workday before `date`, however long ago; `None` at the
    /// beginning of the record.
    pub fn last_before(&self, date: NaiveDate) -> Result<Option<Workday>> {
        self.conn
            .query_row(SELECT_LAST_BEFORE, [date.to_string()], workday_from_row)
            .optional()
            .with_context(|| format!("cannot read the workday before {date}"))
    }

    /// Fetches every workday in the calendar month containing `date`.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::Local;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    /// let current_month = Local::now().date_naive();
    ///
    /// let monthly_workdays = workdays.fetch_month(current_month)?;
    /// println!("Found {} workdays this month", monthly_workdays.len());
    ///
    /// for workday in monthly_workdays {
    ///     if let Some(end_time) = workday.end {
    ///         let duration = end_time - workday.start;
    ///         println!("Date: {}, Duration: {:?}", workday.date, duration);
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn fetch_month(&mut self, date: NaiveDate) -> Result<Vec<Workday>> {
        let (first, last) = crate::libs::summary::month_bounds(date);
        self.fetch_range(first, last)
    }

    /// Fetches every workday from `from` to `to`, both included, in date order.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::NaiveDate;
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let monday = NaiveDate::from_ymd_opt(2026, 10, 19).unwrap();
    /// let sunday = NaiveDate::from_ymd_opt(2026, 10, 25).unwrap();
    /// let week = Workdays::new()?.fetch_range(monday, sunday)?;
    /// println!("{} days recorded this week", week.len());
    /// # Ok(())
    /// # }
    /// ```
    pub fn fetch_range(&mut self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Workday>> {
        let from = from.format("%Y-%m-%d").to_string();
        let to = to.format("%Y-%m-%d").to_string();

        let mut stmt = self.conn.prepare(SELECT_BY_RANGE)?;
        let workdays = stmt
            .query_map([&from, &to], workday_from_row)?
            .collect::<rusqlite::Result<Vec<Workday>>>()
            .with_context(|| format!("cannot read the workdays from {from} to {to}"))?;

        Ok(workdays)
    }

    /// Sets the day's start to a specific timestamp; errors if the date has
    /// no workday.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::{Local, NaiveDateTime};
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    /// let today = Local::now().date_naive();
    ///
    /// let corrected_start = NaiveDateTime::parse_from_str(
    ///     &format!("{} 09:00:00", today.format("%Y-%m-%d")),
    ///     "%Y-%m-%d %H:%M:%S"
    /// )?;
    ///
    /// workdays.update_start(today, corrected_start)?;
    /// # Ok(())
    /// # }
    /// ```
    /// The dates that actually have a workday, oldest first.
    ///
    /// `from` and `to` are inclusive, and either may be left open: with both
    /// open this is the whole history the database holds.
    ///
    /// One query rather than a `fetch` per calendar day, because the caller
    /// that wants this is backfill, and walking a year of calendar to find
    /// two hundred workdays asks the database three hundred and sixty five
    /// questions to which it already knows the whole answer.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    ///
    /// // Everything ever recorded on this machine.
    /// let all = workdays.recorded_dates(None, None)?;
    /// println!("{} days recorded", all.len());
    /// # Ok(())
    /// # }
    /// ```
    pub fn recorded_dates(&mut self, from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<Vec<NaiveDate>> {
        let from = from.map(|date| date.format("%Y-%m-%d").to_string());
        let to = to.map(|date| date.format("%Y-%m-%d").to_string());

        let mut stmt = self.conn.prepare(SELECT_RECORDED_DATES)?;
        let dates = stmt
            .query_map(rusqlite::params![from, to], |row| row.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;

        dates
            .into_iter()
            .map(|text| {
                NaiveDate::parse_from_str(&text, "%Y-%m-%d")
                    .map_err(|error| anyhow::anyhow!("the workdays table holds '{}', which is not a date: {}", text, error))
            })
            .collect()
    }

    /// The day the record begins; `None` while it is empty.
    pub fn first_recorded(&self) -> Result<Option<NaiveDate>> {
        Ok(self.conn.query_row("SELECT MIN(date) FROM workdays", [], |row| row.get(0))?)
    }

    pub fn update_start(&mut self, date: NaiveDate, new_start: NaiveDateTime) -> Result<()> {
        let date_str = date.format("%Y-%m-%d").to_string();
        let start_str = new_start.format("%Y-%m-%d %H:%M:%S").to_string();

        let affected = self.conn.execute(UPDATE_START, [&start_str, &date_str])?;

        if affected == 0 {
            return Err(msg_error_anyhow!(Message::WorkdayUpdateFailed));
        }

        Ok(())
    }

    /// Sets the day's end to a specific timestamp, or reopens the day with
    /// `None`; errors if the date has no workday.
    ///
    /// ```rust,no_run
    /// # use kasl::db::workdays::Workdays;
    /// use chrono::{Local, NaiveDateTime};
    ///
    /// # fn main() -> anyhow::Result<()> {
    /// let mut workdays = Workdays::new()?;
    /// let today = Local::now().date_naive();
    ///
    /// let end_time = NaiveDateTime::parse_from_str(
    ///     &format!("{} 17:30:00", today.format("%Y-%m-%d")),
    ///     "%Y-%m-%d %H:%M:%S"
    /// )?;
    /// workdays.update_end(today, Some(end_time))?;
    ///
    /// // Reopen the day
    /// workdays.update_end(today, None)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn update_end(&mut self, date: NaiveDate, new_end: Option<NaiveDateTime>) -> Result<()> {
        let date_str = date.format("%Y-%m-%d").to_string();
        let end_str = new_end.map(|e| e.format("%Y-%m-%d %H:%M:%S").to_string());

        let affected = match end_str {
            Some(end) => self.conn.execute(UPDATE_END_TIME, [&end, &date_str])?,
            None => self.conn.execute(UNSET_END_TIME, [&date_str])?,
        };

        if affected == 0 {
            return Err(msg_error_anyhow!(Message::WorkdayUpdateFailed));
        }

        Ok(())
    }
}
