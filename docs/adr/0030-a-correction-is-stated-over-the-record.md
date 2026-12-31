# ADR 0030: A correction is stated over the record, not written into it

- Status: accepted
- Date: 2026-12-31

## Context

A day could be put right one pause at a time: `pauses add` with a start and a length, `pauses remove` with an id. The day's own beginning could not be changed at all, and a day worked away from the machine did not exist. Whoever wanted yesterday to be true read a table, did sums, and typed three commands - so mostly nobody did, and the report was a little wrong.

An editor makes changing easy, and a record that is easy to change is worth less as a record.

## Decision

**What the watcher saw is never edited.** A correction is a stated pause over the detected one ([ADR 0025](0025-a-pause-taken-by-hand.md)), and taking it off brings back what was seen. "It was work" is such a pause too, marked as work, rather than a deletion.

**A pause made shorter leaves its minutes as stated work.** The detected pause is still underneath, and without a word over those minutes they would come back as a pause of their own. They are visible in the day as what they are: time without a key pressed that somebody says was work.

**What was stated is changed in place.** It is a person's word, theirs to put differently, and a stack of corrections of corrections helps nobody.

**The day's beginning and end are written over.** They are two values with no layer under them; the command says what they were.

**The list is the report's.** The same intervals, the same shortest pause and the same sum as `kasl report`, so that nobody corrects a day against one picture and sends another. Short stretches the report leaves out are shown, and named as such.

**A minute typed means the moment on record in that minute.** Records keep seconds. `13:45` next to a pause that ended at 13:45:20 is that end, not an overlap of twenty seconds to be refused.

**A day may be recorded from nothing, by its two times.** kasl does not invent hours, and does not doubt the ones somebody states: a day at a customer's was worked.

**An edit tells the machines and not the people.** A team server holds a copy and is sent the new one. A report that has gone is named with the command that sends it again, because a second mail to a manager is a decision.

## Consequences

- `kasl undo` is not needed for a correction, and does not know about one: taking it off in the editor is the way back.
- Without a terminal only the day's times can be given. Pauses already have commands there, and a language for whole days in flags would be a second one.
