# Architecture Decision Records

Technical decisions that shape kasl, in the order they were made. Format: Context / Decision / Consequences. A superseded ADR is never deleted - its status changes and it points to the successor.

| # | Title | Status |
| --- | --- | --- |
| [0001](0001-os-keyring.md) | Credentials live in the OS keyring | accepted |
| [0002](0002-sqlite-schema.md) | SQLite with versioned migrations | accepted |
| [0003](0003-activity-daemon.md) | Activity monitoring as a self-spawning daemon | accepted |
| [0004](0004-the-pulse.md) | The pulse: one sender, consent per connection, one row | accepted |
| [0005](0005-jira-moves-by-category.md) | Jira moves by status category, and says why an issue left | accepted |
| [0006](0006-inbox-rules-act-on-an-edge.md) | Inbox rules act on an edge, and a bad rule is skipped | accepted |
| [0007](0007-output-for-scripts-and-logs.md) | Output for scripts and logs - `--json`, `--plain`, one colour decision | accepted |
| [0008](0008-mcp-reads-the-json-documents.md) | The MCP server reads, and answers with the `--json` documents | accepted; "reading only" superseded by [0036](0036-an-assistant-may-write.md) |
| [0009](0009-plugins-are-programs.md) | Plugins are programs kasl runs for one call, and the inbox has sources | accepted |
| [0010](0010-gitlab-leaves-the-core.md) | GitLab leaves the core for a plugin that ships with kasl | accepted |
| [0011](0011-the-config-has-a-schema.md) | The config has a schema, generated from its types, and is edited one key at a time | accepted |
| [0012](0012-the-status-line-reads-the-running-watcher.md) | The status line reads the running watcher's pause, and the report's day | accepted |
| [0013](0013-removed-rows-go-to-a-trash.md) | Removed rows go to a trash, and `kasl undo` puts them back | accepted |
| [0014](0014-dependabot-is-off.md) | Dependabot is off on purpose | accepted |
| [0015](0015-package-managers-own-their-installations.md) | Package managers own their installations, and Windows ships a zip as well | accepted |
| [0016](0016-the-demo-is-a-data-directory.md) | The demo is a data directory of its own, entered by a word | accepted |
| [0017](0017-anon-masks-where-records-are-printed.md) | `--anon` masks where records are printed, with stand-ins that hold still | accepted |
| [0018](0018-imported-days-are-days-of-their-own.md) | Imported days are days of their own, judged by the watcher's rule | accepted |
| [0019](0019-the-watcher-keeps-itself.md) | The watcher keeps itself, writes its crashes to a file, and `doctor` reads them | accepted |
| [0020](0020-a-message-says-its-words-where-it-is-declared.md) | A message says its words where it is declared | accepted |
| [0021](0021-an-open-pause-ends-now-or-where-it-was-last-seen.md) | An open pause ends now, or where its watcher was last seen in it | accepted |
| [0022](0022-lacodda-toast-in-this-workspace.md) | kasl shows its own toasts, through a crate that lives here | accepted |
| [0023](0023-the-days-own-toasts-and-quiet-hours.md) | The day's own toasts are few, said once, and silent in quiet hours | accepted |
| [0024](0024-the-watcher-measures-quiet-on-a-clock-that-counts-sleep.md) | The watcher measures quiet on a clock that counts sleep | accepted |
| [0025](0025-a-pause-taken-by-hand.md) | A pause taken by hand belongs to its owner, and a meeting is work | accepted |
| [0026](0026-a-locked-screen-is-a-pause-at-once.md) | A locked screen is a pause at once, and nothing on it is work | accepted |
| [0027](0027-a-long-absence-is-asked-about.md) | A long absence is asked about, and one press answers | accepted |
| [0028](0028-days-off-and-the-norm.md) | The calendar is given, the norm is counted, a day off is said | accepted |
| [0029](0029-the-ends-of-a-day.md) | The evening asks once the day is closed, the morning asks nothing | accepted |
| [0030](0030-a-correction-is-stated-over-the-record.md) | A correction is stated over the record, not written into it | accepted |
| [0031](0031-the-toast-crate-serves-an-application-too.md) | The toast crate serves an application too | accepted |
| [0032](0032-copies-of-the-database.md) | The database is copied without being asked, and no upgrade goes without a copy | accepted |
| [0033](0033-finished-days-go-by-themselves.md) | Finished days go to the team server by themselves, from the day it was connected | accepted |
| [0034](0034-a-report-waits-for-siserver.md) | A report waits for SiServer, and a refusal ends the trying | accepted |
| [0035](0035-the-mcp-server-answers-by-the-program-installed.md) | The MCP server speaks through the line's crate, and answers by the program installed | accepted |
| [0036](0036-an-assistant-may-write.md) | An assistant may write what a person says, and no more | accepted |
| [0037](0037-two-channels-and-a-database-from-the-future.md) | Two channels for updates, and a database from the future is left alone | accepted |
| [0038](0038-a-day-ends-when-its-work-does.md) | A day ends at a boundary after midnight, and a look in the night is no work | accepted |
| [0039](0039-commits-are-read-here-and-only-shown.md) | Commits are read from this disk, and only shown | accepted |
| [0040](0040-the-time-a-task-took-is-said-not-guessed.md) | The time a task took is said, not guessed | accepted |
