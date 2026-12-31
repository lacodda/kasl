---
title: "Getting Started"
---

This guide will help you get up and running with kasl quickly.

## Installation

On Windows, with [Scoop](https://scoop.sh):

```powershell
scoop bucket add lacodda https://github.com/lacodda/scoop-bucket
scoop install kasl
```

On macOS and Linux, with [Homebrew](https://brew.sh):

```bash
brew install lacodda/tap/kasl
```

One line on Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/lacodda/kasl/main/tools/install.ps1 | iex
```

One line on macOS / Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/kasl/main/tools/install.sh | sh
```

Via npm:

```bash
npm i -g kasl-cli
```

Via cargo:

```bash
cargo install kasl-cli
```

Or download the archive for your platform from [Releases](https://github.com/lacodda/kasl/releases/latest) (Windows x86_64, Linux x86_64, macOS arm64), unpack and put `kasl` on your `PATH`.

:::caution[On Windows, use the PowerShell line]
`install.sh` installs the macOS and Linux builds only. Running it from Git Bash, MSYS2 or Cygwin stops with a pointer to `install.ps1` rather than installing anything.
:::

### Installer options

Both scripts read four environment variables:

| Variable | Effect |
| --- | --- |
| `KASL_VERSION` | Install this tag (`vX.Y.Z`) instead of the newest release |
| `KASL_INSTALL_DIR` | Where the binaries land; defaults to the directory of the `kasl` already on your `PATH`, and without one to `%LOCALAPPDATA%\Programs\kasl` on Windows and `~/.local/bin` elsewhere |
| `KASL_NO_ALIAS` | Set to `1` to skip the short `ka` alias |
| `KASL_NO_PATH` | Set to `1` for an install into a directory of its own, such as a scratch one a release is tried out in: the `PATH` is left alone, and so is everything that belongs to the `kasl` on it - its running watcher, its autostart entry, the copies beside it |

### Upgrading with the installer

Run the installer again to upgrade: it replaces the `kasl` already on your `PATH` in place rather than installing a second copy beside it, stops a running watcher for the swap and starts it again from the new binary. On Windows a `kasl.exe` that something else is running at that moment - `kasl mcp` under a coding assistant, a prompt calling `kasl status` - is moved aside rather than in the way, and the leftover goes with the next kasl command. On Windows it also points the autostart entry at the upgraded binary, and removes a second copy that an earlier installer left in `%LOCALAPPDATA%\Programs\kasl`. A copy it did not put there (cargo, npm, by hand) is only named, for you to remove.

### Installed with Scoop or Homebrew

Scoop and Homebrew keep their own record of the version they installed, so they are what updates kasl: `scoop update kasl`, `brew upgrade kasl`. `kasl self-update` in such an installation says so and changes nothing, and the notice of a newer release names the manager's command. Both put the GitLab plugin that ships with kasl beside it, and `ka` too.

### The `ka` alias

The installers, the npm package, Scoop and Homebrew also set up `ka` as a short second name, so `ka report` is the same as `kasl report`. It is a **link** to the same binary - a hard link on Windows, a symlink elsewhere - so both names always answer with the same code and neither can fall behind. It is skipped when something else in your `PATH` already answers to `ka`, and `self-update` re-points it after replacing the binary.

Installing through `cargo install` gives you `kasl` only: cargo installs binaries, and `ka` is a link the installers create. Make it yourself if you want it, beside the binary cargo installed.

### Build from Source

Requirements:
- Rust 1.95 or higher
- Git

```bash
git clone https://github.com/lacodda/kasl.git
cd kasl
cargo build --release
cargo install --path .
```

### Verify Installation

Check that kasl is installed correctly:
```bash
kasl --version
```

### Try it on a demo first

kasl has nothing to show until it has watched you work for a while.
[`kasl demo`](/reference/demo/) builds eight invented weeks - workdays, pauses,
tasks, an inbox - and runs any command on them, without touching your own
records:

```bash
kasl demo                # build it, and see what to try
kasl demo report         # today, as the daily report shows it
kasl demo sum            # the month, day by day
kasl demo inbox          # the issues waiting
```

### Bring your history along

Coming from Toggl Track or Clockify? Export the detailed report as CSV and
[`kasl import`](/reference/import/) it: its finished days become kasl's own,
so your first week has weeks to be compared with.

```bash
kasl import toggl-detailed.csv --dry-run   # see the days first
kasl import toggl-detailed.csv             # and bring them in
kasl sum --last                            # last month, day by day
```

## Initial Configuration

### Interactive Setup

Run the interactive configuration wizard:
```bash
kasl setup
```

This will guide you through setting up:
- Monitor settings (pause thresholds, activity detection)
- API integrations (Jira, SiServer)
- Server configuration for report submission

GitLab is not part of the wizard. It is a plugin that ships with kasl; set it up with `kasl plugin setup gitlab` (see [Working with the GitLab inbox](/guides/gitlab-inbox/)).

### Manual Configuration

Configuration files are stored in:
- **Windows**: `%LOCALAPPDATA%\lacodda\kasl\config.json`
- **macOS**: `~/Library/Application Support/lacodda/kasl/config.json`
- **Linux**: `~/.local/share/lacodda/kasl/config.json`

Example configuration:
```json title="config.json"
{
  "monitor": {
    "min_pause_duration": 20,
    "pause_threshold": 60,
    "poll_interval": 500,
    "activity_threshold": 30,
    "min_work_interval": 10
  },
  "si": {
    "login": "your.email@company.com",
    "auth_url": "https://auth.company.com",
    "api_url": "https://api.company.com"
  },
  "jira": {
    "login": "your.email@company.com",
    "api_url": "https://jira.company.com"
  }
}
```

## First Steps

### 1. Start Activity Monitoring

Begin tracking your work sessions:
```bash
# Start monitoring in the background
kasl watch

# Or run in foreground for debugging
kasl watch --foreground
```

### 2. Enable Autostart (Optional)

Configure kasl to start automatically on system boot:
```bash
kasl autostart enable
```

### 3. Create Your First Task

Add a task to track your work:
```bash
kasl task add --name "Set up kasl" --completeness 100
```

### 4. View Your Report

Check your work summary:
```bash
kasl report
```

## Daily Workflow

### Morning Routine

1. **Check yesterday's report** (if needed):
   ```bash
   kasl report --last
   ```

2. **Create today's tasks**:
   ```bash
   kasl task add --name "Code review" --completeness 0
   kasl task add --name "Team meeting" --completeness 0
   ```

3. **Start monitoring** (if not already running):
   ```bash
   kasl watch
   ```

### During the Day

1. **Update task progress**:
   ```bash
   kasl task edit 1  # Edit task by ID
   ```

2. **Add new tasks as needed**:
   ```bash
   kasl task add --name "Bug fix" --completeness 0
   ```

3. **View current status**:
   ```bash
   kasl task list  # Show today's tasks
   ```

### End of Day

1. **View today's report**:
   ```bash
   kasl report
   ```

2. **End the workday**: it says what the day came to, asks which open tasks are
   done, and offers to send the report where one is configured:
   ```bash
   kasl end
   ```

## Common Tasks

### Task Management

```bash
# Create a task
kasl task add --name "Task name" --comment "Description" --completeness 0

# List tasks
kasl task list

# Edit a task
kasl task edit 1

# Remove a task
kasl task remove 1

# Use templates
kasl task add --from-template
```

### Lunch, meetings, absences

The monitor only sees the keyboard and the mouse, so it cannot tell a meeting
from a lunch. Say which as you leave, or record it afterwards:

```bash
# A meeting is work; the pause ends when you are back at the keyboard
kasl pause meeting

# A 40-minute meeting that started at 15:00
kasl pauses add --start 15:00 --minutes 40 --reason "offsite meeting"

# See what was recorded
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

### Monthly Summary

```bash
# View monthly summary
kasl sum

# Submit monthly report
kasl report --month
```

## Troubleshooting

### Check if Monitoring is Running

```bash
kasl watch --stop  # Stop any running instances
kasl watch --foreground  # Start in foreground to see logs
```

### Debug Mode

Enable debug logging:
```bash
KASL_DEBUG=1 kasl watch --foreground
```

### Reset Configuration

If you need to start over:
```bash
kasl setup --delete
```

## Next Steps

- Read the [Features](/concepts/features/) guide to learn about advanced capabilities
- Explore [API Integrations](/concepts/api-integrations/) for external service connections
- Check the [Configuration](/concepts/configuration/) guide for detailed settings
- Review [Commands](/guides/command-overview/) for complete command reference

