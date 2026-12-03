---
title: "doctor"
description: Whether this machine's kasl is in working order - the watcher, the database, the config, the connections and the plugins - and what to run where it is not.
---

The `doctor` command looks at everything kasl needs on this machine at once,
and names the command to run for every line that needs one.

A time tracker fails quietly. A watcher that died at lunch, a Jira password
that expired over the weekend, a clock that drifted a minute ahead of the team
server - each shows only in the evening's report, as hours that are not there.
`kasl doctor` is the one place to ask.

## Usage

```bash
kasl doctor [--json]
```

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
  ✅ Schema version 22, the one this kasl writes
  ✅ Passes SQLite's integrity check
  ✅ Every row points at rows that exist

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
one until the first was fixed. It looks and does not repair; nothing is
prompted for, and nothing is sent but the questions themselves - a sign-in, a
health check.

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

### Database

- **file** - `kasl.db` opens. It is opened read-only: the doctor looks, and a
  database a newer kasl wrote must not be touched by an older one.
- **schema** - its schema version is the one this kasl writes. An older one is
  only information: kasl upgrades it the next time it opens it. A newer one is
  a problem - a newer kasl wrote it - and the fix is the update command.
- **integrity** - SQLite's own `PRAGMA integrity_check`. Damage is a problem;
  copy the file aside first, then restore a backup or salvage what reads with
  `sqlite3 kasl.db .recover`.
- **foreign_keys** - every row points at rows that exist
  (`PRAGMA foreign_key_check`); broken references are counted by table.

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
      "fix": null
    },
    {
      "section": "jira",
      "check": "sign_in",
      "state": "problem",
      "message": "Jira refused the stored password",
      "detail": null,
      "fix": "kasl inbox sync"
    }
  ]
}
```

- `section`: `watcher`, `database`, `config`, `jira`, `si`, `server` or
  `plugins`.
- `check`: what was checked, as a stable word: `running`, `autostart`,
  `crashes`, `file`, `schema`, `integrity`, `foreign_keys`, `legacy`, `read`,
  `sign_in`, `token`, `reachable`, `database`, `clock`, `queue`, `pulse`,
  `plugin`.
- `state`: `ok`, `info`, `warning` or `problem`.
- `detail`: more than the line holds - a crash's last words, every problem in
  the config - or `null`.
- `fix`: the command to run, or what to change, or `null`.

The document is printed whatever the checks found, and the exit code is `1`
when `problems` is above zero. The same document is the MCP server's
[`doctor` tool](/reference/mcp/).

## Related commands

- [`watch`](/reference/watch/) - the watcher, its keeper and its crashes
- [`autostart`](/reference/autostart/) - start the watcher at login
- [`config`](/reference/config/) - `kasl config check` lists every problem in the config
- [`server`](/reference/server/) - the team server connection, its clock and its queue
- [`status`](/reference/status/) - one line for a prompt, `watch off` among it
