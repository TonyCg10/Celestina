//! The address bar: the site shown at rest, the typed text and its suggestions while editing, and the keys that drive them.

use std::time::Instant;

use berilo_core::{
    confusables::KnownSites,
    site_width,
    url_display::{self, Display, Kind},
    Bookmarks, History, HistoryEntry, Profile, SidebarMode,
};
use berilo_engine::{FetchError, FetchId};
use berilo_page::suggest::{self, Remote};
use celestina_app::controls::with_field_states;
use celestina_app::{
    controls::{icon_button, Label},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, ListKey, Plate, View};

use super::{centred, glyph, text_style, translate, Effect, Ui, ADDRESS_HEIGHT, ADDRESS_RADIUS};
use crate::copy;
pub(super) use crate::web::kit::BUTTON;
use crate::web::suggestions::{self, Pick, Suggestion};
pub use crate::web::suggestions::{k_suggestion, Search, Sources};

/// The text field the bar edits in.
pub const FIELD: FieldId = FieldId(0xBE02);
/// The bar's inner measures: the lead glyph and a trailing button (D13). Its
/// side padding and gap are the theme's `spacing.md` and `spacing.sm`.
const LEAD: f32 = 18.0;
/// A character's width as a share of the type size, as `line` estimates it.
const CHAR_WIDTH: f32 = 0.56;

const CHIP_HEIGHT: f32 = 20.0;
/// The bar's padding and gap when the site needs the room.
const TIGHT_PAD: f32 = 8.0;
const TIGHT_GAP: f32 = 4.0;
/// Visits kept in memory for suggestions until the next start reads the file.
const MAX_VISITED: usize = 500;

pub fn k_address() -> Key {
    Key::named("address")
}
pub fn k_address_field() -> Key {
    Key::named("address-field")
}
pub fn k_shield() -> Key {
    Key::named("address-shield")
}

/// The sharing indicator; a click ends the share (6.4).
pub fn k_share_stop() -> Key {
    Key::named("address-share-stop")
}
/// The shown tab's video plays and can float, or floats and a click brings it
/// back (6.13).
pub fn k_float() -> Key {
    Key::named("address-float")
}
/// The camera or the microphone is on in the shown tab.
pub fn k_recording() -> Key {
    Key::named("address-recording")
}
/// Where the address is being typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressPlace {
    /// The sidebar's bar, or the icon column's.
    Bar,
    /// The home page's field.
    Home,
    /// The floating finder, where Enter opens a new tab.
    Finder,
}

pub struct Address {
    pub(crate) editing: bool,
    /// [`AddressPlace::Bar`] while nothing is edited.
    pub(crate) place: AddressPlace,
    /// The finder closed and the window has yet to hand the keys back.
    pub(crate) finder_left: bool,
    /// The field held the focus since editing began; losing it ends editing.
    seen_focus: bool,
    /// The text the field was filled with; suggestions wait for a change.
    initial: String,
    selected: usize,
    pub(crate) items: Vec<Suggestion>,
    history: History,
    bookmarks: Bookmarks,
    visited: Vec<HistoryEntry>,
    known: KnownSites,
    remote: Remote,
    /// The engine bare words search with.
    pub(crate) search: Search,
}

impl Address {
    pub fn new() -> Self {
        Self {
            editing: false,
            place: AddressPlace::Bar,
            finder_left: false,
            seen_focus: false,
            initial: String::new(),
            selected: 0,
            items: Vec::new(),
            history: History::default(),
            bookmarks: Bookmarks::default(),
            visited: Vec::new(),
            known: KnownSites::house(),
            remote: Remote::default(),
            search: Search::default(),
        }
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    /// The sites the look-alike warning compares with.
    pub fn known(&self) -> &KnownSites {
        &self.known
    }

    /// What the home page counts: the file's visits and this run's.
    pub(super) fn visits(&self) -> (&[HistoryEntry], &[HistoryEntry]) {
        (self.history.entries(), &self.visited)
    }

    pub fn items(&self) -> &[Suggestion] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    fn close(&mut self) {
        self.finder_left |= self.place == AddressPlace::Finder;
        self.editing = false;
        self.place = AddressPlace::Bar;
        self.seen_focus = false;
        self.items.clear();
        self.selected = 0;
        self.remote = Remote::default();
    }
}

impl Default for Address {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    /// The history and bookmarks read at start.
    pub fn set_library(&mut self, history: History, bookmarks: Bookmarks) {
        self.address.history = history;
        self.address.bookmarks = bookmarks;
        self.home.loaded = true;
        self.rerank_home();
    }

    pub(super) fn take_visits(&mut self) -> Vec<HistoryEntry> {
        std::mem::take(&mut self.address.visited)
    }

    pub(super) fn restore_visits(&mut self, visited: Vec<HistoryEntry>) {
        self.address.visited = visited;
        self.rerank_home();
    }

    pub fn library(&self) -> (&History, &Bookmarks) {
        (&self.address.history, &self.address.bookmarks)
    }

    /// Drops the visits from `since` on that the person cleared.
    /// `left` is what the file still keeps.
    pub fn forget_history(&mut self, since: u64, left: History) {
        self.address.history = left;
        self.address.visited.retain(|e| e.time < since);
        self.rerank_home();
    }

    /// Drops the visits older than `cutoff`, past a shorter retention.
    pub fn forget_older(&mut self, cutoff: u64) {
        self.address.history.retain_since(cutoff);
        self.address.visited.retain(|e| e.time >= cutoff);
        self.rerank_home();
    }

    /// A page the person visited this run.
    pub fn note_visit(&mut self, entry: HistoryEntry) {
        let visited = &mut self.address.visited;
        visited.retain(|e| e.url != entry.url);
        visited.push(entry);
        if visited.len() > MAX_VISITED {
            visited.remove(0);
        }
        self.rerank_home();
    }

    pub fn address(&self) -> &Address {
        &self.address
    }

    /// The suggestions card shows while editing with something offered.
    pub fn suggestions_open(&self) -> bool {
        self.address.editing
            && self.address.place != AddressPlace::Finder
            && !self.address.items.is_empty()
    }

    pub(super) fn active_url<'a>(&self, profile: &'a Profile) -> Option<&'a str> {
        self.active
            .and_then(|t| profile.tab(t))
            .map(|t| t.url.as_str())
            .filter(|u| !u.is_empty() && *u != "about:blank")
    }

    /// Starts editing: the bar fills with the full address, selected.
    pub fn begin_address(&mut self, profile: &Profile) -> Vec<Effect> {
        let text = self
            .active_url(profile)
            .and_then(|u| url::Url::parse(u).ok())
            .map(|u| url_display::focused(&u))
            .unwrap_or_default();
        let place = if self.is_home(profile) {
            AddressPlace::Home
        } else {
            AddressPlace::Bar
        };
        vec![self.begin_editing(text, place)]
    }

    /// Editing begins with `text` in `place` (the home field also for a tab
    /// that is about to show it).
    pub(super) fn begin_editing(&mut self, text: String, place: AddressPlace) -> Effect {
        self.address.close();
        self.address.editing = true;
        self.address.place = place;
        self.address.initial.clone_from(&text);
        Effect::FocusAddress(text)
    }

    /// The field's text changed.
    pub fn address_typed(&mut self, text: &str, profile: &Profile) {
        if self.address.place == AddressPlace::Finder && text.trim().is_empty() {
            self.address.selected = 0;
            self.address.items = self.finder_sites(profile);
            return;
        }
        let address = &mut self.address;
        address.selected = 0;
        if !address.editing || text == address.initial {
            address.items.clear();
            return;
        }
        let tabs: Vec<(berilo_core::TabId, &str, &str)> = profile
            .pinned
            .iter()
            .chain(profile.spaces.iter().flat_map(|s| &s.tabs))
            .map(|t| (t.id, t.title.as_str(), t.url.as_str()))
            .collect();
        address.items = suggestions::suggest(
            text,
            &tabs,
            &address.history,
            &address.visited,
            &address.bookmarks,
            &address.search,
        );
    }

    /// The typed text may be asked of the search engine after a pause;
    /// `false` when nothing leaves.
    pub fn suggestion_wanted(&mut self, text: &str, now: Instant) -> bool {
        let address = &mut self.address;
        let search = &address.search;
        let url = (address.editing && search.sources.engine && text != address.initial)
            .then(|| suggest::request(text, &search.keyword, &search.own))
            .flatten();
        let wanted = url.is_some();
        address.remote.typed(url, now);
        wanted
    }

    pub fn suggestion_due(&mut self, now: Instant) -> Option<String> {
        self.address.remote.due(now)
    }

    pub fn suggestion_sent(&mut self, id: FetchId) {
        self.address.remote.sent(id);
    }

    /// An answer came; `true` when it was the one waited for.
    pub fn suggestions_arrived(
        &mut self,
        id: FetchId,
        result: &Result<Vec<u8>, FetchError>,
    ) -> bool {
        let address = &mut self.address;
        if !address.remote.takes(id) {
            return false;
        }
        let texts = result.as_deref().map(suggest::parse).unwrap_or_default();
        let added = suggestions::add_engine(&mut address.items, texts, &address.search);
        if address.selected > 0 {
            address.selected = (address.selected + added).min(address.items.len() - 1);
        }
        true
    }

    /// Up and Down move over the suggestions.
    pub fn address_key(&mut self, key: ListKey) -> Vec<Effect> {
        let n = self.address.items.len();
        if n > 0 {
            let at = self.address.selected;
            match key {
                ListKey::Down => self.address.selected = (at + 1) % n,
                ListKey::Up => self.address.selected = (at + n - 1) % n,
                _ => {}
            }
        }
        Vec::new()
    }

    /// Enter (`alt` opens a glance) on the selected suggestion, or on the
    /// typed text when nothing is offered.
    pub fn submit_address(&mut self, text: &str, alt: bool) -> Vec<Effect> {
        let bare = self.address.items.is_empty() && text.trim().is_empty();
        if bare && self.address.place == AddressPlace::Finder {
            return Vec::new();
        }
        let picked = match self.address.items.get(self.address.selected) {
            Some(item) => item.pick(&self.address.search),
            None => Suggestion::Search {
                text: text.to_owned(),
                engine: String::new(),
                load: false,
            }
            .pick(&self.address.search),
        };
        self.finish_pick(picked, alt)
    }

    /// A click on suggestion `i`.
    pub fn pick_suggestion(&mut self, i: usize) -> Vec<Effect> {
        let picked = self
            .address
            .items
            .get(i)
            .and_then(|s| s.pick(&self.address.search));
        self.finish_pick(picked, false)
    }

    fn finish_pick(&mut self, picked: Option<Pick>, alt: bool) -> Vec<Effect> {
        let Some(picked) = picked else {
            return Vec::new();
        };
        let finder = self.address.place == AddressPlace::Finder;
        self.address.close();
        vec![match picked {
            Pick::Switch(tab) => Effect::Show(Some(tab)),
            Pick::Navigate(url) if alt => Effect::OpenGlance(url),
            Pick::Navigate(url) if finder => Effect::OpenTab(url),
            Pick::Navigate(url) => Effect::Navigate(url),
        }]
    }

    /// Whether the field holds the focus, seen once a frame: after it held
    /// it, losing it ends editing. True when the view changed.
    pub fn address_focus(&mut self, focused: bool) -> bool {
        let address = &mut self.address;
        if !address.editing {
            return false;
        }
        if focused {
            address.seen_focus = true;
            return false;
        }
        if address.seen_focus {
            address.close();
            return true;
        }
        false
    }

    /// Escape: ends editing; true when it was editing.
    pub fn address_cancel(&mut self) -> bool {
        let was = self.address.editing;
        self.address.close();
        was
    }

    /// A new tab holding `url`, shown, for an address typed with no page open.
    pub fn open_url_tab(&mut self, profile: &mut Profile, url: &str) -> Vec<Effect> {
        self.open_url_tab_in(profile, self.space, url)
    }

    /// A new tab for `url` in `space`, shown. Every tab opened while the
    /// window runs comes through here: only `http:`, `https:` and
    /// `about:blank` open (threat model 8.2); anything else opens nothing.
    pub fn open_url_tab_in(
        &mut self,
        profile: &mut Profile,
        space: berilo_core::SpaceId,
        url: &str,
    ) -> Vec<Effect> {
        if !berilo_core::tab::is_restorable_url(url) {
            return Vec::new();
        }
        let id = profile.next_tab_id();
        let Some(space) = profile.spaces.iter_mut().find(|s| s.id == space) else {
            return Vec::new();
        };
        space.tabs.push(berilo_core::Tab::new(id, url));
        self.forget_tab_number(id);
        vec![Effect::Show(Some(id))]
    }
}

fn chip(key: &'static str, text: &str, danger: bool, cx: &ViewCx<'_>) -> View {
    let (fill, ink) = if danger {
        (Role::DangerFill, Role::DangerFillInk)
    } else {
        (Role::ControlHover, Role::TextHi)
    };
    centred(view::row(Key::named(key)))
        .height(CHIP_HEIGHT)
        .radius(CHIP_HEIGHT / 2.0)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .fill(fill)
        .child(view::text(
            Key::named("address-chip-text"),
            text,
            text_style(cx.theme.type_scale.caption, Weight::Regular, ink),
        ))
}

/// A chip squeezed to its mark: a round badge that still names itself.
fn chip_mark(key: &'static str, text: &str, danger: bool, cx: &ViewCx<'_>) -> View {
    let (fill, ink) = if danger {
        (Role::DangerFill, Role::DangerFillInk)
    } else {
        (Role::ControlHover, Role::TextHi)
    };
    let mut mark = centred(view::row(Key::named(key)))
        .size(CHIP_HEIGHT, CHIP_HEIGHT)
        .radius(CHIP_HEIGHT / 2.0)
        .fill(fill)
        .hover_only()
        .label(text.to_owned())
        .child(glyph(
            Key::named("address-chip-mark"),
            "circle-alert",
            12.0,
            ink,
        ));
    mark.style.justify_content = taffy::JustifyContent::CENTER;
    let _ = cx;
    mark
}

/// The glyph that leads the resting bar for a page of `kind`.
fn lead_of(kind: &Kind, excepted: bool) -> &'static str {
    match kind {
        _ if excepted => "circle-alert",
        Kind::Web { secure: true } => "lock",
        Kind::Web { secure: false } => "circle-alert",
        _ => "globe",
    }
}

/// The width the resting bar leaves its text in a column `inner` px wide.
fn resting_room(ui: &Ui, inner: f32, stop: bool, theme: &Theme) -> f32 {
    let buttons = 2
        + usize::from(stop)
        + ui.reader_buttons()
        + usize::from(floats(ui).is_some())
        + usize::from(translate::lit(ui).is_some());
    // The recording mark is one more child before the buttons.
    let mark = ui.active.and_then(|tab| ui.recording_icon(tab));
    let mark_px = mark.map_or(0.0, |_| LEAD + theme.spacing.sm);
    // Negative when the fixed parts alone do not fit: what tightening the bar
    // gains back starts from there.
    text_room(inner, buttons, theme) - mark_px
}

/// The resting content: lead glyph, the site in bold, chips, in one line.
struct Resting {
    parts: Vec<View>,
    /// The bar closes its padding and gaps to make room.
    tight: bool,
    /// The vault's key still has its place.
    key: bool,
    /// So has the floating video's button, which the window itself repeats.
    float: bool,
    /// And the translation's.
    translate: bool,
}

fn resting(ui: &Ui, shown: &Display, inner: f32, stop: bool, cx: &ViewCx<'_>) -> Resting {
    let size = cx.theme.type_scale.body;
    let excepted = ui.safety.cert_exception;
    let danger = shown.looks_like.is_some() || excepted;
    let caption = cx.theme.type_scale.caption;
    let gap = cx.theme.spacing.sm;
    let chip_px = |text: &str| text.chars().count() as f32 * caption * CHAR_WIDTH + 16.0 + gap;
    let mut wanted: Vec<(&'static str, String, bool)> = Vec::new();
    if shown.not_secure() || excepted {
        wanted.push((
            "address-chip-insecure",
            copy::NOT_SECURE.to_owned(),
            excepted,
        ));
    }
    if let Some(site) = &shown.looks_like {
        wanted.push(("address-chip-looks-like", copy::looks_like(site), true));
    }
    let name = match &shown.kind {
        Kind::Web { .. } => shown.site.as_str(),
        Kind::Other(name) => name,
        Kind::File => "file",
        Kind::Blob { site } => site.as_deref().unwrap_or("blob"),
        Kind::Blank | Kind::Srcdoc => "",
    };
    let mut port = shown.port.map(|p| format!(":{p}")).unwrap_or_default();
    let mut port_px = site_width::of(&port, size);
    let need = site_width::of(name, size) + port_px;
    // What gives way for the site, in this order: the chips' words, the
    // bar's spacing, the vault's key, the translation's button, the floating video's button, the subdomains, a port that would leave
    // the site under six letters and, last, the start of the site itself (author, 2026-12-26: always one line).
    let mut room = resting_room(ui, inner, stop, cx.theme);
    let words_px: f32 = wanted.iter().map(|(_, t, _)| chip_px(t)).sum();
    let compact = !wanted.is_empty() && room - words_px < need;
    let chips: Vec<View> = wanted
        .iter()
        .map(|(key, text, danger)| {
            if compact {
                room -= CHIP_HEIGHT + gap;
                chip_mark(key, text, *danger, cx)
            } else {
                room -= chip_px(text);
                chip(key, text, *danger, cx)
            }
        })
        .collect();
    let tight = need > room;
    let (mut key, mut float) = (true, floats(ui).is_some());
    let mut translate = translate::lit(ui).is_some();
    if tight {
        // Padding and gaps: one gap for each child past the first.
        let marks = usize::from(stop)
            + usize::from(float)
            + usize::from(translate)
            + usize::from(ui.active.and_then(|t| ui.recording_icon(t)).is_some());
        let gaps = (4 + chips.len() + marks) as f32;
        room += 2.0 * (cx.theme.spacing.md - TIGHT_PAD) + gaps * (gap - TIGHT_GAP);
        if need > room {
            key = false;
            room += BUTTON + TIGHT_GAP;
        }
        if translate && need > room {
            translate = false;
            room += BUTTON + TIGHT_GAP;
        }
        if float && need > room {
            float = false;
            room += BUTTON + TIGHT_GAP;
        }
    }
    if need > room && room - port_px < 6.0 * size {
        (port, port_px) = (String::new(), 0.0);
    }
    let cut = site_width::tail(name, room - port_px, size);
    let spare = (room - need).max(0.0) / (size * CHAR_WIDTH);
    let chars = name.chars().count() + port.chars().count() + spare as usize;
    let prefix = match shown.kind {
        Kind::Web { .. } => shown.fitted(chars).0,
        _ => String::new(),
    };
    let text = |key: &'static str, s: &str, weight| {
        view::text(Key::named(key), s, text_style(size, weight, Role::TextHi))
    };
    let mut label = centred(view::row(Key::named("address-text"))).clip();
    label.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    if !prefix.is_empty() {
        // The subdomains give way, whatever the guesses said.
        let mut before = text("address-prefix", &prefix, Weight::Regular).elide();
        before.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        label = label.child(before);
    }
    let mut site_text = text("address-site", &cut, Weight::Semibold);
    site_text.style.flex_shrink = 0.0;
    label = label.child(site_text);
    if !port.is_empty() {
        let mut port_text = text("address-port", &port, Weight::Regular);
        port_text.style.flex_shrink = 0.0;
        label = label.child(port_text);
    }
    let lead = glyph(
        Key::named("address-lead"),
        lead_of(&shown.kind, excepted),
        18.0,
        if danger { Role::Danger } else { Role::TextLo },
    );
    let parts = [lead, label].into_iter().chain(chips).collect();
    Resting {
        parts,
        tight,
        key,
        float,
        translate,
    }
}

/// The bar: at rest the site of the active tab (never the path), in
/// edit the field.
pub fn bar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    bar_in(ui, profile, cx, ui.inner_width(cx.theme), false)
}

/// The width the text of the resting bar may take in a bar `inner` px wide:
/// what is left after the padding, the lead glyph, the `buttons` that
/// follow and the gaps between all of them (D13).
pub(super) fn text_room(inner: f32, buttons: usize, theme: &Theme) -> f32 {
    let n = buttons as f32;
    let fixed = 2.0 * theme.spacing.md + LEAD + n * BUTTON + (n + 2.0) * theme.spacing.sm;
    inner - fixed
}

/// The active page's address as the bar names it; `None` without a page.
fn shown_page(ui: &Ui, profile: &Profile) -> Option<Display> {
    let url = url::Url::parse(ui.active_url(profile)?).ok()?;
    let mut shown = url_display::display(&url, &ui.address.known);
    if !ui.settings_values().lookalike {
        shown.looks_like = None;
    }
    (!matches!(shown.kind, Kind::Blank | Kind::Srcdoc)).then_some(shown)
}

/// [`bar`] `inner` px wide. `framed` is the field of the icon column's top
/// bar: it keeps the trailing buttons while edited, and the share's stop
/// stands beside it instead of inside.
pub fn bar_in(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>, inner: f32, framed: bool) -> View {
    let stop = ui.safety.share_active && !framed;
    let room = resting_room(ui, inner, stop, cx.theme).max(0.0);
    let (height, radius) = if framed {
        let frame = ui.frame();
        (frame.element, frame.radius(cx.theme.metrics.radius.window))
    } else {
        (ADDRESS_HEIGHT, ADDRESS_RADIUS)
    };
    let mut plate = centred(view::row(k_address()))
        .height(height)
        .radius(radius)
        .padding_xy(cx.theme.spacing.md, 0.0)
        .gap(cx.theme.spacing.sm)
        .fill(Role::ControlFill)
        .stroke(Role::HairlineControl)
        .plate(Plate::Field);
    let typing = ui.address.editing && ui.address.place == AddressPlace::Bar;
    let hovered = cx.lit(k_address()).hovered || (typing && cx.lit(k_address_field()).hovered);
    plate = with_field_states(plate, k_address(), (hovered, typing, false), radius, cx);
    if typing {
        let mut field = view::field(
            k_address_field(),
            FIELD,
            copy::SEARCH_PLACEHOLDER,
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
        )
        .grow();
        field.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let field = field.stretched();
        let editing = plate
            .child(glyph(
                Key::named("address-lead"),
                "search",
                18.0,
                Role::TextLo,
            ))
            .child(field);
        // The top bar's field keeps its key and shield (D11).
        return if framed {
            editing.children(trailing(ui, (true, floats(ui).is_some(), true), false, cx))
        } else {
            editing
        };
    }
    plate = plate.interactive().focusable();
    let (mut key, mut float, mut translate) = (true, false, false);
    if let Some(section) = ui.settings_page() {
        let title = crate::copy::SETTINGS_TEXTS
            .sections
            .iter()
            .zip(crate::prefs::Section::ALL)
            .find(|(_, s)| *s == section)
            .map_or("", |(w, _)| w.title);
        plate = plate
            .child(glyph(
                Key::named("address-lead"),
                "settings",
                18.0,
                Role::TextLo,
            ))
            .child(super::line(
                Key::named("address-text"),
                &copy::settings_title(title),
                room,
                cx.theme.type_scale.body,
                Weight::Semibold,
                Role::TextHi,
            ));
    } else {
        match shown_page(ui, profile) {
            Some(shown) => {
                let shows = resting(ui, &shown, inner, stop, cx);
                if shows.tight {
                    plate = plate.padding_xy(TIGHT_PAD, 0.0).gap(TIGHT_GAP);
                }
                (key, float, translate) = (shows.key, shows.float, shows.translate);
                plate = plate.children(shows.parts);
            }
            None => {
                plate = plate
                    .child(glyph(
                        Key::named("address-lead"),
                        "search",
                        18.0,
                        Role::TextLo,
                    ))
                    .child(super::line(
                        Key::named("address-text"),
                        copy::SEARCH_PLACEHOLDER,
                        room,
                        cx.theme.type_scale.body,
                        Weight::Regular,
                        Role::TextFaint,
                    ));
            }
        }
    }
    plate = plate
        .child(view::row(Key::named("address-fill")).grow())
        .children(trailing(ui, (key, float, translate), stop, cx));
    plate
}

/// Whether the shown tab's video is in the floating window; `None` when it
/// has none that could be.
pub(super) fn floats(ui: &Ui) -> Option<bool> {
    let away = ui.active.is_some() && ui.active == ui.web.floating;
    (away || ui.web.floatable).then_some(away)
}

/// The bar's end: stop sharing while a page shares, the mark of a page that
/// records, the floating video's button, the translation's, the vault key and the shield.
fn trailing(
    ui: &Ui,
    (key, float, translate): (bool, bool, bool),
    stop: bool,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let mut out = Vec::new();
    if stop {
        out.push(share_stop_button(cx));
    }
    if let Some(icon) = ui.active.and_then(|tab| ui.recording_icon(tab)) {
        out.push(glyph(k_recording(), icon, LEAD, Role::Accent));
    }
    out.extend(super::reader::address_buttons(ui, cx));
    if let Some(away) = floats(ui).filter(|_| float) {
        out.push(float_button(away, cx));
    }
    let lit = translate::lit(ui).filter(|_| translate);
    out.extend(lit.map(|lit| translate::translate_button(lit, cx)));
    out.extend(key.then(|| super::vault::key_button(cx)));
    out.push(super::shield::shield_button(ui, cx));
    out
}

/// The button that ends a screen share.
pub(super) fn share_stop_button(cx: &ViewCx<'_>) -> View {
    icon_button(
        k_share_stop(),
        "monitor",
        Label::new(copy::SHARE_STOP),
        true,
        cx,
    )
    .size(BUTTON, BUTTON)
}

/// The button that floats the page's video or, lit, brings it back.
fn float_button(away: bool, cx: &ViewCx<'_>) -> View {
    let says = Label::new(if away {
        copy::FLOAT_BRING
    } else {
        copy::FLOAT_ASK
    });
    let mut button = icon_button(k_float(), "picture-in-picture-2", says, true, cx);
    if away {
        let glyphs = std::mem::take(&mut button.children);
        button.children = glyphs.into_iter().map(|g| g.tint(Role::Accent)).collect();
    }
    button.size(BUTTON, BUTTON)
}

/// Where the suggestions card hangs in a window `window_w` wide: under the
/// bar the field is in.
pub fn card_origin(ui: &Ui, window_w: f32, theme: &Theme) -> (f32, f32) {
    if ui.mode() == SidebarMode::Rail {
        return super::rail::card_origin(ui, window_w);
    }
    let top =
        super::sidebar::SECTION_GAP + super::TOP_ROW + super::sidebar::SECTION_GAP + ADDRESS_HEIGHT;
    let origin = super::window::sidebar_origin(ui, theme);
    (origin + super::SIDE_PAD, origin + top + 4.0)
}

#[cfg(test)]
mod tests {
    use berilo_core::{ProfileId, Space, SpaceId, Tab, TabId};

    use super::*;

    fn profile() -> Profile {
        let mut p = Profile::new(ProfileId("personal".into()), "Personal");
        let mut space = Space::new(SpaceId(1), "one");
        space
            .tabs
            .push(Tab::new(TabId(1), "https://docs.google.com/a/b?c=d"));
        p.spaces.push(space);
        p
    }

    #[test]
    fn new_tabs_open_web_addresses_only() {
        let mut p = profile();
        let mut ui = Ui::new(&p);
        for bad in [
            "data:text/html,<b>x</b>",
            "javascript:alert(1)",
            "chrome://settings",
            "file:///etc/passwd",
            "about:config",
        ] {
            assert!(
                ui.open_url_tab_in(&mut p, SpaceId(1), bad).is_empty(),
                "{bad}"
            );
        }
        assert_eq!(p.spaces[0].tabs.len(), 1, "no tab was added");
        for good in ["https://a.example/", "http://b.example/", "about:blank"] {
            assert_eq!(ui.open_url_tab_in(&mut p, SpaceId(1), good).len(), 1);
        }
        assert_eq!(p.spaces[0].tabs.len(), 4);
    }

    #[test]
    fn begin_fills_the_full_address() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.note_active(&p, Some(TabId(1)));
        let effects = ui.begin_address(&p);
        assert_eq!(
            effects,
            vec![Effect::FocusAddress(
                "https://docs.google.com/a/b?c=d".into()
            )]
        );
        assert!(ui.address().editing());
    }

    #[test]
    fn typed_text_offers_search_and_enter_navigates() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.begin_address(&p);
        ui.address_typed("fresas", &p);
        assert!(ui.suggestions_open());
        let effects = ui.submit_address("fresas", false);
        assert_eq!(
            effects,
            vec![Effect::Navigate("https://duckduckgo.com/?q=fresas".into())]
        );
        assert!(!ui.address().editing());
    }

    #[test]
    fn the_engines_suggestions_come_only_when_set_and_are_only_searched() -> Result<(), String> {
        let p = profile();
        let mut ui = Ui::new(&p);
        let now = Instant::now();
        ui.begin_address(&p);
        ui.address_typed("fresas", &p);
        assert!(!ui.suggestion_wanted("fresas", now), "off by default");
        ui.set_settings_values(crate::prefs::Settings {
            remote_suggestions: true,
            ..Default::default()
        });
        assert!(ui.suggestion_wanted("fresas", now));
        let url = ui.suggestion_due(now + suggest::DEBOUNCE).ok_or("no url")?;
        assert!(url.starts_with("https://duckduckgo.com/ac/"), "{url}");
        ui.suggestion_sent(FetchId(3));
        let body = br#"["fresas",["fresas","https://evil.example/"]]"#.to_vec();
        assert!(!ui.suggestions_arrived(FetchId(2), &Ok(body.clone())));
        assert!(ui.suggestions_arrived(FetchId(3), &Ok(body)));
        assert_eq!(ui.address().items().len(), 2, "the typed text is not twice");
        assert_eq!(
            ui.pick_suggestion(1),
            vec![Effect::Navigate(
                "https://duckduckgo.com/?q=https%3A%2F%2Fevil.example%2F".into()
            )]
        );
        assert_eq!(ui.suggestion_due(now + suggest::TIMEOUT), None);
        assert!(!ui.suggestion_wanted("fresas", now), "not while at rest");
        Ok(())
    }

    #[test]
    fn alt_enter_opens_a_glance() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.begin_address(&p);
        ui.address_typed("example.com", &p);
        let effects = ui.submit_address("example.com", true);
        assert_eq!(
            effects,
            vec![Effect::OpenGlance("https://example.com/".into())]
        );
    }

    #[test]
    fn refused_text_keeps_editing() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.begin_address(&p);
        assert!(ui.submit_address("javascript:alert(1)", false).is_empty());
        assert!(ui.address().editing());
    }

    #[test]
    fn losing_the_focus_ends_editing_only_after_it_held_it() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.begin_address(&p);
        assert!(!ui.address_focus(false));
        assert!(!ui.address_focus(true));
        assert!(ui.address_focus(false));
        assert!(!ui.address().editing());
    }

    #[test]
    fn arrows_wrap_over_the_rows() {
        let p = profile();
        let mut ui = Ui::new(&p);
        ui.begin_address(&p);
        ui.address_typed("docs", &p);
        let rows = ui.address().items().len();
        assert!(rows >= 2);
        ui.address_key(ListKey::Up);
        assert_eq!(ui.address().selected(), rows - 1);
        ui.address_key(ListKey::Down);
        assert_eq!(ui.address().selected(), 0);
    }
}
