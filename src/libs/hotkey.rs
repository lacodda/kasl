//! One key for leaving and coming back, from whatever window is in front.
//!
//! `hotkeys.pause` names it. The watcher asks Windows for the combination and
//! hears that one alone; every other key stays between the person and the
//! program they type in. A press takes a pause, or ends the one that is on,
//! and a toast answers - in the quiet hours too, since somebody just pressed.
//!
//! Elsewhere a program in the background cannot have a key to itself: X11 has
//! no way that a second program would not break, and Wayland has none at all.
//! There the desktop's own shortcuts run `kasl pause --toggle`.

use crate::libs::by_hand::{self, Back, Taken, Toggled, aside, stated};
use crate::libs::config::Config;
use crate::libs::formatter::format_span;
use crate::libs::toast::{self, Card};
use crate::libs::toast_action::Ask;
use crate::libs::watcher_record;
use anyhow::Result;
use chrono::NaiveDateTime;
use lacodda_toast::Stay;
use std::fmt;
use tracing::{debug, warn};

/// A key and the modifiers held with it, as Windows numbers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    modifiers: u32,
    key: u32,
}

/// The modifiers, in the order they are written: `MOD_CONTROL`, `MOD_ALT`,
/// `MOD_SHIFT`, `MOD_WIN`.
const MODIFIERS: [(&str, u32); 4] = [("ctrl", 2), ("alt", 1), ("shift", 4), ("win", 8)];

/// The keys with a name of their own, by their virtual-key code.
const NAMED: [(&str, u32); 12] = [
    ("pause", 0x13),
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("insert", 0x2D),
    ("delete", 0x2E),
];

const F1: u32 = 0x70;

impl Hotkey {
    /// Reads `ctrl+alt+p`, or says why it cannot be a hotkey.
    pub fn parse(text: &str) -> Result<Hotkey, String> {
        let words: Vec<String> = text.split('+').map(|word| word.trim().to_lowercase()).collect();
        let Some((last, held)) = words.split_last().filter(|(last, _)| !last.is_empty()) else {
            return Err("write it as ctrl+alt+p".to_string());
        };
        let mut modifiers = 0;
        for word in held {
            match MODIFIERS.iter().find(|(name, _)| name == word) {
                Some((_, bit)) => modifiers |= bit,
                None => return Err(format!("'{word}' is not one of ctrl, alt, shift and win")),
            }
        }
        let Some(key) = key_code(last) else {
            return Err(format!("'{last}' is not a key it can be: a letter, a digit, f1 to f24, or one of {}", names()));
        };
        // Alone, or with shift, a key is something people type.
        let typed = (0x20..F1).contains(&key);
        if typed && modifiers & !4 == 0 {
            return Err(format!("'{last}' needs ctrl, alt or win with it, or nobody could type it any more"));
        }
        Ok(Hotkey { modifiers, key })
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, bit) in MODIFIERS {
            if self.modifiers & bit != 0 {
                write!(f, "{name}+")?;
            }
        }
        match self.key {
            code @ F1..=0x87 => write!(f, "f{}", code - F1 + 1),
            code => match NAMED.iter().find(|(_, named)| *named == code) {
                Some((name, _)) => f.write_str(name),
                None => write!(f, "{}", char::from_u32(code).unwrap_or('?').to_ascii_lowercase()),
            },
        }
    }
}

fn key_code(word: &str) -> Option<u32> {
    let mut letters = word.chars();
    if let (Some(one), None) = (letters.next(), letters.next()) {
        return one.is_ascii_alphanumeric().then(|| one.to_ascii_uppercase() as u32);
    }
    if let Some(number) = word.strip_prefix('f').and_then(|number| number.parse::<u32>().ok()) {
        return (1..=24).contains(&number).then(|| F1 + number - 1);
    }
    NAMED.iter().find(|(name, _)| *name == word).map(|(_, code)| *code)
}

fn names() -> String {
    NAMED.map(|(name, _)| name).join(", ")
}

/// Hears the hotkey for as long as the watcher runs.
///
/// A key that is not configured, does not read, or belongs to another program
/// is no reason to stop recording: it is written down for `kasl doctor`, and
/// said in a toast.
pub async fn run() {
    let wanted = Config::read().ok().and_then(|config| config.hotkeys).and_then(|hotkeys| hotkeys.pause);
    let trouble = match wanted {
        None => None,
        Some(text) => match Hotkey::parse(&text).and_then(|hotkey| listen(hotkey).map(|presses| (hotkey, presses))) {
            Ok((hotkey, mut presses)) => {
                note(None);
                debug!("{hotkey} takes a pause and ends it");
                while presses.recv().await.is_some() {
                    pressed(by_hand::this_second());
                }
                // The thread that hears the key is gone; the watcher starts anew.
                return;
            }
            Err(why) => Some(format!("{text}: {why}")),
        },
    };
    if let Some(trouble) = &trouble {
        warn!("hotkeys.pause {trouble}");
        if !toast::quiet_now() {
            answer("No hotkey for a pause", trouble, Vec::new());
        }
    }
    note(trouble);
    std::future::pending().await
}

fn note(trouble: Option<String>) {
    if let Err(error) = watcher_record::hotkey(trouble) {
        warn!("The hotkey's state could not be written down: {error:#}");
    }
}

/// Takes a pause or ends it, and says which.
pub fn pressed(now: NaiveDateTime) {
    let clock = |moment: NaiveDateTime| moment.format("%H:%M").to_string();
    match by_hand::toggle(now, None, false, false) {
        Ok(Toggled::Left(taken)) => {
            let pause = taken.pause();
            let title = match taken {
                Taken::Now(_) => format!("Paused at {}", clock(pause.start)),
                _ => format!("Paused since {}", clock(pause.start)),
            };
            let asks = by_hand::asks(pause.id).unwrap_or_default();
            answer(&title, "The same key ends it, and so does getting back to work.", asks);
        }
        Ok(Toggled::Back(Back::Over { pause, end, length })) => {
            let body = format!("{} - {}{}", clock(pause.start), clock(end), aside(&stated(&pause)));
            answer(&format!("Back after {}", format_span(&length)), &body, Vec::new());
        }
        Ok(Toggled::Back(_)) => answer("Back", "Less than a minute: nothing is recorded.", Vec::new()),
        Err(error) => answer("Not paused", &format!("{error:#}"), Vec::new()),
    }
}

fn answer(title: &str, body: &str, asks: Vec<Ask>) {
    toast::show(&Card {
        title,
        body,
        url: "",
        about: "pause",
        asks,
        stay: Stay::Short,
    });
}

/// Asks the system for the combination, and passes on each press of it.
#[cfg(not(windows))]
fn listen(_hotkey: Hotkey) -> Result<tokio::sync::mpsc::UnboundedReceiver<()>, String> {
    Err(ELSEWHERE.to_string())
}

/// What a hotkey comes to where a background program cannot have one.
pub const ELSEWHERE: &str = "kasl has a hotkey on Windows only; have the desktop's own shortcuts run `kasl pause --toggle`";

#[cfg(windows)]
use system::listen;

#[cfg(windows)]
mod system {
    use super::Hotkey;
    use std::ptr::null_mut;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use winapi::um::errhandlingapi::GetLastError;
    use winapi::um::winuser::{GetMessageW, MSG, RegisterHotKey, WM_HOTKEY};

    /// The combination does not repeat while it is held down.
    const MOD_NOREPEAT: u32 = 0x4000;
    /// `ERROR_HOTKEY_ALREADY_REGISTERED`
    const TAKEN: u32 = 1409;

    /// Presses arrive as messages of the thread that asked for the key, so it
    /// is a thread of its own, there for nothing else.
    pub fn listen(hotkey: Hotkey) -> Result<UnboundedReceiver<()>, String> {
        let (presses, heard) = unbounded_channel();
        let (asked, answer) = std::sync::mpsc::channel();
        let hears = std::thread::Builder::new().name("hotkey".to_string()).spawn(move || {
            // SAFETY: no window; the key is this thread's until it ends.
            let granted = unsafe { RegisterHotKey(null_mut(), 1, hotkey.modifiers | MOD_NOREPEAT, hotkey.key) } != 0;
            // SAFETY: reads this thread's last error, set by the call above.
            let error = if granted { 0 } else { unsafe { GetLastError() } };
            let _ = asked.send(match (granted, error) {
                (true, _) => Ok(()),
                (false, TAKEN) => Err("another program has this key".to_string()),
                (false, _) => Err(format!("Windows refused it: {}", std::io::Error::from_raw_os_error(error as i32))),
            });
            if !granted {
                return;
            }
            // SAFETY: a zeroed MSG is a valid one to be filled in.
            let mut message: MSG = unsafe { std::mem::zeroed() };
            // SAFETY: `message` lives through the loop; 0 is WM_QUIT and -1 an error.
            while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
                if message.message == WM_HOTKEY && presses.send(()).is_err() {
                    return;
                }
            }
        });
        hears.map_err(|error| format!("no thread to hear it on: {error}"))?;
        answer.recv().map_err(|_| "the thread that asks for it ended".to_string())?.map(|()| heard)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_key_is_one_programs_at_a_time() {
            // Nobody's keyboard has it, so the test takes it from nobody.
            let hotkey = Hotkey::parse("ctrl+alt+shift+win+f24").unwrap();
            let first = listen(hotkey).unwrap();
            assert_eq!(listen(hotkey).unwrap_err(), "another program has this key");
            drop(first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hotkey_reads_as_it_is_written() {
        for (text, written) in [
            ("ctrl+alt+p", "ctrl+alt+p"),
            ("Alt + Ctrl + P", "ctrl+alt+p"),
            ("win+shift+0", "shift+win+0"),
            ("f13", "f13"),
            ("pause", "pause"),
            ("ctrl+pagedown", "ctrl+pagedown"),
            ("shift+f24", "shift+f24"),
        ] {
            assert_eq!(Hotkey::parse(text).unwrap().to_string(), written);
        }
    }

    #[test]
    fn what_cannot_be_a_hotkey_says_why() {
        for (text, why) in [
            ("", "write it as"),
            ("ctrl+", "write it as"),
            ("p", "needs ctrl, alt or win"),
            ("shift+p", "needs ctrl, alt or win"),
            ("space", "needs ctrl, alt or win"),
            ("cmd+p", "'cmd' is not one of"),
            ("ctrl+f25", "'f25' is not a key"),
            ("ctrl+\u{439}", "'\u{439}' is not a key"),
        ] {
            let said = Hotkey::parse(text).unwrap_err();
            assert!(said.contains(why), "{text:?}: {said}");
        }
    }
}
