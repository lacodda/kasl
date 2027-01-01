---
title: "task"
---

The `task` command creates, lists, shows, edits and removes tasks, and can pull candidates from Jira and from plugins such as the GitLab plugin.

## Usage

```bash
kasl task [COMMAND]
```

Running `kasl task` without a subcommand creates a task interactively.

## Commands

### `add` - Add a task

```bash
kasl task add [OPTIONS]
```

- `-n, --name <NAME>`: Task name. Required for non-interactive creation.
- `--comment <COMMENT>`: Task comment or description.
- `-c, --completeness <COMPLETENESS>`: Completion percentage (0-100).
- `--tags <TAGS>`: Comma-separated tags to assign. Tags are created automatically if they do not exist yet.
- `--continues <ID>`: Go on with a task of an earlier day. Its name, comment, tags, estimate and issue come along, the other options win over them, and the earlier day keeps the progress it had. On a terminal you are asked how far it is now; elsewhere `--completeness` is required. A task written today is refused: it is edited, not continued.
- `--estimate <TIME>`: How long the whole task should take. See [Plan and fact](#plan-and-fact).
- `--spent <TIME>`: How long it took today.
- `-t, --template <TEMPLATE>`: Create from a named template.
- `-l, --from-template`: Pick a template interactively.

Without `--name` (or a full set of non-interactive options), `kasl task add` prompts interactively. Outside an interactive terminal it errors instead of hanging: "task name is required; pass --name outside an interactive terminal" - so it's safe to call from scripts as long as `--name` is provided.

#### `--template` and the flag overrides

`--template NAME` fills the task from a saved template, but any of `--name`, `--comment`, `--completeness` or `--tags` given alongside it wins over the template's value for that field - the template supplies defaults, not fixed values. Fields you don't override, and don't have a flag for, fall back to the template outside a terminal; in a terminal they are offered as prompts seeded with the template's value. `--tags` is independent of the template either way: templates carry no tags, so tagging a templated task always goes through `--tags`.

### `list` - List tasks

```bash
kasl task list [OPTIONS]
```

- `-a, --all`: List tasks from every date, not just today.
- `--tag <TAG>`: Only tasks carrying this tag. A tag belongs to the task, not to one day's row: a task carried into a new day - by `task find`, or marked done today - keeps its tags, and `--tag` lists every day of it.
- `--json`: Print the tasks as one JSON document - see [JSON output](#json-output). An empty list is `{"tasks": []}`, exit code 0.
- `--anon`: Print stand-ins for the words that are yours - names, comments, tags, issue keys - for a transcript to share; see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).

### `show` - Show tasks by id

```bash
kasl task show [ID]... [--json]
```

- `ID...`: One or more task ids to show. Omit them on a terminal to pick from today's tasks.
- `--json`: Print them as one JSON document - see [JSON output](#json-output).
- `--anon`: Print stand-ins for the words that are yours - names, comments, tags, issue keys - for a transcript to share; see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript). Needs the ids: the picker shows names as they are.

Of several ids, the ones that exist are shown. When none of them does, the command fails with exit code 1, so a script can tell a missing task from one it got.

### `edit` - Edit a task by id, or several interactively

```bash
kasl task edit [ID] [OPTIONS]
```

- `[ID]`: Task id to edit; omit to pick several interactively.
- `-n, --name <NAME>`: A new name.
- `--comment <COMMENT>`: A new comment; an empty one (`--comment ""`) takes it away.
- `-c, --completeness <COMPLETENESS>`: How far it is now (0-100).
- `--tags <TAGS>`: Comma-separated tags in place of the ones it has; an empty list takes them away.
- `--estimate <TIME>`: How long the whole task should take; `0` takes it away.
- `--spent <TIME>`: How long it took on the day it was written, all told; `0` takes it away.

With any of the options the edit is done as said, with nothing asked, so it works from a script; what is not named stays as it is. Without them each field is asked about in turn, with its present value as the answer: name, comment and completeness, never the tags or the times.

An id there is no task for is an error, exit code 1.

An edit that takes a task [taken from the inbox](/reference/inbox/#take---start-working-on-an-issue) to 100% asks what to do with its issue in Jira - leave it (the default), close it, or comment on it. See [Closing the loop](/reference/inbox/#closing-the-loop).

### `remove` - Remove tasks by id, or all of today's

```bash
kasl task remove [OPTIONS] [ID]...
```

- `[ID]...`: Task ids to remove.
- `--today`: Remove every task recorded for today.
- `-y, --yes`: Remove without asking for confirmation.

A removed task is kept for 30 days: [`kasl undo`](/reference/undo/) puts back what the last remove command took away, tags included.

### `find` - Find incomplete tasks and import from git, Jira and plugins

```bash
kasl task find
```

- Shows a spinner while gathering incomplete local tasks, Jira issues resolved on the day, and what plugins find in the day - for the GitLab plugin, the commits you pushed (first line of the commit message, short SHA beside it).
- With [`git.repositories`](/concepts/configuration/#git) set, offers your commits of the day from the repositories on this machine, pushed or not: `● subject (repository hash)`.
- Presents a single consolidated MultiSelect (incomplete tasks first, then a separator, then the candidates from Jira, git and plugins). A plugin's candidates show as `● name (ref)`, and the summary line names each source, for example `Found: 2 incomplete, 1 jira, 4 commits, 3 gitlab`.
- Filters out tasks already logged today, near-duplicate names, and names from `task_discovery.ignore_names`.
- After import selection, optionally add items to the persistent ignore list.
- Selected incomplete tasks prompt for an updated completeness percentage before insert.
- An unfinished task whose Jira issue was resolved is marked `resolved in Jira`, ticked in advance, and proposed at 100%: the lasting form of the offer a sync makes once. See [Closing the loop](/reference/inbox/#closing-the-loop).
- Carrying any other task taken from Jira to 100% asks what to do with its issue, as `task edit` does.

## Plan and fact

The watcher sees hours and not what they were for. Say how long a task should
take and how long it took, and [`report`](/reference/report/#where-the-day-went)
shows what the day went on:

```console
$ kasl task add --name "Calibrate the dish" -c 0 --estimate 4h
$ kasl task edit 12 -c 60 --spent 2h30m
+---+----+---------+--------------------+------+------+--------+
| # | ID | TASK ID | NAME               | DONE | PLAN | SPENT  |
+---+----+---------+--------------------+------+------+--------+
| 1 | 12 | 12      | Calibrate the dish | 60%  | 4h   | 2h 30m |
+---+----+---------+--------------------+------+------+--------+
```

- **The estimate is of the whole task.** It goes along when the task is carried
  into another day, whether by `--continues`, `task find` or the inbox, and can
  be said anew there.
- **The time spent is of one day.** `--spent` is what that day took all told:
  said again it replaces what was said, and a task carried on starts its new day
  with none. Its days are added up in the report.
- **A time is written** `2h`, `45m`, `1h30m`, `1.5h` or `1:30`. A number alone is
  refused, since 90 may be either, and so is `1d`, which is as long as your day
  is.

Nobody has to remember the second half: [`kasl end`](/reference/end/) asks how
long the day's estimated tasks took. What you do not say stays unsaid. kasl does
not share the hours out among the tasks by a guess.

Neither time is sent to the [team server](/reference/server/) or to SiServer. A
[plugin](/reference/plugin/) that is handed the day gets its tasks as `--json`
prints them, these two included.

## Examples

```bash
# Create a new task
kasl task add --name "New Task" --comment "This is a test task" --completeness 50

# Create task with tags
kasl task add --name "Fix bug" --tags "urgent,backend" --completeness 0

# Display today's tasks
kasl task list

# Display all tasks
kasl task list --all

# Display tasks with specific tag
kasl task list --tag "urgent"

# Find and import incomplete tasks, and ones from Jira, git and plugins
kasl task find

# Show specific tasks
kasl task show 1

# Edit a specific task, field by field
kasl task edit 1

# Say what changes, with nothing asked
kasl task edit 1 --completeness 80 --comment "Two files left"

# Go on today with a task of an earlier day
kasl task add --continues 1 --completeness 90

# Say how long it should take, and how long it took today
kasl task add --name "Draw the chart" --completeness 0 --estimate 3h
kasl task edit 4 --completeness 50 --spent 1h45m

# Edit several tasks interactively
kasl task edit

# Create task from template, picked interactively
kasl task add --from-template

# Use a named template, non-interactively
kasl task add --template "daily-standup"

# Use a template but override its name and add tags
kasl task add --template "daily-standup" --name "Standup - sprint planning" --tags "meeting"

# Remove specific tasks
kasl task remove 1 2 3

# Remove specific tasks without confirmation
kasl task remove 1 2 3 -y

# Remove all today's tasks without confirmation
kasl task remove --today -y
```

## Sample Output

Running `kasl task list` after adding one task:

```
+---+----+---------+---------------+------+
| # | ID | TASK ID | NAME          | DONE |
+---+----+---------+---------------+------+
| 1 | 1  | 1       | Review PR 318 | 100% |
+---+----+---------+---------------+------+
```

The `TASK ID`, `COMMENT`, `PLAN`, `SPENT` and `TAGS` columns only appear when at least one listed task actually has that data - an all-local, comment-less, tag-less list renders as just `#`, `ID`, `NAME`, `DONE`.

With `--plain` the same rows are tab-separated under a header row, and no
name is cut to the terminal's width:

```console
$ kasl task list --plain
#	ID	TASK ID	NAME	COMMENT	DONE	TAGS
1	1	1	PROJ-412 Fix session timeout on the settings page	stale cookie jar	100%	backend
2	2	2	Review PR #318: pause merging		100%	
3	3	3	PROJ-419 Draft migration for protected pauses	backfill pending	60%	backend, db
```

## JSON output

`kasl task list --json` and `kasl task show --json` print the tasks as one
document (conventions: [kasl in scripts and CI](/guides/scripting/#json-for-programs)).
Every listing of tasks - the day in [`report --json`](/reference/report/#json-output),
a tag's tasks in [`tag show --json`](/reference/tag/#json-output) - uses the same
shape for a task:

```json
{
  "tasks": [
    {
      "id": 3,
      "chain_id": 3,
      "created_at": "2026-08-08T10:05:41",
      "name": "PROJ-419 Draft migration for protected pauses",
      "comment": "backfill pending",
      "completeness": 60,
      "tags": ["backend", "db"],
      "issue_key": null,
      "estimate_seconds": 14400,
      "spent_seconds": null
    }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `id` | The task's own id - the table's `ID`. |
| `chain_id` | The first task of the chain this one continues across days - the table's `TASK ID`; a task that starts a chain carries its own id. |
| `created_at` | When the row was written, local time. |
| `completeness` | 0-100; a task with none recorded counts as done, as the table shows it. |
| `tags` | Tag names. |
| `issue_key` | The inbox issue the task was [taken](/reference/inbox/#take---start-working-on-an-issue) from, whichever source listed it; `null` for a task of your own. |
| `estimate_seconds` | How long the whole task should take, as somebody said; `null` when nobody did. |
| `spent_seconds` | How long it took on this row's day, as somebody said; `null` when nobody did. |

## Related commands

- [`tag`](/reference/tag/) - Manage tags for task categorization
- [`template`](/reference/template/) - Create and use task templates
- [`report`](/reference/report/) - View tasks in work reports
- [`export`](/reference/export/) - Export task data for analysis
