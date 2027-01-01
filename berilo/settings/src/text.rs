//! What a person may type beside a choice (an address, a server, a folder, a site, a filter rule), checked before it is kept.

use std::path::{Component, Path, PathBuf};

use berilo_core::download::folder_refused;

use url::Url;

/// Longest text a setting keeps, in bytes.
pub const MAX_TEXT: usize = 2048;

/// The rule a typed text must pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRule {
    /// An `http:` or `https:` page; a bare host becomes `https:`.
    Page,
    /// An RFC 8484 template: `https:`, no user information, at most `{?dns}`.
    DnsTemplate,
    /// `host:port`, or that after `http://`, `https://` or `socks5://`.
    Proxy,
    /// An absolute folder path.
    Folder,
    /// The `https:` origin of a vault server.
    VaultServer,
    /// The `https:` address of a filter list.
    List,
    /// A site, kept as its host.
    Site,
    /// One line of filter syntax.
    FilterRule,
}

fn https(text: &str) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    (url.scheme() == "https" && url.host().is_some() && bare(&url)).then_some(url)
}

fn bare(url: &Url) -> bool {
    url.username().is_empty() && url.password().is_none()
}

impl TextRule {
    /// The text as it is kept, or `None` when the rule refuses it.
    pub fn clean(self, text: &str) -> Option<String> {
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_TEXT || text.chars().any(char::is_control) {
            return None;
        }
        // Encoding may lengthen it, and it is checked again when read.
        self.form(text).filter(|kept| kept.len() <= MAX_TEXT)
    }

    fn form(self, text: &str) -> Option<String> {
        match self {
            Self::Page => {
                let url = if text.contains("://") {
                    Url::parse(text).ok()?
                } else {
                    Url::parse(&format!("https://{text}")).ok()?
                };
                (matches!(url.scheme(), "http" | "https") && url.host().is_some() && bare(&url))
                    .then(|| url.to_string())
            }
            Self::DnsTemplate => {
                let plain = text.strip_suffix("{?dns}").unwrap_or(text);
                let url = https(plain)?;
                (!plain.contains(['{', '}', ' ']) && url.fragment().is_none())
                    .then(|| text.to_owned())
            }
            Self::Proxy => proxy(text),
            Self::Folder => {
                let path = Path::new(text);
                (path.is_absolute()
                    && path
                        .components()
                        .all(|c| matches!(c, Component::RootDir | Component::Normal(_))))
                .then(|| text.to_owned())
                .filter(|_| !refused_folder(path))
            }
            Self::VaultServer => {
                let url = https(text)?;
                (url.path() == "/" && url.query().is_none() && url.fragment().is_none())
                    .then(|| url.origin().ascii_serialization())
            }
            Self::List => https(text).map(|url| url.to_string()),
            Self::Site => {
                let host = match text.split_once("://") {
                    Some(("http" | "https", _)) => Url::parse(text).ok()?,
                    Some(_) => return None,
                    None => Url::parse(&format!("https://{text}")).ok()?,
                };
                bare(&host).then(|| host.host_str().map(str::to_owned))?
            }
            Self::FilterRule => Some(text.to_owned()),
        }
    }
}

/// A folder threat model 5.6 never downloads into.
pub fn refused_folder(path: &Path) -> bool {
    let var = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p: &PathBuf| p.is_absolute())
    };
    let Some(home) = var("HOME") else {
        return true;
    };
    let data = var("XDG_DATA_HOME")
        .unwrap_or_else(|| home.join(".local/share"))
        .join("berilo");
    folder_refused(path, &home, &data)
}

fn proxy(text: &str) -> Option<String> {
    let (scheme, rest) = text.split_once("://").unwrap_or(("http", text));
    if !matches!(scheme, "http" | "https" | "socks5") {
        return None;
    }
    // An unknown scheme keeps its port when parsed; a known one drops the
    // default port, which Chromium would then not infer the same way.
    let url = Url::parse(&format!("proxy://{rest}")).ok()?;
    let port = url.port()?;
    let host = url.host_str()?;
    let plain = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']'));
    (plain && bare(&url) && matches!(url.path(), "" | "/") && url.query().is_none())
        .then(|| format!("{scheme}://{host}:{port}"))
}
