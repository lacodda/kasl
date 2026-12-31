//! Windows: WinRT, and the register of who sends notifications.

use crate::{Error, Press, Sender, Shown, Toast, xml};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastDismissalReason, ToastDismissedEventArgs, ToastNotification, ToastNotificationManager};
use windows::core::{HSTRING, IInspectable, Interface, Ref};

/// How many toasts are listened to at once. The notification centre keeps
/// twenty of one sender; an older one is gone from it.
const HEARD: usize = 20;

/// The toasts that are listened to. A press comes to the object that was
/// shown, so it lives until the toast is over.
static LISTENED: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());

pub fn show(sender: &Sender, toast: &Toast, pressed: impl FnOnce(Press) + Send + 'static) -> Result<Shown, Error> {
    // Before the toast, so the first one already carries the sender's name. A
    // failure here costs the name and the icon, not the toast.
    let unsigned = register(sender).err().map(|error| error.to_string());

    let prepare = |error: windows::core::Error| Error::Prepare(error.to_string());
    let notification = notification(toast, sender.listens).map_err(prepare)?;
    let over = match sender.listens {
        true => Some(listen(&notification, pressed).map_err(prepare)?),
        false => None,
    };
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(&sender.id))
        .and_then(|notifier| notifier.Show(&notification))
        .map_err(|error| Error::Show(error.to_string()))?;
    if over.is_some() {
        let mut listened = LISTENED.lock().unwrap_or_else(PoisonError::into_inner);
        listened.push_back(notification);
        if listened.len() > HEARD {
            listened.pop_front();
        }
    }
    Ok(Shown { unsigned, over })
}

fn notification(toast: &Toast, listens: bool) -> windows::core::Result<ToastNotification> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(xml::toast(toast, listens)))?;
    ToastNotification::CreateToastNotification(&document)
}

/// Has a press on the toast told to `pressed`; the answer turns true once
/// there is nothing left to press.
fn listen(notification: &ToastNotification, pressed: impl FnOnce(Press) + Send + 'static) -> windows::core::Result<Arc<AtomicBool>> {
    let over = Arc::new(AtomicBool::new(false));

    let (pressed, done) = (Mutex::new(Some(pressed)), over.clone());
    notification.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |toast, said| {
        let said = said.as_ref().and_then(|said| said.cast::<ToastActivatedEventArgs>().ok());
        let arguments = said.and_then(|said| said.Arguments().ok()).unwrap_or_default();
        let pressed = pressed.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let (Some(pressed), Some(press)) = (pressed, xml::press(&arguments.to_string_lossy())) {
            pressed(press);
        }
        done.store(true, Ordering::Release);
        forget(toast.as_ref());
        Ok(())
    }))?;

    let done = over.clone();
    notification.Dismissed(&TypedEventHandler::new(
        move |toast: Ref<ToastNotification>, why: Ref<ToastDismissedEventArgs>| {
            // Off the screen by itself, it waits in the notification centre.
            if why.as_ref().and_then(|why| why.Reason().ok()) != Some(ToastDismissalReason::TimedOut) {
                done.store(true, Ordering::Release);
                forget(toast.as_ref());
            }
            Ok(())
        },
    ))?;

    let done = over.clone();
    notification.Failed(&TypedEventHandler::new(move |toast: Ref<ToastNotification>, _| {
        done.store(true, Ordering::Release);
        forget(toast.as_ref());
        Ok(())
    }))?;
    Ok(over)
}

/// Lets go of a toast that is over.
fn forget(toast: Option<&ToastNotification>) {
    let Some(toast) = toast else { return };
    LISTENED.lock().unwrap_or_else(PoisonError::into_inner).retain(|listened| listened != toast);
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
        for listens in [false, true] {
            notification(&xml::tests::hostile(), listens).unwrap();
            notification(&Toast::new("", ""), listens).unwrap();
        }
    }

    /// Nothing is shown here, so nothing is over either.
    #[test]
    fn a_toast_that_is_listened_to_is_waited_for() {
        let toast = notification(&Toast::new("a", "b"), true).unwrap();
        let over = listen(&toast, |_| unreachable!("nobody pressed it")).unwrap();
        let shown = Shown {
            unsigned: None,
            over: Some(over.clone()),
        };
        assert!(shown.waiting());
        over.store(true, Ordering::Release);
        assert!(!shown.waiting());
    }
}
