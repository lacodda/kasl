//! Resolves where application files live on each platform.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! use kasl::libs::data_storage::DataStorage;
//!
//! let storage = DataStorage::new();
//! let db_path = storage.get_path("kasl.db")?;
//! let config_path = storage.get_path("config.json")?;
//! # Ok(())
//! # }
//! ```

use anyhow::Result;
use serde::Deserialize;
use std::env::consts::OS;
use std::env::var;
use std::path::{Path, PathBuf};
use std::{fs, str};

// Include compile-time application metadata
include!(concat!(env!("OUT_DIR"), "/app_metadata.rs"));

/// `path` with a leading `~` read as the home directory, for the shells that
/// pass it through unexpanded (PowerShell does, to a program) and for the
/// configuration file, which no shell reads.
pub fn from_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix('~')
        && (rest.is_empty() || rest.starts_with(['/', '\\']))
        && let Some(home) = std::env::home_dir()
    {
        return home.join(rest.trim_start_matches(['/', '\\']));
    }
    PathBuf::from(path)
}

/// The application data directory, resolved once at construction.
#[derive(Deserialize, Clone)]
pub struct DataStorage {
    /// `{platform data dir}/{owner}/{app}`; files are resolved under it.
    base_path: PathBuf,
}

impl Default for DataStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl DataStorage {
    /// Picks the platform data directory and appends owner and app name
    /// (from compile-time metadata).
    ///
    /// `LOCALAPPDATA` on Windows, `~/Library/Application Support` on macOS,
    /// `~/.local/share` elsewhere; falls back to `.` when the environment
    /// variable is missing, so restricted environments still run. In a demo
    /// run (`kasl demo <command>`) it is the `demo` directory inside that one.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::libs::data_storage::DataStorage;
    ///
    /// let storage = DataStorage::new();
    /// let db_path = storage.get_path("kasl.db")?;
    /// println!("Database path: {:?}", db_path);
    /// # Ok(())
    /// # }
    /// ```
    pub fn new() -> Self {
        let base_path = match OS {
            "windows" => var("LOCALAPPDATA").unwrap_or_else(|_| ".".into()),
            "macos" => var("HOME").unwrap_or_else(|_| ".".into()) + "/Library/Application Support",
            _ => var("HOME").unwrap_or_else(|_| ".".into()) + "/.local/share",
        };

        let base_path = Path::new(&base_path).join(APP_METADATA_OWNER).join(APP_METADATA_NAME);
        // A demo run has a data directory of its own inside the real one, so
        // every file kasl resolves - the database, the config, the watcher's
        // lock - is the demo's, and none of the person's own is in reach.
        let base_path = if crate::libs::demo::active() {
            base_path.join(crate::libs::demo::DIR)
        } else {
            base_path
        };

        Self { base_path }
    }

    /// The data directory itself, whether or not it exists yet.
    pub fn base(&self) -> &Path {
        &self.base_path
    }

    /// Returns the full path for `file_name` inside the data directory,
    /// creating the directory tree on first use.
    ///
    /// ```rust,no_run
    /// # fn main() -> anyhow::Result<()> {
    /// use kasl::libs::data_storage::DataStorage;
    ///
    /// let storage = DataStorage::new();
    ///
    /// let db_path = storage.get_path("kasl.db")?;
    /// // /home/user/.local/share/lacodda/kasl/kasl.db (Linux)
    /// // C:\Users\User\AppData\Local\lacodda\kasl\kasl.db (Windows)
    ///
    /// let config_path = storage.get_path("config.json")?;
    /// let session_path = storage.get_path(".jira_session_id")?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn get_path(&self, file_name: &str) -> Result<PathBuf> {
        #[cfg(debug_assertions)]
        if is_a_test(&std::env::current_exe().unwrap_or_default()) {
            keep_tests_out(&self.base_path, &std::env::temp_dir());
        }
        if !self.base_path.exists() {
            fs::create_dir_all(&self.base_path)?;
        }
        Ok(self.base_path.join(file_name))
    }
}

/// Whether a program is one of cargo's test programs, by the hash it puts
/// after their names and not after `kasl`.
#[cfg(debug_assertions)]
fn is_a_test(program: &Path) -> bool {
    let name = program.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
    name.rsplit_once('-')
        .is_some_and(|(_, hash)| hash.len() == 16 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// Stops a test that was given no data directory of its own.
///
/// A test that opens the database reads `LOCALAPPDATA` or `HOME` as every run
/// does, and one that forgot to set it was at the record of whoever ran it.
#[cfg(debug_assertions)]
fn keep_tests_out(base: &Path, temp: &Path) {
    assert!(
        base.starts_with(temp),
        "this test would open the data directory of whoever runs it: point LOCALAPPDATA and HOME at a `TempDir` first"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_is_told_from_the_program() {
        assert!(is_a_test(&std::env::current_exe().unwrap()));
        assert!(is_a_test(Path::new("target/debug/deps/mcp-46c82caabfdabf5d.exe")));
        for program in ["target/debug/kasl.exe", "bin/kasl", "bin/kasl-plugin-gitlab"] {
            assert!(!is_a_test(Path::new(program)), "{program}");
        }
    }

    #[test]
    #[should_panic(expected = "data directory of whoever runs it")]
    fn a_test_without_a_directory_of_its_own_is_stopped() {
        keep_tests_out(Path::new("/home/ada/.local/share/lacodda/kasl"), Path::new("/tmp"));
    }

    #[test]
    fn a_test_in_a_temporary_directory_goes_on() {
        keep_tests_out(Path::new("/tmp/one/lacodda/kasl"), Path::new("/tmp"));
    }
}
