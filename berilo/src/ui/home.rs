//! Berilo's home page: search field and most visited sites in place of a blank tab, the home button's action, and hiding a site.

use std::time::Instant;

use berilo_core::{home::Site, Profile};
use celestina_app::{
    controls::{button, check_capsule, icon_button, ButtonKind, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, ListKey, UiEvent, View};

use super::{
    address,
    window::{notice_card, page_inset, NOTICE_LIFT},
    Effect, Ui, PROFILE_LINE, UNDO_WINDOW,
};
use super::{centred, glyph, line, text_style};
use crate::copy;

// Token candidates: the approved preview's measures.
/// Gap above the search field, from the page's top edge.
const TOP: f32 = 168.0;
const FIELD_WIDTH: f32 = 560.0;
const FIELD_HEIGHT: f32 = 48.0;
const FIELD_RADIUS: f32 = 14.0;
const FIELD_PAD: f32 = 16.0;
/// The page keeps this much beside the field when it is narrower than the field.
const SIDE_MARGIN: f32 = 24.0;
/// Gap between the field and the sites, and from the caption to the grid.
const SECTION_GAP: f32 = 28.0;
const CAPTION_GAP: f32 = 12.0;
/// How far under the field the suggestions hang.
const CARD_GAP: f32 = 8.0;
const COLUMNS: usize = 4;
const TILE_WIDTH: f32 = 112.0;
const TILE_HEIGHT: f32 = 96.0;
const TILE_GAP: f32 = 12.0;
const TILE_RADIUS: f32 = 16.0;
const PLATE: f32 = 48.0;
const PLATE_RADIUS: f32 = 14.0;
const LETTER_SIZE: f32 = 20.0;
const NAME_ROOM: f32 = 100.0;
const REMOVE: f32 = 22.0;
const REMOVE_INSET: f32 = 4.0;
const SKELETON_BAR: (f32, f32) = (64.0, 10.0);
/// Skeleton fills are fainter than a plate: the preview's 4.5 % against 6.7 %.
const SKELETON_OPACITY: f32 = 0.67;
const EMPTY_WIDTH: f32 = 360.0;
const EMPTY_ICON: f32 = 32.0;
/// Sites shown (two rows of four).
pub const MAX_SITES: usize = 8;

pub fn k_search() -> Key {
    Key::named("home-search")
}
pub fn k_site(i: usize) -> Key {
    Key::indexed("home-site", i as u64)
}
pub fn k_hide(i: usize) -> Key {
    Key::indexed("home-hide", i as u64)
}
pub fn k_undo() -> Key {
    Key::named("home-undo")
}
pub fn k_notice() -> Key {
    Key::named("home-notice")
}
pub fn k_notice_close() -> Key {
    Key::named("home-notice-close")
}
pub fn k_sites_switch() -> Key {
    Key::named("settings-home-sites")
}
pub fn k_restore() -> Key {
    Key::named("settings-home-restore")
}

/// A tab with nothing loaded: home shows for it.
pub fn is_blank_url(url: &str) -> bool {
    url.is_empty() || url == "about:blank"
}

/// What the home page remembers beside the profile.
#[derive(Default)]
pub struct State {
    /// The history and bookmarks arrived: until then the sites are skeletons.
    pub(crate) loaded: bool,
    /// The site just hidden, for the notice and its undo.
    removed: Option<Removed>,
    /// Every visited host, ranked: kept until the visits change.
    ranked: Vec<Site>,
    /// The tab the home button sent home: its field takes the focus once it
    /// shows home.
    arriving: Option<berilo_core::TabId>,
}

struct Removed {
    host: String,
    at: Instant,
}

impl State {
    /// The removal notice and the focus hand-off belong to the profile left.
    pub(crate) fn forget_removed(&mut self) {
        self.removed = None;
        self.arriving = None;
    }
}

impl Ui {
    /// Whether home covers the page area: the front tab is blank and the settings are closed.
    pub fn is_home(&self, profile: &Profile) -> bool {
        self.settings.page.is_none()
            && self
                .active
                .and_then(|t| profile.tab(t))
                .is_some_and(|t| is_blank_url(&t.url))
    }

    /// Ranks the visits again: after the library arrives and after each visit.
    pub(super) fn rerank_home(&mut self) {
        let (history, visited) = self.address.visits();
        self.home.ranked = berilo_core::home::rank(history, visited);
    }

    /// The tiles of `profile`'s home.
    pub(crate) fn sites(&self, profile: &Profile) -> Vec<Site> {
        if profile.settings.hide_home_sites {
            return Vec::new();
        }
        let pinned: Vec<&str> = profile.pinned.iter().map(|t| t.url.as_str()).collect();
        let template = self.address.engine.template.replace("{}", "");
        let engine_host = url::Url::parse(&template)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_default();
        berilo_core::home::pick(
            &self.home.ranked,
            &pinned,
            &engine_host,
            &profile.settings.home_hidden,
            MAX_SITES,
        )
    }

    /// The home button and Alt+Home: home on a tab that shows a page, the
    /// field on a tab already there, a new tab with no tab at all.
    pub fn home_button(&mut self, profile: &mut Profile) -> Vec<Effect> {
        if self.is_home(profile) {
            return self.begin_address(profile);
        }
        if let Some(tab) = self.active.filter(|t| profile.tab(*t).is_some()) {
            self.home.arriving = Some(tab);
            return vec![Effect::Navigate("about:blank".to_owned())];
        }
        self.new_tab(profile)
    }

    /// After the engine's events: the tab the home button sent home shows it
    /// now, so its field takes the focus. Another tab in front drops the wait.
    pub fn home_arrived(&mut self, profile: &Profile) -> Vec<Effect> {
        let Some(tab) = self.home.arriving else {
            return Vec::new();
        };
        if self.active != Some(tab) {
            self.home.arriving = None;
            return Vec::new();
        }
        if !self.is_home(profile) {
            return Vec::new();
        }
        self.home.arriving = None;
        self.begin_address(profile)
    }

    /// Clicks of the home page and of the settings row that restores it.
    pub(crate) fn home_click(&mut self, key: Key, profile: &mut Profile) -> Option<Vec<Effect>> {
        if key == super::k_home() {
            return Some(self.home_button(profile));
        }
        if key == k_undo() {
            return Some(self.unhide(profile));
        }
        if key == k_notice() || key == k_notice_close() {
            self.home.removed = None;
            self.notice_held = false;
            return Some(Vec::new());
        }
        if key == k_sites_switch() {
            let off = &mut profile.settings.hide_home_sites;
            *off = !*off;
            return Some(Vec::new());
        }
        if key == k_restore() {
            profile.settings.home_hidden.clear();
            return Some(Vec::new());
        }
        if key == k_search() {
            return Some(self.begin_address(profile));
        }
        let at = |make: fn(usize) -> Key| (0..MAX_SITES).find(|i| key == make(*i));
        if let Some(i) = at(k_site) {
            return Some(
                self.sites(profile)
                    .get(i)
                    .map_or_else(Vec::new, |s| vec![Effect::Navigate(s.url.clone())]),
            );
        }
        at(k_hide).map(|i| {
            self.hide(i, profile);
            Vec::new()
        })
    }

    /// A middle click on a tile opens its site in a new tab.
    pub(crate) fn home_middle(&mut self, key: Key, profile: &mut Profile) -> Option<Vec<Effect>> {
        let i = (0..MAX_SITES).find(|i| key == k_site(*i))?;
        let url = self.sites(profile).get(i)?.url.clone();
        Some(self.open_url_tab(profile, &url))
    }

    /// Delete on a focused tile hides it; the arrows move over the grid.
    pub(crate) fn home_key(
        &mut self,
        key: Key,
        list_key: ListKey,
        profile: &mut Profile,
    ) -> Option<Vec<Effect>> {
        let i = (0..MAX_SITES).find(|i| key == k_site(*i))?;
        let n = self.sites(profile).len();
        let target = match list_key {
            ListKey::Delete => {
                self.hide(i, profile);
                let left = n.saturating_sub(1);
                return Some(if left == 0 {
                    vec![Effect::FocusKey(k_search())]
                } else {
                    vec![Effect::FocusKey(k_site(i.min(left - 1)))]
                });
            }
            ListKey::Left => i.checked_sub(1).map(k_site),
            ListKey::Right => (i + 1 < n).then(|| k_site(i + 1)),
            ListKey::Up => i.checked_sub(COLUMNS).map(k_site).or(Some(k_search())),
            ListKey::Down => (i + COLUMNS < n).then(|| k_site(i + COLUMNS)),
            _ => return None,
        };
        Some(target.map(Effect::FocusKey).into_iter().collect())
    }

    /// Routes the keys the home page's tiles use; `None` when the event is not theirs.
    pub(crate) fn home_event(
        &mut self,
        ev: &UiEvent,
        profile: &mut Profile,
    ) -> Option<Vec<Effect>> {
        if !self.is_home(profile) {
            return None;
        }
        match ev {
            UiEvent::Key(key, list_key, _) => self.home_key(*key, *list_key, profile),
            _ => None,
        }
    }

    fn hide(&mut self, i: usize, profile: &mut Profile) {
        let Some(site) = self.sites(profile).get(i).cloned() else {
            return;
        };
        let hidden = &mut profile.settings.home_hidden;
        if !hidden.contains(&site.host) {
            hidden.push(site.host.clone());
        }
        self.home.removed = Some(Removed {
            host: site.host,
            at: Instant::now(),
        });
    }

    pub(super) fn home_notice_shown(&self) -> bool {
        self.home.removed.is_some()
    }

    pub(super) fn home_notice_restart(&mut self, now: Instant) {
        if let Some(removed) = &mut self.home.removed {
            removed.at = now;
        }
    }

    fn unhide(&mut self, profile: &mut Profile) -> Vec<Effect> {
        self.notice_held = false;
        if let Some(removed) = self.home.removed.take() {
            profile.settings.home_hidden.retain(|h| *h != removed.host);
        }
        Vec::new()
    }

    /// Drops the removal notice once its time is up; true when the view changed.
    pub(crate) fn home_tick(&mut self, now: Instant) -> bool {
        if self
            .home
            .removed
            .as_ref()
            .is_some_and(|r| now.saturating_duration_since(r.at) >= UNDO_WINDOW)
        {
            self.home.removed = None;
            return true;
        }
        false
    }

    /// The key whose focus keeps the address in edit: the home field's plate or the sidebar's bar.
    pub fn address_focus_key(&self) -> Key {
        if self.address.in_page {
            k_search()
        } else {
            address::k_address()
        }
    }
}

/// The field's left edge and width in a window `window_w` wide.
fn field_box(ui: &Ui, window_w: f32) -> (f32, f32) {
    let inset = page_inset(ui);
    let left = ui.sidebar_width() + inset + PROFILE_LINE;
    let inner = (window_w - left - inset).max(0.0);
    let width = FIELD_WIDTH.min((inner - 2.0 * SIDE_MARGIN).max(0.0));
    (left + (inner - width) / 2.0, width)
}

/// Where the suggestions card hangs under the home field, and its width.
pub fn card_at(ui: &Ui, window_w: f32) -> ((f32, f32), f32) {
    let (x, width) = field_box(ui, window_w);
    ((x, page_inset(ui) + TOP + FIELD_HEIGHT + CARD_GAP), width)
}

fn search(ui: &Ui, width: f32, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.body;
    let placeholder =
        copy::home_search_placeholder(super::settings::engine_label(ui.address.engine.keyword));
    let mut plate = centred(view::row(k_search()))
        .size(width, FIELD_HEIGHT)
        .radius(FIELD_RADIUS)
        .padding_xy(FIELD_PAD, 0.0)
        .gap(10.0)
        .child(glyph(
            Key::named("home-search-lead"),
            "search",
            18.0,
            Role::TextLo,
        ));
    if ui.address.editing && ui.address.in_page {
        let mut field = view::field(
            address::k_address_field(),
            address::FIELD,
            &placeholder,
            text_style(size, Weight::Regular, Role::TextHi),
        )
        .grow();
        field.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        return plate
            .fill(Role::ControlHover)
            .stroke(Role::FocusRing)
            .child(field);
    }
    let fill = if cx.lit(k_search()).hovered {
        Role::ControlHover
    } else {
        Role::ControlFill
    };
    plate = plate
        .fill(fill)
        .stroke(Role::DividerStrong)
        .interactive()
        .focusable();
    plate.child(line(
        Key::named("home-search-text"),
        &placeholder,
        width - 2.0 * FIELD_PAD - 28.0,
        size,
        Weight::Regular,
        Role::TextLo,
    ))
}

fn tile(i: usize, site: &Site, cx: &ViewCx<'_>) -> View {
    let (key, remove) = (k_site(i), k_hide(i));
    let (tile_lit, remove_lit) = (cx.lit(key), cx.lit(remove));
    let shown = tile_lit.hovered || tile_lit.focused || remove_lit.hovered || remove_lit.focused;
    let mut plate = centred(view::row(Key::indexed("home-plate", i as u64)))
        .size(PLATE, PLATE)
        .radius(PLATE_RADIUS)
        .fill(if shown {
            Role::ControlPressed
        } else {
            Role::ControlFill
        })
        .child(view::text(
            Key::indexed("home-letter", i as u64),
            &site.letter.to_string(),
            text_style(LETTER_SIZE, Weight::Semibold, Role::TextHi),
        ));
    plate.style.justify_content = taffy::JustifyContent::CENTER;
    let mut tile = centred(view::col(key))
        .size(TILE_WIDTH, TILE_HEIGHT)
        .radius(TILE_RADIUS)
        .gap(8.0)
        .interactive()
        .focusable()
        .label(site.host.clone())
        .child(plate)
        .child(line(
            Key::indexed("home-name", i as u64),
            &site.host,
            NAME_ROOM,
            cx.theme.type_scale.caption,
            Weight::Regular,
            if shown { Role::TextHi } else { Role::TextLo },
        ));
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    if shown {
        tile = tile.fill(Role::ControlFill).child(
            icon_button(remove, "x", Label::new(copy::HOME_REMOVE), true, cx)
                .size(REMOVE, REMOVE)
                .absolute(TILE_WIDTH - REMOVE_INSET - REMOVE, REMOVE_INSET),
        );
    }
    tile
}

fn skeleton(i: usize) -> View {
    let mut tile = centred(view::col(Key::indexed("home-skeleton", i as u64)))
        .size(TILE_WIDTH, TILE_HEIGHT)
        .gap(8.0);
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    tile.child(
        view::row(Key::indexed("home-skeleton-plate", i as u64))
            .size(PLATE, PLATE)
            .radius(PLATE_RADIUS)
            .fill(Role::ControlFill)
            .opacity(SKELETON_OPACITY),
    )
    .child(
        view::row(Key::indexed("home-skeleton-bar", i as u64))
            .size(SKELETON_BAR.0, SKELETON_BAR.1)
            .radius(SKELETON_BAR.1 / 2.0)
            .fill(Role::ControlFill)
            .opacity(SKELETON_OPACITY),
    )
}

fn grid(tiles: Vec<View>) -> View {
    let mut grid = view::col(Key::named("home-grid")).gap(TILE_GAP);
    let mut tiles = tiles.into_iter().peekable();
    let mut r = 0u64;
    while tiles.peek().is_some() {
        let mut row = view::row(Key::indexed("home-row", r)).gap(TILE_GAP);
        row = row.children(tiles.by_ref().take(COLUMNS));
        grid = grid.child(row);
        r += 1;
    }
    grid
}

fn empty(cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    centred(view::col(Key::named("home-empty")))
        .gap(6.0)
        .max_width(EMPTY_WIDTH)
        .child(glyph(
            Key::named("home-empty-icon"),
            "clock-arrow-up",
            EMPTY_ICON,
            Role::TextLo,
        ))
        .child(view::text(
            Key::named("home-empty-title"),
            copy::HOME_EMPTY_TITLE,
            text_style(scale.row_title, Weight::Regular, Role::TextLo),
        ))
        .child(
            view::text(
                Key::named("home-empty-hint"),
                copy::HOME_EMPTY_HINT,
                text_style(scale.row_secondary, Weight::Regular, Role::TextLo),
            )
            .max_width(EMPTY_WIDTH),
        )
}

/// The page in the plate while the front tab is blank, or `None` when it is not home.
pub fn page(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> Option<View> {
    if !ui.is_home(profile) {
        return None;
    }
    let (_, width) = field_box(ui, cx.size.0);
    let mut col = centred(view::col(Key::named("home-page")))
        .grow()
        .fill(Role::Canvas)
        .gap(SECTION_GAP)
        .child(view::row(Key::named("home-top")).height(TOP - SECTION_GAP))
        .child(search(ui, width, cx));
    if profile.settings.hide_home_sites {
        return Some(col);
    }
    if !ui.home.loaded {
        col = col.child(grid((0..MAX_SITES).map(skeleton).collect()));
        return Some(col);
    }
    let sites = ui.sites(profile);
    if sites.is_empty() {
        return Some(col.child(empty(cx)));
    }
    let caption = view::text(
        Key::named("home-caption"),
        copy::HOME_MOST_VISITED,
        text_style(cx.theme.type_scale.mini, Weight::Semibold, Role::TextLo),
    );
    let tiles = sites.iter().enumerate().map(|(i, s)| tile(i, s, cx));
    Some(
        col.child(
            centred(view::col(Key::named("home-sites")))
                .gap(CAPTION_GAP)
                .child(caption)
                .child(grid(tiles.collect())),
        ),
    )
}

/// The "removed from home" notice with its undo, at the lower right for 5 s.
pub fn notice(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    ui.home.removed.as_ref()?;
    // Over the sleep notice's place when both show.
    let lift = if ui.slept.is_some() { NOTICE_LIFT } else { 0.0 };
    Some(notice_card(
        k_notice(),
        k_notice_close(),
        "go-home",
        copy::HOME_REMOVED,
        Some(k_undo()),
        lift,
        cx,
    ))
}

/// The check that shows or hides the most visited sites.
pub fn sites_switch(profile: &Profile, cx: &ViewCx<'_>) -> View {
    check_capsule(
        k_sites_switch(),
        !profile.settings.hide_home_sites,
        true,
        cx,
    )
}

/// The settings row that brings back every hidden site.
pub fn restore_button(profile: &Profile, cx: &ViewCx<'_>) -> View {
    let s = &profile.settings;
    button(
        k_restore(),
        copy::HOME_RESTORE,
        ButtonKind::Normal,
        !s.hide_home_sites && !s.home_hidden.is_empty(),
        cx,
    )
}
