---
title: "pauses"
---

The `pauses` command shows the absences recorded during a workday and lets you record the ones the activity monitor missed.

Most pauses arrive on their own: the `watch` daemon notices that input has stopped and writes a pause when activity resumes. A machine asleep counts the same way: the pause runs from the last input before it to the first one after. A locked screen is a pause from the moment you lock it until you unlock it, and is listed as `screen locked`. [`kasl pause`](/reference/pause/) takes one in the moment, with its reason. An absence no watcher was there to see - the machine was off, the watcher was not running - leaves no trace, and one it did see it cannot explain. `pauses add` is how you put either on the record afterwards.

## Usage

```bash
kasl pauses [SUBCOMMAND]
```

| Subcommand | Purpose |
| --- | --- |
| `list` | Show pauses for a date |
| `add` | Record an absence the monitor did not detect |
| `remove` | Delete a pause record |

Running `kasl pauses` with no subcommand lists today's pauses.

## `kasl pauses list`

```bash
kasl pauses list [OPTIONS]
```

- `-d, --date <DATE>`: Date to fetch pauses for (default: `today`). Accepts `today` or `YYYY-MM-DD`.
- `-m, --min-duration <MINUTES>`: Only show pauses at least this long. Overrides the configured `min_pause_duration`.
- `--json`: Print the pauses as one JSON document instead of the table - see [JSON output](#json-output).
- `--anon`: Print stand-ins for the reasons and the programs named with `--from`, for a transcript to share; see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).

Protected pauses (see below) are always listed, whatever the threshold.

The bare `kasl pauses` takes the same flags. Given before `add` or `remove`, `--json` is refused rather than ignored: `kasl pauses --json add …` is an error, not a pause recorded with the answer in prose.

## `kasl pauses add`

```bash
kasl pauses add --minutes <N> [--start <HH:MM>] [OPTIONS]
```

- `-m, --minutes <N>`: How long it lasted, in minutes, up to a day. Required.
- `-s, --start <HH:MM>`: When the absence began. Left out, it ended just now.
- `-d, --date <DATE>`: Day the absence belongs to (default: `today`). Another day needs `--start`, and `00:30` is then the night after it - see [Where a day ends](/concepts/configuration/#where-a-day-ends).
- `--keep`: Protect the pause from filtering and merging.
- `-r, --reason <TEXT>`: Why, in a word or a few.
- `--work`: Count the absence as work, whatever the reason.
- `--from <PRODUCT>`: The program recording this, when it is not you - see [Pauses other programs record](#pauses-other-programs-record).

You state the time; nothing is inferred.

If the entry overlaps a pause already on record, it is refused rather than silently merged - a day should not hold two contradictory accounts of the same minutes - and the command exits with 1. When the other account is only the watcher's, `--keep` puts yours over it.

A day before today may already have gone to a [team server](/reference/server/); adding a pause to it has it go again.

### Time away that was work

A meeting is not a break. A pause whose reason has one of the words in `monitor.work_reasons` - `meeting`, unless you [changed them](/reference/pause/#a-meeting-is-work) - or that was given `--work`, is listed with its reason and takes nothing off the day. It is kept as `--keep` keeps it, so it can say what an hour the watcher took for a break really was:

```console
$ kasl pauses add --start 10:00 --minutes 60 --reason "planning meeting"
✅ Pause recorded: 10:00 - 11:00 (60 minutes): planning meeting (work)
```

### Protected pauses (`--keep`)

Ordinary pauses pass through two filters before they reach a report: pauses shorter than `min_pause_duration` are dropped, and pauses separated by a negligible burst of activity are merged into one. Both filters exist to clean up noise from the monitor.

A pause you entered by hand is not noise. `--keep` marks it protected, which exempts it from both: a deliberately short entry survives the threshold, and an entry adjacent to a detected pause keeps its own bounds instead of being absorbed. Minutes it shares with a detected pause become its own: a kept half hour inside an hour the watcher saw leaves what is around it as the watcher's.

Pauses taken with `kasl pause`, time away that was work and entries with `--from` are protected without the flag.

Use it when the absence is real but short enough that the threshold would discard it:

```bash
kasl pauses add --start 16:20 --minutes 10 --keep --reason "stand-up in the other room"
```

### Pauses other programs record

A program that knows what you did away from the work - a language tutor after a lesson, a gym timer, a calendar - can say so when it ends, with the same command:

```bash
kasl pauses add --minutes 40 --reason learning --work --from tutor
```

Without `--start` the absence ended at this moment, so the program needs no clock arithmetic. With it, the same entry from the same program is recorded once: a second run answers `Recorded already` and succeeds, so a retry is safe. Another length, or another program, is another account of the same time and is refused with 1. `kasl pauses` shows where the entry came from: `learning (work, from tutor)`.

## `kasl pauses remove`

```bash
kasl pauses remove [ID] [OPTIONS]
```

- `ID`: Id of the pause to remove, as shown by `kasl pauses list`. Omit it on a terminal to pick from the day. A pause the watcher recorded in pieces - a stray key in the middle of lunch - goes whole, as it was shown.
- `-d, --date <DATE>`: Day to pick from when no id was given (`YYYY-MM-DD` or `today`, the default). Ignored when an id is passed.
- `-y, --yes`: Remove without asking for confirmation.

Without `-y` the command asks before deleting. Outside an interactive terminal it refuses instead of prompting, so scripts fail loudly rather than hang.

A removed pause is kept for 30 days: [`kasl undo`](/reference/undo/) puts it back as it was recorded.

## Examples

```bash
# Show today's pauses
kasl pauses

# Show pauses for a specific date
kasl pauses list --date 2026-08-07

# Show only significant breaks
kasl pauses list --min-duration 30

# Record an hour-long lunch the monitor missed
kasl pauses add --start 13:00 --minutes 60 --reason "lunch"

# Record a short absence that must survive the duration filter
kasl pauses add --start 16:20 --minutes 10 --keep

# Record an absence on an earlier day
kasl pauses add --date 2026-08-07 --start 11:30 --minutes 45

# Remove a pause entered by mistake
kasl pauses remove 42

# Say what an hour the watcher took for a break really was
kasl pauses add --start 10:00 --minutes 60 --reason meeting
```

## Sample Output

```
Pauses for August 8, 2026

+---------+-------+-------+----------+----------------+
| ID      | START | END   | DURATION | REASON         |
+---------+-------+-------+----------+----------------+
| 214     | 10:30 | 11:15 | 00:45    | meeting (work) |
| 217     | 12:00 | 13:00 | 01:00    | lunch          |
| 221     | 15:15 | 15:40 | 00:25    | screen locked  |
|         |       |       |          |                |
| TOTAL   |       |       | 01:25    |                |
| AS WORK |       |       | 00:45    |                |
+---------+-------+-------+----------+----------------+
```

TOTAL is what the pauses take off the day; time away that was work is summed on
a line of its own. The REASON column is there on a day that has one.

## JSON output

`kasl pauses list --json` (or `kasl pauses --json`) prints the same day as one
document (conventions: [kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "date": "2026-08-08",
  "min_minutes": 15,
  "pauses": [
    { "id": 214, "start": "2026-08-08T10:30:00", "end": "2026-08-08T11:15:00", "seconds": 2700, "kept": true, "reason": "meeting", "work": true, "from": null, "locked": false },
    { "id": 217, "start": "2026-08-08T12:00:00", "end": "2026-08-08T13:00:00", "seconds": 3600, "kept": true, "reason": "lunch", "work": false, "from": null, "locked": false },
    { "id": 221, "start": "2026-08-08T15:15:00", "end": "2026-08-08T15:40:00", "seconds": 1500, "kept": false, "reason": null, "work": false, "from": null, "locked": true }
  ],
  "total_seconds": 5100
}
```

`min_minutes` is the threshold the list was cut at - `--min-duration`, or the
configured `min_pause_duration`. `kept` marks a [protected pause](#protected-pauses---keep).
`work` marks time away that counts as work, which `total_seconds` leaves out.
`from` names the program that recorded it. `locked` says the screen was locked
during it.
A pause still running ends, for the arithmetic, at this moment.

## How pauses affect productivity

Productivity is the share of available time you were actually at the machine:

```text
Available Work Time = Workday Length - Long Pauses
Net Work Time       = Available Work Time - Short Pauses
Productivity        = Net Work Time / Available Work Time * 100
```

Long pauses - detected absences at or above `min_pause_duration`, plus every protected pause - are time you were away, so they leave the denominator entirely. Short pauses are brief interruptions while you were present, so they lower the numerator only.

Time away that was work is neither: it takes nothing off.

Recording a genuine absence therefore raises productivity: the time no longer counts against you. That is the honest use of `pauses add`, and the only one it supports - it records absences, it does not manufacture them.

> **Note:** earlier versions had a separate `kasl breaks` command that invented break times to lift the productivity figure above the reporting threshold. It has been removed. Existing break records were migrated into the pause list as protected pauses, so historical reports keep their numbers.

## Related commands

- **[`day edit`](/reference/day/#kasl-day-edit)** - The whole day in a list, to put several things right at once
- **[`pause`](/reference/pause/)** and **[`resume`](/reference/resume/)** - Take a pause as it happens
- **[`report`](/reference/report/)** - View the complete workday summary including pauses
- **[`watch`](/reference/watch/)** - Monitor activity and detect pauses automatically
- **[`export`](/reference/export/)** - Export pause data for external analysis
