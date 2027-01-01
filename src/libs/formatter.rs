//! Time duration formatting utilities for user-friendly display.
//!
//! Provides formatting functions and types for converting time durations into
//! human-readable string representations used throughout the application.
//!
//! ## Usage
//!
//! ```rust
//! use kasl::libs::formatter::{format_duration, FormattedEvent};
//! use chrono::Duration;
//!
//! let duration = Duration::hours(2) + Duration::minutes(30);
//! let formatted = format_duration(&duration);
//! assert_eq!(formatted, "02:30");
//! ```

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Represents a formatted time-based event for display purposes.
///
/// ## Examples
///
/// ```rust
/// use kasl::libs::formatter::FormattedEvent;
///
/// // Work interval representation
/// let interval = FormattedEvent {
///     id: 1,
///     start: "09:00".to_string(),
///     end: "12:00".to_string(),
///     duration: "03:00".to_string(),
/// };
///
/// // Pause representation
/// let pause = FormattedEvent {
///     id: 2,
///     start: "12:00".to_string(),
///     end: "12:30".to_string(),
///     duration: "00:30".to_string(),
/// };
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormattedEvent {
    /// The sequential identifier of the event.
    ///
    /// Used for ordering events chronologically and providing reference
    /// numbers in display tables. Typically starts from 1 and increments
    /// for each event in a sequence.
    pub id: i32,

    /// The formatted start time (e.g., "09:00", "14:30").
    ///
    /// Represents when the event began, typically formatted as "HH:MM"
    /// in 24-hour format. For work intervals, this is when work started.
    /// For pauses, this is when the break began.
    pub start: String,

    /// The formatted end time (e.g., "17:00", "15:15").
    ///
    /// Represents when the event ended, typically formatted as "HH:MM"
    /// in 24-hour format. May be "-" or empty if the event is ongoing
    /// or has no defined end time.
    pub end: String,

    /// The formatted duration (e.g., "08:00", "00:45").
    ///
    /// Represents the total length of the event, formatted as "HH:MM".
    /// This is calculated from the difference between start and end times.
    /// May be "--:--" if the duration cannot be determined.
    pub duration: String,
}

/// Formats a chrono::Duration into a standardized "HH:MM" string.
///
/// # Examples
///
/// ```rust
/// use kasl::libs::formatter::format_duration;
/// use chrono::Duration;
///
/// // Standard durations
/// assert_eq!(format_duration(&Duration::hours(8)), "08:00");
/// assert_eq!(format_duration(&Duration::minutes(90)), "01:30");
/// assert_eq!(format_duration(&Duration::minutes(45)), "00:45");
///
/// // Edge cases
/// assert_eq!(format_duration(&Duration::zero()), "00:00");
/// assert_eq!(format_duration(&Duration::hours(-1)), "00:00");
/// assert_eq!(format_duration(&Duration::hours(24)), "24:00");
/// ```
pub fn format_duration(duration: &Duration) -> String {
    // Extract hours and minutes from the duration
    let hours = duration.num_hours();
    let mins = duration.num_minutes() % 60;

    // Ensure we don't display negative durations by clamping to zero
    // This handles edge cases where calculations might result in negative values
    format!("{:02}:{:02}", hours.max(0), mins.max(0))
}

/// Formats a duration in words a status bar or a sentence can carry: `6h 40m`, `8h`, `45m`.
///
/// Tables keep [`format_duration`]'s `HH:MM`, which lines up in a column;
/// a line of prose or a prompt segment reads a span, and `06:40` there reads
/// as a time of day. Negative durations read as `0m`.
///
/// ```rust
/// use kasl::libs::formatter::format_span;
/// use chrono::Duration;
///
/// assert_eq!(format_span(&(Duration::hours(6) + Duration::minutes(40))), "6h 40m");
/// assert_eq!(format_span(&Duration::hours(8)), "8h");
/// assert_eq!(format_span(&Duration::minutes(45)), "45m");
/// assert_eq!(format_span(&Duration::seconds(30)), "0m");
/// ```
pub fn format_span(duration: &Duration) -> String {
    let minutes = duration.num_minutes().max(0);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

/// A run of days as a heading has it: `November 9-15, 2026`,
/// `October 26 - November 1, 2026`, `December 29, 2025 - January 4, 2026`.
pub fn date_range(from: NaiveDate, to: NaiveDate) -> String {
    if from.year() != to.year() {
        format!("{} - {}", from.format("%B %-d, %Y"), to.format("%B %-d, %Y"))
    } else if from.month() != to.month() {
        format!("{} - {}, {}", from.format("%B %-d"), to.format("%B %-d"), to.year())
    } else {
        format!("{}-{}, {}", from.format("%B %-d"), to.day(), to.year())
    }
}

/// Returns the current terminal width in columns, or `100` when unknown.
pub fn terminal_cols() -> usize {
    terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .filter(|&cols| cols > 0)
        .unwrap_or(100)
}

/// Truncates `s` to at most `max_width` display columns, appending `…` when cut.
///
/// Uses Unicode display width so Cyrillic and ASCII share the same budget.
pub fn truncate_to_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    if s.width() <= max_width {
        return s.to_string();
    }

    const ELLIPSIS: &str = "…";
    let ellipsis_width = ELLIPSIS.width();
    if max_width <= ellipsis_width {
        return ELLIPSIS.chars().take(max_width).collect();
    }

    let target = max_width - ellipsis_width;
    let mut used = 0;
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        let ch_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + ch_width > target {
            break;
        }
        used += ch_width;
        end = idx + ch.len_utf8();
    }

    format!("{}{}", &s[..end], ELLIPSIS)
}

/// Parses `YYYY-MM-DD`, `today`, `yesterday` or `tomorrow`, in any case, into a date.
///
/// The shared parser behind every argument that is a day.
pub fn parse_date(date_str: &str) -> anyhow::Result<chrono::NaiveDate> {
    let today = chrono::Local::now().date_naive();
    match date_str.trim().to_lowercase().as_str() {
        "today" => Ok(today),
        "yesterday" => Ok(today - chrono::Days::new(1)),
        "tomorrow" => Ok(today + chrono::Days::new(1)),
        text => chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map_err(|_| anyhow::anyhow!("'{date_str}' is not a day; write it as 2026-11-12, or today, yesterday, tomorrow")),
    }
}

/// Wraps text to a display width, breaking between words.
///
/// The counterpart to [`truncate_to_width`], and the choice between them is
/// about what the column is for. A list of many rows is scanned, so a long
/// summary is cut and the eye moves on; a sentence the user asked to read is
/// ruined by being cut, so it wraps instead.
///
/// Width is display width, not bytes, so CJK and fullwidth text wrap where
/// they look like they should. A single word longer than the budget is broken
/// rather than allowed to overflow the column.
pub fn wrap_to_width(s: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }

    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_width = 0;

    for word in s.split_whitespace() {
        let word_width = word.width();

        // A word that cannot fit on any line is broken across lines; leaving
        // it whole would push the column past the terminal.
        if word_width > max_width {
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            let mut chunk = String::new();
            let mut chunk_width = 0;
            for c in word.chars() {
                let c_width = c.width().unwrap_or(0);
                if chunk_width + c_width > max_width {
                    lines.push(std::mem::take(&mut chunk));
                    chunk_width = 0;
                }
                chunk.push(c);
                chunk_width += c_width;
            }
            line = chunk;
            line_width = chunk_width;
            continue;
        }

        let needed = if line.is_empty() { word_width } else { line_width + 1 + word_width };
        if needed > max_width {
            lines.push(std::mem::take(&mut line));
            line_width = 0;
        }
        if !line.is_empty() {
            line.push(' ');
            line_width += 1;
        }
        line.push_str(word);
        line_width += word_width;
    }

    if !line.is_empty() {
        lines.push(line);
    }
    lines.join("\n")
}

/// A file size the way a person reads it: `42 KB`, `1.4 MB`.
pub fn format_size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_leaves_short_strings_unchanged() {
        assert_eq!(truncate_to_width("hello", 10), "hello");
        assert_eq!(truncate_to_width("task name", 20), "task name");
    }

    #[test]
    fn truncate_ascii_adds_ellipsis_within_budget() {
        let truncated = truncate_to_width("abcdefghij", 7);
        assert_eq!(truncated, "abcdef…");
        assert_eq!(truncated.width(), 7);
    }

    #[test]
    fn truncate_fullwidth_respects_display_width() {
        // Fullwidth letters have display width 2 each
        let truncated = truncate_to_width("ＡＢＣＤＥＦ", 7);
        assert_eq!(truncated, "ＡＢＣ…");
        assert_eq!(truncated.width(), 7);
    }

    #[test]
    fn truncate_zero_width_returns_empty() {
        assert_eq!(truncate_to_width("hello", 0), "");
    }

    #[test]
    fn wrap_breaks_between_words_and_keeps_every_one() {
        let wrapped = wrap_to_width("the list is ordered by it, highest first", 12);
        for line in wrapped.lines() {
            assert!(line.width() <= 12, "line over budget: {line:?}");
        }
        // Wrapping is not truncation: nothing may be dropped.
        assert_eq!(
            wrapped.split_whitespace().collect::<Vec<_>>(),
            "the list is ordered by it, highest first".split_whitespace().collect::<Vec<_>>()
        );
    }

    #[test]
    fn wrap_breaks_a_word_too_long_to_fit() {
        // Left whole it would overflow the column and break the table.
        let wrapped = wrap_to_width("supercalifragilistic", 6);
        for line in wrapped.lines() {
            assert!(line.width() <= 6, "line over budget: {line:?}");
        }
        assert_eq!(wrapped.replace('\n', ""), "supercalifragilistic");
    }

    #[test]
    fn wrap_respects_display_width() {
        // Fullwidth letters are two columns each, so three fit in six.
        let wrapped = wrap_to_width("ＡＢＣ ＤＥＦ", 6);
        assert_eq!(wrapped, "ＡＢＣ\nＤＥＦ");
        for line in wrapped.lines() {
            assert!(line.width() <= 6);
        }
    }

    #[test]
    fn wrap_zero_width_returns_empty() {
        assert_eq!(wrap_to_width("hello", 0), "");
    }
}
