//! Calisto's ISO stamps as days and times in the session's time zone (TZif file and its POSIX footer).

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch now; 0 before it.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(0))
}

/// How long ago `at` was as of `now`, worded by the copy.
pub fn ago(now: i64, at: i64) -> String {
    crate::copy::ago(((now - at).max(0) + 30) / 60)
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date (year, month 1-12, day 1-31) of a day count since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Unix seconds of `2026-12-24T21:45:00Z` (also with a fraction or a `+hh:mm` offset).
pub fn parse_iso(text: &str) -> Option<i64> {
    let (date, rest) = text.split_once('T')?;
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let split = rest.find(['Z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at(split);
    let mut clock = time.split(':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    let second: i64 = clock
        .next()
        .and_then(|s| s.split('.').next()?.parse().ok())
        .unwrap_or(0);
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let (h, m) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
            let seconds = h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60;
            if sign == '+' {
                seconds
            } else {
                -seconds
            }
        }
        _ => 0,
    };
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// One change of a POSIX rule: `Mm.w.d/time`.
#[derive(Clone, Copy, Debug)]
struct Change {
    month: i64,
    week: i64,
    weekday: i64,
    time: i64,
}

impl Change {
    /// Local seconds since the epoch of the change in `year`.
    fn at(self, year: i64) -> i64 {
        let first = days_from_civil(year, self.month, 1);
        let first_weekday = (first + 4).rem_euclid(7);
        let mut day = first + (self.weekday - first_weekday).rem_euclid(7) + 7 * (self.week - 1);
        let next_month = if self.month == 12 {
            days_from_civil(year + 1, 1, 1)
        } else {
            days_from_civil(year, self.month + 1, 1)
        };
        while day >= next_month {
            day -= 7;
        }
        day * 86_400 + self.time
    }
}

/// A POSIX `TZ` string: standard offset and optional daylight rule.
#[derive(Clone, Debug)]
struct Rule {
    std: i32,
    dst: Option<(i32, Change, Change)>,
}

fn name(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_prefix('<') {
        let end = rest.find('>')?;
        return Some(&rest[end + 1..]);
    }
    let end = text
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(text.len());
    (end >= 3).then(|| &text[end..])
}

/// `[+-]hh[:mm[:ss]]` as seconds, with the rest of the text.
fn hms(text: &str) -> Option<(i64, &str)> {
    let (sign, body) = match text.chars().next()? {
        '-' => (-1, &text[1..]),
        '+' => (1, &text[1..]),
        _ => (1, text),
    };
    let end = body
        .find(|c: char| !(c.is_ascii_digit() || c == ':'))
        .unwrap_or(body.len());
    let mut total = 0;
    for (index, part) in body[..end].split(':').enumerate() {
        let value: i64 = part.parse().ok()?;
        total += value * [3600, 60, 1].get(index).copied()?;
    }
    Some((sign * total, &body[end..]))
}

fn change(text: &str) -> Option<Change> {
    let (spec, time) = text
        .split_once('/')
        .map_or((text, None), |(s, t)| (s, Some(t)));
    let spec = spec.strip_prefix('M')?;
    let mut parts = spec.split('.');
    let month = parts.next()?.parse().ok()?;
    let week = parts.next()?.parse().ok()?;
    let weekday = parts.next()?.parse().ok()?;
    let time = match time {
        Some(time) => hms(time)?.0,
        None => 7200,
    };
    Some(Change {
        month,
        week,
        weekday,
        time,
    })
}

impl Rule {
    fn parse(text: &str) -> Option<Rule> {
        let rest = name(text)?;
        let (west, rest) = hms(rest)?;
        let std = i32::try_from(-west).ok()?;
        if rest.is_empty() {
            return Some(Rule { std, dst: None });
        }
        let rest = name(rest)?;
        let (dst, rest) = match rest.chars().next() {
            Some(',') | None => (std + 3600, rest),
            _ => {
                let (west, rest) = hms(rest)?;
                (i32::try_from(-west).ok()?, rest)
            }
        };
        let mut rules = rest.strip_prefix(',')?.split(',');
        let start = change(rules.next()?)?;
        let end = change(rules.next()?)?;
        Some(Rule {
            std,
            dst: Some((dst, start, end)),
        })
    }

    fn offset_at(&self, at: i64) -> i32 {
        let Some((dst, start, end)) = self.dst else {
            return self.std;
        };
        let (year, _, _) = civil_from_days((at + i64::from(self.std)).div_euclid(86_400));
        let begins = start.at(year) - i64::from(self.std);
        let ends = end.at(year) - i64::from(dst);
        let inside = if begins < ends {
            at >= begins && at < ends
        } else {
            at >= begins || at < ends
        };
        if inside {
            dst
        } else {
            self.std
        }
    }
}

/// The offsets from UTC a place has had: the transitions of its TZif file and the rule after them.
#[derive(Clone, Debug, Default)]
pub struct Zone {
    times: Vec<i64>,
    offsets: Vec<i32>,
    before: i32,
    rule: Option<Rule>,
}

fn take<'a>(data: &mut &'a [u8], count: usize) -> Option<&'a [u8]> {
    let (head, tail) = data.split_at_checked(count)?;
    *data = tail;
    Some(head)
}

fn number(bytes: &[u8]) -> i64 {
    let mut value: i64 = if bytes.first().is_some_and(|b| b & 0x80 != 0) {
        -1
    } else {
        0
    };
    for byte in bytes {
        value = (value << 8) | i64::from(*byte);
    }
    value
}

impl Zone {
    /// UTC.
    pub fn utc() -> Zone {
        Zone::default()
    }

    /// The session's zone: `/etc/localtime`, or UTC when it cannot be read.
    pub fn local() -> Zone {
        std::fs::read("/etc/localtime")
            .ok()
            .and_then(|bytes| Zone::parse(&bytes))
            .unwrap_or_default()
    }

    /// Reads a TZif file (version 2 or later, 64-bit data).
    pub fn parse(file: &[u8]) -> Option<Zone> {
        let mut data = file;
        let header = |data: &mut &[u8]| -> Option<[usize; 6]> {
            let head = take(data, 44)?;
            if &head[..4] != b"TZif" {
                return None;
            }
            let mut counts = [0usize; 6];
            for (slot, chunk) in counts.iter_mut().zip(head[20..44].chunks(4)) {
                *slot = usize::try_from(number(chunk)).ok()?;
            }
            Some(counts)
        };
        let version = *file.get(4)?;
        let first = header(&mut data)?;
        let [isut, isstd, leap, timecnt, typecnt, charcnt] = first;
        if version < b'2' {
            return None;
        }
        // The version 1 block: 32-bit times, skipped.
        take(
            &mut data,
            timecnt * 5 + typecnt * 6 + charcnt + leap * 8 + isstd + isut,
        )?;
        let [isut, isstd, leap, timecnt, typecnt, charcnt] = header(&mut data)?;
        let times: Vec<i64> = take(&mut data, timecnt * 8)?
            .chunks(8)
            .map(number)
            .collect();
        let indexes = take(&mut data, timecnt)?.to_vec();
        let types: Vec<i32> = take(&mut data, typecnt * 6)?
            .chunks(6)
            .map(|chunk| i32::try_from(number(&chunk[..4])).unwrap_or(0))
            .collect();
        take(&mut data, charcnt + leap * 12 + isstd + isut)?;
        let footer = std::str::from_utf8(data).ok()?.trim();
        let rule = footer
            .strip_prefix('\n')
            .unwrap_or(footer)
            .lines()
            .next()
            .and_then(Rule::parse);
        let offsets = indexes
            .iter()
            .map(|index| types.get(usize::from(*index)).copied().unwrap_or(0))
            .collect();
        Some(Zone {
            times,
            offsets,
            before: types.first().copied().unwrap_or(0),
            rule,
        })
    }

    /// Seconds east of UTC at the Unix time `at`.
    pub fn offset_at(&self, at: i64) -> i32 {
        let past = self.times.partition_point(|time| *time <= at);
        if let (true, Some(rule)) = (past == self.times.len(), &self.rule) {
            return rule.offset_at(at);
        }
        match past.checked_sub(1) {
            Some(last) => self.offsets.get(last).copied().unwrap_or(self.before),
            None => self.before,
        }
    }

    fn local_parts(&self, at: i64) -> (i64, i64, i64, i64, i64) {
        let local = at + i64::from(self.offset_at(at));
        let (year, month, day) = civil_from_days(local.div_euclid(86_400));
        let secs = local.rem_euclid(86_400);
        (year, month, day, secs / 3600, secs % 3600 / 60)
    }

    /// The day of the month, worded by the copy.
    pub fn day(&self, at: i64) -> String {
        let (_, month, day, _, _) = self.local_parts(at);
        crate::copy::date(day, month)
    }

    /// The local calendar day of `at`, counted from 1970-01-01: what "today" and "N days ago" compare.
    pub fn local_day(&self, at: i64) -> i64 {
        (at + i64::from(self.offset_at(at))).div_euclid(86_400)
    }

    /// The time of day of `at`, `16:20`.
    pub fn time(&self, at: i64) -> String {
        let (_, _, _, hour, minute) = self.local_parts(at);
        format!("{hour:02}:{minute:02}")
    }

    /// The day and the time of day, worded by the copy.
    pub fn day_time(&self, at: i64) -> String {
        let (_, month, day, hour, minute) = self.local_parts(at);
        crate::copy::date_time(day, month, hour, minute)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_iso_stamp_is_read_with_fraction_and_offset() {
        assert_eq!(parse_iso("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(parse_iso("2026-12-24T21:45:00Z"), Some(1_798_148_700));
        assert_eq!(
            parse_iso("2026-12-24T22:45:00.5+01:00"),
            Some(1_798_148_700)
        );
        assert_eq!(parse_iso("nope"), None);
    }

    #[test]
    fn a_posix_rule_gives_winter_and_summer_time() {
        let rule = Rule::parse("CET-1CEST,M3.5.0,M10.5.0/3");
        assert!(rule.is_some());
        let Some(rule) = rule else { return };
        assert_eq!(
            rule.offset_at(parse_iso("2026-12-24T12:00:00Z").unwrap_or(0)),
            3600
        );
        assert_eq!(
            rule.offset_at(parse_iso("2026-07-01T12:00:00Z").unwrap_or(0)),
            7200
        );
    }

    #[test]
    fn a_day_reads_in_the_zone() {
        let zone = Zone {
            rule: Rule::parse("<+02>-2"),
            ..Zone::default()
        };
        let at = parse_iso("2026-12-24T23:30:00Z").unwrap_or(0);
        assert_eq!(
            Zone::utc().day_time(at),
            crate::copy::date_time(24, 12, 23, 30)
        );
        assert_eq!(zone.day_time(at), crate::copy::date_time(25, 12, 1, 30));
    }
}
