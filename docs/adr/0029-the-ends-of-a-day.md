# ADR 0029: The evening asks once the day is closed, the morning asks nothing

- Status: accepted
- Date: 2026-12-30

## Context

`kasl end` wrote one timestamp. What a person does when leaving - see what the day came to, finish the tasks that are finished, file the report - was three more commands, and whoever forgot one learnt of it from a toast the next day. A day forgotten whole had no command at all: `kasl report --send` closed it on the way, and only by sending it.

In the morning the same facts were in five places: the last report, its delivery, the open tasks, the inbox, the week.

## Decision

**The end is written first, and the questions come after.** Whoever closes the terminal on a question, or lets it stand, has ended the day. Asking first would tie the one thing that must happen to the ones that may.

**The plugins are told after the answers.** `workday_end` hands over the day, and the day includes which tasks are done. The price is that a run killed at a question ends the day and tells nobody; ending it again tells them.

**Leaving things as they are is the default of every question.** Enter marks no task, closes no issue, sends no report: the first is a record somebody else will read, the other two cannot be taken back. `--send` is the answer of whoever always sends, given once.

**Without a terminal every question is a line** that names what is open and the command that settles it, and `--no-ask` gives the same on one. No run waits for nobody.

**A forgotten day ends where it was last seen**, the rule every other reader of an unclosed day follows already. `--date` writes down what they have been assuming; it does not invent an hour.

**The morning is read-only.** It names an open day and an owed report with their commands instead of offering to run them: it is a thing to put in a shell's profile, and a profile must not stop at a question.

**"Since" is the end of the last day worked**, not a number of hours. Twenty-four hours is right on a Tuesday and loses the weekend on a Monday.

**A report that was not sent is a failure of the command that was to send it**, exit code 1. It said why and exited 0 before, against what the documentation promised, and a nightly job read that as sent.

## Consequences

- `end` starts the plugins once, beside its own work: finding them starts each one, and nobody should wait for that before the end is written.
- Whether a report is owed is one rule in one place, asked by the morning's toast, by `morning` and by `end`.
- The questions are tested in a pseudo-terminal, ConPTY on Windows and a pty elsewhere: every other test runs without one, where nothing is asked.
- `kasl report --send` that fails on SiServer still hands the day to the plugins before it exits 1.
