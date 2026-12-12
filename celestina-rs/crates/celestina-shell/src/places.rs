//! Looking a place up by name, for the weather's location (CEL-I-023).
//!
//! The author picks the place from the Island instead of writing coordinates
//! in `shell.json`. That needs one more request, to Open-Meteo's geocoding
//! service, and the rules here are the weather's rules (ADR 0016) applied to
//! it: the request carries what the person typed and nothing else, it goes
//! out only when the person asks for it, and what comes back is bounded and
//! checked before it is believed.
//!
//! Nothing here performs the request: it builds the URL and reads the
//! answer, so every rule is testable without a socket.

use serde::Deserialize;

use celestina_settings::shell_file::{Location, MAX_PLACE_CHARS};

/// The geocoding service: the same provider as the weather, no key, no
/// account.
const HOST: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// The answer's language. A protocol token, fixed: the region and country
/// names the list shows come back in Spanish, like the rest of the surface.
const LANGUAGE: &str = "es";
/// The longest name searched for, in characters: the longest label a place
/// can have, since the name becomes it.
pub const MAX_QUERY_CHARS: usize = MAX_PLACE_CHARS;
/// The most places one search lists.
pub const MAX_PLACES: usize = 5;
/// The largest answer worth reading. A place carries its postcodes, so five
/// of a big city's are several kilobytes; anything past this is not that
/// reply.
pub const MAX_RESPONSE_BYTES: usize = 64 * 1024;

/// One place the service found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// Where it is, named by the service (the label is its name, cleaned as
    /// every label is).
    pub location: Location,
    /// What tells it from another place of the same name: the region and the
    /// country, joined ("Community of Madrid, Spain"). Empty when the
    /// service gave neither.
    pub detail: String,
}

/// The name to search for as the request carries it: no control characters,
/// trimmed and cut to [`MAX_QUERY_CHARS`]. `None` when nothing is left, so
/// an empty field asks nothing.
#[must_use]
pub fn clean_query(typed: &str) -> Option<String> {
    let stripped: String = typed.chars().filter(|c| !c.is_control()).collect();
    let cut: String = stripped.trim().chars().take(MAX_QUERY_CHARS).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

/// The exact URL to search for `typed`, or `None` when it holds no name.
///
/// The name is percent-encoded byte by byte, so nothing typed can end the
/// value and add a parameter of its own. Nothing else about the person or
/// the machine is in the request, and a search is only ever made when the
/// person pressed Enter on the field.
#[must_use]
pub fn search_url(typed: &str) -> Option<String> {
    let name = clean_query(typed)?;
    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(format!(
        "{HOST}?name={encoded}&count={MAX_PLACES}&language={LANGUAGE}&format=json"
    ))
}

#[derive(Deserialize)]
struct Found {
    name: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    admin1: Option<String>,
    country: Option<String>,
}

#[derive(Deserialize)]
struct Response {
    /// Absent, not empty, when nothing matched.
    results: Option<Vec<Found>>,
}

/// A part of a place's detail: no control characters, trimmed and cut like a
/// label.
fn clean_part(part: Option<String>) -> Option<String> {
    let part = part?;
    let stripped: String = part.chars().filter(|c| !c.is_control()).collect();
    let cut: String = stripped.trim().chars().take(MAX_PLACE_CHARS).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

/// Reads one answer.
///
/// `None` is an answer that is not a list of places at all: an oversized
/// body or unreadable JSON, which the caller treats as a failure. `Some` of
/// an empty list is a search that found nothing. A result without a name or
/// with a coordinate that cannot be a place on earth is left out; the rest
/// are kept, at most [`MAX_PLACES`].
#[must_use]
pub fn read(body: &[u8]) -> Option<Vec<Place>> {
    if body.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let parsed: Response = serde_json::from_slice(body).ok()?;
    let places = parsed
        .results
        .unwrap_or_default()
        .into_iter()
        .filter_map(|found| {
            let name = clean_part(found.name)?;
            let location = Location::new(found.latitude?, found.longitude?, &name)?;
            let mut parts = [clean_part(found.admin1), clean_part(found.country)]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
            parts.dedup();
            Some(Place {
                location,
                detail: parts.join(", "),
            })
        })
        .take(MAX_PLACES)
        .collect();
    Some(places)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_carries_the_typed_name_and_nothing_else() {
        let url = search_url("Madrid").expect("a name");
        assert_eq!(
            url,
            "https://geocoding-api.open-meteo.com/v1/search?name=Madrid&count=5&language=es&format=json"
        );
        // No coordinate, no place already chosen, no key, no identifier.
        assert_eq!(url.matches('&').count(), 3);
        assert!(!url.contains("latitude") && !url.to_lowercase().contains("key"));
    }

    #[test]
    fn a_name_is_encoded_byte_by_byte_so_it_cannot_add_a_parameter() {
        // International input: a place name with an accented letter.
        assert_eq!(
            search_url("  S\u{e3}o Paulo ").as_deref(),
            Some("https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo&count=5&language=es&format=json")
        );
        let hostile = search_url("a&count=500#x=y?z/..\\").expect("a name");
        assert!(hostile.contains("name=a%26count%3D500%23x%3Dy%3Fz%2F..%5C&count=5"));
        assert_eq!(hostile.matches('&').count(), 3, "{hostile}");
        assert!(!hostile.contains('#') && !hostile.contains(' '));
    }

    #[test]
    fn a_name_with_nothing_in_it_asks_nothing() {
        for typed in ["", "   ", "\t\n", "\u{7}\u{1b}"] {
            assert_eq!(search_url(typed), None, "{typed:?}");
        }
        // Control characters go; the rest stays.
        assert_eq!(clean_query("Ma\u{7}drid\n").as_deref(), Some("Madrid"));
    }

    #[test]
    fn a_name_is_cut_to_the_longest_label() {
        // International input: a letter that takes two bytes.
        let long = "\u{f1}".repeat(MAX_QUERY_CHARS + 20);
        let cut = clean_query(&long).expect("a name");
        assert_eq!(cut.chars().count(), MAX_QUERY_CHARS);
        let url = search_url(&long).expect("a name");
        // Six bytes a character at the most, plus the fixed part.
        assert!(url.len() < 600, "{}", url.len());
    }

    const MADRID: &str = r#"{"results":[
        {"id":1,"name":"Madrid","latitude":40.4165,"longitude":-3.70256,"country":"Spain",
         "admin1":"Community of Madrid","postcodes":["28001","28002"]},
        {"id":2,"name":"Madrid","latitude":4.73245,"longitude":-74.26419,"country":"Colombia",
         "admin1":"Cundinamarca"},
        {"id":3,"name":"Madrid","latitude":41.87665,"longitude":-93.82328,"country":"United States"}],
        "generationtime_ms":0.4}"#;

    #[test]
    fn the_answer_is_a_list_of_places_with_what_tells_them_apart() {
        let places = read(MADRID.as_bytes()).expect("places");
        assert_eq!(places.len(), 3);
        assert_eq!(places[0].location.label, "Madrid");
        assert_eq!(places[0].detail, "Community of Madrid, Spain");
        assert_eq!(places[1].detail, "Cundinamarca, Colombia");
        assert_eq!(
            places[2].detail, "United States",
            "no region, only the country"
        );
        let (lat, lon) = (
            places[0].location.latitude(),
            places[0].location.longitude(),
        );
        assert_eq!((lat, lon), (40.4165, -3.70256));
    }

    #[test]
    fn a_search_that_found_nothing_is_an_empty_list_not_a_failure() {
        assert_eq!(read(br#"{"generationtime_ms":0.1}"#), Some(Vec::new()));
        assert_eq!(read(br#"{"results":[]}"#), Some(Vec::new()));
    }

    #[test]
    fn an_answer_that_is_not_a_list_of_places_is_a_failure() {
        assert_eq!(read(b"not json"), None);
        assert_eq!(read(b"<html>captive portal</html>"), None);
        assert_eq!(read(br#"{"results":"Madrid"}"#), None);
        assert_eq!(read(br#"{"results":[7]}"#), None);
        assert_eq!(read(&vec![b' '; MAX_RESPONSE_BYTES + 1]), None);
    }

    #[test]
    fn a_result_that_cannot_be_a_place_is_left_out_and_the_rest_kept() {
        let body = br#"{"results":[
            {"latitude":40.0,"longitude":-3.0},
            {"name":"   ","latitude":40.0,"longitude":-3.0},
            {"name":"Nowhere","latitude":91.0,"longitude":0.0},
            {"name":"Nowhere","latitude":0.0,"longitude":-181.0},
            {"name":"Nowhere","latitude":0.0},
            {"name":"Lisboa","latitude":38.72,"longitude":-9.14,"country":"Portugal"}]}"#;
        let places = read(body).expect("places");
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].location.label, "Lisboa");
    }

    #[test]
    fn a_long_list_is_cut_and_a_hostile_name_is_cleaned() {
        let one =
            |n: u32| format!(r#"{{"name":"P{n}","latitude":1.0,"longitude":2.0,"country":"C"}}"#);
        let many = (0..20).map(one).collect::<Vec<_>>().join(",");
        let places = read(format!(r#"{{"results":[{many}]}}"#).as_bytes()).expect("places");
        assert_eq!(places.len(), MAX_PLACES);

        let hostile = format!(
            r#"{{"results":[{{"name":"A\u0007{}","latitude":1.0,"longitude":2.0,"country":"\u001b[31mX\n"}}]}}"#,
            "b".repeat(200)
        );
        let places = read(hostile.as_bytes()).expect("places");
        assert_eq!(places[0].location.label.chars().count(), MAX_PLACE_CHARS);
        assert!(places[0].location.label.starts_with("Abbb"));
        assert_eq!(places[0].detail, "[31mX");
    }

    #[test]
    fn a_region_that_repeats_the_country_is_said_once() {
        let body = r#"{"results":[{"name":"Monaco","latitude":43.7,"longitude":7.4,
            "admin1":"Monaco","country":"Monaco"}]}"#;
        assert_eq!(read(body.as_bytes()).expect("places")[0].detail, "Monaco");
    }
}
