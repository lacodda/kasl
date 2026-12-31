---
title: "note"
description: One line about the day, in your own words - shown with it in the report and the standup.
---

The `note` command keeps one line about a day. Intervals say when you worked and
tasks say on what; neither says that the network was down until noon.

## Usage

```bash
kasl note [TEXT] [--date DATE]
kasl note --clear [--date DATE]
```

- `TEXT`: What to say. Quotes are not needed, unless the shell reads something
  in the words: `kasl note Network down until noon`.
- `-d, --date <DATE>`: Another day than today: `YYYY-MM-DD`, `yesterday` or
  `tomorrow`.
- `--clear`: Take the day's note away.
- `--anon`: Show a stand-in for the note; see [Stand-ins for a transcript](/guides/scripting/#stand-ins-for-a-transcript).
  Only when the note is shown, not when it is written.

```console
$ kasl note Network down until noon, moved the release to Friday
✅ December 30, 2026: Network down until noon, moved the release to Friday
```

Without a text the command prints the day's note, and nothing else, so it can go
straight into another program.

A day has one note. Writing another replaces it, and the command says what the
old one was, so a slip is not a loss:

```console
$ kasl note Release moved to Friday
✅ December 30, 2026: Release moved to Friday
ℹ️ It said: Network down until noon, moved the release to Friday
```

## Where it is shown

- **[`kasl report`](/reference/report/)** prints it under the day's tasks, and
  `--json` has it as `note`.
- **[`kasl standup`](/reference/standup/)** puts it after the hours, and in a week
  beside its day. A day off with a note is in the week's list for the note alone.
- **[`kasl mcp`](/reference/mcp/)** hands it to a coding assistant with the day.

## Where it goes

A [plugin](/reference/plugin/) that hears `workday_end` or `report_ready` is
handed the day as `kasl report --json` prints it, the note included: a mailed day
is mailed with its note. Neither SiServer nor a [team server](/reference/server/)
is sent it.

## Examples

```bash
# Before going home
kasl note Two interviews and a long review

# For the day that is over
kasl note --date yesterday "Half a day of interviews"

# Into a script
kasl report --json | jq -r '.note // "nothing to say"'
```

## Related commands

- [`report`](/reference/report/) and [`standup`](/reference/standup/) - Where the note is read
- [`day`](/reference/day/) - A day that was not worked has a kind, and a note of its own that nobody is sent
- [`task`](/reference/task/) - What was done, piece by piece
