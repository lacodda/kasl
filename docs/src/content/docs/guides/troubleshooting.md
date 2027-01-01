---
title: "Troubleshooting"
sidebar:
  order: 7
---

Common problems and how to check what is actually happening, rather than guessing.

## Ask the doctor first

```bash
kasl doctor
kasl doctor --fix
```

[`kasl doctor`](/reference/doctor/) looks at everything at once - whether a
watcher is running and why not, whether something starts it at login and
that program still exists, its last crash in its own words, the database's
integrity and free space, the config, whether Jira and SiServer still take the
stored password, and the team server's token and clock - and names the command
to run for every line that needs one. `kasl doctor --fix` then does what it
can by itself: starts the watcher, writes the autostart entry again, gives the
database's free space back, rebuilds damaged indexes, sends the days waiting
for the server, and asks for a new password on a terminal. Most of what
follows is what to do once it has pointed at something it cannot fix.

## Enable debug logging first

kasl has no log file. Diagnostic output goes through `tracing` to stderr, and is silent unless `RUST_LOG` or `KASL_DEBUG` is set:

```bash
RUST_LOG=kasl=debug kasl watch --foreground
```

`RUST_LOG=kasl=trace` gives more detail; `KASL_DEBUG=1` is a shorthand equivalent to `RUST_LOG=kasl=debug` for kasl's own messages. Reproduce the problem with one of these set before doing anything else below - most of the following sections just point you back here.

## Where kasl keeps its files

Everything lives under one data directory:

| Platform | Path |
| --- | --- |
| Windows | `%LOCALAPPDATA%\lacodda\kasl` |
| macOS | `~/Library/Application Support/lacodda/kasl` |
| Linux | `~/.local/share/lacodda/kasl` |

Inside it: `kasl.db` (SQLite database), `config.json` (settings and API credentials), `kasl-watch.json` (when the watcher started and stopped, and its crashes), and session cookie files (`.jira_session_id`, `.si_session_id`) written after a successful login. The GitLab plugin authenticates with a personal access token on every request, so it has no session file.

## Activity monitoring

### The watcher keeps stopping

The background watcher is started again by its keeper when it crashes, and
each crash is written down with the watcher's last words in `kasl-watch.json`
in the data directory. `kasl doctor` shows the last one. After five crashes
in ten minutes the keeper stops trying - the cause is usually the same each
time, a config that does not read or a database that does not open - and
every command says the watcher stopped after a crash until `kasl watch`
starts it again. See [When the watcher crashes](/reference/watch/#when-the-watcher-crashes).

### `kasl watch` does not detect a workday

1. Run it in the foreground to see activity as it happens:
   ```bash
   RUST_LOG=kasl=debug kasl watch --foreground
   ```
2. Check for an already-running daemon before starting another:
   ```bash
   # Linux/macOS
   ps aux | grep kasl
   # Windows
   tasklist | findstr kasl
   ```
   Stop it cleanly with `kasl watch --stop` before restarting.
3. If the workday starts too late or too early, adjust `activity_threshold` (seconds of continuous activity required to start a workday) via `kasl setup`. See [Configuration](/concepts/configuration/).

### Pauses are not detected, or are detected too eagerly

`pause_threshold` (seconds of inactivity before a pause starts) and `min_pause_duration` (minutes before a pause is kept) control this - reconfigure with `kasl setup`. Time the machine was asleep is a pause as well. What kasl cannot tell is why nobody was typing - a meeting in another room reads as a break - and it saw nothing at all while the machine was off; what is missing is recorded by hand with [`kasl pauses add`](/reference/pauses/).

## Database issues

### "database is locked"

Only one process should hold the database at a time. Stop any running daemon first:

```bash
kasl watch --stop
```

Then check that nothing else is writing to `kasl.db` (a second `watch` instance, a report running concurrently). If the file itself looks suspect:

```bash
sqlite3 "<data dir>/kasl.db" "PRAGMA integrity_check;"
```

## Configuration issues

### `config.json` missing or invalid

```bash
kasl setup            # recreate interactively
kasl setup --delete   # wipe it and start over
```

`config.json` is plain JSON; a `jq . config.json` or `python -m json.tool config.json` will point at a syntax error if the file was hand-edited.

### Credentials keep getting asked for again

Jira and SiServer passwords are stored in the OS keyring (Credential Manager / Keychain / Secret Service), not in `config.json`. On Linux, a background `kasl watch` daemon needs a running Secret Service provider (e.g. `gnome-keyring` or `kwallet`) to read the stored password without a terminal to prompt at; on a headless box without one, credential lookups fail silently and Jira/SiServer features are skipped. The GitLab plugin's token is in the keyring too (`plugin.gitlab.token`), so the same applies to it. Only the reporting server's `auth_token` is stored directly in `config.json` - keep that file's permissions private.

## API integration issues

### The report did not go: SiServer did not answer

Nothing needs doing once the network is back: the report [waits and goes by itself](/reference/report/#when-siserver-cannot-be-reached) while the watcher runs. `kasl doctor` names the ones that wait, and why.

### Jira or SiServer authentication fails repeatedly

Delete the stale session file and let the next request log in again:

```bash
rm "<data dir>/.jira_session_id"
rm "<data dir>/.si_session_id"
```

If that does not help, re-run `kasl setup` to re-enter credentials - they may have expired or changed on the server side.

### GitLab requests fail

GitLab is handled by the `kasl-plugin-gitlab` plugin, which uses a personal access token, not a session. The token is the plugin's: it is kept in the OS keyring as `plugin.gitlab.token`, not in `config.json`. `kasl plugin list` shows whether the plugin is installed and ready; `kasl plugin setup gitlab` replaces the token and the `url`. The `url` must be the instance root (for example `https://gitlab.com`, no `/api/v4` suffix). A 401 means GitLab refused the token; a 403 means the token lacks a scope - `api` is needed to start, close and comment, `read_api` only reads. See [Working with the GitLab inbox](/guides/gitlab-inbox/).

### Report submission is refused with a productivity warning

`kasl report --send` refuses to submit when the day's productivity is below `min_productivity_threshold` (the monthly `kasl report --month` has no such check) (see [Configuration](/concepts/configuration/)). This is intentional - it is the safeguard the removed `kasl breaks` command used to defeat. Record any genuine absence the monitor missed with [`kasl pauses add`](/reference/pauses/) before retrying; that is the only supported way to raise the number.

## Platform-specific issues

### Windows: autostart does not run at login

`kasl autostart enable` tries Task Scheduler first, then falls back to a `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` registry entry if that fails. Check both:

```cmd
schtasks /query /tn KaslAutostart
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Kasl
```

`kasl autostart status` reports which one (if either) is active.

### macOS: no activity detected

Grant Accessibility and Input Monitoring permissions under System Settings -> Privacy & Security, then restart `kasl watch`. Without them the OS silently withholds keyboard/mouse events.

### macOS: autostart does not run at login

`kasl autostart enable` installs a LaunchAgent at `~/Library/LaunchAgents/com.lacodda.kasl.plist`. Reload it manually if needed:

```bash
launchctl unload ~/Library/LaunchAgents/com.lacodda.kasl.plist
launchctl load ~/Library/LaunchAgents/com.lacodda.kasl.plist
```

### Linux: no activity detected

The activity monitor reads raw input devices. Add your user to the `input` group and re-login:

```bash
sudo usermod -a -G input $USER
ls -la /dev/input/
```

### Linux: autostart does not run at login

`kasl autostart enable` installs a systemd user unit. Check it directly:

```bash
systemctl --user status kasl
systemctl --user enable --now kasl
```

## Support Channels

- **GitHub Issues**: [https://github.com/lacodda/kasl/issues](https://github.com/lacodda/kasl/issues)
- **Documentation**: [https://kasl.lacodda.com](https://kasl.lacodda.com)

## Related pages

- [Configuration](/concepts/configuration/) - all settings referenced above
- [`watch`](/reference/watch/) - the activity monitor
- [`pauses`](/reference/pauses/) - recording missed absences
- [`setup`](/reference/setup/) - creating and resetting configuration
- [`autostart`](/reference/autostart/) - platform autostart details
