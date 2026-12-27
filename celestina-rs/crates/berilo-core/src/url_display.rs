//! What the address bar shows for a committed URL (threat model 5.2, rules
//! 1–3, 5–7): the site in bold, never a path, punycode and look-alike chips.

use url::{Host, Url};

use crate::confusables::{label_is_displayable, KnownSites};

/// What kind of address a view holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Web {
        secure: bool,
    },
    Blank,
    Srcdoc,
    /// `blob:` with the site of its inner origin, when it has one.
    Blob {
        site: Option<String>,
    },
    File,
    /// Any other scheme; it is shown by name only.
    Other(String),
}

/// The bar's text when not focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub kind: Kind,
    /// Subdomains with their trailing dot, shown normal; empty for none.
    pub prefix: String,
    /// The registrable domain (or the whole host when it has none), bold.
    pub site: String,
    /// A port that is not the scheme's default.
    pub port: Option<u16>,
    /// A label could not show as Unicode: the host is shown as punycode.
    pub punycode: bool,
    /// The known site this one's skeleton matches (`"Se parece a <site>"`).
    pub looks_like: Option<String>,
}

impl Display {
    /// `http:` gets the `"No seguro"` chip.
    pub fn not_secure(&self) -> bool {
        self.kind == Kind::Web { secure: false }
    }

    /// The text in `max` characters: subdomains elided on the left with `…`,
    /// the site never here (the bar may cut its start). Returns (prefix, site, port suffix).
    pub fn fitted(&self, max: usize) -> (String, &str, String) {
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        let room = max.saturating_sub(self.site.chars().count() + port.chars().count());
        let len = self.prefix.chars().count();
        let prefix = if len <= room {
            self.prefix.clone()
        } else if room <= 1 {
            String::new()
        } else {
            let keep: String = self.prefix.chars().skip(len - (room - 1)).collect();
            format!("\u{2026}{keep}")
        };
        (prefix, &self.site, port)
    }
}

/// The bar's text for a committed URL when not focused.
pub fn display(url: &Url, known: &KnownSites) -> Display {
    let empty = |kind| Display {
        kind,
        prefix: String::new(),
        site: String::new(),
        port: None,
        punycode: false,
        looks_like: None,
    };
    match url.scheme() {
        "http" | "https" => {}
        "about" if url.path() == "srcdoc" => return empty(Kind::Srcdoc),
        "about" => return empty(Kind::Blank),
        "file" => return empty(Kind::File),
        "blob" => {
            let site = Url::parse(url.path())
                .ok()
                .filter(|inner| matches!(inner.scheme(), "http" | "https"))
                .map(|inner| display(&inner, known).site);
            return empty(Kind::Blob { site });
        }
        other => return empty(Kind::Other(other.to_owned())),
    }
    let secure = url.scheme() == "https";
    let mut shown = empty(Kind::Web { secure });
    shown.port = url.port();
    match url.host() {
        Some(Host::Domain(ascii)) => {
            let (prefix, site) = split_site(ascii);
            let unicode = to_unicode(ascii);
            shown.punycode = unicode.is_none();
            shown.looks_like = known
                .imitated(&unicode_site(&unicode, site))
                .map(str::to_owned);
            let (prefix_u, site_u) = match &unicode {
                Some(host) => split_at_labels(host, label_count(prefix)),
                None => (prefix.to_owned(), site.to_owned()),
            };
            shown.prefix = prefix_u;
            shown.site = site_u;
        }
        Some(Host::Ipv4(ip)) => shown.site = ip.to_string(),
        Some(Host::Ipv6(ip)) => shown.site = format!("[{ip}]"),
        None => {}
    }
    shown
}

/// The bar's text when focused: the full URL without user information (rule 2).
pub fn focused(url: &Url) -> String {
    let mut clean = url.clone();
    // Both only fail for URLs that cannot carry user information.
    let _ = clean.set_username("");
    let _ = clean.set_password(None);
    clean.to_string()
}

/// (subdomains with trailing dot, registrable domain) of an ASCII host.
fn split_site(host: &str) -> (&str, &str) {
    let site = psl::domain_str(host).unwrap_or(host);
    let prefix = host.strip_suffix(site).unwrap_or("");
    (prefix, site)
}

fn label_count(prefix: &str) -> usize {
    prefix.split('.').filter(|label| !label.is_empty()).count()
}

/// Splits a host after `n` labels: (first `n` labels with trailing dot, rest).
fn split_at_labels(host: &str, n: usize) -> (String, String) {
    let labels: Vec<&str> = host.split('.').collect();
    let n = n.min(labels.len().saturating_sub(1));
    let prefix: String = labels
        .iter()
        .take(n)
        .map(|label| format!("{label}."))
        .collect();
    (prefix, labels[n..].join("."))
}

/// The registrable part to compare with known sites: Unicode when shown so,
/// else the punycode site decoded label by label (skeletons fold accents).
fn unicode_site(unicode: &Option<String>, ascii_site: &str) -> String {
    let labels = ascii_site.split('.').count();
    let host = unicode.clone().unwrap_or_else(|| {
        let (decoded, _) = idna::domain_to_unicode(ascii_site);
        decoded
    });
    let all: Vec<&str> = host.split('.').collect();
    all[all.len().saturating_sub(labels)..].join(".")
}

/// The host in Unicode, when every label may show so (rule 3).
fn to_unicode(ascii: &str) -> Option<String> {
    let (decoded, result) = idna::domain_to_unicode(ascii);
    result.ok()?;
    decoded
        .split('.')
        .all(label_is_displayable)
        .then_some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(url: &str) -> Display {
        let mut known = KnownSites::default();
        known.extend(["paypal.com", "bancosantander.es", "google.com"]);
        display(&Url::parse(url).unwrap(), &known)
    }

    #[test]
    fn path_never_shown() {
        let d = show("https://www.example.com/secret/path?q=1#frag");
        assert_eq!(
            (d.prefix.as_str(), d.site.as_str()),
            ("www.", "example.com")
        );
        let (prefix, site, port) = d.fitted(80);
        assert!(!format!("{prefix}{site}{port}").contains("secret"));
    }

    #[test]
    fn subdomain_not_bold() {
        let d = show("https://login.accounts.example.co.uk/");
        assert_eq!(d.prefix, "login.accounts.");
        assert_eq!(d.site, "example.co.uk");
    }

    #[test]
    fn site_never_elided() {
        let d = show("https://a.very.long.chain.of.subdomains.example.com/");
        let (prefix, site, _) = d.fitted(16);
        assert_eq!(site, "example.com");
        assert!(prefix.starts_with('\u{2026}'));
        assert!(prefix.chars().count() + site.chars().count() <= 16);
        let (prefix, site, _) = d.fitted(3);
        assert_eq!((prefix.as_str(), site), ("", "example.com"));
    }

    #[test]
    fn userinfo_never_shown() {
        let url = Url::parse("https://paypal.com:pw@evil.example/").unwrap();
        assert_eq!(focused(&url), "https://evil.example/");
        let d = show("https://paypal.com@evil.example/");
        assert_eq!(d.site, "evil.example");
    }

    #[test]
    fn paypal_cyrillic_shows_punycode() {
        let d = show("https://p\u{430}ypal.com/");
        assert!(d.punycode);
        assert!(d.site.starts_with("xn--"));
    }

    #[test]
    fn non_latin_label_is_punycode() {
        let d = show("https://\u{3b5}\u{3bb}\u{3bb}\u{3ac}\u{3b4}\u{3b1}.gr/");
        assert!(d.punycode);
        assert!(d.site.starts_with("xn--"));
    }

    #[test]
    fn mixed_script_label_warns() {
        let d = show("https://shop.g\u{43e}ogle-deals.com/");
        assert!(d.punycode);
        assert!(d.site.is_ascii());
    }

    #[test]
    fn latin_accents_show_as_unicode() {
        let d = show("https://www.espa\u{f1}a.es/");
        assert!(!d.punycode);
        assert_eq!(d.site, "espa\u{f1}a.es");
        assert_eq!(d.prefix, "www.");
    }

    #[test]
    fn diacritic_lookalike_of_known_site_warns() {
        let d = show("https://b\u{e1}ncosantander.es/");
        assert_eq!(d.looks_like.as_deref(), Some("bancosantander.es"));
    }

    #[test]
    fn ascii_lookalike_warns() {
        let d = show("https://paypa1.com/");
        assert!(!d.punycode);
        assert_eq!(d.looks_like.as_deref(), Some("paypal.com"));
        assert_eq!(show("https://paypal.com/").looks_like, None);
    }

    #[test]
    fn http_is_not_secure_and_odd_port_shows() {
        let d = show("http://example.com:8080/");
        assert!(d.not_secure());
        assert_eq!(d.port, Some(8080));
        assert_eq!(show("https://example.com:443/").port, None);
    }

    #[test]
    fn other_kinds_show_by_kind() {
        assert_eq!(show("about:blank").kind, Kind::Blank);
        assert_eq!(show("about:srcdoc").kind, Kind::Srcdoc);
        assert_eq!(show("file:///etc/passwd").kind, Kind::File);
        assert_eq!(
            show("blob:https://www.example.com/1f0e").kind,
            Kind::Blob {
                site: Some("example.com".to_owned())
            }
        );
    }
}
