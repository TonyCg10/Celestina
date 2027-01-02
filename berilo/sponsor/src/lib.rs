//! SponsorBlock: the video id of a YouTube watch page, the request that names it only by a hash prefix, and the checks on the answer (design 3.4). Nothing here fetches.

mod message;
mod script;

pub use message::{text, Command, Report};
pub use script::script;

use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

/// The longest answer read, and the longest wait for it.
pub const MAX_ANSWER: usize = 1 << 20;
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// The only host asked; a redirect off it is refused by the fetcher.
pub const HOST: &str = "sponsor.ajay.app";
/// The most segments kept of one video.
const MAX_SEGMENTS: usize = 64;
/// The hex digits of the hash that go in the request.
const PREFIX: usize = 5;
const WATCH_HOSTS: [&str; 3] = ["www.youtube.com", "youtube.com", "m.youtube.com"];

/// A YouTube video id: eleven of `A-Z a-z 0-9 - _`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoId(String);

impl VideoId {
    /// The id of a committed watch page's address; `None` for any other page.
    pub fn from_watch_url(committed: &str) -> Option<Self> {
        let url = Url::parse(committed).ok()?;
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !WATCH_HOSTS.contains(&url.host_str()?)
            || url.path() != "/watch"
        {
            return None;
        }
        let mut values = url.query_pairs().filter(|(name, _)| name == "v");
        let (_, id) = values.next()?;
        // Two ids name no one video.
        if values.next().is_some() {
            return None;
        }
        let shaped = id.len() == 11
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        shaped.then(|| Self(id.into_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first five hex digits of the id's SHA-256: all the service learns.
    pub fn hash_prefix(&self) -> String {
        Sha256::digest(self.0.as_bytes())
            .iter()
            .flat_map(|byte| [byte >> 4, byte & 0x0f])
            .take(PREFIX)
            .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
            .collect()
    }
}

/// What to fetch for one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: VideoId,
    pub url: String,
}

/// The request a committed address asks for: none with the switch off, and
/// none outside a watch page.
pub fn request(enabled: bool, committed: &str) -> Option<Request> {
    if !enabled {
        return None;
    }
    let id = VideoId::from_watch_url(committed)?;
    let url = format!(
        r#"https://{HOST}/api/skipSegments/{}?categories=["sponsor"]&actionTypes=["skip"]"#,
        id.hash_prefix()
    );
    Some(Request { id, url })
}

/// A stretch to skip, in seconds from the start of the video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
}

/// The segments of `id` in the service's answer, in order of start. The
/// answer holds every video sharing the prefix: only the exact id is read. A
/// segment that is not a finite `0 <= start < end <= duration` is dropped, and
/// an answer that is too long or not the expected shape gives none.
pub fn segments(answer: &[u8], id: &VideoId, duration: f64) -> Vec<Segment> {
    if answer.len() > MAX_ANSWER || !duration.is_finite() || duration <= 0.0 {
        return Vec::new();
    }
    let Ok(Value::Array(videos)) = serde_json::from_slice(answer) else {
        return Vec::new();
    };
    let mut found: Vec<Segment> = videos
        .iter()
        .filter(|video| video["videoID"].as_str() == Some(id.as_str()))
        .filter_map(|video| video["segments"].as_array())
        .flatten()
        .filter_map(|entry| segment(entry, duration))
        .take(MAX_SEGMENTS)
        .collect();
    found.sort_by(|a, b| a.start.total_cmp(&b.start));
    found
}

/// One entry of the answer: only the category and action that were asked for.
fn segment(entry: &Value, duration: f64) -> Option<Segment> {
    if entry["category"].as_str() != Some("sponsor") || entry["actionType"].as_str() != Some("skip")
    {
        return None;
    }
    let [start, end] = entry["segment"].as_array()?.as_slice() else {
        return None;
    };
    let (start, end) = (start.as_f64()?, end.as_f64()?);
    (start.is_finite() && end.is_finite() && start >= 0.0 && start < end && end <= duration)
        .then_some(Segment { start, end })
}

#[cfg(test)]
mod tests {
    use super::{request, segments, Segment, VideoId, MAX_ANSWER};

    const WATCH: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10";

    fn id() -> Option<VideoId> {
        VideoId::from_watch_url(WATCH)
    }

    fn entry(times: &str) -> String {
        format!(r#"{{"category":"sponsor","actionType":"skip","segment":{times}}}"#)
    }

    fn answer(video: &str, entries: &[String]) -> String {
        format!(
            r#"{{"videoID":"{video}","segments":[{}]}}"#,
            entries.join(",")
        )
    }

    #[test]
    fn off_fetches_nothing() {
        assert_eq!(request(false, WATCH), None);
        let asked = request(true, WATCH).map(|r| r.url);
        let prefix = id().map(|id| id.hash_prefix()).unwrap_or_default();
        assert_eq!(
            asked,
            Some(format!(
                "https://sponsor.ajay.app/api/skipSegments/{prefix}?categories=[\"sponsor\"]&actionTypes=[\"skip\"]"
            ))
        );
        for other in [
            "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com.example/watch?v=dQw4w9WgXcQ",
            "https://user@www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com:8443/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=dQw4w9WgXc%22",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&v=aaaaaaaaaaa",
        ] {
            assert_eq!(request(true, other), None, "{other}");
        }
    }

    #[test]
    fn only_the_exact_id() {
        let Some(id) = id() else {
            return assert!(id().is_some());
        };
        let body = format!(
            "[{},{}]",
            answer("aaaaaaaaaaa", &[entry("[1,2]")]),
            answer(id.as_str(), &[entry("[30,40]"), entry("[3,4]")])
        );
        assert_eq!(
            segments(body.as_bytes(), &id, 100.0),
            [
                Segment {
                    start: 3.0,
                    end: 4.0
                },
                Segment {
                    start: 30.0,
                    end: 40.0
                }
            ]
        );
    }

    #[test]
    fn bad_times_are_dropped() {
        let Some(id) = id() else {
            return assert!(id().is_some());
        };
        let bad = [
            "[5,5]",
            "[9,2]",
            "[-1,2]",
            "[90,101]",
            "[\"1\",2]",
            "[1]",
            "[1,2,3]",
            "null",
        ];
        let mut entries: Vec<String> = bad.iter().map(|times| entry(times)).collect();
        entries.push(r#"{"category":"intro","actionType":"skip","segment":[1,2]}"#.into());
        entries.push(r#"{"category":"sponsor","actionType":"mute","segment":[1,2]}"#.into());
        entries.push(entry("[10,100]"));
        let body = format!("[{}]", answer(id.as_str(), &entries));
        assert_eq!(
            segments(body.as_bytes(), &id, 100.0),
            [Segment {
                start: 10.0,
                end: 100.0
            }]
        );
        for duration in [f64::NAN, f64::INFINITY, 0.0] {
            assert!(segments(body.as_bytes(), &id, duration).is_empty());
        }
        assert!(segments(b"{}", &id, 100.0).is_empty());
        let long = format!("{body}{}", " ".repeat(MAX_ANSWER));
        assert!(segments(long.as_bytes(), &id, 100.0).is_empty());
    }

    #[test]
    fn prefix_is_five_hex() {
        // sha256("dQw4w9WgXcQ") computed outside this code.
        assert_eq!(id().map(|id| id.hash_prefix()), Some("5f6b0".into()));
    }
}
