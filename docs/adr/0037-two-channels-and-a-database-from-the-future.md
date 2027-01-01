# ADR 0037: Two channels, and a database from the future is left alone

- Status: accepted
- Date: 2027-01-01

## Context

The next major version will be built for months beside the stable one, and its early builds are to be used for real by whoever wants them. `self-update` knew one line of releases: the page GitHub calls the latest.

An early build may bring the database to a schema the stable kasl does not know, and the way back is then a stable kasl in front of that database. Until now it opened it. Nothing compared the two numbers in that direction: with no migration to run, the schema counted as up to date. The pages said an older kasl "cannot read" such a database; it read it, and wrote to it.

## Decision

**The channel is a setting, `updates.channel`, and `self-update --channel` writes it.** Without one a kasl follows the channel it came from: an early build goes on to the next, a stable one hears of none. The plain `self-update` and the daily notice follow the setting, so the channel is named once.

**What is out is read from the releases page, never from the API**: the redirect of `latest` for the stable channel, and for the alpha one `channels.json`, a file on that same page that names the newest version of each. The newer of the two is offered, so the alpha channel is never behind the stable one. A page without the list has no early build to name.

**Going back installs the lower number.** An early build on a machine that returned to the stable channel is replaced by its latest release, which is what the person asked for.

**A database with a newer schema is refused** wherever it would be opened for work, before anything is written. The refusal names the update command and the newest copy this kasl can read, with the command that puts it back. The doctor reads the database all the same, and `restore` replaces it.

**The swap can be taken back.** Every program moved aside gets its name back when the archive was cut short, has no kasl in it, or has one that does not start here.

## Consequences

- A watcher of the older kasl that is running while a newer one upgrades the database keeps the connections it has and goes on recording; what it opens anew - a finished day for the team server, a look at the inbox - waits for its restart, which every installer does.
- The list of channels is put on the page by the release, and the release is not proven without it.
- Early builds go to npm under the tag `alpha`, and not to winget, Homebrew and Scoop.
