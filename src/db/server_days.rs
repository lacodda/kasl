//! What the connected kasl-server last said of each day sent to it.
//!
//! A finished day goes by itself ([`crate::libs::day_courier`]), and goes
//! again when something in it changes. Both questions - has the server got
//! this day, and has it got it as it is now - are answered here: a row is a
//! date, a fingerprint of what was sent, and the server's answer. The day
//! itself is not kept a second time.
//!
//! A row belongs to one server. Another address has been told nothing, so its
//! rows are not looked at, and connecting to one clears the table.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use chrono::Local;
//! use kasl::db::server_days::ServerDays;
//!
//! let days = ServerDays::new()?;
//! let today = Local::now().date_naive();
//! days.answered("https://kasl.example.com", today, "9f86d081", None)?;
//! assert!(days.has("https://kasl.example.com", today, "9f86d081")?);
//! # Ok(())
//! # }
//! ```

use crate::db::db::Db;
use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::{Connection, OptionalExtension, Row, params};

pub(crate) const SCHEMA_SERVER_DAYS: &str = "CREATE TABLE IF NOT EXISTS server_days (
    date DATE PRIMARY KEY,
    server TEXT NOT NULL,
    content TEXT NOT NULL,
    answered_at TIMESTAMP NOT NULL,
    refused TEXT
)";

const UPSERT: &str = "INSERT INTO server_days (date, server, content, answered_at, refused) VALUES (?1, ?2, ?3, ?4, ?5)
     ON CONFLICT (date) DO UPDATE SET
        server = excluded.server,
        content = excluded.content,
        answered_at = excluded.answered_at,
        refused = excluded.refused";

const SELECT: &str = "SELECT date, content, answered_at, refused FROM server_days WHERE server = ?1";

/// The server's last answer about one day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub date: NaiveDate,

    /// The fingerprint of the day as it was sent.
    pub content: String,

    pub answered_at: NaiveDateTime,

    /// Why the server would not take it; `None` when it did.
    pub refused: Option<String>,
}

/// Access to the answers.
pub struct ServerDays {
    conn: Connection,
}

impl ServerDays {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// Notes what `server` said of `date` as it was sent: taken, or `refused`.
    pub fn answered(&self, server: &str, date: NaiveDate, content: &str, refused: Option<&str>) -> Result<()> {
        let now = Local::now().naive_local();
        let now = now.with_nanosecond(0).unwrap_or(now);
        self.conn.execute(UPSERT, params![date, server, content, now, refused])?;
        Ok(())
    }

    /// What `server` last said of `date`, if it was ever asked.
    pub fn answer(&self, server: &str, date: NaiveDate) -> Result<Option<Answer>> {
        Ok(self
            .conn
            .query_row(&format!("{SELECT} AND date = ?2"), params![server, date], answer_from)
            .optional()?)
    }

    /// Whether `server` has answered for `date` as it is now. A refusal is an
    /// answer: the same day would be refused again.
    pub fn has(&self, server: &str, date: NaiveDate, content: &str) -> Result<bool> {
        Ok(self.answer(server, date)?.is_some_and(|answer| answer.content == content))
    }

    /// The last day `server` took, by when it took it.
    pub fn last_taken(&self, server: &str) -> Result<Option<Answer>> {
        Ok(self
            .conn
            .query_row(
                &format!("{SELECT} AND refused IS NULL ORDER BY answered_at DESC, date DESC LIMIT 1"),
                params![server],
                answer_from,
            )
            .optional()?)
    }

    /// The days `server` would not take as they were sent, oldest first.
    pub fn refused(&self, server: &str) -> Result<Vec<Answer>> {
        let mut stmt = self.conn.prepare(&format!("{SELECT} AND refused IS NOT NULL ORDER BY date"))?;
        let rows = stmt.query_map(params![server], answer_from)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets every answer: the connection they came over is gone.
    pub fn clear(&self) -> Result<()> {
        self.conn.execute("DELETE FROM server_days", [])?;
        Ok(())
    }
}

fn answer_from(row: &Row<'_>) -> rusqlite::Result<Answer> {
    Ok(Answer {
        date: row.get(0)?,
        content: row.get(1)?,
        answered_at: row.get(2)?,
        refused: row.get(3)?,
    })
}
