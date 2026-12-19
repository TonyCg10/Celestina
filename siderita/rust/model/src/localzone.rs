//! The machine's time zone, answered for the window's dates and, later, for
//! the archive domain.
//!
//! A zip's dates carry no zone, so `siderita-archive` asks its caller which one
//! to write and read them in (`siderita_archive::Zone`). That answer is not a
//! domain rule: it lives in `TZ`, in the zone database and in the C library, so
//! it is the application that gives it — here, and once.
//!
//! The offset is asked per instant, and answered per instant: `date` resolves
//! summer time for the date being converted, so a file stamped in January is
//! not dated with July's offset. It runs a child process, so it is called off
//! the window's loop.

use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// The zone the desktop session is running in.
pub struct LocalZone;

impl LocalZone {
    /// Seconds east of UTC at `time`; UTC when no zone can be read, which is
    /// what the archive domain falls back to on its own.
    pub fn offset_at(&self, time: SystemTime) -> i32 {
        let seconds = match time.duration_since(UNIX_EPOCH) {
            Ok(elapsed) => elapsed.as_secs() as i64,
            // Before the epoch: still a valid instant for `date`, and a zip
            // cannot hold such a date anyway.
            Err(before) => -(before.duration().as_secs() as i64),
        };
        let output = Command::new("date")
            .arg("-d")
            .arg(format!("@{seconds}"))
            .arg("+%z")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        match output {
            Ok(output) if output.status.success() => String::from_utf8(output.stdout)
                .ok()
                .and_then(|text| parse_offset(&text))
                .unwrap_or(0),
            _ => 0,
        }
    }
}

impl siderita_archive::Zone for LocalZone {
    fn offset_at(&self, time: SystemTime) -> i32 {
        LocalZone::offset_at(self, time)
    }
}

/// The seconds a `date +%z` line (`+0200`, `-0430`) names.
fn parse_offset(text: &str) -> Option<i32> {
    let text = text.trim();
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hours: i32 = digits[..2].parse().ok()?;
    let minutes: i32 = digits[2..].parse().ok()?;
    Some(sign * (hours * 3600 + minutes * 60))
}

#[cfg(test)]
mod tests {
    use super::{parse_offset, LocalZone};
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn the_offset_is_a_whole_number_of_minutes_within_a_days_range() {
        // Every real zone offset is between -12 h and +14 h and lands on a
        // minute; this holds whatever zone the test machine is in.
        for day in [0u64, 15_000, 20_600] {
            let instant = UNIX_EPOCH + Duration::from_secs(day * 86_400);
            let offset = LocalZone.offset_at(instant);
            assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
            assert_eq!(offset % 60, 0, "{offset}");
        }
    }

    #[test]
    fn date_lines_parse_to_seconds() {
        assert_eq!(parse_offset("+0000\n"), Some(0));
        assert_eq!(parse_offset("+0200"), Some(7200));
        assert_eq!(parse_offset("-0430"), Some(-16_200));
        for bad in ["", "0200", "+02", "+02:00", "+02a0"] {
            assert_eq!(parse_offset(bad), None, "{bad:?}");
        }
    }
}
