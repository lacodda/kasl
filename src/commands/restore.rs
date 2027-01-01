//! Putting a copy of the database back: `kasl restore`.
//!
//! With no copy named it lists them. With one it stops the watcher, keeps the
//! database as it is beside the copies, puts the copy in its place and starts
//! the watcher again - so a restore is undone by another restore.
//!
//! ## Usage
//!
//! ```bash
//! kasl restore                     # what can be put back
//! kasl restore latest              # the newest of the daily ones and your own
//! kasl restore 20261231T150406Z    # the one of that moment
//! kasl restore D:\Backups\kasl.db  # any kasl database
//! kasl restore latest --check      # is it whole, and what is in it
//! ```

use crate::commands::backup::{list, what_it_holds};
use crate::libs::copies::{self, Restored};
use crate::libs::messages::Message;
use crate::libs::output::{self, Format};
use crate::libs::prompt::ensure_interactive;
use crate::libs::watcher_record::{now, when};
use crate::libs::{daemon, data_storage::DataStorage, json};
use crate::{msg_info, msg_success, msg_warning};
use anyhow::Result;
use chrono::Local;
use clap::Args;
use dialoguer::{Confirm, theme::ColorfulTheme};

/// Arguments for the restore command.
#[derive(Debug, Args)]
pub struct RestoreArgs {
    /// The copy: `latest` of the daily ones and your own, a name from the list, or the path of a file; without it, the copies are listed
    #[arg(value_name = "COPY")]
    copy: Option<String>,

    /// Say whether the copy is whole and what it holds, and change nothing
    #[arg(long, requires = "copy")]
    check: bool,

    /// Put it back without asking
    #[arg(long, short, requires = "copy", conflicts_with = "check")]
    yes: bool,

    #[command(flatten)]
    format: Format,
}

/// Executes the restore command.
pub fn cmd(args: RestoreArgs) -> Result<()> {
    let Some(named) = &args.copy else {
        return list(args.format.json);
    };
    let copy = copies::find(named)?;
    let holds = copies::ensure_usable(&copy)?;
    let taken = when(copy.taken_at.with_timezone(&Local).naive_local(), now());

    if args.check {
        if args.format.json {
            return output::print_json(&json::Restore {
                copy: json::BackupCopy::new(&copy, Some(&holds)),
                restored: false,
                kept: None,
            });
        }
        msg_success!(Message::RestoreCheckPassed {
            taken,
            holds: what_it_holds(&holds),
        });
        return Ok(());
    }

    if !args.yes {
        ensure_interactive("refusing to replace the database without --yes outside an interactive terminal")?;
        let database = DataStorage::new().get_path(crate::db::db::DB_FILE_NAME)?;
        let prompt = Message::RestoreConfirm {
            taken: taken.clone(),
            holds: what_it_holds(&holds),
            now: copies::holds(&database).map_or_else(|_| "which cannot be read".to_string(), |now| format!("which holds {}", what_it_holds(&now))),
        };
        if !Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt(prompt.to_string())
            .default(false)
            .interact()?
        {
            msg_info!(Message::OperationCancelled);
            return Ok(());
        }
    }

    // It holds the database open and would write on into the file set aside.
    let watched = daemon::is_running();
    if watched {
        daemon::stop()?;
    }
    let outcome = copies::restore(&copy);
    // Whatever came of it, the day is still to be recorded.
    if watched && let Err(error) = daemon::spawn() {
        msg_warning!(Message::WatcherRestartFailed { error: error.to_string() });
    }
    let Restored { copy, holds, kept } = outcome?;

    if args.format.json {
        return output::print_json(&json::Restore {
            copy: json::BackupCopy::new(&copy, Some(&holds)),
            restored: true,
            kept: kept.as_ref().map(|kept| json::BackupCopy::new(kept, copies::holds(&kept.path).ok().as_ref())),
        });
    }
    msg_success!(Message::Restored {
        taken,
        holds: what_it_holds(&holds),
    });
    if let Some(kept) = kept {
        msg_info!(Message::RestoreKept(kept.stamp()));
    }
    Ok(())
}
