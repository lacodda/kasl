---
title: "Database"
---

kasl uses SQLite as its local database for storing work sessions, tasks, and configuration data.

## Overview

The database provides:
- **Local Storage**: All data stored locally for privacy
- **Migration System**: Schema changes are applied automatically, in order, on every startup
- **Cross-Platform**: Works on all supported platforms

## Database Location

Database files are stored in platform-specific locations:

- **Windows**: `%LOCALAPPDATA%\lacodda\kasl\kasl.db`
- **macOS**: `~/Library/Application Support/lacodda/kasl/kasl.db`
- **Linux**: `~/.local/share/lacodda/kasl/kasl.db`

On every open, kasl runs `PRAGMA foreign_keys = ON` and applies any pending migrations.

## Schema Overview

### Tables

#### `workdays`
Stores daily work session information:
```sql
CREATE TABLE workdays (
    id INTEGER PRIMARY KEY,
    date DATE NOT NULL UNIQUE,
    start TIMESTAMP NOT NULL,
    end TIMESTAMP,
    notes TEXT,
    import_id INTEGER REFERENCES imports(id)
);
```

`import_id` names the [import](#imports) a day came from; it is `NULL` for a day kasl recorded itself.

#### `pauses`
Stores break periods during work sessions:
```sql
CREATE TABLE pauses (
    id INTEGER NOT NULL PRIMARY KEY,
    start TIMESTAMP NOT NULL,
    end TIMESTAMP,
    duration INTEGER,
    protected INTEGER NOT NULL DEFAULT 0,
    reason TEXT,
    seen TIMESTAMP,
    work INTEGER NOT NULL DEFAULT 0,
    held INTEGER NOT NULL DEFAULT 0,
    source TEXT
);
```

`end` is empty while a pause goes on. `seen` is when the watcher last noted it was still in that pause - once a minute while it lasts - so a pause a stopped watcher left open ends there; see [ADR 0021](https://github.com/lacodda/kasl/blob/main/docs/adr/0021-an-open-pause-ends-now-or-where-it-was-last-seen.md). `protected` marks a pause stated by hand: taken with [`kasl pause`](/reference/pause/), or entered with `kasl pauses add --keep`. Protected pauses are exempt from both cleanup filters applied to detected pauses - the minimum-duration threshold and merging with an adjacent pause - and minutes one shares with a detected pause are read as its own; the rows stay as they were recorded. An open row with `protected` set is the pause `kasl pause` took and nobody has ended; `held` says it was taken with `--hold`. `reason` is why, in a person's words. `work` marks time away that counts as work, decided when the row was written. `source` is the program that recorded it with `--from`, or `screen-lock` on a detected pause during which the screen was locked. See [ADR 0025](https://github.com/lacodda/kasl/blob/main/docs/adr/0025-a-pause-taken-by-hand.md). See [`pauses`](/reference/pauses/) for the filtering and productivity rules.

#### `tasks`
Stores task information and metadata:
```sql
CREATE TABLE tasks (
    id INTEGER NOT NULL PRIMARY KEY,
    task_id INTEGER NOT NULL ON CONFLICT REPLACE DEFAULT 0,
    timestamp TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    name TEXT NOT NULL,
    comment TEXT,
    completeness INTEGER NOT NULL ON CONFLICT REPLACE DEFAULT 100,
    excluded_from_search BOOLEAN NOT NULL ON CONFLICT REPLACE DEFAULT FALSE,
    issue_key TEXT,
    estimate_minutes INTEGER,
    spent_minutes INTEGER
);
```

- `task_id` groups a task with its own history across days - it points at the id of the first task in the chain, so `task find` can offer yesterday's unfinished work and see today's progress as the same item. A task that continues nothing is its own chain (`task_id = id`); the column default of 0 is never left on a row. It is not an external reference.
- `issue_key` is the inbox issue the task was taken from, set by `kasl inbox take`; the issue's row in `inbox` says which source it came from. The `UPDATE` behind `kasl task edit` does not list this column, so renaming a task cannot detach it from its issue.
- `estimate_minutes` is how long the whole task should take, and `spent_minutes` how long it took on the day of this row, as somebody [said](/reference/task/#plan-and-fact); both are empty when nobody did. A new row of a chain takes the estimate of the row before it.
- A removed task leaves this table: `kasl task remove` moves the row to [`trash`](#trash), where `kasl undo` finds it. There is no "deleted" mark to filter on.

#### `tags`
Stores task categorization tags:
```sql
CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    color TEXT,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

#### `task_tags`
Links tasks to tags (many-to-many relationship). `task_id` is the task's chain - `tasks.task_id`, not one day's row - so a tag stays on a task continued into another day; a trigger takes a chain's links away when its last row is removed:
```sql
CREATE TABLE task_tags (
    task_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    PRIMARY KEY (task_id, tag_id),
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);
```

#### `task_templates`
Stores reusable task templates:
```sql
CREATE TABLE task_templates (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    task_name TEXT NOT NULL,
    comment TEXT,
    completeness INTEGER DEFAULT 100,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

#### `inbox`
Stores the issues assigned to you, synced by the background watcher from Jira and from the [plugins](/guides/writing-a-plugin/) that are inbox sources. See [`inbox`](/reference/inbox/) for the command that reads and manages this table:
```sql
CREATE TABLE inbox (
    issue_key TEXT PRIMARY KEY NOT NULL,
    issue_id TEXT NOT NULL,
    summary TEXT NOT NULL,
    priority TEXT,
    priority_rank INTEGER NOT NULL DEFAULT 999,
    url TEXT NOT NULL,
    first_seen TIMESTAMP NOT NULL,
    last_seen TIMESTAMP NOT NULL,
    notified INTEGER NOT NULL DEFAULT 0,
    pinned INTEGER NOT NULL DEFAULT 0,
    dismissed INTEGER NOT NULL DEFAULT 0,
    raw_updated TEXT,
    status_id TEXT,
    sort_value REAL,
    gone_at TIMESTAMP,
    last_change TEXT,
    changed_at TIMESTAMP,
    taken_at TIMESTAMP,
    snoozed_until TIMESTAMP,
    woke_at TIMESTAMP,
    left_reason TEXT CHECK (left_reason IN ('resolved', 'moved')),
    resolution TEXT,
    issue_type TEXT,
    project TEXT,
    ruled_by TEXT,
    source TEXT NOT NULL DEFAULT 'jira'
);
```

- `source` is where the issue came from: `jira` for kasl's own Jira source, or the name of the plugin that listed it (`gitlab` for `kasl-plugin-gitlab`). A key belongs to one source: a poll only reconciles its own rows, and a key another source already holds is refused rather than taken over.
- `status_id` references `inbox_statuses.id` and resolves to a display name via join. A plugin's statuses are kept under its own name, `gitlab:Opened`, so two sources' words never meet.
- `sort_value` is the numeric value of a configured Jira custom field (e.g. Scoring), used to rank issues.
- `gone_at` is stamped when an issue stops appearing in its source's poll (closed or reassigned); it clears if the issue reappears. Rows with `gone_at` set are hidden from the default list and only shown with `kasl inbox --all`.
- `last_change` / `changed_at` record the most recent visible change (status, priority, or score) so the list can badge it.
- `taken_at` is stamped by `kasl inbox take`. Unlike `dismissed`, it keeps the row in the list: a taken issue is still part of the picture, it is just already in hand.
- `pinned` and `dismissed` are set by `kasl inbox pin` / `kasl inbox dismiss`, or by an [inbox rule](/reference/inbox/#rules); `ruled_by` names the rule behind them and is cleared when a hand pins, unpins, dismisses or brings the issue back.
- `issue_type` and `project` are what inbox rules and the `--type` / `--project` filters read, in the source's own words. `project` is Jira's project key; rows from before migration 18 start with the prefix of their key, and `issue_type` stays empty until the next poll fills it.
- `snoozed_until` is when a snoozed issue is due back; `woke_at` marks the moment it came back, so the return is announced once.
- `left_reason` says why a taken issue left the inbox, once Jira has answered: `resolved`, with the resolution's name in `resolution`, or `moved` (unresolved - reassigned, out of reach, deleted). NULL means not asked yet, which is how a question that failed gets asked again on the next poll. Both clear when the issue reappears.

#### `inbox_statuses`
Local catalog of workflow statuses, populated from issue sync so `inbox.status_id` can resolve to a name:
```sql
CREATE TABLE inbox_statuses (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL
);
```

#### `inbox_priorities`
Every priority name the inbox has seen, with its rank - the vocabulary `--priority High+` and an inbox rule's `"priority": "High+"` are read against:
```sql
CREATE TABLE inbox_priorities (
    name TEXT PRIMARY KEY,
    rank INTEGER NOT NULL
);
```

Written on every poll and never pruned: a name learnt once stays known, so a rule does not fall asleep because the last High issue was lowered.

#### `server_outbox`
Days owed to kasl-server - a date, never a payload, so a day corrected while the network was down is the version that arrives:
```sql
CREATE TABLE server_outbox (
    id INTEGER PRIMARY KEY,
    date DATE NOT NULL UNIQUE,
    queued_at TIMESTAMP NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_attempt_at TIMESTAMP,
    last_error TEXT,
    asked INTEGER NOT NULL DEFAULT 0
);
```

- `asked` is 1 for a day somebody sent or named to `kasl server backfill`, and 0 for one that only changed here. A day from before the connection goes by itself only when it was asked for.

#### `server_days`
What kasl-server last said of each day sent to it, which is how a day [goes by itself](/reference/server/#kasl-server-days) once and not twice:
```sql
CREATE TABLE server_days (
    date DATE PRIMARY KEY,
    server TEXT NOT NULL,
    content TEXT NOT NULL,
    answered_at TIMESTAMP NOT NULL,
    refused TEXT
);
```

- `content` is a fingerprint of the day as it was sent, and not the day. A day whose fingerprint is another now has changed since, and goes again.
- `refused` is the server's reason for not taking it, `NULL` when it did.
- Disconnecting clears the table, and so does connecting to another server.

#### `trash`
What the remove commands took away, kept for 30 days so [`kasl undo`](/reference/undo/) can put it back:
```sql
CREATE TABLE trash (
    id INTEGER PRIMARY KEY,
    operation INTEGER NOT NULL,
    removed_at TIMESTAMP NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('task', 'pause', 'tag', 'template')),
    source TEXT NOT NULL,
    row TEXT NOT NULL
);
```

- `operation` groups the rows one command removed; `kasl undo` puts back the highest one, whole.
- `kind` is what the command removed; `source` is the table a row came from - the kind's own, or `task_tags` for the tag links that went with it.
- `row` is the removed row as a JSON object keyed by column name. It is restored into the columns the table has at that moment, so a removal survives a migration.
- `removed_at` is UTC. Rows older than 30 days are deleted when the next removal is written.

See [ADR 0013](https://github.com/lacodda/kasl/blob/main/docs/adr/0013-removed-rows-go-to-a-trash.md) for why a removed row moves here instead of being marked in place.

#### `imports`
Each run of [`kasl import`](/reference/import/) that wrote days - the history of Toggl Track or Clockify:
```sql
CREATE TABLE imports (
    id INTEGER PRIMARY KEY,
    source TEXT NOT NULL,
    file TEXT NOT NULL,
    imported_at TIMESTAMP NOT NULL
);
```

- `source` is the tracker: `toggl` or `clockify`.
- `file` is the name of the file read, without its folder.
- The days themselves are ordinary rows of `workdays`, `pauses` and `tasks`; each imported workday names its import in `workdays.import_id`, so a day is always either recorded by kasl or imported, never a mix.

See [ADR 0018](https://github.com/lacodda/kasl/blob/main/docs/adr/0018-imported-days-are-days-of-their-own.md) for why imported days live in the same tables, and how their pauses are made.

#### `server_pulse`
The watcher's last [pulse](/reference/server/#kasl-server-pulse) and how it went, so `kasl server status` - a different process - can report on it:
```sql
CREATE TABLE server_pulse (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    attempted_at TIMESTAMP NOT NULL,
    next_at TIMESTAMP NOT NULL,
    sent_at TIMESTAMP,
    state TEXT,
    stale_after_seconds INTEGER,
    clock_skew_seconds INTEGER,
    error TEXT
);
```

- One row, never a log. The server keeps only the latest pulse, and a local minute-by-minute record of when someone was at their desk would be the history the pulse was designed not to leave.
- Times here are UTC: the only question asked of them is "how long ago".
- `next_at` is when the watcher means to try again. A watcher that has stopped leaves it behind, which is how `status` tells "quiet because nothing changed" from "quiet because nobody is sending".

#### `report_deliveries`
Which report channels took a day, written by `kasl report --send`:
```sql
CREATE TABLE report_deliveries (
    date DATE NOT NULL,
    channel TEXT NOT NULL,
    sent_at TIMESTAMP,
    PRIMARY KEY (date, channel)
);
```

- `channel` is `si` for SiServer, `plugin:NAME` for a plugin, or `unknown` for a day recorded before this table existed: nothing is known about those, so nobody is asked whether they were sent.
- The watcher reads it for the [toast about an unsent report](/reference/watch/#the-days-own-toasts). What was sent is not kept - the day itself is.

#### `report_outbox`
Reports SiServer [could not be reached for](/reference/report/#when-siserver-cannot-be-reached):
```sql
CREATE TABLE report_outbox (
    kind TEXT NOT NULL,
    date DATE NOT NULL,
    queued_at TIMESTAMP NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 1,
    last_error TEXT NOT NULL,
    held INTEGER NOT NULL DEFAULT 0,
    sent_at TIMESTAMP,
    PRIMARY KEY (kind, date)
);
```

- `kind` is `day` or `month`, a month filed under its first day. The report itself is not here: it is put together when it goes.
- `held` is 1 for one that waits for a person rather than for the network.
- `sent_at` is set when a report went by itself, for the toast that says so. One sent by hand leaves no row.

#### `nudges`
Which of the [day's own toasts](/reference/watch/#the-days-own-toasts) were already shown, so a restarted watcher does not repeat them:
```sql
CREATE TABLE nudges (
    kind TEXT NOT NULL,
    about TEXT NOT NULL,
    shown_at TIMESTAMP NOT NULL,
    PRIMARY KEY (kind, about)
);
```

- `kind` is what the toast is about, `day-open`, `report` or `week` among them; `about` is the day, or the week's Monday. The suggestion to take a break is not here: it is about the stretch going on now, and the watcher counts that itself.

#### `calendar_days`
The holidays, short days and worked weekends of an imported [calendar](/reference/calendar/):
```sql
CREATE TABLE calendar_days (
    date TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    note TEXT
);
```

- `kind` is `holiday`, `short_day` or `working_weekend`; `note` is the holiday's name. An import replaces the rows of the years it covers.

#### `days_off`
The days taken off with [`kasl day off`](/reference/day/):
```sql
CREATE TABLE days_off (
    date TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    note TEXT
);
```

- `kind` is `vacation`, `sick` or `day_off`; or `work` for a day taken back while a team server is connected, which has to be told so.

#### `day_notes`
The [note](/reference/note/) of each day that has one:
```sql
CREATE TABLE day_notes (
    date TEXT PRIMARY KEY,
    note TEXT NOT NULL
);
```

#### `day_bounds`
Where a [day ends](/concepts/configuration/#where-a-day-ends), by the date it holds from:
```sql
CREATE TABLE day_bounds (
    date TEXT NOT NULL,
    begins TEXT NOT NULL,
    only_this INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (date, only_this)
);
```

- `begins` is the time of day that `date` begins at, and every later date until another row says otherwise; with `only_this` set, that date alone, pushed on because the evening before it was still being worked. With no rows a day runs from midnight to midnight, as every day recorded before the boundary was there is read.

#### `held_toasts`
What the inbox had to say in the [quiet hours](/concepts/configuration/#quiet-hours), one row per issue until they end:
```sql
CREATE TABLE held_toasts (
    issue_key TEXT NOT NULL PRIMARY KEY,
    kind TEXT NOT NULL,
    detail TEXT,
    held_at TIMESTAMP NOT NULL
);
```

- `kind` is `new`, `changed`, `gone`, `resolved`, `urgent` or `snoozed`; `detail` is the change in words, or the name of the rule that called the issue urgent. Later news replaces earlier, except that a change after it leaves a new or an urgent issue as what it was.
- The rows are read and deleted together when the hours end; the issue is read again then, so the toast says what is true by that time.

#### `migrations`
Tracks database schema version:
```sql
CREATE TABLE migrations (
    id INTEGER PRIMARY KEY,
    version INTEGER NOT NULL UNIQUE,
    name TEXT NOT NULL,
    applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

## Data Types

### Timestamps
- **Format**: ISO 8601 (`YYYY-MM-DD HH:MM:SS`)
- **Timezone**: Local system time
- **Storage**: SQLite `TIMESTAMP` affinity (stored as text)

### Dates
- **Format**: ISO 8601 (`YYYY-MM-DD`)

### Durations
- **Unit**: Seconds
- **Storage**: INTEGER for efficient calculations

### Booleans
- **Storage**: INTEGER (0 = false, 1 = true)
- **SQLite standard**: No native boolean type

## Migration System

Migrations run automatically whenever kasl opens the database - there is no separate command to trigger them:

```bash
kasl watch  # opening the database applies any pending migrations
```

Schema history, in order:

1. `create_tables_and_indices` - base `tasks`, `pauses`, `workdays` tables and their indices
2. `add_task_templates` - `task_templates`
3. `add_tags_system` - `tags`, `task_tags`
4. `add_soft_delete` - `deleted_at` column and index on `tasks` (never used; dropped by migration 21)
5. `add_workday_notes` - `notes` column on `workdays`
6. `add_breaks_table` - manual breaks table (later folded away, see migration 11)
7. `add_jira_inbox_table` - `jira_inbox`
8. `jira_inbox_status_id_and_sort_value` - `jira_statuses`, `status_id`/`sort_value` on `jira_inbox`
9. `clear_jira_inbox_legacy_status_text` - clears the legacy `status` text column
10. `drop_jira_inbox_legacy_status_column` - drops it
11. `fold_breaks_into_protected_pauses` - adds `protected`/`reason` to `pauses`, migrates rows out of `breaks` as protected pauses, drops `breaks`
12. `jira_inbox_gone_and_change_tracking` - adds `gone_at`, `last_change`, `changed_at` to `jira_inbox`
13. `link_taken_issues_to_their_tasks` - adds `jira_key` and its index to `tasks`, and `taken_at` to `jira_inbox`
14. `add_server_outbox` - `server_outbox`
15. `snooze_inbox_issues` - adds `snoozed_until` and `woke_at` to `jira_inbox`
16. `add_server_pulse` - `server_pulse`
17. `close_the_loop_with_jira` - adds `left_reason` and `resolution` to `jira_inbox`, and gives every task left on `task_id = 0` a chain of its own
18. `inbox_rules` - adds `issue_type`, `project` (filled from the key's prefix) and `ruled_by` to `jira_inbox`, and `jira_priorities`, started from the priorities the rows carry
19. `the_inbox_belongs_to_no_one_source` - renames `jira_inbox`, `jira_statuses` and `jira_priorities` to `inbox`, `inbox_statuses` and `inbox_priorities`, adds `source` (every existing row is Jira's), renames `tasks.jira_key` to `issue_key`, and makes the indexes again under names without `jira`
20. `tags_belong_to_the_task` - rebuilds `task_tags` so a link names the task's chain (`tasks.task_id`) instead of one day's row, and adds the trigger that takes a chain's tags away with its last row
21. `the_trash` - `trash` and its index, and drops `tasks.deleted_at` with its index
22. `imported_days` - `imports`, and `import_id` on `workdays`
23. `pauses_seen` - adds `seen` to `pauses`
24. `the_days_toasts` - `report_deliveries` (every day recorded so far marked `unknown`), `nudges` and `held_toasts`
25. `moments_in_one_form` - brings the times of `pauses` and `workdays` that the first releases wrote in RFC 3339 with an offset to `YYYY-MM-DD HH:MM:SS`, the time the wall clock showed
26. `pauses_by_hand` - adds `work`, `held` and `source` to `pauses`, and an index of the open ones
27. `calendar` - `calendar_days` and `days_off`
28. `day_notes`
29. `server_days` - `server_days`, and `asked` on `server_outbox`
30. `report_outbox`
31. `day_bounds`
32. `task_times` - `estimate_minutes` and `spent_minutes` on `tasks`

Each migration runs inside a transaction; a failure rolls back that migration.

### Inspecting migrations

Debug builds only expose a `migrations` subcommand for inspection:

```bash
kasl migrations status   # current version, pending or up to date
kasl migrations history  # applied migrations with timestamps
```

This command does not exist in release builds - it is compiled out (`#[cfg(debug_assertions)]`). Do not point end users at it; on a release install, use direct SQL against the `migrations` table instead if you need to check the version:

```bash
sqlite3 kasl.db "SELECT * FROM migrations ORDER BY version;"
```

## Data Management

### Copies

kasl keeps copies of the database by itself, in `copies` beside it: one a day, and one before every change of the schema. See [`backup`](/reference/backup/) for how long each is kept and how to have them in a second folder, and [ADR 0032](https://github.com/lacodda/kasl/blob/main/docs/adr/0032-copies-of-the-database.md) for why it is done this way.

```bash
# Take one now
kasl backup

# See them, and put one back
kasl restore
kasl restore latest
```

`kasl.db` itself can be copied while nothing writes it, but not safely while a watcher does; `kasl backup` makes a whole copy either way. A JSON export from `kasl export all` is for reading outside kasl, not for loading back: [`kasl import`](/reference/import/) reads the exports of other trackers.

### Cleanup

Remove old data:
```bash
# Remove specific tasks
kasl task remove 1 2 3

# Remove all today's tasks
kasl task remove --today

# Put the last removal back (kept for 30 days)
kasl undo

# Delete old pauses (manual SQL)
sqlite3 kasl.db "DELETE FROM pauses WHERE start < date('now', '-30 days');"
```

## Indexes

```sql
-- Workdays table
CREATE INDEX idx_workdays_date ON workdays(date);

-- Tasks table
CREATE INDEX idx_tasks_timestamp ON tasks(timestamp);
CREATE INDEX idx_tasks_task_id ON tasks(task_id);
CREATE INDEX idx_tasks_issue_key ON tasks(issue_key);

-- Pauses table
CREATE INDEX idx_pauses_start ON pauses(start);

-- Trash table
CREATE INDEX idx_trash_operation ON trash(operation);

-- Inbox table
CREATE INDEX idx_inbox_active ON inbox(dismissed, pinned DESC, priority_rank ASC, last_seen DESC);
CREATE INDEX idx_inbox_sort ON inbox(dismissed, pinned DESC, sort_value DESC, priority_rank ASC);
CREATE INDEX idx_inbox_snoozed ON inbox(snoozed_until);
CREATE INDEX idx_inbox_source ON inbox(source);
```

## Troubleshooting

### Common Issues

**Problem**: Database locked
```bash
# Check for running processes
ps aux | grep kasl

# Stop all kasl processes
kasl watch --stop

# Check file permissions
ls -la ~/.local/share/lacodda/kasl/kasl.db
```

**Problem**: Corrupted database
```bash
# Check database integrity
sqlite3 kasl.db "PRAGMA integrity_check;"

# Recover if possible
sqlite3 kasl.db ".recover" | sqlite3 kasl_recovered.db

# Put the newest copy back; the damaged file is kept
kasl restore latest
```

### Debug Database

```bash
# Show SQL queries
RUST_LOG=kasl=debug kasl report

# Direct database access
sqlite3 ~/.local/share/lacodda/kasl/kasl.db

# Common queries
SELECT * FROM workdays ORDER BY date DESC LIMIT 5;
SELECT * FROM tasks WHERE date(timestamp) = date('now');
SELECT COUNT(*) FROM pauses WHERE date(start) = date('now');
```

## Advanced Usage

### Direct SQL Access

Access database directly:
```bash
sqlite3 ~/.local/share/lacodda/kasl/kasl.db
```

Common queries:
```sql
-- Today's work session
SELECT * FROM workdays WHERE date = date('now');

-- Today's tasks
SELECT * FROM tasks WHERE date(timestamp) = date('now');

-- Today's pauses
SELECT * FROM pauses WHERE date(start) = date('now');

-- Task completion statistics
SELECT 
    COUNT(*) as total_tasks,
    SUM(CASE WHEN completeness = 100 THEN 1 ELSE 0 END) as completed,
    AVG(completeness) as avg_completion
FROM tasks 
WHERE date(timestamp) = date('now');
```

### Data Export

Export specific data:
```bash
# Export workdays
sqlite3 kasl.db "SELECT * FROM workdays;" > workdays.csv

# Export tasks with tags
sqlite3 kasl.db "
SELECT t.name, t.completeness, GROUP_CONCAT(tag.name) as tags
FROM tasks t
LEFT JOIN task_tags tt ON t.id = tt.task_id
LEFT JOIN tags tag ON tt.tag_id = tag.id
GROUP BY t.id
ORDER BY t.timestamp DESC;
" > tasks_with_tags.csv
```

### Custom Queries

Create custom reports:
```sql
-- Weekly summary
SELECT 
    date,
    COUNT(*) as tasks,
    AVG(completeness) as avg_completion
FROM tasks 
WHERE date(timestamp) >= date('now', '-7 days')
GROUP BY date
ORDER BY date;

-- Tag usage statistics
SELECT 
    tag.name,
    COUNT(*) as usage_count
FROM tags tag
JOIN task_tags tt ON tag.id = tt.tag_id
GROUP BY tag.id
ORDER BY usage_count DESC;
```

## Related pages

- [`pauses`](/reference/pauses/) - protected pauses and the `--keep`/`--reason` flags behind the `pauses` columns
- [`task`](/reference/task/) - task commands, including `remove`
- [`inbox`](/reference/inbox/) - the inbox commands backed by `inbox`, `inbox_statuses` and `inbox_priorities`
- [`export`](/reference/export/) - export formats and data types, including `export all`
- [Configuration](/concepts/configuration/) - config keys referenced by pauses, reports, and Jira sync
