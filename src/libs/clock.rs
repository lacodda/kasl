//! Time that goes on while the machine is asleep.
//!
//! `std::time::Instant` does not say whether it counts a suspended machine,
//! and the systems differ: on Linux and macOS it stands still. The watcher
//! measures how long nobody has touched the keyboard, and a closed lid is
//! exactly that, so it reads a clock that is documented to count sleep.

use chrono::{Local, NaiveDateTime, TimeDelta};
use std::time::Duration;

/// How long the machine has been up, sleep included.
///
/// ```rust
/// use kasl::libs::clock::since_boot;
///
/// let before = since_boot();
/// assert!(since_boot() >= before);
/// ```
#[cfg(windows)]
pub fn since_boot() -> Duration {
    // SAFETY: takes nothing and only reads a counter.
    Duration::from_millis(unsafe { winapi::um::sysinfoapi::GetTickCount64() })
}

/// How long the machine has been up, sleep included.
///
/// ```rust
/// use kasl::libs::clock::since_boot;
///
/// let before = since_boot();
/// assert!(since_boot() >= before);
/// ```
#[cfg(unix)]
pub fn since_boot() -> Duration {
    use nix::time::{ClockId, clock_gettime};

    // The monotonic clock of macOS counts sleep; the one of Linux does not,
    // and `CLOCK_BOOTTIME` is the same clock with sleep in it.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const CLOCK: ClockId = ClockId::CLOCK_BOOTTIME;
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    const CLOCK: ClockId = ClockId::CLOCK_MONOTONIC;

    clock_gettime(CLOCK).map(Duration::from).unwrap_or_default()
}

/// One moment on both clocks: the one that measures and the one on the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// [`since_boot`] at that moment.
    pub counted: Duration,
    /// The local time at that moment.
    pub local: NaiveDateTime,
}

impl Moment {
    /// This moment.
    pub fn now() -> Self {
        Self {
            counted: since_boot(),
            local: Local::now().naive_local(),
        }
    }

    /// An earlier moment of which only the count is known, on the wall clock
    /// as this moment reads it.
    pub fn earlier(self, counted: Duration) -> Self {
        let ago = self.counted.saturating_sub(counted);
        Self {
            counted,
            local: self.local - TimeDelta::from_std(ago).unwrap_or_default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn the_clock_measures_time() {
        let before = since_boot();
        std::thread::sleep(Duration::from_millis(60));
        let passed = since_boot() - before;
        // Windows steps this clock by up to 16 ms.
        assert!(passed >= Duration::from_millis(40), "{passed:?}");
        assert!(passed < Duration::from_secs(20), "{passed:?}");
    }

    #[test]
    fn an_earlier_moment_is_told_by_the_count() {
        let noon = NaiveDate::from_ymd_opt(2026, 3, 2).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let now = Moment {
            counted: Duration::from_secs(1000),
            local: noon,
        };
        assert_eq!(now.earlier(Duration::from_secs(940)).local, noon - TimeDelta::seconds(60));
        // Counted a hair after `now` was taken: never later than it.
        assert_eq!(now.earlier(Duration::from_secs(1001)).local, noon);
    }
}
