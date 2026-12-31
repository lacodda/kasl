# ADR 0022: kasl shows its own toasts, through a crate that lives here

- Status: accepted, extended by [ADR 0031](0031-the-toast-crate-serves-an-application-too.md)
- Date: 2026-12-11

## Context

On Windows kasl's toasts went through `win-toast-notify`, which writes a script and starts PowerShell for each one. The sender was PowerShell: its name and icon on the toast, its line in the system's notification settings - so switching kasl's toasts off meant switching PowerShell's off - and a process started for every toast. The day's own toasts ([ADR 0023](0023-the-days-own-toasts-and-quiet-hours.md)) made that the face of more than the inbox.

Windows takes a toast from any program that names an AppUserModelID, and shows the name and the icon registered for that ID. Calling it directly is a few dozen lines over the `windows` crate, plus the registration, the toast's XML and its escaping.

turnout, the line's developer switchboard, needs the same three things on the same three systems and has asked for them. The line's rule is a shared crate once a second consumer is visible.

## Decision

**`lacodda-toast` shows a toast under the program's own name.** A `Sender` is an ID, a name and an icon; a `Toast` is a title, a body, what a click opens, buttons, and how long it stays. On Windows it is WinRT called in-process; on Linux and macOS it is `notify-rust`, which kasl used there already. What a system cannot do is left out rather than drawn dead: macOS cannot report a click, so a toast has no buttons there.

**The registration is in the user's registry and nowhere else**: `HKCU\Software\Classes\AppUserModelId\lacodda.kasl`, with the name and the path of the icon, written by the first toast. No installer step and no Start menu shortcut, so a kasl from `cargo install` has its name too.

**The buttons stay shortcuts.** A button of a toast from a program without a COM activator can only open a URI. kasl writes one `.lnk` per action and subject, the button opens it, and the running watcher does the work - as before, and the crate knows nothing of it: to it a button is a label and an address.

**It is a crate of this workspace, with its own version**, published to crates.io from here by `publish.yml` before kasl and only when its version is new - the way `lacodda-seal` lives in efema's workspace and `lacodda-ocr` in nooma's. A kasl release that does not touch it must not make turnout move its dependency.

**`Sender::record_to` sends toasts to a file** instead of the desktop, and kasl sets it from `KASL_TOASTS`. A test of what is said and when needs no desktop, and a test run pops nothing.

## Consequences

- The toasts are kasl's in the system's settings. Whoever had silenced PowerShell's toasts will see kasl's again and can silence kasl's alone.
- The registry entry outlives an uninstall, as the data directory does. It holds a name and a path.
- The first version goes to crates.io by hand, as every first one in the line does: a trusted publisher cannot be attached to a crate that does not exist.
- A toast that cannot be shown is an error the caller sees. kasl writes it to its log and goes on: a toast is not worth the day's record.
