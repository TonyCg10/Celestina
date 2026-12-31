//! The typed values of Berilo's settings: one enum per choice, each with the word `ajustes.toml` keeps.

/// A choice of a settings menu, in the menu's order.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];
    /// The word the file keeps.
    fn word(self) -> &'static str;

    fn index(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }
    fn at(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
    fn named(word: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|c| c.word() == word)
    }
}

/// Declares choices: variants in menu order with their file word; the
/// variant after `default` is the safe value a fresh file gives.
macro_rules! choices {
    ($($(#[$doc:meta])* $name:ident default $default:ident { $($variant:ident = $word:literal),+ $(,)? })+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }
        impl Default for $name {
            fn default() -> Self { Self::$default }
        }
        impl Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$variant),+];
            fn word(self) -> &'static str {
                match self { $(Self::$variant => $word),+ }
            }
        }
    )+};
}

choices! {
    /// What a start shows.
    Start default Resume { Resume = "resume", Pinned = "pinned", Home = "home" }
    /// What a new tab shows; `Address` is `Settings::new_tab_address`.
    NewTab default Home { Home = "home", Blank = "blank", Address = "address" }
    WindowSize default Remember { Remember = "remember", Fixed = "fixed" }
    /// Where a link of another app opens.
    ExternalLinks default Tab { Tab = "tab", Window = "window", AskProfile = "ask-profile" }
    Print default Viewer { Viewer = "viewer", Save = "save" }
    Side default Left { Left = "left", Right = "right" }
    Density default Normal { Normal = "normal", Compact = "compact" }
    /// What the icon column's top bar holds; its order is `Settings::bar_order`.
    BarItem default Space { Space = "space", Back = "back", Forward = "forward", Reload = "reload", Home = "home", Address = "address", Downloads = "downloads", Settings = "settings" }
    /// What the icon column holds; its order is `Settings::column_order`.
    ColumnItem default Profile { Profile = "profile", Pinned = "pinned", Tabs = "tabs", NewTab = "new-tab" }
    /// The icon column's top bar and column.
    BarThickness default Thin { Thin = "thin", Medium = "medium", Wide = "wide" }
    PinColumns default Four { Three = "3", Four = "4", Five = "5" }
    CompactDelay default Ms250 { None = "0", Ms250 = "250", Ms500 = "500" }
    DarkMode default Auto { Auto = "auto", Always = "always", Dimmed = "dimmed", Off = "off" }
    Zoom default P100 { P90 = "90", P100 = "100", P110 = "110", P125 = "125" }
    MinFont default None { None = "0", Px12 = "12", Px14 = "14" }
    FrameRate default Fps60 { Fps30 = "30", Fps60 = "60", Display = "display" }
    /// How long a tab idles before it sleeps.
    SleepAfter default Hour1 { Min15 = "15m", Hour1 = "1h", Hours4 = "4h", Hours12 = "12h", Never = "never" }
    AfterClose default Neighbour { LastUsed = "last-used", Neighbour = "neighbour" }
    MiddleClick default Behind { Behind = "behind", Show = "show" }
    SuggestCount default Eight { Five = "5", Eight = "8", Twelve = "12" }
    HomeCount default Eight { Four = "4", Eight = "8", Twelve = "12", Sixteen = "16" }
    /// Who resolves names; `Own` is `Settings::dns_template`.
    Dns default Cloudflare { Cloudflare = "cloudflare", Quad9 = "quad9", Mullvad = "mullvad", Own = "own", System = "sistema" }
    /// Top-level `http:` pages.
    HttpsOnly default Ask { Ask = "ask", Never = "never", Allow = "allow" }
    /// `Manual` is `Settings::proxy_server`.
    Proxy default None { None = "none", System = "system", Manual = "manual" }
    /// The addresses WebRTC tells a page.
    WebRtc default PublicOnly { PublicOnly = "public", Hidden = "hidden", All = "all" }
    ThirdPartyCookies default Block { Block = "block", Allow = "allow" }
    /// What a page's request for a permission gets when the site has no
    /// stored decision.
    Permission default Ask { Ask = "ask", Block = "block", Allow = "allow" }
    /// The same for a kind that can never be allowed everywhere.
    Guarded default Block { Block = "block", Ask = "ask" }
    ScreenShare default Ask { Ask = "ask", Block = "block" }
    Popups default AfterClick { AfterClick = "click", Block = "block", Allow = "allow" }
    Autoplay default Muted { Muted = "muted", Sound = "sound", Never = "never" }
    ExternalApps default Ask { Ask = "ask", Never = "never" }
    /// Refusals of one kind before a site's visit stops asking.
    SilenceAfter default Three { One = "1", Three = "3", Never = "never" }
    /// Scam and malware sites.
    Phishing default Warn { Warn = "warn", Block = "block", Off = "off" }
    /// The hosts whose certificate error may be passed.
    Certificates default Local { Local = "local", Never = "never", Any = "any" }
    CertificateMemory default Tab { Tab = "tab", Week = "week", Always = "always" }
    EngineNotice default Weeks6 { Weeks2 = "2w", Weeks6 = "6w", Months3 = "3m" }
    ListsEvery default Day { Hours6 = "6h", Day = "24h", Week = "7d" }
    /// `Other` is `Settings::download_dir`.
    DownloadFolder default Standard { Standard = "standard", Other = "other" }
    ManyDownloads default Ask { Ask = "ask", Block = "block", Allow = "allow" }
    DangerousFiles default Stop { Stop = "stop", Warn = "warn" }
    /// How long history is kept.
    History default Days90 { Off = "off", Days30 = "30d", Days90 = "90d", Year = "1y", Always = "always" }
    OnExit default Keep { Keep = "keep", Clear = "clear" }
    VaultLock default Min15 { Min1 = "1", Min5 = "5", Min15 = "15", Min30 = "30", Min60 = "60" }
    VaultConfirm default First { First = "first", Always = "always", Never = "never" }
    VaultMatch default Domain { Domain = "domain", Host = "host" }
    /// How long a copied secret stays in the clipboard.
    VaultClipboard default Sec30 { Sec10 = "10s", Sec30 = "30s", Min2 = "2m", Never = "never" }
    VaultSync default Hour1 { Min15 = "15m", Hour1 = "1h", Hours6 = "6h" }
    /// `Own` is `Settings::vault_url`.
    VaultServer default Bitwarden { Bitwarden = "bitwarden", Own = "own" }
    /// The image viewer's size: 35, 50 or 70 % of the page.
    ImageZoomSize default Medium { Small = "small", Medium = "medium", Large = "large" }
}

impl ImageZoomSize {
    /// The next size up or down; an end of the scale stays.
    pub fn step(self, up: bool) -> Self {
        let next = if up {
            self.index() + 1
        } else {
            self.index().saturating_sub(1)
        };
        Self::at(next).unwrap_or(self)
    }
}

/// Choices that stand for a number read it from their file word.
macro_rules! numbers {
    ($($name:ident -> $ty:ty),+) => {$(
        impl $name {
            pub fn number(self) -> $ty { self.word().parse().unwrap_or_default() }
        }
    )+};
}
numbers!(PinColumns -> usize, CompactDelay -> u64, Zoom -> u32, MinFont -> i32, SuggestCount -> usize, HomeCount -> usize, VaultLock -> u32);

const DAY: u64 = 24 * 3600;

impl SleepAfter {
    /// Minutes of the profile's timer; 0 turns it off.
    pub fn minutes(self) -> u32 {
        match self {
            Self::Min15 => 15,
            Self::Hour1 => 60,
            Self::Hours4 => 240,
            Self::Hours12 => 720,
            Self::Never => 0,
        }
    }
}

impl SilenceAfter {
    pub fn refusals(self) -> Option<u32> {
        match self {
            Self::One => Some(1),
            Self::Three => Some(3),
            Self::Never => None,
        }
    }
}

impl EngineNotice {
    pub fn days(self) -> u64 {
        match self {
            Self::Weeks2 => 14,
            Self::Weeks6 => 42,
            Self::Months3 => 90,
        }
    }
}

impl ListsEvery {
    pub fn secs(self) -> u64 {
        match self {
            Self::Hours6 => 6 * 3600,
            Self::Day => DAY,
            Self::Week => 7 * DAY,
        }
    }
}

impl CertificateMemory {
    /// How long an accepted exception is remembered on disk: `Some(0)` not
    /// at all, `None` without end.
    pub fn secs(self) -> Option<u64> {
        match self {
            Self::Tab => Some(0),
            Self::Week => Some(7 * DAY),
            Self::Always => None,
        }
    }
}

impl History {
    /// Days kept: `Some(0)` nothing is written, `None` without end.
    pub fn days(self) -> Option<u32> {
        match self {
            Self::Off => Some(0),
            Self::Days30 => Some(30),
            Self::Days90 => Some(90),
            Self::Year => Some(365),
            Self::Always => None,
        }
    }
}

impl VaultClipboard {
    pub fn secs(self) -> Option<u64> {
        match self {
            Self::Sec10 => Some(10),
            Self::Sec30 => Some(30),
            Self::Min2 => Some(120),
            Self::Never => None,
        }
    }
}

impl VaultSync {
    pub fn secs(self) -> u32 {
        match self {
            Self::Min15 => 900,
            Self::Hour1 => 3600,
            Self::Hours6 => 6 * 3600,
        }
    }
}
