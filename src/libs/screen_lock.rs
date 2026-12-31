//! Whether the screen of this session is locked.
//!
//! Somebody who locks the screen has left, and says so to the second; the
//! keyboard says it a minute later. And while it is locked, whatever moves the
//! mouse - a sleeve, a cat, a password being typed - is not work.
//!
//! Each system is asked in its own way: the session's flags on Windows, the
//! session's dictionary on macOS, logind's `LockedHint` on Linux, which the
//! desktops set and a bare window manager may not. One that does not answer
//! leaves the watcher with the keyboard, as it was before it knew of locks.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tracing::debug;

/// How often the system is asked.
const ASK_EVERY: Duration = Duration::from_secs(1);

/// How often one that did not answer is asked again: a session bus that came
/// up after the watcher answers in the end, and one that never will is left
/// alone.
const ASK_AGAIN: Duration = Duration::from_secs(60);

/// Keeps `locked` in step with the screen, on a thread of its own - so a system
/// slow to answer holds up nobody.
///
/// The thread ends when nobody else holds the flag.
pub fn follow(locked: &Arc<AtomicBool>) {
    let locked = Arc::downgrade(locked);
    std::thread::spawn(move || {
        let mut screen = system::Screen::new();
        let mut silent = false;
        while let Some(flag) = locked.upgrade() {
            let answer = screen.locked();
            flag.store(answer.unwrap_or(false), Ordering::Relaxed);
            drop(flag);
            if answer.is_none() && !silent {
                debug!("this system does not say whether the screen is locked");
            }
            silent = answer.is_none();
            std::thread::sleep(if silent { ASK_AGAIN } else { ASK_EVERY });
        }
    });
}

/// Whether the screen is locked now; `None` when the system does not say.
///
/// ```rust
/// // Whatever it answers, asking is harmless.
/// let _ = kasl::libs::screen_lock::locked();
/// ```
pub fn locked() -> Option<bool> {
    system::Screen::new().locked()
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    use std::ptr::null_mut;

    const CURRENT_SERVER: *mut c_void = null_mut();
    const CURRENT_SESSION: u32 = u32::MAX;
    /// `WTSSessionInfoEx` of `WTS_INFO_CLASS`.
    const SESSION_INFO_EX: u32 = 25;
    /// `WTSDisconnected`: another user is at the screen, or nobody is.
    const DISCONNECTED: i32 = 4;
    /// `WTS_SESSIONSTATE_LOCK` and `WTS_SESSIONSTATE_UNLOCK`.
    const LOCK: i32 = 0;
    const UNLOCK: i32 = 1;

    /// The head of `WTSINFOEXW`; the names and times after it are not read.
    #[repr(C)]
    struct InfoEx {
        level: u32,
        session: Session,
    }

    /// The head of `WTSINFOEX_LEVEL1_W`, aligned as the 64-bit times further
    /// down in it make it.
    #[repr(C, align(8))]
    struct Session {
        _id: u32,
        state: i32,
        flags: i32,
    }

    #[link(name = "wtsapi32")]
    unsafe extern "system" {
        fn WTSQuerySessionInformationW(server: *mut c_void, session: u32, class: u32, buffer: *mut *mut c_void, bytes: *mut u32) -> i32;
        fn WTSFreeMemory(memory: *mut c_void);
    }

    pub struct Screen;

    impl Screen {
        pub fn new() -> Self {
            Screen
        }

        pub fn locked(&mut self) -> Option<bool> {
            let mut buffer = null_mut();
            let mut bytes = 0u32;
            // SAFETY: both out-pointers live through the call, and the buffer
            // is read only when the call says it filled that much of it.
            let answered = unsafe { WTSQuerySessionInformationW(CURRENT_SERVER, CURRENT_SESSION, SESSION_INFO_EX, &mut buffer, &mut bytes) };
            if answered == 0 || buffer.is_null() {
                return None;
            }
            let answer = if bytes as usize >= size_of::<InfoEx>() {
                // SAFETY: the buffer is a WTSINFOEXW of at least this size,
                // allocated by the system and aligned for it.
                let info = unsafe { &*buffer.cast::<InfoEx>() };
                (info.level == 1).then_some((info.session.state, info.session.flags))
            } else {
                None
            };
            // SAFETY: the buffer came from the call above and is let go once.
            unsafe { WTSFreeMemory(buffer) };

            match answer? {
                (DISCONNECTED, _) | (_, LOCK) => Some(true),
                (_, UNLOCK) => Some(false),
                _ => None,
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{CStr, c_char, c_void};

    type Ref = *const c_void;

    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGSessionCopyCurrentDictionary() -> Ref;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
        fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
        fn CFGetTypeID(value: Ref) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFBooleanGetValue(value: Ref) -> u8;
        fn CFRelease(value: Ref);
    }

    pub struct Screen;

    impl Screen {
        pub fn new() -> Self {
            Screen
        }

        pub fn locked(&mut self) -> Option<bool> {
            // SAFETY: takes nothing; the dictionary it returns is ours to let go.
            let session = unsafe { CGSessionCopyCurrentDictionary() };
            if session.is_null() {
                // No window server: a login over ssh.
                return None;
            }
            let locked = flag(session, c"CGSSessionScreenIsLocked").unwrap_or(false);
            let on_console = flag(session, c"kCGSSessionOnConsoleKey").unwrap_or(true);
            // SAFETY: made above and let go once.
            unsafe { CFRelease(session) };
            Some(locked || !on_console)
        }
    }

    /// A yes or no of the session's dictionary; `None` when it is not there.
    fn flag(session: Ref, name: &CStr) -> Option<bool> {
        // SAFETY: `name` ends with a zero; the key is let go below, and the
        // value belongs to the dictionary, which outlives this call.
        unsafe {
            let key = CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8);
            if key.is_null() {
                return None;
            }
            let value = CFDictionaryGetValue(session, key);
            CFRelease(key);
            if value.is_null() {
                None
            } else if CFGetTypeID(value) == CFBooleanGetTypeID() {
                Some(CFBooleanGetValue(value) != 0)
            } else {
                Some(true)
            }
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod system {
    use zbus::blocking::Connection;
    use zbus::zvariant::OwnedValue;

    /// The session this process belongs to - or, for a watcher that belongs to
    /// none, the one its user has on the screen.
    const SESSION: &str = "/org/freedesktop/login1/session/auto";

    pub struct Screen {
        /// Kept between two questions, dropped when it fails.
        bus: Option<Connection>,
    }

    impl Screen {
        pub fn new() -> Self {
            Screen { bus: None }
        }

        pub fn locked(&mut self) -> Option<bool> {
            let bus = match self.bus.take() {
                Some(bus) => bus,
                None => Connection::system().ok()?,
            };
            let answer = bus
                .call_method(
                    Some("org.freedesktop.login1"),
                    SESSION,
                    Some("org.freedesktop.DBus.Properties"),
                    "Get",
                    &("org.freedesktop.login1.Session", "LockedHint"),
                )
                .ok()?;
            let value: OwnedValue = answer.body().deserialize().ok()?;
            self.bus = Some(bus);
            bool::try_from(value).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_runs_the_tests_is_not_locked_out() {
        // A machine that builds has either a screen somebody is at or none at
        // all. What this holds on to is the reading itself: a struct laid out
        // wrong answers nonsense, and nonsense is `Some(true)`.
        let answer = locked();
        println!("the screen: {answer:?}");
        if std::env::var_os("CI").is_some() {
            assert_ne!(answer, Some(true));
        }
    }

    #[test]
    fn the_flag_follows_the_screen() {
        let flag = Arc::new(AtomicBool::new(true));
        follow(&flag);
        for _ in 0..200 {
            if !flag.load(Ordering::Relaxed) || locked() == Some(true) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the flag was never set");
    }
}
