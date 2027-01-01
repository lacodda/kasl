# ADR 0038: A day ends at a boundary after midnight, and a look in the night is no work

- Status: accepted
- Date: 2027-01-01

## Context

A day was a calendar date. Somebody who worked until half past one had a day that stopped at midnight and a second one that began there. `kasl end` at ten past midnight ended the new one, which had hardly begun, and since a day that is ended does not begin again, the next morning went unrecorded.

The other half of the same trouble is the night itself. Half a minute of input begins a workday, which is right at nine and wrong at three: a message read in the night began the day there, and the hours until morning became its first pause.

A study of 2025 proposed to tell sleep from work by learned patterns, a score for each night and a question in the morning. None of it could be explained to the person whose day came out wrong.

## Decision

**A day runs from `monitor.day_boundary` to the same hour of the next day**, three in the morning by default. The hour leans early on purpose: who works past it is noticed, and who gets up before it is not.

**One place answers which day a moment is of**, `db::day_bounds`. Nothing else compares a stamp with a date. The list of a day's pauses and tasks is read between two moments for the same reason.

**The boundary is kept with the date it holds from.** A change, and the upgrade to this version, hold from tomorrow. Days on record are read by the boundary they were recorded under, so no report that was sent and no day a team server has comes out different.

**Work that is going on when the day is over keeps the day, an hour at a time.** The watcher puts off the next day's beginning and asks again at that hour, until noon at the latest. It does so only for somebody who has been at it for two hours and has not slept, a pause of three hours counting as sleep. Who got up at twenty to three has a new day at three.

**A day begins in the night only with work.** Until two hours past the boundary a stretch has to last `min_work_interval`, which is what the report counts as one, and the day then begins where the stretch did. By day half a minute is enough, as before.

**A look in the night does not move a day's end.** The end of a day nobody ended is the last sign of work; after midnight that is the last stretch the report counts. Nothing the watcher saw is dropped, it is only not read as an end. Before midnight the reading is what it was.

## Consequences

- An hour typed for a day is a moment of that day: `kasl day edit --end 01:30` is the night after, and a start before the boundary is refused as the day before's.
- Days sent to a team server and to SiServer may end after midnight. The server takes them; SiServer is sent the hours as they read on a clock.
- Commands speak of "today" and mean the day by its boundary. The calendar is left where a date is a date: the copies of the database, the log, the days off.
- `00:00` turns the boundary off. Somebody on night shifts sets an hour they are asleep at, up to noon.
