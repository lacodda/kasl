# ADR 0032: The database is copied without being asked, and no upgrade goes without a copy

- Status: accepted
- Date: 2027-01-01

## Context

`kasl.db` is the only place a person's days are recorded in. Nothing copied it: the docs said how to copy the file by hand, which hardly anybody did, and which is wrong while the watcher writes. The doctor's advice for a damaged file was to restore a backup that did not exist. A new release brings the schema up the first time it opens the database, and an older one cannot read it afterwards, so a bad upgrade had no way back either.

## Decision

**kasl takes the copies.** One a day, by the watcher, or by the day's first command where no watcher runs. A setting that has to be turned on is turned on after the first loss.

**The copy before an upgrade is part of the migration, not of `self-update`.** Package managers, installers and a binary copied over the old one all end at the same place: the first open that finds an older schema. That is where the copy is made, whoever brought the new version.

**No copy, no upgrade.** A migration runs in a transaction and comes back from a failure, but not from a mistake in it. When a copy cannot be written the command fails with the reason and the schema is as it was. A database too damaged to be copied whole is kept byte for byte and the upgrade goes on: refusing would stop the recording of new days over damage in old ones.

**SQLite makes the copy** (`VACUUM INTO`), so it is whole whatever is being written meanwhile, and compact. It is written under another name, read through, and only then named as a copy. The cost for a year of records is a few milliseconds and a couple of megabytes.

**A copy is a plain database file**, not an archive of kasl's own. It opens in any SQLite tool, and it can be put back by hand when kasl itself does not start. Compression would save a megabyte and take that away.

**They are thinned out, not counted.** A person notices a spoilt day tomorrow or next month: every copy of two days, then one a day, one a week, one a month, half a year back. Ten of the newest would be ten days.

**A restore keeps what it replaces**, and says the command that takes it back, which makes it safe to try. `latest` passes over what restores set aside.

**The second folder is plain too.** It is a folder, named once: another disk, or one a cloud client syncs. kasl does not make it, since an unplugged disk would leave copies on the wrong one, and does not encrypt it, which the page says in so many words.

## Consequences

- Records deleted in kasl stay in the copies for up to half a year. The page says so, and that deleting the files is enough.
- The config is not in a copy. It is a small file that can be written again; the days cannot.
- The demo has no copies: it is made anew each day.
