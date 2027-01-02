//! Berilo's settings as data: the typed values, the registry every page row, search, risk count, restore, export and import is built from, and `ajustes.toml`.

pub mod choices;
pub mod file;
pub mod registry;
pub mod shortcuts;
pub mod text;
pub mod video;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

pub use choices::*;
pub use file::{load, parse, path, save, ticket, to_text, Loaded, BAD_FILE, FILE};
pub use registry::{
    check_words, fold, lowered, setting, ActionId, Kind, LiveId, Risk, Section, SectionWords,
    Setting, TextId, Value, Words, ALL,
};
pub use shortcuts::{Combo, Refused, ShortcutId};
pub use text::TextRule;
pub use video::VideoKey;

use berilo_core::omnibox::{DEFAULT_ENGINE, ENGINES};
pub use berilo_reader::Appearance;

/// Most entries of each list a person edits.
pub const MAX_LIST: usize = 500;

/// A search engine the person added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnEngine {
    pub keyword: String,
    pub name: String,
    /// An `https:` address where `{}` takes the encoded query.
    pub template: String,
}

impl OwnEngine {
    /// A checked engine; `None` when a part is not usable or the keyword is a
    /// house engine's.
    pub fn new(keyword: &str, name: &str, template: &str) -> Option<Self> {
        let (keyword, name, template) = (keyword.trim(), name.trim(), template.trim());
        let short = |text: &str, max: usize| {
            !text.is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
        };
        let word = short(keyword, 16) && !keyword.contains(char::is_whitespace);
        let free = !ENGINES.iter().any(|e| e.keyword == keyword);
        // The query may not choose the host: `{}` comes after it.
        let probe = url::Url::parse(&template.replacen("{}", "q", 1)).ok()?;
        let origin = probe.origin().ascii_serialization();
        let fits = template.len() <= text::MAX_TEXT
            && template.matches("{}").count() == 1
            && probe.scheme() == "https"
            && probe.username().is_empty()
            && probe.password().is_none()
            && template
                .split_once("{}")
                .and_then(|(head, _)| url::Url::parse(head).ok())
                .is_some_and(|head| {
                    head.origin().ascii_serialization() == origin
                        && template.find("{}")
                            > template.get(8..).and_then(|t| t.find('/')).map(|i| i + 8)
                });
        (word && free && short(name, 40) && fits).then(|| Self {
            keyword: keyword.to_owned(),
            name: name.to_owned(),
            template: template.to_owned(),
        })
    }
}

/// The image viewer's size: its ends, its factory value and one step, in
/// percent of the page.
pub const IMAGE_ZOOM_MIN: u32 = 20;
pub const IMAGE_ZOOM_MAX: u32 = 90;
pub const IMAGE_ZOOM_DEFAULT: u32 = 50;
pub const IMAGE_ZOOM_STEP: u32 = 5;

macro_rules! settings {
    ($($(#[$doc:meta])* $name:ident: $ty:ty = $default:expr,)+) => {
        /// Every value a person sets for the whole browser. `Default` is the
        /// factory: no default lowers a protection.
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Settings { $($(#[$doc])* pub $name: $ty,)+ }
        impl Default for Settings {
            fn default() -> Self { Self { $($name: $default,)+ } }
        }
    };
}

settings! {
    start: Start = Start::default(),
    new_tab: NewTab = NewTab::default(),
    new_tab_address: String = String::new(),
    window_size: WindowSize = WindowSize::default(),
    external_links: ExternalLinks = ExternalLinks::default(),
    print: Print = Print::default(),
    /// The right button drawn over a page goes back, forward, reloads and
    /// opens or closes tabs; off, the press is the page's at once.
    mouse_gestures: bool = true,
    /// Pages in other languages have the button that translates them.
    translate_offer: bool = true,
    /// The language a page without a rule is offered in.
    translate_to: berilo_translate::Lang = berilo_translate::Lang::SPANISH,

    sidebar_side: Side = Side::default(),
    density: Density = Density::default(),
    bar_thickness: BarThickness = BarThickness::default(),
    /// Every item once, in the order the bar shows them.
    bar_order: Vec<BarItem> = BarItem::ALL.to_vec(),
    /// Every block once, from the top of the column.
    column_order: Vec<ColumnItem> = ColumnItem::ALL.to_vec(),
    pin_columns: PinColumns = PinColumns::default(),
    compact_delay: CompactDelay = CompactDelay::default(),
    dark: DarkMode = DarkMode::default(),
    zoom: Zoom = Zoom::default(),
    min_font: MinFont = MinFont::default(),
    frame_rate: FrameRate = FrameRate::default(),

    sleep: SleepAfter = SleepAfter::default(),
    sleep_pinned: bool = false,
    /// Hosts whose tabs never sleep.
    never_sleep: Vec<String> = Vec::new(),
    after_close: AfterClose = AfterClose::default(),
    middle_click: MiddleClick = MiddleClick::default(),
    wheel_tabs: bool = true,
    swipe_spaces: bool = true,
    /// The picture of a tab under the pointer; off, none is kept.
    tab_preview: bool = true,

    /// The keyword of the engine bare words search with.
    engine: String = DEFAULT_ENGINE.keyword.to_owned(),
    own_engines: Vec<OwnEngine> = Vec::new(),
    remote_suggestions: bool = false,
    suggest_tabs: bool = true,
    suggest_history: bool = true,
    suggest_bookmarks: bool = true,
    suggest_count: SuggestCount = SuggestCount::default(),
    home_sites: bool = true,
    home_count: HomeCount = HomeCount::default(),

    dns: Dns = Dns::default(),
    dns_template: String = String::new(),
    https_only: HttpsOnly = HttpsOnly::default(),
    proxy: Proxy = Proxy::default(),
    proxy_server: String = String::new(),
    webrtc: WebRtc = WebRtc::default(),
    preload: bool = false,
    third_party_cookies: ThirdPartyCookies = ThirdPartyCookies::default(),
    clean_links: bool = true,

    camera: Permission = Permission::default(),
    microphone: Permission = Permission::default(),
    screen_share: ScreenShare = ScreenShare::default(),
    notifications: Permission = Permission::default(),
    clipboard_read: Guarded = Guarded::default(),
    popups: Popups = Popups::default(),
    autoplay: Autoplay = Autoplay::default(),
    external_apps: ExternalApps = ExternalApps::default(),
    silence_after: SilenceAfter = SilenceAfter::default(),

    phishing: Phishing = Phishing::default(),
    lookalike: bool = true,
    certificates: Certificates = Certificates::default(),
    certificate_memory: CertificateMemory = CertificateMemory::default(),
    engine_notice: EngineNotice = EngineNotice::default(),

    blocker: bool = true,
    /// Ids of the house lists that are off.
    lists_off: Vec<String> = Vec::new(),
    /// `https:` addresses of the person's own lists.
    own_lists: Vec<String> = Vec::new(),
    own_rules: Vec<String> = Vec::new(),
    lists_every: ListsEvery = ListsEvery::default(),
    /// Answer the cookie notices of sites by rejecting them.
    reject_cookies: bool = true,
    /// Hosts whose notices, and those of their subdomains, are left to the
    /// person.
    cookie_sites: Vec<String> = Vec::new(),
    /// Ask SponsorBlock for the sponsored parts of a watched video and skip
    /// them; off from the factory, since the service sees part of what is
    /// watched.
    skip_sponsors: bool = false,

    download_folder: DownloadFolder = DownloadFolder::default(),
    download_dir: String = String::new(),
    ask_downloads: bool = false,
    folder_per_profile: bool = false,
    many_downloads: ManyDownloads = ManyDownloads::default(),
    open_pdfs: bool = false,
    dangerous_files: DangerousFiles = DangerousFiles::default(),

    history: History = History::default(),
    on_exit: OnExit = OnExit::default(),

    vault_lock: VaultLock = VaultLock::default(),
    vault_on_sleep: bool = true,
    vault_on_session: bool = true,
    vault_confirm: VaultConfirm = VaultConfirm::default(),
    vault_match: VaultMatch = VaultMatch::default(),
    vault_clipboard: VaultClipboard = VaultClipboard::default(),
    vault_sync: VaultSync = VaultSync::default(),
    vault_server: VaultServer = VaultServer::default(),
    /// The vault menu asks for each site's icon, so whoever serves them sees
    /// the domains of the accounts.
    vault_icons: bool = true,
    /// The accounts of the site show under a login field that gets the focus.
    vault_on_focus: bool = true,
    /// After a sign-up Berilo offers to save the account.
    vault_offer_save: bool = true,
    /// The own password is kept only in the agent's memory, so Berilo asks the
    /// master password once per start.
    vault_master_on_start: bool = false,
    vault_url: String = String::new(),

    /// Combinations that differ from the factory's; `None` turns one off.
    shortcuts: BTreeMap<ShortcutId, Option<Combo>> = BTreeMap::new(),

    /// How reading mode looks, as its own card left it; no row of the page.
    reader_look: Appearance = Appearance::default(),

    image_zoom: bool = true,
    /// The image viewer's size, in percent of the page.
    image_zoom_percent: u32 = IMAGE_ZOOM_DEFAULT,
    /// The image viewer looks for a sharper original.
    image_zoom_originals: bool = true,
    /// For that, it may read the page an image links to, which its site sees
    /// as a visit. Without effect while `image_zoom_originals` is off.
    image_zoom_linked_page: bool = true,
    /// Single keys on a page's video: skip and speed.
    video_keys: bool = true,
    /// Each [`VideoKey`]'s character, in its order; `None` has none.
    video_binds: [Option<char>; 5] = VideoKey::ALL.map(|k| Some(k.factory())),
    video_back_seconds: SkipSeconds = SkipSeconds::default(),
    video_forward_seconds: SkipSeconds = SkipSeconds::default(),
    /// Hosts no package runs on, beside the vault's own.
    package_blocked: Vec<String> = Vec::new(),
}

impl Settings {
    /// The combination of an action now; `None` when it has none.
    pub fn combo(&self, id: ShortcutId) -> Option<Combo> {
        self.shortcuts.get(&id).copied().unwrap_or_else(|| {
            let factory = id.factory();
            // The finder, reading mode and the zoom's pause came after people
            // had keys of their own: one of theirs on these factory keys
            // stays, and they have none.
            let late = matches!(
                id,
                ShortcutId::Finder | ShortcutId::Reader | ShortcutId::ImageZoom
            );
            let taken = late && self.shortcuts.values().any(|c| *c == Some(factory));
            (!taken).then_some(factory)
        })
    }

    /// Whether `id` may take `combo` now.
    pub fn may_take(&self, id: ShortcutId, combo: Combo) -> Result<(), Refused> {
        combo.check()?;
        match ShortcutId::ALL
            .into_iter()
            .find(|other| *other != id && self.combo(*other) == Some(combo))
        {
            Some(other) => Err(Refused::Taken(other)),
            None => Ok(()),
        }
    }

    /// Gives `id` a combination, or none.
    pub fn set_combo(&mut self, id: ShortcutId, combo: Option<Combo>) -> Result<(), Refused> {
        if let Some(combo) = combo {
            self.may_take(id, combo)?;
        }
        if combo == Some(id.factory()) {
            self.shortcuts.remove(&id);
        } else {
            self.shortcuts.insert(id, combo);
        }
        Ok(())
    }

    /// Whether the cookie notices of a page on `host` are rejected.
    pub fn rejects_cookies_on(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.');
        self.reject_cookies
            && !self.cookie_sites.iter().any(|site| {
                host.strip_suffix(site.trim_end_matches('.'))
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
    }

    /// The character of a video key, or none.
    pub fn video_key(&self, key: VideoKey) -> Option<char> {
        self.video_binds[key as usize]
    }

    /// Gives a video key a character, or none; one character does one thing.
    pub fn set_video_key(&mut self, key: VideoKey, to: Option<char>) -> Result<(), Refused> {
        if let Some(c) = to {
            if !VideoKey::usable(c) {
                return Err(Refused::Unusable);
            }
            let holds = |o: &VideoKey| *o != key && self.video_key(*o) == Some(c);
            if let Some(other) = VideoKey::ALL.into_iter().find(holds) {
                return Err(Refused::TakenVideo(other));
            }
        }
        self.video_binds[key as usize] = to;
        Ok(())
    }

    /// Whether the engine keyword names a house or own engine.
    pub fn has_engine(&self, keyword: &str) -> bool {
        ENGINES.iter().any(|e| e.keyword == keyword)
            || self.own_engines.iter().any(|e| e.keyword == keyword)
    }

    /// The template bare words search with.
    pub fn engine_template(&self) -> &str {
        self.own_engines
            .iter()
            .find(|e| e.keyword == self.engine)
            .map(|e| e.template.as_str())
            .or_else(|| {
                ENGINES
                    .iter()
                    .find(|e| e.keyword == self.engine)
                    .map(|e| e.template)
            })
            .unwrap_or(DEFAULT_ENGINE.template)
    }

    /// Adds an engine; a keyword in use is refused.
    pub fn add_engine(&mut self, engine: OwnEngine) -> bool {
        if self.has_engine(&engine.keyword) || self.own_engines.len() >= MAX_LIST {
            return false;
        }
        self.own_engines.push(engine);
        true
    }

    /// Removes an own engine; the one in use falls back to the default.
    pub fn remove_engine(&mut self, keyword: &str) {
        self.own_engines.retain(|e| e.keyword != keyword);
        if !self.has_engine(&self.engine) {
            self.engine = DEFAULT_ENGINE.keyword.to_owned();
        }
    }

    /// Takes from `now` the texts of the options not chosen: a copy brings
    /// only the ones its sheet lists.
    pub fn keep_texts_of(&mut self, now: &Settings) {
        for setting in ALL {
            let chosen = matches!(setting.value(self), Some(Value::Text(..)));
            if let (Some(kept), Some(hold), false) = (setting.kept, setting.hold, chosen) {
                hold(self, kept(now));
            }
        }
    }

    /// Puts every lowered protection back to its default.
    pub fn restore_safe(&mut self) {
        let factory = Settings::default();
        for setting in lowered(self) {
            if let (Some(get), Some(set)) = (setting.get, setting.set) {
                set(self, get(&factory));
            }
        }
    }
}
