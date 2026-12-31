# ADR 0025: A pause taken by hand belongs to its owner, and a meeting is work

- Status: accepted
- Date: 2026-12-30

## Context

The watcher sees the keyboard. It knows of a pause a minute after it began, never why, and takes an hour in a meeting for an hour of nothing. `pauses add` puts that right afterwards, by times somebody has to remember - and it did not do it well: an absence the watcher had recorded as a pause could not be described at all, because every overlap was refused, and a meeting left the day's hours as a lunch does.

People know both things as they get up. So there is a command for that moment, and with it four questions: who ends such a pause, what happens when nobody does, what a reason changes, and which of two accounts of one minute counts.

## Decision

**`kasl pause` writes the pause, `kasl resume` closes it, and the watcher finds both at its next look.** The commands need no running watcher and send it nothing: an open row with `protected` set is the whole message. No watcher ever closes such a row as one of its own - not on start, not where it was last seen ([ADR 0021](0021-an-open-pause-ends-now-or-where-it-was-last-seen.md)).

**A forgotten pause ends with the work after it.** Nobody remembers `resume` every time, and a lunch that lasts until six is worse than no lunch. When the owner has been away, for a quiet as long as `pause_threshold`, and then works for `activity_threshold` - the measure that opens a workday - the pause ends where that work began. Being away first is the condition: whoever says "lunch" and finishes a sentence has not come back, because they have not left. `--hold` turns this off for a pause spent at the keyboard; the next day's work ends even that one.

**A reason is a person's own words, and some of them mean work.** There is no list of categories to choose from. `monitor.work_reasons` holds the words that count as work, `meeting` by default, and `--work` says it for one pause. Time away that is work is kept among the pauses, shown with its reason, and taken off nothing: not the hours, not productivity, not what a report or a server gets. It is no break either - two hours in a meeting are two hours without one.

**The row says whether it was work, not the setting.** A changed `work_reasons` speaks about the pauses to come. A day already lived, and perhaps already sent, does not change its hours because of a config edit.

**What a person said stands over what the watcher saw.** Where a kept pause shares minutes with a detected one, the minutes are its own. This is settled when a day is read; the rows stay as they were recorded, so removing the kept pause brings the detected one back whole. Two kept pauses about the same minutes are a contradiction and the second is refused, with exit code 1 - it used to be a complaint and success, which a script read as recorded.

**Another program records a pause with the same command.** `pauses add --minutes 40 --reason learning --work --from tutor` - the program that knows what somebody did for forty minutes says so when it ends. `--from` is kept with the row, and the same entry from the same program is recorded once, so a retry is safe. No socket, no API: the command is the contract, as it is for plugins ([ADR 0009](0009-plugins-are-programs.md)).

**The words stay on this machine.** kasl-server has a field for a reason and kasl leaves it empty. `dentist` was written for oneself. Meetings are left out of the pauses it gets, because it takes every pause off the day. `--anon` masks a reason as it masks a task's name.

## Consequences

- `pauses add --reason "planning meeting"` used to shorten the day and now does not. That is the point of it, and a day recorded before keeps its figure.
- A pause resumed by hand begins the watcher's quiet anew: the time before `resume` is not a second pause inside the first.
- The watcher asks the database for an open row once a look. A partial index over open rows, of which there is one at most, keeps that a lookup in an index of one page.
- `kasl pauses` shows the database's ids. It used to number the rows from 1 while `pauses remove` took the id, so the number on the screen removed some other pause.
