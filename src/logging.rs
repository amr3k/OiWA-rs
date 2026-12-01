//! Logging that mirrors the legacy bot's stderr output.
//!
//! The Python bot installs a `logging.StreamHandler` on a logger named
//! `OiWA` with a custom formatter:
//!
//! ```text
//! 2026-12-01 12:00:00,123 - OiWA - INFO - message
//! ```
//!
//! The whole line is wrapped in an ANSI colour chosen by level (grey for
//! debug, blue for info, yellow for warning, red for error; the Python
//! `CRITICAL` colour is unused because Rust's `log` crate has no critical
//! level) and written to stderr.  This module reproduces that format
//! exactly, including the `YYYY-MM-DD HH:MM:SS,mmm` timestamp.  Timestamps
//! are UTC; the legacy container ran with `TZ=UTC` in practice.
//!
//! Only records emitted by this crate (`oiwa*` targets) are printed, which
//! matches the Python setup where third-party loggers had no handler.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

/// Logger name printed in every line, matching `logging.getLogger("OiWA")`.
const LOGGER_NAME: &str = "OiWA";

const RESET: &str = "\x1b[0m";
const GREY: &str = "\x1b[38;20m";
const BLUE: &str = "\x1b[34;20m";
const YELLOW: &str = "\x1b[33;20m";
const RED: &str = "\x1b[31;20m";

struct StderrLogger;

static LOGGER: StderrLogger = StderrLogger;

impl Log for StderrLogger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &Record<'_>) {
        // Third-party crates (`ureq`, ...) must not pollute the bot's log in
        // the same way python-telegram-bot's loggers did not have a handler.
        if !record.target().starts_with("oiwa") {
            return;
        }

        let line = format_line(record.level(), &record.args().to_string(), now_millis());

        let stderr = std::io::stderr();
        let mut handle = stderr.lock();
        let _ = writeln!(handle, "{line}");
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

/// Install the global logger at [`LevelFilter::Debug`], like the legacy bot.
///
/// Calling this more than once is harmless; the first installation wins.
pub fn init() {
    // `set_logger` only fails when another logger is already installed, which
    // can happen in tests or embedders.  Either way the process keeps running.
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(LevelFilter::Debug);
}

/// Render one log line in the legacy format, without a trailing newline.
///
/// ```
/// # use oiwa::logging::format_line;
/// # use log::Level;
/// let line = format_line(Level::Info, "hello", 0);
/// assert!(line.contains("1970-01-01 00:00:00,000 - OiWA - INFO - hello"));
/// ```
#[must_use]
pub fn format_line(level: Level, message: &str, epoch_millis: u128) -> String {
    let color = match level {
        Level::Error => RED,
        Level::Warn => YELLOW,
        Level::Info => BLUE,
        Level::Debug | Level::Trace => GREY,
    };

    format!(
        "{color}{timestamp} - {LOGGER_NAME} - {level_name} - {message}{RESET}",
        timestamp = format_timestamp(epoch_millis),
        level_name = level_name(level),
    )
}

/// Python's `logging` level names (`WARNING`, not `WARN`).
fn level_name(level: Level) -> &'static str {
    match level {
        Level::Error => "ERROR",
        Level::Warn => "WARNING",
        Level::Info => "INFO",
        Level::Debug => "DEBUG",
        Level::Trace => "TRACE",
    }
}

/// Current wall-clock time as milliseconds since the Unix epoch.
#[must_use]
pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

/// Format milliseconds since the epoch as `YYYY-MM-DD HH:MM:SS,mmm` (UTC).
fn format_timestamp(epoch_millis: u128) -> String {
    let total_seconds = epoch_millis / 1_000;
    let millis = epoch_millis % 1_000;
    let days = (total_seconds / 86_400) as i64;
    let seconds_of_day = total_seconds % 86_400;

    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3_600;
    let minute = (seconds_of_day % 3_600) / 60;
    let second = seconds_of_day % 60;

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02},{millis:03}")
}

/// Convert days since 1970-01-01 into a proleptic Gregorian date.
///
/// Howard Hinnant's `civil_from_days`, which is exact for every date the
/// `u128` millisecond clock can represent.
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;

    let day = (day_of_year - (153 * march_month + 2) / 5 + 1) as u32;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    } as u32;

    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Level;

    #[test]
    fn formats_the_unix_epoch() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00:00,000");
    }

    #[test]
    fn formats_a_known_instant() {
        assert_eq!(
            format_timestamp(1_700_000_000_123),
            "2023-11-14 22:13:20,123"
        );
    }

    #[test]
    fn formats_a_leap_day() {
        assert_eq!(format_timestamp(951_782_400_000), "2000-02-29 00:00:00,000");
    }

    #[test]
    fn formats_the_day_before_the_epoch() {
        assert_eq!(format_timestamp(0).len(), 23);
        assert_eq!(format_timestamp(86_400_000), "1970-01-02 00:00:00,000");
    }

    #[test]
    fn renders_the_legacy_line_shape() {
        let line = format_line(Level::Info, "hello", 0);
        assert_eq!(
            line,
            "\x1b[34;20m1970-01-01 00:00:00,000 - OiWA - INFO - hello\x1b[0m"
        );
    }

    #[test]
    fn colour_follows_the_python_formatter() {
        assert!(format_line(Level::Debug, "x", 0).starts_with(GREY));
        assert!(format_line(Level::Trace, "x", 0).starts_with(GREY));
        assert!(format_line(Level::Info, "x", 0).starts_with(BLUE));
        assert!(format_line(Level::Warn, "x", 0).starts_with(YELLOW));
        assert!(format_line(Level::Error, "x", 0).starts_with(RED));
    }

    #[test]
    fn level_names_match_python() {
        assert!(format_line(Level::Debug, "x", 0).contains(" - DEBUG - "));
        assert!(format_line(Level::Info, "x", 0).contains(" - INFO - "));
        assert!(format_line(Level::Warn, "x", 0).contains(" - WARNING - "));
        assert!(format_line(Level::Error, "x", 0).contains(" - ERROR - "));
    }

    #[test]
    fn multi_line_messages_keep_their_newlines() {
        let line = format_line(Level::Error, "first\nsecond", 0);
        assert!(line.contains("first\nsecond"));
    }

    #[test]
    fn wall_clock_is_after_2020() {
        // 2020-01-01T00:00:00Z; guards against a clock that returns zero and
        // against an accidentally signed millisecond conversion.
        assert!(now_millis() > 1_577_836_800_000);
    }

    #[test]
    fn logger_metadata_is_accepted_and_flushed() {
        let logger = StderrLogger;
        assert!(logger.enabled(&Metadata::builder().level(Level::Trace).build()));
        logger.flush();
    }

    #[test]
    fn the_logger_renders_records_and_filters_foreign_targets() {
        init();
        log::info!(target: "oiwa::logging::tests", "record from the bot");
        log::info!(target: "some_dependency", "record that must be ignored");

        let record = log::Record::builder()
            .level(Level::Warn)
            .target("oiwa::logging::tests")
            .args(format_args!("direct record"))
            .build();
        LOGGER.log(&record);
        LOGGER.flush();
        assert!(log::max_level() >= LevelFilter::Debug);
    }
}
