---
title: "A day with kasl"
sidebar:
  order: 1
---

The point of kasl is that most of the day needs nothing from you. The daemon
records the workday while you work; you decide what to call the work and when to
file it. This is that day, start to finish.

## Once: start the daemon

```bash
kasl watch
```

It goes to the background and returns the PID. Everything below assumes it is
running - without it there are no intervals, no pauses and no workday.

Better still, have it start itself:

```bash
kasl autostart enable
```

On Windows this registers a Task Scheduler entry, falling back to the Registry
run key without admin rights; on macOS it writes a LaunchAgent, on Linux a
systemd user unit. After that the day starts recording when you do.

## Morning: what am I working on

One command says where you left off: how the last day went and whether it still
needs something, what is in progress, and what came into the inbox since.

```console
$ kasl morning

Wednesday, December 30

Yesterday: 09:20 - 17:45, 7h 30m worked, 93% productive, 3 tasks (3 done).
This week: 16h 7m worked. Norm 40h: 23h 53m to go, 7m ahead so far.

In progress:
  [92] ORBIT-455 Signal strength history (25%)
  [91] Profile the predictor (50%)

The inbox since yesterday, 17:45:
  NEW               ORBIT-476  Pass times are an hour off after the clock change
  status→In Review  ORBIT-488  Map legend overlaps the zoom buttons on a phone
  resolved          ORBIT-449  Orbit refresh fails without a network
```

Tasks do not have to be typed from memory. Say once where your repositories are,
and kasl offers today's commits as candidates. With Jira or the GitLab plugin
(`kasl plugin setup gitlab`) set up, resolved issues and what you pushed there
come too:

```bash
kasl config set git.repositories '["~/code"]'
kasl task find
```

Pick from the list. Anything already logged is filtered out, so running it again
later in the day offers only what is new.

For work that leaves no commit, add it directly:

```bash
kasl task add --name "Design review for the export screen"
```

If the same kind of task recurs, keep it as a template and stop retyping it:

```bash
kasl template add --name standup --task-name "Daily standup" --completeness 100
kasl task add --template standup
```

Assigned Jira issues arrive on their own. The daemon polls them into an inbox
and raises a desktop notification when something new lands on you:

```bash
kasl inbox          # what is waiting
kasl inbox take PROJ-412   # turn one into a task
```

Yesterday's work, for the morning standup, is one command away - the hours
and the tasks as markdown, ready to paste:

```bash
kasl standup --last
```

The next morning the standup is already written:

```console
$ kasl standup --last
## Saturday, August 8, 2026

Worked 7h 37m, 09:12-18:04.

**Done**

- PROJ-412 Fix session timeout on the settings page - stale cookie jar
- Review PR #318: pause merging

**In progress**

- PROJ-419 Draft migration for protected pauses (60%) - backfill pending
```

## During the day: the parts the monitor cannot see

The monitor watches the keyboard and the mouse. An hour in a meeting room, a
call taken away from the desk, a lunch that ran long - all of it looks like the
same silence, and a meeting is not a lunch.

Say which one it is as you get up:

```bash
kasl pause meeting      # work, away from the keyboard
kasl pause lunch        # a break
kasl resume             # back; forgetting it is fine
```

The pause ends by itself when you get back to work, so there is nothing to
remember. If you left without a word, put it on the record afterwards, with its
real time:

```bash
kasl pauses add --start 13:00 --minutes 45 --reason lunch
```

Mostly you will not have to: back from a long absence, you get a toast asking
whether it was a meeting, and one press says yes.

Add `--keep` when the absence is deliberately short and must survive the
minimum-duration filter.

To keep the day in sight without asking, put it in your shell prompt or status
bar - today's work so far, a pause in progress, `watch off` when nothing is
recording, the inbox. See [The day in your prompt](/guides/prompt-line/).

```bash
kasl status         # 6h 40m | inbox 9 (3 new)
```

Two hours without a break and a toast suggests one. If that is too often, or
toasts should leave your evenings alone, say so once:

```bash
kasl config set notifications.break_after 180
kasl config set notifications.quiet_hours '["mon-fri 18:00-09:00", "sat-sun"]'
```

Update progress as work moves:

```bash
kasl task list          # ids for today
kasl task edit 3        # name, comment, completeness
kasl task edit 3 --completeness 80 --spent 1h30m
```

With `--spent` on a task or two, the report says [where the day
went](/reference/report/#where-the-day-went), and with an `--estimate` how each
stands against its plan.

## End of day: look, then file

Look at the day before sending it. The intervals, the breaks and the
productivity figure were all recorded as they happened:

```bash
kasl report
```

If the productivity figure looks wrong, it usually means an absence is missing
rather than that the day went badly - see [Pauses](/reference/pauses/). Record
it and look again. When more than one thing is off, [`kasl day
edit`](/reference/day/#kasl-day-edit) lists the day stretch by stretch and asks
what each one really was.

What the figures cannot say goes in a line of your own; the report and the
standup carry it:

```bash
kasl note Network down until noon, moved the release to Friday
```

When the day reads true, end it. One command says what it came to, asks which of
the open tasks are done, and offers to send the report where there is somewhere
to send it:

```console
$ kasl end
✅ Workday ended: 09:10 - 17:37.
7h 28m worked, 93% productive, 2 tasks (0 done).
This week: 23h 35m worked. Norm 40h: 16h 25m to go, 7m ahead so far.
? Which of these are done? Space marks, Enter goes on ›
❯ ⬚ [91] Profile the predictor (50%)
  ⬚ [92] ORBIT-455 Signal strength history (25%)
```

You do not have to watch the clock for it: when the day reaches its eight
hours and is still open, a toast says so and offers **End the day**.

Forgot yesterday? `kasl end --date yesterday` closes it at the last activity seen
that day, not at the moment you remember, and asks the same about it. A report
that never went is said in a toast at the start of the next day, and `kasl
report --last --send` files it.

Keep the day where the rest of your notes live: `--append` writes the summary
into a daily note, and running it again replaces what it wrote before.

```bash
kasl standup --append ~/vault/Daily/{date}.md
```

## End of week

On Friday from 17:00 a toast puts the week in one sentence. The days behind it
are one command:

```console
$ kasl week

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

## A day off

```bash
kasl day off --sick                                    # ill since this morning
kasl day off 2027-07-05 --to 2027-07-16 --vacation     # two weeks of summer
```

Nothing is recorded on such a day and nothing is asked of it; a team server
hears why you are away. The year's holidays come from a calendar file:
`kasl calendar import holidays.ics`.

## End of month

```bash
kasl sum            # the month so far, day by day
kasl report --month # file the monthly summary
```

The month accumulates one day at a time, against what its
[calendar](/reference/calendar/) asks for:

```console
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

For a time sheet that wants hours rather than intervals, export the hourly
breakdown:

```bash
kasl export report --format excel --hourly
```

## What this costs you per day

Two commands worth of attention: `kasl morning` at the start and `kasl end` at
the end, plus a `kasl pause` whenever you step away from the keyboard for
something that counts. Everything else the daemon did while you
were working.

## Related pages

- [`morning`](/reference/morning/) and [`end`](/reference/end/) - the two ends of the day
- [`watch`](/reference/watch/) - the daemon and its settings
- [`report`](/reference/report/) - the daily report and submission
- [`pause`](/reference/pause/) - leaving the desk, with a reason
- [`day`](/reference/day/) and [`calendar`](/reference/calendar/) - a day put right, days off, holidays and the norm
- [`pauses`](/reference/pauses/) - recording absences the monitor missed
- [`standup`](/reference/standup/) - the day or the week as markdown
- [`week`](/reference/week/) - the week, day by day and in one sentence
- [`status`](/reference/status/) - the day in one line, for a prompt
- [`inbox`](/reference/inbox/) - the inbox in detail
- [Configuration](/concepts/configuration/) - thresholds behind all of this
