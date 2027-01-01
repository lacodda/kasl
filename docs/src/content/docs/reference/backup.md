---
title: "backup"
description: Keep a copy of the database now, and list the copies kasl keeps by itself - one a day, and one before every change of the schema.
---

The days you worked are in one file, `kasl.db`, and nowhere else. kasl keeps
copies of it without being asked; `kasl backup` takes one now, and
[`kasl restore`](/reference/restore/) puts one back.

## Usage

```bash
kasl backup [--list] [--json]
```

- `--list`: Show the copies there are, the newest first, and take none.
- `--json`: Print the answer as one JSON document - see [JSON output](#json-output).

```text
$ kasl backup
✅ Copied the database: 37 days to 2026-12-31, 95 tasks (240 KB).
  C:\Users\ada\AppData\Local\lacodda\kasl\copies\kasl-20270101T120905Z.v28.db
```

## The copies kasl takes by itself

- **One a day.** The watcher takes it within ten minutes of the day's start, or
  of its own. Where no watcher runs, the first command of the day does, after
  its answer and without a word. `kasl status` never does: a prompt would wait
  for it.
- **One before the schema changes.** A newer kasl may bring the database to a
  newer schema the first time it opens it, and an older kasl cannot read it
  then. The copy is made first; when it cannot be made - a full disk - the
  schema stays as it is and the command says why.
- **One before a restore**, of the database it replaces.

They lie in the `copies` folder beside the database:

- **Windows**: `%LOCALAPPDATA%\lacodda\kasl\copies`
- **macOS**: `~/Library/Application Support/lacodda/kasl/copies`
- **Linux**: `~/.local/share/lacodda/kasl/copies`

Each is a whole SQLite database, readable by any program that reads one, and
it is read through before it gets its name. The name says the moment in UTC
and the version of the schema in it.

Only the database is copied. The settings are in `config.json` beside it, and
passwords and tokens in the OS keyring, which no copy of a file should carry.

## How long a copy is kept

| Age | What is kept |
| --- | --- |
| today and yesterday | every copy |
| up to a week | the last one of each day |
| up to five weeks | the last one of each week |
| up to half a year | the last one of each month |
| before a new schema, before a restore | each for 60 days |

What was deleted from kasl - a task, a day's note - is therefore in the copies
for up to half a year more. To be rid of it sooner, delete the copies: they are
plain files, and nothing else refers to them.

## A second folder

A copy beside the database is no help when the disk dies. Name a folder on
another disk, or one a cloud client syncs, and every copy goes there as well:

```bash
kasl config set backup.folder "D:\Backups\kasl"
```

```text
$ kasl backup
✅ Copied the database: 37 days to 2026-12-31, 95 tasks (240 KB).
  C:\Users\ada\AppData\Local\lacodda\kasl\copies\kasl-20270101T120905Z.v28.db
  D:\Backups\kasl\kasl-20270101T120905Z.v28.db
```

The folder has to exist; kasl does not make it, because a disk that is not
plugged in would then get a folder of that name somewhere else. When it is away
the copy beside the database is taken all the same, and the watcher tries the
second folder again every ten minutes. [`kasl doctor`](/reference/doctor/) says
when the newest copy there is a week old.

The copies are not encrypted: they hold everything kasl records, task names
included. A folder that leaves this machine should be one you would put the
database in.

## The list

```text
$ kasl backup --list
+------------------+------------------+------+------------+-------+--------+------------------+
| COPY             | TAKEN            | DAYS | LAST DAY   | TASKS | SIZE   | NOTE             |
+------------------+------------------+------+------------+-------+--------+------------------+
| 20270101T121512Z | 2027-01-01 12:15 |   37 | 2026-12-31 |    95 | 240 KB | before a restore |
| 20270101T120905Z | 2027-01-01 12:09 |   37 | 2026-12-31 |    95 | 240 KB |                  |
| 20261231T080410Z | 2026-12-31 08:04 |   36 | 2026-12-30 |    92 | 236 KB |                  |
+------------------+------------------+------+------------+-------+--------+------------------+
ℹ️ `kasl restore COPY` puts one back, `kasl restore latest` the newest that has no note; the database as it is now is kept with them.
```

`NOTE` is empty for the day's copies and for those taken by hand. Otherwise it
says what the copy was made before: `before schema 29`, `before a restore`. A
file marked `damaged, as it was` is a database a restore replaced that could not
be read whole: its bytes as they were, for whoever wants to salvage something.

## JSON output

`kasl backup --json` prints the copy it took (conventions:
[kasl in scripts and CI](/guides/scripting/#json-for-programs)):

```json
{
  "taken": {
    "name": "20270101T120905Z",
    "path": "/home/ada/.local/share/lacodda/kasl/copies/kasl-20270101T120905Z.v28.db",
    "taken_at": "2027-01-01T12:09:05",
    "reason": "kept",
    "schema": 28,
    "size_bytes": 245760,
    "days": 37,
    "last_day": "2026-12-31",
    "tasks": 95
  },
  "second": { "folder": "/mnt/backup/kasl", "error": null },
  "removed": ["kasl-20261223T080202Z.v28.db"]
}
```

- `name` is what `kasl restore` takes for it.
- `reason` is `kept` for the day's copy and for one taken by hand,
  `before_upgrade`, `before_restore` or `damaged`.
- `days`, `last_day` and `tasks` are `null` for a file that does not read.
- `second` is `null` when no second folder is named; its `error` says why the
  copy did not get there.
- `removed` lists the files that had their time.

`kasl backup --list --json` prints the folders and every copy, the newest
first, each in the shape of `taken`:

```json
{
  "folder": "/home/ada/.local/share/lacodda/kasl/copies",
  "second_folder": null,
  "copies": []
}
```

## Related commands

- [`restore`](/reference/restore/) - Put a copy back
- [`doctor`](/reference/doctor/) - How old the newest copy is, and whether the database is whole
- [`undo`](/reference/undo/) - Put back what one remove command took away
- [`export`](/reference/export/) - The records as CSV, JSON or Excel, for reading elsewhere
