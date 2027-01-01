---
title: "end"
---

The `end` command ends the workday: it writes the end, says what the day came
to, and goes through what an evening leaves behind - the tasks still open and a
report that has not been sent. With `--date` it closes a day you forgot to.

## Usage

```bash
kasl end [OPTIONS]
```

## Options

- `-d, --date <DATE>`: Close this day instead of today: `YYYY-MM-DD` or
  `yesterday`. See [A day you forgot](#a-day-you-forgot).
- `--send`: Send the day's report as well, without asking about it. With nowhere
  to send it, nothing is ended either.
- `--no-ask`: Ask nothing, on a terminal too: name what is left open instead.

## What it does

```console
$ kasl end
✅ Workday ended: 09:10 - 17:37.
7h 28m worked, 93% productive, 2 tasks (0 done).
This week: 23h 35m worked. Norm 40h: 16h 25m to go, 7m ahead so far.
? Which of these are done? Space marks, Enter goes on ›
❯ ⬚ [91] Profile the predictor (50%)
  ⬚ [92] ORBIT-455 Signal strength history (25%)
? Send the report to SiServer? (y/N) ›
```

1. **The end is written**, at this moment, before anything is asked: close the
   terminal on a question and the day has still ended. A pause taken with
   [`kasl pause`](/reference/pause/) and still on ends with it. The day's
   intervals and pauses are otherwise untouched.
2. **The day is summed up**: the hours, the productivity and the tasks as
   [`report`](/reference/report/) counts them, and where the week stands against
   the [norm](/reference/calendar/#what-a-day-asks-for).
3. **The tasks still open are asked about.** The ones you mark go to 100%. A
   task taken from the inbox is then asked about once more, as
   [`task edit`](/reference/task/) does: whether to close its issue too. Enter
   with nothing marked leaves everything as it is.
4. **The planned tasks are asked about.** How long each task of the day that has
   an [estimate](/reference/task/#plan-and-fact) took today, unless you said so
   already: `1h30m`, or Enter to leave it unsaid. With no estimates there is no
   question.
5. **The plugins are told.** Every plugin that is set up and hears
   `workday_end` is handed the day, as `kasl report --json` prints it, with the
   end and your answers in it. A plugin that fails is a warning, and the day
   stays ended.
6. **The team server gets the day**, when this machine is connected to one and
   [finished days go by themselves](/reference/server/#kasl-server-days). That
   was agreed to when it was connected, so it is not asked about. A server that
   does not answer in five seconds is left, and the day goes later.
7. **The report is offered**, when there is somewhere to send it - SiServer, or
   a [plugin](/reference/plugin/) that hears `report_ready` - and no channel has
   taken the day yet. Enter alone sends nothing. `y` sends it the way
   [`report --send`](/reference/report/#sending) does. A day that cannot be sent
   as it stands, with no tasks or below the minimum productivity, says why
   instead.

After midnight it is still the evening's day that ends, until
[`monitor.day_boundary`](/concepts/configuration/#where-a-day-ends), three in
the morning unless you set another hour.

Ending the day again moves its end to now, says what the end was, and tells the
plugins again. That is how a day closed too early is closed later.

## Without a terminal

In a script, a pipe or a scheduled task nothing is asked, and what would be a
question is a line:

```console
$ kasl end < /dev/null
✅ Workday ended: 09:10 - 17:37.
7h 28m worked, 93% productive, 2 tasks (0 done).
This week: 23h 35m worked. Norm 40h: 16h 25m to go, 7m ahead so far.
ℹ️ Still open; `kasl task edit ID -c 100` finishes one:
  [91] Profile the predictor (50%)
  [92] ORBIT-455 Signal strength history (25%)
ℹ️ The report has not been sent; `kasl report --send` sends it.
```

`kasl end --send` ends the day and files it in one run, and fails with exit code
1 when the report did not go. The day is ended all the same. A report SiServer
could not be reached for [waits, and goes by itself](/reference/report/#when-siserver-cannot-be-reached).

## A day you forgot

The watcher opens a day and does not close it. A day nobody closed is read up to
the last activity seen on it (see [A day that was never
closed](/reference/report/#a-day-that-was-never-closed)), and `--date` writes
that moment down as its end:

```console
$ kasl end --date yesterday
✅ Tuesday, December 29 ended: 09:20 - 17:45, the last activity seen that day.
7h 30m worked, 93% productive, 3 tasks (3 done).
```

It is not stretched to the moment you close it. A day that has an end keeps it,
and the command says so; [`kasl day edit`](/reference/day/#kasl-day-edit) is what
moves an end. The questions are the same, about that day's tasks and
that day's report; a task you have carried on since is not asked about.

## When you need it

- **You are leaving, and want the day settled**: the tasks, the issues behind
  them and the report, in one go.
- **The last stretch was not at the keyboard.** A meeting or a call that ended
  the working day leaves no activity for the watcher to see.
- **The watcher asked.** Once the day has reached its hours and is still open, a
  toast says so, with an **End the day** button that writes the end and says
  what the day came to - see [The day's own
  toasts](/reference/watch/#the-days-own-toasts).
- **Something should hear that the day is over.** A plugin that mails the day or
  files it somewhere hears `workday_end` when an end is written, and a team
  server gets the day.

The command closes a day that exists; it never opens one. If nothing was
recorded, there is no day to close, and `end` says so and fails rather than
reporting a stamp it did not write:

```
❌ No workday was started on 2026-01-15, so there is nothing to end. `kasl watch` opens the day, and `kasl report` shows what is recorded.
```

## Examples

```bash
# End the day, and answer what it asks
kasl end

# End it and send the report, asking only about the tasks
kasl end --send

# The same with nobody there
kasl end --send --no-ask

# Close the day that was forgotten
kasl end --date yesterday
```

## Related commands

- **[`morning`](/reference/morning/)** - The other end of the day
- **[`watch`](/reference/watch/)** - The daemon that opens the day
- **[`report`](/reference/report/)** - The day's intervals, tasks and productivity, and sending them
- **[`day`](/reference/day/)** - Going home ill: ends the day and says why
- **[`task`](/reference/task/)** - The tasks `end` asks about
- **[`pauses`](/reference/pauses/)** - Record an absence the monitor missed
- **[`plugin`](/reference/plugin/)** - The plugins that hear `workday_end`
- **[`server`](/reference/server/)** - The team server the day goes to
