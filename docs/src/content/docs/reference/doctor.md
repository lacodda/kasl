---
title: "doctor"
description: Whether this machine's kasl is in working order - the watcher, the database, the config, the connections and the plugins - what to run where it is not, and with --fix, running it.
---

The `doctor` command looks at everything kasl needs on this machine at once,
and names the command to run for every line that needs one. With `--fix` it
runs what it can itself, then looks again.

A time tracker fails quietly. A watcher that died at lunch, a Jira password
that expired over the weekend, a clock that drifted a minute ahead of the team
server - each shows only in the evening's report, as hours that are not there.
`kasl doctor` is the one place to ask.

## Usage

```bash
kasl doctor [--fix] [--json]
```

- `--fix`: Do what the checklist says, where kasl can, then take the checklist
  again - see [Fixing what it found](#fixing-what-it-found).
- `--json`: Print the checklist as one JSON document - see [JSON output](#json-output).

```text
$ kasl doctor
Version X.Y.Z · data in C:\Users\ada\AppData\Local\lacodda\kasl

Watcher
  ✅ Running since 08:55 (PID 4120)
  ⚠️ Does not start at login
       → kasl autostart enable
  ⚠️ Crashed once in the last 7 days, the last at 11:02 (exit code 101), and was started again: thread 'tokio-runtime-worker' panicked at src/libs/inbox.rs:42:9:
       thread 'tokio-runtime-worker' panicked at src/libs/inbox.rs:42:9:
       index out of bounds: the len is 0 but the index is 0

Database
  ✅ C:\Users\ada\AppData\Local\lacodda\kasl\kasl.db (2.4 MB)
  ✅ Schema version 23, the one this kasl writes
  ✅ Passes SQLite's integrity check
  ✅ Every row points at rows that exist
  ✅ 36 KB of free space inside it - not worth a VACUUM

Config
  ✅ C:\Users\ada\AppData\Local\lacodda\kasl\config.json reads as written

Jira
  ❌ Jira refused the stored password
       → kasl inbox sync

kasl-server
  ✅ https://kasl.example.com answers: kasl-server X.Y.Z
  ✅ The clock agrees with the server's (within 1 s)
  ✅ The token is accepted: Ada Lovelace, agent ada-laptop
  ✅ No day is waiting to go up
  ✅ Pulse: on - the last one went 40 s ago (working).

Plugins
  ✅ gitlab X.Y.Z is set up

❌ 1 problem - the line marked above says what to run.
```

Every check runs, whatever the ones before it found: the point is the whole
picture, and a doctor that stopped at the first problem would hide the second
one until the first was fixed. Without `--fix` it looks and does not repair;
nothing is prompted for, and nothing is sent but the questions themselves - a
sign-in, a health check.

## Fixing what it found

`kasl doctor --fix` takes the checklist, does what the lines say wherever kasl
can do it, and takes the checklist again. It says each repair as it starts and
how it went, then prints the checklist as it stands afterwards:

```text
$ kasl doctor --fix

→ Starting the watcher
✅ The watcher is running
→ Writing the autostart entry again
✅ The watcher starts at login
→ Giving the database's free space back
✅ Gave back 3.0 MB: the database is 7.0 MB now
Fixed 3.

Version X.Y.Z · data in C:\Users\ada\AppData\Local\lacodda\kasl

Watcher
  ✅ Running since 09:41 (PID 5132)
  ✅ Starts at login, through the Task Scheduler
  ...
```

What it does by itself:

| Line | Repair |
| --- | --- |
| watcher **running** - not running, for any reason | starts it, as `kasl watch` does |
| watcher **autostart** - missing, or naming a kasl that is gone or another one | writes the entry again for this kasl, as `kasl autostart enable` does |
| database **pauses** - left open by a watcher that stopped mid-pause | closes each where its watcher was last seen in it |
| database **space** - free pages worth giving back | `VACUUM` |
| database **integrity** - damage only in indexes | `REINDEX`: an index is rebuilt from the rows of its table, which it does not touch |
| config **legacy** - keys an older kasl wrote | saves the config, which drops or renames them |
| kasl-server **queue** - days waiting to go up | sends them, as `kasl server flush` does, when the server takes the token |

What needs your answer is asked for on a terminal and skipped elsewhere - in a
script, a scheduled job, `--json` piped into a program:

| Line | Repair |
| --- | --- |
| Jira or SiServer **sign_in** - a refused password, or none stored | asks for the password and signs in |
| plugins **plugin** - a setting missing | asks for the plugin's settings, as `kasl plugin setup NAME` does |

What only someone else can do keeps its command and is not touched: a server
token (the server's administrator issues a new one), a clock that is off,
damage in a table's rows, broken references, a database a newer kasl wrote.

A watcher stopped by hand is started too: `--fix` is asked for to put kasl in
working order. The exit code is the one the checklist taken afterwards earns.

## What it checks

### Watcher

- **running** - a [watcher](/reference/watch/) is running, and since when.
  When none is, why: it has never run here, a person stopped it with
  `kasl watch --stop` (a warning - it was meant), it stopped after a crash, or
  it simply is not running - the session ended, it was killed. Each of those
  but the stop by hand is a problem: nothing is being recorded.
- **autostart** - something starts the watcher at login, and what it starts
  still exists. An entry outlives the program it names: a package manager's
  versioned directory removed by the next upgrade, a copy deleted by hand. The
  entry then starts nothing, silently - a problem. An entry that starts
  another copy of kasl than the one you ran is a warning. Either way the fix
  is `kasl autostart enable`, which writes the entry again for this kasl.
- **crashes** - the watcher's crashes in the last seven days, the last one in
  its own words: the line of its last words that says the most, and the
  rest of them under it. See [When the watcher crashes](/reference/watch/#when-the-watcher-crashes).
- **hotkey** - only when something is wrong with it: the
  [key that takes a pause](/reference/pause/#one-key-for-both) belongs to
  another program, or does not read. A warning.

### Database

- **file** - `kasl.db` opens. It is opened read-only: the doctor looks, and a
  database a newer kasl wrote must not be touched by an older one. A database
  that is gone while there are copies of it is a problem; `kasl restore latest`
  brings it back.
- **schema** - its schema version is the one this kasl writes. An older one is
  only information: kasl upgrades it the next time it opens it. A newer one is
  a problem - a newer kasl wrote it - and the fix is the update command.
- **integrity** - SQLite's own `PRAGMA integrity_check`. Damage is a problem.
  Damage only in indexes is rebuilt by `kasl doctor --fix`; elsewhere
  [`kasl restore latest`](/reference/restore/) puts the newest copy back and
  keeps the damaged file, out of which `sqlite3 kasl.db .recover` may still
  read what the copy has not got.
- **foreign_keys** - every row points at rows that exist
  (`PRAGMA foreign_key_check`); broken references are counted by table.
- **space** - how much of the file is free pages, left behind by what was
  deleted. From 1 MB and a fifth of the file it is information, with a
  `VACUUM` to give it back.
- **pauses** - only when there are some: pauses a watcher that stopped in the
  middle of one left open. They are information: every report already reads
  each as ending where its watcher was last seen in it, and the next watcher
  closes them when it starts.
- **pause_times** - only when there are some: open pauses whose start is not a
  time, by id. A warning: no report shows them and nothing can close them.
  `kasl pauses remove ID` takes one out.
- **copies** - how many [copies](/reference/backup/) of it there are, and how
  old the newest is. One is taken on every day kasl is used, so from a week it
  is a warning.
- **second_copies** - only when something is wrong with the
  [second folder](/reference/backup/#a-second-folder): it is not there, or the
  newest copy in it is a week old.

### Config

- **file** - `config.json` reads as written, checked against the same JSON
  Schema [`kasl config check`](/reference/config/) uses. Problems are listed
  under the line; keys an older kasl wrote are information, and the next save
  drops or renames them. No file at all is information too: kasl runs on its
  defaults.

### Jira and SiServer

- **sign_in** - the session or password stored on this machine still signs
  in. The cached session is tried first, then the stored password - so a
  session that lapsed is renewed on the way, as any command would. Jira is
  asked whose account it is (`GET myself`), SiServer for this year's rest
  dates; neither changes anything. A refused password, or nothing stored, is a
  problem: `kasl inbox sync` signs in to Jira again at a terminal, `kasl sum`
  to SiServer. A service that does not answer within 20 seconds is a warning -
  the cause is not on this machine.
- **reports** - the reports [waiting for
  SiServer](/reference/report/#when-siserver-cannot-be-reached). One on its way is
  a warning with the reason of the last try; one that waits for you is a problem
  with the command that sends it.

### kasl-server

Only when this machine is [connected](/reference/server/):

- **token** - the agent token is in the OS keyring, and the server accepts it.
- **reachable** - the server answers its health check, and its version.
- **clock** - this machine's clock against the server's, read off the health
  check's own answer (its `Date`), so it needs neither the token nor the pulse.
  Ten seconds off either way is a warning: every time kasl records is off by
  as much. More than a minute ahead is a problem: the server refuses a pulse
  stamped more than a minute in its future. Turn on the system's time sync.
- **queue** - no [day is waiting](/reference/server/#kasl-server-queue) to go
  up; the oldest one waiting, and why its last try failed, when one is.
- **pulse** - when the pulse is on, that it arrives: the line
  `kasl server status` prints about it.

### Plugins

- **plugin** - each installed [plugin](/reference/plugin/) can be used and is
  set up: one that cannot describe itself, or speaks another protocol, is a
  problem; one that still needs a setting is a warning, with
  `kasl plugin setup NAME` to give it.

## Exit code

`1` when any line is a problem, `0` otherwise - warnings do not count. A
script or a scheduled job can gate on it:

```bash
kasl doctor --plain || notify-send "kasl needs a look"
```

With `--plain` the checklist is one tab-separated line per check, under a
header: `STATE`, `SECTION`, `CHECK`, `MESSAGE`, `FIX`.

## JSON output

`kasl doctor --json` prints the checklist as one document (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "version": "X.Y.Z",
  "data_dir": "C:\\Users\\ada\\AppData\\Local\\lacodda\\kasl",
  "problems": 1,
  "warnings": 0,
  "checks": [
    {
      "section": "watcher",
      "check": "running",
      "state": "ok",
      "message": "Running since 08:55 (PID 4120)",
      "detail": null,
      "fix": null,
      "repair": null
    },
    {
      "section": "jira",
      "check": "sign_in",
      "state": "problem",
      "message": "Jira refused the stored password",
      "detail": null,
      "fix": "kasl inbox sync",
      "repair": "sign_in"
    }
  ],
  "repairs": []
}
```

- `section`: `watcher`, `database`, `config`, `jira`, `si`, `server` or
  `plugins`.
- `check`: what was checked, as a stable word: `running`, `autostart`,
  `crashes`, `file`, `schema`, `integrity`, `foreign_keys`, `space`, `pauses`,
  `pause_times`, `legacy`, `read`, `sign_in`, `token`, `reachable`, `database`, `clock`,
  `queue`, `pulse`, `plugin`.
- `state`: `ok`, `info`, `warning` or `problem`.
- `detail`: more than the line holds - a crash's last words, every problem in
  the config - or `null`.
- `fix`: the command to run, or what to change, or `null`.
- `repair`: what `--fix` does about the line, as a stable word -
  `start_watcher`, `enable_autostart`, `close_pauses`, `vacuum`, `reindex`,
  `save_config`, `sign_in`, `flush_queue`, `set_up_plugin` - or `null` when it
  is not kasl's to do.
- `repairs`: with `--fix`, what was done before the checks were taken again,
  one `{section, check, repair, outcome, message}` per repair, `outcome` being
  `fixed`, `skipped` (it asks for an answer and there is no terminal) or
  `failed`; `[]` without `--fix`. What the repairs print themselves goes to
  stderr, so stdout stays one document.

The document is printed whatever the checks found, and the exit code is `1`
when `problems` is above zero. The same document, without `--fix`, is the MCP
server's [`doctor` tool](/reference/mcp/): it only looks.

## Related commands

- [`watch`](/reference/watch/) - the watcher, its keeper and its crashes
- [`autostart`](/reference/autostart/) - start the watcher at login
- [`config`](/reference/config/) - `kasl config check` lists every problem in the config
- [`server`](/reference/server/) - the team server connection, its clock and its queue
- [`status`](/reference/status/) - one line for a prompt, `watch off` among it
