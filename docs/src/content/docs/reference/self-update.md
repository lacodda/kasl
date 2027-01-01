---
title: "self-update"
---

The `self-update` command looks for a newer release of kasl and, if there is one, downloads it and puts it in place of the running binary.

```bash
kasl self-update [--channel stable|alpha]
```

| Option | What it does |
| --- | --- |
| `-c`, `--channel stable\|alpha` | Follow another [channel](#channels) from now on, and update from it |

:::note[Renamed in 1.2]
This command used to be called `update`. The old name still works and does the
same thing, printing a notice that points here; it will be removed in 2.0.
:::

## Channels

The next major version is built beside the stable one, and its early builds - `X.0.0-alpha.1` and on - go out as they are ready. Nobody is moved to them: a machine hears of an early build only after it was asked to.

```bash
kasl self-update --channel alpha    # early builds as well, from now on
kasl self-update --channel stable   # finished releases again
```

The choice is kept as [`updates.channel`](/concepts/configuration/#updates), and the plain `kasl self-update` and the daily notice follow it. On the alpha channel you get whichever is newer, so a fix to the stable version reaches you too, and so does the major version itself once it is out.

Going back to `stable` installs its latest release, though its number is lower than that of the early build you have. If the early build brought the database to a newer schema, the older kasl does not touch it. It says so, and names the newest [copy](/reference/backup/) it can read:

```
❌ the database was written by a newer kasl: its schema is 31, and this kasl knows 30
Update this one with: kasl self-update
Or go back to the newest copy it can read, of 2027-01-01, and lose what was recorded since: kasl restore kasl-20270101T120905Z.v30.before-v31.db
```

npm and cargo install an early build when it is named by its number: `npm i -g kasl-cli@X.0.0-alpha.1`, `cargo install kasl-cli --version X.0.0-alpha.1`.

## Installed by a package manager

Scoop, Homebrew and winget keep a record of the version they installed. Replacing their file behind their back would leave that record saying the old version is still there, so in an installation one of them owns `self-update` names the command that updates it and changes nothing:

```
ℹ️ kasl was installed with Scoop, which keeps its own record of what is installed - replacing the file behind its back would leave that record wrong.
Update it with: scoop update kasl
```

They carry stable releases only. On the alpha channel `self-update` names the command that puts an early build beside theirs.

The manager is read from where the running kasl lives - Scoop's `apps\kasl`, Homebrew's `Cellar/kasl`, winget's `WinGet\Packages` and `WinGet\Links` - so an installation of the installers, npm or cargo is updated as before.

## Upgrading from a 1.9 build

Builds before 1.10 compared version numbers as text, so they rank a 1.10 release below a 1.9 one and report "No update required" - exactly at the release they need. Reinstall once with the installer (`irm https://raw.githubusercontent.com/lacodda/kasl/main/tools/install.ps1 | iex` on Windows, `curl -fsSL https://raw.githubusercontent.com/lacodda/kasl/main/tools/install.sh | sh` elsewhere), `npm i -g kasl-cli` or `cargo install kasl-cli`; from then on `self-update` compares numbers. The installer replaces the `kasl` already on your `PATH`, wherever it lives, and restarts the watcher; older installers put a second copy in their default directory instead, and running a current one cleans that up.

## The plugins that ship with kasl

The release archive carries the plugins that come with kasl - GitLab's - beside
the binary, and `self-update` puts them beside it too, at the version that
release was built with.

The update is carried out by the kasl that is running, so an install updated by
kasl 1.19 or earlier received the new binary without them: the old updater
took only itself from the archive. `kasl plugin list` says so, and the next
`kasl self-update` completes the box - with no newer release to install, it
takes this version's plugins from this version's archive and leaves the binary
as it is:

```
ℹ️ No update required. You are using the latest version!
✅ Installed the plugins that ship with this version: kasl-plugin-gitlab
```

## How it works

1. **What is out.** The tag of the latest release is read from the `releases/latest` redirect on github.com - on the alpha channel, from `channels.json` on that same page. Not from `api.github.com`, which allows 60 anonymous requests per hour per IP and starves any machine behind a shared NAT.
2. **The archive.** The one for this system and processor is downloaded and unpacked: kasl and the plugins that ship with it. Nothing else in it is written next to the executable.
3. **The swap.** The running watcher is stopped, every program is renamed aside and the new one takes its name. Then the new kasl is started once, with `--version`.
4. **The watcher** runs again, as the new kasl.

A download cut short, or a build this machine cannot run, changes nothing: the programs that were moved aside get their names back, the watcher runs again, and the command says what went wrong and exits with 1. Until there is an archive to install the watcher is not stopped at all.

## Supported platforms

The release builds three targets, and `self-update` takes the archive of the one it runs on:

- `x86_64-pc-windows-msvc` - Windows 64-bit
- `aarch64-apple-darwin` - macOS Apple Silicon
- `x86_64-unknown-linux-gnu` - Linux 64-bit

A kasl on any other target - an Intel Mac, Linux on arm64 - finds no archive of its own on the release page; it got there by `cargo install kasl-cli`, and that is what updates it.

## Going back to an older version

The binary an update replaces is kept as `kasl.bak` until the next kasl command, which deletes it. An older version is installed by its number: the installers take it as `KASL_VERSION`, npm and cargo after the package's name.

The database is a matter of its own: a newer kasl may bring it to a schema an older one does not know, and an older one then leaves it alone. kasl keeps a [copy of the database](/reference/backup/) before it does, and the older kasl names the one to go back to.

## The `ka` alias

Where the short alias is installed, `self-update` replaces it along with the main binary, so `ka` never answers to an older version than `kasl`. An update never adds the alias to an installation that does not have it - skipping it at install time (`KASL_NO_ALIAS=1`) stays skipped.

On macOS and Linux the installer makes `ka` a symlink to `kasl`, so it follows every update for free.

## Sample Output

The download and binary swap print nothing; only the result line does:

```
ℹ️ No update required. You are using the latest version!
```

or, when a newer release was installed:

```
✅ The kasl application has been successfully updated to version X.Y.Z!
```

`X.Y.Z` is the version that was just installed - the message always names the actual new version, not a fixed number.

If the watcher was running, two extra lines bracket the result:

```
ℹ️ Stopping watcher for update...
ℹ️ Restarting watcher after update...
```

Other commands print a similar notice when they notice a newer release is available:

```
A new version of kasl is available: vX.Y.Z
Upgrade now by running: kasl self-update
```

In an installation a package manager owns, the second line names its command instead - `scoop update kasl`, `brew upgrade kasl`.

## Related commands

- [`autostart`](/reference/autostart/) - autostart settings are preserved during updates
- [`setup`](/reference/setup/) - configuration is maintained during updates
- [`watch`](/reference/watch/) - monitoring continues after a successful update
