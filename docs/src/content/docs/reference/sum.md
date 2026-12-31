---
title: "sum"
---

The `sum` command shows a month's working hours - this one unless another is asked for: one row per day, the total and the average, and how the hours stand against the month's norm.

## Usage

```bash
kasl sum [OPTIONS]
```

- `--month <YYYY-MM>`: Another month than this one - one kasl recorded, or brought in by [`import`](/reference/import/).
- `-l, --last`: The month before this one. Not accepted with `--month`.
- `--json`: Print the month as one JSON document instead of the table - see [JSON output](#json-output).

`sum` only shows the month. The month is sent with
[`kasl report --month`](/reference/report/); until 1.21 `sum` also took a
`--send` flag that did nothing, and it is gone so that one command sends a
month.

## Examples

```bash
# Display this month's summary
kasl sum

# The month as JSON, for a script
kasl sum --json

# Another month, and the one before this
kasl sum --month 2026-10
kasl sum --last

# Submit the monthly report
kasl report --month
```

## Sample Output

```
$ kasl sum --month 2026-11
Working hours for November, 2026

+------------+--------+----------------------+
| DATE       | HOURS  | PRODUCTIVITY         |
+------------+--------+----------------------+
| 2026-11-09 | 08:21  | 97.1%                |
| 2026-11-10 | 07:37  | 97.2%                |
| 2026-11-11 | 07:30  | 92.1% (Veterans Day) |
...
| 2026-11-25 | 07:26  | 96.4%                |
| 2026-11-26 |        | Thanksgiving Day     |
| 2026-11-27 | 07:17  | 93.0% (day off)      |
| 2026-11-30 | 07:36  | 95.8%                |
|            |        |                      |
| TOTAL      | 114:30 |                      |
| AVERAGE    | 07:38  |                      |
| NORM       | 104:00 |                      |
+------------+--------+----------------------+

Monthly work productivity: 95.2%
Norm 104h: 10h 30m over
```

Each day's hours are the TOTAL its [`report`](/reference/report/) shows: the
intervals between long pauses, with the ones shorter than `min_work_interval`
left out. A day reads the same in the report and in the month.

A [holiday](/reference/calendar/) and a [day you took off](/reference/day/) say
what they were in place of their productivity, or beside it when they were
worked all the same. A day nobody worked is not in the average.

**NORM** is what the month's days ask for: `productivity.workday_hours` for each
working day, less its holidays, short days and days off. The last line holds the
hours against it. While the month goes on, it says how much is left and how the
days already over are doing: `Norm 176h: 61h 20m to go, 2h 40m behind so far`.
Nothing is asked of the days before your record began.

## JSON output

`kasl sum --json` prints the same month as one document (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "month": "2026-11",
  "days": [
    { "date": "2026-11-25", "kind": "work", "note": null, "work_seconds": 26812, "productivity": 96.4, "rest_day": false },
    { "date": "2026-11-26", "kind": "holiday", "note": "Thanksgiving Day", "work_seconds": 0, "productivity": 0.0, "rest_day": false }
  ],
  "total_seconds": 412222,
  "average_seconds": 27481,
  "productivity": 95.2,
  "norm_seconds": 374400,
  "balance_seconds": 37822
}
```

(Two days of the sixteen are shown.)

`kind` is `work`, `holiday`, `vacation`, `sick`, `day_off` or `rest_day`, and
`note` the holiday's name or what was said of the day off. `norm_seconds` is what
the whole month asks for, `balance_seconds` the hours of the days before today
less what those days asked for.

`rest_day` marks a company rest day the reporting API named, which the month
counts as a full eight-hour day without anyone having worked it. The closing
`productivity` is the average over recorded days; it is `null` while there are
none.

## Related commands

- [`report`](/reference/report/) - Generate a single day's report
- [`calendar`](/reference/calendar/) - The holidays and days off the norm leaves out
- [`week`](/reference/week/) - The week, with its longest stretches and its tasks
- [`watch`](/reference/watch/) - Monitor activity that feeds into the summary
- [`pauses`](/reference/pauses/) - Record absences that affect productivity
- [`export`](/reference/export/) - Export monthly summary data
- [`import`](/reference/import/) - Bring in past months from Toggl Track or Clockify
- [`setup`](/reference/setup/) - Configure the reporting API
