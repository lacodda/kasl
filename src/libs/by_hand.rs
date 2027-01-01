//! A pause a person takes themselves: what taking, ending and naming one does
//! to the day, whoever asks.
//!
//! `kasl pause` asks from a terminal, a [hotkey](crate::libs::hotkey) from
//! anywhere, and a toast's button after the fact. All of them come here, so a
//! pause is the same pause however it was said.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::by_hand::{self, Toggled};
//!
//! match by_hand::toggle(by_hand::this_second(), None, false, false)? {
//!     Toggled::Left(taken) => println!("away since {}", taken.pause().start),
//!     Toggled::Back(_) => println!("back"),
//! }
//! # Ok(())
//! # }
//! ```

use crate::db::day_bounds::{self, DayBounds};
use crate::db::pauses::{ByHand, Pauses};
use crate::db::workdays::Workdays;
use crate::libs::config::{Config, MonitorConfig};
use crate::libs::day_delivery;
use crate::libs::messages::Message;
use crate::libs::pause::Pause;
use crate::libs::toast_action::{Ask, ToastAction};
use crate::{libs::issue_key, msg_error_anyhow};
use anyhow::Result;
use chrono::{Local, NaiveDateTime, TimeDelta, Timelike};

/// How many of `monitor.work_reasons` a toast has room for.
const REASONS_ON_A_TOAST: usize = 3;

/// The longest reason that fits a button.
const LONGEST_ON_A_BUTTON: usize = 24;

/// What an upload queued by naming a pause of a past day is explained with.
const QUEUED_BECAUSE: &str = "a pause was named";

/// What asking for a pause came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// It is on from now.
    Now(ByHand),
    /// One was on, and goes on under another reason.
    Restated(ByHand),
    /// One was on, and nothing was said that it did not say already.
    Already(ByHand),
}

impl Taken {
    /// The pause that is on.
    pub fn pause(&self) -> &ByHand {
        match self {
            Taken::Now(pause) | Taken::Restated(pause) | Taken::Already(pause) => pause,
        }
    }
}

/// What coming back came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    /// The pause ended.
    Over { pause: ByHand, end: NaiveDateTime, length: TimeDelta },
    /// It was too short to be one, and is gone.
    TooShort,
    /// None was on; the last one the day has, if any.
    NothingOn(Option<Pause>),
}

/// What the one key for both came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Toggled {
    Left(Taken),
    Back(Back),
}

/// Opens a pause at `now`, or says anew why the one that is on is on.
///
/// A reason in `monitor.work_reasons` counts as work, and so does any with
/// `work`. Refused on a day that has not begun, or is over.
pub fn take(now: NaiveDateTime, reason: Option<&str>, work: bool, hold: bool) -> Result<Taken> {
    let bounds = DayBounds::read()?;
    let today = bounds.of(now);
    let Some(workday) = Workdays::new()?.fetch(today)? else {
        return Err(msg_error_anyhow!(Message::PauseWithoutWorkday));
    };
    if let Some(end) = workday.end {
        return Err(msg_error_anyhow!(Message::PauseAfterWorkday(end.format("%H:%M").to_string())));
    }

    let reason = reason.and_then(worded);
    let counts = monitor()?.counts_as_work(reason.as_deref());
    let pauses = Pauses::new()?;

    if let Some(on) = pauses.by_hand()? {
        if bounds.of(on.start) == today {
            let anew = ByHand {
                work: work || if reason.is_some() { counts } else { on.work },
                held: hold || on.held,
                reason: reason.or_else(|| on.reason.clone()),
                ..on.clone()
            };
            if anew == on {
                return Ok(Taken::Already(on));
            }
            pauses.restate_by_hand(&anew)?;
            return Ok(Taken::Restated(anew));
        }
        // Left on by a day no watcher followed: today's work ended it.
        pauses.end_by_hand(&on, workday.start)?;
    }

    let mut taken = ByHand {
        id: 0,
        start: now,
        reason,
        work: work || counts,
        held: hold,
    };
    taken.id = pauses.begin_by_hand(&taken)?;
    Ok(Taken::Now(taken))
}

/// Ends the pause that is on, at `now`.
pub fn come_back(now: NaiveDateTime) -> Result<Back> {
    let pauses = Pauses::new()?;
    if let Some(pause) = pauses.by_hand()? {
        return Ok(match pauses.end_by_hand(&pause, now)? {
            Some(length) => Back::Over { pause, end: now, length },
            None => Back::TooShort,
        });
    }
    let last = pauses.get_daily_pauses(day_bounds::day_of(now)?)?.into_iter().rfind(|pause| pause.protected);
    Ok(Back::NothingOn(last))
}

/// Ends the pause that is on, or takes one when none is.
pub fn toggle(now: NaiveDateTime, reason: Option<&str>, work: bool, hold: bool) -> Result<Toggled> {
    // One left on by an earlier day is not what the key is pressed to end.
    let bounds = DayBounds::read()?;
    let on = Pauses::new()?.by_hand()?.is_some_and(|on| bounds.of(on.start) == bounds.of(now));
    Ok(if on {
        Toggled::Back(come_back(now)?)
    } else {
        Toggled::Left(take(now, reason, work, hold)?)
    })
}

/// Says why somebody was away, about a pause already on record or still on.
///
/// The person's word about a pause of the watcher's goes over what the watcher
/// saw, as `kasl pauses add` puts it: removing it gives the detected pause
/// back. Returns the pause as it stands now, or `None` when `id` is no pause
/// any more.
pub fn name(id: i64, reason: &str) -> Result<Option<Pause>> {
    let pauses = Pauses::new()?;
    let reason = worded(reason);
    let work = monitor()?.counts_as_work(reason.as_deref());

    if let Some(on) = pauses.by_hand()?.filter(|on| on.id == id) {
        let anew = ByHand { reason, work, ..on };
        pauses.restate_by_hand(&anew)?;
        return Ok(Some(stated(&anew)));
    }

    let Some(shown) = i32::try_from(id).ok().map(|id| pauses.shown(id)).transpose()?.flatten() else {
        return Ok(None);
    };
    let Some(end) = shown.pause.end else {
        return Ok(None);
    };
    let mut named = Pause {
        reason,
        work,
        protected: true,
        source: None,
        ..shown.pause.clone()
    };
    if shown.pause.protected {
        pauses.restate_by_hand(&ByHand {
            id,
            start: named.start,
            reason: named.reason.clone(),
            work,
            held: false,
        })?;
    } else if let Some(known) = pauses.find_overlapping(named.start, end, true)? {
        // Somebody has said it already, from another button or a terminal.
        return Ok(Some(known));
    } else {
        named.id = i32::try_from(pauses.insert_stated(&named)?)?;
    }
    let bounds = DayBounds::read()?;
    let date = bounds.of(named.start);
    if date != bounds.of(Local::now().naive_local()) {
        day_delivery::queue_changed_days(&[date], QUEUED_BECAUSE)?;
    }
    Ok(Some(named))
}

/// The buttons that say why pause `id` was taken: the reasons that count as
/// work, which are the ones that change the day.
///
/// None when `monitor.work_reasons` is empty. A reason a button cannot hold is
/// left to `kasl pauses`.
pub fn asks(id: i64) -> Result<Vec<Ask>> {
    Ok(monitor()?
        .work_reasons
        .iter()
        .filter_map(|reason| worded(reason))
        .filter(|reason| reason.chars().count() <= LONGEST_ON_A_BUTTON)
        .take(REASONS_ON_A_TOAST)
        .map(|reason| Ask {
            action: ToastAction::Away,
            about: format!("{id}:{}", issue_key::file_stem(&reason)),
            label: capitalized(&reason),
        })
        .collect())
}

/// Reads back what [`asks`] put on a button: the pause and the reason.
pub fn asked(about: &str) -> Option<(i64, String)> {
    let (id, reason) = about.split_once(':')?;
    Some((id.parse().ok()?, issue_key::from_file_stem(reason)?))
}

/// The pause that is on, as the day's tables will show it once it is over.
pub fn stated(pause: &ByHand) -> Pause {
    Pause {
        reason: pause.reason.clone(),
        work: pause.work,
        protected: true,
        ..Pause::detected(i32::try_from(pause.id).unwrap_or_default(), pause.start, None, None)
    }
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

/// Now, as the day's tables keep a moment: whole seconds.
pub fn this_second() -> NaiveDateTime {
    let now = Local::now().naive_local();
    now.with_nanosecond(0).unwrap_or(now)
}

fn monitor() -> Result<MonitorConfig> {
    Ok(Config::read()?.monitor.unwrap_or_default())
}

fn capitalized(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_carries_its_reason_there_and_back() {
        for reason in ["meeting", "1:1", "\u{441}\u{442}\u{435}\u{43d}\u{434}\u{430}\u{43f}", "on call / rota #2"] {
            let about = format!("412:{}", issue_key::file_stem(reason));
            assert!(issue_key::check(&about).is_ok(), "{about} has to pass for a key on a command line");
            assert_eq!(asked(&about), Some((412, reason.to_string())));
        }
        for broken in ["", "412", "meeting", "x:meeting", "412:_ZZ", "412:_D0"] {
            assert_eq!(asked(broken), None, "{broken:?}");
        }
    }

    #[test]
    fn a_label_opens_with_a_capital() {
        assert_eq!(capitalized("meeting"), "Meeting");
        assert_eq!(
            capitalized("\u{441}\u{442}\u{435}\u{43d}\u{434}\u{430}\u{43f}"),
            "\u{421}\u{442}\u{435}\u{43d}\u{434}\u{430}\u{43f}"
        );
        assert_eq!(capitalized(""), "");
    }
}
