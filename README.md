<p align="center"><img src="https://github.com/lacodda/kasl/raw/main/assets/banner.svg" alt="kasl - key activity synchronization and logging" width="720"></p>

> Your workday, recorded while you work: kasl watches activity in the background, turns it into intervals, pauses and tasks, and files the report for you.

<p align="center">
  <a href="https://crates.io/crates/kasl-cli"><img src="https://img.shields.io/crates/v/kasl-cli?style=flat-square" alt="crates.io"></a>
  <a href="https://www.npmjs.com/package/kasl-cli"><img src="https://img.shields.io/npm/v/kasl-cli?style=flat-square" alt="npm"></a>
  <a href="https://github.com/lacodda/kasl/actions"><img src="https://img.shields.io/github/actions/workflow/status/lacodda/kasl/ci.yml?style=flat-square" alt="CI"></a>
  <a href="https://github.com/lacodda/kasl/blob/main/LICENSE"><img src="https://img.shields.io/github/license/lacodda/kasl?style=flat-square" alt="License"></a>
</p>

## Why

Time sheets get filled in from memory, at the end of the day, when the day is already gone. You reconstruct when you started, guess how long lunch was, and try to recall what that morning hour went into.

kasl records it as it happens. A background daemon watches keyboard and mouse activity, decides when the workday started, notices the breaks, and keeps the intervals. Tasks come from your own commits and issues rather than from memory. At the end you look at the day and send it, instead of inventing it.

## A day in the life

Start the daemon once - or have it start itself at login - and forget about it:

```console
$ kasl watch
Watcher started in the background (PID: 24180).
```

Later, note what you worked on. Candidates come from today's commits and resolved Jira issues, so most of this is picking from a list rather than typing:

```console
$ kasl task find
Found: 1 incomplete, 2 jira, 4 gitlab
? Select tasks to import ›
❯ ◉ ↻ PROJ-419 Draft migration for protected pauses — 60%
  ◉ ◉ PROJ-412 Fix session timeout on the settings page
  ◯ ● Review PR #318: pause merging (a1c9f42)
```

Look at the day. The intervals, the breaks and the productivity figure were recorded while you worked:

```console
$ kasl report
Report for August 8, 2026

+--------------+-------+-------+----------+
| ID           | START | END   | DURATION |
+--------------+-------+-------+----------+
| 1            | 09:12 | 13:30 | 04:18    |
| 2            | 14:18 | 16:02 | 01:44    |
| 3            | 16:29 | 18:04 | 01:35    |
|              |       |       |          |
| TOTAL        |       |       | 07:37    |
| PRODUCTIVITY |       |       | 96.1%    |
+--------------+-------+-------+----------+

Tasks:

+---+----+---------------------------------------------------+------------------+------+
| # | ID | NAME                                              | COMMENT          | DONE |
+---+----+---------------------------------------------------+------------------+------+
| 1 | 1  | PROJ-412 Fix session timeout on the settings page | stale cookie jar | 100% |
| 2 | 2  | Review PR #318: pause merging                     |                  | 100% |
| 3 | 3  | PROJ-419 Draft migration for protected pauses     | backfill pending | 60%  |
+---+----+---------------------------------------------------+------------------+------+
```

The monitor only sees the keyboard and the mouse, so it cannot tell a meeting from a lunch. Say which as you get up; the pause ends when you are back at work:

```console
$ kasl pause meeting
Paused at 15:00: meeting (work)
`kasl resume` ends it, and so does getting back to work.
```

`kasl end` closes the day: it sums it up, asks which of the open tasks are done, and offers to send the report. Sending is a command of its own as well:

```console
$ kasl report --send
Your report dated August 8, 2026 has been successfully submitted
Wait for a message to your email address
```

The next morning `kasl morning` says where you left off, `kasl standup --last` has the day written as markdown, and `kasl sum` shows the month accumulating - the transcripts are in [A day with kasl](https://kasl.lacodda.com/guides/a-day-with-kasl/).

## What you get

Every line below is a section of [Features](https://kasl.lacodda.com/concepts/features/).

- **A workday that records itself** - the daemon starts the day on sustained activity, closes pauses when you come back, and counts work after midnight to the evening it belongs to.
- **Pauses with a reason** - `kasl pause lunch` as you leave; a meeting stays in the day's hours.
- **A watcher that does not die quietly** - restarted after a crash, with `kasl doctor --fix` to check everything it depends on and put it right.
- **A day you can put right** - `kasl day edit` lists it stretch by stretch: say what a pause was, or when the day really began.
- **Days off and the norm** - `kasl day off --vacation`, holidays from a calendar file, and the week and the month held against what is left.
- **A morning and an evening, a command each** - `kasl morning` says where you left off and what came in since; `kasl end` sums the day up, asks which tasks are done and offers to send the report.
- **Your commits, read here** - the day shows what you committed in the repositories on your disk, pushed or not; nothing of it goes out.
- **Tasks you do not have to remember** - commits and issues from GitLab and Jira arrive as candidates, and one inbox holds what waits on you.
- **Where the day went** - say how long a task should take and how long it took, and the report holds one against the other; what nobody said stays unsaid.
- **Jira kept in step** - taking, finishing and resolving move the issue and the task together.
- **The day in your prompt** - `kasl status` for a status bar, `kasl standup` for the standup.
- **A word when it matters** - a toast for an overdue break, an hour away that was a meeting, a day left open, a report not sent, and the week on Friday (`kasl week`); quiet hours keep them all for later.
- **A way back** - `kasl undo` restores what the last remove command deleted, for thirty days.
- **Copies nobody has to remember** - the database is copied once a day and before every upgrade of its schema, to a second disk too if you name one; `kasl restore` puts one back.
- **Nothing to remember to send** - a report sent with the VPN off goes once it is on, and finished days reach your team server by themselves.
- **Honest numbers** - absences are recorded, never invented.
- **Shown before it leaves the machine** - `--show` and `kasl server manifest` print what would be sent.
- **Passwords in the OS keyring**, never in a key shipped inside the binary.
- **Output a script can read** - `--json` and `--plain` on every command that prints data.
- **Plugins in any language**, an **MCP server** your coding assistant reads the day through and writes what you tell it, and an optional **team server**.
- **Reports, exports and a short `ka` alias** - CSV, JSON and Excel, completions for five shells.

## Install

**With Scoop** (Windows):

```powershell
scoop bucket add lacodda https://github.com/lacodda/scoop-bucket
scoop install kasl
```

**With Homebrew** (macOS, Linux):

```bash
brew install lacodda/tap/kasl
```

Both put `ka` and the GitLab plugin beside `kasl`. Other routes - npm (`npm i -g kasl-cli`), `cargo install kasl-cli`, one-line installers and binary releases - and the installer variables are in [Getting started](https://kasl.lacodda.com/getting-started/).

## Quick start

Nothing recorded yet? `kasl demo report`, `kasl demo sum`, `kasl demo inbox` - any command after `kasl demo` runs on eight invented weeks, kept apart from your own records. Coming from Toggl Track or Clockify? `kasl import export.csv` brings your past weeks in.

```bash
kasl setup                # first-run wizard: monitor settings, integrations, credentials
kasl watch                # start monitoring in the background
kasl autostart enable     # and have it start at login
kasl task find            # pick up today's commits and issues
kasl report               # see the day
kasl report --send        # file it
```

Data lives in the platform user data directory. Full command reference and concepts: **[kasl.lacodda.com](https://kasl.lacodda.com)**.

## Status

In daily use on Windows, macOS and Linux, and everything above works today; renamed commands keep answering to their old names until 2.0. Versions and what landed in each: [CHANGELOG](https://github.com/lacodda/kasl/blob/main/CHANGELOG.md).

## Documentation

The documentation site (Astro Starlight) lives in [`docs/`](https://github.com/lacodda/kasl/tree/main/docs); architecture decision records are in [`docs/adr/`](https://github.com/lacodda/kasl/tree/main/docs/adr).

## License

MIT (c) [Kirill Lakhtachev](https://lacodda.com)
