# ADR 0024: The watcher measures quiet on a clock that counts sleep

- Status: accepted
- Date: 2026-12-29

## Context

A laptop closed over lunch was an hour of work in the report. The monitor kept the last input as a `std::time::Instant` and, once a second, asked how long ago that was. Two things went wrong with a machine that slept.

A machine is woken by a key or the mouse, and that input reset the timestamp before the loop looked: the hour before it was never seen. When the loop did look first, it opened the pause at "now minus `pause_threshold`", a minute before the machine woke, instead of where the work had ended.

And an `Instant` does not promise to count sleep. On Linux and macOS it stands still while the machine is suspended, so there the loop had nothing to see at all.

## Decision

**Quiet is measured on a clock documented to go on during sleep**: `CLOCK_BOOTTIME` on Linux, `CLOCK_MONOTONIC` on macOS, `GetTickCount64` on Windows (`libs::clock::since_boot`). The wall clock was the other candidate and the one the break reminder uses; it also jumps when somebody sets it, and a wrong hour in the record is worse than a reminder that comes late.

**The loop compares the input it sees with the input it saw.** Two inputs further apart than `pause_threshold`, with no look between them, are a pause that began and ended while nobody could look; it is written whole. There is no separate notion of sleep: a frozen process, a suspended virtual machine and a closed lid are the same gap.

**A pause begins at the last input**, whenever it is noticed, and ends at the next one. The wall-clock time of the last input is read at the first look after it, not computed back from the moment of waking, so a clock or a time zone changed during the sleep does not move where the work ended.

**The workday a pause belongs to is the one the work ended in.** A night asleep is a pause of the evening before, as a night awake always was, and the next day starts by sustained activity and not by the nudge that woke the machine.

The loop's body is one function of a moment, `Monitor::tick`, so a test moves the clock instead of waiting for it.

## Consequences

An hour with the lid closed is an hour's pause in the report, the week, the status line and what the team server gets. Days recorded before keep what they have: nothing in them says when the machine slept.

A machine that loses its power while asleep still loses the pause: the watcher that would have written it is gone, and the next one knows nothing of the time between (ADR 0021).
