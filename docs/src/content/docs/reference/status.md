---
title: "status"
description: One line for a shell prompt or a status bar - today's work so far, a pause that is on, a watcher that is not running, and the inbox.
---

The `status` command prints where today stands in one line, made for a shell
prompt or a status bar.

## Usage

```bash
kasl status [--json] [--anon]
```

- `--json`: Print the same as one JSON document, field by field - see [JSON output](#json-output).
- `--anon`: Print a stand-in for a pause's reason; see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).

```text
$ kasl status
6h 40m | paused 12m | inbox 9 (3 new)
```

## The line

The line is made of segments, each there only when it has something to say:

- **the day** - today's work so far: the TOTAL [`kasl report`](/reference/report/)
  shows, counted the same way. Absent until the watcher has opened today's
  workday.
- **the day off** - `vacation`, `sick leave` or `day off` when today was taken off
  with [`kasl day off`](/reference/day/).
- **the pause** - `paused 12m` while the [watcher](/reference/watch/) sees a
  pause, measured from when the keyboard went quiet, or while one taken with
  [`kasl pause`](/reference/pause/) is on, with its reason: `paused 12m (lunch)`.
  Time away that counts as work is named for what it is: `meeting 12m`. A day
  closed with [`kasl end`](/reference/end/) shows no pause, however quiet the
  keyboard.
- **the watcher** - `watch off` when none is running: then nothing is being
  recorded at all, which is the one thing a time tracker must not let you miss.
  Not on a day off, when nothing is meant to be.
- **the inbox** - `inbox 9` for the issues waiting in the
  [inbox](/reference/inbox/), and `(3 new)` for the ones that arrived recently.
  The same counts the report's inbox line gives.

Nothing to say - the watcher runs, the day has not started, the inbox is
empty - prints nothing, not even an empty line, so a prompt segment built on
it simply disappears. Only at a terminal does `status` say why the line is
empty instead.

The line is plain ASCII - segments are joined by ` | ` - so a prompt shows it as it is in any console code page; PowerShell decodes what it captures from a program in the console's code page, and a `·` would come back garbled there. For the same reason a pause's reason is in the line only when it is short and plain ASCII itself; `--json` has it as you wrote it.

The line is quick and quiet: it reads the local database and the watcher's PID
file, never the network, and never stops to check for a newer release - a
prompt runs it every time it draws. Wiring it into starship, tmux, PowerShell,
bash and zsh: [The day in your prompt](/guides/prompt-line/).

### Which pause is "now"

The watcher writes a pause down when it opens it and closes the row when you
come back, so an open row in the database is a pause in progress - unless the
watcher that opened it was killed before it could close it. `status` counts an
open pause only when the watcher running now opened it: one that began after
that watcher started. A pause an earlier watcher left behind never reads as a
break happening now; the next watcher closes it where it was last seen in it. A
pause taken with `kasl pause` is yours, not a watcher's: it is on until you end
it, whether one runs or not.

### While a pause runs

The day's figure is the report's, and the report counts the pause going on now
as a pause: it ends, for the arithmetic, at this moment. Once it is longer
than `min_pause_duration` it is a long pause, and the day's figure stops
growing next to `paused 25m` until you come back. A shorter one counts as work
until then, as a short pause does once it is over. The prompt never shows a
number `kasl report` would not.

## JSON output

`kasl status --json` prints today as one document (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "date": "2026-11-12",
  "workday": { "start": "2026-11-12T09:12:04", "end": null },
  "work_seconds": 24000,
  "watcher": true,
  "state": "paused",
  "paused_since": "2026-11-12T15:40:11",
  "by_hand": null,
  "day_off": null,
  "inbox": { "total": 9, "fresh": 3, "taken": 2 },
  "line": "6h 40m | paused 12m | inbox 9 (3 new)"
}
```

- `workday` is `null` until the watcher opens today's workday.
- `work_seconds` is the report's `work_seconds` for today.
- `watcher` says whether a watcher runs.
- `state` is `working`, `paused` or `idle` - the words the
  [pulse](/reference/server/#kasl-server-pulse) uses - and `null` when no
  watcher runs, because then nobody is watching to say.
- `paused_since` is when the pause began, while `state` is `paused`, and
  `null` otherwise.
- `by_hand` is the pause taken with `kasl pause`, while it is on, whether a
  watcher runs or not: `{ "since", "reason", "work", "hold" }`, `null`
  otherwise. In a meeting it is here while `state` is `working`.
- `day_off` is `vacation`, `sick` or `day_off` when today was taken off.
- `inbox` holds the same counts as the report's `inbox`.
- `line` is the line `kasl status` prints, `""` when there is nothing to say.

A bar that draws its own pieces - waybar, polybar, a Rainmeter skin - reads
the fields; one that only shows text reads `line`.

## Examples

```bash
# The line, for a prompt
kasl status

# Hours worked today, for a script
kasl status --json | jq '.work_seconds / 3600'

# Warn when nothing is recording
kasl status --json | jq -e '.watcher' > /dev/null || echo "kasl is not watching"
```

## Related commands

- [`report`](/reference/report/) - The whole day the first segment sums up
- [`watch`](/reference/watch/) - The watcher whose pause and absence the line reports
- [`pause`](/reference/pause/) - The pause that says why
- [`day`](/reference/day/) - The day off it names
- [`inbox`](/reference/inbox/) - The issues the last segment counts
- [`standup`](/reference/standup/) - The day or the week as markdown
