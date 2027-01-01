# ADR 0036: An assistant may write what a person says, and no more

- Status: accepted
- Date: 2027-01-01
- Supersedes the "reading only" of [0008](0008-mcp-reads-the-json-documents.md)

## Context

`kasl mcp` only read. Somebody who works beside an assistant all day told it "add a task", "I am off to lunch", "close the day", and was given a command to copy. The line's other servers write, and the calls they take have shown what goes wrong with a tool that does: a call made twice because its answer was lost, a field filled in because the schema had room for it, a default nobody chose.

What kasl keeps is not notes. Its hours go to an employer and its days to a team server, so a wrong row is not a nuisance but a wrong statement.

## Decision

**Eight tools write**, each doing what a command does by the command's own code: `add_task`, `update_task`, `start_pause`, `end_pause`, `add_pause`, `note_day`, `take_issue`, `end_day`. Doing was taken apart from saying in those commands, so that neither side has a second set of rules.

**A tool that writes answers with the record as it stands afterwards**: the document the reading tool gives, with one field more, `done`, holding the line the command would have printed. The assistant sees what came of its call without asking again.

**What was not said is asked for.** How far a task is has no default here, though the command line has one: 100 written down for a task the person only planned is the kind of mistake nobody notices. A task of a name today has already is refused with its id, so a repeated call does not add it twice.

**Nothing leaves that the person did not already agree to.** Ending a day tells the plugins and the team server, as it does from the command line: connecting them was the agreement. Taking an issue starts it in its tracker only where `inbox.start_on_take` says so, and without asking for a password. The report is never sent, an issue is never closed or commented on, and nothing is removed: those stay with the command line, where a person is asked.

**`--read-only` leaves the writing tools out.** They are absent rather than refused. Writing is what a server does without the flag: a client asks before it runs a tool marked as changing something, and the marks are there (`readOnlyHint`, `destructiveHint`).

## Consequences

- `task edit` takes what changes as flags, and `task add --continues ID` goes on with an earlier day's task: both existed only as questions on a terminal.
- A server connected before this version writes after the upgrade, once its session is started again. Whoever wants the old promise adds `--read-only` to the line the client runs.
- A call handed to a newer program that gives no answer may still have been done; the refusal says to look before asking again (ADR 0035).
