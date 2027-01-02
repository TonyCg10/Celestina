//! The registry: one entry per row of the settings page, in the page's order, with how to read and write it and which of its values lower a protection.

use crate::*;

/// A page of the settings, in the list's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    General,
    Appearance,
    Tabs,
    Search,
    Privacy,
    Permissions,
    Security,
    Blocker,
    Downloads,
    Data,
    Vault,
    Shortcuts,
    Packages,
    Import,
}

impl Section {
    pub const ALL: [Section; 14] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::Search,
        Self::Privacy,
        Self::Permissions,
        Self::Security,
        Self::Blocker,
        Self::Downloads,
        Self::Data,
        Self::Vault,
        Self::Shortcuts,
        Self::Packages,
        Self::Import,
    ];
}

/// The value of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Switch(bool),
    /// An option of the row's menu.
    Choice(usize),
    /// The option that takes a text, with the text.
    Text(usize, String),
    /// A search engine, by keyword.
    Engine(String),
    /// A language pages are translated into.
    Language(berilo_translate::Lang),
}

/// Where the text of an option is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextId {
    /// The option that takes it.
    pub option: usize,
    pub rule: TextRule,
}

/// A button's action; the window runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionId {
    DefaultBrowser,
    DarkSites,
    BarOrder,
    NeverSleep,
    Engines,
    HomeRestore,
    ForgetPagers,
    PermissionSites,
    BlockerSites,
    OwnLists,
    OwnRules,
    CookieSites,
    ListsNow,
    ClearHistory,
    SiteData,
    Export,
    Import,
    FactoryReset,
    PackageBlocked,
    ImportBrowsers,
    VaultNever,
    /// Adds an "always translate" rule.
    TranslateAlways,
    /// Adds a language translation is never offered for.
    TranslateNever,
}

/// A switch whose value lives outside the file (the profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiveId {
    ProfilePackages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Switch,
    Choice {
        options: usize,
        text: Option<TextId>,
    },
    Engine,
    /// A language of the translation catalogue, from a menu of the window's.
    Language,
    Action(ActionId),
    Shortcut(ShortcutId),
    /// A single character of the video keys, recorded on the page.
    VideoKey(VideoKey),
    Live(LiveId),
}

/// The values of a row that lower a protection: options of a menu, or 0 and 1
/// for a switch off and on.
pub type Risk = &'static [usize];

#[derive(Debug)]
pub struct Setting {
    /// The key in the file and in the table of words.
    pub id: &'static str,
    pub section: Section,
    /// Which card of the section, from 0.
    pub group: usize,
    pub icon: &'static str,
    pub kind: Kind,
    pub risky: Risk,
    /// `None` for a row the file does not keep (actions, live switches) and
    /// for shortcuts, which have [`Settings::set_combo`].
    pub get: Option<fn(&Settings) -> Value>,
    /// `false`: refused, nothing changed.
    pub set: Option<fn(&mut Settings, Value) -> bool>,
    /// The text kept for the option that takes one, chosen or not.
    pub kept: Option<fn(&Settings) -> &str>,
    /// Keeps that text, or none, without choosing its option; `false` when
    /// refused.
    pub hold: Option<fn(&mut Settings, &str) -> bool>,
}

impl Setting {
    /// The option index a value stands on, for its label and its risk.
    pub fn index(value: &Value) -> usize {
        match value {
            Value::Switch(on) => usize::from(*on),
            Value::Choice(i) | Value::Text(i, _) => *i,
            Value::Engine(_) | Value::Language(_) => 0,
        }
    }

    /// Whether this value lowers a protection.
    pub fn lowers(&self, value: &Value) -> bool {
        self.risky.contains(&Self::index(value))
    }

    pub fn value(&self, settings: &Settings) -> Option<Value> {
        self.get.map(|get| get(settings))
    }
}

pub fn setting(id: &str) -> Option<&'static Setting> {
    ALL.iter().find(|s| s.id == id)
}

/// The rows whose value lowers a protection now.
pub fn lowered(settings: &Settings) -> Vec<&'static Setting> {
    let factory = Settings::default();
    ALL.iter()
        // What the factory has was not lowered: it keeps its risk line only.
        .filter(|s| {
            let now = s.value(settings).filter(|v| s.lowers(v));
            now.is_some_and(|v| s.value(&factory) != Some(v))
        })
        .collect()
}

/// The product copy of one row; the language table is the browser's.
#[derive(Clone, Copy, Debug)]
pub struct Words {
    pub id: &'static str,
    pub title: &'static str,
    /// The line under the title, or empty.
    pub note: &'static str,
    /// A menu's options, or a button's label.
    pub options: &'static [&'static str],
    /// The orange line of each lowered value.
    pub risks: &'static [(usize, &'static str)],
}

#[derive(Clone, Copy, Debug)]
pub struct SectionWords {
    pub title: &'static str,
    pub icon: &'static str,
    pub groups: &'static [&'static str],
}

/// What is wrong with a table of words, one line per fault: a row without
/// words, words without a row, a menu with the wrong number of options, a
/// lowered value without its line, a card without a label.
pub fn check_words(sections: &[SectionWords], words: &[Words]) -> Vec<String> {
    let mut faults = Vec::new();
    if sections.len() != Section::ALL.len() {
        faults.push(format!("{} sections", sections.len()));
    }
    for w in words {
        if setting(w.id).is_none() {
            faults.push(format!("{}: words without a row", w.id));
        }
    }
    for s in ALL {
        let mut found = words.iter().filter(|w| w.id == s.id);
        let (Some(w), None) = (found.next(), found.next()) else {
            faults.push(format!("{}: not exactly one entry", s.id));
            continue;
        };
        let options = match s.kind {
            Kind::Choice { options, .. } => options,
            Kind::Action(_) => 1,
            _ => 0,
        };
        if w.title.is_empty() || w.options.len() != options {
            faults.push(format!("{}: {} options", s.id, w.options.len()));
        }
        let risks: Vec<usize> = w.risks.iter().map(|(i, _)| *i).collect();
        if risks != s.risky || w.risks.iter().any(|(_, text)| text.is_empty()) {
            faults.push(format!("{}: risks {risks:?}", s.id));
        }
        let groups = Section::ALL
            .iter()
            .position(|x| *x == s.section)
            .and_then(|i| sections.get(i))
            .map_or(0, |x| x.groups.len());
        if s.group >= groups {
            faults.push(format!("{}: no card {}", s.id, s.group));
        }
    }
    faults
}

/// Text as the search compares it: lower case, without accents.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            '\u{e0}'..='\u{e5}' => 'a',
            '\u{e8}'..='\u{eb}' => 'e',
            '\u{ec}'..='\u{ef}' => 'i',
            '\u{f1}' => 'n',
            '\u{f2}'..='\u{f6}' => 'o',
            '\u{f9}'..='\u{fc}' => 'u',
            '\u{e7}' => 'c',
            c => c,
        })
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect()
}

macro_rules! row {
    ($section:ident $group:literal, $icon:literal, switch $field:ident $(, risk $risk:expr)?) => {
        Setting {
            id: stringify!($field),
            section: Section::$section,
            group: $group,
            icon: $icon,
            kind: Kind::Switch,
            risky: row!(@risk $($risk)?),
            get: Some(|s| Value::Switch(s.$field)),
            set: Some(|s, v| match v {
                Value::Switch(on) => {
                    s.$field = on;
                    true
                }
                _ => false,
            }),
            kept: None,
            hold: None,
        }
    };
    ($section:ident $group:literal, $icon:literal, choice $field:ident: $ty:ident $(, risk $risk:expr)?) => {
        Setting {
            id: stringify!($field),
            section: Section::$section,
            group: $group,
            icon: $icon,
            kind: Kind::Choice { options: <$ty as Choice>::ALL.len(), text: None },
            risky: row!(@risk $($risk)?),
            get: Some(|s| Value::Choice(s.$field.index())),
            set: Some(|s, v| match v {
                Value::Choice(i) => <$ty>::at(i).map(|c| s.$field = c).is_some(),
                _ => false,
            }),
            kept: None,
            hold: None,
        }
    };
    ($section:ident $group:literal, $icon:literal, choice $field:ident: $ty:ident, text $option:ident $text:ident $rule:ident $(, risk $risk:expr)?) => {
        Setting {
            id: stringify!($field),
            section: Section::$section,
            group: $group,
            icon: $icon,
            kind: Kind::Choice {
                options: <$ty as Choice>::ALL.len(),
                text: Some(TextId { option: $ty::$option as usize, rule: TextRule::$rule }),
            },
            risky: row!(@risk $($risk)?),
            get: Some(|s| {
                let at = s.$field.index();
                if s.$field == $ty::$option {
                    Value::Text(at, s.$text.clone())
                } else {
                    Value::Choice(at)
                }
            }),
            set: Some(|s, v| match v {
                Value::Choice(i) if i != $ty::$option as usize => {
                    <$ty>::at(i).map(|c| s.$field = c).is_some()
                }
                Value::Text(i, text) if i == $ty::$option as usize => {
                    let Some(text) = TextRule::$rule.clean(&text) else { return false };
                    s.$field = $ty::$option;
                    s.$text = text;
                    true
                }
                _ => false,
            }),
            kept: Some(|s| s.$text.as_str()),
            hold: Some(|s, text| match TextRule::$rule.clean(text) {
                None if text.is_empty() => {
                    s.$text = String::new();
                    true
                }
                Some(text) => {
                    s.$text = text;
                    true
                }
                None => false,
            }),
        }
    };
    ($section:ident $group:literal, $icon:literal, action $id:literal $action:ident) => {
        Setting {
            id: $id,
            section: Section::$section,
            group: $group,
            icon: $icon,
            kind: Kind::Action(ActionId::$action),
            risky: &[],
            get: None,
            set: None,
            kept: None,
            hold: None,
        }
    };
    ($section:ident $group:literal, $icon:literal, list $id:literal $list:literal $(, risk $risk:expr)?) => {
        Setting {
            id: $id,
            section: Section::$section,
            group: $group,
            icon: $icon,
            kind: Kind::Switch,
            risky: row!(@risk $($risk)?),
            get: Some(|s| Value::Switch(!s.lists_off.iter().any(|l| l == $list))),
            set: Some(|s, v| match v {
                Value::Switch(on) => {
                    s.lists_off.retain(|l| l != $list);
                    if !on {
                        s.lists_off.push($list.to_owned());
                    }
                    true
                }
                _ => false,
            }),
            kept: None,
            hold: None,
        }
    };
    (video $key:ident, $icon:literal) => {
        Setting {
            id: VideoKey::$key.id(),
            section: Section::Shortcuts,
            group: 3,
            icon: $icon,
            kind: Kind::VideoKey(VideoKey::$key),
            risky: &[],
            get: None,
            set: None,
            kept: None,
            hold: None,
        }
    };
    ($group:literal, key $id:literal $key:ident) => {
        Setting {
            id: $id,
            section: Section::Shortcuts,
            group: $group,
            icon: "keyboard",
            kind: Kind::Shortcut(ShortcutId::$key),
            risky: &[],
            get: None,
            set: None,
            kept: None,
            hold: None,
        }
    };
    (@risk) => { &[] };
    (@risk $risk:expr) => { &$risk };
}

/// Every row, in the page's order.
pub static ALL: &[Setting] = &[
    row!(General 0, "app-window", choice start: Start),
    row!(General 0, "plus", choice new_tab: NewTab, text Address new_tab_address Page),
    row!(General 0, "monitor", choice window_size: WindowSize),
    row!(General 1, "link", choice external_links: ExternalLinks),
    row!(General 1, "globe", action "default_browser" DefaultBrowser),
    row!(General 2, "printer", choice print: Print),
    row!(General 3, "mouse", switch mouse_gestures),
    row!(General 3, "rotate-ccw", action "forget_pagers" ForgetPagers),
    row!(General 4, "languages", switch translate_offer),
    Setting {
        id: "translate_to",
        section: Section::General,
        group: 4,
        icon: "globe",
        kind: Kind::Language,
        risky: &[],
        get: Some(|s| Value::Language(s.translate_to)),
        set: Some(|s, v| match v {
            Value::Language(lang) if lang.is_target() => {
                s.translate_to = lang;
                true
            }
            _ => false,
        }),
        kept: None,
        hold: None,
    },
    row!(General 5, "plus", action "translate_always" TranslateAlways),
    row!(General 6, "plus", action "translate_never" TranslateNever),
    row!(Appearance 0, "view-list", choice sidebar_side: Side),
    row!(Appearance 0, "view-details", choice density: Density),
    row!(Appearance 0, "view-list", choice bar_thickness: BarThickness),
    row!(Appearance 0, "view-details", action "bar_order" BarOrder),
    row!(Appearance 0, "view-grid", choice pin_columns: PinColumns),
    row!(Appearance 0, "hourglass", choice compact_delay: CompactDelay),
    row!(Appearance 1, "moon", choice dark: DarkMode),
    row!(Appearance 1, "list-x", action "dark_sites" DarkSites),
    row!(Appearance 1, "zoom-in", choice zoom: Zoom),
    row!(Appearance 1, "type", choice min_font: MinFont),
    row!(Appearance 1, "video", choice frame_rate: FrameRate),
    row!(Tabs 0, "moon", choice sleep: SleepAfter),
    row!(Tabs 0, "pin", switch sleep_pinned),
    row!(Tabs 0, "list-x", action "never_sleep" NeverSleep),
    row!(Tabs 1, "x", choice after_close: AfterClose),
    row!(Tabs 1, "mouse", choice middle_click: MiddleClick),
    row!(Tabs 1, "mouse", switch wheel_tabs),
    row!(Tabs 1, "chevron-right", switch swipe_spaces),
    row!(Tabs 1, "eye", switch tab_preview),
    Setting {
        id: "engine",
        section: Section::Search,
        group: 0,
        icon: "search",
        kind: Kind::Engine,
        risky: &[],
        get: Some(|s| Value::Engine(s.engine.clone())),
        set: Some(|s, v| match v {
            Value::Engine(keyword) if s.has_engine(&keyword) => {
                s.engine = keyword;
                true
            }
            _ => false,
        }),
        kept: None,
        hold: None,
    },
    row!(Search 0, "pencil", action "own_engines" Engines),
    row!(Search 0, "globe", switch remote_suggestions, risk [1]),
    row!(Search 1, "app-window", switch suggest_tabs),
    row!(Search 1, "clock-arrow-up", switch suggest_history),
    row!(Search 1, "star", switch suggest_bookmarks),
    row!(Search 1, "view-list", choice suggest_count: SuggestCount),
    row!(Search 2, "go-home", switch home_sites),
    row!(Search 2, "view-grid", choice home_count: HomeCount),
    row!(Search 2, "rotate-ccw", action "home_restore" HomeRestore),
    row!(Privacy 0, "lock", choice dns: Dns, text Own dns_template DnsTemplate, risk [4]),
    row!(Privacy 0, "globe", choice https_only: HttpsOnly, risk [2]),
    row!(Privacy 0, "wifi", choice proxy: Proxy, text Manual proxy_server Proxy, risk [2]),
    row!(Privacy 0, "eye-off", choice webrtc: WebRtc, risk [2]),
    row!(Privacy 0, "zap", switch preload, risk [1]),
    row!(Privacy 1, "shield", choice third_party_cookies: ThirdPartyCookies, risk [1]),
    row!(Privacy 1, "unlink", switch clean_links),
    row!(Permissions 0, "camera", choice camera: Permission, risk [2]),
    row!(Permissions 0, "mic", choice microphone: Permission, risk [2]),
    row!(Permissions 0, "monitor", choice screen_share: ScreenShare),
    row!(Permissions 0, "bell", choice notifications: Permission, risk [2]),
    row!(Permissions 0, "clipboard-paste", choice clipboard_read: Guarded, risk [1]),
    row!(Permissions 0, "app-window", choice popups: Popups, risk [2]),
    row!(Permissions 0, "media-play", choice autoplay: Autoplay),
    row!(Permissions 0, "link", choice external_apps: ExternalApps),
    row!(Permissions 1, "list-x", action "permission_sites" PermissionSites),
    row!(Permissions 1, "bell-off", choice silence_after: SilenceAfter),
    row!(Security 0, "circle-alert", choice phishing: Phishing, risk [2]),
    row!(Security 0, "eye", switch lookalike, risk [0]),
    row!(Security 0, "lock", choice certificates: Certificates, risk [2]),
    row!(Security 0, "hourglass", choice certificate_memory: CertificateMemory, risk [1, 2]),
    row!(Security 1, "package", choice engine_notice: EngineNotice, risk [2]),
    row!(Blocker 0, "shield", switch blocker, risk [0]),
    row!(Blocker 0, "list-x", action "blocker_sites" BlockerSites),
    row!(Blocker 1, "file-text", list "list_easylist" "easylist"),
    row!(Blocker 1, "file-text", list "list_easyprivacy" "easyprivacy"),
    row!(Blocker 1, "file-text", list "list_ublock_filters" "ublock-filters-min"),
    row!(Blocker 1, "file-text", list "list_ublock_badware" "ublock-badware", risk [0]),
    row!(Blocker 1, "file-text", list "list_ublock_privacy" "ublock-privacy"),
    row!(Blocker 1, "file-text", list "list_ublock_quick_fixes" "ublock-quick-fixes"),
    row!(Blocker 1, "file-text", list "list_ublock_unbreak" "ublock-unbreak"),
    row!(Blocker 1, "file-text", list "list_plowe" "plowe"),
    row!(Blocker 1, "file-text", list "list_urlhaus" "urlhaus", risk [0]),
    row!(Blocker 1, "file-text", list "list_phishing" "phishing-filter", risk [0]),
    row!(Blocker 1, "file-text", list "list_spanish" "easylist-spanish"),
    row!(Blocker 1, "plus", action "own_lists" OwnLists),
    row!(Blocker 1, "pencil", action "own_rules" OwnRules),
    row!(Blocker 2, "view-refresh", choice lists_every: ListsEvery),
    row!(Blocker 2, "view-refresh", action "lists_now" ListsNow),
    row!(Blocker 3, "cookie", switch reject_cookies),
    row!(Blocker 3, "globe", action "cookie_sites" CookieSites),
    row!(Blocker 4, "media-skip-forward", switch skip_sponsors),
    row!(Downloads 0, "folder-down", choice download_folder: DownloadFolder, text Other download_dir Folder),
    row!(Downloads 0, "circle-alert", switch ask_downloads),
    row!(Downloads 0, "file", switch folder_per_profile),
    row!(Downloads 1, "files", choice many_downloads: ManyDownloads, risk [2]),
    row!(Downloads 1, "eye", switch open_pdfs, risk [1]),
    row!(Downloads 1, "shield", choice dangerous_files: DangerousFiles, risk [1]),
    row!(Data 0, "clock-arrow-up", choice history: History),
    row!(Data 0, "user-trash", action "clear_history" ClearHistory),
    row!(Data 1, "files", choice on_exit: OnExit),
    row!(Data 1, "list-x", action "site_data" SiteData),
    row!(Data 2, "save", action "export" Export),
    row!(Data 2, "folder-open", action "import" Import),
    row!(Data 2, "rotate-ccw", action "factory_reset" FactoryReset),
    row!(Vault 0, "lock", choice vault_lock: VaultLock),
    row!(Vault 0, "moon", switch vault_on_sleep, risk [0]),
    row!(Vault 0, "log-out", switch vault_on_session, risk [0]),
    row!(Vault 1, "lock", switch vault_master_on_start),
    row!(Vault 1, "globe", switch vault_icons),
    row!(Vault 2, "check", choice vault_confirm: VaultConfirm, risk [2]),
    row!(Vault 2, "key", switch vault_on_focus),
    row!(Vault 2, "key", switch vault_offer_save),
    row!(Vault 2, "list-x", action "vault_never" VaultNever),
    row!(Vault 2, "globe", choice vault_match: VaultMatch),
    row!(Vault 2, "copy", choice vault_clipboard: VaultClipboard, risk [3]),
    row!(Vault 3, "view-refresh", choice vault_sync: VaultSync),
    row!(Vault 3, "cloud", choice vault_server: VaultServer, text Own vault_url VaultServer, risk [1]),
    row!(0, key "key_new_tab" NewTab),
    row!(0, key "key_close_tab" CloseTab),
    row!(0, key "key_next_tab" NextTab),
    row!(0, key "key_prev_tab" PrevTab),
    row!(1, key "key_space_next" SpaceNext),
    row!(1, key "key_space_prev" SpacePrev),
    row!(1, key "key_sleep_space" SleepSpace),
    row!(1, key "key_new_space" NewSpace),
    row!(1, key "key_compact" ToggleCompact),
    row!(2, key "key_address" FocusAddress),
    row!(2, key "key_home" Home),
    row!(2, key "key_print" Print),
    row!(2, key "key_vault" Vault),
    row!(2, key "key_finder" Finder),
    row!(2, key "key_reader" Reader),
    row!(2, key "key_image_zoom" ImageZoom),
    row!(Shortcuts 3, "video", switch video_keys),
    row!(video Back, "media-skip-back"),
    row!(video Forward, "media-skip-forward"),
    row!(video Slower, "gauge"),
    row!(video Faster, "gauge"),
    row!(video Normal, "rotate-ccw"),
    row!(Shortcuts 3, "media-skip-back", choice video_back_seconds: SkipSeconds),
    row!(Shortcuts 3, "media-skip-forward", choice video_forward_seconds: SkipSeconds),
    Setting {
        id: "packages",
        section: Section::Packages,
        group: 0,
        icon: "package",
        kind: Kind::Live(LiveId::ProfilePackages),
        risky: &[],
        get: None,
        set: None,
        kept: None,
        hold: None,
    },
    row!(Packages 0, "zoom-in", switch image_zoom),
    row!(Packages 0, "zoom-in", switch image_zoom_originals),
    row!(Packages 0, "link", switch image_zoom_linked_page),
    row!(Packages 0, "list-x", action "package_blocked" PackageBlocked),
    row!(Import 0, "folder-down", action "import_browsers" ImportBrowsers),
];
