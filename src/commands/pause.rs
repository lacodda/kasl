//! Leaving and coming back, said in the moment: `kasl pause` and `kasl resume`.
//!
//! The watcher sees a pause a minute late and never knows why; a person knows
//! both as they get up. The pause runs from the command, not from the last key,
//! and nothing about it is worked out afterwards.
//!
//! ## Usage
//!
//! ```bash
//! kasl pause                 # away, from now
//! kasl pause lunch           # and why
//! kasl pause meeting         # away from the keyboard, and working
//! kasl pause learning --hold # until `kasl resume`, keyboard or not
//! kasl resume                # back
//! ```

use crate::db::pauses::{ByHand, Pauses};
use crate::db::workdays::Workdays;
use crate::libs::config::Config;
use crate::libs::daemon;
use crate::libs::formatter::format_span;
use crate::libs::messages::Message;
use crate::libs::pause::Pause;
use crate::{msg_error_anyhow, msg_info, msg_success};
use anyhow::Result;
use chrono::{Local, NaiveDateTime, Timelike};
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
}

/// Opens a pause now, or says anew why the one that is on is on.
pub fn pause(args: PauseArgs) -> Result<()> {
    let now = this_second();
    let Some(workday) = Workdays::new()?.fetch(now.date())? else {
        return Err(msg_error_anyhow!(Message::PauseWithoutWorkday));
    };
    if let Some(end) = workday.end {
        return Err(msg_error_anyhow!(Message::PauseAfterWorkday(clock(end))));
    }

    let reason = args.reason.or(args.named_reason).as_deref().and_then(worded);
    let counts = Config::read()?.monitor.unwrap_or_default().counts_as_work(reason.as_deref());
    let pauses = Pauses::new()?;

    if let Some(on) = pauses.by_hand()? {
        if on.start.date() == now.date() {
            return say_anew(&pauses, on, reason, counts, args.work, args.hold);
        }
        // Left on by a day no watcher followed: today's work ended it.
        pauses.end_by_hand(&on, workday.start)?;
    }

    let taken = ByHand {
        id: 0,
        start: now,
        reason,
        work: args.work || counts,
        held: args.hold,
    };
    pauses.begin_by_hand(&taken)?;
    msg_success!(Message::PauseTaken {
        at: clock(taken.start),
        because: because(&taken),
    });
    msg_info!(how_it_ends(&taken));
    Ok(())
}

/// Ends the pause that is on.
pub fn resume() -> Result<()> {
    let now = this_second();
    let pauses = Pauses::new()?;
    if let Some(on) = pauses.by_hand()? {
        match pauses.end_by_hand(&on, now)? {
            Some(length) => msg_success!(Message::PauseOver {
                length: format_span(&length),
                from: clock(on.start),
                to: clock(now),
                because: because(&on),
            }),
            None => msg_info!(Message::PauseTooShort),
        }
        return Ok(());
    }

    // Nothing to end is no failure: whoever comes back means the same thing
    // either way. What the day has already is said, so a pause the watcher
    // ended by itself is not looked for.
    let last = pauses.get_daily_pauses(now.date())?.into_iter().rfind(|pause| pause.protected);
    match last.and_then(|pause| pause.end.map(|end| (pause.start, end, aside(&pause)))) {
        Some((start, end, because)) => msg_info!(Message::NoPauseOnButLast {
            from: clock(start),
            to: clock(end),
            because,
        }),
        None => msg_info!(Message::NoPauseOn),
    }
    Ok(())
}

/// `kasl pause` said while one is on: the pause goes on, its reason may change.
fn say_anew(pauses: &Pauses, on: ByHand, reason: Option<String>, counts: bool, work: bool, hold: bool) -> Result<()> {
    let now = ByHand {
        work: work || if reason.is_some() { counts } else { on.work },
        held: hold || on.held,
        reason: reason.or_else(|| on.reason.clone()),
        ..on.clone()
    };
    if now == on {
        msg_info!(Message::PauseAlreadyOn {
            since: clock(on.start),
            because: because(&on),
        });
        return Ok(());
    }
    pauses.restate_by_hand(&now)?;
    msg_success!(Message::PauseRestated {
        since: clock(now.start),
        because: because(&now),
    });
    Ok(())
}

/// What ends the pause just taken, besides `kasl resume`.
fn how_it_ends(taken: &ByHand) -> Message {
    if taken.held || daemon::running_since().is_none() {
        Message::PauseEndsWithResume
    } else {
        Message::PauseEndsWithWork
    }
}

fn because(pause: &ByHand) -> String {
    aside(&Pause {
        reason: pause.reason.clone(),
        work: pause.work,
        ..Pause::detected(0, pause.start, None, None)
    })
}

/// What a sentence about a pause ends with: `: lunch`, `: meeting (work)`, or nothing.
pub fn aside(pause: &Pause) -> String {
    match pause.because().as_str() {
        "" => String::new(),
        words => format!(": {words}"),
    }
}

/// A reason as it is kept: trimmed, and none when there is nothing in it.
pub fn worded(reason: &str) -> Option<String> {
    Some(reason.trim()).filter(|reason| !reason.is_empty()).map(str::to_string)
}

fn clock(moment: NaiveDateTime) -> String {
    moment.format("%H:%M").to_string()
}

/// Now, as the day's tables keep a moment: whole seconds.
fn this_second() -> NaiveDateTime {
    let now = Local::now().naive_local();
    now.with_nanosecond(0).unwrap_or(now)
}
