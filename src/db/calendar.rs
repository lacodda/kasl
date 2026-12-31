//! The dates that are not what their weekday says: the holidays and moved days
//! of the calendar somebody imported, and the days a person took off.
//!
//! Two tables because they are two people's words. A calendar is replaced
//! whole, year by year, when a corrected one arrives; nobody's vacation goes
//! with it.

use crate::db::db::Db;
use crate::libs::calendar::{Exception, Leave, TakenOff, Unlike};
use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, params};
use std::collections::BTreeSet;

pub(crate) const SCHEMA_CALENDAR_DAYS: &str = "CREATE TABLE IF NOT EXISTS calendar_days (
    date TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    note TEXT
)";

/// `kind` is `work` for a day off taken back after a team server may have
/// heard of it: the server is told the day is owed again.
pub(crate) const SCHEMA_DAYS_OFF: &str = "CREATE TABLE IF NOT EXISTS days_off (
    date TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    note TEXT
)";

/// The kind of a day off taken back.
const BACK_TO_WORK: &str = "work";

/// Access to the calendar and the days off.
pub struct CalendarDays {
    conn: Connection,
}

impl CalendarDays {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// The calendar's exceptions from `from` to `to`, both included.
    pub fn exceptions(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<Unlike>> {
        self.read("calendar_days", from, to, |date, kind, note| {
            Exception::parse(kind).map(|kind| Unlike { date, kind, note })
        })
    }

    /// The days off from `from` to `to`, both included.
    pub fn taken_off(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<TakenOff>> {
        self.read("days_off", from, to, |date, kind, note| {
            Leave::parse(kind).map(|leave| TakenOff { date, leave, note })
        })
    }

    /// The day off on `date`, if it is one.
    pub fn off(&self, date: NaiveDate) -> Result<Option<TakenOff>> {
        Ok(self.taken_off(date, date)?.pop())
    }

    /// Whether `date` was a day off, and is one no more.
    pub fn taken_back(&self, date: NaiveDate) -> Result<bool> {
        let kinds = self.read("days_off", date, date, |_, kind, _| (kind == BACK_TO_WORK).then_some(()))?;
        Ok(!kinds.is_empty())
    }

    /// Rows of one of the two tables; one whose kind a later kasl wrote is
    /// passed over.
    fn read<T>(&self, table: &str, from: NaiveDate, to: NaiveDate, row_as: impl Fn(NaiveDate, &str, Option<String>) -> Option<T>) -> Result<Vec<T>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT date, kind, note FROM {table} WHERE date BETWEEN ?1 AND ?2 ORDER BY date"))?;
        let rows = stmt.query_map(params![from, to], |row| {
            Ok((row.get::<_, NaiveDate>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        })?;
        let mut days = Vec::new();
        for row in rows {
            let (date, kind, note) = row.with_context(|| format!("cannot read {table}"))?;
            days.extend(row_as(date, &kind, note));
        }
        Ok(days)
    }

    /// Marks each date as off.
    pub fn take_off(&mut self, dates: &[NaiveDate], leave: Leave, note: Option<&str>) -> Result<()> {
        let tx = self.conn.transaction()?;
        for date in dates {
            tx.execute(
                "INSERT INTO days_off (date, kind, note) VALUES (?1, ?2, ?3)
                 ON CONFLICT (date) DO UPDATE SET kind = excluded.kind, note = excluded.note",
                params![date, leave.as_str(), note],
            )?;
        }
        tx.commit().context("cannot keep the days off")
    }

    /// Takes back every day off from `from` to `to`; the dates that were.
    ///
    /// `remember` keeps the date, so that a server told of the day off can be
    /// told that it is none.
    pub fn take_back(&mut self, from: NaiveDate, to: NaiveDate, remember: bool) -> Result<Vec<NaiveDate>> {
        let dates: Vec<NaiveDate> = self.taken_off(from, to)?.into_iter().map(|day| day.date).collect();
        let tx = self.conn.transaction()?;
        for date in &dates {
            if remember {
                tx.execute("UPDATE days_off SET kind = ?1, note = NULL WHERE date = ?2", params![BACK_TO_WORK, date])?;
            } else {
                tx.execute("DELETE FROM days_off WHERE date = ?1", [date])?;
            }
        }
        tx.commit().context("cannot take the days off back")?;
        Ok(dates)
    }

    /// Puts a calendar in place of the one kept for the years it covers;
    /// returns those years.
    pub fn replace_years(&mut self, days: &[Unlike]) -> Result<Vec<i32>> {
        let years: BTreeSet<i32> = days.iter().map(|day| day.date.year()).collect();
        let tx = self.conn.transaction()?;
        for year in &years {
            tx.execute(
                "DELETE FROM calendar_days WHERE date BETWEEN ?1 AND ?2",
                params![first_of(*year), last_of(*year)],
            )?;
        }
        for day in days {
            put(&tx, day)?;
        }
        tx.commit().context("cannot keep the calendar")?;
        Ok(years.into_iter().collect())
    }

    /// Says of one date what the calendar should.
    pub fn set(&mut self, day: &Unlike) -> Result<()> {
        put(&self.conn, day)
    }

    /// Makes one date what its weekday says again; whether it was anything else.
    pub fn unset(&mut self, date: NaiveDate) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM calendar_days WHERE date = ?1", [date])? > 0)
    }
}

fn put(conn: &Connection, day: &Unlike) -> Result<()> {
    conn.execute(
        "INSERT INTO calendar_days (date, kind, note) VALUES (?1, ?2, ?3)
         ON CONFLICT (date) DO UPDATE SET kind = excluded.kind, note = excluded.note",
        params![day.date, day.kind.as_str(), day.note],
    )
    .with_context(|| format!("cannot keep {} in the calendar", day.date))?;
    Ok(())
}

/// The first of January.
pub fn first_of(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or(NaiveDate::MIN)
}

/// The last of December.
pub fn last_of(year: i32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, 12, 31).unwrap_or(NaiveDate::MAX)
}
