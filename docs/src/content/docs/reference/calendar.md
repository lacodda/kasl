---
title: "calendar"
description: The year's holidays, short days and days off, read from a calendar file - and the norm they make.
---

The `calendar` command shows a year: its holidays, the days moved by them, the
days you took off, and how many days and hours of work that leaves.

## Usage

```bash
kasl calendar [YEAR] [--json]
kasl calendar import <FILE>
kasl calendar set <DATE> <holiday|short|working> [--note TEXT]
kasl calendar unset <DATE>
```

- `YEAR`: The year to show; this one when it is left out.
- `--json`: Print the year as one JSON document instead of the table - see
  [JSON output](#json-output).

```console
$ kasl calendar 2027

2027

+-------------------------+-----------+-------------------+-------------------------------+
| DATE                    | DAY       | KIND              | NOTE                          |
+-------------------------+-----------+-------------------+-------------------------------+
| 2027-01-01              | Fri       | holiday           | New Year's Day                |
| 2027-01-04 - 2027-01-15 | Mon - Fri | vacation, 10 days | the sea                       |
| 2027-01-18              | Mon       | holiday           | Martin Luther King Jr. Day    |
| 2027-01-20              | Wed       | day off           | moving house                  |
...
| 2027-12-31              | Fri       | holiday           | New Year's Day (substitute)   |
+-------------------------+-----------+-------------------+-------------------------------+
238 working days, 1904 hours
```

## What a day asks for

kasl knows weekdays and nothing else: Monday to Friday are worked,
[`productivity.workday_hours`](/concepts/configuration/#productivity) each. Other
days of yours are `productivity.workdays`:

```bash
kasl config set productivity.workdays tue-thu,sat
```

What the calendar adds:

| Kind | What it asks for |
| --- | --- |
| `holiday` | Nothing |
| `short` | An hour less than a full day, as on the eve of a holiday in some countries |
| `working` | A full day, on a weekend: one that was moved |

A [day off](/reference/day/) asks for nothing either. The sum of what is left is
the norm that [`kasl week`](/reference/week/) and [`kasl sum`](/reference/sum/)
hold your hours against.

No country is built in. A year's holidays are decided by a government, late in
the year before and sometimes again within it; a program with last year's would
be wrong without knowing it.

## `kasl calendar import`

Reads the holidays out of a file. Each year the file covers is replaced whole,
so a corrected calendar is imported again; your days off are not touched.

```console
$ kasl calendar import holidays.ics
✅ 2021 - 2031: 126 holidays on working days.
```

Three kinds of file are understood:

- **An iCalendar file** (`.ics`), as calendar programs export and holiday sites
  publish. Every all-day event is a holiday, by its name. Google publishes one
  for each country - in Google Calendar, under *Other calendars*, *Browse
  calendars of interest*; the calendar's settings have its address in iCal
  format. The observances in it, days with a name that everybody works, are left
  out. An event that repeats by a rule instead of having a date for each year is
  left out as well, and the command says so.
- **A production calendar** in JSON that lists the free days of each month,
  `{"year": 2026, "months": [{"month": 5, "days": "1,2,3,8*,9"}]}`, with `*` for
  a short day - the form [xmlcalendar.ru](https://xmlcalendar.ru) publishes for
  several countries. A weekend day missing from the list is worked.
- **A kasl-server's calendar**, `{"days": [{"date": "2026-12-24", "kind":
  "short_day", "note": "Christmas Eve"}]}`, with the kinds `holiday`, `short_day`
  and `working_weekend`.

A holiday that falls on a weekend changes nothing and is not kept.

kasl opens the file and nothing else: it does not follow an address, so saving
the calendar to disk is yours to do.

## `kasl calendar set` and `unset`

`set` says what one date is, over what the calendar said; `unset` makes it what
its weekday says.

```console
$ kasl calendar set 2027-12-24 short --note "Christmas Eve"
✅ 2027-12-24 is a short day.
```

## JSON output

`kasl calendar --json` prints the year as one document (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "year": 2027,
  "days": [
    { "date": "2027-01-01", "kind": "holiday", "note": "New Year's Day" },
    { "date": "2027-12-24", "kind": "short_day", "note": "Christmas Eve" }
  ],
  "days_off": [
    { "date": "2027-01-04", "kind": "vacation", "note": "the sea" }
  ],
  "working_days": 257,
  "norm_seconds": 7398000
}
```

- `days` are the dates that are not what their weekday says: `holiday`,
  `short_day` or `working_weekend`.
- `days_off` are the days taken off, one entry each: `vacation`, `sick` or
  `day_off`.
- `working_days` counts the days that ask for work, and `norm_seconds` is what
  they ask for together.

## Examples

```bash
# This year
kasl calendar

# Next year, once its holidays are published
kasl calendar import 2027.ics
kasl calendar 2027

# The hours of work in this year
kasl calendar --json | jq '.norm_seconds / 3600'
```

## Related commands

- [`day`](/reference/day/) - Take a day off
- [`week`](/reference/week/) and [`sum`](/reference/sum/) - Hours against the norm
- [`config`](/reference/config/) - The hours of a day and the days of a week
