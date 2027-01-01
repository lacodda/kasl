//! Starting a program that outlives the command, and owes it nothing.
//!
//! Whoever reads the output of `kasl watch` - a shell's pipe, a CI step, the
//! caller of an installer - waits until everyone who holds that output has let
//! go of it. A watcher runs until logout, so it must hold none of it, and not
//! only as its own stdout: a process is given every handle its starter could
//! pass on, the ones it has no name for among them.
//!
//! It starts in the data directory rather than the caller's, which it would
//! otherwise keep from being removed for as long as it runs.
//!
//! ```rust,no_run
//! # fn main() -> anyhow::Result<()> {
//! let mut child = kasl::libs::detached::start(&std::env::current_exe()?, "--daemon-run")?;
//! println!("{} {}", child.id(), child.has_ended());
//! # Ok(())
//! # }
//! ```

use crate::libs::data_storage::DataStorage;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub use platform::Detached;

/// Starts `exe` with one argument, apart from this process.
pub fn start(exe: &Path, argument: &str) -> Result<Detached> {
    platform::start(exe, argument, &directory()?).with_context(|| format!("cannot start {}", exe.display()))
}

/// Where it runs: kasl's own directory, made if it is not there.
///
/// Without a home kasl keeps its files under the current directory, and then
/// so must what it starts: from anywhere else it would look for them elsewhere.
fn directory() -> Result<PathBuf> {
    let directory = DataStorage::new().base().to_path_buf();
    if directory.is_relative() {
        return Ok(std::env::current_dir()?);
    }
    std::fs::create_dir_all(&directory)?;
    Ok(directory)
}

#[cfg(windows)]
mod platform {
    use anyhow::Result;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use winapi::shared::winerror::WAIT_TIMEOUT;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::{CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    use winapi::um::synchapi::WaitForSingleObject;
    use winapi::um::winbase::CREATE_NO_WINDOW;
    use winapi::um::winnt::HANDLE;

    /// A process started apart; dropping this leaves it running.
    pub struct Detached {
        id: u32,
        process: HANDLE,
    }

    impl Detached {
        pub fn id(&self) -> u32 {
            self.id
        }

        pub fn has_ended(&mut self) -> bool {
            // SAFETY: the handle is open until the drop.
            unsafe { WaitForSingleObject(self.process, 0) != WAIT_TIMEOUT }
        }
    }

    impl Drop for Detached {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateProcessW and is closed once.
            unsafe { CloseHandle(self.process) };
        }
    }

    /// `std::process::Command` always asks Windows to pass on everything that
    /// can be passed on, so this does not go through it. Taking the mark off
    /// our own stdio first is not enough: a process started with its output
    /// redirected carries the pipe under a second handle, which it inherited
    /// and has no name for.
    pub(super) fn start(exe: &Path, argument: &str, directory: &Path) -> Result<Detached> {
        let wide = |text: &std::ffi::OsStr| -> Vec<u16> { text.encode_wide().chain(std::iter::once(0)).collect() };
        // A path holds no quotes, and the arguments are kasl's own words.
        let mut line = std::ffi::OsString::from("\"");
        line.push(exe);
        line.push(format!("\" {argument}"));
        let (program, mut line, directory) = (wide(exe.as_os_str()), wide(&line), wide(directory.as_os_str()));
        // SAFETY: both structures are plain data that zeroes are valid for.
        // The strings are terminated, the command line is writable as the call
        // requires, and they outlive it.
        unsafe {
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = size_of::<STARTUPINFOW>() as u32;
            let mut started: PROCESS_INFORMATION = std::mem::zeroed();
            let pass_nothing_on = 0;
            if CreateProcessW(
                program.as_ptr(),
                line.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                pass_nothing_on,
                CREATE_NO_WINDOW,
                std::ptr::null_mut(),
                directory.as_ptr(),
                &mut startup,
                &mut started,
            ) == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
            CloseHandle(started.hThread);
            Ok(Detached {
                id: started.dwProcessId,
                process: started.hProcess,
            })
        }
    }
}

#[cfg(unix)]
mod platform {
    use anyhow::Result;
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{Child, Command, Stdio};

    /// How far descriptors are looked through: a shell or a wrapper hands on
    /// the first few.
    const DESCRIPTORS: i32 = 1024;

    /// A process started apart; dropping this leaves it running.
    pub struct Detached(Child);

    impl Detached {
        pub fn id(&self) -> u32 {
            self.0.id()
        }

        pub fn has_ended(&mut self) -> bool {
            !matches!(self.0.try_wait(), Ok(None))
        }
    }

    pub(super) fn start(exe: &Path, argument: &str, directory: &Path) -> Result<Detached> {
        let mut command = Command::new(exe);
        command
            .arg(argument)
            .current_dir(directory)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: setsid and fcntl are async-signal-safe and touch no shared
        // state, which is all pre_exec requires between fork and exec.
        unsafe {
            command.pre_exec(|| {
                // Out of the caller's session, so that its end is not ours.
                nix::unistd::setsid()?;
                // Whatever else the caller had open - the lock of a `flock`
                // wrapper, a pipe of a script - closes at the exec. One that
                // is not open answers with an error, which is as good.
                for descriptor in 3..DESCRIPTORS {
                    nix::libc::fcntl(descriptor, nix::libc::F_SETFD, nix::libc::FD_CLOEXEC);
                }
                Ok(())
            });
        }
        Ok(Detached(command.spawn()?))
    }
}
