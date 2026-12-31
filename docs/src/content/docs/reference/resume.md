---
title: "resume"
description: Back at the desk - end the pause kasl pause began.
---

The `resume` command ends the pause [`kasl pause`](/reference/pause/) began, at
the moment you run it.

## Usage

```bash
kasl resume
```

The command takes no arguments.

```console
$ kasl resume
✅ Back after 48m (13:02 - 13:50): lunch
```

You do not have to run it: the watcher ends a forgotten pause where your next
work began ([What ends it](/reference/pause/#what-ends-it)). Running it is
exact to the second, works without a watcher, and is the only thing that ends a
pause taken with `--hold`.

With no pause on it changes nothing and succeeds, and names the last one, so
you can see whether the watcher was quicker:

```console
$ kasl resume
ℹ️ No pause is on. The last one today: 13:02 - 13:50: lunch
```

A pause ended within a minute leaves nothing behind.

Pauses the watcher saw by itself end by themselves, and `resume` does not touch
them.

## Related commands

- [`pause`](/reference/pause/) - Leave the desk
- [`pauses`](/reference/pauses/) - The day's pauses
- [`watch`](/reference/watch/) - The watcher that ends a forgotten one
