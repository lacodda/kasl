//! SQLite persistence layer: one module per entity, migrations on open.
//!
//! ```rust,no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use kasl::db::{db::Db, tasks::Tasks, workdays::Workdays};
//! use kasl::libs::task::Task;
//!
//! let db = Db::new()?;
//! let mut tasks = Tasks::new()?;
//! let task = Task::new("Review code", "Check PR #123", Some(75));
//! tasks.insert(&task)?;
//! # Ok(())
//! # }
//! ```
//!
//! ```rust,no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use kasl::db::{tags::{Tags, Tag}, templates::{Templates, TaskTemplate}};
//!
//! let mut tags = Tags::new()?;
//! let tag_id = tags.create(&Tag::new("urgent".to_string(), Some("red".to_string())))?;
//!
//! let mut templates = Templates::new()?;
//! let template = TaskTemplate::new(
//!     "daily-standup".to_string(),
//!     "Attend daily standup meeting".to_string(),
//!     "Team sync and planning".to_string(),
//!     100
//! );
//! templates.create(&template)?;
//! # Ok(())
//! # }
//! ```

/// Connection handling and schema bootstrap.
#[allow(clippy::module_inception)] // kasl::db::db::Db is the established public path
pub mod db;

/// Versioned schema migrations.
pub mod migrations;

/// Imports of another tracker's history, and the days each one wrote.
pub mod imports;

/// Inbox toasts the quiet hours hold back.
pub mod held_toasts;

/// Local inbox of assigned open Jira issues.
pub mod inbox;

/// Catalog of Jira status id → name pairs synced from issues.
pub mod inbox_statuses;

/// The holidays of a calendar, and the days somebody took off.
pub mod calendar;

/// Which day a moment belongs to.
pub mod day_bounds;

/// One line about a day.
pub mod day_notes;

/// The day's nudges already given.
pub mod nudges;

/// Pause records detected by the monitor or entered by hand.
pub mod pauses;

/// Tags and their task associations.
pub mod tags;

/// Task CRUD and filtered queries.
pub mod tasks;

/// Which days' reports were taken by which channel.
pub mod report_deliveries;

/// Reports SiServer could not be reached for.
pub mod report_outbox;

/// What kasl-server last said of each day sent to it.
pub mod server_days;

/// Days owed to kasl-server after a failed or skipped upload.
pub mod server_outbox;

/// The last pulse sent to kasl-server, and how it went.
pub mod server_pulse;

/// Reusable task templates.
pub mod templates;

/// Removed rows, kept so `kasl undo` can put them back.
pub mod trash;

/// Workday start/end records.
pub mod workdays;
