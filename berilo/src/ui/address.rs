//! The address bar: the site shown at rest, the typed text and its suggestions while editing, and the keys that drive them.

use berilo_core::{
    confusables::KnownSites,
    url_display::{self, Display, Kind},
    Bookmarks, History, HistoryEntry, Profile,
};
use celestina_app::{
    controls::{icon_button, Label},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, ListKey, View};

use super::{
    centred, glyph,
    suggestions::{self, Pick, Suggestion},
    text_style, Effect, Ui, ADDRESS_HEIGHT, ADDRESS_RADIUS, SIDEBAR_INNER,
};
use crate::copy;

/// The text field the bar edits in.
pub const FIELD: FieldId = FieldId(0xBE02);
/// Characters of the address the resting bar fits beside its icons; token candidate.
const FIT_CHARS: usize = 30;
const CHIP_HEIGHT: f32 = 20.0;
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
pub fn k_suggestion(i: usize) -> Key {
    Key::indexed("suggestion", i as u64)
}

pub struct Address {
    pub(crate) editing: bool,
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
    /// The engine bare words search with.
    pub(crate) engine: berilo_core::omnibox::Engine,
}

impl Address {
    pub fn new() -> Self {
        Self {
            editing: false,
            seen_focus: false,
            initial: String::new(),
            selected: 0,
            items: Vec::new(),
            history: History::default(),
            bookmarks: Bookmarks::default(),
            visited: Vec::new(),
            known: KnownSites::house(),
            engine: berilo_core::omnibox::DEFAULT_ENGINE,
        }
    }

    pub fn editing(&self) -> bool {
        self.editing
    }

    pub fn items(&self) -> &[Suggestion] {
        &self.items
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    fn close(&mut self) {
        self.editing = false;
        self.seen_focus = false;
        self.items.clear();
        self.selected = 0;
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
    }

    /// A page the person visited this run.
    pub fn note_visit(&mut self, entry: HistoryEntry) {
        let visited = &mut self.address.visited;
        visited.retain(|e| e.url != entry.url);
        visited.push(entry);
        if visited.len() > MAX_VISITED {
            visited.remove(0);
        }
    }

    pub fn address(&self) -> &Address {
        &self.address
    }

    /// The suggestions card shows while editing with something offered.
    pub fn suggestions_open(&self) -> bool {
        self.address.editing && !self.address.items.is_empty()
    }

    fn active_url<'a>(&self, profile: &'a Profile) -> Option<&'a str> {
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
        self.address.close();
        self.address.editing = true;
        self.address.initial.clone_from(&text);
        vec![Effect::FocusAddress(text)]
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
            address.engine,
        );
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
            Some(item) => item.pick(self.address.engine),
            None => Suggestion::Search {
                text: text.to_owned(),
                engine: "",
                load: false,
            }
            .pick(self.address.engine),
        };
        self.finish_pick(picked, alt)
    }

    /// A click on suggestion `i`.
    pub fn pick_suggestion(&mut self, i: usize) -> Vec<Effect> {
        let picked = self
            .address
            .items
            .get(i)
            .and_then(|s| s.pick(self.address.engine));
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
        .padding_xy(8.0, 0.0)
        .fill(fill)
        .child(view::text(
            Key::named("address-chip-text"),
            text,
            text_style(cx.theme.type_scale.caption, Weight::Regular, ink),
        ))
}

/// The resting content: lead glyph, the site in bold, chips.
fn resting(shown: &Display, excepted: bool, cx: &ViewCx<'_>) -> Vec<View> {
    let size = cx.theme.type_scale.body;
    let danger = shown.looks_like.is_some() || excepted;
    let lead = match &shown.kind {
        _ if excepted => "circle-alert",
        Kind::Web { secure: true } => "lock",
        Kind::Web { secure: false } => "circle-alert",
        _ => "globe",
    };
    let mut chips = Vec::new();
    let mut room = FIT_CHARS;
    if shown.not_secure() || excepted {
        chips.push(chip(
            "address-chip-insecure",
            copy::NOT_SECURE,
            excepted,
            cx,
        ));
        room = room.saturating_sub(copy::NOT_SECURE.chars().count() / 2);
    }
    if let Some(site) = &shown.looks_like {
        let text = copy::looks_like(site);
        room = room.saturating_sub(text.chars().count() / 2);
        chips.push(chip("address-chip-looks-like", &text, true, cx));
    }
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
    let mut label = centred(view::row(Key::named("address-text")));
    if !prefix.is_empty() {
        label = label.child(text("address-prefix", &prefix, Weight::Regular));
    }
    label = label.child(text("address-site", site, Weight::Semibold));
    if !port.is_empty() {
        label = label.child(text("address-port", &port, Weight::Regular));
    }
    out.push(label);
    out.extend(chips);
    out
}

/// The bar: at rest the site of the active tab (never the path), in
/// edit the field.
pub fn bar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut plate = centred(view::row(k_address()))
        .height(ADDRESS_HEIGHT)
        .radius(ADDRESS_RADIUS)
        .padding_xy(12.0, 0.0)
        .gap(8.0)
        .fill(Role::ControlFill);
    if ui.address.editing {
        let mut field = view::field(
            k_address_field(),
            FIELD,
            copy::SEARCH_PLACEHOLDER,
            text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
        )
        .grow();
        field.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        return plate
            .stroke(Role::FocusRing)
            .child(glyph(
                Key::named("address-lead"),
                "search",
                18.0,
                Role::TextLo,
            ))
            .child(field);
    }
    plate = plate.interactive().focusable();
    if let Some(sub) = ui.settings.page {
        plate = plate
            .child(glyph(
                Key::named("address-lead"),
                "settings",
                18.0,
                Role::TextLo,
            ))
            .child(super::line(
                Key::named("address-text"),
                &copy::settings_title(sub.title()),
                SIDEBAR_INNER - 120.0,
                cx.theme.type_scale.body,
                Weight::Semibold,
                Role::TextHi,
            ));
    } else {
        let shown = ui
            .active_url(profile)
            .and_then(|u| url::Url::parse(u).ok())
            .map(|u| url_display::display(&u, &ui.address.known))
            .filter(|d| !matches!(d.kind, Kind::Blank | Kind::Srcdoc));
        match shown {
            Some(shown) => {
                for part in resting(&shown, ui.safety.cert_exception, cx) {
                    plate = plate.child(part);
                }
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
                        SIDEBAR_INNER - 24.0,
                        cx.theme.type_scale.body,
                        Weight::Regular,
                        Role::TextFaint,
                    ));
            }
        }
    }
    plate
        .child(view::row(Key::named("address-fill")).grow())
        .children(ui.safety.share_active.then(|| {
            icon_button(
                k_share_stop(),
                "monitor",
                Label::new(copy::SHARE_STOP),
                true,
                cx,
            )
            .size(28.0, 28.0)
        }))
        .child(super::vault::key_button(ui.safety.vault_lit, cx))
        .child(
            icon_button(k_shield(), "shield", Label::new(copy::BLOCKER), true, cx).size(28.0, 28.0),
        )
}

/// Where the suggestions card hangs: under the bar, at the column's edge.
pub fn card_origin() -> (f32, f32) {
    let top =
        super::sidebar::SECTION_GAP + super::TOP_ROW + super::sidebar::SECTION_GAP + ADDRESS_HEIGHT;
    (super::sidebar::SIDE_PAD, top + 4.0)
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
