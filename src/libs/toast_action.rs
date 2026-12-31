//! Toast buttons: what a button asks for, and how the ask reaches the daemon.
//!
//! A toast on the desktop is the only part of kasl the user sees without
//! opening a terminal, so the decisions it offers should be settled there.
//! This module holds the decisions a toast can carry and the mailbox a click
//! drops them into; [`crate::libs::toast_apply`] performs them.
//!
//! ## Why a mailbox and not a direct write
//!
//! On Windows a toast button can only ask the shell to launch a URI
//! (`activationType="protocol"`): no argument survives the trip, measured
//! three ways in `toast_activation.rs`. So the button points at a shortcut
//! the daemon wrote, one per (action, issue), with the ask baked inside it.
//! The shortcut runs `kasl toast-action` - a courier that appends one line to
//! this mailbox and exits. The daemon, which owns the database and is already
//! running, picks the line up and acts.
//!
//! The courier does not touch the database itself. It would be a second
//! writer racing the poller, and would have to raise the whole config and
//! keyring stack to change one column.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::toast_action::{Mailbox, ToastAction, ToastRequest};
//!
//! let mailbox = Mailbox::open()?;
//! mailbox.post(&ToastRequest::new(ToastAction::Take, "PROJ-1"))?;
//! for request in mailbox.collect()? {
//!     println!("{} {}", request.action.as_str(), request.about);
//! }
//! # Ok(())
//! # }
//! ```

use crate::libs::data_storage::DataStorage;
use anyhow::Result;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

/// The file clicks are appended to, and the daemon drains.
const MAILBOX_FILE: &str = "toast-actions.jsonl";

/// Where the per-action shortcuts live, one subdirectory of the data dir.
pub const SHORTCUT_DIR: &str = "toast-buttons";

/// The decisions a toast button can carry.
///
/// A toast about an issue in the inbox carries the same three the triage
/// picker offers, and no more ([`ToastAction::ALL`]). A toast is read in a
/// glance between two other things: a fourth button would make it a menu, and
/// a menu asks to be studied. Everything else stays in `kasl inbox triage`,
/// where there is room to think.
///
/// [`ToastAction::Done`] belongs to a different toast - the one saying a taken
/// issue was resolved in Jira - and is the only button that toast has.
/// [`ToastAction::EndDay`] is about a day rather than an issue: the one button
/// of the toast saying the day has reached its hours and is still open.
/// [`ToastAction::Away`] is about a pause: why it was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastAction {
    /// Import the issue into local tasks.
    Take,
    /// Put the issue to sleep for the configured window.
    Snooze,
    /// Hide the issue from the list.
    Dismiss,
    /// Mark the task taken from a resolved issue done.
    Done,
    /// End a workday, as `kasl end` does.
    EndDay,
    /// Say why somebody was away.
    Away,
}

impl ToastAction {
    /// The wire name, used in the mailbox line and the shortcut file name.
    pub fn as_str(&self) -> &'static str {
        match self {
            ToastAction::Take => "take",
            ToastAction::Snooze => "snooze",
            ToastAction::Dismiss => "dismiss",
            ToastAction::Done => "done",
            ToastAction::EndDay => "end-day",
            ToastAction::Away => "away",
        }
    }

    /// The label the button wears, unless an [`Ask`] gives it another.
    pub fn label(&self) -> &'static str {
        match self {
            ToastAction::Take => "Take",
            ToastAction::Snooze => "Snooze",
            ToastAction::Dismiss => "Dismiss",
            ToastAction::Done => "Mark done",
            ToastAction::EndDay => "End the day",
            ToastAction::Away => "Say why",
        }
    }

    /// Parses a wire name back into an action.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "take" => Some(ToastAction::Take),
            "snooze" => Some(ToastAction::Snooze),
            "dismiss" => Some(ToastAction::Dismiss),
            "done" => Some(ToastAction::Done),
            "end-day" => Some(ToastAction::EndDay),
            "away" => Some(ToastAction::Away),
            _ => None,
        }
    }

    /// The three an inbox issue's toast carries, in the order they appear.
    ///
    /// `Take` leads because it is the one that moves work forward; `Dismiss`
    /// is last because it is the only one that cannot be undone by waiting.
    pub const ALL: [ToastAction; 3] = [ToastAction::Take, ToastAction::Snooze, ToastAction::Dismiss];

    /// Every action any toast can carry, for clearing up after one.
    pub const EVERY: [ToastAction; 6] = [
        ToastAction::Take,
        ToastAction::Snooze,
        ToastAction::Dismiss,
        ToastAction::Done,
        ToastAction::EndDay,
        ToastAction::Away,
    ];
}

/// One button of a toast: what a press asks for, and the words on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub action: ToastAction,
    /// What it is about, as [`ToastRequest::about`] has it.
    pub about: String,
    pub label: String,
}

impl Ask {
    /// The button an action usually wears.
    pub fn new(action: ToastAction, about: &str) -> Self {
        Self {
            action,
            about: about.to_string(),
            label: action.label().to_string(),
        }
    }

    /// The usual buttons of several actions about one thing.
    pub fn each(actions: &[ToastAction], about: &str) -> Vec<Self> {
        actions.iter().map(|action| Self::new(*action, about)).collect()
    }
}

/// One click, on its way to the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastRequest {
    pub action: ToastAction,
    /// What the button was about: an issue's key; for [`ToastAction::EndDay`]
    /// the day's date, `2026-12-11`; for [`ToastAction::Away`] the pause and
    /// the reason, as [`crate::libs::by_hand::asks`] writes them.
    pub about: String,
}

impl ToastRequest {
    pub fn new(action: ToastAction, about: &str) -> Self {
        Self {
            action,
            about: about.to_string(),
        }
    }

    /// One line of the mailbox: action, a tab, what it is about.
    ///
    /// Tab-separated rather than JSON because neither a key nor a date holds a
    /// tab and the courier should not carry a serializer to write one line.
    /// A malformed line is skipped rather than failing the drain, so one bad
    /// line cannot wedge every click behind it.
    fn to_line(&self) -> String {
        format!("{}\t{}", self.action.as_str(), self.about)
    }

    fn from_line(line: &str) -> Option<Self> {
        let (action, about) = line.split_once('\t')?;
        let about = about.trim();
        if about.is_empty() {
            return None;
        }
        Some(Self {
            action: ToastAction::parse(action.trim())?,
            about: about.to_string(),
        })
    }
}

/// The file the courier appends to and the daemon drains.
pub struct Mailbox {
    path: PathBuf,
}

impl Mailbox {
    /// Resolves the mailbox path, creating the data directory if needed.
    pub fn open() -> Result<Self> {
        Ok(Self {
            path: DataStorage::new().get_path(MAILBOX_FILE)?,
        })
    }

    /// The mailbox path, for diagnostics.
    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// Appends one request.
    ///
    /// Append-only with a single `write_all` so two clicks in the same moment
    /// cannot interleave into one corrupt line: the courier writes one short
    /// line and exits, which is the case append mode handles atomically.
    pub fn post(&self, request: &ToastRequest) -> Result<()> {
        let mut file = OpenOptions::new().create(true).append(true).open(&self.path)?;
        file.write_all(format!("{}\n", request.to_line()).as_bytes())?;
        file.flush()?;
        Ok(())
    }

    /// Takes everything waiting, leaving the mailbox empty.
    ///
    /// The file is removed rather than truncated: a click that lands between
    /// the read and the reset would be truncated away, while a removal loses
    /// only what was already read - the courier recreates the file on its
    /// next append. Missing file means no clicks, which is the common case
    /// and not an error.
    pub fn collect(&self) -> Result<Vec<ToastRequest>> {
        let contents = match fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let requests: Vec<ToastRequest> = contents.lines().filter_map(ToastRequest::from_line).collect();
        let _ = fs::remove_file(&self.path);
        Ok(requests)
    }
}

/// The directory the per-action shortcuts live in.
pub fn shortcut_dir() -> Result<PathBuf> {
    let dir = DataStorage::new().get_path(SHORTCUT_DIR)?;
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
