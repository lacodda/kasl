# ADR 0028: The calendar is given, the norm is counted, a day off is said

- Status: accepted
- Date: 2026-12-30

## Context

kasl counted hours and had nothing to hold them against. Forty hours a week is right until the first holiday, and a two-week vacation read as two weeks of nothing: the watcher opened a workday for one answered letter, the average sank, and a team server showed somebody missing without a word why.

The server has had both halves for a while: a production calendar an administrator imports (its ADR 0017) and a `kind` on every day. The agent sent no kind.

## Decision

**No country is built in; the calendar is a file.** Holidays are acts of government, published late and revised. A list compiled into a release is wrong from the first revision on and says nothing about it. An iCalendar file is what the world publishes holidays in; a list of free days per month is what production calendars come as, and is the only common form that knows short days and worked weekends; the server's own document is read so that a team can hand its calendar around.

**The file is opened, not fetched.** An address would be one more thing this program connects to by itself, for a file that changes once a year.

**An import replaces the years it covers.** The calendar is somebody else's word, days off are the person's own; they are two tables, so a corrected calendar cannot take a vacation with it.

**A day off is a statement about a date, not a gap in the record.** It can be made for a day to come, for a day already worked - the hours stay and count over the norm - and in the middle of one, which ends the day there. The watcher opens no workday on it: whoever wants to be recorded says so with `kasl day on`.

**A stretch takes working days only.** Weekends and holidays inside a vacation were free already, and counting them would make ten days of vacation fourteen.

**The norm is what the calendar asks for, whole.** The week's and the month's norm includes the days to come. How the days that are over went is said beside it, so that Tuesday does not read as a debt of three days.

**The server hears the kind and nothing else.** A day without an hour goes as one that begins and ends at noon - the contract has no other way to say it, and midnight does not exist where clocks change at midnight. The note stays here, as the reason of a pause does ([ADR 0025](0025-a-pause-taken-by-hand.md)). Days ahead go at once: a team learns of a vacation before it begins.

## Consequences

- A day off taken back is kept as a row of its own while a server is connected: the contract cannot delete a day, so the server is sent a day of work with no hours over the one it had. That day then counts as worked with nothing in it, there and only there.
- The month's report to SiServer goes on the last day the calendar asks for, not on the last weekday. With no calendar and no days off these are the same day.
- A server older than 0.21 ignores the kind and shows a day of no hours.
- `rest_day` in the documents keeps its meaning - a day the reporting API named, counted as eight hours - and is one `kind` among others.
