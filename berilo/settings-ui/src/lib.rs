//! Berilo's settings page, built from the registry: its state, what a click does and what it asks of the window. No setting has code of its own here.

mod blocker;
mod data;
mod keys;
pub mod lists;
mod marks;
pub use marks::{current, info_row};
mod modal;
pub mod order;
mod view;
pub mod words;

#[cfg(test)]
mod tests;

use berilo_core::omnibox::ENGINES;
use berilo_settings::{
    ActionId, Combo, Kind, LiveId, Refused, Section, Setting, Settings, ShortcutId, TextRule,
    Value, VideoKey, ALL,
};
use celestina_app::{wheel_key, FieldId, Key, MenuIcon, MenuItem, MenuItemKind, ScrollState};
use celestina_app_kit::scroll::Follow;

pub use blocker::{blocker_facts, BlockerShown, BlockerWords};
pub use data::{data_facts, import_rows, DataShown, DataWords};
pub use keys::{KeyNames, Shortcut};
pub use lists::ListRow;
pub use modal::{modal, SHEET_INSET, SHEET_MAX};
pub use order::OrderWords;
pub use view::{view, Extras};
pub use words::{ListWords, Texts};

/// The search field over the sections.
pub const SEARCH: FieldId = FieldId(0xBE20);
/// The field of an option that takes a text.
pub const ENTRY: FieldId = FieldId(0xBE21);
/// The fields of a list's add form.
pub const LIST_FIELDS: [FieldId; 3] = [FieldId(0xBE22), FieldId(0xBE23), FieldId(0xBE24)];

/// What the window knows that the file does not.
#[derive(Debug, Default)]
pub struct Facts {
    /// A row's line under its title, in place of the copy's.
    pub notes: Vec<(&'static str, String)>,
    /// A row's title, in place of the copy's.
    pub titles: Vec<(&'static str, &'static str)>,
    /// A card's label, by section and group, in place of the copy's.
    pub groups: Vec<(Section, usize, String)>,
    pub disabled: Vec<&'static str>,
    pub hidden: Vec<&'static str>,
    pub live: Vec<(LiveId, bool)>,
    /// The sheets whose rows the file does not hold.
    pub lists: Vec<ListData>,
}

#[derive(Clone, Debug)]
pub struct ListData {
    pub action: ActionId,
    pub rows: Vec<ListRow>,
    /// Buttons beside "close", such as emptying the list.
    pub extra: Vec<&'static str>,
}

/// What the page asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The person changed a value: apply and keep it.
    Changed(Box<Settings>),
    Action(ActionId),
    Live(LiveId, bool),
    ListAdd(ActionId, Vec<String>),
    ListRemove(ActionId, String),
    ListExtra(ActionId, usize),
    /// Open this menu under `Key`; the picked index goes to [`Page::pick`].
    Menu(Key, &'static str, Vec<MenuItem>),
    /// Open the menu of languages under `Key`; the window sets the value.
    Languages(Key),
    ChooseFolder(&'static str),
    /// The search field changed: give its text to [`Page::search`].
    ReadSearch,
    /// Give the fields' texts to [`Page::submit`].
    Submit,
    /// Set the field's text once it shows.
    Fill(FieldId, String),
}

/// A question before a value that lowers a protection.
#[derive(Debug)]
struct Ask {
    id: &'static str,
    value: Value,
}

/// The dialog of an option that takes a text.
#[derive(Debug)]
struct Entry {
    id: &'static str,
    refused: bool,
}

#[derive(Debug)]
struct Sheet {
    action: ActionId,
    refused: bool,
}

/// A row that records its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Keys(ShortcutId),
    Video(VideoKey),
}

/// What the page holds; the values are the window's.
#[derive(Debug)]
pub struct Page {
    section: Section,
    query: String,
    scrolls: [ScrollState; Section::ALL.len()],
    nav: ScrollState,
    found: ScrollState,
    list_scroll: ScrollState,
    /// The focused node of the list sheet and its place in the content, to
    /// see a row move under an unchanged focus.
    focus_at: Option<(Key, f32)>,
    /// The action waiting for its keys.
    recording: Option<Slot>,
    /// Why the last combination for an action was not taken.
    refused: Option<(Slot, Refused)>,
    ask: Option<Ask>,
    entry: Option<Entry>,
    sheet: Option<Sheet>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            section: Section::General,
            query: String::new(),
            scrolls: Default::default(),
            nav: ScrollState::new(),
            found: ScrollState::new(),
            list_scroll: ScrollState::new(),
            focus_at: None,
            recording: None,
            refused: None,
            ask: None,
            entry: None,
            sheet: None,
        }
    }
}

pub(crate) fn k_nav() -> Key {
    Key::named("settings-nav")
}
pub(crate) fn k_found() -> Key {
    Key::named("settings-found")
}
pub(crate) fn k_list() -> Key {
    Key::named("settings-sheet-list")
}
pub(crate) fn k_scroll(section: Section) -> Key {
    Key::indexed("settings-scroll", at(section) as u64)
}
/// The section `i` of the list at the left.
pub fn k_tab(i: usize) -> Key {
    Key::indexed("settings-tab", i as u64)
}
/// The control of the row `i` of [`ALL`].
pub fn k_row(i: usize) -> Key {
    Key::indexed("settings-row", i as u64)
}
/// The control of the row of this id.
pub fn k_setting(id: &str) -> Key {
    k_row(ALL.iter().position(|s| s.id == id).unwrap_or(ALL.len()))
}
pub fn k_search() -> Key {
    Key::named("settings-search")
}
pub fn k_restore() -> Key {
    Key::named("settings-restore-safe")
}
/// The button that gives the row `i` of [`ALL`] its factory keys back.
pub fn k_reset(i: usize) -> Key {
    Key::indexed("settings-reset", i as u64)
}
pub fn k_reset_all() -> Key {
    Key::named("settings-reset-all")
}
pub fn k_keep() -> Key {
    Key::named("settings-ask-keep")
}
pub fn k_change() -> Key {
    Key::named("settings-ask-change")
}
pub fn k_entry() -> Key {
    Key::named("settings-entry")
}
pub fn k_save() -> Key {
    Key::named("settings-entry-save")
}
pub fn k_cancel() -> Key {
    Key::named("settings-entry-cancel")
}
pub fn k_field(i: usize) -> Key {
    Key::indexed("settings-list-field", i as u64)
}
pub fn k_add() -> Key {
    Key::named("settings-list-add")
}
pub fn k_close() -> Key {
    Key::named("settings-list-close")
}
pub fn k_remove(i: usize) -> Key {
    Key::indexed("settings-list-remove", i as u64)
}
pub fn k_extra(i: usize) -> Key {
    Key::indexed("settings-list-extra", i as u64)
}

fn at(section: Section) -> usize {
    Section::ALL.iter().position(|s| *s == section).unwrap_or(0)
}

/// The label of the value `v` of a row.
pub(crate) fn label_of(
    setting: &Setting,
    value: &Value,
    settings: &Settings,
    texts: &Texts,
) -> String {
    if let Value::Language(lang) = value {
        return (texts.language)(lang.code());
    }
    if let Value::Engine(keyword) = value {
        let house = texts.engines.iter().find(|(k, _)| *k == keyword.as_str());
        return house
            .map(|(_, name)| (*name).to_owned())
            .unwrap_or_else(|| {
                let own = settings.own_engines.iter().find(|e| e.keyword == *keyword);
                own.map_or_else(|| keyword.clone(), |e| e.name.clone())
            });
    }
    let option = texts
        .of(setting.id)
        .and_then(|w| w.options.get(Setting::index(value)));
    option.map_or_else(String::new, |o| (*o).to_owned())
}

/// The values a row's menu offers, in its order.
fn choices(setting: &Setting, settings: &Settings) -> Vec<Value> {
    match setting.kind {
        Kind::Choice { options, .. } => (0..options).map(Value::Choice).collect(),
        Kind::Engine => ENGINES
            .iter()
            .map(|e| e.keyword.to_owned())
            .chain(settings.own_engines.iter().map(|e| e.keyword.clone()))
            .map(Value::Engine)
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether the option `value` is the one in use.
fn is_current(value: &Value, current: &Value) -> bool {
    match (value, current) {
        (Value::Engine(a), Value::Engine(b)) => a == b,
        _ => Setting::index(value) == Setting::index(current),
    }
}

/// The settings with the row set to `value`, if the row takes it.
fn with(setting: &Setting, settings: &Settings, value: Value) -> Option<Settings> {
    let mut next = settings.clone();
    (setting.set?)(&mut next, value).then_some(next)
}

fn changed(next: Option<Settings>) -> Vec<Event> {
    next.map(|n| Event::Changed(Box::new(n)))
        .into_iter()
        .collect()
}

impl Page {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn section(&self) -> Section {
        self.section
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// Shows a section; the search ends.
    pub fn show(&mut self, section: Section) -> Vec<Event> {
        self.stop_recording();
        self.section = section;
        if std::mem::take(&mut self.query).is_empty() {
            Vec::new()
        } else {
            vec![Event::Fill(SEARCH, String::new())]
        }
    }

    /// The search field's text.
    pub fn search(&mut self, text: &str) {
        if self.query != text.trim() {
            self.stop_recording();
            self.query = text.trim().to_owned();
            self.found = ScrollState::new();
        }
    }

    /// Closes what is open over the page and forgets the search.
    pub fn leave(&mut self) {
        self.stop_recording();
        self.ask = None;
        self.entry = None;
        self.sheet = None;
        self.query.clear();
    }

    /// The action waiting for its keys.
    pub fn recording(&self) -> Option<Slot> {
        self.recording
    }

    /// Ends a recording and forgets a refusal; `true` when there was one.
    pub fn stop_recording(&mut self) -> bool {
        let refused = self.refused.take().is_some();
        self.recording.take().is_some() || refused
    }

    /// A key pressed: `None` when no recording takes it.
    pub fn record(
        &mut self,
        keysym: u32,
        (ctrl, shift, alt, logo): (bool, bool, bool, bool),
        settings: &Settings,
    ) -> Option<Vec<Event>> {
        let slot = self.recording?;
        if self.over() {
            self.stop_recording();
            return None;
        }
        let id = match slot {
            Slot::Keys(id) => id,
            Slot::Video(key) => {
                let held = (ctrl, shift, alt, logo);
                return Some(match keys::pressed_video(keysym, held) {
                    keys::VideoPressed::Wait => Vec::new(),
                    keys::VideoPressed::Cancel => {
                        self.stop_recording();
                        Vec::new()
                    }
                    keys::VideoPressed::Refuse => {
                        self.refused = Some((slot, Refused::Unusable));
                        Vec::new()
                    }
                    keys::VideoPressed::Take(to) => self.take_video(key, to, settings),
                });
            }
        };
        Some(match keys::pressed(keysym, ctrl, shift, alt, logo) {
            keys::Pressed::Wait => Vec::new(),
            keys::Pressed::Cancel => {
                self.stop_recording();
                Vec::new()
            }
            keys::Pressed::Refuse(why) => {
                self.refused = Some((slot, why));
                Vec::new()
            }
            keys::Pressed::Take(combo) => self.take(id, combo, settings),
        })
    }

    /// Gives `id` the combination; refused, a recording goes on.
    fn take(&mut self, id: ShortcutId, combo: Option<Combo>, settings: &Settings) -> Vec<Event> {
        let mut next = settings.clone();
        if let Err(why) = next.set_combo(id, combo) {
            self.refused = Some((Slot::Keys(id), why));
            return Vec::new();
        }
        self.stop_recording();
        changed((next != *settings).then_some(next))
    }

    fn take_video(&mut self, key: VideoKey, to: Option<char>, settings: &Settings) -> Vec<Event> {
        let mut next = settings.clone();
        if let Err(why) = next.set_video_key(key, to) {
            self.refused = Some((Slot::Video(key), why));
            return Vec::new();
        }
        self.stop_recording();
        changed((next != *settings).then_some(next))
    }

    /// Whether a dialog or a sheet is open over the page.
    pub fn over(&self) -> bool {
        self.ask.is_some() || self.entry.is_some() || self.sheet.is_some()
    }

    /// Cancels the dialog or sheet in front; `false` when none is open.
    pub fn escape(&mut self) -> bool {
        self.ask.take().is_some() || self.entry.take().is_some() || self.sheet.take().is_some()
    }

    /// Opens the list sheet of a button.
    pub fn open_list(&mut self, action: ActionId) -> Vec<Event> {
        self.sheet = Some(Sheet {
            action,
            refused: false,
        });
        self.list_scroll = ScrollState::new();
        LIST_FIELDS
            .iter()
            .map(|f| Event::Fill(*f, String::new()))
            .collect()
    }

    /// Whether confirming the text dialog also lowers a protection now.
    fn entry_lowers(&self, settings: &Settings) -> bool {
        self.entry
            .as_ref()
            .and_then(|e| berilo_settings::setting(e.id))
            .is_some_and(|s| match s.kind {
                Kind::Choice { text: Some(t), .. } => {
                    s.lowers(&Value::Choice(t.option))
                        && !s.value(settings).is_some_and(|v| s.lowers(&v))
                }
                _ => false,
            })
    }

    /// A pointer click; `None` when the key is not the page's.
    pub fn click(&mut self, key: Key, settings: &Settings, facts: &Facts) -> Option<Vec<Event>> {
        if self.ask.is_some() {
            if key == k_change() {
                let ask = self.ask.take()?;
                let setting = berilo_settings::setting(ask.id)?;
                return Some(changed(with(setting, settings, ask.value)));
            }
            if key == k_keep() {
                self.ask = None;
                return Some(Vec::new());
            }
            return None;
        }
        if self.entry.is_some() {
            if key == k_save() {
                return Some(vec![Event::Submit]);
            }
            if key == k_cancel() {
                self.entry = None;
            }
            return (key == k_cancel() || key == k_entry()).then(Vec::new);
        }
        if let Some(action) = self.sheet.as_ref().map(|s| s.action) {
            return self.sheet_click(key, action, settings, facts);
        }
        if key == k_search() {
            return Some(Vec::new());
        }
        if key == k_restore() {
            let mut next = settings.clone();
            next.restore_safe();
            return Some(changed(Some(next)));
        }
        self.stop_recording();
        if key == k_reset_all() {
            let mut next = settings.clone();
            next.shortcuts.clear();
            next.video_binds = Settings::default().video_binds;
            return Some(changed(Some(next)));
        }
        if let Some(i) = (0..ALL.len()).find(|i| key == k_reset(*i)) {
            return Some(match ALL[i].kind {
                Kind::Shortcut(id) => self.take(id, Some(id.factory()), settings),
                Kind::VideoKey(key) => self.take_video(key, Some(key.factory()), settings),
                _ => Vec::new(),
            });
        }
        if let Some(i) = (0..Section::ALL.len()).find(|i| key == k_tab(*i)) {
            return Some(self.show(Section::ALL[i]));
        }
        let setting = &ALL[(0..ALL.len()).find(|i| key == k_row(*i))?];
        if facts.disabled.contains(&setting.id) {
            return Some(Vec::new());
        }
        Some(match setting.kind {
            Kind::Switch => {
                let on = setting.value(settings) != Some(Value::Switch(true));
                self.offer(setting, settings, Value::Switch(on))
            }
            Kind::Choice { .. } | Kind::Engine => self.menu(key, setting, settings),
            Kind::Language => vec![Event::Languages(key)],
            Kind::Action(action) if lists::owned(action) => self.open_list(action),
            Kind::Action(action) => vec![Event::Action(action)],
            Kind::Shortcut(id) => {
                self.recording = Some(Slot::Keys(id));
                Vec::new()
            }
            Kind::VideoKey(key) => {
                self.recording = Some(Slot::Video(key));
                Vec::new()
            }
            Kind::Live(id) => {
                let on = facts.live.iter().any(|(l, on)| *l == id && *on);
                vec![Event::Live(id, !on)]
            }
        })
    }

    /// Whether `key` takes a copy that lowers a protection.
    fn takes_lowered(&self, key: Key, facts: &Facts) -> bool {
        let importing = self
            .sheet
            .as_ref()
            .is_some_and(|s| s.action == ActionId::Import);
        importing
            && key == k_extra(0)
            && facts
                .lists
                .iter()
                .filter(|l| l.action == ActionId::Import)
                .any(|l| l.rows.iter().any(|r| r.key == data::LOWERED))
    }

    /// Enter or Space on a control: it never accepts a question that lowers
    /// a protection.
    pub fn activate(&mut self, key: Key, settings: &Settings, facts: &Facts) -> Option<Vec<Event>> {
        if self.ask.is_some() && key == k_change() || self.takes_lowered(key, facts) {
            return Some(Vec::new());
        }
        if self.entry.is_some() && (key == k_entry() || key == k_save()) {
            return Some(if self.entry_lowers(settings) {
                Vec::new()
            } else {
                vec![Event::Submit]
            });
        }
        if self.sheet.is_some() && (0..LIST_FIELDS.len()).any(|i| key == k_field(i)) {
            return Some(vec![Event::Submit]);
        }
        self.click(key, settings, facts)
    }

    fn sheet_click(
        &mut self,
        key: Key,
        action: ActionId,
        settings: &Settings,
        facts: &Facts,
    ) -> Option<Vec<Event>> {
        if key == k_close() {
            self.sheet = None;
            return Some(Vec::new());
        }
        if key == k_add() {
            return Some(vec![Event::Submit]);
        }
        if (0..LIST_FIELDS.len()).any(|i| key == k_field(i)) {
            return Some(Vec::new());
        }
        if action == ActionId::BarOrder {
            let next = order::click(key, settings)?;
            return Some(changed((next != *settings).then_some(next)));
        }
        let data = facts.lists.iter().find(|l| l.action == action);
        if let Some(i) = (0..data.map_or(0, |d| d.extra.len())).find(|i| key == k_extra(*i)) {
            return Some(vec![Event::ListExtra(action, i)]);
        }
        let rows = match data {
            Some(data) => data.rows.clone(),
            None => lists::rows(action, settings, &[]),
        };
        let i = (0..rows.len()).find(|i| key == k_remove(*i))?;
        let row = rows.into_iter().nth(i)?;
        Some(if lists::owned(action) {
            changed(Some(lists::remove(action, settings, &row.key)))
        } else {
            vec![Event::ListRemove(action, row.key)]
        })
    }

    fn menu(&mut self, key: Key, setting: &'static Setting, settings: &Settings) -> Vec<Event> {
        let current = setting.value(settings);
        let items = choices(setting, settings)
            .iter()
            .map(|value| {
                let chosen = current.as_ref().is_some_and(|c| is_current(value, c));
                let mark = if chosen {
                    Some("check")
                } else {
                    setting.lowers(value).then_some("circle-alert")
                };
                MenuItem {
                    // [`Page::labels`] fills it from the copy.
                    label: String::new(),
                    kind: MenuItemKind::Action,
                    icon: mark.map(MenuIcon::Semantic),
                    ..MenuItem::default()
                }
            })
            .collect();
        vec![Event::Menu(key, setting.id, items)]
    }

    /// Fills a menu's labels from the copy.
    pub fn labels(id: &str, items: &mut [MenuItem], settings: &Settings, texts: &Texts) {
        let Some(setting) = berilo_settings::setting(id) else {
            return;
        };
        for (item, value) in items.iter_mut().zip(choices(setting, settings)) {
            item.label = label_of(setting, &value, settings, texts);
        }
    }

    /// The option `index` of the menu of the row `id` was picked.
    pub fn pick(&mut self, id: &str, index: usize, settings: &Settings) -> Vec<Event> {
        let Some(setting) = berilo_settings::setting(id) else {
            return Vec::new();
        };
        if let Kind::Choice {
            text: Some(text), ..
        } = setting.kind
        {
            if index == text.option {
                return if text.rule == TextRule::Folder {
                    vec![Event::ChooseFolder(setting.id)]
                } else {
                    self.type_text(setting.id, settings)
                };
            }
        }
        match choices(setting, settings).into_iter().nth(index) {
            Some(value) => self.offer(setting, settings, value),
            None => Vec::new(),
        }
    }

    /// Opens the text dialog of the row `id`, filled with the kept text.
    pub fn type_text(&mut self, id: &str, settings: &Settings) -> Vec<Event> {
        let Some(setting) = berilo_settings::setting(id) else {
            return Vec::new();
        };
        let Some(kept) = setting.kept else {
            return Vec::new();
        };
        self.entry = Some(Entry {
            id: setting.id,
            refused: false,
        });
        vec![Event::Fill(ENTRY, kept(settings).to_owned())]
    }

    /// Sets a switch or a choice, asking first when it lowers a protection.
    fn offer(
        &mut self,
        setting: &'static Setting,
        settings: &Settings,
        value: Value,
    ) -> Vec<Event> {
        if setting
            .value(settings)
            .is_some_and(|c| is_current(&value, &c))
        {
            return Vec::new();
        }
        if setting.lowers(&value) {
            self.ask = Some(Ask {
                id: setting.id,
                value,
            });
            return Vec::new();
        }
        changed(with(setting, settings, value))
    }

    /// The text of the option `id`, typed or chosen; refused, nothing changes.
    pub fn give(&mut self, id: &str, text: &str, settings: &Settings) -> Vec<Event> {
        let next = berilo_settings::setting(id).and_then(|s| match s.kind {
            Kind::Choice { text: Some(t), .. } => {
                with(s, settings, Value::Text(t.option, text.to_owned()))
            }
            _ => None,
        });
        match &mut self.entry {
            Some(entry) if next.is_none() => entry.refused = true,
            _ => self.entry = None,
        }
        changed(next)
    }

    /// Takes what the fields of the dialog or sheet hold.
    pub fn submit(
        &mut self,
        field: &dyn Fn(FieldId) -> Option<String>,
        settings: &Settings,
    ) -> Vec<Event> {
        if let Some(id) = self.entry.as_ref().map(|e| e.id) {
            return self.give(id, &field(ENTRY).unwrap_or_default(), settings);
        }
        let Some(sheet) = &mut self.sheet else {
            return Vec::new();
        };
        let typed: Vec<String> = LIST_FIELDS
            .iter()
            .map(|f| field(*f).unwrap_or_default())
            .collect();
        let empty = LIST_FIELDS.iter().map(|f| Event::Fill(*f, String::new()));
        let mut typed = typed;
        if sheet.action == ActionId::BlockerSites {
            let host = typed.first().and_then(|t| TextRule::Site.clean(t));
            sheet.refused = host.is_none();
            let Some(host) = host else {
                return Vec::new();
            };
            typed = vec![host];
        }
        if !lists::owned(sheet.action) {
            return std::iter::once(Event::ListAdd(sheet.action, typed))
                .chain(empty)
                .collect();
        }
        let next = lists::add(sheet.action, settings, &typed);
        sheet.refused = next.is_none();
        if sheet.refused {
            return Vec::new();
        }
        let mut out = changed(next);
        out.extend(empty);
        out
    }

    /// A field changed: its error goes, and the search is read.
    pub fn field_changed(&mut self, field: FieldId) -> Option<Vec<Event>> {
        if field == SEARCH {
            return Some(vec![Event::ReadSearch]);
        }
        if field == ENTRY {
            if let Some(entry) = &mut self.entry {
                entry.refused = false;
            }
            return Some(Vec::new());
        }
        if !LIST_FIELDS.contains(&field) {
            return None;
        }
        if let Some(sheet) = &mut self.sheet {
            sheet.refused = false;
        }
        Some(Vec::new())
    }

    fn shown_scroll(&mut self) -> &mut ScrollState {
        if self.query.is_empty() {
            &mut self.scrolls[at(self.section)]
        } else {
            &mut self.found
        }
    }

    /// The scroll follows a focus that changes node; a moved row keeps its
    /// button's key, so its new place is followed here.
    fn follow_list(&mut self, cx: &mut impl Follow) {
        // What the laid out rows were translated by.
        let shown = self.list_scroll.offset();
        self.list_scroll.follow(k_list(), cx);
        let now = cx
            .focused_within(k_list())
            .zip(cx.rect_of(k_list()))
            .map(|((key, rect), area)| (key, rect.y - area.y + shown, rect.h));
        let before = std::mem::replace(&mut self.focus_at, now.map(|(k, top, _)| (k, top)));
        if let (Some((key, top, h)), Some((was, at))) = (now, before) {
            if key == was && (top - at).abs() > 0.5 {
                self.list_scroll.scroll_to_show(top, top + h);
                cx.redraw();
            }
        }
    }

    /// A vertical wheel turn over `key`.
    pub fn wheel(&mut self, key: Key, dy: f32) {
        if self.ask.is_some() || self.entry.is_some() {
            // The page under a question stays where it is.
        } else if self.sheet.is_some() {
            self.list_scroll.wheel(dy);
        } else if key == wheel_key(k_nav()) || (0..Section::ALL.len()).any(|i| key == k_tab(i)) {
            self.nav.wheel(dy);
        } else {
            self.shown_scroll().wheel(dy);
        }
    }

    pub fn follow(&mut self, cx: &mut impl Follow) {
        if self.sheet.is_some() {
            self.follow_list(cx);
        }
        self.nav.follow(k_nav(), cx);
        let key = if self.query.is_empty() {
            k_scroll(self.section)
        } else {
            k_found()
        };
        self.shown_scroll().follow(key, cx);
    }

    /// How far the shown section is scrolled.
    pub fn offset(&self) -> f32 {
        self.scrolls[at(self.section)].offset()
    }
}
