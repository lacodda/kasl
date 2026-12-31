# ADR 0026: A locked screen is a pause at once, and nothing on it is work

- Status: accepted
- Date: 2026-12-30

## Context

The watcher waits `pause_threshold` before it calls a quiet a pause, because a quiet may be somebody reading. A locked screen is not a quiet: whoever pressed the keys has said that they are leaving, and nobody reads a locked screen. Yet the watcher waited out the minute, told the team server `working` meanwhile, and ended the pause at the first nudge of the mouse on the way past the desk.

## Decision

**A lock opens the pause at the last input before it, at the next look.** A pause the quiet has opened already goes on. The pause ends when the screen is unlocked, not at the input before: that input is a password, or nobody's.

**The system is asked once a second, not listened to.** Windows would tell a window about the lock (`WTSRegisterSessionNotification`) and logind would send a signal; both need a message loop or a bus connection that has to be watched over in a process that already keeps itself alive ([ADR 0019](0019-the-watcher-keeps-itself.md)). A question has no state to lose: a watcher started behind a locked screen, or one whose bus went away for a minute, is right again at the next one. It runs on a thread of its own, so a system slow to answer holds nothing up.

**No answer is not a lock.** A bare window manager may never set `LockedHint`. The watcher then works from the keyboard alone, as before.

**A lock shorter than `pause_threshold` leaves nothing behind.** The pause is written at once, so that the status line and the pulse are right at once, and is taken back if it turns out to have been nine seconds.

**The row says the screen was locked** - `source` is `screen-lock` - and `kasl pauses` shows it. It is not a reason: a locked screen says that somebody left, not why. Meetings are locked away from as often as lunches are.

## Consequences

- There is no setting. Nobody works behind a locked screen.
- Another user at the same machine, or a remote session disconnected, counts as locked: the screen is not this person's.
