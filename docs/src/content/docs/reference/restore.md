---
title: "restore"
description: Put a copy of the database back - the newest, one by its moment, or any file - and keep what was there.
---

The `restore` command puts a [copy of the database](/reference/backup/) in the
database's place.

## Usage

```bash
kasl restore [COPY] [--check] [--yes] [--json]
```

- `COPY`: `latest`, the copy's name in the list or the beginning of it, or the
  path of a file. Without it the copies are listed and nothing changes.
- `--check`: Say whether the copy is whole and what it holds, and change nothing.
- `-y`, `--yes`: Put it back without asking.
- `--json`: Print the answer as one JSON document - see [JSON output](#json-output).

```text
$ kasl restore latest
Put back the copy of 2026-12-31 08:04 (36 days to 2026-12-30, 92 tasks) in place of the database, which holds 37 days to 2026-12-31, 95 tasks? yes
✅ The database is the copy of 2026-12-31 08:04 now: 36 days to 2026-12-30, 92 tasks.
ℹ️ What was there before is kept: `kasl restore 20270101T121512Z` takes this back.
```

## What it does

1. Reads the copy through. One that is damaged, is not a kasl database, or was
   written by a newer kasl is refused, and nothing changes.
2. Stops the watcher, if one runs: it has the database open.
3. Keeps the database as it is among the copies, for 60 days. One that is too
   damaged to be read is kept byte for byte.
4. Puts the copy in its place and starts the watcher again.

`latest` is the newest copy that was kept on its own account - the day's, or
one taken with `kasl backup`. It is never what a restore set aside, so running
it twice does not go back and forth. A copy that is only in the
[second folder](/reference/backup/#a-second-folder) is found by its name too.

Days recorded after the copy was taken are not in it. They are in the file that
was set aside: `kasl restore` with its name brings them back, in place of
whatever was recorded since.

A copy made by an older kasl is brought to the current schema the first time it
is opened, as any database is.

## On another machine

Any kasl database can be named by its path, so a copy is also the way to a new
computer:

```bash
kasl restore /mnt/backup/kasl/kasl-20270101T120905Z.v28.db
```

Settings do not travel with it: copy `config.json` too, or run `kasl setup`.
Passwords and tokens are asked for again, because they are in the old
machine's keyring.

## When the database does not open

`kasl restore` does not open the database it replaces, so it works on the day
nothing else does. [`kasl doctor`](/reference/doctor/) names the damage and this
command with it.

On Windows a file another program has open cannot be replaced. kasl says so,
and the database stays as it was: close the program - a database viewer, an
assistant that runs `kasl mcp` at that moment - and run it again.

## JSON output

```json
{
  "copy": {
    "name": "20261231T080410Z",
    "path": "/home/ada/.local/share/lacodda/kasl/copies/kasl-20261231T080410Z.v28.db",
    "taken_at": "2026-12-31T08:04:10",
    "reason": "kept",
    "schema": 28,
    "size_bytes": 241664,
    "days": 36,
    "last_day": "2026-12-30",
    "tasks": 92
  },
  "restored": true,
  "kept": {
    "name": "20270101T121512Z",
    "path": "/home/ada/.local/share/lacodda/kasl/copies/kasl-20270101T121512Z.v28.before-restore.db",
    "taken_at": "2027-01-01T12:15:12",
    "reason": "before_restore",
    "schema": 28,
    "size_bytes": 245760,
    "days": 37,
    "last_day": "2026-12-31",
    "tasks": 95
  }
}
```

- `restored` is `false` for `--check`, which changes nothing.
- `kept` is the database as it was; `null` when there was none, and for
  `--check`.

`kasl restore --json` with no copy named prints the list
[`kasl backup --list --json`](/reference/backup/#json-output) prints.

## Examples

```bash
# What there is to put back
kasl restore

# Is last night's copy whole, and what is in it
kasl restore latest --check

# In a script
kasl restore latest --yes --json
```

## Related commands

- [`backup`](/reference/backup/) - Take a copy now, and how long each is kept
- [`doctor`](/reference/doctor/) - Whether the database is whole
- [`undo`](/reference/undo/) - Put back what one remove command took away
- [`watch`](/reference/watch/) - The watcher a restore stops and starts
