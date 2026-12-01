//! Imports of another tracker's history, and the days each one wrote.
//!
//! `kasl import` writes days no watcher saw: the entries of Toggl Track or
//! Clockify, turned into workdays, pauses and tasks. They go into the same
//! tables as the days kasl recorded itself, so every report reads them as it
//! reads any day - and each such workday names the import it came from
//! (`workdays.import_id`), so a day is always one or the other, never a mix,
//! and the report can say which (ADR 0018).
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::db::{db::Db, imports};
//! use chrono::NaiveDate;
//!
//! let db = Db::new()?;
//! let date = NaiveDate::from_ymd_opt(2026, 11, 3).unwrap();
//! if let Some(source) = imports::source_of(&db.conn, date)? {
//!     println!("{date} was imported from {}", source.name());
//! }
//! # Ok(())
//! # }
//! ```

use crate::libs::import::Source;
use anyhow::Result;
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension};

/// One run of `kasl import`: where the entries came from and when.
///
/// `file` is the name of the file read, without its folder - enough to tell
/// two imports apart, without keeping where the person keeps their files.
pub const SCHEMA_IMPORTS: &str = "CREATE TABLE IF NOT EXISTS imports (
    id INTEGER PRIMARY KEY,
    source TEXT NOT NULL,
    file TEXT NOT NULL,
    imported_at TIMESTAMP NOT NULL
)";

const SELECT_SOURCE_OF_DAY: &str = "SELECT i.source FROM workdays w JOIN imports i ON i.id = w.import_id WHERE w.date = ?1";

/// The tracker a day was imported from; `None` for a day kasl recorded itself, or no day at all.
///
/// A source this version does not know - written by a newer kasl - reads as
/// `None` rather than failing the report of a day that is otherwise whole.
pub fn source_of(conn: &Connection, date: NaiveDate) -> Result<Option<Source>> {
    let key: Option<String> = conn
        .query_row(SELECT_SOURCE_OF_DAY, [date.format("%Y-%m-%d").to_string()], |row| row.get(0))
        .optional()?;
    Ok(key.as_deref().and_then(Source::from_key))
}
