---
title: "morning"
---

The `morning` command is the first look of the day: how the last day you worked
was left, what is in progress, and what the inbox did while you were away. It
asks nothing and changes nothing; what needs doing is named with the command
that does it.

## Usage

```bash
kasl morning [OPTIONS]
```

## Options

- `--json`: Print the morning as one JSON document - see [JSON output](#json-output).
- `--anon`: Print stand-ins for the words that are yours - see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).

## What it says

```console
$ kasl morning

Wednesday, December 30

Yesterday: 09:20 - 17:45, 7h 30m worked, 93% productive, 3 tasks (3 done).
⚠️ That day was never ended; `kasl end --date yesterday` ends it at 17:45, the last activity seen.
⚠️ The report has not been sent; `kasl report --last --send` sends it.
This week: 16h 7m worked. Norm 40h: 23h 53m to go, 7m ahead so far.

In progress:
  [92] ORBIT-455 Signal strength history (25%)
  [91] Profile the predictor (50%)

The inbox since yesterday, 17:45:
  NEW               ORBIT-476  Pass times are an hour off after the clock change
  NEW               ORBIT-479  Uplink window shown for a station under maintenance
  status→In Review  ORBIT-488  Map legend overlaps the zoom buttons on a phone
  resolved          ORBIT-449  Orbit refresh fails without a network
```

- **The last day you worked**, not yesterday by the calendar: on a Monday it is
  Friday, and after a vacation the day before it. With its [note](/reference/note/),
  if it has one.
- **What that day still needs.** An end, when nobody closed it -
  [`kasl end --date`](/reference/end/#a-day-you-forgot) writes it. A report, when
  it has somewhere to go and no channel has taken it. A day that is settled says
  nothing here.
- **The week**, and how far it is from [what it asks
  for](/reference/calendar/#what-a-day-asks-for).
- **What is in progress**: every task of the last two weeks that got under 100%
  and is not finished since, the latest touched first. [`kasl task
  find`](/reference/task/) carries one on into today.
- **The inbox since the last day ended**: issues that are `NEW`, `back` from a
  snooze, changed in the tracker, and those you had taken that are gone from it -
  `resolved`, or `moved away` to somebody else. What you dismissed is left out.

A day unlike the others says so at the top: a holiday, a short day, a day you
have [taken off](/reference/day/).

Lists stop at ten lines and say how many more there are. The inbox is read as
this machine has it, as fresh as the watcher's last poll; `kasl inbox sync` asks
the trackers now.

The evening's counterpart is [`kasl end`](/reference/end/).

## JSON output

```bash
kasl morning --json
```

```json
{
  "date": "2026-12-30",
  "kind": "work",
  "norm_seconds": 28800,
  "last_day": {
    "date": "2026-12-29",
    "workday": { "start": "2026-12-29T09:20:20", "end": null },
    "work_seconds": 27020,
    "ended_at": "2026-12-29T17:45:20",
    "closed": false,
    "report_owed": true,
    "report_waits": null
  },
  "open_tasks": [
    { "id": 92, "name": "ORBIT-455 Signal strength history", "completeness": 25 }
  ],
  "inbox": {
    "since": "2026-12-29T17:45:20",
    "total": 8,
    "new": [{ "key": "ORBIT-476", "summary": "Pass times are an hour off after the clock change" }],
    "back": [],
    "changed": [],
    "left": []
  },
  "week": { "week": "2026-W53", "worked_seconds": 58020, "norm_seconds": 144000, "balance_seconds": 420 }
}
```

Shortened here: `last_day` holds every field of [`kasl report
--json`](/reference/report/#json-output) besides its own four, a task is what
[`kasl task list --json`](/reference/task/#json-output) prints, an issue what
[`kasl inbox list --json`](/reference/inbox/#json-output) does, and `week` is
[`kasl week --json`](/reference/week/#json-output).

- `kind`: `work`; `vacation`, `sick` or `day_off` for a day taken off; `holiday`,
  `short_day` or `working_weekend` from the calendar. `norm_seconds` is what it
  asks for.
- `last_day`: `null` at the very beginning of the record. `ended_at` is the end on
  record, or the last activity seen on a day that has none - `closed` tells which.
  `report_owed` is whether the report has somewhere to go and has reached none of
  it. `report_waits` is set when it was sent and [SiServer could not be
  reached](/reference/report/#when-siserver-cannot-be-reached): `since` when, the
  `because`, and `needs_you` when it will not go by itself.
- `inbox.since`: the moment the last day ended; a week back when there was none.

## Examples

```bash
# Once a day, with the first terminal opened: a line for the shell's profile
[ "$(cat ~/.kasl-morning 2>/dev/null)" = "$(date +%F)" ] || { kasl morning; date +%F > ~/.kasl-morning; }

# Whether anything is owed for the last day
kasl morning --json | jq '.last_day | select(. != null) | .report_owed or (.closed | not)'

# The keys that came in since
kasl morning --json | jq -r '.inbox.new[].key'
```

## Related commands

- **[`end`](/reference/end/)** - The other end of the day
- **[`standup`](/reference/standup/)** - The last day written out, for others to read
- **[`inbox`](/reference/inbox/)** - Everything that waits, not only what is new
- **[`task`](/reference/task/)** - Carry on what is in progress
- **[`status`](/reference/status/)** - One line, any time of day
