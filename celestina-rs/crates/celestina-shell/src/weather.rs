// Copied from `celestina-rs/crates/celestina-shell-core/src/weather.rs` at
// 5ffd81bc, adapted: `Location` is this crate's (`settings::Location`, whose
// coordinates are whole micro-degrees so `Settings` stays `Eq`) instead of the
// core's; the rules and their tests are unchanged. The `#[allow]` on the
// rounding cast is replaced by a checked conversion.

//! What the sky is doing where the person said, and how little has to leave the
//! machine to find out.
//!
//! This is the only thing in the shell that talks to the internet, so the rules
//! are about restraint rather than features. One request carries a coordinate
//! pair and the fields being asked for — no identifier, no place name, no
//! history, no anything else. What comes back is bounded before it is believed,
//! and a reading that is too old is *absent* rather than shown as if it were
//! current: a temperature from four hours ago is not weather, it is a memory.
//!
//! Nothing here performs the request. It builds the URL, reads the answer, and
//! decides when the last answer stopped counting — all without a clock or a
//! socket, so every rule is testable.

use serde::Deserialize;

use crate::calendar;
use celestina_settings::shell_file::Location;

/// The service. Free, no key, and no account to tie a request to a person.
const HOST: &str = "https://api.open-meteo.com/v1/forecast";
/// How long a reading counts as current. Weather does not move faster than
/// this, and asking more often would be spending somebody's network on nothing.
pub const FRESH_MS: u64 = 15 * 60 * 1000;
/// How long to wait before asking again after a failure. Long enough that a
/// service having a bad afternoon is not hammered, short enough that a
/// reconnected laptop catches up.
pub const RETRY_MS: u64 = 5 * 60 * 1000;
/// The largest answer worth reading. Open-Meteo's reply, with the days of the
/// forecast, is about a kilobyte; anything past this is not that reply.
pub const MAX_RESPONSE_BYTES: usize = 16 * 1024;

/// The code of a reading whose weather code is missing or not a code at all.
/// It is outside everything Open-Meteo defines, so the surface words it as
/// undetermined instead of reading it as 0, a clear sky.
pub const UNKNOWN_CODE: u8 = 255;

/// The days after today a reading's forecast covers. Three is what the
/// approved sheet shows; the request asks for today plus these.
pub const FORECAST_DAYS: usize = 3;

/// One day of the forecast, in whole degrees Celsius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    /// The day of the week at the location, 0 = Monday.
    pub weekday: u8,
    /// The service's weather code for the day, or [`UNKNOWN_CODE`].
    pub code: u8,
    /// The day's highest temperature.
    pub high: i16,
    /// The day's lowest temperature, never above `high`.
    pub low: i16,
}

/// One reading, in whole degrees Celsius.
///
/// Whole degrees because that is what a panel shows and what a person says. The
/// service reports tenths; keeping them would put a precision on screen that
/// the reading does not deserve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub celsius: i16,
    /// The service's own weather code, which the surface maps to words, or
    /// [`UNKNOWN_CODE`] when the answer carried none. Kept as the number rather
    /// than translated here: what a code should be called is product copy, not
    /// protocol.
    pub code: u8,
    /// Whether the service says it is daytime there — not here, and not now by
    /// this machine's clock.
    pub daylight: bool,
    /// The [`FORECAST_DAYS`] days after today at the location, or `None` when
    /// the answer did not carry all of them whole. A forecast with a hole is
    /// absent rather than guessed, and its absence never costs the reading.
    pub forecast: Option<[Day; FORECAST_DAYS]>,
}

/// The exact URL to ask for one reading.
///
/// Coordinates are rounded to two decimals — about a kilometre. A panel's
/// weather does not improve with more precision, and more precision is a more
/// exact answer to "where is this person".
///
/// `timezone=auto` asks the service to cut the forecast's days at the
/// location's own midnight, which it works out from the coordinates already
/// in the request; nothing about this machine's clock or zone is sent.
#[must_use]
pub fn request_url(place: &Location) -> String {
    format!(
        "{HOST}?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code,is_day\
         &daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days={}&timezone=auto",
        place.latitude(),
        place.longitude(),
        FORECAST_DAYS + 1
    )
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: Option<f64>,
    weather_code: Option<i64>,
    is_day: Option<i64>,
}

/// The answer's daily block: parallel lists, one entry a day, today first.
#[derive(Deserialize)]
struct Daily {
    time: Vec<String>,
    weather_code: Vec<Option<i64>>,
    temperature_2m_max: Vec<Option<f64>>,
    temperature_2m_min: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct Response {
    current: Option<Current>,
    /// Kept raw: a daily block of the wrong shape is no forecast, not a
    /// reason to refuse the current reading beside it.
    daily: Option<serde_json::Value>,
}

/// A temperature in whole degrees, or `None` for a number that cannot be a
/// temperature on this planet. Rounded rather than truncated: -0.4 °C is
/// 0 °C, not -1 °C. The range makes the conversion exact; a failure would be
/// no temperature.
fn whole_degrees(celsius: f64) -> Option<i16> {
    if !celsius.is_finite() || !(-100.0..=100.0).contains(&celsius) {
        return None;
    }
    i16::try_from(celsius.round() as i64).ok()
}

/// A weather code as the surface reads it: the service's number, or
/// [`UNKNOWN_CODE`] for a missing one or one that is not a code at all.
fn known_code(code: Option<i64>) -> u8 {
    code.and_then(|code| u8::try_from(code).ok())
        .unwrap_or(UNKNOWN_CODE)
}

/// The weekday (0 = Monday) of an ISO date, `YYYY-MM-DD` and nothing else.
fn weekday_of(date: &str) -> Option<u8> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |range: std::ops::Range<usize>| {
        let part = date.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse::<u16>().ok())?
    };
    let year = i32::from(digits(0..4)?);
    let month = u8::try_from(digits(5..7)?).ok()?;
    let day = u8::try_from(digits(8..10)?).ok()?;
    let real =
        (1..=12).contains(&month) && (1..=calendar::days_in_month(year, month)).contains(&day);
    real.then(|| calendar::weekday(year, month, day))
}

/// The days after today from the answer's daily block, all of them or none.
fn forecast(daily: serde_json::Value) -> Option<[Day; FORECAST_DAYS]> {
    let daily: Daily = serde_json::from_value(daily).ok()?;
    let day = |index: usize| {
        let high = whole_degrees((*daily.temperature_2m_max.get(index)?)?)?;
        let low = whole_degrees((*daily.temperature_2m_min.get(index)?)?)?;
        (low <= high).then_some(Day {
            weekday: weekday_of(daily.time.get(index)?)?,
            code: known_code(*daily.weather_code.get(index)?),
            high,
            low,
        })
    };
    // Entry 0 is today, which the current reading already tells.
    let mut days = [day(1)?; FORECAST_DAYS];
    for (offset, slot) in days.iter_mut().enumerate().skip(1) {
        *slot = day(offset + 1)?;
    }
    Some(days)
}

/// Reads one answer.
///
/// Returns `None` for anything that is not a reading this shell can show: an
/// oversized body, unreadable JSON, a missing temperature, or a number that
/// cannot be a temperature on this planet. An absent reading is honest; a
/// zero is not.
#[must_use]
pub fn read(body: &[u8]) -> Option<Reading> {
    if body.len() > MAX_RESPONSE_BYTES {
        return None;
    }

    let parsed: Response = serde_json::from_slice(body).ok()?;
    let current = parsed.current?;

    Some(Reading {
        celsius: whole_degrees(current.temperature_2m?)?,
        code: known_code(current.weather_code),
        // Anything but an explicit 1 is night: a missing field must not invent
        // daylight.
        daylight: current.is_day == Some(1),
        forecast: parsed.daily.and_then(forecast),
    })
}

/// The last answer, and when it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cached {
    pub reading: Reading,
    pub taken_ms: u64,
}

/// What the provider should do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// The cached reading still counts; show it and ask nothing.
    Keep,
    /// Ask again.
    Ask,
    /// Wait: the last attempt failed recently and the service deserves a pause.
    Wait,
}

/// Decides whether to ask, wait, or keep what is held.
///
/// `last_failure_ms` is when the most recent attempt failed, if one did. The
/// failure pause applies even with nothing cached: a service that just refused
/// will refuse again a second later.
#[must_use]
pub fn next_step(cached: Option<Cached>, last_failure_ms: Option<u64>, now_ms: u64) -> Next {
    if let Some(failed) = last_failure_ms {
        if now_ms.saturating_sub(failed) < RETRY_MS {
            return Next::Wait;
        }
    }
    match cached {
        Some(cached) if now_ms.saturating_sub(cached.taken_ms) < FRESH_MS => Next::Keep,
        _ => Next::Ask,
    }
}

/// Whether a held reading may still be shown.
///
/// Deliberately stricter than [`next_step`]: a reading stops being shown at the
/// same moment it stops being current, so a panel never carries a stale number
/// while a retry is pending.
#[must_use]
pub fn still_worth_showing(cached: Cached, now_ms: u64) -> bool {
    now_ms.saturating_sub(cached.taken_ms) < FRESH_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Location {
        Location::new(53.349_805, -6.260_31, "Dublin").expect("a place")
    }

    fn body(celsius: &str) -> Vec<u8> {
        format!(r#"{{"current":{{"temperature_2m":{celsius},"weather_code":3,"is_day":1}}}}"#)
            .into_bytes()
    }

    #[test]
    fn the_request_carries_a_rounded_coordinate_and_nothing_else() {
        let url = request_url(&place());
        assert!(url.starts_with(HOST));
        assert!(url.contains("latitude=53.35"));
        assert!(url.contains("longitude=-6.26"));
        // No identifier, no place name, no anything that says who is asking.
        assert!(!url.contains("Dublin"));
        assert!(!url.to_lowercase().contains("key"));
        // The zone is the service's to work out from the coordinates; this
        // machine's own never rides along.
        assert!(url.ends_with(
            "&daily=weather_code,temperature_2m_max,temperature_2m_min&forecast_days=4&timezone=auto"
        ));
        assert_eq!(url.matches('&').count(), 5, "{url}");
    }

    #[test]
    fn a_reading_is_whole_degrees() {
        assert_eq!(
            read(&body("12.4")),
            Some(Reading {
                celsius: 12,
                code: 3,
                daylight: true,
                forecast: None,
            })
        );
        // Rounded, not truncated: just below freezing is 0, never -1.
        assert_eq!(read(&body("-0.4")).map(|reading| reading.celsius), Some(0));
        assert_eq!(read(&body("-3.6")).map(|reading| reading.celsius), Some(-4));
    }

    #[test]
    fn an_answer_that_is_not_a_reading_is_no_reading_at_all() {
        assert_eq!(read(b"not json"), None);
        assert_eq!(read(b"{}"), None);
        assert_eq!(read(br#"{"current":{}}"#), None);
        // Not a temperature on this planet.
        assert_eq!(read(&body("999")), None);
        assert_eq!(read(&vec![b'x'; MAX_RESPONSE_BYTES + 1]), None);
    }

    #[test]
    fn a_missing_or_impossible_weather_code_is_unknown_never_a_clear_sky() {
        let code = |field: &str| {
            let text = format!(r#"{{"current":{{"temperature_2m":9.0{field}}}}}"#);
            read(text.as_bytes()).map(|reading| reading.code)
        };
        assert_eq!(code(""), Some(UNKNOWN_CODE));
        assert_eq!(code(r#","weather_code":null"#), Some(UNKNOWN_CODE));
        assert_eq!(code(r#","weather_code":-1"#), Some(UNKNOWN_CODE));
        assert_eq!(code(r#","weather_code":256"#), Some(UNKNOWN_CODE));
        assert_eq!(code(r#","weather_code":0"#), Some(0));
        assert_eq!(code(r#","weather_code":95"#), Some(95));
    }

    #[test]
    fn a_missing_daylight_field_never_invents_daylight() {
        let body = br#"{"current":{"temperature_2m":9.0,"weather_code":61}}"#;
        assert_eq!(read(body).map(|reading| reading.daylight), Some(false));
    }

    /// An answer with a current reading and `daily` as its daily block.
    fn with_daily(daily: &str) -> Vec<u8> {
        format!(
            r#"{{"current":{{"temperature_2m":3.4,"weather_code":45,"is_day":0}},"daily":{daily}}}"#
        )
        .into_bytes()
    }

    const FOUR_DAYS: &str = r#"{"time":["2026-11-30","2026-12-01","2026-12-02","2026-12-03"],
        "weather_code":[45,3,null,0],
        "temperature_2m_max":[11.0,8.9,10.4,-0.4],
        "temperature_2m_min":[2.7,2.2,4.5,-3.6]}"#;

    #[test]
    fn the_forecast_is_the_three_days_after_today_in_whole_degrees() {
        let reading = read(&with_daily(FOUR_DAYS)).expect("a reading");
        assert_eq!(reading.celsius, 3);
        assert_eq!(
            reading.forecast,
            Some([
                // 2026-12-01 is a Tuesday.
                Day {
                    weekday: 1,
                    code: 3,
                    high: 9,
                    low: 2
                },
                Day {
                    weekday: 2,
                    code: UNKNOWN_CODE,
                    high: 10,
                    low: 5
                },
                Day {
                    weekday: 3,
                    code: 0,
                    high: 0,
                    low: -4
                },
            ])
        );
    }

    #[test]
    fn a_forecast_with_a_hole_is_absent_and_the_reading_holds() {
        let broken = [
            // Not a daily block at all.
            "7".to_owned(),
            "null".to_owned(),
            r#"{"time":"2026-12-01"}"#.to_owned(),
            // Only three days: the third day after today is missing.
            r#"{"time":["2026-11-30","2026-12-01","2026-12-02"],"weather_code":[1,1,1],
                "temperature_2m_max":[1,1,1],"temperature_2m_min":[0,0,0]}"#
                .to_owned(),
            // A temperature that is missing, impossible, or upside down.
            FOUR_DAYS.replace("10.4", "null"),
            FOUR_DAYS.replace("10.4", "999"),
            FOUR_DAYS.replace("8.9", "-40.0"),
            // A date that is not a day of the calendar.
            FOUR_DAYS.replace("2026-12-02", "2026-13-02"),
            FOUR_DAYS.replace("2026-12-02", "2026-02-30"),
            FOUR_DAYS.replace("2026-12-02", "2026-12-2"),
            FOUR_DAYS.replace("2026-12-02", "+026-12-02"),
            FOUR_DAYS.replace("2026-12-02", "2026-12-02T00:00"),
        ];
        for daily in broken {
            let reading = read(&with_daily(&daily)).expect("the current reading holds");
            assert_eq!((reading.celsius, reading.code), (3, 45), "{daily}");
            assert_eq!(reading.forecast, None, "{daily}");
        }
        // And an answer with no daily block is a reading without a forecast.
        assert_eq!(read(&body("9.0")).and_then(|r| r.forecast), None);
    }

    #[test]
    fn a_current_reading_is_kept_rather_than_asked_for_again() {
        let cached = Cached {
            reading: Reading {
                celsius: 12,
                code: 3,
                daylight: true,
                forecast: None,
            },
            taken_ms: 1_000,
        };

        assert_eq!(
            next_step(Some(cached), None, 1_000 + FRESH_MS - 1),
            Next::Keep
        );
        assert_eq!(next_step(Some(cached), None, 1_000 + FRESH_MS), Next::Ask);
        assert_eq!(next_step(None, None, 0), Next::Ask);
    }

    #[test]
    fn a_service_that_just_refused_is_left_alone() {
        assert_eq!(
            next_step(None, Some(1_000), 1_000 + RETRY_MS - 1),
            Next::Wait
        );
        assert_eq!(next_step(None, Some(1_000), 1_000 + RETRY_MS), Next::Ask);
    }

    #[test]
    fn a_reading_stops_being_shown_when_it_stops_being_current() {
        let cached = Cached {
            reading: Reading {
                celsius: 12,
                code: 3,
                daylight: true,
                forecast: None,
            },
            taken_ms: 0,
        };

        assert!(still_worth_showing(cached, FRESH_MS - 1));
        // A temperature from four hours ago is not weather; the panel shows
        // nothing rather than a number that stopped being true.
        assert!(!still_worth_showing(cached, FRESH_MS));
    }
}
