//! Linux and the other XDG desktops: D-Bus notifications with actions.

use crate::{Error, Press, Sender, Shown, Stay, Toast};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The action a click on the notification itself sends.
const BODY: &str = "default";

pub fn show(sender: &Sender, toast: &Toast, pressed: impl FnOnce(Press) + Send + 'static) -> Result<Shown, Error> {
    let mut notification = notify_rust::Notification::new();
    notification.appname(&sender.name).summary(&toast.title).body(&body(toast));
    if let Some(icon) = &sender.icon {
        notification.icon(&icon.to_string_lossy());
    }
    if let Some(picture) = toast.seen() {
        notification.image_path(&picture.path.to_string_lossy());
    }
    if toast.silent {
        notification.hint(notify_rust::Hint::SuppressSound(true));
    }
    if toast.stay == Stay::UntilAnswered {
        notification.urgency(notify_rust::Urgency::Critical);
    }
    if toast.open.is_some() {
        notification.action(BODY, "Open");
    }
    for (index, button) in toast.buttons.iter().enumerate() {
        notification.action(&index.to_string(), &button.label);
    }

    let handle = notification.show().map_err(|error| Error::Show(error.to_string()))?;
    if toast.open.is_none() && toast.buttons.is_empty() {
        return Ok(Shown::default());
    }
    // Waiting blocks until the notification is closed, so it has a thread of
    // its own.
    let over = Arc::new(AtomicBool::new(false));
    let done = over.clone();
    std::thread::spawn(move || {
        handle.wait_for_action(|action| {
            if let Some(press) = press(action) {
                pressed(press);
            }
        });
        done.store(true, Ordering::Release);
    });
    Ok(Shown {
        unsigned: None,
        over: Some(over),
    })
}

/// What an action's id means; `None` for the notification being closed.
fn press(action: &str) -> Option<Press> {
    if action == BODY {
        return Some(Press::Body);
    }
    action.parse().ok().map(Press::Button)
}

/// The body with the note under it, escaped for the markup most notification
/// servers read a body as.
fn body(toast: &Toast) -> String {
    let text = match &toast.note {
        Some(note) => format!("{}\n{note}", toast.body),
        None => toast.body.clone(),
    };
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_is_a_press_and_a_closing_is_not() {
        assert_eq!(press("default"), Some(Press::Body));
        assert_eq!(press("1"), Some(Press::Button(1)));
        assert_eq!(press("__closed"), None);
    }

    #[test]
    fn the_body_is_text_not_markup() {
        let toast = Toast::new("", "<b>1 & 2</b>").note("myapp logs");
        assert_eq!(body(&toast), "&lt;b&gt;1 &amp; 2&lt;/b&gt;\nmyapp logs");
    }
}
