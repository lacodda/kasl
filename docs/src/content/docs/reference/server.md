---
title: "server"
---

The `server` command connects this machine to a [kasl-server](https://github.com/lacodda/kasl-server) - the team server that collects workdays from everyone's agent and gives a manager a dashboard.

Connecting is optional. kasl works entirely on its own, and nothing in this command changes that: the local database stays the record of your day either way.

## Usage

```bash
kasl server <SUBCOMMAND>
```

| Subcommand | Purpose |
| --- | --- |
| `connect` | Connect this machine with an agent token |
| `status` | Show the connection and whether it still works |
| `days` | Have finished days go by themselves or not, and see how they go |
| `push` | Send a day's work to the server now |
| `flush` | Send every day still waiting to reach the server |
| `queue` | Show the days still waiting, and why |
| `manifest` | Show what this server stores about you |
| `backfill` | Queue every recorded day in a date range and send them |
| `pulse` | Tell the server whether you are working right now - off until you turn it on |
| `disconnect` | Forget the connection and remove the stored token |

## Getting a token

You do not issue your own token. An administrator creates one on the server - under the person it reports for, labelled with the machine it belongs to - and hands it over. The server shows a token once, at issue, and stores only its hash afterwards, so a lost token is replaced rather than recovered.

## `kasl server connect`

```bash
kasl server connect [OPTIONS]
```

- `--url <URL>`: Server address, e.g. `https://kasl.example.com`. Left out, it is taken from `KASL_SERVER_URL`, and asked for when that is not set either.
- `--token-stdin`: Read the agent token from stdin instead of asking for it.
- `--ca-certificate <PATH>`: PEM file holding the certificate authority that signed the server's certificate.

The token is asked for at a prompt. There is no option that takes it: a token on a command line ends up in shell history, and every program on the machine can read it there. A run with nobody to ask [is handed it](#without-a-terminal).

```console
$ kasl server connect
kasl-server URL: https://kasl.example.com
https://kasl.example.com is kasl-server vX.Y.Z
Agent token (issued by your administrator): ****************
Connected as Kirill Lakhtachev (agent 'laptop')
From today on, each day goes to https://kasl.example.com by itself once it is over: when `kasl end` closes it, or the next morning if nothing did. `kasl server days disable` stops that.
What was recorded before today stays here until you send it: `kasl server backfill`.
```

That is what connecting agrees to: [finished days, from today on](#kasl-server-days). Connecting to the same server again, with a new token, leaves it as it was.

### Without a terminal

To set up a machine from a script, pipe the token in or put it in the environment:

```bash
kasl server connect --url https://kasl.example.com --token-stdin < token.txt

KASL_SERVER_URL=https://kasl.example.com KASL_SERVER_TOKEN="$TOKEN" kasl server connect
```

The first line of stdin is the token, and it wins over the variable. Once connected, the token is in the OS keyring and neither is needed again.

A machine without a keyring - a container, a build agent - is connected with `KASL_SERVER_TOKEN` and keeps it there: every run that talks to the server, `kasl server push` and the watcher among them, takes the token from the variable when it is set, and from the keyring when it is not. kasl says so when it connects. The plugins it runs are not given the variable.

The checks are the same ones, and the exit code says how they went: 0 is a machine that is connected, its token stored, and 1 one that is not, with the reason on stderr and nothing changed. [`kasl server status --json`](#json-output) then says whose token it is.

### What it checks, and why in that order

**First, that the address is a kasl-server.** A URL is asked about before the token is, so a typo in the address is reported as a typo rather than as a rejected token - two different problems with two different fixes.

**Then, whose token it is.** The server is asked who it thinks is connecting, and the answer is printed. A token is an opaque string; one pasted from the wrong chat window works perfectly and quietly files this machine's days under a colleague's name. The check costs one request and puts the mistake in front of a person while they are still looking.

Nothing is written until both checks pass. A half-written connection - an address saved with a token the server never accepted - would leave the agent looking configured while every upload failed.

On the way, the first check also sets this machine's clock against the server's (see [The clock](#the-clock)), and says so when they are ten seconds or more apart - before the first pulse is refused for it.

### Where the token is kept

In the operating system's credential store: Credential Manager on Windows, Keychain on macOS, the Secret Service on Linux - the same place as every other kasl credential (see [ADR 0001](https://github.com/lacodda/kasl/blob/main/docs/adr/0001-os-keyring.md)). The config file records the address only, so it stays safe to read, copy between machines, and paste into a bug report.

### Self-hosted certificates

A company kasl-server is routinely behind a private CA or a self-signed certificate, which the system trust store does not know about. Name the CA that signed it:

```bash
kasl server connect --url https://kasl.internal --ca-certificate /etc/ssl/company-ca.pem
```

The certificate is *added* to the trust store rather than replacing it, so public certificates keep working. There is deliberately no option to turn verification off: that would also accept anyone else's certificate, on a connection carrying a bearer token.

The scheme is never guessed. `http://` and `https://` differ by whether the token crosses the network in the clear, which is not a default worth inventing on your behalf. An `http://` address of another machine is accepted, with a warning before the token is typed and in every `status`. A server on this machine is a different matter: nothing leaves it, and a proxy named in `HTTP_PROXY` is not asked to pass the requests on.

## `kasl server status`

```bash
kasl server status [--json]
```

- `--json`: Print what the checks found as one JSON document - see [JSON output](#json-output).

Reaches the server rather than reading the config back, because what you run this to find out is whether the connection still works:

```console
$ kasl server status
Configured server: https://kasl.example.com
https://kasl.example.com is kasl-server vX.Y.Z
Connected as Kirill Lakhtachev (agent 'laptop')
server vX.Y.Z - api v1 - ok
privacy level moderate: This server stores your working hours, when you were
interrupted, and the names of tasks you logged - but none of the text you typed
about them. `kasl server manifest` has the whole of it.
Days: each one goes by itself once it is over. The last to arrive was 2026-12-30, 15 h ago.
Pulse: on - the last one went 12 s ago (working).
```

Each part can fail on its own, and each failure names its own fix - the server unreachable, the token no longer accepted (revoked, or the account deactivated), or a configured server with no token stored, which means connecting again.

The `server ... api ...` line is the pair that decides whether this agent and that server understand each other: the server's own version, and the API version it serves this agent under. Both come from the server rather than being assumed here, so when an upload is refused you can see which two versions are actually talking. Reaching that line at all means they are compatible - the checks above it are what `connect` enforces.

The privacy level is the server's own sentence about what it keeps, asked for at that moment; [`kasl server manifest`](#kasl-server-manifest) is the whole of it. A server that does not say has no such line.

The last lines are [the days](#kasl-server-days) and [the pulse](#kasl-server-pulse). They are read from what kasl recorded, not from the server, so they are printed whatever the checks above them found - a server that cannot be reached is exactly when "the last one went 20 min ago" is worth reading.

### The clock

The health check that asks whether the server answers also measures this machine's clock against the server's: the answer carries the server's time in its `Date` header, and kasl compares it with the middle of the request's round trip on its own clock. It needs neither the token nor the pulse, so it works from the first `connect`.

Ten seconds apart or more, either way, `status` says so in a warning: every moment kasl records - a workday's start, a pause - is off by as much. More than a minute ahead matters to the server itself: it refuses a pulse stamped further than that in its future. The fix is the system's own time sync. The measurement is good to about a second plus half the round trip - plenty for a check that cares about ten. `--json` carries it as `clock_skew_seconds`, and [`kasl doctor`](/reference/doctor/) checks it among everything else.

## `kasl server days`

```bash
kasl server days [enable | disable]
```

- `enable`: Have each day go by itself once it is over, from today on.
- `disable`: Send days only by hand, with [`push`](#kasl-server-push).
- With neither, shows how the days go, without touching the network.
- `--json`: With neither, print that as one JSON document - see [JSON output](#json-output). Refused with `enable` or `disable`, which print what they did.

Connecting turns it on. A connection made by a kasl that only sent days by hand stays as it was until you run `enable`.

```console
$ kasl server days
Days: each one goes by itself once it is over. The last to arrive was 2026-12-30, 15 h ago.
```

### When a day goes

- **When you end it.** [`kasl end`](/reference/end/) sends the day after its questions about the tasks, and waits five seconds for the server at most. So does `kasl report --send`, which ends the day too.
- **Within minutes, when something else ended it** - the button on a toast, `kasl day off` at noon. The [watcher](/reference/watch/) sends it.
- **The next morning, when nobody ended it.** It goes as it stands, without an end, as soon as the next day has begun. `kasl end --date yesterday` gives it one, and it goes again.
- **Again, when it changes.** A task finished later, a pause added, a start corrected: the watcher compares the last two weeks with what the server has, and sends the days that differ. An older day goes again after a command that changed it, if the server has it.
- **A [day off](/reference/day/#with-a-team-server)** goes as soon as you say it, the ones to come too.

A day that is still going on never goes by itself. What the server hears about the present is [the pulse](#kasl-server-pulse), and that is off until you turn it on.

With no watcher running, days go when `kasl end` runs, and it takes along the ones that are late.

### What stays

Days from before you connected, and days recorded while it was off. Changing one of them does not send it either. [`kasl server backfill`](#kasl-server-backfill) sends them when you say so.

### When one does not arrive

A server that is down, or a token that was revoked, loses nothing: the day waits in [the queue](#the-queue), and is tried every five minutes.

A day the server would not take as it is - a task without a name - is not offered again and again. It goes once something in it has changed, and until then it is named:

```console
$ kasl server days
Days: each one goes by itself once it is over. The last to arrive was 2026-12-29, 1 d ago.
2026-12-30 was refused by the team server, and goes again once something in it changes: tasks[0]: name is empty
```

`kasl doctor` names it too, and while you are at work [a toast](/reference/watch/#the-days-own-toasts) says it once. Days that have been on their way for more than a day are said the same way.

Why it is done this way: [ADR 0033](https://github.com/lacodda/kasl/blob/main/docs/adr/0033-finished-days-go-by-themselves.md).

## `kasl server push`

```bash
kasl server push [OPTIONS]
```

- `--last`, `-l`: Send yesterday instead of today.
- `--date <YYYY-MM-DD>`: Send a specific day.

Sends one day now, whether it is over or not - its start and end, its pauses, and its tasks. Finished days [go by themselves](#kasl-server-days); this is for the rest, and for a script. A [day off](/reference/day/#with-a-team-server) goes with its kind - `vacation`, `sick` or `day_off` - whether an hour of it was worked or not. A pause's [reason](/reference/pause/#where-the-reason-goes) stays on this machine, and a meeting is not among the pauses: the server takes each of them off the day, and a meeting was work.

```console
$ kasl server push
Sent 2026-08-31 to the server: 4 pauses, 6 tasks
```

Nothing is sent for a day that was never started, which is the honest answer rather than an error:

```console
$ kasl server push --last
No workday recorded for 2026-08-30 - nothing to send.
```

### Sending the same day twice is safe

The server stores a day as a unit, and the last upload wins. Pushing an unchanged day leaves the server exactly as it was; pushing a day you have since corrected - a task renamed, a break added with [`pauses add`](/reference/pauses/) - replaces the stored copy with the corrected one. There is no separate "update" to remember.

That is also why a failed push costs nothing: whatever went wrong, the day is still here, and sending it again is the whole fix.

### A day is sent whole, including its deletions

Every push says "this is everything I hold for this date". A task you deleted here is therefore deleted there too, and the count is printed when it happens:

```console
$ kasl server push
Sent 2026-08-31 to the server: 4 pauses, 6 tasks
1 task(s) removed on the server - deleted here since the last upload
```

The deletion is scoped to the date being sent. A task carried across several days keeps its copy on the others, so pushing an old day cannot erase work recorded on a different one.

### Time zones

Every timestamp is sent with this machine's UTC offset, and the day carries its own calendar date rather than one derived from the clock. Both matter once a team spans time zones: bare wall-clock time from two countries cannot be compared, and near midnight the date of an instant and the date the work belongs to disagree.

The offset is taken per timestamp, so a day spanning a daylight-saving change keeps both of its halves right. The two wall-clock readings that have no single offset - the hour skipped when clocks go forward, the hour repeated when they go back - are refused by name instead of guessed, because either guess would silently move an hour of work.

### When a push fails

The kinds of failure need different things from you, so they are reported differently.

**The server refused the day.** The payload will not be accepted as sent, and sending it again will not help. The server's own explanation is printed - which task, which field - so it can be fixed here and pushed again.

**The server refused you.** The token was revoked, or the account closed. The fix is [`kasl server connect`](#kasl-server-connect); the day is queued meanwhile.

**The server could not answer.** It is down, unreachable, or asking for a pause. The day is unchanged locally, and it is queued:

```console
$ kasl server push
2026-08-31 did not reach the team server: cannot reach kasl-server at https://kasl.example.com: connection refused
Nothing is lost: the watcher goes on trying.
```

With [days sent by hand](#kasl-server-days) nobody goes on trying: the next push takes the day along, or `kasl server flush` does.

A day the server will never accept as sent is the one that is not queued: it would be retried forever. It is reported, so you can fix it and push again.

## The queue

A laptop that spends a week off the network still has that week's work. Every day that could not be delivered is remembered. Where days [go by themselves](#kasl-server-days) the watcher sends them when the server is back; otherwise the next successful push pays the whole debt off. In normal use the queue is something you never have to think about.

Two properties are worth knowing:

**A queued day is rebuilt when it is sent, not replayed as it was.** The queue holds a date, not a stored copy of the payload. A day you correct while the network is down arrives corrected.

A day lands in the queue for one more reason than a failed push: its tasks or pauses changed after it may have gone up. Removing a task or a pause, and putting one back with [`kasl undo`](/reference/undo/#with-a-team-server), queues its day, because a day the server already has would otherwise keep the old version. Taking a day off with [`kasl day off`](/reference/day/#with-a-team-server) queues it too. Such a day goes by itself when it is from after the connection or the server has it; any other waits for a push or `flush`.

The queue belongs to the connection. Disconnecting empties it, and so does connecting to another server: what was owed to one is not for the other.

**A backlog goes in one request.** The server takes a batch of days and answers about each one separately, so a single day it will not accept does not strand the rest behind it. Long backlogs are split into batches automatically.

### `kasl server push` carries the backlog

A successful push sends the queue too, on the connection that was just proven to work:

```console
$ kasl server push
Sent 2026-09-03 to the server: 3 pauses, 5 tasks
Sending 4 days...
Sent 2026-08-28 to the server: 2 pauses, 4 tasks
Sent 2026-08-29 to the server: 5 pauses, 6 tasks
Sent 2026-08-30 to the server: 1 pause, 2 tasks
Sent 2026-08-31 to the server: 4 pauses, 6 tasks
4 sent, 0 refused, 0 still waiting
```

### `kasl server flush`

```bash
kasl server flush
```

Sends what is owed without pushing today - useful from a script, or when you want the backlog gone but today is not finished.

```console
$ kasl server flush
Sending 2 days...
Sent 2026-08-30 to the server: 1 pause, 2 tasks
2026-08-31 was refused and has been dropped from the queue: tasks[0]: name is empty
1 sent, 1 refused, 0 still waiting
```

A day the server refuses is named and dropped rather than kept: it would be refused identically on every future attempt. A day the server could not answer for stays, and the summary says so.

### `kasl server queue`

```bash
kasl server queue [--json]
```

- `--json`: Print the owed days as one JSON document - see [JSON output](#json-output).

Shows what is still owed, with how many attempts each has taken and what went wrong last time. It does not touch the network, so it answers on a train:

```console
$ kasl server queue
2 days are waiting to be sent:
  2026-08-30 - 3 attempts, last: cannot reach kasl-server at https://kasl.example.com: connection refused
  2026-08-31 - 1 attempt, last: cannot reach kasl-server at https://kasl.example.com: connection refused
```

```console
$ kasl server queue
Nothing is waiting to be sent.
```

### `kasl server backfill`

```bash
kasl server backfill [--from <YYYY-MM-DD>] [--to <YYYY-MM-DD>]
```

- `--from <YYYY-MM-DD>`: First date of the range. Without it, the whole history.
- `--to <YYYY-MM-DD>`: Last date; defaults to today.

For history that predates the connection - a machine that tracked locally for months before the team got a server:

```console
$ kasl server backfill --from 2026-08-01 --to 2026-08-31
21 recorded days between 2026-08-01 and 2026-08-31
Sending 21 days...
Sent 2026-08-03 to the server: 2 pauses, 4 tasks
...
21 sent, 0 refused, 0 still waiting
```

With no `--from`, the range opens at the first day this machine ever recorded - which is usually what a machine connecting for the first time actually owes:

```console
$ kasl server backfill
214 recorded days, the whole history from 2025-11-04 to 2026-09-21
Sending 214 days...
...
214 sent, 0 refused, 0 still waiting
```

The first recorded date is named rather than left as "the beginning", because it is the one fact worth reading before a year of your days reaches the server.

Only dates that have a workday or a [day off](/reference/day/) are queued, so weekends and holidays inside the range are skipped rather than queued as days that can never be sent. The days are queued before they are sent, so a run interrupted halfway leaves the rest owed rather than forgotten - running it again, or `flush`, continues where it stopped.

## `kasl server manifest`

```bash
kasl server manifest [--json]
```

- `--json`: Print the manifest as one JSON document, field by field as the server sent it - see [JSON output](#json-output).

What this installation stores about you, read from the server itself:

```console
$ kasl server manifest
Privacy level on this server: moderate
This server stores your working hours, when you were interrupted, and the names of tasks you logged - but none of the text you typed about them.
What it stores:
  workdays - the date, when the day started, when it ended, and whether you marked it as leave, sick or a day off
  pauses - each interruption: when it began, how long it lasted, and whether it was a break you entered yourself
  tasks - what you logged: the name and how complete you marked it - not your comment
  account - your email, display name, role, department, and which machines report for you
  live status - whether your agent currently reports you as working, on a break, or not in a day - the latest one only, replaced each time it arrives, never kept as a history
What it never collects:
  keystrokes or what you type
  window titles
  which applications you run
  screenshots or camera images
  web pages you visit
  file names or paths
  your location
Who can see it:
  you, in your own account
  the manager of your department
  administrators of this installation
Who can see your pay:
  Sam Whitfield, an administrator
Sent outside this server:
  a Slack channel (team) - about everyone: alerts about your day; a day you closed
Read from outside this server:
  No dashboard tool reads people's hours from here.
Retention: Kept for as long as the installation keeps it: there is no automatic deletion. A deactivated account keeps its history rather than losing it.
If the level changes: Changing this setting affects what arrives from now on. Narrowing it does not erase what is already stored, and widening it does not bring back what was dropped.
This level was last set 2026-09-02 11:30.
The level is the installation's, set by an administrator on the server. kasl shows it; it cannot widen or narrow it from here.
```

Every word of that comes from the server. The manifest is generated there from the level the server actually enforces when a day arrives, not written by hand and not kept here - so it describes the installation you report to rather than the one kasl was built against, and it cannot claim a restraint the server does not apply. The last-set time is the exception to "printed as received": the server reports it in UTC and kasl shows it in your own time zone.

"Who can see your pay" names each person who can, with their role: the holders of the server's finance privilege. "Nobody but you." means the server says no one else can. A server older than 0.36 does not say, and the section says so rather than guessing either way.

Two lists say where your data goes besides the server's own pages:

- **Sent outside this server** - the chats and systems the server sends messages about people to: where, by the name the operator gave it (never the address), about whom, and what each message carries.
- **Read from outside this server** - the dashboard tools reading people's hours from the server with somebody's read token: what the tool is, whose access it reads with, about whom, and what it can read.

Both are said even when empty - "nothing about you is sent anywhere else" is a promise, and a section that appeared only when something left would make its absence say nothing. A server older than the list (kasl-server 0.23 for what is sent, 0.29 for what is read) says neither, and kasl says that it does not say, rather than reading the silence as nothing.

### The level is the installation's

kasl shows the level; it does not set it. An administrator chooses it for the whole installation, and there is no personal opt-out - a flag here that appeared to narrow what leaves your machine would be a promise kasl cannot keep, because the filtering happens on the server as the day is written.

What the command is for is the other half of that: if you are asked to run an agent that notices when you stop typing, you can read what it results in from the terminal you already have open, instead of signing into the server that watches you in order to find out what it watches.

### What the levels mean

| Level | What the server keeps |
| --- | --- |
| `full` | Your hours, every interruption with the reason you gave, and your tasks with their comments |
| `moderate` | Your hours, when you were interrupted, and task names - but none of the text you typed |
| `coarse` | Your hours and how much of the day you were away - not when, and not what you worked on |

Narrowing happens at ingest, not on a screen: a field a level excludes is dropped before the day is written, so it never reaches the server's database or its backups.

## `kasl server pulse`

```bash
kasl server pulse [enable | disable]
```

- `enable`: Start telling the server whether you are working right now.
- `disable`: Stop telling it.
- With neither, shows how the pulse is going, without touching the network.
- `--json`: With neither, print how the pulse is going as one JSON document - see [JSON output](#json-output). Refused with `enable` or `disable`, which print what they did.

Everything else this command sends is about the past: a day goes up when it is over. The pulse is the one thing about the present. Once it is on, the watcher tells the server once a minute whether you are **working** (in an open workday, not in a pause), **paused** (in an open workday, in a pause) or **idle** (no workday open - before it starts, or after `kasl end`). The team dashboard shows it as who is working right now.

```console
$ kasl server pulse enable
Pulse on: the watcher tells https://kasl.example.com once a minute whether you are working, on a break, or not in a day - the state only, never the task or the reason for a break.
The first pulse arrived: the server shows you as working.
```

### Off until you turn it on

Connecting agrees to send finished days. A live signal of whether you are at your keyboard is a different thing to agree to, so connecting does not turn it on, and nothing on the server can. The choice belongs to the connection: [`disconnect`](#kasl-server-disconnect) forgets it, and connecting to a different server starts with it off again - agreeing to tell one installation where you are is not agreeing to tell the next.

### What it sends

The state and the moment it was observed, with your UTC offset - nothing else. Not the task you are on: that belongs to the day, under the privacy level [the manifest](#kasl-server-manifest) describes. Not the reason for a break either, which never leaves this machine; in a [meeting](/reference/pause/#a-meeting-is-work) you are working. The server keeps the latest pulse only, replacing it each time, never as a history, and the manifest lists it at every level. The token says which machine is reporting, so the pulse does not carry a name of its own.

A change goes at once rather than at the next minute: the dashboard is looked at when someone wonders where a colleague went, and a break reported a minute late is wrong at exactly that moment. The interval is the server's - it answers every pulse with how often it wants one and how long it believes one - so there is nothing to configure here.

### Who sends it

The [watcher](/reference/watch/). It is the one process that knows whether this is a pause, so it is the only sender; `enable` turns the pulse on, waits for the watcher's first one and tells you how it went, and sends nothing of its own. With no watcher running, nothing goes:

```console
$ kasl server pulse enable
Pulse on: the watcher tells https://kasl.example.com once a minute whether you are working, on a break, or not in a day - the state only, never the task or the reason for a break.
No background watcher is running, so nothing goes out until one starts - `kasl watch`.
```

The setting is read by the running watcher within seconds, so turning the pulse on or off needs no restart.

### How it is going

```console
$ kasl server pulse
Pulse: on - the last one went 12 s ago (working).
```

When pulses stop arriving, the reason and the last one that got through are both shown:

```console
$ kasl server pulse
Pulse: on, but the last one (20 s ago) did not arrive: cannot reach kasl-server at https://kasl.example.com: connection refused
The last one that arrived went 6 min ago.
The server stops believing a pulse after 3 min, so it now shows you as offline.
```

A server that could not answer is asked again at the next interval; one that refused - a revoked token, a server older than the pulse, a clock too far ahead - is asked again five minutes later, and running `enable` again asks at once. A watcher that has stopped is spotted too: it is overdue for its next attempt, and `pulse` says so and names `kasl watch`.

The server measures your clock on every pulse. Past ten seconds, `pulse` says how far and in which direction, because every time this machine records is off by as much - and the server refuses a pulse stamped more than a minute ahead.

### Turning it off

```console
$ kasl server pulse disable
Pulse off. The server keeps the last state it received, and shows you as offline once that is 3 min old.
```

There is no "stop" to send - the server goes by silence. So the dashboard does not go blank the moment the pulse is off: it shows the last state until that is too old to believe, and then shows you as offline.

## Which server this agent needs

kasl and kasl-server ship on their own schedules, so the version of the server
on the other end is not something this machine chooses. Each subcommand below
names the endpoint it calls and the server version that first answered it.

<!-- historical versions -->

| From kasl | Subcommands | Endpoint | Needs kasl-server |
| --- | --- | --- | --- |
| v1.7.0 | `connect`, `status`, `disconnect` | `GET /health`, `GET /api/v1/agent/whoami` | **0.14.1** |
| v1.8.0 | `push` | `POST /api/v1/days` | **0.14.1** |
| v1.9.0 | `queue`, `flush`, `backfill` | `POST /api/v1/days/batch` | **0.14.1** |
| v1.13.0 | `manifest` | `GET /api/v1/privacy/agent` | **0.14.1** |
| v1.14.0 | `pulse` | `POST /api/v1/agent/heartbeat` | **0.17.0** |
| v1.31.0 | `days` | `POST /api/v1/days/batch` | **0.14.1** |

The floor is the same for all but the pulse, and `whoami` is what sets it. The
server has accepted uploads since 0.3.0, backlogs since 0.4.0 and the agent
privacy manifest since 0.10.0, but `connect` asks whose token it is holding
before it stores anything, and 0.14.1 is where that question could first be
answered. A server older than that cannot be connected to at all, which is the
honest outcome: the alternative would be filing this machine's days under a
name nobody checked.

The pulse is the one exception. A server between 0.14.1 and 0.17.0 takes the
connection and the days, and answers a pulse with `404`; `kasl server pulse`
then says the server does not take one and names 0.17.0, and the watcher asks
again only every five minutes. Days are unaffected.

<!-- /historical versions -->

### On a server that is too old

`connect` reports the refusal and stores nothing. The server answers an unknown
`/api` path with `{"error":"no such endpoint"}` and `404`, so the failure names
the endpoint rather than arriving as a hang or as HTML read back as success.

A server that turned into an old one after you connected answers a day the same
way. That says nothing about the day, so it stays in [the queue](#the-queue).

### On a newer server

Always safe. `/api/v1` keeps its meaning for as long as agents call it; a change
that would alter it arrives as `/api/v2` with a migration written for agents.
Everything the server has grown since - departments, the audit log, signals, the
month heatmap - is read by people in its web UI and changes nothing this agent
sends.

## `kasl server disconnect`

```bash
kasl server disconnect
```

Removes the stored token, then the configured address - in that order, so a failure never leaves a working credential behind with nothing pointing at it. What you agreed to goes with the address, and [the queue](#the-queue) with it: a later `connect` starts with the pulse off, and with days going from that day on. Disconnecting does not revoke the token on the server; ask an administrator to revoke it if the machine is being handed on.

Local data is untouched. Days already uploaded stay on the server, and everything in the local database stays where it is.

## JSON output

`status`, `days`, `queue`, `pulse` and `manifest` take `--json` and print one document
each; the conventions every kasl document keeps are in
[kasl in scripts and CI](/guides/scripting/#json-for-programs).

`kasl server status --json` - each check, and the first that failed:

```json
{
  "connected": true,
  "url": "https://kasl.example.com",
  "token": true,
  "reachable": true,
  "server_version": "X.Y.Z",
  "api_version": "v1",
  "user": "Ada Lovelace",
  "agent": "laptop",
  "privacy_level": "moderate",
  "problem": null,
  "clock_skew_seconds": 1,
  "days": {
    "by_themselves": true,
    "from": "2026-09-01",
    "last": { "date": "2026-09-02", "at": "2026-09-02T18:04:11" },
    "waiting": 0,
    "waiting_because": null,
    "refused": []
  },
  "pulse": {
    "enabled": true,
    "sent_at": "2026-09-03T14:05:12",
    "state": "working",
    "attempted_at": "2026-09-03T14:05:12",
    "error": null,
    "warnings": []
  }
}
```

The checks run in order and stop at the first that fails, so a later field is
`null` when an earlier one stopped the walk - not asked, rather than failed:
no `token` means the server was never asked, `reachable: false` means nobody
was identified. `problem` is the failure in the words `status` prints for it.
`clock_skew_seconds` is how far this machine's clock is from the server's,
positive when this machine is ahead - see [The clock](#the-clock); `null`
when the server was not reached or its answer carried no date.
`privacy_level` is `full`, `moderate` or `coarse`, and `null` when the server
did not say. Not connected at all, everything but `connected: false` is `null`.

`kasl server days --json` is the `days` object on its own. `from` is the first
day that goes by itself, `null` when days go only by hand. `last` is the last
day the server took, whoever sent it, and when. `waiting` counts the days still
to go - `kasl server queue --json` names them - and `waiting_because` is why the
last of them did not. Each of `refused` is a `date` and the server's `reason`.

`kasl server pulse --json` is the `pulse` object on its own. `state` is what
the last pulse that arrived said - `working`, `paused` or `idle`; `error` is
why the last attempt did not arrive, `null` when it did; `warnings` are the
lines `status` would warn with (failing, silent, shown offline, clock skew).
Not connected, it is the pulse switched off: `enabled: false`, the rest
`null` or empty.

`kasl server queue --json`:

```json
{
  "days": [
    {
      "date": "2026-08-30",
      "queued_at": "2026-08-30T18:02:44",
      "attempts": 3,
      "last_attempt_at": "2026-08-31T09:15:03",
      "last_error": "cannot reach kasl-server at https://kasl.example.com"
    }
  ]
}
```

`kasl server manifest --json` carries the manifest's fields as the server sent
them - `level`, `summary`, `stored` (a list of `{what, detail}`),
`never_collected`, `visible_to`, `pay_visible_to` (who can see your pay, by name
and role), `sent_elsewhere` (a list of `{to, about, what}`), `read_elsewhere` (a
list of `{through, by, about, what}`), `retention`, `on_change` - and
`updated_at` in local time, `null` when the server does not record when the
level was set. `pay_visible_to`, `sent_elsewhere` and `read_elsewhere` are
`null` from a server too old to say; `[]` means nobody else sees your pay, or
that nothing leaves.

## Examples

```bash
# Connect, answering the prompts
kasl server connect

# Connect to a known address without the URL prompt
kasl server connect --url https://kasl.example.com

# Connect to a server behind a company CA
kasl server connect --url https://kasl.internal --ca-certificate /etc/ssl/company-ca.pem

# Check where the connection stands
kasl server status

# Send today's work
kasl server push

# Send yesterday, the morning after
kasl server push --last

# Send one particular day
kasl server push --date 2026-08-24

# See what is still owed, without touching the network
kasl server queue

# Send everything that is waiting
kasl server flush

# Read what this server stores about you
kasl server manifest

# Let the team dashboard show whether you are working right now
kasl server pulse enable

# See how the pulse is going, without touching the network
kasl server pulse

# Stop telling the server
kasl server pulse disable

# Upload history recorded before this machine was connected
kasl server backfill --from 2026-08-01

# Upload everything this machine has ever recorded
kasl server backfill

# Forget the connection on a machine being handed on
kasl server disconnect
```

## Related commands

- **[`watch`](/reference/watch/)** - The watcher, which sends the pulse once it is on
- **[`report`](/reference/report/)** - The daily report, which the corporate `si` integration submits separately
- **[`setup`](/reference/setup/)** - Configure the rest of kasl, including that separate reporting API
