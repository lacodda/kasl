//! The pause model shared by the monitor, the database layer and the views.
//!
//! ```rust,no_run
//! # fn f() -> Result<(), chrono::ParseError> {
//! use kasl::libs::pause::Pause;
//! use chrono::{NaiveDateTime, Duration};
//!
//! let pause = Pause::detected(
//!     1,
//!     NaiveDateTime::parse_from_str("2025-08-11 09:15:00", "%Y-%m-%d %H:%M:%S")?,
//!     Some(NaiveDateTime::parse_from_str("2025-08-11 09:30:00", "%Y-%m-%d %H:%M:%S")?),
//!     Some(Duration::minutes(15)),
//! );
//! # Ok(())
//! # }
//! ```

use chrono::{Duration, prelude::NaiveDateTime};

/// A single stretch away from the keyboard; `end` and `duration` stay `None` while it is ongoing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pause {
    /// Database primary key.
    pub id: i32,

    /// When the inactivity threshold was crossed (local time).
    pub start: NaiveDateTime,

    /// When activity resumed; `None` while the pause is still running.
    pub end: Option<NaiveDateTime>,

    /// `end - start`, stored by the database layer; `None` while ongoing.
    pub duration: Option<Duration>,

    /// Whether this pause was stated by hand and must be preserved as-is.
    ///
    /// Protected pauses come from `kasl pause` and `kasl pauses add --keep`
    /// rather than from the activity monitor. They are exempt from the
    /// minimum-duration threshold and are never merged with adjacent pauses,
    /// so a deliberately short entry (a ten-minute walk the monitor missed)
    /// survives filtering intact. Minutes a detected pause shares with one
    /// belong to the stated one.
    pub protected: bool,

    /// Why the person was away, in their own words: `lunch`, `dentist`.
    ///
    /// `None` when nobody said, which is every pause the watcher saw by itself.
    pub reason: Option<String>,

    /// Time away from the keyboard that was work all the same: a meeting.
    ///
    /// Kept with the row rather than looked up from the reason, so changing
    /// `monitor.work_reasons` does not rewrite the days already lived. Such a
    /// stretch is shown among the pauses and takes nothing off the day.
    pub work: bool,

    /// The product that recorded it with `kasl pauses add --from`, or
    /// [`SCREEN_LOCK`] on a pause of the watcher's.
    pub source: Option<String>,
}

/// The `source` of a pause during which the screen was locked.
pub const SCREEN_LOCK: &str = "screen-lock";

impl Pause {
    /// Builds a monitor-detected pause (not protected).
    ///
    /// Used when reconstructing pauses from sources that carry no protection
    /// flag, such as in-memory analysis of activity data.
    pub fn detected(id: i32, start: NaiveDateTime, end: Option<NaiveDateTime>, duration: Option<Duration>) -> Self {
        Self {
            id,
            start,
            end,
            duration,
            protected: false,
            reason: None,
            work: false,
            source: None,
        }
    }

    /// Whether the watcher found the screen locked during this pause.
    pub fn locked(&self) -> bool {
        self.source.as_deref() == Some(SCREEN_LOCK)
    }

    /// The reason and what it does to the day, as a person reads it:
    /// `lunch`, `meeting (work)`, `learning (work, from tutor)`,
    /// `screen locked`; empty when there is nothing to say.
    pub fn because(&self) -> String {
        let mut notes = Vec::new();
        if self.work {
            notes.push("work".to_string());
        }
        match &self.source {
            Some(_) if self.locked() => notes.push("screen locked".to_string()),
            Some(source) => notes.push(format!("from {source}")),
            None => {}
        }
        let reason = self.reason.as_deref().unwrap_or_default();
        match (reason.is_empty(), notes.is_empty()) {
            (_, true) => reason.to_string(),
            (true, false) => notes.join(", "),
            (false, false) => format!("{reason} ({})", notes.join(", ")),
        }
    }
}
