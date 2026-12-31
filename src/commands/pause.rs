//! Leaving and coming back, said in the moment: `kasl pause` and `kasl resume`.
//!
//! The watcher sees a pause a minute late and never knows why; a person knows
//! both as they get up. The pause runs from the command, not from the last key,
//! and nothing about it is worked out afterwards. What it does to the day is
//! [`crate::libs::by_hand`]'s; this is how it is said in a terminal.
//!
//! ## Usage
//!
//! ```bash
//! kasl pause                 # away, from now
//! kasl pause lunch           # and why
//! kasl pause meeting         # away from the keyboard, and working
//! kasl pause learning --hold # until `kasl resume`, keyboard or not
//! kasl resume                # back
//! kasl pause --toggle        # one key for both
//! ```

use crate::db::pauses::ByHand;
use crate::libs::by_hand::{self, Back, Taken, Toggled, aside, stated, this_second};
use crate::libs::daemon;
use crate::libs::formatter::format_span;
use crate::libs::messages::Message;
use crate::{msg_info, msg_success};
use anyhow::Result;
use chrono::NaiveDateTime;
use clap::Args;

/// Command-line arguments for the pause command.
#[derive(Debug, Args)]
pub struct PauseArgs {
    /// Why, in a word or a few: `lunch`, `dentist`, `meeting`
    #[arg(value_name = "REASON")]
    reason: Option<String>,

    /// The reason, spelled as `kasl pauses add` spells it
    #[arg(long = "reason", short = 'r', value_name = "REASON", conflicts_with = "reason")]
    named_reason: Option<String>,

    /// Count the time away as work, whatever the reason
    #[arg(long)]
    work: bool,

    /// Last until `kasl resume`, even while the keyboard is used
    #[arg(long)]
    hold: bool,

    /// End the pause that is on, or take one when none is: for a key bound to it
    #[arg(long)]
    toggle: bool,
}

/// Opens a pause now, or says anew why the one that is on is on.
pub fn pause(args: PauseArgs) -> Result<()> {
    let now = this_second();
    let reason = args.reason.or(args.named_reason);
    let reason = reason.as_deref();
    if args.toggle {
        match by_hand::toggle(now, reason, args.work, args.hold)? {
            Toggled::Left(taken) => say_taken(&taken),
            Toggled::Back(back) => say_back(&back),
        }
    } else {
        say_taken(&by_hand::take(now, reason, args.work, args.hold)?);
    }
    Ok(())
}

/// Ends the pause that is on.
pub fn resume() -> Result<()> {
    say_back(&by_hand::come_back(this_second())?);
    Ok(())
}

fn say_taken(taken: &Taken) {
    let pause = taken.pause();
    let (at, because) = (clock(pause.start), aside(&stated(pause)));
    match taken {
        Taken::Now(pause) => {
            msg_success!(Message::PauseTaken { at, because });
            msg_info!(how_it_ends(pause));
        }
        Taken::Restated(_) => msg_success!(Message::PauseRestated { since: at, because }),
        Taken::Already(_) => msg_info!(Message::PauseAlreadyOn { since: at, because }),
    }
}

/// Nothing to end is no failure: whoever comes back means the same thing
/// either way. What the day has already is said, so a pause the watcher ended
/// by itself is not looked for.
fn say_back(back: &Back) {
    match back {
        Back::Over { pause, end, length } => msg_success!(Message::PauseOver {
            length: format_span(length),
            from: clock(pause.start),
            to: clock(*end),
            because: aside(&stated(pause)),
        }),
        Back::TooShort => msg_info!(Message::PauseTooShort),
        Back::NothingOn(last) => match last.as_ref().and_then(|pause| pause.end.map(|end| (pause, end))) {
            Some((pause, end)) => msg_info!(Message::NoPauseOnButLast {
                from: clock(pause.start),
                to: clock(end),
                because: aside(pause),
            }),
            None => msg_info!(Message::NoPauseOn),
        },
    }
}

/// What ends the pause just taken, besides `kasl resume`.
fn how_it_ends(taken: &ByHand) -> Message {
    if taken.held || daemon::running_since().is_none() {
        Message::PauseEndsWithResume
    } else {
        Message::PauseEndsWithWork
    }
}

fn clock(moment: NaiveDateTime) -> String {
    moment.format("%H:%M").to_string()
}
