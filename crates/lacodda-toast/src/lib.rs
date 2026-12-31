//! Desktop notifications under the program's own name and icon.
//!
//! A program in a terminal speaks there. One in the background - a watcher, a
//! build nobody is looking at, an application whose window is hidden - has only
//! the desktop, and a notification is worth its interruption only if it says
//! who is speaking and leads somewhere. This crate shows a toast with a
//! picture, a place to open and buttons, on three systems that differ in how
//! far a click can go:
//!
//! - **Windows**: WinRT directly, with protocol activation. The shell carries
//!   a click out, so the toast and its buttons work long after the program has
//!   exited, from the notification centre too. A program that stays
//!   ([`Sender::listens`]) hears its presses itself instead. The program
//!   registers itself as the sender, so its toasts carry its name and can be
//!   switched off on their own in the Windows settings. No PowerShell, no
//!   shortcut in the Start menu.
//! - **Linux**: D-Bus notifications with actions. A click comes back to the
//!   process that showed the toast, which has to be alive to hear it; what it
//!   does then is the `pressed` callback of [`Sender::show`].
//! - **macOS**: shown, not clickable. The system reports a click only on an
//!   application's main run loop, which a command-line program does not run.
//!
//! ```rust,no_run
//! use lacodda_toast::{Button, Press, Sender, Toast};
//!
//! # fn main() -> Result<(), lacodda_toast::Error> {
//! let sender = Sender::new("example.myapp", "myapp").icon("/data/myapp/icon.png");
//! let toast = Toast::new("Build finished", "in 34s")
//!     .open("https://example.com/builds/7")
//!     .button(Button::new("Show log").open("file:///data/myapp/build.log"));
//! sender.show(&toast, |press| match press {
//!     Press::Body => println!("open the build"),
//!     Press::Button(index) => println!("button {index}"),
//! })?;
//! # Ok(())
//! # }
//! ```
//!
//! When to hold a toast back is the program's to decide; the words people write
//! quiet hours in are read by [`quiet`], behind the `quiet-hours` feature.
//!
//! A test run must not pop real toasts on a developer's desktop, and a CI
//! runner has no desktop to pop them on: [`Sender::record_to`] writes each
//! toast to a file instead, one JSON object per line.

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "quiet-hours")]
pub mod quiet;

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "xdg.rs")]
mod platform;
#[cfg(any(windows, test))]
mod xml;

/// Why a toast did not appear.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The toast could not be put together.
    #[error("cannot prepare the notification: {0}")]
    Prepare(String),
    /// The system's notification service refused it, or there is none.
    #[error("cannot show the notification: {0}")]
    Show(String),
    /// The file [`Sender::record_to`] names could not be written.
    #[error("cannot write {path}: {source}")]
    Record { path: PathBuf, source: std::io::Error },
}

/// How long a toast stays on screen.
///
/// A hint: each system keeps its own idea of time, and the person can change
/// it. Wherever it leaves the screen, it stays in the notification centre.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stay {
    /// The few seconds the system gives any toast.
    #[default]
    Short,
    /// Longer than news that all went well: a failure. The same as
    /// [`Stay::Short`] where the system has no such thing.
    Long,
    /// Until somebody acts on it. Windows does this only for a toast with a
    /// button; Linux sends it as critical; macOS shows it like any other.
    UntilAnswered,
}

/// Where a toast puts its picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Across the whole toast, above the words: a frame of a video. Windows
    /// shows it 364 by 180, and cuts what does not fit.
    Wide,
    /// A square beside the words: a cover, a face.
    Square,
}

/// A picture of what a toast is about.
///
/// A file on this machine; one that is not there leaves the toast without a
/// picture. Windows takes PNG, JPEG and GIF, of up to 3 MB. Linux and macOS
/// have one place for a picture and put either shape in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picture {
    pub path: PathBuf,
    pub shape: Shape,
    /// What is on it, for somebody who is read the toast aloud.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt: String,
}

impl Picture {
    /// A picture across the toast.
    pub fn wide(path: impl Into<PathBuf>) -> Self {
        Self::shaped(path.into(), Shape::Wide)
    }

    /// A picture beside the words.
    pub fn square(path: impl Into<PathBuf>) -> Self {
        Self::shaped(path.into(), Shape::Square)
    }

    fn shaped(path: PathBuf, shape: Shape) -> Self {
        Self {
            path,
            shape,
            alt: String::new(),
        }
    }

    /// What is on it.
    #[must_use]
    pub fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = alt.into();
        self
    }
}

/// A button on a toast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Button {
    pub label: String,
    /// The address the shell opens on a press, on Windows: a URL, or a
    /// `file:` one. A button without it needs a program that is there to hear
    /// it ([`Sender::listens`]) and is not shown there otherwise, because a
    /// button that does nothing is worse than none. On Linux every press comes
    /// back to the caller ([`Press::Button`]), with an address or without.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    /// Whether it only takes the toast away; see [`Button::closing`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closes: bool,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            open: None,
            closes: false,
        }
    }

    /// A button that takes the toast away and does nothing else: "Not now".
    ///
    /// Windows does it by itself, whether the program is there or not. On
    /// Linux the press comes back like any other.
    pub fn closing(label: impl Into<String>) -> Self {
        Self {
            closes: true,
            ..Self::new(label)
        }
    }

    /// What a press opens.
    #[must_use]
    pub fn open(mut self, address: impl Into<String>) -> Self {
        self.open = Some(address.into());
        self
    }
}

/// One notification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Toast {
    pub title: String,
    pub body: String,
    /// A smaller line under the body: the command that says more, where a
    /// click cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// What a click on the toast itself opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<Button>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<Picture>,
    pub stay: Stay,
    /// Whether it appears without a sound. macOS is silent either way.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
}

impl Toast {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            ..Self::default()
        }
    }

    /// The smaller line under the body.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// What a click on the toast itself opens.
    #[must_use]
    pub fn open(mut self, address: impl Into<String>) -> Self {
        self.open = Some(address.into());
        self
    }

    /// Adds a button after the ones already there.
    #[must_use]
    pub fn button(mut self, button: Button) -> Self {
        self.buttons.push(button);
        self
    }

    /// A picture of what it is about.
    #[must_use]
    pub fn picture(mut self, picture: Picture) -> Self {
        self.picture = Some(picture);
        self
    }

    /// How long it stays on screen.
    #[must_use]
    pub fn stay(mut self, stay: Stay) -> Self {
        self.stay = stay;
        self
    }

    /// Makes no sound.
    #[must_use]
    pub fn silent(mut self) -> Self {
        self.silent = true;
        self
    }

    /// The picture, if its file is there.
    fn seen(&self) -> Option<&Picture> {
        self.picture.as_ref().filter(|picture| picture.path.is_file())
    }
}

/// What was pressed on a toast, where the press comes back to the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// The toast itself.
    Body,
    /// One of [`Toast::buttons`], by its place.
    Button(usize),
}

/// What became of a toast that went out.
#[derive(Debug, Default)]
pub struct Shown {
    /// Why the toast went out without the sender's name and icon, when it did.
    ///
    /// Only Windows keeps a register of senders. A toast that could not be
    /// signed is still shown, under its bare id.
    pub unsigned: Option<String>,
    /// Set once nothing more can be pressed on the toast, where presses come
    /// back to the program.
    over: Option<Arc<AtomicBool>>,
}

impl Shown {
    /// Whether this process is still waiting for a press on the toast.
    ///
    /// True until the toast is pressed or taken away - on Linux, and on
    /// Windows for a sender that [listens](Sender::listens): a process that
    /// exits before that leaves a toast whose buttons do nothing. A toast in
    /// the notification centre can still be pressed, so on Windows that may be
    /// long. Elsewhere there is nothing to wait for, and it is false from the
    /// start.
    pub fn waiting(&self) -> bool {
        self.over.as_ref().is_some_and(|over| !over.load(Ordering::Acquire))
    }
}

/// Who the toasts come from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sender {
    id: String,
    name: String,
    icon: Option<PathBuf>,
    record: Option<PathBuf>,
    listens: bool,
}

impl Sender {
    /// A sender by its id and the name a person reads.
    ///
    /// The id is what the system files the toasts and their settings under,
    /// `vendor.product` by custom: an AppUserModelID on Windows, with no
    /// spaces and at most 128 characters. It has to hold still from release to
    /// release, or the person's settings for the old one are left behind.
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            icon: None,
            record: None,
            listens: false,
        }
    }

    /// The icon shown beside the name: a PNG on disk, by its full path.
    ///
    /// [`put_icon`] writes one out of the binary. macOS shows none.
    #[must_use]
    pub fn icon(mut self, path: impl Into<PathBuf>) -> Self {
        self.icon = Some(path.into());
        self
    }

    /// Says that the program is still there when its toast is pressed: an
    /// application with a window, not a command that shows a toast and ends.
    ///
    /// On Windows a press on something without an address then comes back to
    /// `pressed`, as it does on Linux, and buttons without an address are
    /// shown. What has an address is still the shell's to open. Once the
    /// program has ended, a press on what is left of its toasts does nothing.
    /// It changes nothing on the other systems.
    #[must_use]
    pub fn listens(mut self) -> Self {
        self.listens = true;
        self
    }

    /// Sends the toasts to a file instead of the desktop: one JSON object per
    /// line, added at the end. `None` is the desktop.
    #[must_use]
    pub fn record_to(mut self, path: Option<PathBuf>) -> Self {
        self.record = path;
        self
    }

    /// Shows a toast, and returns as soon as the system has it.
    ///
    /// `pressed` hears what was pressed where the press comes back to the
    /// program - on Linux, and on Windows for a sender that
    /// [listens](Self::listens) - on a thread of its own, at most once. What
    /// the shell opens itself is not told, and on macOS nothing can be pressed.
    pub fn show(&self, toast: &Toast, pressed: impl FnOnce(Press) + Send + 'static) -> Result<Shown, Error> {
        match &self.record {
            Some(path) => record(path, toast).map(|()| Shown::default()),
            None => platform::show(self, toast, pressed),
        }
    }
}

fn record(path: &Path, toast: &Toast) -> Result<(), Error> {
    let line = serde_json::to_string(toast).map_err(|error| Error::Prepare(error.to_string()))?;
    // One write per toast: two processes appending at once must not
    // interleave halves of their lines.
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(format!("{line}\n").as_bytes()))
        .map_err(|source| Error::Record {
            path: path.to_path_buf(),
            source,
        })
}

/// Writes an icon compiled into the binary to `path`, unless it is there already.
///
/// A notification takes its icon by path, so one that ships inside the program
/// has to be put on disk first. Compared byte for byte, so a new icon the size
/// of the old one - a recoloured tile - is written too.
pub fn put_icon(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|on_disk| on_disk == bytes) {
        return Ok(());
    }
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recorded_toast_is_one_line_with_only_what_it_has() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("toasts.jsonl");
        let sender = Sender::new("lacodda.test", "test").record_to(Some(path.clone()));

        sender.show(&Toast::new("One", "two\nlines"), |_| {}).unwrap();
        let toast = Toast::new("Two", "")
            .note("myapp logs")
            .open("https://example.com")
            .button(Button::new("Log").open("file:///x.log"))
            .button(Button::closing("Later"))
            .picture(Picture::wide("frame.png").alt("A frame"))
            .stay(Stay::UntilAnswered)
            .silent();
        let shown = sender.show(&toast, |_| {}).unwrap();

        assert!(!shown.waiting());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            concat!(
                r#"{"title":"One","body":"two\nlines","stay":"short"}"#,
                "\n",
                r#"{"title":"Two","body":"","note":"myapp logs","open":"https://example.com","buttons":[{"label":"Log","open":"file:///x.log"},{"label":"Later","closes":true}],"picture":{"path":"frame.png","shape":"wide","alt":"A frame"},"stay":"until_answered","silent":true}"#,
                "\n",
            )
        );
    }

    #[test]
    fn a_record_that_cannot_be_written_names_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing").join("toasts.jsonl");
        let sender = Sender::new("lacodda.test", "test").record_to(Some(path));

        let error = sender.show(&Toast::new("One", "two"), |_| {}).unwrap_err();

        assert!(error.to_string().contains("toasts.jsonl"), "{error}");
    }

    #[test]
    fn an_icon_of_the_same_size_is_still_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("icon.png");
        put_icon(&path, b"new icon").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new icon");
        std::fs::write(&path, b"old icon").unwrap();
        put_icon(&path, b"new icon").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new icon");
    }
}
