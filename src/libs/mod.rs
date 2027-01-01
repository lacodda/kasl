//! Core library modules for the kasl application.
//!
//! Serves as the main entry point for all kasl library components, providing
//! a centralized access point to the application's core functionality.
//!
//! ## Usage
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::task::Task;
//! use kasl::db::tasks::Tasks;
//!
//! let task = Task::new("Implement feature", "Add user authentication", Some(75));
//! let mut tasks_db = Tasks::new()?;
//! tasks_db.insert(&task)?;
//! # Ok(())
//! # }
//! ```

pub mod alias;
pub mod anon;
pub mod autostart;
pub mod by_hand;
pub mod calendar;
pub mod clock;
pub mod commits;
pub mod config;
pub mod copies;
pub mod daemon;
pub mod data_storage;
pub mod day_courier;
pub mod day_delivery;
pub mod day_edit;
pub mod day_end;
pub mod day_upload;
pub mod demo;
pub mod detached;
pub mod effort;
pub mod export;
pub mod formatter;
pub mod hotkey;
pub mod import;
pub mod inbox;
pub mod inbox_filter;
pub mod inbox_rules;
pub mod inbox_source;
pub mod install;
pub mod issue_key;
pub mod jira_bridge;
pub mod json;
pub mod keeper;
pub mod locale;
pub mod messages;
pub mod monitor;
pub mod morning;
pub mod nudges;
pub mod output;
pub mod pause;
pub mod pick;
pub mod plugin;
pub mod productivity;
pub mod prompt;
pub mod pulse;
pub mod report;
pub mod report_courier;
pub mod report_due;
pub mod report_template;
pub mod screen_lock;
pub mod secret;
pub mod standup;
pub mod status;
pub mod stdin_drain;
pub mod stretch;
pub mod summary;
pub mod task;
pub mod toast;
pub mod toast_action;
pub mod toast_apply;
#[cfg(windows)]
pub mod toast_shortcut;
pub mod update;
pub mod view;
pub mod watcher_record;
pub mod week;
