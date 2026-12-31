# ADR 0027: A long absence is asked about, and one press answers

- Status: accepted
- Date: 2026-12-30

## Context

[ADR 0025](0025-a-pause-taken-by-hand.md) gave a person a way to say why they are leaving. It works for somebody who remembers. The meeting nobody announced is still an hour missing from the day, found in the evening or not at all, and put right by somebody trying to recall when it began.

## Decision

**Asked on the way back, not in the evening.** Within a minute of returning from `notifications.away_after` minutes away, a toast names the two times and offers the reasons that count as work. That is when the answer is known without thinking. Half an hour later the question is dropped rather than kept: by then it is a chore.

**Silence means a break.** The day is right without an answer as often as before, and nobody has to press anything after lunch. So there is no button that says "it was a break".

**25 minutes by default**, because a half-hour meeting is a little less than that of quiet. Shorter absences are asked about by nobody: a toast after every coffee is a toast switched off.

**The answer is a statement, not an edit.** It goes over the detected pause the way `kasl pauses add --reason meeting` does, and the detected one stays under it. Taking the answer back leaves what the watcher saw.

**The reason travels in the button.** On Windows a button can only open a file, so it is a shortcut with its question baked in, and each reason is a shortcut of its own, carrying the pause's id and the reason itself - not its place in the list, which may have changed by the time somebody presses. Shortcuts nobody pressed are deleted after a week; the notification centre drops their toasts after three days.

**The same buttons answer a hotkey.** `hotkeys.pause` takes a pause with one press from any window, and its toast offers the reasons. The watcher registers the one combination with Windows rather than looking for it in the input it listens to: a program that counts keystrokes should not also read them. macOS and Linux give a background program no such thing, so there the desktop runs `kasl pause --toggle`.

## Consequences

- `monitor.work_reasons` decides what is asked, and an empty list asks nothing.
- One new toast a day for somebody who eats lunch, from a version that asked for no consent to it. `notifications.away_after 0` ends that.
