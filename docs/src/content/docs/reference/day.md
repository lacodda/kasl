---
title: "day"
description: Put a recorded day right, or take a day off - a vacation, an illness, or just a day - so that nothing is recorded or asked of it.
---

The `day` command is about one day as a whole: `edit` puts right what was
recorded of it, `off` and `on` say what kind of day it is.

## Usage

```bash
kasl day edit [DATE] [--start HH:MM] [--end HH:MM]
kasl day off [DATE] [--to DATE] [--vacation | --sick] [--note TEXT]
kasl day on [DATE] [--to DATE]
```

`DATE` is `YYYY-MM-DD`, `today`, `tomorrow` or `yesterday`; today when it is
left out.

## `kasl day edit`

The watcher knows when the keyboard was quiet, not why, and nothing at all of
the hour before the machine was on. `edit` shows the day the way
[`kasl report`](/reference/report/) counts it, and asks about the line you
choose:

```console
$ kasl day edit yesterday
? Tuesday, December 29: 7h 15m worked ›
  Began at 09:00
  09:00 - 13:00       4h  work
    10:00 - 10:30      30m  meeting (work)
❯ 13:00 - 13:45      45m  pause
  13:45 - 15:00   1h 15m  work
  15:00 - 16:00       1h  dentist
  16:00 - 18:00       2h  work
  Ended at 18:00
  Done
```

- **A stretch of work** that was not: when you were away, all of it or a part,
  and why.
- **A pause**: say why, say that it was work, or change its times. One that you
  or another program put there can be taken off again.
- **When the day began and ended.** A day that was never ended gets its end; the
  end of today can be taken back - `It goes on`.

After each answer the list is there again with the new sum. Esc leaves, and so
does `Done`; nothing typed at a question changes nothing.

A reason counts as work when it is one of
[`monitor.work_reasons`](/reference/pause/#a-meeting-is-work). Times are typed as
`13:00-13:45`. Everything is written as you say it, there is nothing to save.

**What the watcher saw is kept.** A correction is put over it, as
[`kasl pauses add --keep`](/reference/pauses/#kasl-pauses-add) puts a pause:
take the correction off, and the pause that was seen is back. When a pause turns
out shorter than it was seen, the minutes it gives up are recorded as work,
since you have just said that they were.

### Without a terminal

The times of the day can be given at once, and then nothing is asked:

- `--start <HH:MM>`: When the day began.
- `--end <HH:MM>`: When it ended.

```console
$ kasl day edit yesterday --start 8:30
✅ Tuesday, December 29: 08:30 - 18:00 (was 09:00 - 18:00).
7h 45m worked, 95% productive, 3 tasks (3 done).
```

An hour is a moment of that day, which goes on [past
midnight](/concepts/configuration/#where-a-day-ends): `--end 01:30` is half past
one in the night after.

Pauses are [`kasl pauses add` and `kasl pauses remove`](/reference/pauses/)
there.

### A day nobody recorded

A day at a customer's, on a machine without kasl: `edit` asks when you worked,
or takes it from both flags.

```bash
kasl day edit 2026-12-28 --start 10:00 --end 16:30
```

For today the beginning is enough, and the day goes on from there.

### After the report has gone

A day changed after its report was sent is still the old one wherever it went,
and `edit` names the command that sends it again. It does not send it by itself:
a second mail is yours to decide on. A connected [team
server](/reference/server/#when-a-day-goes) gets the day anew by itself.

## `kasl day off`

A vacation, an illness, a day off to move house: an hour recorded on such a day
is a mistake, and a missing one is none.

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
✅ January 15: a working day again.
```

If the day is today and its workday was ended, the workday is open again.

## With a team server

A team that sees nobody on Tuesday wants to know why. When this machine is
connected to a [kasl-server](/reference/server/), the days go there as you say
them - the days to come too, so your team knows before you leave. Where you send
days by hand, they go with the next push.

What goes is the date and one word: `vacation`, `sick` or `day_off`. The note
does not. If the reason is nobody's business, leave it out: a plain
`kasl day off` says that you are away and no more. The server keeps the word at
every [privacy level](/reference/server/#kasl-server-manifest).

A day taken back goes as a day of work without an hour in it, because a server
that was told of a day has no way to forget it.

## Examples

```bash
# What did the watcher make of yesterday?
kasl day edit yesterday

# The first hour was a call, away from the keyboard
kasl day edit --start 08:30

# Not today
kasl day off

# Two weeks of summer
kasl day off 2027-07-05 --to 2027-07-16 --vacation

# Yesterday was spent in bed
kasl day off yesterday --sick
```

## Related commands

- [`pauses`](/reference/pauses/) - One pause at a time, from a script too
- [`calendar`](/reference/calendar/) - The year's holidays, and every day off in it
- [`week`](/reference/week/) and [`sum`](/reference/sum/) - What is asked of the week and the month
- [`end`](/reference/end/) - Close the day without taking it off
- [`server`](/reference/server/) - What a team server is told
