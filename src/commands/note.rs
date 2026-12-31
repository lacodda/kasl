//! One line about the day: `kasl note`.
//!
//! Intervals say when and tasks say what; neither says that the network was
//! down until noon. The note goes with the day: into the report, the standup
//! and what a coding assistant reads.
//!
//! ## Usage
//!
//! ```bash
//! kasl note Network down until noon, moved the release to Friday
//! kasl note                                      # what today's says
//! kasl note --date yesterday "Half a day of interviews"
//! kasl note --clear
//! ```

use crate::db::day_notes::DayNotes;
use crate::libs::anon;
use crate::libs::formatter::parse_date;
use crate::libs::messages::Message;
use crate::{msg_info, msg_success};
use anyhow::Result;
use clap::Args;

/// Arguments for the note command.
#[derive(Debug, Args)]
pub struct NoteArgs {
    /// The note, over the one the day had; without it, the day's note is shown
    #[arg(value_name = "TEXT", conflicts_with = "clear")]
    text: Vec<String>,

    /// The day it is about (YYYY-MM-DD, `today`, `yesterday` or `tomorrow`)
    #[arg(long, short, value_name = "DATE", default_value = "today")]
    date: String,

    /// Take the day's note away
    #[arg(long)]
    clear: bool,
}

impl NoteArgs {
    /// Whether the run only prints what is there.
    pub(crate) fn only_shows(&self) -> bool {
        self.text.is_empty() && !self.clear
    }
}

/// Executes the note command.
pub fn cmd(args: NoteArgs) -> Result<()> {
    let date = parse_date(&args.date)?;
    let day = date.format("%B %-d, %Y").to_string();
    let notes = DayNotes::new()?;

    if args.clear {
        match notes.clear(date)? {
            Some(note) => msg_success!(Message::DayNoteCleared { day, note }),
            None => msg_info!(Message::DayNoteNone(day)),
        }
        return Ok(());
    }

    // One line, whatever was pasted.
    let text = args.text.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        match notes.get(date)? {
            // Data, not a message: it can go straight into another program.
            Some(note) => println!("{}", anon::note(&note)),
            None => msg_info!(Message::DayNoteNone(day)),
        }
        return Ok(());
    }

    let before = notes.set(date, &text)?;
    msg_success!(Message::DayNoteKept { day, note: text.clone() });
    if let Some(before) = before.filter(|before| *before != text) {
        msg_info!(Message::DayNoteWas(before));
    }
    Ok(())
}
