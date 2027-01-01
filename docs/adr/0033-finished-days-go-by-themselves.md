# ADR 0033: Finished days go to the team server by themselves, from the day it was connected

- Status: accepted
- Date: 2027-01-01

## Context

Connecting a machine to kasl-server sent nothing. A day went when somebody typed `kasl server push`, and nobody types a command every evening: the team's pages were as full as its most careful people, and a day nobody had pushed looked like a day nobody had worked. The server's guide to getting started could only tell people to type it.

## Decision

**A day goes when it is over.** `kasl end` sends the day it closes, after the questions whose answers belong to it, and waits five seconds at most. The watcher sends the rest: a day another button ended, one the server missed while it was down, one corrected later. A day nobody ended goes when the next one begins, without an end, because that is what is known of it; kasl does not make one up for the server.

**Connecting is the consent, and it starts that day.** The pulse is asked for separately because it is about the present. Finished days are what a team server is for, so connecting turns them on, says so there and then, and names the command that turns them off. It reaches no further back: what was worked before there was anybody to read it goes with `kasl server backfill`, by hand. The first day is kept in the config beside the address, one setting that is both the switch and the limit. A connection from before this release stays as it was, sent by hand, until somebody turns it on.

**The state is compared, and no events are collected.** For the last two weeks the watcher puts each finished day together and compares its fingerprint with the one the server last answered for. Tasks, pauses, the day's ends, the threshold a pause counts from: whatever changed it, the day goes again. Having every command announce its changes was the alternative, and the commands that edit tasks never did.

**The fingerprint is taken without the UTC offset.** kasl records the wall clock and attaches the offset when it sends. With the offset in it, a flight two zones east would send a fortnight again, with every hour in it moved.

**An older day goes again only if the server has it.** The outbox takes days changed further back. One from before the connection, which nobody has ever sent, stays there until somebody does: correcting a day is not sending it.

**A refusal is an answer.** The server's reason is kept with the fingerprint, and the day is not offered again until it is another one. It is named by `kasl server status`, `kasl doctor` and, once, a toast, since nobody was watching when it happened.

**Only `400`, `409` and `422` are about the day.** Any other refusal is about the token, the address or the size of the request, and the day stays owed. Until now a revoked token emptied the queue.

## Consequences

- Days leave the machine without a command, which is why the page, `connect`, `status` and the doctor each say when they do.
- With no watcher, only `kasl end` sends.
- The queue belongs to the connection. Disconnecting clears it, so what was owed to one server does not go to the next.
- A change to how a day is put together sends two weeks of days once more after an upgrade. The server takes a repeated day without trace.
