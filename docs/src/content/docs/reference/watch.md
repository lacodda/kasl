---
title: "watch"
---

The `watch` command is kasl's activity monitor. It watches keyboard and mouse input to detect when a workday starts, and records pauses when input stops. Ending the day is [yours](/reference/end/).

It also does two things for the [inbox](/reference/inbox/): it polls its sources - Jira, and every [plugin](/reference/plugin/) source that is set up - on their cadence, and it is what answers the **Take** / **Snooze** / **Dismiss** buttons on an inbox toast. Both run in daemon and `--foreground` modes alike. With the watcher stopped, a toast button still works - the press is carried out on the spot instead - but nothing polls, so no new toast appears.

If this machine is connected to a team server, the watcher sends it the days that are over and have not gone yet: one nobody ended, one that was corrected, one that waited for the server to come back - see [when a day goes](/reference/server/#when-a-day-goes).

If you have also turned on [the pulse](/reference/server/#kasl-server-pulse), the watcher is also what sends it: once a minute, and at once on a change, whether you are working, paused or not in a day. With the watcher stopped, no pulse goes, and the server shows you as offline once the last one is too old to believe.

## Usage

```bash
kasl watch [OPTIONS]
```

- `--foreground`: Run in the current terminal instead of as a background daemon, with real-time feedback about detected activity, pause events, and workday state changes. Useful for testing configuration changes, and for a service manager that keeps the watcher itself - see [When the watcher crashes](#when-the-watcher-crashes).
- `-s, --stop`: Stop the running watcher - in the background or in the foreground - and note that it was stopped on purpose.

Running `kasl watch` with no options starts the background daemon - the normal way to use it day to day.

## When you are away

- **Quiet** as long as `pause_threshold` - a minute, unless you
  [changed it](/concepts/configuration/#monitor) - is a pause from the last
  input to the next. A machine asleep is quiet too.
- **A locked screen** is a pause from the moment you lock it to the moment you
  unlock it; what moves the mouse meanwhile is not work. A lock shorter than
  `pause_threshold` leaves nothing behind. On Linux this needs a desktop that
  tells logind about the lock, as GNOME and KDE do; without one the quiet
  speaks for itself.
- **[`kasl pause`](/reference/pause/)** is a pause from the moment you say so.

## The day's own toasts

While you work, the watcher looks at the day once a minute and says six
things, each in a desktop toast:

| Toast | When | Setting |
| --- | --- | --- |
| **Time for a break** | Two hours of work without one, and again after two more. Five minutes away from the keyboard is a break, so is one taken with [`kasl pause`](/reference/pause/) or recorded with `pauses add --keep` - unless it was a meeting - and so is the machine asleep | `notifications.break_after`, in minutes; `0` is never |
| **Away for 41m** | Within a minute of coming back from 25 minutes away or more. It is a break unless you say otherwise: a button for each of `monitor.work_reasons`, three at most, says it was [work](/reference/pause/#a-meeting-is-work), and the day gets its hours back. Not asked about a pause you took or recorded yourself, nor when that list is empty | `notifications.away_after`, in minutes; `0` is never |
| **The day is still open** | Once a day, when today's work reaches `productivity.workday_hours`. Its button, **End the day**, writes the end as [`kasl end`](/reference/end/) does, and says what the day came to | `notifications.day_open` |
| **Thursday's report was not sent** | Once, at the start of the next day you work. Only where a report has somewhere to go - SiServer, or a plugin that hears `report_ready` - and with SiServer set up it is SiServer that has to have taken it. Looks back a week; imported days are not asked after | `notifications.report_unsent` |
| **The report of Thursday, December 31 has gone** | Once, when a report [SiServer could not be reached for](/reference/report/#when-siserver-cannot-be-reached) went by itself. One that cannot go without you says so in its place, with the reason and the command; one still on its way says so once a day, after half an hour of trying at your desk | `notifications.report_unsent` |
| **Wednesday, December 30 did not reach the team server** | Once, when the [team server](/reference/server/#when-one-does-not-arrive) would not take a day, with its reason. Days it has not answered for in more than a day are said once too, after an hour of trying at your desk | `notifications.report_unsent` |
| **This week** | Once a week, on Friday from 17:00: `39h 9m worked, 8 tasks (6 done), 2 stretches over 3h without a break.` Somebody away on Friday hears it by Tuesday evening. [`kasl week`](/reference/week/) has the days | `notifications.week` |

They come one at a time, and only to somebody who is there: none appears in a
pause, before the workday has started, on a [day off](/reference/day/), or in the
[quiet hours](/concepts/configuration/#quiet-hours). What did not go out and the
week are said once those end; the others are not worth saying later. The answer
stands over what the watcher saw, as `pauses add --reason meeting` would:
`kasl pauses remove` takes it back, and leaves the break.

```bash
kasl config set notifications.break_after 90
kasl config set notifications.quiet_hours '["mon-fri 18:00-09:00", "sat-sun"]'
```

A change is picked up at the next look, without restarting the watcher. On
Windows the toasts come from a sender named kasl, so the system's own
notification settings can turn them off or let them through Do Not Disturb.

## When the watcher is not running

A watcher that is not running is a day that is not being recorded, and it
would otherwise show only in the evening's report. So every command you run at
a terminal ends with one line when no watcher runs, saying why:

```text
⚠️ The watcher stopped at 11:02 after a crash, and nothing has been recorded since - `kasl doctor` says why, `kasl watch` starts it again.
```

The line names what happened last: the watcher has never run here, a person
stopped it with `kasl watch --stop` (and since when), it stopped after a
crash, or it simply is not running - the session ended, or it was killed. It
goes to stderr, after the command's own output, and only when the command went
well. It is not printed where the watcher is the subject already - `watch`,
[`status`](/reference/status/) (whose line says `watch off`),
[`doctor`](/reference/doctor/), `autostart`, `self-update` - nor where nobody
reads it: with `--json`, off a terminal (a script, a pipe, a scheduled job),
by the MCP server, or in a [demo](/reference/demo/).

## When the watcher crashes

The background watcher is two processes. `kasl watch` starts a small
**keeper**, and the keeper runs the watcher itself as its child: the monitor,
the inbox poller, the toast buttons, the day's own toasts, the pulse, the
[hotkey](/reference/pause/#one-key-for-both). When the watcher ends with a
failure - a panic, an error, a signal - the keeper writes the crash down with
the watcher's last words, and starts it again: five seconds later the first
time, then after 15, 30 and 60 seconds. A watcher that crashes five times
within ten minutes is not started again - a broken setup is not helped by
being hurried - and the commands you run say so until you fix the cause and
run `kasl watch`.

The keeper does nothing else: no database, no config, no network, so there is
little in it to crash. The watcher lives on a pipe from its keeper and leaves
when the keeper does, however it ends - `kasl watch --stop` stops both, and a
keeper killed from Task Manager leaves no watcher behind recording on its own.

A watcher with a dead part is restarted whole: the input listener stopping
(the OS refused it input, or it panicked), or the inbox poller, the toast
mailbox or the pulse panicking, ends the watcher with a failure rather than
leaving it half-working. A watcher whose listener has gone hears no input,
and used to record one pause that never ended.

A watcher stopped in the middle of a pause - a crash, a shutdown over lunch -
cannot close it. While in a pause the watcher notes once a minute that it is
still there, and the next one to start closes such a pause where it was last
seen: the break stays a break, and the time after it is time nobody watched.

`kasl watch --foreground` has no keeper: whoever started it keeps it. That is
how the systemd unit [`kasl autostart enable`](/reference/autostart/) writes
on Linux works - systemd starts the foreground watcher again after a failure,
and leaves a clean `kasl watch --stop` alone. A foreground watcher writes its
own crash down, so `kasl doctor` shows it either way.

The crashes are kept in `kasl-watch.json` in the data directory - the last 20,
each with when, how it ended and its last words - beside when the watcher last
started and when it was last stopped by hand. A file, not a table: a database
that cannot be opened is one of the things that kills a watcher.
[`kasl doctor`](/reference/doctor/) reads it and shows the last crash.

## One watcher at a time

There is one watcher per user, however it is started. `kasl watch` stops the watcher it knows about and starts a new one; a watcher it does not know about - started by another copy of kasl, or at the same moment by two autostart entries - is left running, and `watch` says so instead of starting a second. `--foreground` refuses while a watcher runs: stop it with `kasl watch --stop` first. Two watchers would poll every source twice and show every toast twice.

`--stop` stops only a kasl process: when the recorded process has ended and its number now belongs to another program, the stale record is cleared and nothing is killed.

## Examples

```bash
# Start monitoring in the background
kasl watch

# Run in the foreground to see activity detection live
kasl watch --foreground

# Stop the background daemon
kasl watch --stop
```

## Configuration

Detection thresholds - how long a pause has to last to count, how much activity starts a workday, the polling interval - are read from the config file rather than passed as flags. See [Configuration](/concepts/configuration/).

## Debug logging

`watch` uses `tracing` for its internal logging, written to stderr. Logging is off by default; set `RUST_LOG` (e.g. `RUST_LOG=kasl=debug`) or `KASL_DEBUG=1` to enable it:

```bash
RUST_LOG=kasl=debug kasl watch --foreground
```

## Related commands

- [`task`](/reference/task/) - Manage tasks while monitoring runs
- [`report`](/reference/report/) - View the day built from monitored activity
- [`week`](/reference/week/) - The week the Friday toast sums up
- [`pause`](/reference/pause/) - Leave the desk, with a reason
- [`pauses`](/reference/pauses/) - Record an absence the monitor missed
- [`setup`](/reference/setup/) - Configure monitoring thresholds
- [`doctor`](/reference/doctor/) - Whether the watcher runs, starts at login, and how it last crashed
