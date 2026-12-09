# ADR 0021: An open pause ends now, or where its watcher was last seen in it

- Status: accepted
- Date: 2026-12-09

## Context

The watcher writes a pause row when the keyboard goes quiet (`end IS NULL`) and closes it when input returns. Two readings of that open row were wrong.

A pause going on now was no pause at all to the report: `get_daily_pauses` read only closed rows, so during a two-hour lunch the day's figure kept growing next to `paused 1h 40m`, and `kasl status`, `sum`, the week and the MCP tools agreed with it. [ADR 0012](0012-the-status-line-reads-the-running-watcher.md) left this as its own change.

A pause a watcher never closed - the machine shut down over lunch, an installer stopped the process, a crash - stayed open for good, and nothing said when it had ended. Closing it at the moment the next watcher started would turn a night into a pause; dropping it loses a lunch that did happen.

## Decision

**A pause the running watcher opened ends now.** The rule of ADR 0012 decides whose an open row is: stamped at or after `daemon::running_since`, a second of slack. Every reader of a day gets the pause with `end` set to this moment, so a long one is taken out of the day while it lasts, and a short one counts against it as a short pause does once it is over.

**A pause left open ends where its watcher was last seen in it.** The watcher writes `pauses.seen` (migration 23) on the open pause at most once a minute while it is in one. A row left open reads as ending at its `seen`, or at its start when it was never seen - which makes it no pause, the way older kasl read it. What is known of the break stays a break; the time after it is time no watcher saw.

**The next watcher closes what was left open**, at the same moment the readers already use, when it starts. `kasl doctor` shows such pauses as information and `--fix` closes them the same way - in practice only when no watcher has started since.

## Consequences

The report, the status line, the pulse and the team server's payload read one day the same way while a pause runs. A long break stops the day's figure growing and drops nothing when it ends.

The heartbeat costs one `UPDATE` a minute during a pause and none while working. A pause lost to a crash is short by at most that minute. Rows a watcher older than migration 23 left open have no `seen` and read as no pause, as they always did.
