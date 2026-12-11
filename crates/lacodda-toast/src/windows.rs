//! Windows: WinRT, and the register of who sends notifications.

use crate::{Error, Press, Sender, Shown, Toast, xml};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::core::HSTRING;

pub fn show(sender: &Sender, toast: &Toast, _pressed: impl FnOnce(Press) + Send + 'static) -> Result<Shown, Error> {
    // Before the toast, so the first one already carries the sender's name. A
    // failure here costs the name and the icon, not the toast.
    let unsigned = register(sender).err().map(|error| error.to_string());

    let notification = notification(toast).map_err(|error| Error::Prepare(error.to_string()))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&sender.id))
        .and_then(|notifier| notifier.Show(&notification))
        .map_err(|error| Error::Show(error.to_string()))?;
    Ok(Shown { unsigned, waiter: None })
}

fn notification(toast: &Toast) -> windows::core::Result<ToastNotification> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(xml::toast(toast)))?;
    ToastNotification::CreateToastNotification(&document)
}

/// Registers the program as a sender of notifications, for this user.
///
/// An unpackaged program is known to the notification platform by its
/// application id; `DisplayName` and `IconUri` under this key are what the
/// toast's header and the Windows settings show for it. Without them the toast
/// appears under a bare id. Written every time: two values, and they follow
/// the icon wherever the program's data went.
fn register(sender: &Sender) -> windows::core::Result<()> {
    let key = windows_registry::CURRENT_USER.create(format!(r"Software\Classes\AppUserModelId\{}", sender.id))?;
    key.set_string("DisplayName", &sender.name)?;
    if let Some(icon) = &sender.icon {
        key.set_string("IconUri", icon.to_string_lossy())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows itself reads the XML, so this is not our idea of well-formed.
    #[test]
    fn windows_reads_the_toast_it_is_given() {
        notification(&xml::tests::hostile()).unwrap();
        notification(&Toast::new("", "")).unwrap();
    }
}
