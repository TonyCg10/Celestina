//! What the engine is told of the person's settings (threat model 11, P1 to P7): one plain struct, applied before the first profile and on every change.

/// Who resolves names. A provider gets them over HTTPS, which also lets
/// Chromium hide the host in the handshake (ECH) on sites that publish a key.
/// It is the only resolver then: names only the local network knows fail.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SecureDns {
    #[default]
    System,
    Cloudflare,
    Quad9,
    Mullvad,
    /// The person's own RFC 8484 template, already checked.
    Own(String),
}

impl SecureDns {
    /// The provider's RFC 8484 template, `None` for the system resolver.
    pub fn template(&self) -> Option<&str> {
        match self {
            SecureDns::System => None,
            SecureDns::Cloudflare => Some("https://chrome.cloudflare-dns.com/dns-query"),
            SecureDns::Quad9 => Some("https://dns.quad9.net/dns-query"),
            SecureDns::Mullvad => Some("https://dns.mullvad.net/dns-query"),
            SecureDns::Own(template) => Some(template),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ProxyPolicy {
    /// Straight to each host; the environment's proxy variables are ignored.
    #[default]
    Direct,
    /// What the environment or the desktop names.
    System,
    /// One server for everything, already checked (`http://host:port`).
    Server(String),
}

/// The addresses WebRTC may tell a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WebRtcPolicy {
    #[default]
    PublicOnly,
    /// None: only traffic through a proxy.
    Hidden,
    All,
}

/// Top-level `http:` navigations (threat model 5.2 rule 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HttpPolicy {
    /// Held for the person, except on a local host.
    #[default]
    Ask,
    /// Refused, except on loopback.
    Never,
    Allow,
}

/// Top-level navigations to a listed host (threat model 5.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhishingPolicy {
    /// Held for the person.
    #[default]
    Warn,
    /// Refused, a host passed before included.
    Block,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutoplayPolicy {
    /// Without sound; sound waits for a gesture.
    #[default]
    Muted,
    Sound,
    /// Nothing plays before a gesture, muted or not.
    Never,
}

/// The most frames a second a page is drawn at.
pub const MAX_FRAME_RATE: u32 = 240;

/// Everything Chromium must know of the settings. `Default` lowers no
/// protection except the resolver, which the caller names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    pub dns: SecureDns,
    pub proxy: ProxyPolicy,
    pub webrtc: WebRtcPolicy,
    pub http: HttpPolicy,
    pub phishing: PhishingPolicy,
    /// Connections and prefetches before a link is opened.
    pub preload: bool,
    pub third_party_cookies: bool,
    pub autoplay: AutoplayPolicy,
    /// CSS px; 0 sets none.
    pub min_font: i32,
    /// The zoom of a site without one of its own, percent.
    pub zoom: u32,
    /// Of a view on screen; a hidden one draws one frame a second.
    pub frame_rate: u32,
    /// Cookies and cache of every open profile go when Berilo exits.
    pub clear_on_exit: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            dns: SecureDns::default(),
            proxy: ProxyPolicy::default(),
            webrtc: WebRtcPolicy::default(),
            http: HttpPolicy::default(),
            phishing: PhishingPolicy::default(),
            preload: false,
            third_party_cookies: false,
            autoplay: AutoplayPolicy::default(),
            min_font: 0,
            zoom: 100,
            frame_rate: 60,
            clear_on_exit: false,
        }
    }
}
