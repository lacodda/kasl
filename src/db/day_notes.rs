//! One line about a day, in the words of whoever lived it.

use crate::db::db::Db;
use anyhow::{Context, Result};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, params};

pub(crate) const SCHEMA_DAY_NOTES: &str = "CREATE TABLE IF NOT EXISTS day_notes (
    date TEXT PRIMARY KEY,
    note TEXT NOT NULL
)";

/// Access to the notes.
pub struct DayNotes {
    conn: Connection,
}

impl DayNotes {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// The note of a day.
    pub fn get(&self, date: NaiveDate) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT note FROM day_notes WHERE date = ?1", [date], |row| row.get(0))
            .optional()
            .with_context(|| format!("cannot read the note of {date}"))
    }

    /// Writes a day's note over the one it had, and returns that one.
    pub fn set(&self, date: NaiveDate, note: &str) -> Result<Option<String>> {
        let before = self.get(date)?;
        self.conn
            .execute(
                "INSERT INTO day_notes (date, note) VALUES (?1, ?2) ON CONFLICT (date) DO UPDATE SET note = excluded.note",
                params![date, note],
            )
            .with_context(|| format!("cannot keep the note of {date}"))?;
        Ok(before)
    }

    /// Takes a day's note away, and returns it.
    pub fn clear(&self, date: NaiveDate) -> Result<Option<String>> {
        let before = self.get(date)?;
        self.conn.execute("DELETE FROM day_notes WHERE date = ?1", [date])?;
        Ok(before)
    }
}
