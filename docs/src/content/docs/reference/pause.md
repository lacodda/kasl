---
title: "pause"
description: Leave the desk - start a pause now, with a reason if you like; a meeting counts as work.
---

The `pause` command starts a pause at this moment. The [watcher](/reference/watch/)
notices a pause by itself, a minute after the last key, but it cannot know why
you left, and it takes an hour in a meeting room for an hour away.

## Usage

```bash
kasl pause [REASON] [--work] [--hold] [--toggle]
```

- `REASON`: Why, in a word or a few: `lunch`, `dentist`, `"planning meeting"`.
  `-r, --reason <REASON>` says the same, spelled as
  [`pauses add`](/reference/pauses/#kasl-pauses-add) spells it.
- `--work`: Count the time away as work, whatever the reason.
- `--hold`: Last until [`kasl resume`](/reference/resume/), even while the
  keyboard is used.
- `--toggle`: End the pause that is on, or take one when none is - see
  [One key for both](#one-key-for-both).

```console
$ kasl pause lunch
✅ Paused at 13:02: lunch
ℹ️ `kasl resume` ends it, and so does getting back to work.
```

It needs a workday to pause: before the watcher has opened today's, and after
[`kasl end`](/reference/end/) has closed it, the command says so and fails.

## What ends it

- **`kasl resume`**, at the moment you run it.
- **Getting back to work.** If you forget, the watcher ends the pause for you:
  once you have been away from the keyboard for `pause_threshold` and then
  worked for `activity_threshold` (a minute and half a minute, unless you
  [changed them](/concepts/configuration/#monitor)), the pause ends where that
  work began. Finishing a sentence after `kasl pause` ends nothing - you have
  not left yet - and neither does one stray key.
- **The end of the day**: `kasl end` closes the pause with it.

A pause spent at the keyboard - a course, a call with a shared screen - would
look like work. `--hold` keeps it until `kasl resume`; only the next day's work
ends a held pause by itself.

Without a running watcher there is nobody to notice your return, and the
command says that only `kasl resume` ends the pause.

## A meeting is work

Some reasons do not take you off work. The words in `monitor.work_reasons`
count as work, `meeting` to begin with:

```console
$ kasl pause "planning meeting"
✅ Paused at 15:00: planning meeting (work)
ℹ️ `kasl resume` ends it, and so does getting back to work.
```

Such a stretch is listed among the pauses with its reason and takes nothing off
the day: not its hours, not its productivity, not what a report sends. It is no
break either, so a toast may still suggest one after it. Colleagues who see your
[pulse](/reference/server/#kasl-server-pulse) see you working.

Words are matched whole and in any case, so `Meeting with design` counts too. To
add your own:

```bash
kasl config set monitor.work_reasons '["meeting", "interview", "on call"]'
```

A pause keeps what it was recorded as: changing the list changes the pauses to
come, never a day already lived.

## Said twice

Running `kasl pause` while a pause is on does not start another. With a reason
it changes the reason, and the pause goes on from where it began:

```console
$ kasl pause lunch
✅ Paused since 13:02: lunch
```

## One key for both

On Windows the watcher can hear one key whatever program is in front:

```bash
kasl config set hotkeys.pause ctrl+alt+p
```

The first press takes a pause, the next one ends it, and a toast answers each.
The one that says you are away has a button for every reason that counts as
work - three at most - so a meeting is one press more. Work ends the pause as
it ends any other.

A key is a letter, a digit, `f1` to `f24`, or one of `pause`, `space`,
`insert`, `delete`, `home`, `end`, `pageup`, `pagedown` and the arrows (`left`,
`right`, `up`, `down`), with any of `ctrl`, `alt`, `shift` and `win` before it.
A key people type with needs `ctrl`, `alt` or `win`. The watcher asks Windows
for that combination and is told of nothing else; one another program has
already is not given to it, and [`kasl doctor`](/reference/doctor/) says so.

On macOS and Linux a program in the background cannot have a key to itself, but
the desktop can run a command on one. Give it `kasl pause --toggle`, which does
the same - or `kasl pause meeting --toggle`, for a key of its own.

## Where the reason goes

Into [`kasl pauses`](/reference/pauses/), the lines under
[`kasl report`](/reference/report/), the [status line](/reference/status/) while
the pause lasts, and the documents `--json` and the [MCP server](/reference/mcp/)
give. A team server is sent the pause and not the words for it.

## Examples

```bash
# Away, no questions asked
kasl pause

# A course at the keyboard, on the job
kasl pause learning --work --hold

# Back
kasl resume
```

## Forgot to say?

The watcher records the pause all the same, and after a long one asks: back from
25 minutes away, you get a toast with the same buttons - *Away for 41m* - and
one press says it was a meeting. Leave it alone, and it stays a break. See
[The day's own toasts](/reference/watch/#the-days-own-toasts).

## Related commands

- [`resume`](/reference/resume/) - Come back
- [`pauses`](/reference/pauses/) - The day's pauses, and recording one afterwards
- [`status`](/reference/status/) - Shows the pause while it lasts
- [`end`](/reference/end/) - Close the day
