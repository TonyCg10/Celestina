//! What text typed in the address bar becomes (threat model 5.2, rules 7–8):
//! a URL to load, a search, or nothing. Nothing here leaves the machine.

use url::{Host, Url};

/// A search engine a keyword names; `{}` takes the encoded query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Engine {
    pub keyword: &'static str,
    pub template: &'static str,
}

/// DuckDuckGo, used for bare words.
pub const DEFAULT_ENGINE: Engine = Engine {
    keyword: "d",
    template: "https://duckduckgo.com/?q={}",
};

/// Keyword engines: `g fresas` searches Google.
pub const ENGINES: &[Engine] = &[
    DEFAULT_ENGINE,
    Engine {
        keyword: "g",
        template: "https://www.google.com/search?q={}",
    },
    Engine {
        keyword: "w",
        template: "https://es.wikipedia.org/w/index.php?search={}",
    },
    Engine {
        keyword: "y",
        template: "https://www.youtube.com/results?search_query={}",
    },
];

/// What typed text becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// Load this URL. `upgraded`: typed without a scheme and tried as
    /// `https://`; if that fails the app may ask before `http://`.
    Load {
        url: Url,
        upgraded: bool,
    },
    Search(Url),
    /// A scheme that never loads from the bar (`data:`, `javascript:`,
    /// `file:` and the rest), or nothing typed.
    Refused,
}

/// Interprets typed text; bare words search with [`DEFAULT_ENGINE`].
pub fn interpret(text: &str) -> Input {
    interpret_with(text, DEFAULT_ENGINE.template, &[])
}

/// [`interpret`] with the template `default` for bare words and `own` as the
/// person's engines, keyword and template, beside [`ENGINES`].
pub fn interpret_with(text: &str, default: &str, own: &[(String, String)]) -> Input {
    let text = text.trim();
    if text.is_empty() {
        return Input::Refused;
    }
    if let Some((keyword, query)) = text.split_once(' ') {
        let house = ENGINES.iter().find(|e| e.keyword == keyword);
        let template = house
            .map(|e| e.template)
            .or_else(|| own.iter().find(|(k, _)| k == keyword).map(|(_, t)| &**t));
        if let Some(template) = template {
            let query = query.trim();
            if !query.is_empty() {
                return search(template, query);
            }
        }
    }
    if text.contains(char::is_whitespace) {
        return search(default, text);
    }
    if let Some(input) = with_scheme(text) {
        return input;
    }
    match Url::parse(&format!("https://{text}")) {
        Ok(url) if looks_like_host(&url, text) => Input::Load {
            url: without_userinfo(url),
            upgraded: true,
        },
        _ => search(default, text),
    }
}

/// Text that starts with a scheme: web schemes load, `about:blank` loads,
/// any other scheme is refused. `host:port` is not a scheme.
fn with_scheme(text: &str) -> Option<Input> {
    let url = Url::parse(text).ok()?;
    match url.scheme() {
        "http" | "https" if url.host().is_some() => Some(Input::Load {
            url: without_userinfo(url),
            upgraded: false,
        }),
        "about" if url.path() == "blank" => Some(Input::Load {
            url,
            upgraded: false,
        }),
        // `localhost:8080` parses with scheme `localhost`: a host and port.
        _ if is_host_port(text) => None,
        // `user:pw@example.com` parses with scheme `user`: user information
        // before a host, dropped once read as `https://`.
        _ if text
            .split('/')
            .next()
            .is_some_and(|head| head.contains('@')) =>
        {
            None
        }
        _ => Some(Input::Refused),
    }
}

fn is_host_port(text: &str) -> bool {
    text.split_once(':')
        .and_then(|(_, rest)| rest.split('/').next())
        .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
}

/// A host worth loading: an IPv6 address, a typed dotted-quad IPv4,
/// `localhost`, or a name with a dot and a public suffix (`fresas` alone is
/// a search; so are `2026` and `3.14`, which the URL parser reads as IPv4).
fn looks_like_host(url: &Url, text: &str) -> bool {
    match url.host() {
        Some(Host::Ipv4(_)) => is_dotted_quad(text),
        Some(Host::Ipv6(_)) => true,
        Some(Host::Domain(name)) => {
            name == "localhost"
                || name.ends_with(".localhost")
                || psl::suffix(name.as_bytes())
                    .is_some_and(|suffix| suffix.is_known() && suffix.as_bytes() != name.as_bytes())
        }
        None => false,
    }
}

/// The host part of typed text (no user information, port, path, query)
/// is exactly `a.b.c.d` with decimal digits.
fn is_dotted_quad(text: &str) -> bool {
    let authority = text.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn without_userinfo(mut url: Url) -> Url {
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// The address that searches `query` with `template`, whatever it looks like.
pub fn search_url(template: &str, query: &str) -> Option<Url> {
    match search(template, query) {
        Input::Search(url) => Some(url),
        _ => None,
    }
}

fn search(template: &str, query: &str) -> Input {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    match Url::parse(&template.replace("{}", &encoded)) {
        Ok(url) => Input::Search(url),
        Err(_) => Input::Refused,
    }
}

/// The address a tab opens for text from outside the window (the command
/// line, another launch): a web URL or `about:blank` as given, a bare host
/// read as the bar reads it, and `file:` only when `file_ok` (Berilo's own
/// command line at start). `None`: nothing opens.
pub fn outside_url(text: &str, file_ok: bool) -> Option<String> {
    let text = text.trim();
    if crate::tab::is_restorable_url(text) {
        return Some(text.to_owned());
    }
    let file = match url::Url::parse(text) {
        Ok(url) => (url.scheme() == "file").then_some(url),
        Err(_) if text.starts_with('/') => url::Url::from_file_path(text).ok(),
        Err(_) => None,
    };
    if let Some(file) = file {
        return file_ok.then(|| file.to_string());
    }
    match interpret(text) {
        Input::Load { url, .. } => Some(url.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> (String, bool) {
        match interpret(text) {
            Input::Load { url, upgraded } => (url.to_string(), upgraded),
            other => panic!("{text:?} gave {other:?}"),
        }
    }

    fn searched(text: &str) -> String {
        match interpret(text) {
            Input::Search(url) => url.to_string(),
            other => panic!("{text:?} gave {other:?}"),
        }
    }

    #[test]
    fn keyword_search_builds_url() {
        assert_eq!(
            searched("g fresas con nata"),
            "https://www.google.com/search?q=fresas+con+nata"
        );
        assert_eq!(
            searched("w a&b"),
            "https://es.wikipedia.org/w/index.php?search=a%26b"
        );
    }

    #[test]
    fn bare_word_searches() {
        assert_eq!(searched("fresas"), "https://duckduckgo.com/?q=fresas");
        assert_eq!(
            searched("dos palabras"),
            "https://duckduckgo.com/?q=dos+palabras"
        );
        assert_eq!(
            searched("readme.notatld"),
            "https://duckduckgo.com/?q=readme.notatld"
        );
    }

    #[test]
    fn bare_word_searches_with_the_chosen_engine() {
        let google = ENGINES[1].template;
        let url = match interpret_with("fresas", google, &[]) {
            Input::Search(url) => url.to_string(),
            other => format!("{other:?}"),
        };
        assert_eq!(url, "https://www.google.com/search?q=fresas");
        assert_eq!(searched("d fresas"), "https://duckduckgo.com/?q=fresas");
    }

    #[test]
    fn an_own_keyword_searches_with_its_template() {
        let own = [("r".to_owned(), "https://r.example/?s={}".to_owned())];
        let found = |text| match interpret_with(text, DEFAULT_ENGINE.template, &own) {
            Input::Search(url) => url.to_string(),
            other => format!("{other:?}"),
        };
        assert_eq!(found("r dos tres"), "https://r.example/?s=dos+tres");
        assert_eq!(found("g x"), "https://www.google.com/search?q=x");
    }

    #[test]
    fn bare_host_upgrades_to_https() {
        assert_eq!(
            load("example.com"),
            ("https://example.com/".to_owned(), true)
        );
        assert_eq!(
            load("example.com/a?b"),
            ("https://example.com/a?b".to_owned(), true)
        );
        assert_eq!(
            load("localhost:8080"),
            ("https://localhost:8080/".to_owned(), true)
        );
        assert_eq!(
            load("192.168.1.1"),
            ("https://192.168.1.1/".to_owned(), true)
        );
        assert_eq!(
            load("http://example.com"),
            ("http://example.com/".to_owned(), false)
        );
    }

    #[test]
    fn bare_numbers_search_not_ipv4() {
        for text in ["2026", "3.14", "1.2.3", "10.5", "0x7f.1"] {
            assert!(matches!(interpret(text), Input::Search(_)), "{text}");
        }
        assert_eq!(load("10.0.0.1:8080/x").0, "https://10.0.0.1:8080/x");
    }

    #[test]
    fn typed_userinfo_is_dropped() {
        assert_eq!(
            load("https://bank.example@evil.example/").0,
            "https://evil.example/"
        );
        assert_eq!(load("user:pw@example.com").0, "https://example.com/");
    }

    #[test]
    fn other_schemes_never_load() {
        for text in [
            "javascript:alert(1)",
            "data:text/html,x",
            "file:///etc/passwd",
            "chrome://settings",
        ] {
            assert_eq!(interpret(text), Input::Refused, "{text}");
        }
        assert_eq!(load("about:blank").0, "about:blank");
    }

    #[test]
    fn outside_addresses_filtered_by_source() {
        for bad in [
            "data:text/html,x",
            "javascript:alert(1)",
            "chrome://settings",
            "fresas",
        ] {
            assert_eq!(outside_url(bad, true), None, "{bad}");
        }
        assert_eq!(
            outside_url("file:///home/a/x.html", false),
            None,
            "file: from another launch"
        );
        assert_eq!(outside_url("/home/a/x.html", false), None);
        assert_eq!(
            outside_url("file:///home/a/x.html", true).as_deref(),
            Some("file:///home/a/x.html")
        );
        assert_eq!(
            outside_url("/home/a/x.html", true).as_deref(),
            Some("file:///home/a/x.html")
        );
        assert_eq!(
            outside_url("b.example.org/x", false).as_deref(),
            Some("https://b.example.org/x")
        );
        assert_eq!(
            outside_url("https://a.example/", false).as_deref(),
            Some("https://a.example/")
        );
    }
}
