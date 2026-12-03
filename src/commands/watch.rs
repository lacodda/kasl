//! Activity monitoring and daemon management command.
//!
//! Handles the core functionality of kasl - monitoring user activity to automatically detect work sessions, breaks, and workday boundaries.
//!
//! ## Usage
//!
//! ```bash
//! # Start background monitoring
//! kasl watch
//!
//! # Run in foreground for debugging
//! kasl watch --foreground
//!
//! # Stop background monitoring
//! kasl watch --stop
//! ```

use crate::libs::{daemon, watcher_record};
use anyhow::Result;
use clap::Args;
use tracing::instrument;

/// Command-line arguments for the watch command.
///
/// The watch command provides different operational modes to suit various use cases,
/// from daily background monitoring to debugging and development.
#[derive(Debug, Args)]
pub struct WatchArgs {
    /// Run the watcher in this terminal, without a keeper
    ///
    /// The monitor runs in the current terminal with real-time feedback about
    /// detected activity, pause events and workday state changes - for
    /// debugging and for testing configuration changes. Nothing restarts it
    /// when it fails: whoever started it keeps it, which is how the systemd
    /// unit `kasl autostart enable` writes on Linux runs it. It registers
    /// like the background watcher, so `status` and `doctor` see it, and it
    /// writes its own crash down.
    #[arg(long)]
    foreground: bool,

    /// Stop the running watcher, and note that a person stopped it
    ///
    /// Stops the background watcher - its keeper and the watcher with it - or
    /// a foreground one. The stop is written down, so the commands that warn
    /// about a watcher that is not running say it was stopped on purpose
    /// rather than that it died.
    #[arg(long, short)]
    stop: bool,
}

/// Main entry point for the watch command.
///
/// Acts as a dispatcher that routes to the appropriate operation based on the
/// provided command-line arguments, handling the three main operational modes.
#[instrument]
pub async fn cmd(args: WatchArgs) -> Result<()> {
    if args.stop {
        daemon::stop()?;
        // Written down whether or not one was running: the person said they
        // want no watcher, and every command after this says it is stopped
        // on purpose rather than that it is missing.
        watcher_record::stopped_by_hand(watcher_record::now())?;
    } else if args.foreground {
        daemon::run_foreground().await?;
    } else {
        // Default mode: spawn background daemon
        daemon::spawn()?;
    }
    Ok(())
}
