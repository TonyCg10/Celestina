//! The clock at the top of every output (greeter design §5.2, "Clock").
//!
//! The lock gets its UTC offset from the shell and the shell from `date`; the
//! greeter has no shell beside it, so it asks `date` itself: at start and once
//! an hour (daylight saving), on a worker. This file holds the crate's only
//! child process: a fixed absolute path, one fixed argument, an empty
//! environment, no input, at most [`OUTPUT_MAX`] bytes of output read and
//! [`CHILD_BOUND`] to finish. Whatever goes wrong, the answer is "no offset"
//! and the clock is not drawn.
//!
//! The rest is arithmetic: the offset's text to seconds, and a Unix time plus
//! an offset to the weekday, the day, the month and the time of day. No
//! calendar crate: the proleptic Gregorian calendar fits in a few lines and
//! has tests.
#![forbid(unsafe_code)]

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::copy;
use crate::view::ClockText;

/// How often the offset is asked for again.
pub const REFRESH: Duration = Duration::from_secs(3600);
/// How long the child may take before it is killed.
pub const CHILD_BOUND: Duration = Duration::from_secs(2);
/// The most bytes of the child's output that are read; the answer has five
/// and a newline.
const OUTPUT_MAX: u64 = 16;
/// How often the child is looked at while it runs.
const POLL: Duration = Duration::from_millis(10);
/// The largest hour an offset may name; real zones span -12 to +14.
const MAX_HOURS: i32 = 15;
/// A frame asked for "at the next minute" lands this much after it, so the
/// time it formats is already the new one.
const MINUTE_SLACK: Duration = Duration::from_millis(20);

const DAY: i64 = 86_400;

/// The seconds east of UTC that `text` names, in the form `date` prints for
/// `%z`: a sign, two digits of hours and two of minutes, and at most one
/// newline after them. Anything else is `None`.
#[must_use]
pub fn parse_utc_offset(text: &str) -> Option<i32> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let bytes = text.as_bytes();
    let [sign, digits @ ..] = bytes else {
        return None;
    };
    if digits.len() != 4 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let sign = match sign {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let pair = |tens: u8, units: u8| i32::from(tens - b'0') * 10 + i32::from(units - b'0');
    let (hours, minutes) = (pair(digits[0], digits[1]), pair(digits[2], digits[3]));
    if hours > MAX_HOURS || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3600 + minutes * 60))
}

/// A moment as the clock shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Civil {
    /// Sunday is 0.
    pub weekday: u8,
    /// 1 to 31.
    pub day: u8,
    /// January is 1.
    pub month: u8,
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
}

/// The local date and time of day of `unix` seconds since the epoch, `offset`
/// seconds east of UTC. The days-to-date step is the usual one over 400-year
/// eras that start on a first of March, so a leap day is the last day of its
/// year and needs no special case.
#[must_use]
pub fn civil(unix: i64, offset: i32) -> Civil {
    let local = unix.saturating_add(i64::from(offset));
    let (days, seconds) = (local.div_euclid(DAY), local.rem_euclid(DAY));
    // The first of January of 1970 was a Thursday.
    let weekday = (days.rem_euclid(7) + 4) % 7;
    // Days since the first of March of year 0.
    let shifted = days.saturating_add(719_468);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // Months counted from March.
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let small = |value: i64| u8::try_from(value).unwrap_or(0);
    Civil {
        weekday: small(weekday),
        day: small(day),
        month: small(month),
        hour: small(seconds / 3600),
        minute: small(seconds % 3600 / 60),
    }
}

/// The clock's two lines at `now`, `offset` seconds east of UTC: the time as
/// `HH:MM` on 24 hours and the date in the screen's words.
#[must_use]
pub fn text(now: SystemTime, offset: i32) -> ClockText {
    let unix = match now.duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
        // A clock set before 1970: count backwards.
        Err(before) => -i64::try_from(before.duration().as_secs()).unwrap_or(i64::MAX),
    };
    let at = civil(unix, offset);
    ClockText {
        time: format!("{:02}:{:02}", at.hour, at.minute),
        date: copy::date(at.weekday, at.day, at.month),
    }
}

/// How long after `now` the minute changes, plus a little so a frame drawn
/// then already shows it. Offsets are whole minutes, so UTC's minute is
/// everyone's.
#[must_use]
pub fn until_next_minute(now: SystemTime) -> Duration {
    let minute = Duration::from_secs(60);
    let into = now
        .duration_since(UNIX_EPOCH)
        .map_or(Duration::ZERO, |since| {
            Duration::new(since.as_secs() % 60, since.subsec_nanos())
        });
    minute.saturating_sub(into) + MINUTE_SLACK
}

/// Asks `date` for the offset now. `None` when it is not there, does not end
/// in [`CHILD_BOUND`], fails, or prints something that is not an offset.
#[must_use]
pub fn query() -> Option<i32> {
    let spawned = Command::new("/usr/bin/date")
        .arg("+%z")
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(error) => {
            tracing::warn!(%error, "the clock's offset was not asked for");
            return None;
        }
    };
    // The answer is a handful of bytes, far under a pipe's room, so the child
    // never waits for a reader: it is read after it ended.
    let deadline = Instant::now() + CHILD_BOUND;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            Ok(None) | Err(_) => break None,
        }
    };
    let Some(status) = status else {
        // By the handle, never by name; then reaped.
        let _ = child.kill();
        let _ = child.wait();
        tracing::warn!("the clock's offset did not arrive in time");
        return None;
    };
    if !status.success() {
        tracing::warn!(%status, "the clock's offset was refused");
        return None;
    }
    let mut answer = String::new();
    child
        .stdout
        .take()?
        .take(OUTPUT_MAX)
        .read_to_string(&mut answer)
        .ok()?;
    let offset = parse_utc_offset(&answer);
    if offset.is_none() {
        tracing::warn!("the clock's offset was not understood");
    }
    offset
}

/// The clock's worker; dropping it ends the thread.
#[derive(Debug)]
pub struct Worker {
    _stop: Sender<()>,
}

/// Starts the worker: `report` is called on its thread with the offset at
/// start and every [`REFRESH`] after it (`None`: draw no clock). It must only
/// post to the loop.
///
/// # Errors
///
/// The failure to start the thread; the screen then has no clock.
pub fn spawn(report: impl Fn(Option<i32>) + Send + 'static) -> std::io::Result<Worker> {
    let (stop, stopped) = mpsc::channel::<()>();
    thread::Builder::new()
        .name("clock".to_owned())
        .spawn(move || loop {
            report(query());
            match stopped.recv_timeout(REFRESH) {
                Err(RecvTimeoutError::Timeout) => {}
                Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            }
        })?;
    Ok(Worker { _stop: stop })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_utc_offset() {
        assert_eq!(super::parse_utc_offset("+0100"), Some(3600));
        assert_eq!(super::parse_utc_offset("-0330"), Some(-12_600));
        assert_eq!(super::parse_utc_offset("+0000"), Some(0));
        assert_eq!(super::parse_utc_offset("+1400"), Some(50_400));
        // What the child really prints.
        assert_eq!(super::parse_utc_offset("+0200\n"), Some(7200));
        for garbage in [
            "",
            "\n",
            "0100",
            "+01:00",
            "+010",
            "+01000",
            "+0160",
            "+1600",
            "+9999",
            "+01a0",
            " +0100",
            "+0100\n\n",
            "+0100 ",
            "UTC",
            "+\u{0661}\u{0662}00",
        ] {
            assert_eq!(super::parse_utc_offset(garbage), None, "{garbage:?}");
        }
    }

    fn at(weekday: u8, day: u8, month: u8, hour: u8, minute: u8) -> Civil {
        Civil {
            weekday,
            day,
            month,
            hour,
            minute,
        }
    }

    #[test]
    fn a_unix_time_becomes_the_weekday_the_date_and_the_time_of_day() {
        // The epoch, a Thursday.
        assert_eq!(civil(0, 0), at(4, 1, 1, 0, 0));
        // One second before it, and a zone west of it.
        assert_eq!(civil(-1, 0), at(3, 31, 12, 23, 59));
        assert_eq!(civil(0, -12_600), at(3, 31, 12, 20, 30));
        // 2000-01-01 00:00 UTC, a Saturday.
        assert_eq!(civil(946_684_800, 0), at(6, 1, 1, 0, 0));
        // 2024-02-29 12:34 UTC, a Thursday: the leap day.
        assert_eq!(civil(1_709_210_040, 0), at(4, 29, 2, 12, 34));
        // 2024-02-29 23:30 UTC is already the first of March one hour east.
        assert_eq!(civil(1_709_249_400, 3600), at(5, 1, 3, 0, 30));
        // 2100 is not a leap year: 2100-02-28 23:59 UTC, then a minute on.
        assert_eq!(civil(4_107_542_340, 0), at(0, 28, 2, 23, 59));
        assert_eq!(civil(4_107_542_400, 0), at(1, 1, 3, 0, 0));
        // 2026-12-01 21:07 in Madrid (UTC+1), a Tuesday.
        assert_eq!(civil(1_796_155_620, 3600), at(2, 1, 12, 21, 7));
        // The last day of a year and the first of the next.
        assert_eq!(civil(1_798_761_599, 0), at(4, 31, 12, 23, 59));
        assert_eq!(civil(1_798_761_600, 0), at(5, 1, 1, 0, 0));
    }

    #[test]
    fn every_day_of_four_centuries_follows_the_one_before() {
        // One whole era of the calendar from 1970: the weekday advances by
        // one, and the date either advances by one day or starts a month.
        let mut before = civil(0, 0);
        let mut months = 0u32;
        for day in 1..=146_097_i64 {
            let now = civil(day * DAY, 0);
            assert_eq!(now.weekday, (before.weekday + 1) % 7, "day {day}");
            if now.day == 1 {
                assert_eq!(now.month, before.month % 12 + 1, "day {day}");
                assert!((28..=31).contains(&before.day), "day {day}");
                months += 1;
            } else {
                assert_eq!((now.day, now.month), (before.day + 1, before.month));
            }
            before = now;
        }
        assert_eq!(months, 400 * 12);
        // An era later the calendar repeats, weekday included.
        assert_eq!(before, civil(0, 0));
    }

    #[test]
    fn the_clock_text_is_24_hours_and_the_date_in_words() {
        let now = UNIX_EPOCH + Duration::from_secs(1_796_155_620);
        let text = text(now, 3600);
        assert_eq!(text.time, "21:07");
        assert_eq!(text.date, copy::date(2, 1, 12));
        let morning = super::text(UNIX_EPOCH + Duration::from_secs(9 * 3600 + 5 * 60), 0);
        assert_eq!(morning.time, "09:05");
    }

    #[test]
    fn the_next_minute_is_never_more_than_a_minute_away() {
        let at = |secs: u64, nanos: u32| UNIX_EPOCH + Duration::new(secs, nanos);
        assert_eq!(
            until_next_minute(at(120, 0)),
            Duration::from_secs(60) + MINUTE_SLACK
        );
        assert_eq!(
            until_next_minute(at(179, 500_000_000)),
            Duration::from_millis(500) + MINUTE_SLACK
        );
        assert_eq!(
            until_next_minute(at(150, 0)),
            Duration::from_secs(30) + MINUTE_SLACK
        );
    }

    #[test]
    fn the_real_date_answers_an_offset_within_a_day_or_nothing() {
        // The machine's own `date`: whatever it says, it is an offset a zone
        // can have, or the clock is simply not drawn.
        let started = Instant::now();
        if let Some(offset) = query() {
            assert!(offset.abs() <= MAX_HOURS * 3600 + 59 * 60);
            assert_eq!(offset % 60, 0);
        }
        assert!(started.elapsed() < CHILD_BOUND + Duration::from_secs(1));
    }
}
