//! Reports on their way to SiServer: the ones it could not be reached for.
//!
//! A row is a day or a month, never the form that failed: the report is put
//! together again when it goes, so what was corrected meanwhile is what
//! arrives ([`crate::libs::report_courier`]).
//!
//! One that went by itself stays here with the moment it did, for the toast
//! that says so. One sent by hand is said where it was sent, and leaves no row.

use crate::db::db::Db;
use anyhow::{Result, bail};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, params};

pub(crate) const SCHEMA_REPORT_OUTBOX: &str = "CREATE TABLE IF NOT EXISTS report_outbox (
    kind TEXT NOT NULL,
    date DATE NOT NULL,
    queued_at TIMESTAMP NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 1,
    last_error TEXT NOT NULL,
    held INTEGER NOT NULL DEFAULT 0,
    sent_at TIMESTAMP,
    PRIMARY KEY (kind, date)
)";

// How long it has been waiting is told from the first failure, so another one
// leaves `queued_at` alone - unless the report went in between, and this is a
// new wait.
const WAIT: &str = "INSERT INTO report_outbox (kind, date, queued_at, last_error, held) VALUES (?1, ?2, ?3, ?4, ?5)
    ON CONFLICT(kind, date) DO UPDATE SET
        queued_at = CASE WHEN sent_at IS NULL THEN queued_at ELSE excluded.queued_at END,
        attempts = CASE WHEN sent_at IS NULL THEN attempts + 1 ELSE 1 END,
        last_error = excluded.last_error,
        held = excluded.held,
        sent_at = NULL";
const SELECT: &str = "SELECT kind, date, queued_at, attempts, last_error, held, sent_at FROM report_outbox";

/// Which report it is. A month's is filed under its first day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Day(NaiveDate),
    Month(NaiveDate),
}

impl Report {
    /// The report of the month `date` falls in.
    pub fn month_of(date: NaiveDate) -> Report {
        Report::Month(date.with_day(1).unwrap_or(date))
    }

    fn key(self) -> (&'static str, NaiveDate) {
        match self {
            Report::Day(date) => ("day", date),
            Report::Month(first) => ("month", first),
        }
    }

    fn read(kind: &str, date: NaiveDate) -> Result<Report> {
        match kind {
            "day" => Ok(Report::Day(date)),
            "month" => Ok(Report::Month(date)),
            other => bail!("no report is a '{other}'"),
        }
    }

    /// Whose report it is: `Thursday, December 31`, `December 2026`.
    pub fn name(self) -> String {
        match self {
            Report::Day(date) => date.format("%A, %B %-d").to_string(),
            Report::Month(first) => first.format("%B %Y").to_string(),
        }
    }
}

/// One report, and how its way to SiServer stands.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub report: Report,
    /// Since when: the first time SiServer could not be reached for it.
    pub queued_at: NaiveDateTime,
    pub attempts: i32,
    /// What was in the way the last time.
    pub why: String,
    /// Whether it waits for a person rather than for the network.
    pub held: bool,
    /// When it went, by itself.
    pub sent_at: Option<NaiveDateTime>,
}

/// Access to the reports on their way.
pub struct ReportOutbox {
    conn: Connection,
}

impl ReportOutbox {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// Notes that SiServer could not be reached for `report`, which goes on
    /// being tried.
    pub fn wait(&self, report: Report, why: &str, now: NaiveDateTime) -> Result<()> {
        self.put(report, why, false, now)
    }

    /// Notes that `report` cannot go without a person, and why.
    pub fn hold(&self, report: Report, why: &str, now: NaiveDateTime) -> Result<()> {
        self.put(report, why, true, now)
    }

    fn put(&self, report: Report, why: &str, held: bool, now: NaiveDateTime) -> Result<()> {
        let (kind, date) = report.key();
        self.conn.execute(WAIT, params![kind, date, now, why, held])?;
        Ok(())
    }

    /// Notes that `report` went by itself, at `now`.
    pub fn went(&self, report: Report, now: NaiveDateTime) -> Result<()> {
        let (kind, date) = report.key();
        self.conn
            .execute("UPDATE report_outbox SET sent_at = ?3 WHERE kind = ?1 AND date = ?2", params![kind, date, now])?;
        Ok(())
    }

    /// Forgets `report`: it was sent by hand, or is not to go. Says whether it
    /// was waiting.
    pub fn forget(&self, report: Report) -> Result<bool> {
        let waited = self.find(report)?.is_some();
        let (kind, date) = report.key();
        self.conn
            .execute("DELETE FROM report_outbox WHERE kind = ?1 AND date = ?2", params![kind, date])?;
        Ok(waited)
    }

    /// How `report` waits, if it does.
    pub fn find(&self, report: Report) -> Result<Option<Waiting>> {
        Ok(self.waiting()?.into_iter().find(|waiting| waiting.report == report))
    }

    /// Every report still to go, days before months and the oldest first: a
    /// month's report is made of its days.
    pub fn waiting(&self) -> Result<Vec<Waiting>> {
        self.read(&format!("{SELECT} WHERE sent_at IS NULL ORDER BY kind, date"), [])
    }

    /// The ones that went by themselves since a moment.
    pub fn went_since(&self, since: NaiveDateTime) -> Result<Vec<Waiting>> {
        self.read(&format!("{SELECT} WHERE sent_at >= ?1 ORDER BY kind, date"), [since])
    }

    fn read(&self, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Waiting>> {
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(params, |row| {
            let report: (String, NaiveDate) = (row.get(0)?, row.get(1)?);
            Ok((
                report,
                Waiting {
                    report: Report::Day(row.get(1)?),
                    queued_at: row.get(2)?,
                    attempts: row.get(3)?,
                    why: row.get(4)?,
                    held: row.get(5)?,
                    sent_at: row.get(6)?,
                },
            ))
        })?;
        rows.map(|row| {
            let ((kind, date), waiting) = row?;
            Ok(Waiting {
                report: Report::read(&kind, date)?,
                ..waiting
            })
        })
        .collect()
    }
}
