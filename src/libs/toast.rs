//! kasl's toasts: one way out to the desktop, under kasl's own name.
//!
//! Whatever kasl says on the desktop - an inbox issue, the day's own nudges -
//! is a [`Card`] shown by [`show`]: what it says, what a click opens, and the
//! decisions its buttons carry. How it reaches the screen on each system is
//! the `lacodda-toast` crate's; how a button press gets back to the watcher
//! is [`crate::libs::toast_action`].
//!
//! Whether to show one now is the caller's question, and [`quiet_now`] is the
//! answer to a part of it: nothing kasl says by itself appears in the quiet
//! hours. The answer to a button just pressed does - the person is there.
//!
//! `KASL_TOASTS` names a file the toasts go to instead of the desktop, one
//! JSON object per line: a test run must not pop real toasts.

use crate::libs::config::Config;
use crate::libs::data_storage::DataStorage;
use crate::libs::quiet_hours::QuietHours;
use crate::libs::toast_action::{Mailbox, ToastAction, ToastRequest};
use chrono::{Local, NaiveDateTime};
use lacodda_toast::{Button, Press, Sender, Stay, Toast};
use std::path::PathBuf;
use tracing::{debug, warn};

/// What the system files kasl's toasts and their settings under.
const SENDER_ID: &str = "lacodda.kasl";

/// The icon beside the name, written out of the binary on the first toast.
const ICON: &[u8] = include_bytes!("../../assets/toast-96.png");
const ICON_FILE: &str = "toast-logo.png";

/// Names a file to write the toasts to instead of showing them.
const RECORD_ENV: &str = "KASL_TOASTS";

/// One toast, as the part of kasl that has something to say puts it.
#[derive(Debug, Clone, Copy)]
pub struct Card<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// What a click on the toast opens; empty when there is nothing to open.
    pub url: &'a str,
    /// What the buttons are about: an issue's key, or a date.
    pub about: &'a str,
    pub actions: &'a [ToastAction],
    /// Stays on screen until acted on, where the system allows it.
    pub urgent: bool,
}

/// Shows a toast; whether it appeared.
///
/// A toast is never worth failing the work that led to it, so a failure is
/// logged and answered with `false`.
pub fn show(card: &Card) -> bool {
    let mut toast = Toast::new(card.title, card.body).stay(if card.urgent { Stay::UntilAnswered } else { Stay::Short });
    if !card.url.is_empty() {
        toast = toast.open(card.url);
    }
    for button in buttons(card.about, card.actions) {
        toast = toast.button(button);
    }

    let url = card.url.to_string();
    let about = card.about.to_string();
    let actions = card.actions.to_vec();
    match sender().show(&toast, move |press| pressed(press, &url, &about, &actions)) {
        Ok(shown) => {
            if let Some(reason) = shown.unsigned {
                debug!("The toast about {} went out without kasl's name: {}", card.about, reason);
            }
            debug!("Showed a toast about {}", card.about);
            true
        }
        Err(error) => {
            warn!("No toast about {}: {}", card.about, error);
            false
        }
    }
}

/// Whether the quiet hours cover this moment.
pub fn quiet_now() -> bool {
    quiet_at(Local::now().naive_local())
}

/// Whether the quiet hours cover `at`.
///
/// An entry that does not read is left out here and named by the watcher
/// ([`crate::libs::nudges`]) and by `kasl config check`. A config that cannot
/// be read asks for nothing.
pub fn quiet_at(at: NaiveDateTime) -> bool {
    let entries = Config::read().ok().and_then(|config| config.notifications).unwrap_or_default().quiet_hours;
    QuietHours::read(&entries).0.cover(at)
}

fn sender() -> Sender {
    let sender = Sender::new(SENDER_ID, "kasl").record_to(std::env::var_os(RECORD_ENV).filter(|path| !path.is_empty()).map(PathBuf::from));
    // An icon that cannot be written costs the icon, not the toast.
    match DataStorage::new().get_path(ICON_FILE) {
        Ok(path) if lacodda_toast::put_icon(&path, ICON).is_ok() => sender.icon(path),
        _ => sender,
    }
}

/// The buttons, each pointing at its own shortcut on Windows.
///
/// A shortcut that cannot be written costs that button and nothing else: a
/// toast with two buttons is still useful, and a toast that failed to appear
/// because of a file permission would not be.
#[cfg(windows)]
fn buttons(about: &str, actions: &[ToastAction]) -> Vec<Button> {
    actions
        .iter()
        .filter_map(|action| match crate::libs::toast_shortcut::ensure(*action, about) {
            Ok(uri) => Some(Button::new(action.label()).open(uri)),
            Err(error) => {
                warn!("No {} button on the toast about {}: {}", action.as_str(), about, error);
                None
            }
        })
        .collect()
}

/// Elsewhere the press comes back to this process; there is nothing to point at.
#[cfg(not(windows))]
fn buttons(_about: &str, actions: &[ToastAction]) -> Vec<Button> {
    actions.iter().map(|action| Button::new(action.label())).collect()
}

/// Carries out a press that came back to this process, as it does on Linux.
///
/// A button is posted to the mailbox rather than applied here, so a decision
/// is settled in one place on every system: the drain.
fn pressed(press: Press, url: &str, about: &str, actions: &[ToastAction]) {
    match press {
        Press::Body if url.is_empty() => {}
        Press::Body => {
            if let Err(error) = crate::libs::inbox::open_url(url) {
                warn!("Failed to open {} from a toast: {}", about, error);
            }
        }
        Press::Button(index) => {
            let Some(action) = actions.get(index) else { return };
            match Mailbox::open().and_then(|mailbox| mailbox.post(&ToastRequest::new(*action, about))) {
                Ok(()) => debug!("Posted {} {} from a toast button", action.as_str(), about),
                Err(error) => warn!("Failed to post {} {} from a toast button: {}", action.as_str(), about, error),
            }
        }
    }
}
