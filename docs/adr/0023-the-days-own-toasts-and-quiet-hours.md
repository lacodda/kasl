# ADR 0023: The day's own toasts are few, said once, and silent in quiet hours

- Status: accepted
- Date: 2026-12-11

## Context

kasl knew when somebody had worked four hours without a break, when a day was left open and when a report was never sent, and said none of it until a command was typed - which is exactly what does not happen on such a day. The watcher runs anyway and can say it.

A toast is an interruption. A tool that says too much is silenced whole, and the inbox's toasts go with the rest. And none of them knew that it was evening.

## Decision

**Four toasts, one function each, one at a time.** The watcher looks once a minute and says at most one thing: an unsent report, the week, a day still open, a break - in that order, the one that will not come again first. Only to somebody who is there: the workday has been started by activity and no pause is on.

**A break and the health reminder are one toast.** Both are "N minutes without a pause"; two thresholds on one clock would only say it twice. A break is five minutes, not `min_pause_duration`: that setting says what leaves the day's hours, and a person who made coffee has had a break. The machine asleep counts as one too. This toast repeats after as long again; every other one is said once, and the `nudges` table remembers it over a restart.

**An unsent report is asked after the next day at work, once, for the last day only.** A list of debts would be a nag, and the evening itself already has the open-day toast. It needs to know what was sent, so `report --send` now keeps which channel took which day. Days recorded before that are marked `unknown` and not asked after: an upgrade must not open with a question about last Tuesday. With SiServer configured it is SiServer that has to have taken the day; a plugin's copy in a chat is not the report.

**Quiet hours hold everything, urgent toasts included.** An exception for the urgent would make the setting mean "fewer toasts", and whoever wants those at night has not set the hours. The one toast that does appear answers a button just pressed.

**What the inbox had to say is kept in the database, as an issue key and a kind.** Evenings are the quiet hours people set, and an evening ends with the machine switched off, so memory would lose it. The issue is read again when the hours end, so an issue closed overnight is not announced in the morning, and the toasts spend the ordinary hourly budget: thirty issues are one summary. A break and an open day are not kept - by then they are not true.

**An entry of `quiet_hours` is one readable line** - `mon-fri 18:00-09:00` - and one that does not read is skipped and named by `kasl config check`, as an inbox rule is ([ADR 0006](0006-inbox-rules-act-on-an-edge.md)): the watcher reads this file, and a typo must not stop it.

**`kasl week` is the week's one reading.** The command, the Friday toast and the MCP `week` tool print the same numbers from the same place. A long stretch is three hours, fixed: it is a word in a summary, not a limit somebody is held to.

## Consequences

- The toasts are on by default, the quiet hours empty: what is off by default is found by nobody, and which hours are somebody's own is not ours to guess.
- A day left open that is not today gets no toast of its own. With a report channel the unsent report covers it; without one nothing does.
- A toast that fails to appear counts as said. A desktop that refuses toasts refuses the next one too, and asking it every minute would only fill the log.
