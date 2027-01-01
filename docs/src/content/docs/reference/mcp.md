---
title: "mcp"
---

The `mcp` command serves kasl's records to a coding assistant over the [Model Context Protocol](https://modelcontextprotocol.io): the day, the week, the month, pauses, tasks, the inbox and the connection to the team server, as tools the assistant calls when it needs them. Some of the tools write: say "add a task", "I am off to lunch" or "close the day", and it is done. Nothing an assistant does through it removes anything, sends a report, or closes an issue - the command line does that.

It is not meant to be typed. An assistant starts it, talks JSON-RPC to it on stdin and stdout, and stops it when the session ends. Typed by hand in a terminal, it says on stderr what it is for and waits for a client; Ctrl+C ends it.

## Usage

```bash
kasl mcp [--read-only]
```

- `--read-only`: Offer only the tools that read. The ones that write are left out, so an assistant does not see them.

## Connecting

In Claude Code:

```bash
claude mcp add -s user kasl -- kasl mcp
```

`-s user` makes the server available in every session on this machine, not only in the directory the command was run in. In Git Bash put `MSYS_NO_PATHCONV=1` in front of it: otherwise the shell rewrites the bare `--` into a Windows path and the server is registered under the name of a directory.

Other clients take the same thing: the program `kasl` with the argument `mcp`.

To connect it for reading only, end the line with the option:

```bash
claude mcp add -s user kasl -- kasl mcp --read-only
```

The installer does not connect it for you, on purpose - see the next section.

## What the assistant sees

Everything a tool returns goes into the assistant's conversation, and from there to whoever runs its model. For kasl that is your working hours and pauses, your task names and comments, the summaries of the Jira issues assigned to you, and the address of your team's server with the names of the person and the agent its token belongs to. If those are your employer's as much as yours, connecting kasl to an assistant is a decision to make with that in mind - which is why it is a command you run rather than something the installer does.

What does not go through it: credentials. The agent token and the passwords stay in the OS keyring, and `server_status` says only whether the token is there. Nor does anything you have not already seen - every tool answers with what a `--json` command prints on your own terminal.

## Tools

| Tool | What it answers | The same document as |
| --- | --- | --- |
| `day` | One day: when the workday began and ended, the intervals between pauses, work time, productivity, the day's tasks, the inbox counts, and the tracker it was imported from, if it was | `kasl report --json` |
| `morning` | Where to start: how the last day worked was left and what it still needs, the tasks in progress, what the inbox did since, the week so far | `kasl morning --json` |
| `pauses` | A day's pauses, each with its length, its reason if one was given, whether it was recorded by hand and whether it counts as work, and their total | `kasl pauses list --json` |
| `week` | Monday to Sunday: each day's work time and productivity, days off, holidays and company rest days, the norm, the longest stretch without a break, the total and the average, and how many tasks there were | `kasl week --json` |
| `month` | A month, the same way | `kasl sum --json` |
| `tasks` | Tasks of a day, every task, the unfinished ones, by tag or by id | `kasl task list --json`, `kasl task show --json` |
| `inbox` | The Jira issues assigned to you, cut and ordered as asked | `kasl inbox list --json` |
| `issue` | One issue in full and, with `why`, where its place in the list comes from | `kasl inbox show --json` |
| `server_status` | Whether this machine's connection to the team server works | `kasl server status --json` |
| `server_queue` | The days still owed to the team server | `kasl server queue --json` |
| `doctor` | Whether this machine's kasl is in working order - the watcher, the database, the config, the connections, the plugins - and what to run where it is not | `kasl doctor --json` |

### Tools that write

Each does what its command does, by the same rules, and answers with the record as it stands afterwards - the document of the reading tool - with one field more: `done`, a line saying what was done.

| Tool | What it does | The same as | Answers with |
| --- | --- | --- | --- |
| `add_task` | Writes a task down today, or goes on with one of an earlier day | `kasl task add` | `tasks` |
| `update_task` | Changes a task's progress, name, comment or tags | `kasl task edit` | `tasks` |
| `start_pause` | Starts a pause now, with its reason | `kasl pause` | `pauses` |
| `end_pause` | Ends the pause that is on | `kasl resume` | `pauses` |
| `add_pause` | Records an absence that is over and nobody recorded | `kasl pauses add --keep` | `pauses` |
| `note_day` | Writes the day's note, or takes it away | `kasl note` | `day` |
| `take_issue` | Makes a task of an inbox issue | `kasl inbox take` | `tasks` |
| `end_day` | Ends the workday | `kasl end --no-ask` | `day` |

Your client asks you before it runs one, unless you told it not to: every tool says whether it writes (`readOnlyHint`), and whether it can replace what was there (`destructiveHint`).

They ask for what the command line would assume. `add_task` has to be told how far the task is, because a plan written down at 100% is a mistake nobody notices; and a task of a name today has already is refused with its id, so a call made twice does not add it twice.

What goes further than this machine goes as it does from the command line. `end_day` tells your [plugins](/reference/plugin/) and, where one is connected, the [team server](/reference/server/); it never sends the report, and says so. `take_issue` starts the issue in its tracker only where [`inbox.start_on_take`](/reference/inbox/#take---start-working-on-an-issue) says so.

To take something back: a pause is removed by [`kasl pauses remove`](/reference/pauses/), a task by [`kasl task remove`](/reference/task/), and a day ended too early is ended again later: its end moves.

### Arguments

| Tool | Arguments |
| --- | --- |
| `day` | `date` - `YYYY-MM-DD`; today when left out |
| `morning` | None |
| `pauses` | `date`, and `min_minutes` - the shortest pause listed; the configured minimum when left out |
| `week` | `date` - any day of the week; this week when left out |
| `month` | `month` - `YYYY-MM`; this month when left out |
| `tasks` | At most one of `date`, `all`, `incomplete`, `tag` and `ids`; today's tasks when none is given |
| `inbox` | The flags of [`inbox list`](/reference/inbox/), under the same names: `limit`, `all`, `snoozed`, `dismissed`, `since`, `new`, `changed`, `min_score`, `priority`, `status`, `type`, `project`, `sort`, `preset`. `status`, `type` and `project` take a list |
| `issue` | `key`, as `KA-12`; `why` |
| `add_task` | `completeness`, 0-100, and either `name` or `continues` - the id of an earlier day's task; `comment`, `tags`, `estimate_minutes`, `spent_minutes` |
| `update_task` | `id`, and what changes: `completeness`, `name`, `comment`, `tags`, `estimate_minutes`, `spent_minutes`. An empty `comment`, an empty list of `tags` or a time of 0 takes it away |
| `start_pause` | `reason`, `work` - count it as work, `hold` - last until `end_pause` even while you type; all optional |
| `end_pause` | None |
| `add_pause` | `minutes`; `start` as `HH:MM`, or it ended just now; `date`, `reason`, `work` |
| `note_day` | `text`, empty to take the note away; `date` |
| `take_issue` | `key`, as `KA-12` |
| `end_day` | `date` - for a day that was forgotten; today when left out |

Arguments are read strictly. One a tool does not take, or a value of the wrong kind, is refused with its name rather than ignored: a misspelt `dat` dropped on the floor would answer about today while the assistant believed it had asked about Monday. Two task selectors at once are refused for the same reason - one of them would have to lose without a word.

### Documents

Each tool answers with the JSON document its command prints, under the same conventions (see [kasl in scripts and CI](/guides/scripting/#json-for-programs)): an object at the top, every key present, moments in local time as `YYYY-MM-DDTHH:MM:SS`, durations in whole seconds in fields ending in `_seconds`, percentages from 0 to 100. The document arrives twice in each answer - as text, and as structured content for a client that reads it.

The week's document is in [`week`](/reference/week/#json-output), the month's in [`sum`](/reference/sum/#json-output), the day's in [`report`](/reference/report/#json-output).

A day reads the same in all three: the `work_seconds` a week or a month gives a day is the `work_seconds` its `day` gives it - the intervals between long pauses, short ones left out.

### What stays on the machine

`inbox` and `issue` read the table the watcher keeps in sync and never ask Jira, so they answer at once, as fresh as the last sync. Four of the reading tools reach a server: `server_status` asks the team server, `doctor` asks Jira, SiServer and the team server whether they still take what is stored, and `week` and `month` ask the company calendar for rest days when the reporting API is configured. Of the writing ones, `take_issue` and `end_day` can, as said above. Each tool says which it is (`openWorldHint` in its annotations).

### After an upgrade

A server runs for as long as the assistant's session does, and kasl may be upgraded meanwhile. From then on every call is answered by the kasl that is installed: the running server starts it for the one call and passes its answer on, so the database is always read by the version that wrote it. The list of tools is the one the session began with; a new tool shows up when the session is started again.

## Errors

A tool that fails answers with its reason, marked `isError`, so the assistant reads what went wrong and can act on it:

```
Issue 'KA-99' not found in inbox.
```

Asking by name for something that is not there - an issue, tasks by id - is such a failure, as it is on the command line. Only a malformed request is a JSON-RPC error. Either way the server keeps going: one failed call does not end a session, a line that is not JSON is answered with a parse error, and a client that hangs up ends the session quietly.

Anything the server writes on stdout is a protocol message, so nothing else goes there: what kasl would otherwise print - the migrations of a first run, a warning - goes to stderr. If a client reports the server as broken, stderr is where the reason is.

## Related commands

- [`report`](/reference/report/) - The day the `day` tool returns
- [`week`](/reference/week/) - The week the `week` tool returns
- [`sum`](/reference/sum/) - The month the `month` tool returns
- [`task`](/reference/task/) - Tasks, and the commands `add_task` and `update_task` stand for
- [`pause`](/reference/pause/) - A pause taken in the moment, and what ends it
- [`end`](/reference/end/) - Ending the day, and the report it offers to send
- [`inbox`](/reference/inbox/) - The inbox's filters, which `inbox` takes by the same names
- [`server`](/reference/server/) - The team server connection behind `server_status` and `server_queue`
- [`doctor`](/reference/doctor/) - The checklist behind the `doctor` tool
