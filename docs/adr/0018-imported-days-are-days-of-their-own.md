# ADR 0018: Imported days are days of their own, judged by the watcher's rule

- Status: accepted
- Date: 2026-12-01

## Context

A newcomer usually arrives from another time tracker - Toggl Track or
Clockify - with months of entries in it, and kasl's first week shows nothing
to compare with. Both trackers export a detailed report as CSV: one row per
time entry, with its start, its end, a description, a project and tags.

kasl has no entries. It has workdays, the pauses a watcher detected in them,
and tasks without durations; a day's work is the workday sliced at its long
pauses (ADR 0003). An import has to say what an entry becomes in that model,
and what an imported day is beside a watched one.

## Decision

- **Imported days go into the tables the watcher writes.** `workdays`,
  `pauses`, `tasks`, `tags`: every report, the month, the standup, export and
  MCP read them with no code of their own. A separate table of foreign
  entries would have needed a second path through every reader.
- **Each imported workday names its import.** `imports` holds one row per
  run - the tracker, the file's name without its folder, when - and
  `workdays.import_id` points at it; `NULL` is a day kasl recorded. The
  report says "Imported from Toggl Track" under such a day and `--json`
  carries `imported_from`. Unmarked, a day measured by another tracker's
  timers could never again be told from one a watcher saw; the demo kept
  invented days apart for the same reason (ADR 0016).
- **A day is one tracker's or the other's, never both.** A date kasl holds
  anything on - a workday, a pause, a task - is left as it is, and today is
  never imported: it belongs to the watcher. This also makes an import safe
  to run twice, or on a longer export of the same tracker, with nothing to
  match entry by entry.
- **The gaps between entries are detected pauses, cut at the watcher's
  threshold.** A gap at least `monitor.pause_threshold` long becomes an
  unprotected pause; a shorter one is work, because a watcher would not have
  seen it. From there the day is judged as any day: long pauses slice it,
  short ones count against productivity. Writing the gaps as protected pauses
  would have made every two-minute switch between timers a break and judged
  imported weeks by a different rule from watched ones - the comparison the
  import exists for would have compared two rulers.
- **A task is one description in one project.** One chain over the days it
  has entries, one row a day at its first entry's start, completeness 100;
  the project and the entries' tags become its tags. The client, money and
  the duration columns are not read: the start and the end already say it.
- **Nothing is guessed.** The tracker is recognised by its own columns
  (Clockify's `Duration (h)`, Toggl Track's plain `Duration`), and a file
  that is neither is refused. Dates written `03/11/2026` take the order the
  file's own dates prove, and a file whose every date reads both ways is
  refused until `--date-order` says which. A team's report is refused until
  `--user` names the person. Running entries and entries of no length are
  left out and counted.
- **History is written by SQL of its own**, as the demo's is: the commands'
  writers stamp the present moment. `tests/import.rs` runs the reading
  commands on an imported day to keep the two in step.

## Consequences

- `kasl report --date` and `kasl sum --month` / `--last` exist: an import of
  past months is worth little if only today and this month can be shown.
- An import cannot yet be taken back as a whole; the `imports` row each day
  names is what such a command would remove by.
- Imported days are not queued for kasl-server or the reporting API; sending
  one is the same explicit act as sending any past day.
