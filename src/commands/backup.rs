//! A copy of the database, now: `kasl backup`.
//!
//! The watcher takes one a day by itself; this is the one taken before
//! something a person is not sure of. [`crate::libs::copies`] says where they
//! lie and how long each is kept.
//!
//! ## Usage
//!
//! ```bash
//! kasl backup            # take a copy now
//! kasl backup --list     # what there is to put back
//! ```

use crate::libs::copies::{self, Copy, Holds, Why};
use crate::libs::messages::Message;
use crate::libs::output::{self, Format};
use crate::libs::view::View;
use crate::libs::{formatter::format_size, json};
use crate::{msg_info, msg_print, msg_success, msg_warning};
use anyhow::Result;
use clap::Args;

/// Arguments for the backup command.
#[derive(Debug, Args)]
pub struct BackupArgs {
    /// List the copies there are, the newest first, and take none
    #[arg(long)]
    list: bool,

    #[command(flatten)]
    format: Format,
}

/// Executes the backup command.
pub fn cmd(args: BackupArgs) -> Result<()> {
    if args.list {
        return list(args.format.json);
    }
    let taken = copies::take(Why::Kept)?;
    let holds = copies::holds(&taken.copy.path)?;
    if args.format.json {
        let second = copies::second_folder().map(|folder| json::SecondCopy {
            folder: folder.display().to_string(),
            error: taken.elsewhere.as_ref().and_then(|went| went.as_ref().err()).map(|error| format!("{error:#}")),
        });
        return output::print_json(&json::Backup {
            taken: json::BackupCopy::new(&taken.copy, Some(&holds)),
            second,
            removed: taken.removed.iter().map(|copy| copy.name.clone()).collect(),
        });
    }

    msg_success!(Message::BackupTaken {
        holds: what_it_holds(&holds),
        size: format_size(taken.copy.bytes),
    });
    msg_print!(Message::BackupPath(taken.copy.path.display().to_string()));
    match taken.elsewhere {
        Some(Ok(path)) => msg_print!(Message::BackupPath(path.display().to_string())),
        Some(Err(error)) => msg_warning!(Message::BackupNotElsewhere(format!("{error:#}"))),
        None => {}
    }
    if !taken.removed.is_empty() {
        msg_info!(Message::BackupsRemoved(taken.removed.len()));
    }
    Ok(())
}

/// Lists the copies: the answer of `kasl backup --list` and of `kasl restore`
/// with no copy named.
pub(super) fn list(json: bool) -> Result<()> {
    let copies: Vec<(Copy, Option<Holds>)> = copies::list()?
        .into_iter()
        .map(|copy| {
            // A damaged file is listed too: it is what was there.
            let holds = copies::holds(&copy.path).ok();
            (copy, holds)
        })
        .collect();
    if json {
        return output::print_json(&json::Backups {
            folder: copies::folder().display().to_string(),
            second_folder: copies::second_folder().map(|folder| folder.display().to_string()),
            copies: copies.iter().map(|(copy, holds)| json::BackupCopy::new(copy, holds.as_ref())).collect(),
        });
    }
    if copies.is_empty() {
        msg_print!(Message::BackupsNone);
        return Ok(());
    }
    View::copies(&copies)?;
    msg_info!(Message::BackupHowToRestore);
    Ok(())
}

/// `412 days to 2026-12-31, 1203 tasks`.
pub(super) fn what_it_holds(holds: &Holds) -> String {
    let counted = |count: u32, what: &str| format!("{count} {what}{}", if count == 1 { "" } else { "s" });
    let days = match holds.last_day {
        Some(last) => format!("{} to {last}", counted(holds.days, "day")),
        None => "no days".to_string(),
    };
    format!("{days}, {}", counted(holds.tasks, "task"))
}
