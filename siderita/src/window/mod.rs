//! Siderita's main window in today's layout: side panel, info panel, a
//! bar with the brand and the location's title, path and search pills, the content card with its
//! list or details, the bottom capsule and the tab strip (spec "Window",
//! `siderita-qt-main-window.md` §1–§10).
//!
//! [`Window`] holds the state and answers events; each tab's folder
//! ([`crate::folder`]) feeds its entries once a scan lands, and a move to a
//! folder is asked of the app ([`Outcome::go`]) instead of made here. The
//! pieces are in their own files; [`layout`] decides where each one sits.

pub mod bar;
pub mod capsule;
pub mod card;
pub mod info;
pub mod layout;
pub mod menu_target;
pub mod pills;
pub mod side;
pub mod tabs;
pub mod views;

pub use siderita_model::location::Location;
pub use siderita_parts::icon;

#[cfg(test)]
mod tests;

use std::{cell::Cell, collections::BTreeSet, path::PathBuf, time::Instant};

use celestina_app::topbar::{status_line, title_bar, top_bar};
use celestina_app::{
    controls::drop_capsule,
    list::{ListOutcome, Rows},
    Glide, Key, MenuItem, ScrollState, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_kit::size::corner_inset;
use celestina_app_kit::type_ahead::TypeAhead;
use celestina_media::grid::GridState;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::motion as motion_ms;
use celestina_tokens::Metrics;
use celestina_ui::{view, KeyMods, ListKey, Plate, PointerButton, PointerEvent, PointerPhase};
use siderita_parts::{
    selection::{autoscroll, Band, Placed},
    thumbnails::{has_art, media_kind, Pictures, Want},
};
use taffy::{AlignItems, JustifyContent, Position};

use crate::{
    folder::{self, TabId},
    navigation::Go,
    view_options::Arrangement,
};

use self::{
    bar::SearchPill,
    capsule::{MenuPick, Scale, SizeScales},
    card::SearchStatus,
    layout::{Layout, LayoutInput},
    side::{Section, SideData},
    tabs::Tab,
    views::{Entry, Sort, ViewMode},
};

/// The look of a round icon button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ghost,
    Tonal,
    Primary,
    Destructive,
    /// A checked toggle.
    Selected,
}

/// What an event asks of the host beyond the redraw.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub redraw: bool,
    /// The view and sort menu, to open under the capsule's view button.
    pub menu: Option<Vec<MenuItem>>,
    /// The entry opened by Enter or a double click: a file the app opens
    /// (a folder is a [`Outcome::go`]).
    pub open: Option<PathBuf>,
    /// A move of the active tab to a folder: the app scans it, and the
    /// window shows it once the scan lands.
    pub go: Option<Go>,
    /// A tab opened: the app opens it on the active tab's folder.
    pub opened_tab: Option<TabId>,
    /// The list takes the keyboard focus (a click on an entry or on the
    /// card's background), so arrows, Space, Enter and Supr reach it.
    pub focus_list: bool,
    /// A tab closed: its scans and its watch end.
    pub closed_tab: Option<TabId>,
    /// The person changed the view mode or the sort of the folder on screen.
    pub arranged: bool,
    /// The Trash header asked for something that writes.
    pub trash: Option<TrashAsk>,
    /// The stop button of a running search.
    pub stop_search: bool,
    /// A plain click on the only selected entry that no second click may
    /// follow in the double-click time: the app renames it when none does.
    pub slow_click: Option<PathBuf>,
}

/// What the Trash's header asks of the operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashAsk {
    /// The second press of «Vaciar»: purge everything listed.
    Empty,
    RestoreAll,
}

impl Outcome {
    fn redraw() -> Outcome {
        Outcome {
            redraw: true,
            ..Outcome::default()
        }
    }

    fn go(go: Go) -> Outcome {
        Outcome {
            go: Some(go),
            ..Outcome::default()
        }
    }

    fn arranged() -> Outcome {
        Outcome {
            redraw: true,
            arranged: true,
            ..Outcome::default()
        }
    }
}

/// What the in-place name field edits (`F2`, `Renombrar`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Renaming {
    Entry(PathBuf),
    /// A bookmark of the side panel, by its place in the list.
    Bookmark(usize),
    /// A volume of the side panel, by its place in the list (its device is
    /// looked up when the name is typed).
    Volume(usize),
}

/// The window's state.
#[derive(Debug, Default)]
pub struct Window {
    pub entries: Vec<Entry>,
    pub location: Location,
    /// Where Back from a search, recent or trash returns.
    pub before: Location,
    pub mode: ViewMode,
    pub sort: Sort,
    pub show_hidden: bool,
    pub selected: BTreeSet<PathBuf>,
    pub cut: BTreeSet<PathBuf>,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    pub search: SearchPill,
    pub search_status: SearchStatus,
    pub editing_path: bool,
    pub trash_confirming: bool,
    pub side: SideData,
    pub collapsed: BTreeSet<Section>,
    pub list: celestina_app::list::ListState,
    /// The icon view's cursor and scroll (the list's own when not shown).
    pub grid: GridState,
    type_ahead: TypeAhead,
    /// The rubber band being dragged on the card, if one is.
    pub band: Option<Band>,
    /// Where the pointer last was over the band's area (area px).
    band_at: (f32, f32),
    /// The pictures of the grid's tiles.
    pub pictures: Pictures,
    /// The entry a Shift-click ranges from: the last plain or Ctrl click.
    anchor: Option<PathBuf>,
    /// Shift and Ctrl as held now, fed from `AppCx::modifiers` on each event.
    pub held: KeyMods,
    /// The last click on an entry, for its double click.
    pub clicks: celestina_ui::ClickPair,
    /// When the event being handled happened (set by the app before
    /// [`Window::handle`]).
    pub now: Option<Instant>,
    pub side_scroll: celestina_app::ScrollState,
    pub scales: SizeScales,
    pub size_card_open: bool,
    /// Size of the folder's own files, once counted.
    pub direct_size: Option<u64>,
    /// The query the search field settled on, for the search run to take.
    pub search_query: Option<String>,
    /// The location on screen is listed by the app (the Trash, a search), not read from the tab's folder: a folder landing leaves it
    /// alone until the person goes somewhere.
    pub holds_listing: bool,
    /// Seconds east of UTC, for the dates shown.
    pub utc_offset: i64,
    /// The home folder, whose title reads `Inicio`.
    pub home: Option<PathBuf>,
    /// The running write operations, as the app's job register has them.
    pub jobs: Vec<info::JobRow>,
    /// The job pill grown into its card.
    pub open_pill: Option<pills::Pill>,
    /// The name being edited in place, if one is.
    pub renaming: Option<Renaming>,
    /// What a drag is over now.
    pub drop_over: Option<card::DropOver>,
    /// The capsule's words while a drag hovers.
    pub drop_note: Option<String>,
    /// The id the next tab gets.
    next_tab: TabId,
    /// The size of the last view built, for the keys' page length.
    size: Cell<(f32, f32)>,
    /// The theme's metrics as of the last view.
    metrics: Cell<Option<Metrics>>,
    /// The search pill's box waits for the contents to leave before it
    /// shrinks.
    search_hold: bar::SearchHold,
}

/// What the pieces are built with: the frame's context and the layout.
pub struct Frame<'a, 'b> {
    pub cx: &'a ViewCx<'b>,
    pub layout: &'a Layout,
}

impl<'a, 'b> Frame<'a, 'b> {
    pub fn new(cx: &'a ViewCx<'b>, layout: &'a Layout) -> Frame<'a, 'b> {
        Frame { cx, layout }
    }

    /// Children centred on both axes.
    pub fn centre(&self, mut node: View) -> View {
        node.style.align_items = AlignItems::CENTER;
        node.style.justify_content = JustifyContent::CENTER;
        node
    }

    /// Children centred across the node's main axis only.
    pub fn middle(&self, mut node: View) -> View {
        node.style.align_items = AlignItems::CENTER;
        node
    }

    /// A containing block for absolutely placed children.
    pub fn relative(&self, mut node: View) -> View {
        node.style.position = Position::Relative;
        node
    }

    /// A round icon button `size` px across.
    pub fn button(
        &self,
        key: Key,
        icon: &'static str,
        label: String,
        size: f32,
        tone: Tone,
        enabled: bool,
    ) -> View {
        let (fill, ink) = match tone {
            Tone::Ghost => (None, Role::TextHi),
            Tone::Tonal => (Some(Role::ControlFill), Role::TextHi),
            Tone::Primary => (Some(Role::Accent), Role::AccentInk),
            Tone::Destructive => (Some(Role::DangerFill), Role::DangerFillInk),
            Tone::Selected => (Some(Role::BadgeAccentFill), Role::Accent),
        };
        let mut node = self
            .centre(view::row(key))
            .size(size, size)
            .radius(size / 2.0)
            .plate(Plate::Row)
            .ring_outside(2.0)
            .label(label)
            .child(view::icon(Key::named("icon"), icon, 18.0).tint(ink));
        if let Some(fill) = fill {
            node = node.fill(fill);
        }
        if enabled {
            node.interactive().focusable()
        } else {
            node.hover_only().opacity(0.5)
        }
    }

    /// A ghost button, or a selected one while `on`.
    pub fn ghost_button(
        &self,
        key: Key,
        icon: &'static str,
        label: String,
        size: f32,
        on: bool,
    ) -> View {
        let tone = if on { Tone::Selected } else { Tone::Ghost };
        self.button(key, icon, label, size, tone, true)
    }

    pub fn text(&self, size: f32, weight: Weight, role: Role) -> TextStyle {
        TextStyle {
            size,
            weight,
            tabular: false,
            role,
        }
    }
}

pub fn root_key() -> Key {
    Key::named("siderita-root")
}

impl Window {
    /// The folders starred as favourites.
    pub fn favorite_paths(&self) -> BTreeSet<PathBuf> {
        self.side
            .favorites
            .iter()
            .filter_map(|row| match &row.target {
                Location::Folder(path) => Some(path.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn new() -> Window {
        Window {
            tabs: vec![Tab::new(0)],
            next_tab: 1,
            ..Window::default()
        }
    }

    /// The entries on screen, in order. A search's results keep their
    /// sections (here, then deeper, each by name); the Trash lists
    /// what it holds, hidden names too.
    pub fn listed(&self) -> Vec<&Entry> {
        if self.searching() {
            let mut found: Vec<&Entry> = self.entries.iter().collect();
            found.sort_by(|a, b| a.section.cmp(&b.section).then_with(|| views::by_name(a, b)));
            return found;
        }
        let show_hidden = self.show_hidden || self.holds_listing;
        views::order(&self.entries, self.sort, show_hidden)
            .into_iter()
            .map(|i| &self.entries[i])
            .collect()
    }

    fn selected_entries(&self) -> Vec<&Entry> {
        self.listed()
            .into_iter()
            .filter(|e| self.selected.contains(&e.path))
            .collect()
    }

    /// What the info panel says now.
    pub fn info(&self) -> info::Info {
        info::model(
            &self.location,
            self.listed().len(),
            &self.selected_entries(),
            self.direct_size,
            self.utc_offset,
        )
    }

    fn searching(&self) -> bool {
        matches!(self.location, Location::Search { .. })
    }

    pub fn context(&self) -> Option<card::Context> {
        card::context(
            &self.location,
            self.listed().len(),
            self.search_status,
            self.trash_confirming,
        )
    }

    fn layout_input(&self, size: (f32, f32)) -> LayoutInput {
        LayoutInput {
            size,
            metrics: self.metrics(),
            tabs: tabs::visible(self.tabs.len()),
            context: self.context().is_some(),
            details: self.mode == ViewMode::Details && !self.searching(),
            info_height: info::height(self.info().lines.len()),
            search_expanded: self.search.expanded,
            search_shown: None,
        }
    }

    fn metrics(&self) -> Metrics {
        self.metrics
            .get()
            .unwrap_or_else(|| Metrics::of(Default::default(), Default::default()))
    }

    /// Where every piece sits at `size`, the search pill at its rest width.
    pub fn layout(&self, size: (f32, f32)) -> Layout {
        Layout::new(self.layout_input(size))
    }

    /// The layout of a frame: the search pill at the width its glide shows.
    fn frame_layout(&self, cx: &ViewCx<'_>) -> Layout {
        let input = self.layout_input(cx.size);
        let rest = Layout::new(input);
        let target = layout::search_width(
            rest.bar.w,
            self.search_hold.open_width(self.search.expanded),
            rest.bar.h,
        );
        let shown = cx.glide(
            bar::search_pill_key(),
            0,
            target,
            Glide::standard(cx.theme.motion.normal_time()),
        );
        Layout::new(LayoutInput {
            search_shown: Some(shown),
            ..input
        })
    }

    /// The person typed `text` in the search field at `now`.
    pub fn search_edited(&mut self, text: String, now: Instant) {
        self.search.edit(text, now);
    }

    /// The bar's title: the location's name.
    pub fn title(&self) -> String {
        match &self.location {
            Location::Home => crate::copy::HEADING_HOME.to_owned(),
            Location::Recent => crate::copy::HEADING_RECENT.to_owned(),
            Location::Trash => crate::copy::HEADING_TRASH.to_owned(),
            Location::Search { .. } => crate::copy::HEADING_SEARCH.to_owned(),
            Location::Folder(path) if self.home.as_deref() == Some(path.as_path()) => {
                crate::copy::HEADING_HOME.to_owned()
            }
            Location::Folder(path) => crate::phones::visible_location_name(path, &self.side.phones),
        }
    }

    /// Goes to `location`; the selection clears.
    pub fn navigate(&mut self, location: Location) {
        if matches!(self.location, Location::Home | Location::Folder(_)) {
            self.before = self.location.clone();
        }
        self.holds_listing = matches!(
            location,
            Location::Trash | Location::Recent | Location::Search { .. }
        );
        self.location = location;
        self.selected.clear();
        self.list = celestina_app::list::ListState::new();
        self.grid = GridState::new();
        self.type_ahead = TypeAhead::default();
        self.band = None;
        self.trash_confirming = false;
        self.editing_path = false;
        let title = self.title();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.title = title;
        }
    }

    /// The fixed bar: the brand over the side panel (when it shows), then
    /// the location's title and its item count.
    fn top_bar(&self, cx: &ViewCx<'_>, layout: &Layout, count: usize) -> View {
        let status = status_line(cx.theme, "siderita", &crate::copy::items_count(count));
        let title = self.title();
        let bar = if layout.side.is_some() {
            top_bar(
                cx.theme,
                "siderita",
                crate::copy::APP_NAME,
                &title,
                Some(status),
                cx.size.0,
            )
        } else {
            let mut bar = title_bar(cx.theme, "siderita", &title, Some(status));
            // With no side panel the title starts in the window's corner.
            let clear = corner_inset(cx.theme.metrics.radius.window);
            bar.style.padding.left = taffy::LengthPercentage::length(clear);
            bar
        };
        bar.size(cx.size.0, cx.theme.metrics.title_band)
            .absolute(0.0, 0.0)
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        self.size.set(cx.size);
        self.metrics.set(Some(cx.theme.metrics));
        let layout = self.frame_layout(cx);
        let frame = Frame::new(cx, &layout);
        let listed = self.listed();
        let info = self.info();
        let mut root = frame
            .relative(view::col(root_key()))
            .size(cx.size.0, cx.size.1);
        if let (Some(side_rect), Some(info_rect)) = (layout.side, layout.info) {
            let panel = side::panel(
                &frame,
                &self.side,
                &self.collapsed,
                &self.location,
                &self.side_scroll,
                side_rect,
                match self.renaming {
                    Some(Renaming::Bookmark(i)) => Some((Section::Bookmarks, i)),
                    Some(Renaming::Volume(i)) => Some((Section::Devices, i)),
                    _ => None,
                },
            );
            root = root
                .child(if self.drop_over == Some(card::DropOver::Side) {
                    card::rim(panel)
                } else {
                    panel
                })
                .child(info::panel(&frame, &info, info_rect));
        }
        let backdrop = card::card(&frame, layout.card);
        root = root.child(if self.drop_over == Some(card::DropOver::Card) {
            card::rim(backdrop)
        } else {
            backdrop
        });
        root = root.child(self.top_bar(cx, &layout, listed.len()));
        if listed.is_empty() {
            root = root
                .child(self.list_swap(&frame, views::empty(&frame, layout.list, self.searching())));
        } else {
            let renaming = match &self.renaming {
                Some(Renaming::Entry(path)) => Some(path.as_path()),
                _ => None,
            };
            let starred = self.favorite_paths();
            let marks = views::RowMarks {
                selected: &self.selected,
                cut: &self.cut,
                dim: &BTreeSet::new(),
                renaming,
                drop: match &self.drop_over {
                    Some(card::DropOver::Folder(path)) => Some(path.as_path()),
                    _ => None,
                },
                starred: &starred,
            };
            let body = if self.grid_shown() {
                views::grid_body(
                    &frame,
                    &listed,
                    marks,
                    &self.grid,
                    &self.pictures,
                    layout.list,
                )
            } else {
                views::body(
                    &frame,
                    &listed,
                    marks,
                    self.mode,
                    &self.list,
                    &self.pictures,
                    layout.list,
                    self.utc_offset,
                )
            };
            root = root.child(self.list_swap(&frame, body));
            if let Some(band) = self.band.as_ref().filter(|b| b.live()) {
                root = root.child(views::band_overlay(
                    band.rect(),
                    self.scroll().offset(),
                    layout.list,
                ));
            }
        }
        if let Some(rect) = layout.details {
            root = root.child(views::details_header(&frame, self.sort, rect));
        }
        if let Some(rect) = layout.tabs {
            root = root.child(tabs::strip(&frame, &self.tabs, self.active_tab, rect));
        }
        if let (Some(rect), Some(context)) = (layout.context, self.context()) {
            root = root.child(card::header(&frame, &context, rect));
        }
        let crumbs = bar::crumbs(&self.location);
        let path_hint = self.path_text();
        let [path_pill, search_pill] = bar::pills(
            &frame,
            &bar::BarInput {
                crumbs: &crumbs,
                editing: self.editing_path,
                path_hint: &path_hint,
                search: &self.search,
                search_active: self.searching(),
            },
            layout.path_pill,
            layout.search_pill,
        );
        root = root
            .child(path_pill)
            .child(search_pill)
            .child(capsule::capsule(
                &frame,
                self.mode,
                self.show_hidden,
                layout.capsule,
            ));
        if let (Some(_), Some(note)) = (&self.drop_over, &self.drop_note) {
            root = root.child(drop_capsule("siderita", note, layout.card, frame.cx.theme));
        }
        if self.size_card_open {
            root = root.child(capsule::size_card(&frame, &self.scales, layout.capsule));
        }
        for pill in pills::view(&frame, &self.jobs, self.open_pill, layout.card) {
            root = root.child(pill);
        }
        root
    }

    /// The list's container, keyed by the folder and the view mode: a new
    /// folder swaps the whole list by fading, while the rows inside keep
    /// appearing at once.
    fn list_swap(&self, frame: &Frame<'_, '_>, body: View) -> View {
        let place = match &self.location {
            Location::Folder(path) => format!("folder:{}", path.display()),
            other => format!("{:?}", std::mem::discriminant(other)),
        };
        let key = Key::named(&format!("siderita-list-swap-{place}-{}", self.grid_shown()));
        frame
            .relative(view::col(key))
            .size(frame.cx.size.0, frame.cx.size.1)
            .absolute(0.0, 0.0)
            .child(body)
    }

    /// Advances the glides; asks for another frame while one moves.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll_mut().follow(views::list_key(), cx);
        if self.band_scrolled() {
            cx.redraw();
        }
        self.side_scroll.follow(side::scroll_key(), cx);
        if let Some(query) = self.search.take_due(cx.now()) {
            self.search_query = Some(query);
        }
        if self.search.pending() {
            cx.redraw();
        }
        let leave = cx.ladder().ms(motion_ms::SWAP_OUT_MS);
        if self.search_hold.step(self.search.expanded, cx.now(), leave) {
            cx.redraw();
        }
    }

    /// Answers one event of the tree. Anything this chunk does not own
    /// (rubber band, drag, rename) is left unhandled; menus open through `Siderita::context`.
    pub fn handle(&mut self, ev: &UiEvent) -> Outcome {
        match ev {
            UiEvent::Scroll(key, _, dy) if side::owns(&self.side, *key) => Outcome {
                redraw: self.side_scroll.wheel(*dy),
                ..Outcome::default()
            },
            UiEvent::Scroll(_, _, dy) => {
                let scrolled = self.scroll_mut().wheel(*dy);
                Outcome {
                    redraw: scrolled,
                    ..Outcome::default()
                }
            }
            UiEvent::Pointer(key, p) if *key == views::background_key() => self.band_pointer(p),
            UiEvent::Key(key, list_key, mods) if *key == views::list_key() => {
                self.list_key(*list_key, *mods)
            }
            UiEvent::Activate(key) if *key == views::list_key() => self.open_cursor(),
            UiEvent::SliderChanged(key, level) => {
                match Scale::ALL.into_iter().find(|s| s.key() == *key) {
                    Some(scale) => Outcome {
                        redraw: self.scales.set_level(scale, *level),
                        ..Outcome::default()
                    },
                    None => Outcome::default(),
                }
            }
            UiEvent::Escape => self.escape(),
            UiEvent::Click(key) => self.click(*key),
            _ => Outcome::default(),
        }
    }

    fn escape(&mut self) -> Outcome {
        if self.renaming.is_some() {
            self.renaming = None;
        } else if self.size_card_open {
            self.size_card_open = false;
        } else if self.open_pill.is_some() {
            self.open_pill = None;
        } else if self.editing_path {
            self.editing_path = false;
        } else if self.search.expanded {
            self.search.escape();
        } else if self.trash_confirming {
            self.trash_confirming = false;
        } else {
            return Outcome::default();
        }
        Outcome::redraw()
    }

    fn list_key(&mut self, key: ListKey, mods: celestina_ui::KeyMods) -> Outcome {
        if let ListKey::Char(c) = key {
            return self.type_to(c);
        }
        let layout = self.layout(self.size.get());
        let area = layout.list;
        // The capsule floats over the list's last footer px: a row the keys
        // move to is shown above it.
        let seen = (area.h - layout::footer(layout.capsule.h)).max(0.0);
        let moved = if self.grid_shown() {
            let layout = views::GRID;
            let count = self.listed().len();
            self.grid
                .key(key, layout.columns(area.w), count, seen, &layout, area.w)
        } else {
            let tops =
                views::item_tops(&views::list_items(&self.listed()), self.metrics().large_row);
            self.list.key(key, mods, Rows::Varied(&tops), seen)
        };
        if moved == ListOutcome::Unused {
            return Outcome::default();
        }
        let cursor = self.cursor_entry().map(|e| e.path.clone());
        self.selected = cursor.into_iter().collect();
        Outcome::redraw()
    }

    /// Type-ahead: selects the entry the characters typed name and shows it.
    fn type_to(&mut self, c: char) -> Outcome {
        let at = self
            .cursor_entry()
            .filter(|e| self.selected.contains(&e.path));
        let at = at.map(|e| e.path.clone());
        let listed = self.listed();
        let names: Vec<_> = listed.iter().map(|e| e.name()).collect();
        let at = listed.iter().position(|e| Some(&e.path) == at.as_ref());
        let paths: Vec<_> = listed.into_iter().map(|e| e.path.clone()).collect();
        let Some(to) = self.type_ahead.typed(c, Instant::now(), at, &names) else {
            return Outcome::default();
        };
        self.select_only(&paths[to]);
        let layout = self.layout(self.size.get());
        let seen = (layout.list.h - layout::footer(layout.capsule.h)).max(0.0);
        if self.grid_shown() {
            let (grid, width) = (views::GRID, layout.list.w);
            self.grid
                .reveal_cursor(grid.columns(width), paths.len(), seen, &grid, width);
        } else {
            let items = views::list_items(&self.listed());
            let tops = views::item_tops(&items, self.metrics().large_row);
            self.list.reveal_cursor(Rows::Varied(&tops), seen);
        }
        Outcome::redraw()
    }

    /// Whether the icon view is what the card shows: the grid mode, outside
    /// a search (whose results are sectioned lists).
    pub fn grid_shown(&self) -> bool {
        self.mode == ViewMode::Grid && !self.searching()
    }

    fn scroll(&self) -> &ScrollState {
        if self.grid_shown() {
            self.grid.scroll()
        } else {
            self.list.scroll()
        }
    }

    fn scroll_mut(&mut self) -> &mut ScrollState {
        if self.grid_shown() {
            self.grid.scroll_mut()
        } else {
            self.list.scroll_mut()
        }
    }

    /// Where every entry sits in the card's scrolled content.
    fn places(&self) -> Vec<Placed> {
        let width = self.layout(self.size.get()).list.w;
        let listed = self.listed();
        if self.grid_shown() {
            views::grid_places(&listed, width)
        } else {
            views::row_places(&listed, width, self.metrics().large_row)
        }
    }

    /// A pointer event of the card's background: a left press starts a band
    /// (Ctrl keeps the selection), a drag past the threshold grows it, the
    /// release ends it; a press that never became a band clears the
    /// selection unless Ctrl was held.
    fn band_pointer(&mut self, p: &PointerEvent) -> Outcome {
        if p.button != Some(PointerButton::Left) {
            return Outcome::default();
        }
        let content = |at: (f32, f32), offset: f32| (at.0, at.1 + offset);
        match p.phase {
            PointerPhase::Press => {
                let offset = self.scroll().offset();
                self.band_at = p.pos;
                self.band = Some(Band::press(
                    content(p.pos, offset),
                    p.mods.ctrl,
                    self.selected.clone(),
                ));
                // The keys follow the press to the list, wherever they were
                // (a side row, the path bar), so Supr and F2 act on what the
                // band selects. A name being edited keeps them.
                Outcome {
                    focus_list: self.renaming.is_none(),
                    ..Outcome::default()
                }
            }
            PointerPhase::Drag => {
                self.band_at = p.pos;
                self.band_follow();
                Outcome::redraw()
            }
            PointerPhase::Release => {
                let Some(band) = self.band.take() else {
                    return Outcome::default();
                };
                if !band.live() && !band.additive {
                    self.selected.clear();
                }
                Outcome::redraw()
            }
            PointerPhase::Cancel => {
                if let Some(band) = self.band.take() {
                    self.selected = band.base().clone();
                }
                Outcome::redraw()
            }
            _ => Outcome::default(),
        }
    }

    /// Moves the band's free corner to the pointer and selects what it
    /// crosses.
    fn band_follow(&mut self) {
        let offset = self.scroll().offset();
        let at = (self.band_at.0, self.band_at.1 + offset);
        let places = self.places();
        let Some(band) = self.band.as_mut() else {
            return;
        };
        band.drag(at);
        if band.live() {
            self.selected = band.selection(&places);
        }
    }

    /// One tick of the band's autoscroll: the pointer in a strip at the top
    /// or the bottom of the card scrolls it. True while it does.
    fn band_scrolled(&mut self) -> bool {
        if !self.band.as_ref().is_some_and(Band::live) {
            return false;
        }
        let height = self.layout(self.size.get()).list.h;
        let step = autoscroll(self.band_at.1, 0.0, height);
        if step == 0.0 {
            return false;
        }
        self.scroll_mut().wheel(step);
        self.band_follow();
        true
    }

    /// The pictures the visible cells and rows want, for the app to ask of
    /// the loader: in the grid, media and files with a picture of their own;
    /// in a list, the latter only.
    pub fn wants(&self) -> Vec<Want> {
        let area = self.layout(self.size.get()).list;
        let listed = self.listed();
        let grid = self.grid_shown();
        let offset = if grid {
            self.grid.scroll().offset()
        } else {
            self.list.scroll().offset()
        };
        let seen = views::cells_in_view(&listed, grid, area, offset, self.metrics().large_row);
        seen.into_iter()
            .map(|at| listed[at])
            .filter(|e| !e.is_folder())
            .filter(|e| has_art(&e.path) || (grid && media_kind(&e.path).is_some()))
            .map(|e| Want {
                key: views::picture_key(&e.path),
                path: e.path.clone(),
                target: (views::THUMB_SIDE, views::THUMB_SIDE),
            })
            .collect()
    }

    /// The path of the entry the list's cursor stands on.
    pub fn cursor_path(&self) -> Option<PathBuf> {
        self.cursor_entry().map(|e| e.path.clone())
    }

    /// A press landed outside the open card or path field `key`, on the
    /// nodes `under`: it closes, unless the press is on the zoom button,
    /// whose own click closes the card it opened.
    pub fn pressed_outside(&mut self, key: Key, under: &[Key]) {
        if key == capsule::card_key() && !under.contains(&capsule::zoom_key()) {
            self.size_card_open = false;
        } else if self.open_pill.is_some_and(|p| pills::key(p) == key) {
            self.open_pill = None;
        } else if key == bar::path_pill_key() {
            self.editing_path = false;
        }
    }

    /// Keeps the cursors on an entry once the listing shrank: one past the
    /// end would ring the footer under the last row.
    fn clamp_cursors(&mut self) {
        let listed = self.listed();
        let (count, items) = (listed.len(), views::list_items(&listed).len());
        let last = |n: usize| n.checked_sub(1);
        if let Some(at) = self.grid.cursor() {
            self.grid.set_cursor(last(count).map(|l| at.min(l)));
        }
        if let Some(at) = self.list.cursor() {
            self.list.set_cursor(last(items).map(|l| at.min(l)));
        }
    }

    /// The entry the list's cursor stands on; a section header's cursor
    /// belongs to the first entry under it.
    fn cursor_entry(&self) -> Option<&Entry> {
        let listed = self.listed();
        if self.grid_shown() {
            return listed.get(self.grid.cursor()?).copied();
        }
        let items = views::list_items(&listed);
        let at = self.list.cursor()?;
        let index = items.get(at..)?.iter().find_map(|item| *item)?;
        listed.get(index).copied()
    }

    fn open_cursor(&mut self) -> Outcome {
        let Some(entry) = self.cursor_entry().cloned() else {
            return Outcome::default();
        };
        self.open_entry(&entry)
    }

    fn open_entry(&mut self, entry: &Entry) -> Outcome {
        if entry.is_folder() {
            Outcome::go(Go::To(entry.path.clone()))
        } else {
            Outcome {
                open: Some(entry.path.clone()),
                ..Outcome::default()
            }
        }
    }

    /// Selects only the entry at `path` and puts the cursor on it.
    pub fn select_only(&mut self, path: &std::path::Path) -> bool {
        let listed = self.listed();
        let Some(index) = listed.iter().position(|e| e.path == path) else {
            return false;
        };
        let item = views::list_items(&listed)
            .iter()
            .position(|item| *item == Some(index));
        self.selected = BTreeSet::from([path.to_path_buf()]);
        self.list.set_cursor(item);
        self.grid.set_cursor(Some(index));
        self.anchor = Some(path.to_path_buf());
        true
    }

    /// A click on the entry at `path` with `mods` held: plain selects it
    /// alone, Ctrl toggles it, Shift selects from the anchor to it (with
    /// Ctrl, added to what is selected). Plain and Ctrl set the anchor.
    pub fn click_entry(&mut self, path: &std::path::Path, mods: KeyMods) {
        let listed = self.listed();
        let order: Vec<PathBuf> = listed.iter().map(|e| e.path.clone()).collect();
        drop(listed);
        let Some(to) = order.iter().position(|p| p == path) else {
            return;
        };
        let from = self
            .anchor
            .as_ref()
            .and_then(|a| order.iter().position(|p| p == a));
        match (mods.shift, from) {
            (true, Some(from)) => {
                let range = order[from.min(to)..=from.max(to)].iter().cloned();
                if mods.ctrl {
                    self.selected.extend(range);
                } else {
                    self.selected = range.collect();
                }
                let item = views::list_items(&self.listed())
                    .iter()
                    .position(|item| *item == Some(to));
                self.list.set_cursor(item);
                self.grid.set_cursor(Some(to));
            }
            (false, _) if mods.ctrl => {
                if !self.selected.remove(path) {
                    self.selected.insert(path.to_path_buf());
                }
                let anchor = Some(path.to_path_buf());
                self.select_cursor(path);
                self.anchor = anchor;
            }
            _ => {
                self.select_only(path);
            }
        }
    }

    /// Puts the cursor on `path` without touching the selection.
    fn select_cursor(&mut self, path: &std::path::Path) {
        let kept = std::mem::take(&mut self.selected);
        self.select_only(path);
        self.selected = kept;
    }

    fn click(&mut self, key: Key) -> Outcome {
        if let Some(field) = views::header_field(key) {
            self.sort.click(field);
            return Outcome::arranged();
        }
        if key == capsule::hidden_key() {
            self.show_hidden = !self.show_hidden;
            return Outcome::redraw();
        }
        if key == capsule::view_key() {
            return Outcome {
                menu: Some(capsule::view_menu(self.mode, self.sort)),
                ..Outcome::default()
            };
        }
        if let Some(pill) = pills::find(key, &self.jobs) {
            self.open_pill = (self.open_pill != Some(pill)).then_some(pill);
            return Outcome::redraw();
        }
        if key == capsule::zoom_key() {
            self.size_card_open = !self.size_card_open;
            return Outcome::redraw();
        }
        if let Some(section) = Section::ALL
            .into_iter()
            .find(|s| s.collapsible() && side::section_key(*s) == key)
        {
            if !self.collapsed.remove(&section) {
                self.collapsed.insert(section);
            }
            return Outcome::redraw();
        }
        if let Some(target) = side::target_of(&self.side, key) {
            return self.go_to(target);
        }
        if let Some(outcome) = self.click_chrome(key) {
            return outcome;
        }
        let hit = self
            .listed()
            .into_iter()
            .find(|e| views::entry_key(&e.path) == key)
            .map(|e| e.path.clone());
        match hit {
            Some(path) => {
                let double = self.now.is_some_and(|now| {
                    self.clicks.click(key, now) && self.held == KeyMods::default()
                });
                let was_alone = self.selected.len() == 1 && self.selected.contains(&path);
                let plain = self.held == KeyMods::default() && self.renaming.is_none();
                let mut outcome = if double {
                    self.listed()
                        .into_iter()
                        .find(|e| e.path == path)
                        .cloned()
                        .map(|entry| self.open_entry(&entry))
                        .unwrap_or_default()
                } else {
                    self.click_entry(&path, self.held);
                    Outcome::default()
                };
                outcome.redraw = true;
                outcome.focus_list = true;
                if was_alone && plain && !double && self.location != Location::Trash {
                    outcome.slow_click = Some(path);
                }
                outcome
            }
            None if key == card::card_key() => {
                self.selected.clear();
                Outcome {
                    redraw: true,
                    focus_list: true,
                    ..Outcome::default()
                }
            }
            None => Outcome::default(),
        }
    }

    /// The pills, tabs and context header.
    fn click_chrome(&mut self, key: Key) -> Option<Outcome> {
        if key == bar::path_pill_key() {
            self.editing_path = true;
            return Some(Outcome::redraw());
        }
        let crumbs = bar::crumbs(&self.location);
        if let Some(i) = (0..crumbs.len()).find(|i| bar::crumb_key(*i) == key) {
            if i + 1 == crumbs.len() {
                self.editing_path = true;
            } else if let Location::Folder(path) = &self.location {
                // Crumb 0 is the root; crumb i is the path's first i + 1 parts.
                let target: PathBuf = path.components().take(i + 1).collect();
                return Some(Outcome::go(Go::To(target)));
            }
            return Some(Outcome::redraw());
        }
        if key == bar::search_button_key() {
            self.search.expanded = !(self.search.expanded && self.search.text.is_empty());
            return Some(Outcome::redraw());
        }
        if key == bar::search_clear_key() {
            self.search.escape();
            return Some(Outcome::redraw());
        }
        if let Some(i) = (0..self.tabs.len()).find(|i| tabs::tab_key(*i) == key) {
            if i != self.active_tab {
                self.active_tab = i;
                self.show_active();
            }
            return Some(Outcome::redraw());
        }
        if let Some(i) = (0..self.tabs.len()).find(|i| tabs::close_key(*i) == key) {
            let mut outcome = Outcome::redraw();
            if self.tabs.len() > 1 {
                let closed = self.tabs.remove(i);
                outcome.closed_tab = Some(closed.id);
                let active = if i < self.active_tab {
                    self.active_tab - 1
                } else {
                    self.active_tab
                };
                self.active_tab = active.min(self.tabs.len() - 1);
                if i <= active {
                    self.show_active();
                }
            }
            return Some(outcome);
        }
        if key == tabs::new_key() {
            let id = self.add_tab();
            return Some(Outcome {
                redraw: true,
                opened_tab: Some(id),
                ..Outcome::default()
            });
        }
        if key == card::close_key() {
            self.search = SearchPill::default();
        }
        if key == card::back_key() || key == card::close_key() {
            return Some(self.leave());
        }
        if key == card::empty_trash_key() {
            // The first press asks; the second, on the same button, empties.
            let mut outcome = Outcome::redraw();
            if self.trash_confirming {
                self.trash_confirming = false;
                outcome.trash = Some(TrashAsk::Empty);
            } else {
                self.trash_confirming = true;
            }
            return Some(outcome);
        }
        if key == card::restore_all_key() {
            return Some(Outcome {
                redraw: true,
                trash: Some(TrashAsk::RestoreAll),
                ..Outcome::default()
            });
        }
        if key == card::stop_key() {
            return Some(Outcome {
                redraw: true,
                stop_search: true,
                ..Outcome::default()
            });
        }
        None
    }

    /// The view menu's pick `index`.
    pub fn menu_picked(&mut self, index: usize) -> Outcome {
        match capsule::pick(index) {
            Some(MenuPick::Mode(mode)) => self.mode = mode,
            Some(MenuPick::Field(field)) => {
                self.sort = Sort {
                    field,
                    ascending: true,
                }
            }
            Some(MenuPick::Direction) => self.sort.ascending = !self.sort.ascending,
            None => return Outcome::default(),
        }
        Outcome::arranged()
    }

    /// Goes to `target`: a folder is asked of the app (it moves once read),
    /// any other location is shown at once. Leaving a listed location for the
    /// folder the tab already holds shows that folder again without a read.
    fn go_to(&mut self, target: Location) -> Outcome {
        match target {
            Location::Folder(path) => {
                let held = self
                    .tabs
                    .get(self.active_tab)
                    .and_then(|tab| tab.folder.location())
                    .is_some_and(|held| held == path.as_path());
                if self.holds_listing && held {
                    self.show_active();
                    return Outcome::redraw();
                }
                Outcome::go(Go::To(path))
            }
            Location::Home => match self.home.clone() {
                Some(home) if self.holds_listing => self.go_to(Location::Folder(home)),
                _ => Outcome::go(Go::Home),
            },
            other => {
                self.navigate(other);
                Outcome::redraw()
            }
        }
    }

    /// Leaves a search or the Trash for where the person came from.
    pub fn leave(&mut self) -> Outcome {
        let back = self.before.clone();
        self.go_to(back)
    }

    /// The path pill turns into its field (`Ctrl+L`, or a click on the last
    /// crumb), the folder on screen as its placeholder.
    pub fn edit_path(&mut self) {
        self.editing_path = true;
    }

    /// What the path field starts with: the folder on screen.
    pub fn path_text(&self) -> String {
        match &self.location {
            Location::Folder(path) => path.to_string_lossy().into_owned(),
            _ => String::new(),
        }
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    /// Where the sidebar row keyed `key` leads.
    pub fn side_target(&self, key: Key) -> Option<Location> {
        side::target_of(&self.side, key)
    }

    /// Adds a tab after the others and answers its id.
    pub fn add_tab(&mut self) -> TabId {
        let id = self.next_tab;
        self.next_tab += 1;
        self.tabs.push(Tab::new(id));
        id
    }

    pub fn active_tab_id(&self) -> TabId {
        self.tabs.get(self.active_tab).map_or(0, |tab| tab.id)
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    /// The view mode and sort on screen.
    pub fn arrangement(&self) -> Arrangement {
        Arrangement {
            mode: self.mode,
            sort: self.sort,
        }
    }

    /// The folder `tab` read landed: its title follows it and, when it is
    /// the active tab, the window shows it in `arrangement`. A rescan of the
    /// folder already on screen keeps the selection of what is still there.
    pub fn show_landed(&mut self, tab: TabId, arrangement: Arrangement) {
        let Some(index) = self.tabs.iter().position(|t| t.id == tab) else {
            return;
        };
        if let Some(path) = self.tabs[index].folder.location().map(PathBuf::from) {
            let title = self.folder_title(&path);
            self.tabs[index].title = title;
        }
        if index != self.active_tab || self.holds_listing {
            return;
        }
        let same = matches!(
            (&self.location, self.tabs[index].folder.location()),
            (Location::Folder(shown), Some(landed)) if shown == landed
        );
        if !same {
            self.mode = arrangement.mode;
            self.sort = arrangement.sort;
        }
        self.show_active_folder(same);
    }

    /// Brings tab `id` to the front, showing its folder.
    pub fn activate_tab(&mut self, id: TabId) {
        if let Some(index) = self.tabs.iter().position(|t| t.id == id) {
            if index != self.active_tab {
                self.active_tab = index;
                self.show_active();
            }
        }
    }

    /// Shows the active tab's folder after a tab switch.
    fn show_active(&mut self) {
        self.show_active_folder(false);
    }

    fn show_active_folder(&mut self, keep_selection: bool) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let landed = tab.folder.location().map(PathBuf::from);
        let (entries, direct) = match tab.folder.snapshot() {
            Some(snapshot) => (
                folder::entries(snapshot),
                Some(folder::direct_size(snapshot)),
            ),
            None => (Vec::new(), None),
        };
        self.entries = entries;
        self.direct_size = direct;
        if keep_selection {
            let present: BTreeSet<PathBuf> = self.entries.iter().map(|e| e.path.clone()).collect();
            self.selected.retain(|path| present.contains(path));
            self.clamp_cursors();
        } else if let Some(path) = landed {
            self.navigate(Location::Folder(path));
        }
    }

    fn folder_title(&self, path: &std::path::Path) -> String {
        if self.home.as_deref() == Some(path) {
            return crate::copy::HEADING_HOME.to_owned();
        }
        crate::phones::visible_location_name(path, &self.side.phones)
    }
}
