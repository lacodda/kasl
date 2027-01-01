//! Application self-update command.
//!
//! Finds the newest release of the channel this machine follows, downloads it
//! and puts it in place of the running kasl.
//!
//! ## Usage
//!
//! ```bash
//! # Check for and install updates
//! kasl self-update
//!
//! # Early builds of the next major version as well, from now on
//! kasl self-update --channel alpha
//! ```

use crate::{
    libs::{
        config::Channel,
        daemon, install,
        messages::Message,
        update::{self, Updater},
    },
    msg_info, msg_success,
};
use anyhow::Result;
use clap::Args;

/// Arguments of `kasl self-update`.
#[derive(Debug, Args)]
pub struct SelfUpdateArgs {
    /// Follow another channel from now on, and update from it
    #[arg(short, long, value_enum)]
    channel: Option<Channel>,
}

/// Brings this kasl to the newest release of its channel.
///
/// The watcher is stopped for the swap alone: looking for a release and
/// downloading it take as long as the line gives, and every minute without a
/// watcher is a minute of the day not recorded. It runs again whatever came of
/// the swap.
pub async fn cmd(args: SelfUpdateArgs) -> Result<()> {
    if let Some(channel) = args.channel {
        update::follow(channel)?;
        msg_info!(Message::UpdateChannelChosen(channel.word()));
    }
    let mut updater = Updater::new()?;

    // Scoop, Homebrew and winget keep a record of the version they installed;
    // replacing their file here would leave it wrong. They find the latest
    // stable release themselves, and carry nothing else.
    let manager = install::Manager::running();
    if let Some(manager) = manager
        && updater.channel == Channel::Stable
    {
        msg_info!(Message::UpdateManagedBy {
            manager: manager.name().to_string(),
            command: manager.update_command(),
        });
        return Ok(());
    }

    if !updater.check_for_latest_release().await? {
        msg_info!(match updater.channel {
            Channel::Stable => Message::NoUpdateRequired,
            Channel::Alpha => Message::NoUpdateRequiredOnAlpha,
        });
        return match manager {
            Some(_) => Ok(()),
            None => complete_the_box(&updater).await,
        };
    }
    let version = updater.latest_version.as_ref().map(ToString::to_string).unwrap_or_default();

    if let (Some(manager), Some(latest)) = (manager, &updater.latest_version) {
        msg_info!(Message::UpdateEarlyBeside {
            version,
            manager: manager.name().to_string(),
            command: install::command_for(latest),
        });
        return Ok(());
    }

    let archive = updater.download_update().await?;
    let watcher_was_running = daemon::is_running();
    if watcher_was_running {
        msg_info!(Message::WatcherStoppingForUpdate);
        daemon::stop()?;
    }
    let installed = updater.install(&archive);
    let restarted = if watcher_was_running {
        msg_info!(Message::WatcherRestartingAfterUpdate);
        daemon::spawn()
    } else {
        Ok(())
    };
    let alias = installed?;

    msg_success!(Message::UpdateCompleted {
        app_name: updater.name,
        version
    });
    // A second name that could not be re-pointed keeps answering with the
    // previous release under its own name, so silence here would be a lie.
    if let Some(line) = alias.message() {
        println!("{}", line);
    }
    restarted
}

/// Up to date, but perhaps without the plugins this version ships with: kasl
/// 1.19 and earlier updated only the binary.
async fn complete_the_box(updater: &Updater) -> Result<()> {
    if update::missing_bundled_plugins(&update::install_dir()?).is_empty() {
        return Ok(());
    }
    let installed = updater.complete_the_box().await?;
    if !installed.is_empty() {
        msg_success!(Message::UpdateBoxCompleted(installed.join(", ")));
        if daemon::is_running() {
            msg_info!(Message::WatcherRestartingAfterUpdate);
            daemon::spawn()?;
        }
    }
    Ok(())
}
