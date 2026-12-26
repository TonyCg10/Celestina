//! The search engine's own suggestions while typing (threat model 11, P3): which text may leave, where to, when, and what comes back made safe to show.

use std::time::{Duration, Instant};

use berilo_core::omnibox::{self, Input};
use berilo_engine::FetchId;

/// A pause in typing before the text is sent.
pub const DEBOUNCE: Duration = Duration::from_millis(150);
pub const MAX_BYTES: usize = 64 * 1024;
pub const TIMEOUT: Duration = Duration::from_secs(2);
/// Most suggestions shown.
pub const MAX_SHOWN: usize = 5;
const MAX_CHARS: usize = 256;
/// Longer text is something pasted, not a search being typed.
const MAX_SENT_CHARS: usize = 100;

/// The suggest address of each house engine, by its keyword.
const ENDPOINTS: &[(&str, &str)] = &[
    ("d", "https://duckduckgo.com/ac/?type=list&q={}"),
    (
        "g",
        "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q={}",
    ),
    (
        "w",
        "https://es.wikipedia.org/w/api.php?action=opensearch&format=json&limit=5&search={}",
    ),
    (
        "y",
        "https://suggestqueries.google.com/complete/search?client=firefox&ds=yt&ie=utf-8&oe=utf-8&q={}",
    ),
];

/// The address that asks the engine `keyword` about `text`; `None` when the
/// engine has none or the text must not leave: an address or the start of
/// one, anything with `@`, a line break, or a search meant for another
/// engine (`own` are the person's).
pub fn request(text: &str, keyword: &str, own: &[(String, String)]) -> Option<String> {
    let (_, endpoint) = ENDPOINTS.iter().find(|(k, _)| *k == keyword)?;
    if text.chars().any(char::is_control) {
        return None;
    }
    let text = text.trim();
    let one_word = !text.contains(char::is_whitespace);
    if text.is_empty()
        || text.chars().count() > MAX_SENT_CHARS
        || text.contains(['@', ':', '/', '\\'])
        || (one_word && text.contains('.'))
    {
        return None;
    }
    if let Some((first, _)) = text.split_once(' ') {
        let named = ENDPOINTS.iter().any(|(k, _)| *k == first);
        if named || own.iter().any(|(k, _)| k == first) {
            return None;
        }
    }
    match omnibox::interpret_with(text, omnibox::DEFAULT_ENGINE.template, own) {
        Input::Search(_) => omnibox::search_url(endpoint, text).map(String::from),
        _ => None,
    }
}

/// The suggestions in an answer (`["text", ["one", "two", ...], ...]`), as
/// plain text; anything else gives none.
pub fn parse(bytes: &[u8]) -> Vec<String> {
    let Ok(serde_json::Value::Array(parts)) = serde_json::from_slice(bytes) else {
        return Vec::new();
    };
    let Some(serde_json::Value::Array(rows)) = parts.get(1) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for row in rows.iter().filter_map(|r| r.as_str()) {
        let clean: String = row
            .chars()
            .filter(|c| !c.is_control() && !invisible(*c))
            .take(MAX_CHARS)
            .collect();
        let clean = clean.trim();
        if !clean.is_empty() && !out.iter().any(|o| o == clean) {
            out.push(clean.to_owned());
        }
        if out.len() == MAX_SHOWN {
            break;
        }
    }
    out
}

/// Characters that reorder or hide text: bidi controls, zero-width marks and
/// line separators.
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
    )
}

/// One address bar's question to the engine: waits for a pause in typing,
/// and takes only the answer to the last text.
#[derive(Debug, Default)]
pub struct Remote {
    waiting: Option<(Instant, String)>,
    asked: Option<FetchId>,
}

impl Remote {
    /// The text changed; `request` is its address, `None` when nothing may be
    /// asked. An answer still on its way is dropped.
    pub fn typed(&mut self, request: Option<String>, now: Instant) {
        self.asked = None;
        self.waiting = request.map(|url| (now + DEBOUNCE, url));
    }

    /// The address to fetch now, once the pause has passed.
    pub fn due(&mut self, now: Instant) -> Option<String> {
        self.waiting.take_if(|(at, _)| *at <= now).map(|(_, u)| u)
    }

    pub fn sent(&mut self, id: FetchId) {
        self.asked = Some(id);
    }

    /// Whether `id` is the answer waited for; it is taken once.
    pub fn takes(&mut self, id: FetchId) -> bool {
        self.asked.take_if(|asked| *asked == id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_search_for_a_house_engine_leaves() {
        let own = [("k".to_owned(), "https://k.example/?q={}".to_owned())];
        assert_eq!(
            request("fresas con", "d", &own).as_deref(),
            Some("https://duckduckgo.com/ac/?type=list&q=fresas+con")
        );
        for house in omnibox::ENGINES {
            assert!(
                request("fresas", house.keyword, &[]).is_some(),
                "{}",
                house.keyword
            );
        }
        assert_eq!(request("fresas", "k", &own), None, "an own engine");
        for text in [
            "",
            "  ",
            "example.org",
            "example.o",
            "https:",
            "https://a.example/secret",
            "ver https://a.example/secret",
            "file:/home",
            "/home/x",
            "a@b.example",
            "user:pw",
            "localhost",
            "192.168.1.1",
            "uno\ndos",
            "uno\n",
            "g fresas",
            "k fresas",
        ] {
            assert_eq!(request(text, "d", &own), None, "{text:?}");
        }
        assert_eq!(request(&"a".repeat(101), "d", &[]), None);
    }

    #[test]
    fn an_answer_is_cut_to_five_clean_texts() {
        let long = "x".repeat(400);
        let body =
            format!(r#"["q",["uno","uno","d\u202eos\u0007","  ","{long}",7,"a","b","c"],["url"]]"#);
        let got = parse(body.as_bytes());
        assert_eq!(got.len(), MAX_SHOWN);
        assert_eq!(got[..2], ["uno", "dos"]);
        assert_eq!(got[2].chars().count(), 256);
        for bad in [&b"<html>"[..], b"{}", b"[]", b"[1,2]", b"\xff"] {
            assert!(parse(bad).is_empty());
        }
    }

    #[test]
    fn it_asks_after_a_pause_and_takes_only_the_last_answer() {
        let now = Instant::now();
        let mut remote = Remote::default();
        remote.typed(Some("one".into()), now);
        assert_eq!(remote.due(now + Duration::from_millis(100)), None);
        remote.typed(Some("two".into()), now + Duration::from_millis(100));
        assert_eq!(remote.due(now + Duration::from_millis(200)), None);
        assert_eq!(
            remote.due(now + Duration::from_millis(250)).as_deref(),
            Some("two")
        );
        remote.sent(FetchId(1));
        remote.typed(Some("three".into()), now + Duration::from_millis(300));
        assert!(!remote.takes(FetchId(1)), "an answer to older text");
        remote.sent(FetchId(2));
        assert!(remote.takes(FetchId(2)));
        assert!(!remote.takes(FetchId(2)));
        remote.typed(None, now);
        assert_eq!(remote.due(now + Duration::from_secs(1)), None);
    }
}
