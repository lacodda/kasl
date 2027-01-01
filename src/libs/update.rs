//! Self-update from GitHub releases.
//!
//! ```rust,no_run
//! use kasl::libs::update::Updater;
//!
//! #[tokio::main]
//! async fn main() -> anyhow::Result<()> {
//!     let mut updater = Updater::new()?;
//!
//!     if updater.check_for_latest_release().await? {
//!         updater.perform_update().await?;
//!     }
//!
//!     Ok(())
//! }
//! ```

use crate::libs::config::keys::{self, Key};
use crate::libs::config::{Channel, Config};
use crate::libs::data_storage::DataStorage;
use crate::libs::messages::Message;
use crate::{msg_bail_anyhow, msg_error_anyhow, msg_info};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Utc};
use flate2::read::GzDecoder;
use reqwest::{Client, StatusCode};
use semver::Version;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tar::Archive;

// Include application metadata (name, version, owner) generated at build time.
include!(concat!(env!("OUT_DIR"), "/app_metadata.rs"));

/// Cache file holding the timestamp of the last update check.
const LAST_CHECK_FILE: &str = ".last_update_check";

/// Minimum days between startup update checks.
const DAILY_CHECK_INTERVAL: i64 = 1;

/// Where the releases are, instead of their page on GitHub. Set by tests.
pub const RELEASES_URL_VARIABLE: &str = "KASL_RELEASES_URL";

/// The list of channels, below the page of the latest stable release: which
/// version each of them offers now. One address for as long as there is a
/// release, and a file rather than an API call.
const CHANNELS: &str = "latest/download/channels.json";

/// The setting the chosen channel is kept in.
const CHANNEL_KEY: &str = "updates.channel";

/// How long the daily notice waits for GitHub: a command somebody is waiting
/// for stands behind it.
const NOTICE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(3);

/// How long a `self-update` somebody asked for waits for an answer.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(30);

/// Extension the replaced executable is kept under (`kasl.bak`).
const BACKUP_EXTENSION: &str = "bak";

/// The plugins every release archive carries beside the binary, by name.
///
/// `release.yml` fetches each of them into the archive; a consistency test
/// holds the two lists together. kasl reads this one to tell an install that
/// has its box from one an older updater left without it.
pub const BUNDLED_PLUGINS: &[&str] = &["gitlab"];

/// The plugins that ship with kasl and are not in `install_dir`, by name.
pub fn missing_bundled_plugins(install_dir: &Path) -> Vec<&'static str> {
    BUNDLED_PLUGINS
        .iter()
        .copied()
        .filter(|name| {
            !install_dir
                .join(format!("{}{name}{}", crate::libs::plugin::manifest::PREFIX, env::consts::EXE_SUFFIX))
                .is_file()
        })
        .collect()
}

/// The directory the running kasl lives in, where its plugins belong.
pub fn install_dir() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| anyhow::anyhow!("kasl's own executable has no directory: {}", exe.display()))
}

/// The channel this machine follows: the one chosen here, and where nobody
/// chose, the one this very build came from.
pub fn followed() -> Channel {
    let chosen = Config::read().ok().and_then(|config| config.updates).and_then(|updates| updates.channel);
    channel_of(chosen, APP_METADATA_VERSION)
}

fn channel_of(chosen: Option<Channel>, current: &str) -> Channel {
    chosen.unwrap_or(if is_early(current) { Channel::Alpha } else { Channel::Stable })
}

/// Follows `channel` from now on.
pub fn follow(channel: Channel) -> Result<()> {
    keys::set(&Config::path()?, &Key::parse(CHANNEL_KEY)?, channel.word())?;
    Ok(())
}

/// The update workflow: find the newest release of the followed channel,
/// download the platform's archive, swap the binary in.
#[derive(Debug)]
pub struct Updater {
    /// Downloads the archives; asking what is out has a client of its own.
    client: Client,

    /// Repository/app name, from build-time metadata.
    pub name: String,

    /// Version of the running binary.
    pub version: String,

    /// The line of releases asked about.
    pub channel: Channel,

    /// The version to go over to, if the check found one.
    pub latest_version: Option<Version>,

    /// The repository's `releases` page.
    ///
    /// The newest version is read from this page - the redirect of `latest`,
    /// the list of channels below it - instead of `api.github.com`: the API
    /// allows only 60 anonymous requests per hour per IP, which starves every
    /// machine behind a shared NAT (the same failure the installers hit).
    releases: String,

    /// How long to wait for an answer about what is out.
    patience: std::time::Duration,

    /// Path of the check-throttling timestamp file.
    last_check_file: PathBuf,
}

impl Updater {
    /// Builds an updater from build-time metadata, on the followed channel.
    ///
    /// ```rust,no_run
    /// # fn f() -> anyhow::Result<()> {
    /// use kasl::libs::update::Updater;
    ///
    /// let updater = Updater::new()?;
    /// println!("Updater configured for {} v{}", updater.name, updater.version);
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Result<Self> {
        let releases = env::var(RELEASES_URL_VARIABLE).unwrap_or_else(|_| format!("https://github.com/{APP_METADATA_OWNER}/{APP_METADATA_NAME}/releases"));
        Ok(Self {
            // No limit on the whole: an archive takes what the line gives.
            client: Client::builder().connect_timeout(PATIENCE).read_timeout(PATIENCE).build()?,
            name: APP_METADATA_NAME.to_owned(),
            version: APP_METADATA_VERSION.to_owned(),
            channel: followed(),
            latest_version: None,
            releases,
            patience: PATIENCE,
            last_check_file: DataStorage::new().get_path(LAST_CHECK_FILE)?,
        })
    }

    /// Prints an update notice when one is available - throttled to one
    /// check per day, and silent on any failure, so startup never blocks
    /// or complains because of the network.
    ///
    /// ```rust,no_run
    /// # async fn f() {
    /// use kasl::libs::update::Updater;
    ///
    /// // Call during application startup
    /// Updater::show_update_notification().await;
    /// # }
    /// ```
    pub async fn show_update_notification() {
        let Ok(mut updater) = Self::new() else { return };
        if !updater.is_check_due() {
            return;
        }
        updater.patience = NOTICE_PATIENCE;
        if let Ok(true) = updater.check_for_latest_release().await
            && let Some(latest) = &updater.latest_version
        {
            msg_info!(
                Message::UpdateAvailable {
                    app_name: updater.name,
                    latest: latest.to_string(),
                    command: crate::libs::install::command_for(latest),
                },
                true // Show with extra spacing for visibility
            )
        }
    }

    /// Downloads the release archive and swaps the binary in:
    /// [`Updater::download_update`], then [`Updater::install`].
    ///
    /// ```rust,no_run
    /// # async fn f() -> anyhow::Result<()> {
    /// use kasl::libs::update::Updater;
    ///
    /// let mut updater = Updater::new()?;
    /// if updater.check_for_latest_release().await? {
    ///     updater.perform_update().await?;
    ///     println!("Update completed successfully");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn perform_update(&self) -> Result<crate::libs::alias::Outcome> {
        let archive = self.download_update().await?;
        self.install(&archive)
    }

    /// Downloads the archive of the version the check found.
    ///
    /// Apart from putting it in place, so that a watcher is stopped for the
    /// swap alone and not for as long as the line takes.
    pub async fn download_update(&self) -> Result<PathBuf> {
        let Some(version) = &self.latest_version else {
            msg_bail_anyhow!(Message::UpdateDownloadUrlNotSet);
        };
        self.download(&format!("v{version}")).await
    }

    /// Puts the programs of a downloaded archive in place and deletes it.
    ///
    /// The new kasl is started before the old one is given up, so an archive
    /// cut short or a build this machine cannot run changes nothing here.
    pub fn install(&self, archive: &Path) -> Result<crate::libs::alias::Outcome> {
        let current_exe = env::current_exe()?;
        let install_dir = install_dir()?;
        let running = install_dir.join(current_exe.file_name().unwrap_or_default());
        let alias = Self::swap_in(archive, &install_dir, &self.name, &running, starts);
        let _ = fs::remove_file(archive);
        // Returned rather than printed here: a stale second name has to reach
        // the user, and the command layer is what talks to them.
        alias
    }

    /// Puts beside the binary the plugins that ship with this version and
    /// are missing there, and returns their names.
    ///
    /// An install updated by kasl 1.19 or earlier has this version's binary
    /// without its box: the update is carried out by the binary that was
    /// running, and the old one took only itself from the archive. This
    /// downloads the running version's own archive and takes its plugins,
    /// leaving the binary as it is.
    pub async fn complete_the_box(&self) -> Result<Vec<String>> {
        let archive = self.download(&format!("v{}", self.version)).await?;
        let installed = Self::unpack_plugins(&archive, &install_dir()?);
        let _ = fs::remove_file(&archive);
        installed
    }

    /// The release archive of `tag` for this platform:
    /// `{name}-{tag}-{platform}.tar.gz`.
    fn asset_url(&self, tag: &str) -> String {
        format!("{}/download/{tag}/{}-{tag}-{}.tar.gz", self.releases, self.name, self.get_platform_identifier())
    }

    /// Downloads the archive of `tag` to the temp directory. A page that is
    /// not there is an error here, not an HTML body unpacked as a tarball
    /// later.
    async fn download(&self, tag: &str) -> Result<PathBuf> {
        let url = self.asset_url(tag);
        let response = self.client.get(&url).header("User-Agent", &self.name).send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            bail!(
                "kasl {tag} has no build for this machine ({}): {url} is not there",
                self.get_platform_identifier()
            );
        }
        let content = response
            .error_for_status()?
            .bytes()
            .await
            .with_context(|| format!("{url} did not arrive whole"))?;
        let tar_gz_path = env::temp_dir().join(format!("{}-{}.tar.gz", self.name, std::process::id()));
        fs::write(&tar_gz_path, &content)?;
        Ok(tar_gz_path)
    }

    /// Asks what the followed channel offers, and keeps the version when this
    /// machine should go over to it.
    ///
    /// ```rust,no_run
    /// # async fn f() -> anyhow::Result<()> {
    /// use kasl::libs::update::Updater;
    ///
    /// let mut updater = Updater::new()?;
    /// if updater.check_for_latest_release().await? {
    ///     println!("Update available: {} -> {}",
    ///         updater.version,
    ///         updater.latest_version.unwrap());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn check_for_latest_release(&mut self) -> Result<bool> {
        // Before the answer: a machine that is offline would otherwise wait
        // for one at every command of the day.
        self.update_last_check_time();

        let newest = match self.channel {
            Channel::Stable => self.newest_stable().await?,
            Channel::Alpha => self.newest_alpha().await?,
        };
        self.latest_version = Some(newest).filter(|newest| wanted(self.channel, newest, &self.version));
        Ok(self.latest_version.is_some())
    }

    /// Reads the latest release tag from the `releases/latest` redirect.
    ///
    /// GitHub answers this page with a `302` to `.../releases/tag/<tag>`;
    /// the tag is taken from the `Location` header. Unlike `api.github.com`,
    /// this endpoint has no anonymous rate limit, so it keeps working for
    /// every machine behind a shared NAT.
    async fn newest_stable(&self) -> Result<Version> {
        // The redirect is the answer, so this client does not follow it.
        let client = Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(self.patience).build()?;
        let url = format!("{}/latest", self.releases);
        let response = client.get(&url).header("User-Agent", &self.name).send().await?;
        response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|location| location.rsplit_once("/releases/tag/"))
            .and_then(|(_, tag)| Version::parse(tag.trim_start_matches('v')).ok())
            .ok_or_else(|| msg_error_anyhow!(Message::UpdateLatestTagNotFound(url)))
    }

    /// The newest of what the list of channels names: an early build, or the
    /// stable release where that is the newer one. A release without the list
    /// has no early build to name.
    async fn newest_alpha(&self) -> Result<Version> {
        let client = Client::builder().timeout(self.patience).build()?;
        let url = format!("{}/{CHANNELS}", self.releases);
        let response = client.get(&url).header("User-Agent", &self.name).send().await?;
        if response.status() == StatusCode::NOT_FOUND {
            return self.newest_stable().await;
        }
        let list: serde_json::Value = response.error_for_status()?.json().await.with_context(|| format!("{url} cannot be read"))?;
        newest_of(&list).with_context(|| format!("{url} names no version"))
    }

    /// Deletes the executable a previous update left behind as `.bak`.
    ///
    /// Called on every command rather than from the update alone: after
    /// updating, nobody has a reason to run the updater again, and the
    /// leftover is a whole 15 MB binary that nothing ever comes back for. It
    /// exists because Windows will not delete a running image - the outgoing
    /// file is renamed aside instead - and it can only be removed once it is
    /// no longer the running one, which is the next command.
    ///
    /// Best-effort: still locked means the next command tries again.
    pub fn sweep_backup() {
        let Ok(exe) = env::current_exe() else { return };
        let _ = fs::remove_file(exe.with_extension(BACKUP_EXTENSION));
        // The other name's leftover too: an update run as `ka` leaves
        // `ka.bak`, and one run as `kasl` leaves `kasl.bak`.
        if let Some(other) = crate::libs::alias::counterpart(&exe) {
            let _ = fs::remove_file(other.with_extension(BACKUP_EXTENSION));
        }
        // And the plugins that ship with kasl, which an update replaces beside
        // it, and what the Windows installer moved aside to replace a program
        // that was running at the time.
        let Some(dir) = exe.parent() else { return };
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.filter_map(std::result::Result::ok) {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let plugin_backup = name.starts_with(crate::libs::plugin::manifest::PREFIX) && name.ends_with(&format!(".{BACKUP_EXTENSION}"));
            if plugin_backup || is_moved_aside(&name) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Unpacks the release archive over the installed binary.
    ///
    /// Only programs are taken: the one named after the app, and the plugins
    /// that ship with it (`kasl-plugin-*`), which live beside it and update
    /// with it. LICENSE and README are skipped - copying them used to recreate the
    /// archive's `kasl-<tag>-<target>/` prefix inside the installation
    /// directory, leaving a folder of stale duplicates behind after every
    /// update.
    ///
    /// The `ka` alias is not in the archive any more: it is a link to this
    /// binary, so it needs re-pointing rather than replacing. That is
    /// [`crate::libs::alias::refresh`], and it happens here because the swap is
    /// what breaks the link.
    ///
    /// Running as the alias needs one extra step first. `ka` is a hard link to
    /// `kasl`, so both names are the same file - and while `ka` is the running
    /// image, Windows keeps those bytes alive under that name. Renaming
    /// `kasl` aside then frees the *name* but not the *file*, the archive's
    /// binary lands as a new `kasl`, and `ka` goes on answering with the
    /// previous release. Caught on a live stand: an update run as `ka`
    /// reported success while both names stayed on the old version - quieter,
    /// and so worse, than the "access denied" it replaced.
    ///
    /// Moving the running name aside first is what breaks that: the swap then
    /// starts from a directory where no name holds the outgoing file.
    ///
    /// Whatever goes wrong on the way, `starts` on the new binary included,
    /// the programs that were here are put back.
    fn swap_in(
        archive: &Path,
        install_dir: &Path,
        app_name: &str,
        running: &Path,
        starts: impl Fn(&Path) -> Result<()>,
    ) -> Result<crate::libs::alias::Outcome> {
        let primary = install_dir.join(format!("{app_name}{}", env::consts::EXE_SUFFIX));
        let mut swap = Swap::default();
        let swapped = (|| {
            // Only when running under a name the swap will not replace itself -
            // `kasl` is moved aside as its new self arrives.
            if running != primary && running.exists() {
                swap.make_room(running)?;
            }
            swap.unpack(archive, install_dir, Some(app_name))?;
            if !swap.app {
                msg_bail_anyhow!(Message::UpdateBinaryNotFoundInArchive);
            }
            starts(&primary).context("the new version does not start on this machine")
        })();
        if let Err(error) = swapped {
            swap.take_back();
            return Err(error.context("kasl was not updated, and the version before is in its place"));
        }

        // Re-point the name that is not the freshly unpacked one. After an
        // update run as `ka` that name is gone (moved aside just above), so
        // the link is created from scratch rather than refreshed.
        if running != primary {
            return Ok(match crate::libs::alias::link(&primary, running) {
                Ok(()) => crate::libs::alias::Outcome::Relinked(running.to_path_buf()),
                Err(err) => crate::libs::alias::Outcome::Failed(running.to_path_buf(), err.to_string()),
            });
        }
        Ok(crate::libs::alias::refresh(&primary))
    }

    /// Takes only the plugins from the archive, leaving the binary as it is.
    pub(crate) fn unpack_plugins(tar_gz_path: &Path, install_dir: &Path) -> Result<Vec<String>> {
        let mut swap = Swap::default();
        match swap.unpack(tar_gz_path, install_dir, None) {
            Ok(()) => Ok(swap.plugins),
            Err(error) => {
                swap.take_back();
                Err(error)
            }
        }
    }

    /// Target triple used in release asset names, e.g.
    /// `x86_64-pc-windows-msvc`, `aarch64-apple-darwin`,
    /// `x86_64-unknown-linux-gnu`.
    fn get_platform_identifier(&self) -> String {
        let arch = env::consts::ARCH;
        let os = match env::consts::OS {
            "windows" => "pc-windows-msvc",
            "macos" => "apple-darwin",
            // Must match the published asset triple; releases ship glibc
            // builds (the installers hit 404s on the old musl guess).
            _ => "unknown-linux-gnu",
        };

        format!("{}-{}", arch, os)
    }

    /// Stamps the throttle file; write errors are ignored on purpose -
    /// throttling is a convenience, and a failed write only means one
    /// extra check later.
    fn update_last_check_time(&self) {
        let now = Utc::now().to_rfc3339();
        let _ = fs::write(&self.last_check_file, now);
    }

    /// True when the daily check interval has passed. Fails open: a
    /// missing or unreadable stamp allows the check rather than blocking
    /// updates forever.
    fn is_check_due(&self) -> bool {
        match fs::read_to_string(&self.last_check_file) {
            Ok(content) => {
                let last_check = content
                    .parse::<DateTime<Utc>>()
                    .unwrap_or_else(|_| Utc::now() - Duration::days(DAILY_CHECK_INTERVAL + 1));

                Utc::now().signed_duration_since(last_check) > Duration::days(DAILY_CHECK_INTERVAL)
            }
            Err(_) => true,
        }
    }
}

/// Programs put in the place of others, and how to put those back.
#[derive(Debug, Default)]
struct Swap {
    /// Each name a program was moved aside from, and where to; `None` for a
    /// name nothing was called by.
    done: Vec<(PathBuf, Option<PathBuf>)>,
    /// Whether the archive had kasl itself.
    app: bool,
    /// The plugins it had.
    plugins: Vec<String>,
}

impl Swap {
    /// Moves what is called `target` aside, as its one and only backup.
    ///
    /// A rename is allowed on a running image where a delete is not, which is
    /// what lets an update replace the file it is executing from, and a plugin
    /// the watcher is running this very moment.
    fn make_room(&mut self, target: &Path) -> Result<()> {
        let aside = target.exists().then(|| target.with_extension(BACKUP_EXTENSION));
        if let Some(aside) = &aside {
            fs::rename(target, aside).with_context(|| format!("cannot move {} aside", target.display()))?;
        }
        self.done.push((target.to_path_buf(), aside));
        Ok(())
    }

    /// Unpacks the programs of a release archive into `install_dir`: the
    /// binary named `app_name`, when one is given, and every bundled plugin.
    fn unpack(&mut self, archive: &Path, install_dir: &Path, app_name: Option<&str>) -> Result<()> {
        // The app updates under its own name, not under whichever name was
        // typed: `ka self-update` must still replace `kasl`.
        let primary = app_name.map(|name| format!("{name}{}", env::consts::EXE_SUFFIX));
        for entry in Archive::new(GzDecoder::new(File::open(archive)?)).entries()? {
            let mut entry = entry?;
            // Flattened on purpose: archive entries carry a
            // `kasl-<tag>-<target>/` prefix that must not reach the
            // installation directory.
            let path = entry.path()?.to_path_buf();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let is_app = primary.as_deref() == Some(name);
            // A plugin that ships with kasl lives beside it and updates with
            // it - the same version that was tested with this kasl.
            if !is_app && !is_bundled_plugin(name) {
                continue;
            }
            let target = install_dir.join(name);
            self.make_room(&target)?;
            entry.unpack(&target)?;
            match is_app {
                true => self.app = true,
                false => self.plugins.push(name.trim_end_matches(env::consts::EXE_SUFFIX).to_string()),
            }
        }
        Ok(())
    }

    /// Puts back every program that was moved aside.
    fn take_back(self) {
        for (target, aside) in self.done.into_iter().rev() {
            // A new kasl that came as far as clearing the backup away is the
            // only one there is.
            if aside.as_ref().is_some_and(|aside| !aside.exists()) {
                continue;
            }
            let _ = fs::remove_file(&target);
            if let Some(aside) = aside {
                let _ = fs::rename(aside, target);
            }
        }
    }
}

/// Whether the binary at `exe` runs here at all: on this processor, with the
/// libraries this system has, past its antivirus.
fn starts(exe: &Path) -> Result<()> {
    let out = Command::new(exe)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot start {}", exe.display()))?;
    if !out.status.success() {
        bail!(
            "`{} --version` ended with {}: {}",
            exe.display(),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Whether an archive entry is a plugin that ships with kasl: an executable
/// named `kasl-plugin-NAME` - with `.exe` on Windows, without an extension
/// elsewhere. The release archive puts them beside the binary.
fn is_bundled_plugin(file_name: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(env::consts::EXE_SUFFIX) else {
        return false;
    };
    stem.strip_prefix(crate::libs::plugin::manifest::PREFIX)
        .is_some_and(|name| !name.is_empty() && !name.contains('.'))
}

/// Whether a file is a program the Windows installer moved aside so it could
/// copy the new one in while the old one ran: `kasl.exe.old-<id>`, the same
/// for `ka.exe` and for the plugins that ship with kasl. Nothing else in the
/// directory is touched.
fn is_moved_aside(file_name: &str) -> bool {
    let Some((program, _)) = file_name.split_once(".old-") else {
        return false;
    };
    let suffix = env::consts::EXE_SUFFIX;
    program == format!("kasl{suffix}") || program == format!("ka{suffix}") || is_bundled_plugin(program)
}

/// The newest version a list of channels names, of either channel.
fn newest_of(list: &serde_json::Value) -> Option<Version> {
    let version = |channel: &str| Version::parse(list["channels"][channel]["version"].as_str()?).ok();
    version("alpha").max(version("stable"))
}

/// Whether to go over to `candidate`, the newest `channel` offers: it is
/// newer, or this is an early build on a machine that went back to the stable
/// channel, whose newest has the lower number.
///
/// Numbers are compared as numbers: as text 1.10.0 sorts below 1.9.2, and
/// every 1.9.x went quiet at exactly the release it needed to see.
fn wanted(channel: Channel, candidate: &Version, current: &str) -> bool {
    let back = channel == Channel::Stable && is_early(current);
    Version::parse(current).is_ok_and(|current| *candidate > current || back)
}

/// Whether `version` is an early build: `2.0.0-alpha.3`.
fn is_early(version: &str) -> bool {
    Version::parse(version).is_ok_and(|version| !version.pre.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    /// What each channel goes over to, from where.
    #[test]
    fn a_channel_offers_what_is_newer_on_it() {
        use Channel::{Alpha, Stable};
        for (channel, candidate, current, go) in [
            (Stable, "1.9.3", "1.9.2", true),
            (Stable, "1.9.2", "1.9.2", false),
            (Stable, "1.9.1", "1.9.2", false),
            // As numbers, not as text.
            (Stable, "1.10.0", "1.9.2", true),
            (Stable, "1.9.9", "1.10.0", false),
            (Alpha, "2.0.0-alpha.10", "2.0.0-alpha.9", true),
            // An early build comes after every release of the major before it,
            // and before its own.
            (Alpha, "2.0.0-alpha.1", "1.99.0", true),
            (Alpha, "2.0.0", "2.0.0-alpha.9", true),
            (Alpha, "1.99.0", "2.0.0-alpha.1", false),
            // Back on the stable channel, its lower number is where to go.
            (Stable, "1.99.0", "2.0.0-alpha.1", true),
            (Stable, "1.99.0", "a build of somebody's", false),
        ] {
            assert_eq!(wanted(channel, &version(candidate), current), go, "{candidate} on {channel:?} for {current}");
        }
    }

    /// Nobody is on the alpha channel who did not ask for it or install it.
    #[test]
    fn the_channel_is_the_chosen_one_or_the_builds_own() {
        assert_eq!(channel_of(None, "1.32.0"), Channel::Stable);
        assert_eq!(channel_of(None, "2.0.0-alpha.1"), Channel::Alpha);
        assert_eq!(channel_of(Some(Channel::Stable), "2.0.0-alpha.1"), Channel::Stable);
        assert_eq!(channel_of(Some(Channel::Alpha), "1.32.0"), Channel::Alpha);
    }

    /// The releases page of a kasl: `latest` leads to the stable one, and the
    /// list of channels lies below it when there is one.
    async fn releases(stable: &str, list: Option<serde_json::Value>) -> wiremock::MockServer {
        use wiremock::matchers::{method, path};
        let server = wiremock::MockServer::start().await;
        let to = format!("https://github.com/lacodda/kasl/releases/tag/v{stable}");
        wiremock::Mock::given(method("GET"))
            .and(path("/releases/latest"))
            .respond_with(wiremock::ResponseTemplate::new(302).insert_header("Location", to))
            .mount(&server)
            .await;
        if let Some(list) = list {
            wiremock::Mock::given(method("GET"))
                .and(path("/releases/latest/download/channels.json"))
                .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(list))
                .mount(&server)
                .await;
        }
        server
    }

    fn updater(server: &wiremock::MockServer, dir: &Path, channel: Channel, version: &str) -> Updater {
        Updater {
            client: Client::new(),
            name: "kasl".to_string(),
            version: version.to_string(),
            channel,
            latest_version: None,
            releases: format!("{}/releases", server.uri()),
            patience: PATIENCE,
            last_check_file: dir.join("last-check"),
        }
    }

    /// The call site, not only the comparison: what each channel is told by
    /// the page, and the archive that follows from it.
    #[tokio::test]
    async fn early_builds_are_found_on_the_alpha_channel_alone() {
        let dir = tempfile::tempdir().unwrap();
        let list = serde_json::json!({ "format": 1, "project": "kasl", "channels": {
            "stable": { "version": "1.10.0", "tag": "v1.10.0" },
            "alpha": { "version": "2.0.0-alpha.2", "tag": "v2.0.0-alpha.2" },
        } });
        let server = releases("1.10.0", Some(list)).await;

        let mut stable = updater(&server, dir.path(), Channel::Stable, "1.9.2");
        assert!(stable.check_for_latest_release().await.unwrap(), "1.10.0 was not seen as newer than 1.9.2");
        assert_eq!(stable.latest_version, Some(version("1.10.0")));

        let mut alpha = updater(&server, dir.path(), Channel::Alpha, "1.10.0");
        assert!(alpha.check_for_latest_release().await.unwrap());
        assert_eq!(alpha.latest_version, Some(version("2.0.0-alpha.2")));
        assert!(
            alpha
                .asset_url("v2.0.0-alpha.2")
                .contains("/releases/download/v2.0.0-alpha.2/kasl-v2.0.0-alpha.2-")
        );
    }

    /// Before the first early build there is no list, and once the major
    /// version is out it is the newest on both channels.
    #[tokio::test]
    async fn the_alpha_channel_gives_the_stable_release_where_that_is_newer() {
        let dir = tempfile::tempdir().unwrap();
        let server = releases("1.10.0", None).await;
        let mut alpha = updater(&server, dir.path(), Channel::Alpha, "1.9.2");
        assert!(alpha.check_for_latest_release().await.unwrap());
        assert_eq!(alpha.latest_version, Some(version("1.10.0")));

        let list = serde_json::json!({ "channels": { "stable": { "version": "2.0.0" }, "alpha": { "version": "2.0.0-alpha.9" } } });
        assert_eq!(newest_of(&list), Some(version("2.0.0")));
        assert_eq!(newest_of(&serde_json::json!({ "channels": {} })), None);
    }

    /// A machine that is offline asks once a day, not at every command.
    #[tokio::test]
    async fn a_check_that_got_no_answer_is_the_days_check_too() {
        let dir = tempfile::tempdir().unwrap();
        let server = wiremock::MockServer::start().await;
        let mut updater = updater(&server, dir.path(), Channel::Stable, "1.9.2");
        assert!(updater.is_check_due());
        assert!(updater.check_for_latest_release().await.is_err());
        assert!(!updater.is_check_due());
    }

    /// An archive cut short, one without kasl in it, and a kasl this machine
    /// cannot run leave everything as it was: both names, and the plugins.
    #[test]
    fn what_was_here_comes_back_when_the_new_version_does_not_work() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        let (kasl, plugin) = (exe("kasl"), exe("kasl-plugin-gitlab"));
        fs::create_dir(&install).unwrap();
        fs::write(install.join(&kasl), "old").unwrap();
        fs::write(install.join(&plugin), "old plugin").unwrap();
        crate::libs::alias::link(&install.join(&kasl), &install.join(exe("ka"))).unwrap();

        let whole = release_archive(temp.path(), &[(&kasl, "new"), (&plugin, "new plugin")]);
        let short = temp.path().join("short.tar.gz");
        fs::write(&short, &fs::read(&whole).unwrap()[..90]).unwrap();
        let other = TempDir::new().unwrap();
        let without = release_archive(other.path(), &[(&plugin, "new plugin")]);

        for running in [kasl.clone(), exe("ka")] {
            for (archive, starts) in [(&whole, false), (&short, true), (&without, true)] {
                let starts = |_: &Path| if starts { Ok(()) } else { Err(anyhow::anyhow!("not on this machine")) };
                let failed = Updater::swap_in(archive, &install, "kasl", &install.join(&running), starts);
                assert!(failed.is_err(), "{} as {running}", archive.display());
                for (name, holds) in [(&kasl, "old"), (&exe("ka"), "old"), (&plugin, "old plugin")] {
                    let now = fs::read_to_string(install.join(name)).unwrap_or_else(|error| panic!("{name} is gone: {error}"));
                    assert_eq!(now, holds, "{name} after {} as {running}", archive.display());
                }
                assert_eq!(fs::read_dir(&install).unwrap().count(), 3, "something was left behind");
            }
        }

        Updater::swap_in(&whole, &install, "kasl", &install.join(exe("ka")), |_| Ok(())).unwrap();
        for name in [&kasl, &exe("ka")] {
            assert_eq!(fs::read_to_string(install.join(name)).unwrap(), "new");
        }
    }

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use tempfile::TempDir;

    /// Builds an archive shaped like a real release asset: every entry sits
    /// under a `kasl-<tag>-<target>/` directory, next to LICENSE and README.
    fn release_archive(dir: &Path, files: &[(&str, &str)]) -> PathBuf {
        let path = dir.join("release.tar.gz");
        let encoder = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        let mut builder = tar::Builder::new(encoder);

        for (name, contents) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(contents.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder
                .append_data(&mut header, format!("kasl-v9.9.9-x86_64-pc-windows-msvc/{name}"), contents.as_bytes())
                .unwrap();
        }

        builder.into_inner().unwrap().finish().unwrap();
        path
    }

    fn exe(name: &str) -> String {
        format!("{}{}", name, env::consts::EXE_SUFFIX)
    }

    #[test]
    fn the_archive_directory_prefix_stays_out_of_the_installation() {
        // Field report, 14.08: every update left a `kasl-v1.2.0/` folder with
        // copies of LICENSE and README next to the binary, because non-binary
        // entries were unpacked under their in-archive path.
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();

        let archive = release_archive(temp.path(), &[(&exe("kasl"), "new"), ("LICENSE", "MIT"), ("README.md", "docs")]);

        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        let leftovers: Vec<_> = fs::read_dir(&install)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("kasl-v"))
            .collect();
        assert!(leftovers.is_empty(), "update left {leftovers:?} in the installation directory");
        assert!(!install.join("LICENSE").exists(), "LICENSE does not belong next to the binary");
        assert!(!install.join("README.md").exists(), "README does not belong next to the binary");
    }

    #[test]
    fn the_binary_is_replaced_and_the_old_one_kept_as_backup() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();

        let archive = release_archive(temp.path(), &[(&exe("kasl"), "new")]);
        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        assert_eq!(fs::read_to_string(install.join(exe("kasl"))).unwrap(), "new");
        assert_eq!(
            fs::read_to_string(install.join("kasl.bak")).unwrap(),
            "old",
            "the replaced binary must remain recoverable"
        );
    }

    /// An update must leave a directory where no name still holds the outgoing
    /// file.
    ///
    /// Found on a live stand, not by these tests: `ka` is a hard link to
    /// `kasl`, so when the update runs *as* `ka` both names are the same
    /// running image. Renaming `kasl` aside frees the name but not the file,
    /// the new binary lands as a fresh `kasl`, and `ka` keeps answering with
    /// the previous release - while the command reports success.
    ///
    /// The unit test can only state the invariant, since nothing here is a
    /// running image: after the swap, no `.bak` may share a file with a name
    /// the user calls.
    #[test]
    fn the_outgoing_file_is_not_left_under_a_live_name() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();
        crate::libs::alias::link(&install.join(exe("kasl")), &install.join(exe("ka"))).unwrap();

        let archive = release_archive(temp.path(), &[(&exe("kasl"), "new")]);
        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        assert_eq!(fs::read_to_string(install.join(exe("kasl"))).unwrap(), "new");
        // The alias still points at the old bytes here - relinking is the
        // caller's next step - but the backup must be a file of its own, not
        // the one `kasl` now names.
        assert_eq!(fs::read_to_string(install.join("kasl.bak")).unwrap(), "old");
    }

    /// The alias is a link now, so an update must not write a second binary
    /// where one is expected to be a link - even if a stale archive still
    /// carries `ka`, which every release before v1.8.1 did.
    #[test]
    fn an_update_never_unpacks_a_second_binary_for_the_alias() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();
        // A link, the way the installers create it.
        crate::libs::alias::link(&install.join(exe("kasl")), &install.join(exe("ka"))).unwrap();

        // An archive from before the change, still carrying both.
        let archive = release_archive(temp.path(), &[(&exe("kasl"), "new"), (&exe("ka"), "stale copy")]);
        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        assert_eq!(fs::read_to_string(install.join(exe("kasl"))).unwrap(), "new");
        assert_ne!(
            fs::read_to_string(install.join(exe("ka"))).unwrap(),
            "stale copy",
            "the archive's `ka` was unpacked over the link, which is what made it a second binary"
        );
    }

    /// `KASL_NO_ALIAS=1` at install time is a choice; an update must not
    /// quietly overturn it.
    #[test]
    fn an_absent_alias_is_not_installed_by_an_update() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();

        let archive = release_archive(temp.path(), &[(&exe("kasl"), "new"), (&exe("ka"), "new")]);
        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        assert!(!install.join(exe("ka")).exists(), "the update added an alias the user never installed");
    }

    /// The plugins in the box arrive and update with kasl, beside it - the
    /// same version the release was built with, never a second copy.
    #[test]
    fn an_update_replaces_the_bundled_plugins_beside_the_binary() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "old").unwrap();
        fs::write(install.join(exe("kasl-plugin-gitlab")), "old plugin").unwrap();

        let archive = release_archive(
            temp.path(),
            &[
                (&exe("kasl"), "new"),
                (&exe("kasl-plugin-gitlab"), "new plugin"),
                (&exe("kasl-plugin-notes"), "a plugin new in this release"),
                ("kasl-plugin-gitlab.md", "not a program"),
            ],
        );
        Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).unwrap();

        assert_eq!(fs::read_to_string(install.join(exe("kasl-plugin-gitlab"))).unwrap(), "new plugin");
        assert_eq!(fs::read_to_string(install.join("kasl-plugin-gitlab.bak")).unwrap(), "old plugin");
        assert!(install.join(exe("kasl-plugin-notes")).exists(), "a plugin that joined the box arrives too");
        assert!(!install.join("kasl-plugin-gitlab.md").exists(), "only programs are taken from the archive");
    }

    /// The box completed for an install an older updater left without it:
    /// the plugins arrive, the running binary is not touched.
    #[test]
    fn the_box_is_completed_without_touching_the_binary() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();
        fs::write(install.join(exe("kasl")), "running").unwrap();
        assert_eq!(missing_bundled_plugins(&install), BUNDLED_PLUGINS.to_vec());

        let archive = release_archive(temp.path(), &[(&exe("kasl"), "from the archive"), (&exe("kasl-plugin-gitlab"), "plugin")]);
        let installed = Updater::unpack_plugins(&archive, &install).unwrap();

        assert_eq!(installed, vec!["kasl-plugin-gitlab".to_string()]);
        assert_eq!(fs::read_to_string(install.join(exe("kasl"))).unwrap(), "running");
        assert!(!install.join("kasl.bak").exists(), "the binary was not replaced, so nothing was backed up");
        assert!(missing_bundled_plugins(&install).is_empty());
    }

    #[test]
    fn only_programs_the_installer_moved_aside_are_swept() {
        assert!(is_moved_aside(&format!("{}.old-1bde1a4e", exe("kasl"))));
        assert!(is_moved_aside(&format!("{}.old-1bde1a4e", exe("ka"))));
        assert!(is_moved_aside(&format!("{}.old-1bde1a4e", exe("kasl-plugin-gitlab"))));
        assert!(!is_moved_aside(&exe("kasl")), "the program itself");
        assert!(!is_moved_aside("notes.old-1bde1a4e"), "someone else's file");
        assert!(!is_moved_aside(&format!("{}.old-1bde1a4e", exe("kasl-server"))), "another program of the line");
    }

    #[test]
    fn a_bundled_plugin_is_a_program_with_the_prefix() {
        assert!(is_bundled_plugin(&exe("kasl-plugin-gitlab")));
        assert!(!is_bundled_plugin(&exe("kasl-plugin-")));
        assert!(!is_bundled_plugin(&exe("kasl")));
        assert!(!is_bundled_plugin("kasl-plugin-gitlab.md"));
        assert!(!is_bundled_plugin("LICENSE"));
    }

    #[test]
    fn an_archive_without_the_binary_fails_instead_of_reporting_success() {
        let temp = TempDir::new().unwrap();
        let install = temp.path().join("install");
        fs::create_dir(&install).unwrap();

        let archive = release_archive(temp.path(), &[("LICENSE", "MIT")]);
        assert!(Updater::swap_in(&archive, &install, "kasl", &install.join(exe("kasl")), |_| Ok(())).is_err());
    }
}
