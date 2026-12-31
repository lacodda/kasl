# ADR 0031: The toast crate serves an application too

- Status: accepted
- Date: 2026-12-31

## Context

`lacodda-toast` ([ADR 0022](0022-lacodda-toast-in-this-workspace.md)) was written for programs that show a toast and may be gone when it is pressed. The line's content workbench is the third to ask for it, and it is another kind of program: a desktop application that is running when its toast is pressed, shows a frame of the video the toast is about, and does the thing itself instead of opening an address. It went through a crate of its own for that, and signed its toasts as PowerShell in every build that was not installed.

## Decision

**A sender says that it listens.** `Sender::listens` is a promise about the program, not about a toast: it will be there. On Windows what has no address then comes back to the callback, as it always did on Linux; what has one is still the shell's. A program that does not promise gets what it got: nothing on the toast that would do nothing.

**The callback is the same one**, called at most once, on a thread of its own. No event loop, no window handle and no COM server registered for the user: presses after the program has ended are what addresses are for.

**The toasts that are listened to are held**, twenty at most, which is what the notification centre keeps of one sender. A press comes to the object that was shown, and it has to exist when a toast is pressed an hour later from the centre.

**A picture is one, wide or square.** Those are the two places a Windows toast has for it, and the other systems have one for both. A file that is not there leaves the toast without a picture, since the words are the news.

**A button may just close.** Windows carries it out by itself, so it is the one button a toast from any program can have beside an address, and it is what keeps a toast that stays until answered from having only answers somebody may not want to give.

**Quiet hours are read here and applied by the program.** The words (`mon-fri 18:00-09:00`) should mean the same in every program of the line. Holding a toast back is not the crate's: only the program knows which toast answers a button somebody has just pressed. The reader needs `chrono` and is behind a feature.

## Consequences

- Version 0.2.0: the structs have new fields, so a literal of `Toast` or `Button` no longer compiles; the builders do.
- kasl's own `quiet_hours` module is gone, and its config reads through the crate.
- On macOS nothing can be pressed still. An application there has the run loop a press needs, but not through this crate yet.
