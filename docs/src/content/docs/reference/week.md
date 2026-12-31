---
title: "week"
description: The week at a glance - hours and productivity day by day, the longest stretch without a break, the tasks, and the week in one sentence.
---

The `week` command shows a week at a glance: one row per day, the totals, and
the week in one sentence - the same sentence the watcher says in a toast on
Friday evening.

## Usage

```bash
kasl week [OPTIONS]
```

| Flag | Short | Description |
| --- | --- | --- |
| `--last` | `-l` | The week before this one. Not accepted with `--date` |
| `--date <DATE>` | `-d` | The week this day is in (`YYYY-MM-DD` or `today`) |
| `--json` | | Print the week as one JSON document instead of the table - see [JSON output](#json-output) |

A week runs from Monday to Sunday.

## Sample output

```console
$ kasl week --last

Week 49, November 30 - December 6, 2026

+------------+-----+-------+--------------+-----------------+-------+
| DATE       | DAY | HOURS | PRODUCTIVITY | LONGEST STRETCH | TASKS |
+------------+-----+-------+--------------+-----------------+-------+
| 2026-11-30 | Mon | 09:11 | 96.0%        | 02:39           | 2     |
| 2026-12-01 | Tue | 08:08 | 98.6%        | 05:09           | 3     |
| 2026-12-02 | Wed | 07:04 | 94.9%        | 01:41           | 2     |
| 2026-12-03 | Thu | 07:10 | 94.9%        | 03:05           | 3     |
| 2026-12-04 | Fri | 07:33 | 95.8%        | 02:18           | 3     |
|            |     |       |              |                 |       |
| TOTAL      |     | 39:09 |              |                 |       |
| AVERAGE    |     | 07:49 |              |                 |       |
| NORM       |     | 40:00 |              |                 |       |
+------------+-----+-------+--------------+-----------------+-------+

39h 9m worked, 8 tasks (6 done), 2 stretches over 3h without a break. Productivity 96.0% on average
Norm 40h: 50m short
```

- **HOURS** and **PRODUCTIVITY** are the day's own, as [`report`](/reference/report/)
  and [`sum`](/reference/sum/) count them, today's so far included.
- **LONGEST STRETCH** is the longest time that day between two breaks. A break
  is five minutes or more away from the keyboard, or an absence recorded with
  [`pauses add --keep`](/reference/pauses/), however short. That is less than
  `min_pause_duration` asks for, so a coffee counts here even where the report
  does not take it out of the day.
- **TASKS** are the tasks with a record that day. In the sentence a task
  carried from day to day is one task, where it got to on its last day in the
  week - which is why the week has fewer of them than its days add up to.
- **Stretches over 3h** are counted in the sentence, and left out of it in a
  week that had none.

- **NORM** is what the week's days ask for: `productivity.workday_hours` for each
  working day, less the holidays and short days of your
  [calendar](/reference/calendar/) and the [days you took off](/reference/day/).
  While the week goes on, the last line says how much is left, and how far the
  days already over are ahead or behind: `Norm 40h: 14h 20m to go, 1h 5m ahead
  so far`.

A holiday and a day off are rows of their own, with what the day was in place of
its productivity; neither is in the average.

A company rest day, when the reporting API names one, is a row of its own and a
full day in the total, as it is in the month; the sentence counts only hours
that were worked.

A week with nothing recorded says so, and is not a failure.

## The same week, elsewhere

- **On Friday from 17:00** the running watcher says the sentence in a toast -
  see [The day's own toasts](/reference/watch/#the-days-own-toasts).
  `kasl config set notifications.week false` turns it off.
- **Task by task**, as markdown, the week is [`kasl standup --week`](/reference/standup/#a-week).
- **To a coding assistant**, it is the `week` tool of [`kasl mcp`](/reference/mcp/).

## JSON output

`kasl week --json` prints the week as one document (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "week": "2026-W49",
  "from": "2026-11-30",
  "to": "2026-12-06",
  "days": [
    {
      "date": "2026-12-03",
      "kind": "work",
      "note": null,
      "work_seconds": 25855,
      "productivity": 94.9,
      "rest_day": false,
      "longest_stretch_seconds": 11151,
      "tasks": 3
    }
  ],
  "total_seconds": 140944,
  "average_seconds": 28188,
  "productivity": 96.0,
  "norm_seconds": 144000,
  "balance_seconds": -3056,
  "worked_seconds": 140944,
  "tasks": 8,
  "tasks_done": 6,
  "long_stretches": [
    { "start": "2026-12-03T09:51:53", "end": "2026-12-03T12:57:44", "seconds": 11151 }
  ]
}
```

(One day of the five and one stretch of the two are shown.)

| Field | Meaning |
| --- | --- |
| `days` | One entry per recorded day, day off, holiday and company rest day; `kind` names it, and `note` is the holiday's name or what was said of the day off. `longest_stretch_seconds` is `null` on a day nobody recorded |
| `total_seconds`, `average_seconds`, `productivity` | As in [`sum --json`](/reference/sum/#json-output): rest days count as full days |
| `norm_seconds` | What the week's days ask for |
| `balance_seconds` | The hours of the days before today, less what those days asked for |
| `worked_seconds` | What was worked, rest days left out |
| `tasks`, `tasks_done` | The week's tasks, each counted once, and those that reached 100% |
| `long_stretches` | Every stretch longer than three hours without a break |

## Examples

```bash
# This week so far
kasl week

# Last week, for the Monday meeting
kasl week --last

# The week a day was in
kasl week --date 2026-11-12

# How long the longest stretch of this week was, in minutes
kasl week --json | jq '[.days[].longest_stretch_seconds // 0] | max / 60 | floor'
```

## Related commands

- [`sum`](/reference/sum/) - The month, day by day
- [`standup`](/reference/standup/) - What was done in the week, task by task
- [`report`](/reference/report/) - One day: its intervals, pauses and tasks
- [`watch`](/reference/watch/) - The watcher that says the week on Friday
