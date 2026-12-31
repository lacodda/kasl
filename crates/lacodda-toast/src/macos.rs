//! macOS: shown, not clickable.
//!
//! The notification centre reports a click only on an application's main run
//! loop, which a command-line program does not run. Buttons are left out
//! rather than shown dead; the toast's text has to name what to type.

use crate::{Error, Press, Sender, Shown, Toast};

pub fn show(_sender: &Sender, toast: &Toast, _pressed: impl FnOnce(Press) + Send + 'static) -> Result<Shown, Error> {
    let body = match &toast.note {
        Some(note) => format!("{}\n{note}", toast.body),
        None => toast.body.clone(),
    };
    let mut notification = notify_rust::Notification::new();
    notification.summary(&toast.title).body(&body);
    if let Some(picture) = toast.seen() {
        notification.image_path(&picture.path.to_string_lossy());
    }
    notification.show().map_err(|error| Error::Show(error.to_string()))?;
    Ok(Shown::default())
}
