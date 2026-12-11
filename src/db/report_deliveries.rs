//! Which days' reports went where, and when.
//!
//! `kasl report --send` hands a day to SiServer, to the plugins that hear
//! `report_ready`, or to both, and each of them taking it is a row here. It is
//! how kasl can say that yesterday's report was not sent: before this table
//! nothing local knew.

use crate::db::db::Db;
use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, params};

pub(crate) const SCHEMA_REPORT_DELIVERIES: &str = "CREATE TABLE IF NOT EXISTS report_deliveries (
    date DATE NOT NULL,
    channel TEXT NOT NULL,
    sent_at TIMESTAMP,
    PRIMARY KEY (date, channel)
)";

/// The days from before kasl kept this record: whether they were sent is not
/// known, and a question about each of them would be noise.
pub(crate) const BACKFILL: &str = "INSERT OR IGNORE INTO report_deliveries (date, channel, sent_at)
    SELECT date, 'unknown', NULL FROM workdays";

/// What [`BACKFILL`] writes in place of a channel.
pub const UNKNOWN: &str = "unknown";

/// SiServer's name among the channels.
pub const SI: &str = "si";

/// A plugin's name among the channels, where none can be mistaken for a built-in one.
pub fn plugin_channel(name: &str) -> String {
    format!("plugin:{name}")
}

// Sent again is sent: the later time is the one that says when the version
// the channel holds now arrived.
const RECORD: &str = "INSERT INTO report_deliveries (date, channel, sent_at) VALUES (?1, ?2, ?3)
    ON CONFLICT(date, channel) DO UPDATE SET sent_at = excluded.sent_at";
const CHANNELS: &str = "SELECT channel FROM report_deliveries WHERE date = ?1 ORDER BY channel";

/// Access to the record of deliveries.
pub struct ReportDeliveries {
    conn: Connection,
}

impl ReportDeliveries {
    pub fn new() -> Result<Self> {
        Ok(Self { conn: Db::new()?.conn })
    }

    /// Notes that `channel` took the report of `date`, now.
    pub fn record(&self, date: NaiveDate, channel: &str) -> Result<()> {
        let now: NaiveDateTime = Local::now().naive_local();
        self.conn.execute(RECORD, params![date, channel, now])?;
        Ok(())
    }

    /// The channels that took the report of `date`.
    pub fn channels(&self, date: NaiveDate) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(CHANNELS)?;
        let channels = statement.query_map(params![date], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(channels)
    }
}
