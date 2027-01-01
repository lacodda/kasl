---
title: "Commands"
sidebar:
  order: 6
---

kasl provides a comprehensive set of commands for work activity tracking, task management, and reporting.

## Command Overview

### Core Commands

- **[`demo`](/reference/demo/)** - Try kasl on eight invented weeks, kept apart from your own records: `kasl demo report`
- **[`setup`](/reference/setup/)** - Set up application configuration, module by module
- **[`config`](/reference/config/)** - Read and change one setting at a time, checked against the config's JSON Schema
- **[`watch`](/reference/watch/)** - Start activity monitoring
- **[`task`](/reference/task/)** - Manage tasks and work items
- **[`report`](/reference/report/)** - Generate and submit reports
- **[`week`](/reference/week/)** - The week at a glance: hours, the longest stretches without a break, the tasks
- **[`sum`](/reference/sum/)** - View monthly summaries
- **[`status`](/reference/status/)** - One line for a shell prompt or a status bar: today's work, the watcher, the inbox
- **[`doctor`](/reference/doctor/)** - Whether this machine's kasl is in working order - the watcher, the database, the config, the connections - and what to run where it is not
- **[`standup`](/reference/standup/)** - The day or the week as markdown, for a standup or a daily note
- **[`pause`](/reference/pause/)** - Leave the desk: a pause from this moment, with its reason
- **[`resume`](/reference/resume/)** - Come back from it
- **[`morning`](/reference/morning/)** - Start the day: how the last one was left, the tasks in progress, the inbox since
- **[`end`](/reference/end/)** - End the workday: what it came to, the tasks still open, the report
- **[`note`](/reference/note/)** - One line about the day, shown with it in the report and the standup
- **[`day`](/reference/day/)** - Put a recorded day right, or take a day off: a vacation, an illness, or just a day
- **[`calendar`](/reference/calendar/)** - The year's holidays and days off, read from a calendar file, and the norm they make

### Data Management

- **[`export`](/reference/export/)** - Export data to various formats
- **[`import`](/reference/import/)** - Bring in the history of Toggl Track or Clockify from a CSV export
- **[`pauses`](/reference/pauses/)** - View pauses and record ones the monitor missed
- **[`undo`](/reference/undo/)** - Put back what the last remove command took away: a task, a pause, a tag or a template
- **[`backup`](/reference/backup/)** - Keep a copy of the database now, and see the ones kasl keeps by itself
- **[`restore`](/reference/restore/)** - Put a copy of the database back, and keep what was there

### Incoming work

- **[`inbox`](/reference/inbox/)** - Issues assigned to you, polled in the background from Jira and from plugin sources

### Organization

- **[`tag`](/reference/tag/)** - Manage task tags and categorization
- **[`template`](/reference/template/)** - Create and use task templates

### System Integration

- **[`server`](/reference/server/)** - Connect to a team kasl-server, send your days to it, tell it whether you are working right now if you choose to, and read what it stores about you
- **[`autostart`](/reference/autostart/)** - Configure automatic startup
- **[`self-update`](/reference/self-update/)** - Update kasl to the newest release of its channel, stable or alpha
- **[`completions`](/reference/completions/)** - Print a shell completion script
- **[`plugin`](/reference/plugin/)** - List, set up and run plugins: programs named `kasl-plugin-*` that hear kasl's events and fill the inbox

### Coding assistants

- **[`mcp`](/reference/mcp/)** - Serve the day, the week, tasks and the inbox to a coding assistant over MCP, and take a task, a pause or the end of the day from it

## Quick Reference

### Daily Workflow

```bash
# Start monitoring (if not already running)
kasl watch

# Create today's tasks
kasl task add --name "Code review" --completeness 0
kasl task add --name "Team meeting" --completeness 0

# Update task progress
kasl task edit 1

# View today's report
kasl report

# Submit report (if configured)
kasl report --send
```

### Task Management

```bash
# Create tasks
kasl task add --name "Task name" --comment "Description" --completeness 0

# List tasks
kasl task list
kasl task list --all

# Edit tasks
kasl task edit 1
kasl task edit

# Remove tasks
kasl task remove 1 2 3
kasl task remove --today
```

### Pauses

```bash
# Off to lunch, and back
kasl pause lunch
kasl resume

# Away from the keyboard and working
kasl pause meeting

# Record an hour-long lunch the monitor missed
kasl pauses add --start 13:00 --minutes 60 --reason "lunch"

# Record a short absence that must survive the duration filter
kasl pauses add --start 16:20 --minutes 10 --keep

# Review the day
kasl pauses list
```

### Data Export

```bash
# Export today's data
kasl export --format csv

# Export all data
kasl export all --format json

# Export to specific file
kasl export --output my_report.csv
```

### Tag Management

```bash
# Create tags
kasl tag add "urgent" --color "red"
kasl tag add "backend" --color "blue"

# List tags
kasl tag list

# Assign tags to tasks
kasl task add --name "Fix bug" --tags "urgent,backend"

# Filter by tags
kasl task list --tag "urgent"
```

### Templates

```bash
# Create template
kasl template add --name "daily-standup"

# Use template
kasl task add --from-template
kasl task add --template "daily-standup"
```

## Command Categories

### Activity Monitoring
Commands for tracking work sessions and activity:
- `watch` - Core monitoring functionality
- `pauses` - View pauses and record ones the monitor missed

### Task Management
Commands for organizing and tracking work items:
- `task` - Complete task lifecycle management
- `tag` - Task categorization and organization
- `template` - Reusable task templates
- `undo` - A removed task, pause, tag or template, put back

### Reporting & Analytics
Commands for generating insights and reports:
- `report` - Daily work reports
- `week` - The week, day by day and in one sentence
- `sum` - Monthly summaries and statistics
- `status` - Where today stands, in one line for a prompt
- `standup` - What was done, as markdown
- `export` - Data export for external analysis

### System Management
Commands for application configuration and maintenance:
- `setup` - Initial setup and configuration
- `config` - One setting at a time: show, get, set, unset, check
- `server` - Connection to a team server, the queue of days owed to it, the live pulse, and its privacy manifest
- `autostart` - System integration
- `self-update` - Application updates
- `backup` - Copies of the database: one now, and the ones kasl keeps by itself
- `restore` - A copy put back in the database's place

## Output for scripts and logs

- **`--json`**, on every command that prints data (`report`, `week`, `sum`, `status`,
  `pauses list`, `task list`/`show`, `tag`, `template`, `inbox list`/`show`/`rules`,
  `server status`/`queue`/`pulse`/`manifest`, `autostart status`,
  `config show`/`get`/`check`, `undo`, `backup`, `restore`): one JSON
  document on stdout, everything else on stderr.
- **`--plain`**, on every command: the same output without colour, emoji or
  blank padding, and tables as tab-separated lines that are never cut to the
  terminal's width - for logs and `grep`.
- **`--anon`**, on the commands that show records and change nothing (`status`,
  `report`, `standup`, `task list`/`show`, `pauses list`, `inbox list`/`show`,
  `tag list`, `template list`): the same output with task names, issue keys and
  every other word of yours replaced by stand-ins, for a transcript to share.
- **`NO_COLOR`** is honoured everywhere kasl paints.

The conventions and the full list are in
[kasl in scripts and CI](/guides/scripting/#json-for-programs).

## Getting Help

### Omitting an identifier

Commands that act on one thing - an inbox issue, a pause, a tag, a task - take
its identifier as an argument. Leave the argument out on a terminal and kasl
lists what is there and lets you choose, showing summaries and durations rather
than bare keys and ids.

This is a convenience for interactive use only. With no terminal attached -
under the watch daemon, in CI, behind a pipe - the same command fails and names
the argument it wanted, so an unattended run reports the problem instead of
hanging on a prompt nobody can answer.

### Command Help

Get help for any command:
```bash
kasl --help
kasl <command> --help
```

### Examples

View command examples:
```bash
# Show all available commands
kasl --help

# Show specific command help
kasl task --help
kasl task add --help
kasl report --help
```

### Interactive Mode

Some commands support interactive mode:
```bash
# Interactive task creation
kasl task

# Interactive template selection
kasl task add --from-template

# Interactive task editing
kasl task edit
```

## Options you will meet everywhere

- `--help` on any command or subcommand prints its own help; `kasl --version`
  prints the version.
- `--date <YYYY-MM-DD|today>` selects the day for `export`, `pauses` and
  `standup`; `report` takes `--last` for yesterday.
- `-y`/`--yes` skips the confirmation on destructive commands, which is what
  makes them usable from a script.
- Commands that would otherwise prompt refuse with an explanatory error when
  there is no terminal, rather than waiting for an answer nobody can give.

Debug logging is a environment variable, not a flag:

```bash
KASL_DEBUG=1 kasl watch --foreground
RUST_LOG=kasl=debug kasl task find
```

## Related pages

- [Getting Started](/getting-started/) - installing kasl and the first run
- [Configuration](/concepts/configuration/) - every setting in one place
- [API Integrations](/concepts/api-integrations/) - Jira, report submission and the GitLab plugin
