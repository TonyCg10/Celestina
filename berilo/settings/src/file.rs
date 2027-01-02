//! `ajustes.toml`, read field by field: a missing, unknown or bad value takes that field's default, which is the safe one, and is reported.

use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
};

use toml::{value::Table, Value as Toml};

use crate::*;

pub const FILE: &str = "ajustes.toml";
/// Where a file that was not wholly understood stays when the next save
/// replaces it.
pub const BAD_FILE: &str = "ajustes.toml.malo";
/// Largest file read; a longer one gives the defaults. Above what every list
/// at its limit takes with each byte escaped, so what is saved reads back.
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// The newest ticket written, per file.
static WRITTEN: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());
static TICKETS: AtomicU64 = AtomicU64::new(1);

/// The place of values just chosen in the order of the saves.
pub fn ticket() -> u64 {
    TICKETS.fetch_add(1, Ordering::Relaxed)
}

/// What the file gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    /// The keys that were unknown or bad, or [`FILE`] when none could be
    /// read; the window says so once.
    pub bad: Vec<String>,
    /// The keys the file held with a good value.
    pub held: Vec<String>,
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// Reads the file, and keeps one with something bad as [`BAD_FILE`].
/// Blocking: at start or on a worker.
pub fn load(data: &Path) -> Loaded {
    let loaded = read(data);
    if !loaded.bad.is_empty() {
        // A second name for the same file: a save renames over the first one
        // only. It works for a file that cannot be read too.
        let bad = data.join(BAD_FILE);
        let _ = std::fs::remove_file(&bad);
        if let Err(error) = std::fs::hard_link(path(data), &bad) {
            eprintln!("berilo: the settings file with errors has no copy: {error}");
        }
    }
    loaded
}

fn read(data: &Path) -> Loaded {
    let broken = || Loaded {
        bad: vec![FILE.to_owned()],
        ..Loaded::default()
    };
    let file = match std::fs::File::open(path(data)) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::default(),
        Err(_) => return broken(),
    };
    let mut text = String::new();
    match file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text) {
        Ok(_) if text.len() as u64 <= MAX_FILE_BYTES => parse(&text),
        _ => broken(),
    }
}

/// Writes a 0600 temp file beside the file, syncs it and renames it over. An
/// older `ticket` than the last one written does nothing: the workers of two
/// changes may end in any order.
pub fn save(data: &Path, settings: &Settings, ticket: u64) -> std::io::Result<()> {
    let path = path(data);
    let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    if written.get(&path).is_some_and(|last| *last > ticket) {
        return Ok(());
    }
    berilo_core::store::write_private(&path, to_text(settings)?.as_bytes())?;
    written.insert(path, ticket);
    Ok(())
}

/// A list of texts of the file: its key, its rule, and where it lives.
struct Texts {
    key: &'static str,
    rule: TextRule,
    list: fn(&mut Settings) -> &mut Vec<String>,
}

const TEXTS: &[Texts] = &[
    Texts {
        key: "never_sleep",
        rule: TextRule::Site,
        list: |s| &mut s.never_sleep,
    },
    Texts {
        key: "own_lists",
        rule: TextRule::List,
        list: |s| &mut s.own_lists,
    },
    Texts {
        key: "own_rules",
        rule: TextRule::FilterRule,
        list: |s| &mut s.own_rules,
    },
    Texts {
        key: "cookie_sites",
        rule: TextRule::Site,
        list: |s| &mut s.cookie_sites,
    },
    Texts {
        key: "package_blocked",
        rule: TextRule::Site,
        list: |s| &mut s.package_blocked,
    },
];
const ENGINES_KEY: &str = "own_engines";
const BAR_ORDER: &str = "bar_order";
const COLUMN_ORDER: &str = "column_order";

/// Every item once, by its word; anything else is not an order.
fn read_order<C: Choice + PartialEq>(raw: &Toml) -> Option<Vec<C>> {
    let words = raw.as_array()?;
    let order: Vec<C> = words
        .iter()
        .filter_map(|w| {
            C::ALL
                .iter()
                .copied()
                .find(|c| Some(c.word()) == w.as_str())
        })
        .collect();
    let whole = words.len() == C::ALL.len() && C::ALL.iter().all(|c| order.contains(c));
    whole.then_some(order)
}

fn order_words<C: Choice>(order: &[C]) -> Toml {
    Toml::Array(
        order
            .iter()
            .map(|c| Toml::String(c.word().to_owned()))
            .collect(),
    )
}
const SHORTCUTS_KEY: &str = "shortcuts";
const VIDEO_BINDS: &str = "video_binds";
const READER_LOOK: &str = "reader_look";
const ZOOM_PERCENT: &str = "image_zoom_percent";
/// The three fixed sizes that came before [`ZOOM_PERCENT`].
const OLD_ZOOM_SIZE: &str = "image_zoom_size";
/// Written even at their factory value: without the key, the start takes the
/// choice from where older versions kept it.
const ALWAYS: [&str; 2] = ["home_sites", "vault_lock"];
/// The word of a shortcut turned off.
const NO_KEYS: &str = "none";
/// The key that kept "ask each time" before `ask_downloads`.
const OLD_DOWNLOADS: &str = "downloads";

/// The key beside `id` that keeps the text of its option.
fn text_key(id: &str) -> String {
    format!("{id}_text")
}

/// The words of a choice's options, by row id.
fn choice_words(id: &str) -> Option<Vec<&'static str>> {
    fn of<C: Choice>() -> Vec<&'static str> {
        C::ALL.iter().map(|c| c.word()).collect()
    }
    macro_rules! words {
        ($($field:ident: $ty:ident),+ $(,)?) => {
            match id { $(stringify!($field) => Some(of::<$ty>()),)+ _ => None }
        };
    }
    words!(
        start: Start, new_tab: NewTab, window_size: WindowSize, external_links: ExternalLinks,
        print: Print, sidebar_side: Side, density: Density, bar_thickness: BarThickness, pin_columns: PinColumns,
        compact_delay: CompactDelay, dark: DarkMode, zoom: Zoom, min_font: MinFont,
        frame_rate: FrameRate, sleep: SleepAfter, after_close: AfterClose,
        middle_click: MiddleClick, suggest_count: SuggestCount, home_count: HomeCount, dns: Dns,
        https_only: HttpsOnly, proxy: Proxy, webrtc: WebRtc,
        third_party_cookies: ThirdPartyCookies, camera: Permission, microphone: Permission,
        screen_share: ScreenShare, notifications: Permission,
        clipboard_read: Guarded, popups: Popups, autoplay: Autoplay,
        external_apps: ExternalApps, silence_after: SilenceAfter, phishing: Phishing,
        certificates: Certificates, certificate_memory: CertificateMemory,
        engine_notice: EngineNotice, lists_every: ListsEvery, download_folder: DownloadFolder,
        many_downloads: ManyDownloads, dangerous_files: DangerousFiles, history: History,
        on_exit: OnExit, vault_lock: VaultLock, vault_confirm: VaultConfirm,
        vault_match: VaultMatch, vault_clipboard: VaultClipboard, vault_sync: VaultSync,
        vault_server: VaultServer, video_back_seconds: SkipSeconds,
        video_forward_seconds: SkipSeconds,
    )
}

/// The value a key of the file stands for, before the row accepts it.
fn read_value(setting: &Setting, raw: &Toml, table: &Table) -> Option<Value> {
    match setting.kind {
        Kind::Switch => raw.as_bool().map(Value::Switch),
        Kind::Engine => raw.as_str().map(|k| Value::Engine(k.to_owned())),
        Kind::Language => raw
            .as_str()
            .and_then(berilo_translate::Lang::of)
            .map(Value::Language),
        Kind::Choice { text, .. } => {
            let word = raw.as_str()?;
            let at = choice_words(setting.id)?.iter().position(|w| *w == word)?;
            match text {
                Some(text) if text.option == at => {
                    let typed = table.get(&text_key(setting.id))?.as_str()?;
                    Some(Value::Text(at, typed.to_owned()))
                }
                _ => Some(Value::Choice(at)),
            }
        }
        _ => None,
    }
}

fn read_engine(raw: &Toml) -> Option<OwnEngine> {
    let part = |name| raw.get(name).and_then(Toml::as_str);
    OwnEngine::new(part("keyword")?, part("name")?, part("template")?)
}

/// Reads the text of the file (or of a copy the person imports).
pub fn parse(text: &str) -> Loaded {
    let mut out = Loaded::default();
    let table = match text.parse::<Toml>() {
        Ok(Toml::Table(table)) => table,
        _ => {
            out.bad.push(FILE.to_owned());
            return out;
        }
    };
    let settings = &mut out.settings;
    let mut keep = |key: &str, good: bool| {
        let list = if good { &mut out.held } else { &mut out.bad };
        list.push(key.to_owned());
    };
    // The engines first: `engine` may name one of them.
    if let Some(raw) = table.get(ENGINES_KEY) {
        let list = raw.as_array();
        let mut good = list.is_some();
        for engine in list.into_iter().flatten().take(MAX_LIST) {
            good &= read_engine(engine).is_some_and(|e| settings.add_engine(e));
        }
        keep(ENGINES_KEY, good);
    }
    if let Some(raw) = table.get(OLD_DOWNLOADS) {
        settings.ask_downloads = raw.as_str() == Some("preguntar");
        keep(
            OLD_DOWNLOADS,
            matches!(raw.as_str(), Some("preguntar" | "descargas")),
        );
    }
    if let Some(raw) = table.get(OLD_ZOOM_SIZE) {
        let percent = match raw.as_str() {
            Some("small") => Some(35),
            Some("medium") => Some(IMAGE_ZOOM_DEFAULT),
            Some("large") => Some(70),
            _ => None,
        };
        settings.image_zoom_percent = percent.unwrap_or(IMAGE_ZOOM_DEFAULT);
        keep(OLD_ZOOM_SIZE, percent.is_some());
    }
    if let Some(raw) = table.get(ZOOM_PERCENT) {
        let percent = raw
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (IMAGE_ZOOM_MIN..=IMAGE_ZOOM_MAX).contains(n));
        settings.image_zoom_percent = percent.unwrap_or(IMAGE_ZOOM_DEFAULT);
        keep(ZOOM_PERCENT, percent.is_some());
    }
    if let Some(raw) = table.get(BAR_ORDER) {
        let order = read_order(raw);
        keep(BAR_ORDER, order.is_some());
        settings.bar_order = order.unwrap_or_else(|| BarItem::ALL.to_vec());
    }
    if let Some(raw) = table.get(COLUMN_ORDER) {
        let order = read_order(raw);
        keep(COLUMN_ORDER, order.is_some());
        settings.column_order = order.unwrap_or_else(|| ColumnItem::ALL.to_vec());
    }
    for texts in TEXTS {
        let Some(raw) = table.get(texts.key) else {
            continue;
        };
        let list = raw.as_array();
        let mut good = list.is_some_and(|l| l.len() <= MAX_LIST);
        for item in list.into_iter().flatten().take(MAX_LIST) {
            match item.as_str().and_then(|t| texts.rule.clean(t)) {
                Some(text) => (texts.list)(settings).push(text),
                None => good = false,
            }
        }
        keep(texts.key, good);
    }
    if let Some(raw) = table.get(SHORTCUTS_KEY) {
        let shortcuts = raw.as_table();
        keep(SHORTCUTS_KEY, read_shortcuts(settings, shortcuts));
    }
    if let Some(raw) = table.get(READER_LOOK) {
        let look = raw.as_str().and_then(Appearance::named);
        settings.reader_look = look.unwrap_or_default();
        keep(READER_LOOK, look.is_some());
    }
    if let Some(raw) = table.get(VIDEO_BINDS) {
        keep(VIDEO_BINDS, read_video_binds(settings, raw.as_table()));
    }
    for (key, raw) in &table {
        let base = key.strip_suffix("_text").unwrap_or(key);
        let row = setting(key).filter(|s| s.set.is_some());
        if let (Some(row), Some(set)) = (row, row.and_then(|r| r.set)) {
            let good = read_value(row, raw, &table).is_some_and(|v| set(settings, v));
            keep(key, good);
            // The text of an option not chosen now, for when it is again.
            let typed = table.get(&text_key(key)).and_then(Toml::as_str);
            let chosen = matches!(row.value(settings), Some(Value::Text(..)));
            if let (Some(hold), Some(typed), false) = (row.hold, typed, chosen) {
                hold(settings, typed);
            }
        } else if !(base != key
            && matches!(
                setting(base).map(|s| s.kind),
                Some(Kind::Choice { text: Some(_), .. })
            )
            || TEXTS.iter().any(|t| t.key == key)
            || [
                ENGINES_KEY,
                SHORTCUTS_KEY,
                VIDEO_BINDS,
                READER_LOOK,
                OLD_DOWNLOADS,
                OLD_ZOOM_SIZE,
                ZOOM_PERCENT,
                BAR_ORDER,
                COLUMN_ORDER,
            ]
            .contains(&key.as_str()))
        {
            keep(key, false);
        }
    }
    out
}

/// Reads every changed combination, then places them together: two actions
/// may have swapped theirs. A combination two actions hold is refused.
fn read_shortcuts(settings: &mut Settings, table: Option<&Table>) -> bool {
    let Some(table) = table else { return false };
    let mut good = true;
    for (key, raw) in table {
        let id = ALL.iter().find_map(|s| match s.kind {
            Kind::Shortcut(id) if s.id == key => Some(id),
            _ => None,
        });
        let combo = match raw.as_str() {
            Some(NO_KEYS) => Some(None),
            Some(word) => Combo::named(word).filter(|c| c.check().is_ok()).map(Some),
            None => None,
        };
        match (id, combo) {
            (Some(id), Some(combo)) if combo != Some(id.factory()) => {
                settings.shortcuts.insert(id, combo);
            }
            (Some(_), Some(_)) => {}
            _ => good = false,
        }
    }
    // Dropping a clash gives that action its factory keys back, which may
    // clash in turn: until none does. Of two changed actions on one
    // combination the later in [`crate::ShortcutId::ALL`] keeps it; a
    // changed one on another's factory keys loses them.
    while let Some(id) = settings
        .shortcuts
        .iter()
        .find(|(id, combo)| combo.is_some_and(|c| settings.may_take(**id, c).is_err()))
        .map(|(id, _)| *id)
    {
        settings.shortcuts.remove(&id);
        good = false;
    }
    good
}

/// As [`read_shortcuts`], for the video keys: read together, then a character
/// two of them hold sends the changed one back to its factory key.
fn read_video_binds(settings: &mut Settings, table: Option<&Table>) -> bool {
    let Some(table) = table else { return false };
    let mut good = true;
    for (id, raw) in table {
        let key = VideoKey::ALL.into_iter().find(|k| k.id() == id);
        let to = raw.as_str().and_then(|word| {
            if word == NO_KEYS {
                return Some(None);
            }
            let mut chars = word.chars();
            let c = chars.next().filter(|c| VideoKey::usable(*c))?;
            chars.next().is_none().then_some(Some(c))
        });
        match (key, to) {
            (Some(key), Some(to)) => settings.video_binds[key as usize] = to,
            _ => good = false,
        }
    }
    let clash = |s: &Settings| {
        VideoKey::ALL.into_iter().find(|key| {
            s.video_key(*key).is_some_and(|c| {
                c != key.factory()
                    && VideoKey::ALL
                        .into_iter()
                        .any(|o| o != *key && s.video_key(o) == Some(c))
            })
        })
    };
    while let Some(key) = clash(settings) {
        settings.video_binds[key as usize] = Some(key.factory());
        good = false;
    }
    good
}

/// The file's text: only what differs from the factory (and [`ALWAYS`]), so
/// a later default reaches whoever never chose.
pub fn to_text(settings: &Settings) -> std::io::Result<String> {
    let factory = Settings::default();
    let mut table = Table::new();
    for row in ALL {
        let Some(value) = row.value(settings) else {
            continue;
        };
        let typed = row.kept.map_or("", |kept| kept(settings));
        let same = row.value(&factory).as_ref() == Some(&value);
        if same && typed.is_empty() && !ALWAYS.contains(&row.id) {
            continue;
        }
        if !typed.is_empty() {
            table.insert(text_key(row.id), Toml::String(typed.to_owned()));
        }
        let word = |at: usize| {
            choice_words(row.id)
                .and_then(|w| w.get(at).copied())
                .map(|w| Toml::String(w.to_owned()))
        };
        let raw = match value {
            Value::Switch(on) => Some(Toml::Boolean(on)),
            Value::Engine(keyword) => Some(Toml::String(keyword)),
            Value::Language(lang) => Some(Toml::String(lang.code().to_owned())),
            Value::Choice(at) | Value::Text(at, _) => word(at),
        };
        if let Some(raw) = raw {
            table.insert(row.id.to_owned(), raw);
        }
    }
    if settings.reader_look != factory.reader_look {
        let word = settings.reader_look.word();
        table.insert(READER_LOOK.to_owned(), Toml::String(word));
    }
    if settings.image_zoom_percent != factory.image_zoom_percent {
        table.insert(
            ZOOM_PERCENT.to_owned(),
            Toml::Integer(settings.image_zoom_percent.into()),
        );
    }
    if settings.bar_order != factory.bar_order {
        table.insert(BAR_ORDER.to_owned(), order_words(&settings.bar_order));
    }
    if settings.column_order != factory.column_order {
        table.insert(COLUMN_ORDER.to_owned(), order_words(&settings.column_order));
    }
    let mut copy = settings.clone();
    for texts in TEXTS {
        let list = std::mem::take((texts.list)(&mut copy));
        if !list.is_empty() {
            let list = list.into_iter().map(Toml::String).collect();
            table.insert(texts.key.to_owned(), Toml::Array(list));
        }
    }
    if !settings.own_engines.is_empty() {
        let engines = settings.own_engines.iter().map(|e| {
            let mut one = Table::new();
            for (key, text) in [
                ("keyword", &e.keyword),
                ("name", &e.name),
                ("template", &e.template),
            ] {
                one.insert(key.to_owned(), Toml::String(text.clone()));
            }
            Toml::Table(one)
        });
        table.insert(ENGINES_KEY.to_owned(), Toml::Array(engines.collect()));
    }
    let mut keys = Table::new();
    for row in ALL {
        if let Kind::Shortcut(id) = row.kind {
            if let Some(combo) = settings.shortcuts.get(&id) {
                let word = combo.map_or(Some(NO_KEYS.to_owned()), Combo::word);
                keys.extend(word.map(|w| (row.id.to_owned(), Toml::String(w))));
            }
        }
    }
    if !keys.is_empty() {
        table.insert(SHORTCUTS_KEY.to_owned(), Toml::Table(keys));
    }
    let binds: Table = VideoKey::ALL
        .into_iter()
        .filter(|k| settings.video_key(*k) != Some(k.factory()))
        .map(|k| {
            let word = settings
                .video_key(k)
                .map_or_else(|| NO_KEYS.to_owned(), String::from);
            (k.id().to_owned(), Toml::String(word))
        })
        .collect();
    if !binds.is_empty() {
        table.insert(VIDEO_BINDS.to_owned(), Toml::Table(binds));
    }
    toml::to_string(&Toml::Table(table)).map_err(std::io::Error::other)
}
