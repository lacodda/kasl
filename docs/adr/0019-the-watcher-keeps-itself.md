# ADR 0019: The watcher keeps itself, writes its crashes to a file, and `doctor` reads them

- Status: accepted
- Date: 2026-12-03
- Amends: [ADR 0003](0003-activity-daemon.md)

## Context

A watcher that is not running records nothing, and nothing says so: the
day shows up in the evening's report as hours that are not there. Before
1.27 the background watcher (ADR 0003) was one process. A panic in the inbox
poller, a database it could not open, an input listener the OS cut off - each
either ended it silently or, worse, left it running half-dead: a watcher
whose `rdev` listener had returned heard no input and recorded one pause
that never ended. Its stderr went nowhere, so the cause was lost with it.

Three ways to bring a dead watcher back were weighed:

- **The OS service managers.** systemd can do it on Linux, and the unit
  `kasl autostart enable` writes there already runs the watcher in the
  foreground. On Windows the Task Scheduler's restart-on-failure only covers
  a task that failed to *launch*, not one that exited with an error later;
  a repeating trigger opens a console window on every run of a console
  binary; and the per-user Run key, the fallback without administrator
  rights, has no restart at all. launchd's `KeepAlive` restarts a
  `kasl watch --stop` too, which ADR-era docs promised it would not.
- **A supervisor thread inside the watcher.** Cannot survive what kills the
  process: a panic with `panic = "abort"`, a stack overflow, the OS killing
  it.
- **A keeper process.** The same binary, started with `--daemon-run`, runs
  the watcher as its child with `--daemon-work`, reads its stderr, and starts
  it again when it fails. It holds the single-instance lock and the PID file,
  and does nothing else.

## Decision

- **`kasl watch` starts a keeper; the keeper runs the watcher.** The keeper
  has no database, no config and no network, so there is little in it to
  crash. It restarts a watcher that ended with a failure after 5, 15, 30 and
  60 seconds, and gives up after five crashes within ten minutes: a broken
  setup is not helped by being hurried, and a tight crash loop would burn a
  laptop's battery. A watcher that exits cleanly is not restarted.
- **The watcher lives on a pipe.** Its stdin is a pipe from the keeper; the
  watcher reads it on a thread and stops when it reaches EOF. Whatever ends
  the keeper - `kasl watch --stop`, Task Manager, a logout - closes the pipe,
  so a watcher is never left recording without a keeper. On stop the keeper
  closes the pipe, waits 800 ms for the watcher to finish its writes, then
  kills it.
- **A dead part ends the watcher.** The input listener stopping, or the
  inbox poller, the toast mailbox or the pulse panicking, is a failure of
  the whole watcher, with the part named in the error. The keeper restarts it
  whole. Half a watcher is worse than none: it looks alive in `status`.
- **The crash record is a file, `kasl-watch.json`.** It holds when the
  watcher last started, when it was last stopped by hand, and the last 20
  crashes - when, how it ended (`exit code 1`, `killed by signal 9`, an
  NTSTATUS on Windows) and its last 40 lines of stderr. Not a table: a
  database that cannot be opened is one of the things that kill a watcher,
  and its crash would then go unrecorded. It is written atomically (a
  `.partial` file renamed over it), and a record that does not read is
  treated as empty rather than as an error.
- **The foreground watcher registers too.** `kasl watch --foreground` takes
  the lock, writes the PID file and the start, and writes its own crash when
  it ends with an error. Under systemd that is the watcher `status` and
  `doctor` see; before, a foreground watcher was invisible to them. The
  systemd unit keeps systemd as the keeper - `Restart=on-failure`,
  `RestartSec=10`, `StartLimitBurst=5` in `StartLimitIntervalSec=600`, the
  keeper's own limit - rather than nesting a second keeper under it.
- **`kasl watch --stop` writes down that a person stopped it.** That is
  what tells "stopped on purpose" from "died" when nothing is running.
- **Every command at a terminal says when no watcher runs, and why.** One
  warning line on stderr, after the command's own output and only when it
  went well, read from the record: never started, stopped by hand since
  then, stopped after a crash, or simply not running. Not where the watcher
  is the subject (`watch`, `status`, `doctor`, `autostart`, `self-update`),
  not with `--json`, off a terminal, from the MCP server or in the demo.
- **`kasl doctor` reads the record**, with the rest of what kasl needs on
  this machine: the autostart entry read back and the program it names
  checked to exist, the database read-only through `integrity_check` and
  `foreign_key_check`, the config through its schema, Jira and SiServer
  signing in with what is stored (never prompting), and the team server -
  its token, and this machine's clock against the `Date` of the server's
  health answer. It exits 1 when any check is a problem, so it can gate a
  script. Its `--json` document is also the MCP `doctor` tool.

## Consequences

- A background watcher is two processes, `--daemon-run` and
  `--daemon-work`, both internal flags checked before clap parses anything.
  The PID file names the keeper; its mtime is renewed on every restart, so
  the "since" `status` prints (ADR 0012) is when the running watcher began.
- On a machine where the watcher cannot run at all - a Linux box without a
  display - the keeper writes five crashes and gives up, rather than
  spinning. `kasl doctor` then shows why in the watcher's own words.
- The keeper restarting on any failure also restarts a watcher that hits a
  deterministic error. The give-up limit is what bounds that, and the
  record is what makes it visible.
- A pulse stamped with a clock more than a minute ahead is refused by the
  server; the clock is now measured on every `server connect`, `server
  status` and `doctor`, from the health check alone, so it can be seen
  before the first refusal.
- Plugins are checked only for what kasl knows without running them:
  whether they describe themselves and have their settings. A plugin
  protocol request that asks a plugin to check its own credentials is left
  for a later protocol version.
