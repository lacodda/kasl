---
title: "day"
description: Take a day off - a vacation, an illness, or just a day - so that nothing is recorded or asked of it.
---

The `day` command says what kind of day it is. A vacation, an illness, a day off
to move house: an hour recorded on such a day is a mistake, and a missing one is
none.

## Usage

```bash
kasl day off [DATE] [--to DATE] [--vacation | --sick] [--note TEXT]
kasl day on [DATE] [--to DATE]
```

`DATE` is `YYYY-MM-DD`, `today`, `tomorrow` or `yesterday`; today when it is
left out.

## `kasl day off`

- `--vacation`: It is a vacation.
- `--sick`: It is an illness. With neither, it is simply a day off.
- `--to <DATE>`: Every working day from the one date to the other. Weekends and
  the [calendar's](/reference/calendar/) holidays between them are free as they
  are, and are left alone.
- `--note <TEXT>`: A word about it, for yourself. It never leaves this machine.

```console
$ kasl day off 2027-01-04 --to 2027-01-15 --vacation --note "the sea"
✅ January 4 - January 15 (10 days): vacation.
```

A date named alone is taken off whatever day of the week it is. Saying it again
with another reason changes the reason.

On such a day:

- **The watcher starts no workday**, however long you type: a letter answered on
  vacation does not make a day of work.
- **No toast reminds you** of a break, an open day or a report.
- **The week and the month ask nothing of it.** It has a row in
  [`kasl week`](/reference/week/) and [`kasl sum`](/reference/sum/) that says
  what it was, and it is neither in the average nor in the norm.
- **`kasl status`** says `vacation`, `sick leave` or `day off`.

### In the middle of a day

Going home ill at noon is `kasl day off --sick`. Today's workday ends at that
moment, as [`kasl end`](/reference/end/) would end it, and the morning stays
recorded:

```console
$ kasl day off --sick
✅ December 30: sick leave.
ℹ️ Today's workday ended at 12:10.
```

What was worked on a day off counts: the hours are in the week, and over its
norm.

## `kasl day on`

Makes days off working days again: back early, or a slip of the date.

```console
$ kasl day on 2027-01-15
✅ January 15: working days again.
```

If the day is today and its workday was ended, the workday is open again.

## With a team server

A team that sees nobody on Tuesday wants to know why. When this machine is
connected to a [kasl-server](/reference/server/), the days are queued as you say
them, and go with the next push - the days to come too, so your team knows
before you leave.

What goes is the date and one word: `vacation`, `sick` or `day_off`. The note
does not. If the reason is nobody's business, leave it out: a plain
`kasl day off` says that you are away and no more. The server keeps the word at
every [privacy level](/reference/server/#kasl-server-manifest).

A day taken back goes as a day of work without an hour in it, because a server
that was told of a day has no way to forget it.

## Examples

```bash
# Not today
kasl day off

# Two weeks of summer
kasl day off 2027-07-05 --to 2027-07-16 --vacation

# Yesterday was spent in bed
kasl day off yesterday --sick
```

## Related commands

- [`calendar`](/reference/calendar/) - The year's holidays, and every day off in it
- [`week`](/reference/week/) and [`sum`](/reference/sum/) - What is asked of the week and the month
- [`end`](/reference/end/) - Close the day without taking it off
- [`server`](/reference/server/) - What a team server is told
