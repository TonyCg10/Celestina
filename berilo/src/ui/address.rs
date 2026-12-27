//! The address bar: the site shown at rest, the typed text and its suggestions while editing, and the keys that drive them.

use std::time::Instant;

use berilo_core::{
    confusables::KnownSites,
    url_display::{self, Display, Kind},
    Bookmarks, History, HistoryEntry, Profile, SidebarMode,
};
use berilo_engine::{FetchError, FetchId};
use berilo_page::suggest::{self, Remote};
use celestina_app::{
    controls::{icon_button, Label},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Theme, Weight, LINE_HEIGHT};
use celestina_ui::{view, ListKey, View};

use super::{
    centred, glyph,
    suggestions::{self, Pick, Suggestion},
    text_style, Effect, Ui, ADDRESS_HEIGHT, ADDRESS_RADIUS,
};
use crate::copy;

/// The text field the bar edits in.
pub const FIELD: FieldId = FieldId(0xBE02);
/// The bar's inner measures: the lead glyph and a trailing button (D13). Its
/// side padding and gap are the theme's `spacing.md` and `spacing.sm`.
const LEAD: f32 = 18.0;
pub(super) const BUTTON: f32 = 28.0;
/// A character's width as a share of the type size, as `line` estimates it.
const CHAR_WIDTH: f32 = 0.56;

/// An upper bound of a glyph's advance in ems, for the site: it is never cut,
/// so the bar takes its second line early rather than late.
fn em(c: char) -> f32 {
    match c {
        'm' | 'w' | 'M' | 'W' => 0.92,
        'i' | 'j' | 'l' | '.' | '-' | ':' => 0.4,
        c if !c.is_ascii() => 1.0,
        c if c.is_ascii_uppercase() => 0.75,
        _ => 0.62,
    }
}
const CHIP_HEIGHT: f32 = 20.0;
const TWO_LINE_PAD: f32 = 6.0;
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
/// The camera or the microphone is on in the shown tab.
pub fn k_recording() -> Key {
    Key::named("address-recording")
}
pub fn k_suggestion(i: usize) -> Key {
    Key::indexed("suggestion", i as u64)
}

pub struct Address {
    pub(crate) editing: bool,
    /// Editing happens in the home page's field, not in the sidebar's bar.
    pub(crate) in_page: bool,
    /// The field held the focus since editing began; losing it ends editing.
    seen_focus: bool,
    /// The text the field was filled with; suggestions wait for a change.
    initial: String,
    selected: usize,
    items: Vec<Suggestion>,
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
            in_page: false,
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
        self.editing = false;
        self.in_page = false;
        self.seen_focus = false;
        self.items.clear();
        self.selected = 0;
        self.remote = Remote::default();
    }
}

/// What the person's settings let the card list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    pub tabs: bool,
    pub history: bool,
    pub bookmarks: bool,
    /// The search engine's own suggestions, asked while typing.
    pub engine: bool,
    /// Rows shown at most, the search row included.
    pub total: usize,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            tabs: true,
            history: true,
            bookmarks: true,
            engine: false,
            total: 8,
        }
    }
}

/// What bare words and keywords search with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    pub sources: Sources,
    pub keyword: String,
    pub name: String,
    pub template: String,
    /// The person's engines, keyword and template.
    pub own: Vec<(String, String)>,
}

impl Default for Search {
    fn default() -> Self {
        let engine = berilo_core::omnibox::DEFAULT_ENGINE;
        Self {
            sources: Sources::default(),
            keyword: engine.keyword.to_owned(),
            name: crate::copy::ENGINE_DUCKDUCKGO.to_owned(),
            template: engine.template.to_owned(),
            own: Vec::new(),
        }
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
        self.address.editing && !self.address.items.is_empty()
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
        let in_page = self.is_home(profile);
        vec![self.begin_editing(text, in_page)]
    }

    /// Editing begins with `text`, in the home page's field when `in_page`
    /// (also for a tab that is about to show it).
    pub(super) fn begin_editing(&mut self, text: String, in_page: bool) -> Effect {
        self.address.close();
        self.address.editing = true;
        self.address.in_page = in_page;
        self.address.initial.clone_from(&text);
        Effect::FocusAddress(text)
    }

    /// The field's text changed.
    pub fn address_typed(&mut self, text: &str, profile: &Profile) {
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
        self.address.close();
        vec![match picked {
            Pick::Switch(tab) => Effect::Show(Some(tab)),
            Pick::Navigate(url) if alt => Effect::OpenGlance(url),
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

/// The address a tab opens for text from outside the window (the command
/// line, another launch): a web URL or `about:blank` as given, a bare host
/// read as the bar reads it, and `file:` only when `file_ok` (Berilo's own
/// command line at start). `None`: nothing opens.
pub fn outside_url(text: &str, file_ok: bool) -> Option<String> {
    let text = text.trim();
    if berilo_core::tab::is_restorable_url(text) {
        return Some(text.to_owned());
    }
    let file = match url::Url::parse(text) {
        Ok(url) => (url.scheme() == "file").then_some(url),
        Err(_) if text.starts_with('/') => url::Url::from_file_path(text).ok(),
        Err(_) => None,
    };
    if let Some(file) = file {
        return file_ok.then(|| file.to_string());
    }
    match berilo_core::omnibox::interpret(text) {
        berilo_core::omnibox::Input::Load { url, .. } => Some(url.to_string()),
        _ => None,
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

fn site_width(shown: &Display, size: f32) -> f32 {
    let port_chars = shown.port.map_or(0, |p| p.to_string().len() + 1);
    let site_ems: f32 = shown.site.chars().map(em).sum();
    (site_ems + (port_chars + 1) as f32 * CHAR_WIDTH) * size
}

/// The width the resting bar leaves its text in a column `inner` px wide.
fn resting_room(ui: &Ui, inner: f32, theme: &Theme) -> f32 {
    let buttons = 2 + usize::from(ui.safety.share_active);
    // The recording mark is one more child before the buttons.
    let mark = ui.active.and_then(|tab| ui.recording_icon(tab));
    let mark_px = mark.map_or(0.0, |_| LEAD + theme.spacing.sm);
    (text_room(inner, buttons, theme) - mark_px).max(0.0)
}

fn second_line_height(theme: &Theme) -> f32 {
    (theme.type_scale.body * LINE_HEIGHT).round()
}

/// The height of a bar `inner` px wide whose site does not fit even with the
/// chips squeezed, so it takes a second line; `None` for one line.
fn two_lines(ui: &Ui, shown: &Display, inner: f32, theme: &Theme) -> Option<f32> {
    let excepted = ui.safety.cert_exception;
    let chips =
        usize::from(shown.not_secure() || excepted) + usize::from(shown.looks_like.is_some());
    let gap = theme.spacing.sm;
    let marks_px = chips as f32 * (CHIP_HEIGHT + gap);
    if resting_room(ui, inner, theme) - marks_px >= site_width(shown, theme.type_scale.body) {
        return None;
    }
    let mark = ui.active.and_then(|tab| ui.recording_icon(tab));
    // In the bar's order: lead, chips, fill, share, recording, key, shield.
    let widths = std::iter::once(LEAD)
        .chain(std::iter::repeat_n(CHIP_HEIGHT, chips))
        .chain([0.0])
        .chain(ui.safety.share_active.then_some(BUTTON))
        .chain(mark.map(|_| LEAD))
        .chain([BUTTON, BUTTON]);
    let (mut rows, mut used) = (1.0, -gap);
    for width in widths {
        used += gap + width;
        if used > inner - 2.0 * theme.spacing.md {
            (rows, used) = (rows + 1.0, width);
        }
    }
    Some(2.0 * TWO_LINE_PAD + rows * (BUTTON + gap) + second_line_height(theme))
}

/// The height of the sidebar's bar, which whatever hangs under it starts from.
pub(super) fn height(ui: &Ui, profile: &Profile, theme: &Theme) -> f32 {
    let resting = !(ui.address.editing && !ui.address.in_page) && ui.settings_page().is_none();
    shown_page(ui, profile)
        .filter(|_| resting)
        .and_then(|shown| two_lines(ui, &shown, ui.inner_width(theme), theme))
        .unwrap_or(ADDRESS_HEIGHT)
}

/// The resting content: lead glyph, the site in bold, chips.
fn resting(
    shown: &Display,
    excepted: bool,
    room_px: f32,
    line_px: f32,
    two_lines: bool,
    cx: &ViewCx<'_>,
) -> (Vec<View>, Option<View>) {
    let size = cx.theme.type_scale.body;
    let danger = shown.looks_like.is_some() || excepted;
    let lead = lead_of(&shown.kind, excepted);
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
    // The registrable domain is never cut (rule 1) and the subdomains give
    // way from the left. Room goes first to the domain: the chips' words
    // give way to their marks, and when the domain still does not fit beside
    // the buttons it takes a second line of the bar.
    let port_chars = shown.port.map_or(0, |p| p.to_string().len() + 1);
    let site_px = site_width(shown, size);
    let words_px: f32 = wanted.iter().map(|(_, t, _)| chip_px(t)).sum();
    let compact = !wanted.is_empty()
        && if two_lines {
            room_px < words_px
        } else {
            room_px - words_px < site_px
        };
    let text_px = if two_lines { line_px } else { room_px };
    let mut room_px = room_px;
    let mut chips = Vec::new();
    for (key, text, danger) in &wanted {
        if compact {
            room_px -= CHIP_HEIGHT + gap;
            chips.push(chip_mark(key, text, *danger, cx));
        } else {
            room_px -= chip_px(text);
            chips.push(chip(key, text, *danger, cx));
        }
    }
    let text_px = if two_lines { text_px } else { room_px };
    // The site and port are kept whole; the subdomains get what is left.
    let spare = (text_px - site_px).max(0.0) / (size * CHAR_WIDTH);
    let room = shown.site.chars().count() + port_chars + spare as usize;
    let mut out = vec![glyph(
        Key::named("address-lead"),
        lead,
        18.0,
        if danger { Role::Danger } else { Role::TextLo },
    )];
    let (prefix, site, port) = match &shown.kind {
        Kind::Web { .. } => shown.fitted(room),
        Kind::Other(name) => (String::new(), name.as_str(), String::new()),
        Kind::File => (String::new(), "file", String::new()),
        Kind::Blob { site } => (
            String::new(),
            site.as_deref().unwrap_or("blob"),
            String::new(),
        ),
        Kind::Blank | Kind::Srcdoc => (String::new(), "", String::new()),
    };
    let text = |key: &'static str, s: &str, weight| {
        view::text(Key::named(key), s, text_style(size, weight, Role::TextHi))
    };
    // The site is never elided (rule 1); what still does not fit is cut at
    // the field's edge, never drawn over the buttons.
    let mut label = centred(view::row(Key::named("address-text"))).clip();
    label.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    if !prefix.is_empty() {
        label = label.child(text("address-prefix", &prefix, Weight::Regular));
    }
    let mut site_text = text("address-site", site, Weight::Semibold);
    site_text.style.flex_shrink = 0.0;
    label = label.child(site_text);
    if !port.is_empty() {
        let mut port_text = text("address-port", &port, Weight::Regular);
        port_text.style.flex_shrink = 0.0;
        label = label.child(port_text);
    }
    if two_lines {
        out.extend(chips);
        return (out, Some(label.width(line_px)));
    }
    out.push(label);
    out.extend(chips);
    (out, None)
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
    (inner - fixed).max(0.0)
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

/// The glyph that leads the resting bar: the page's lock, its warning, or
/// the search glass when there is no page.
pub(super) fn lead_glyph(ui: &Ui, profile: &Profile) -> &'static str {
    shown_page(ui, profile).map_or("search", |d| lead_of(&d.kind, ui.safety.cert_exception))
}

/// The site of the active page, for a name; `None` without a page.
pub(super) fn site_name(ui: &Ui, profile: &Profile) -> Option<String> {
    let shown = shown_page(ui, profile)?;
    Some(match shown.kind {
        Kind::Web { .. } => format!(
            "{}{}",
            shown.site,
            shown.port.map(|p| format!(":{p}")).unwrap_or_default()
        ),
        Kind::Other(name) => name,
        Kind::File => "file".to_owned(),
        _ => return None,
    })
}

/// [`bar`] in a column `inner` px wide; `floating` keeps the trailing
/// buttons while the field is edited.
pub fn bar_in(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>, inner: f32, floating: bool) -> View {
    let room = resting_room(ui, inner, cx.theme);
    let mut plate = centred(view::row(k_address()))
        .height(ADDRESS_HEIGHT)
        .radius(ADDRESS_RADIUS)
        .padding_xy(cx.theme.spacing.md, 0.0)
        .gap(cx.theme.spacing.sm)
        .fill(Role::ControlFill);
    if ui.address.editing && !ui.address.in_page {
        let mut field = view::field(
            k_address_field(),
            FIELD,
            copy::SEARCH_PLACEHOLDER,
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
        )
        .grow();
        field.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let editing = plate
            .stroke(Role::FocusRing)
            .child(glyph(
                Key::named("address-lead"),
                "search",
                18.0,
                Role::TextLo,
            ))
            .child(field);
        // The card beside the rail is the only bar there is: it keeps its key
        // and shield (D11).
        return if floating {
            editing.children(trailing(ui, cx))
        } else {
            editing
        };
    }
    plate = plate.interactive().focusable();
    let mut second_line = None;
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
                let tall = two_lines(ui, &shown, inner, cx.theme);
                let (parts, second) = resting(
                    &shown,
                    ui.safety.cert_exception,
                    room,
                    inner - 2.0 * cx.theme.spacing.md,
                    tall.is_some(),
                    cx,
                );
                for part in parts {
                    plate = plate.child(part);
                }
                second_line = second.zip(tall);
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
        .children(trailing(ui, cx));
    if let Some((label, tall)) = second_line {
        // The bar grows to two lines: the buttons stay on the first.
        plate.style.flex_wrap = taffy::FlexWrap::Wrap;
        plate = plate
            .height(tall)
            .padding_xy(cx.theme.spacing.md, TWO_LINE_PAD)
            .child(label.height(second_line_height(cx.theme)));
    }
    plate
}

/// The bar's end: stop sharing while a page shares, the mark of a page that
/// records, the vault key and the shield.
fn trailing(ui: &Ui, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    if ui.safety.share_active {
        out.push(share_stop_button(cx));
    }
    if let Some(icon) = ui.active.and_then(|tab| ui.recording_icon(tab)) {
        out.push(glyph(k_recording(), icon, LEAD, Role::Accent));
    }
    out.push(super::vault::key_button(ui.safety.vault_lit, cx));
    out.push(shield_button(cx));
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

/// The blocker's shield.
pub(super) fn shield_button(cx: &ViewCx<'_>) -> View {
    icon_button(k_shield(), "shield", Label::new(copy::BLOCKER), true, cx).size(BUTTON, BUTTON)
}

/// Where the suggestions card hangs: under the bar, at the column's edge.
pub fn card_origin(ui: &Ui, theme: &Theme) -> (f32, f32) {
    if ui.mode() == SidebarMode::Rail {
        return super::rail::card_origin(ui, theme);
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
    fn outside_addresses_filtered_by_source() {
        for bad in [
            "data:text/html,x",
            "javascript:alert(1)",
            "chrome://settings",
            "fresas",
        ] {
            assert_eq!(outside_url(bad, true), None, "{bad}");
        }
        assert_eq!(
            outside_url("file:///home/a/x.html", false),
            None,
            "file: from another launch"
        );
        assert_eq!(outside_url("/home/a/x.html", false), None);
        assert_eq!(
            outside_url("file:///home/a/x.html", true).as_deref(),
            Some("file:///home/a/x.html")
        );
        assert_eq!(
            outside_url("/home/a/x.html", true).as_deref(),
            Some("file:///home/a/x.html")
        );
        assert_eq!(
            outside_url("b.example.org/x", false).as_deref(),
            Some("https://b.example.org/x")
        );
        assert_eq!(
            outside_url("https://a.example/", false).as_deref(),
            Some("https://a.example/")
        );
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

#[cfg(test)]
mod width_tests {
    /// Widths Geist Semibold 13 px really takes; the guess must not fall short.
    #[test]
    fn the_site_width_guess_is_never_short_for_wide_glyphs() {
        for (site, real) in [
            ("mmmmmmmmmmm.com", 154.0),
            ("wmwmwmwmwm.com", 138.0),
            ("wwwwwwwwwwwww.com", 169.0),
        ] {
            assert!(
                site.chars().map(super::em).sum::<f32>() * 13.0 >= real,
                "{site}"
            );
        }
    }
}
