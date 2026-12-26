//! House rules for link shorteners and redirect pages (threat model 5.7):
//! the destination a known redirector carries in its own URL, taken without
//! loading it. Reviewed here, never fetched. A destination must be `http:`
//! or `https:`; the caller still runs the phishing check on it.

use url::Url;

/// A redirector whose target sits in a query parameter.
struct Rule {
    host: &'static str,
    path: &'static str,
    param: &'static str,
}

const RULES: &[Rule] = &[
    Rule {
        host: "l.facebook.com",
        path: "/l.php",
        param: "u",
    },
    Rule {
        host: "lm.facebook.com",
        path: "/l.php",
        param: "u",
    },
    Rule {
        host: "www.google.com",
        path: "/url",
        param: "q",
    },
    Rule {
        host: "www.youtube.com",
        path: "/redirect",
        param: "q",
    },
    Rule {
        host: "out.reddit.com",
        path: "/",
        param: "url",
    },
    Rule {
        host: "steamcommunity.com",
        path: "/linkfilter/",
        param: "url",
    },
    Rule {
        host: "href.li",
        path: "/",
        param: "",
    },
];

/// The destination `url` redirects to, when a house rule knows it.
pub fn destination(url: &Url) -> Option<Url> {
    let host = url.host_str()?;
    let rule = RULES.iter().find(|r| {
        r.host == host
            && (url.path() == r.path || (r.path.ends_with('/') && url.path().starts_with(r.path)))
    })?;
    let target = if rule.param.is_empty() {
        url.query()?.to_owned()
    } else {
        url.query_pairs()
            .find(|(k, _)| k == rule.param)?
            .1
            .into_owned()
    };
    let target = Url::parse(&target).ok()?;
    matches!(target.scheme(), "http" | "https").then_some(target)
}

/// `url` as it is opened: with link cleaning on, the destination a known
/// redirector carries in it.
pub fn cleaned(url: &str, on: bool) -> String {
    url::Url::parse(url)
        .ok()
        .filter(|_| on)
        .and_then(|parsed| destination(&parsed))
        .map_or_else(|| url.to_owned(), |to| to.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dest(u: &str) -> Option<String> {
        destination(&Url::parse(u).ok()?).map(|u| u.to_string())
    }

    #[test]
    fn known_redirectors_yield_their_target() {
        assert_eq!(
            dest("https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.org%2Fa&h=x").as_deref(),
            Some("https://example.org/a")
        );
        assert_eq!(
            dest("https://www.google.com/url?q=https://example.org/&sa=D").as_deref(),
            Some("https://example.org/")
        );
        assert_eq!(
            dest("https://href.li/?https://example.org/b").as_deref(),
            Some("https://example.org/b")
        );
    }

    #[test]
    fn only_web_destinations_and_known_hosts() {
        assert_eq!(
            dest("https://www.google.com/url?q=javascript:alert(1)"),
            None
        );
        assert_eq!(
            dest("https://www.google.com/url?q=file:///etc/passwd"),
            None
        );
        assert_eq!(
            dest("https://evil.example/l.php?u=https://example.org/"),
            None
        );
        assert_eq!(
            dest("https://www.google.com/search?q=https://example.org/"),
            None
        );
    }

    #[test]
    fn link_cleaning_off_opens_the_redirector() {
        let url = "https://www.google.com/url?q=https://a.example/x";
        assert_eq!(cleaned(url, true), "https://a.example/x");
        assert_eq!(cleaned(url, false), url);
    }
}
