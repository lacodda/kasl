---
title: "Features"
---

An overview of what kasl does and how its pieces fit together. Command-level detail lives in [Reference](/reference/watch/); this page is the map.

## Activity Monitoring

A background daemon (`kasl watch`) watches keyboard and mouse input and turns it into workdays, work intervals and pauses - nothing to start or stop by hand.

- **Workday start**: begins once continuous activity reaches `activity_threshold`.
- **Work after midnight**: belongs to the day it was begun in, until `day_boundary` and for as long as you go on past it. A look at the machine in the night [begins no day](/concepts/configuration/#where-a-day-ends).
- **Pause detection**: an inactivity gap of `pause_threshold` or more, the machine asleep included, opens a pause at the last input; it closes and is kept if it lasted at least `min_pause_duration`.
- **Locking the screen**: a pause at once, until you unlock it.
- **Background operation**: runs as a daemon; `kasl watch --foreground` runs it in the current terminal with live output instead.

```json title="config.json"
{
  "monitor": {
    "min_pause_duration": 20,
    "pause_threshold": 60,
    "poll_interval": 500,
    "activity_threshold": 30,
    "min_work_interval": 10,
    "day_boundary": "03:00"
  }
}
```

Minutes for the shortest break that gets recorded and the shortest interval
kept in reports; seconds of inactivity before a pause opens and of activity
before a workday starts; milliseconds between activity checks; the hour a day
ends at. `kasl config set monitor.pause_threshold 90` changes one of them - see
[Configuration](/concepts/configuration/) for the full reference.

## Pauses With A Reason

The monitor only sees keyboard and mouse, so it cannot tell a meeting from a lunch. [`kasl pause`](/reference/pause/) says it as you leave:

- **From this moment**: the pause starts with the command, not a minute after the last key.
- **It ends by itself**: [`kasl resume`](/reference/resume/) closes it, and so does getting back to work.
- **A meeting is work**: reasons in `monitor.work_reasons` take nothing off the day's hours or productivity.

```bash
kasl pause lunch
kasl pause meeting
kasl resume
```

An absence nobody announced goes on the record afterwards, with [`kasl pauses add`](/reference/pauses/):

- **Explicit times**: you state when the absence began and how long it lasted - nothing is inferred.
- **`--keep`**: exempts an entry from the duration filter and from being merged into an adjacent detected pause, and puts it over what the watcher saw.
- **Conflict prevention**: an entry that contradicts a pause already on record is refused rather than silently merged.
- **`--from`**: another program records what it knows - a lesson, a workout - and a retry records nothing twice.

```bash
kasl pauses add --start 13:00 --minutes 60 --reason "lunch"
kasl pauses add --start 16:20 --minutes 10 --keep
```

## Days Off, Holidays And The Norm

Forty hours a week is right until the first holiday. kasl reads the year's holidays from a calendar file and holds your hours against what is left:

- **[`kasl day off`](/reference/day/)**: a vacation, an illness or a day of your own. The watcher records no workday on it, and nothing is asked of it.
- **[`kasl calendar import`](/reference/calendar/)**: holidays from an iCalendar file, short days and worked weekends from a production calendar. No country is built in.
- **The norm**: [`kasl week`](/reference/week/) and [`kasl sum`](/reference/sum/) say what the days ask for, what is left, and whether you are ahead or behind so far.
- **Your team knows**: a connected [team server](/reference/server/) hears that you are away and why - one word, never the note.

```bash
kasl calendar import holidays.ics
kasl day off 2027-07-05 --to 2027-07-16 --vacation
```

## A Morning And An Evening

[`kasl morning`](/reference/morning/) is where to start: how the last day you worked was left, with the command for whatever it still needs, the tasks in progress, and what the inbox did in between - over the weekend on a Monday, over all of a vacation after one. [`kasl end`](/reference/end/) is where to stop: what the day came to and where the week stands, which of the open tasks are done, and the report, sent on a yes. A day nobody closed is closed the next morning with `kasl end --date yesterday`, at the last activity seen on it.

## A Day Put Right

A quiet keyboard was lunch, or a printed page being read; the first hour was a call on the way in. [`kasl day edit`](/reference/day/#kasl-day-edit) shows a day stretch by stretch, as the report counts it, and asks about the line you choose: when, why, and whether it was work. What was recorded stays underneath, so a correction can be taken back.

## Productivity

```text
Available Work Time = Workday Length - Long Pauses
Net Work Time       = Available Work Time - Short Pauses
Productivity         = Net Work Time / Available Work Time * 100
```

Long pauses - detected absences at or above `min_pause_duration`, plus every protected pause - leave the denominator entirely; short pauses lower the numerator only. `kasl report --send` refuses to submit a day when productivity falls below `min_productivity_threshold`, and `kasl report` warns once enough of the expected workday (`min_workday_fraction_before_suggest`) has passed while productivity is still low.

```json title="config.json"
{
  "productivity": {
    "min_productivity_threshold": 75.0,
    "workday_hours": 8.0,
    "min_workday_fraction_before_suggest": 0.5
  }
}
```

## Task Management

Full task lifecycle, tags, and templates:

```bash
kasl task add --name "Review PR" --comment "Security review" --completeness 0 --tags "urgent,backend"
kasl task list --tag "urgent"
kasl task edit 1
kasl task remove --today

kasl template add --name "daily-standup"
kasl task add --template "daily-standup"

kasl tag add "urgent" --color "red"
```

Completeness is a 0-100 percentage: 0 means not started, 100 means done, anything between is in progress.

## Reporting

```bash
kasl report          # today
kasl report --last   # yesterday
kasl report --send   # submit to the configured reporting API

kasl week            # this week: hours, the longest stretches, the tasks
kasl sum             # this month's totals and daily breakdown
kasl report --month  # submit the monthly summary
```

A report shows work intervals, pauses, tasks, and productivity for one day; [`week`](/reference/week/) adds the longest stretch of each day without a break and puts the week in one sentence; `sum` aggregates the current month - daily hours, an average, and rest-day integration from the company calendar. All of them filter out intervals shorter than `min_work_interval` before display and before submission, so a few minutes of stray activity around a break does not clutter the numbers - and a day's hours in the week and the month are exactly its report's total.

## Data Export

```bash
kasl export report --format csv
kasl export tasks --format json
kasl export summary --format excel
kasl export all --format json    # report + tasks + summary
```

Formats: CSV, pretty-printed JSON, or Excel (one worksheet per export, with headers and autofit).

## Output for Scripts

Exports are files; `--json` is the same data on stdout, for a status bar or a
script that asks a question and goes on:

```bash
kasl report --json | jq '.work_seconds'
kasl inbox list --json | jq -r '.issues[0].key'
```

Every command that prints data takes it, and every document keeps the same
conventions - an object at the top, every key present, local moments,
durations in seconds. `--plain` keeps the human output but drops colour, emoji
and table frames, for logs and `grep`. See
[kasl in scripts and CI](/guides/scripting/#json-for-programs).

`--anon` prints the same output with task names, issue keys and every other
word of yours replaced by stand-ins that stay the same from command to
command - for a transcript to paste into a bug report. See
[Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).

## A Demo to Try It On

[`kasl demo`](/reference/demo/) builds eight invented weeks - workdays,
pauses, tasks, an inbox - in a directory of its own, and `kasl demo <command>`
runs any command on them: `kasl demo report`, `kasl demo sum`,
`kasl demo inbox`. Your own records are neither read nor changed, and the
commands that act on the machine or a server (`watch`, `autostart`, `server`)
are refused there.

## GitLab and Jira

Both feed `kasl task find`, which imports Jira issues resolved today and, from the GitLab plugin, the commits you pushed today. Jira is configured through `kasl setup`; GitLab is a plugin that ships with kasl and is set up with `kasl plugin setup gitlab`.

- **GitLab**: the `kasl-plugin-gitlab` [plugin](/reference/plugin/). It authenticates with a personal access token kept in the OS keyring, offers your pushed commits to `task find`, and feeds your assigned issues and merge requests to the inbox. See [Working with the GitLab inbox](/guides/gitlab-inbox/).
- **Jira**: authenticates with a session cookie obtained from login credentials; supports custom fields (`inbox.custom_fields`) so extra Jira fields can be pulled into the inbox view and used for sorting (`sort_by_field`).

`kasl inbox` keeps a separate, persistent list of assigned open Jira issues - synced, ranked, and actionable independently of `task find`:

```bash
kasl inbox sync
kasl inbox list
kasl inbox take ISSUE-123
```

## SiServer / Reporting API

`kasl setup` configures the corporate reporting endpoint - the `si` block - used by `kasl report --send` for the day and `kasl report --month` for the month. Its password goes to the OS keyring, like Jira's; the config file holds only the login and the addresses.

What a submission contains is readable before it is made: [`kasl report --send --show`](/reference/report/#what-gets-sent) prints the multipart form field by field and posts nothing. For the other channel, [`kasl server manifest`](/reference/server/#kasl-server-manifest) reads what the team server stores about you from the server itself.

## System Integration

### Autostart

```bash
kasl autostart enable
kasl autostart status
kasl autostart disable
```

- **Windows**: Task Scheduler, falling back to a `HKCU\...\Run` registry entry if that fails.
- **macOS**: a LaunchAgent (`~/Library/LaunchAgents/com.lacodda.kasl.plist`).
- **Linux**: a systemd user unit.

### Background Monitoring

```bash
kasl watch             # start the daemon
kasl watch --foreground
kasl watch --stop
```

### Debug Logging

kasl keeps no log file; diagnostics go through `tracing` to stderr, off by default:

```bash
KASL_DEBUG=1 kasl watch --foreground   # shorthand for RUST_LOG=kasl=debug
RUST_LOG=kasl=trace kasl watch --foreground
```

See [Troubleshooting](/guides/troubleshooting/) for how to use this when something goes wrong.

## Credentials and Secrets

- Jira and SiServer passwords live in the OS keyring - Credential Manager on Windows, Keychain on macOS, Secret Service on Linux - under the service name `lacodda.kasl`. Nothing is encrypted with a key compiled into the binary; that scheme was removed in 1.0 (see [ADR 0001](https://github.com/lacodda/kasl/blob/main/docs/adr/0001-os-keyring.md)).
- The GitLab plugin's token lives in the OS keyring as `plugin.gitlab.token`. The reporting server's `auth_token` is stored as plain text in `config.json`, because it is read by the unattended background daemon and has no interactive prompt to fall back to. Keep the data directory private.

## A Watcher That Does Not Die Quietly

A keeper starts the watcher again when it crashes and writes down why, and every command says so when nothing is recording. [`kasl doctor`](/reference/doctor/) checks the watcher, the database, the config, the Jira and SiServer sign-ins and the team server - its token and whether the clocks agree - and names the command to run for each line that needs one; `kasl doctor --fix` runs what kasl can run itself.

The workday itself starts on sustained activity (`activity_threshold`) rather than the first stray keypress, and pauses close when you come back, so the productivity figure means something.

## Toasts About the Day

The watcher says five things by itself: that you have worked two hours without a break, that you were away for 41 minutes - with a button for a meeting, which is no break - that the day has its hours and is still open - with an **End the day** button - that yesterday's report was never sent, and, on Friday evening, the week in one sentence. Each can be switched off, and [quiet hours](/concepts/configuration/#quiet-hours) keep every toast away - the inbox's included, which are kept and said when the hours end. See [The day's own toasts](/reference/watch/#the-days-own-toasts).

## Triaging the Inbox

Beyond `task find`, the issues and merge requests waiting on you in Jira and GitLab share one inbox. `kasl inbox triage` walks a slice of the backlog issue by issue, and snoozing puts an issue down until a date and brings it back by itself. Rules settle the rest once: pin what is High, hide Epics, tag work by project.

A desktop notification about an inbox issue carries Take, Snooze and Dismiss, so most of the backlog is triaged without opening a terminal. This works on Windows and Linux; on macOS the notification API cannot report a click, so the buttons are left out rather than drawn dead.

## Jira Kept in Step

Taking an inbox issue can start it in Jira, finishing its task offers to close or comment on the issue, and an issue Jira resolves offers to finish the task. Moves go by Jira's status category, not by name, so a translated or custom workflow needs no setup.

## The Day in Your Prompt

[`kasl status`](/reference/status/) prints one line for a shell prompt or a status bar - `6h 40m | paused 12m | inbox 9 (3 new)`, or `watch off` when nothing is recording. [`kasl standup`](/reference/standup/) sums up the day or the week as markdown, for the standup or written into your daily note with `--append`. See [The day in your prompt](/guides/prompt-line/).

## Where the Day Went

Say how long a task should take, `--estimate 4h`, and how long it took, `--spent 2h30m`, and the [report](/reference/report/#where-the-day-went) shows what the day went on, which task ran over its plan, and how many hours nobody accounted for. See [Plan and fact](/reference/task/#plan-and-fact).

```bash
kasl task add --name "Calibrate the dish" --completeness 0 --estimate 4h
kasl task edit 12 --spent 2h30m
```

## Your Commits, Read Here

Name the folders your repositories are in, and the day shows what you committed: every branch, pushed or not, whatever host it goes to. [`standup`](/reference/standup/#commits) and [`report`](/reference/report/#commits) list them, and [`task find`](/reference/task/) turns the ones you pick into tasks. Git reads them from this disk, with no account and no token, and they [go nowhere](/concepts/configuration/#git).

```bash
kasl config set git.repositories '["~/code"]'
```

## A Way Back

`kasl undo` puts back the task, pause, tag or template the last remove command deleted - tags and all - for thirty days.

## Copies Nobody Has To Remember

The days are in one file, so kasl [copies it](/reference/backup/) once a day and before every upgrade of its schema, keeps the copies for up to half a year, thinner as they age, and puts them in a second folder too when you name one. [`kasl restore`](/reference/restore/) lists them and puts one back, and keeps what was there.

## Nothing To Remember To Send

`kasl report --send` with SiServer out of reach, the VPN off for one, leaves the report waiting: the watcher [sends it](/reference/report/#when-siserver-cannot-be-reached) once it can, as the day stands by then, and a toast says that it has gone. A report or a password SiServer refuses is not tried again behind your back. It waits for you.

On a machine [connected to a team server](/reference/server/#kasl-server-days) finished days go by themselves too, from the day it was connected: `kasl end` sends the one it closes, the watcher the rest, and one corrected later goes again. `kasl server days disable` leaves it to you.

## Honest Numbers

kasl records absences rather than inventing them, and says so when a day falls below your reporting threshold. Reports go where they need to: one command files the day or the month to your corporate API, and exports cover CSV, JSON and Excel, hourly breakdown included.

## What Leaves the Machine

Both channels can be read before anything is sent. `kasl server manifest` prints what the team server stores about you, in that installation's own words, read from the server rather than described in the docs. `kasl report --send --show` prints the payload the corporate API would receive, field by field, and sends nothing.

Passwords live in the OS keyring (see [Credentials and Secrets](#credentials-and-secrets)).

## Nothing That Hangs

Every prompt checks for a terminal first, so kasl under cron or under the daemon fails with the flag you needed instead of waiting for an answer nobody can give.

## Plugins

A program named `kasl-plugin-*` hears the day end and the report go out, runs on a day or an issue by hand, feeds the inbox beside Jira, or offers the day's tasks. `kasl plugin list` shows what is installed and what each needs. GitLab is one plugin, and it comes in the box. See [Plugins](/reference/plugin/).

## Your Coding Assistant

[`kasl mcp`](/reference/mcp/) serves the day, the week, tasks and the inbox to Claude Code or any MCP client: the same documents `--json` prints, connected by you and not by the installer. Tell it "add a task", "I am off to lunch" or "close the day" and it does that too; it removes nothing and sends no report, and with `--read-only` it only reads.

## A Team Server

`kasl server connect` points this machine at a self-hosted [kasl-server](https://github.com/lacodda/kasl-server). From then on each day goes there by itself once it is over, and again when you correct it; one that cannot be delivered waits until the server is back. `kasl server pulse enable` lets the team dashboard show whether you are working right now - off until you turn it on. Connecting is optional and changes nothing locally. See [`server`](/reference/server/).

## A Short Alias and Completions

`ka` is installed beside `kasl` as a *link* to the same binary, so an update can never leave one behind (see [Getting started](/getting-started/)). Completions are available for bash, zsh, fish, PowerShell and elvish; see [`completions`](/reference/completions/).

## Cross-Platform Support

kasl builds and runs on Windows 10+, macOS, and Linux, with no runtime dependencies beyond the OS keyring backend. Official release binaries target:

- `x86_64-pc-windows-msvc`
- `x86_64-unknown-linux-gnu`
- `aarch64-apple-darwin` (Apple Silicon)

Other platforms and architectures build from source via `cargo install kasl-cli`.

## Related pages

- [Configuration](/concepts/configuration/) - every setting referenced above
- [Database](/concepts/database/) - how the SQLite schema is organized
- [API Integrations](/concepts/api-integrations/) - Jira, SiServer and the GitLab plugin in more depth
- [Troubleshooting](/guides/troubleshooting/) - when a feature above does not behave as described
