//! The web source: one search URL for the default browser to open.

use super::bounded;

/// The search engine's URL up to the query.
pub const SEARCH_URL: &str = "https://duckduckgo.com/?q=";

/// The URL that searches `query`: `None` for a blank one. The query is
/// trimmed, cut to its first line and [`MAX_TEXT`](super::MAX_TEXT) characters, and every byte
/// outside `A-Z a-z 0-9 - _ . ~` is percent-encoded. The shell makes no
/// request: the default browser opens the URL.
#[must_use]
pub fn url(query: &str) -> Option<String> {
    let query = bounded(query.trim());
    let query = query.trim_end();
    if query.is_empty() {
        return None;
    }
    let mut url = String::with_capacity(SEARCH_URL.len() + query.len());
    url.push_str(SEARCH_URL);
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_is_percent_encoded_byte_by_byte() {
        let got = url("rust lifetimes \u{f1}&q=1");
        assert_eq!(
            got.as_deref(),
            Some("https://duckduckgo.com/?q=rust%20lifetimes%20%C3%B1%26q%3D1")
        );
        assert_eq!(
            url("AZaz09-_.~").as_deref(),
            Some("https://duckduckgo.com/?q=AZaz09-_.~")
        );
    }

    #[test]
    fn a_blank_query_has_no_url_and_a_long_one_is_cut() {
        assert_eq!(url(""), None);
        assert_eq!(url("  \t "), None);
        assert_eq!(
            url("\nsecond").as_deref(),
            Some("https://duckduckgo.com/?q=second")
        );
        let long = url(&"a".repeat(10_000)).unwrap_or_default();
        assert_eq!(long.len(), SEARCH_URL.len() + super::super::MAX_TEXT);
        assert_eq!(
            url("one\ntwo").as_deref(),
            Some("https://duckduckgo.com/?q=one")
        );
    }
}
