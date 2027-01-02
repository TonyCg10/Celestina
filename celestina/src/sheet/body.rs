//! What a capsule sheet shows under its row: a body, laid out in its own
//! coordinates ((0, 0) is the body box's top-left) and painted translated to
//! where the sheet puts it: the level cards and the session menu.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::{Painter, Rect, Role, TextStyle, Theme, Weight};
use celestina_ui::{fit_end, fit_middle, Held, Interaction, Key, PieceOut, Tree, UiEvent, View};
use celestina_wayland::InputEvent;

use super::{
    mission::{MissionBody, Shot, Shots},
    pieces::{has_bare, Piece},
    shots::{self, ShotHolder},
    spread::{spread, Place, CARD_H, CARD_W},
    tray_menu::TrayMenuBody,
    tray_overflow,
    workspaces::{self, Unfolded},
    Measure, REVEAL_MARGIN,
};
use crate::{
    capture::windows::ShotWish,
    island::{
        pages::{
            activity::truncate_title,
            tray::{display_title, row_key, TrayRow},
        },
        view::text_style,
        workspaces::MissionWindow,
    },
    osd::popup::{LevelCore, Outcome},
    peripherals::view::{self as peripherals_view, PeripheralsCore},
    phone::apps_menu::{self, AppsCore},
    pieces::PageId,
    screenshot::{self, CaptureAction, CaptureCore},
    session_menu::{self, SessionAction, SessionCore},
    shelf::body::{Act, KeptBody},
    storage::view::{self as storage_view, StorageAction, StorageCore},
    tray::{
        card::{card_cap, CardInput, CardSlot, CardToggle, CardView, MenuCard, RowBlurs, Unfold},
        menu::ShellEntry,
        pane::MenuOutcome,
        ItemId, MenuTree,
    },
};

/// An Island page shown as a capsule sheet (CEL-D-003): the page's tree and
/// its pointer and keyboard state, under a header the Island builds.
pub struct PageBody {
    page: PageId,
    theme: Theme,
    size: (f32, f32),
    /// The page content's natural size, which `size` was made from.
    content: (f32, f32),
    tree: Tree,
    input: Interaction,
    /// The controls of the page's view (ADR 0016), built over `tree`.
    controls: ControlSurface,
    /// A control moved at the last check: the view is built once more.
    settling: bool,
    /// The highlight changed since the view was last built.
    highlight_moved: bool,
}

impl std::fmt::Debug for PageBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageBody")
            .field("page", &self.page)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl PageBody {
    /// The body of `page`, empty until it is given a view
    /// ([`PageBody::apply`]), which [`PageBody::build`] builds.
    #[must_use]
    pub fn new(page: PageId, theme: &Theme, reduced: bool) -> PageBody {
        PageBody {
            page,
            theme: theme.clone(),
            size: (0.0, 0.0),
            content: (0.0, 0.0),
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
            controls: ControlSurface::new(),
            settling: false,
            highlight_moved: false,
        }
    }

    /// `f` with a `ViewCx` over the body's tree at `now`, which builds its
    /// view: the values its controls do not ask for are forgotten. With
    /// `focused` the controls see the focus on that key rather than on the
    /// tree's focused node (an open step's field, which holds the keyboard
    /// outside the tree).
    pub fn build<R>(
        &self,
        look: &SurfaceLook<'_>,
        now: Instant,
        focused: Option<Key>,
        f: impl FnOnce(&ViewCx<'_>) -> R,
    ) -> R {
        match focused {
            Some(key) => self
                .controls
                .build_focused(look, &self.tree, now, Some(key), f),
            None => self.controls.build(look, &self.tree, now, f),
        }
    }

    /// The view is built again at `now`: a control of it glides (each frame
    /// until it lands, and once more at the frame it lands on), or the
    /// highlight moved under a control that mirrors it. Asking takes the
    /// answer: call it once a frame.
    pub fn needs_build(&mut self, now: Instant) -> bool {
        let moving = self.controls.is_animating(now);
        let needs = moving || self.settling || std::mem::take(&mut self.highlight_moved);
        self.settling = moving;
        needs
    }

    /// The page content's natural size the body was sized for.
    #[must_use]
    pub fn content(&self) -> (f32, f32) {
        self.content
    }

    /// The page this body shows.
    #[must_use]
    pub fn page(&self) -> PageId {
        self.page
    }

    /// Shows `view` at `size`: what the pointer and keyboard held stays.
    pub fn apply(&mut self, view: View, size: (f32, f32), content: (f32, f32), now: Instant) {
        self.size = size;
        self.content = content;
        self.tree.apply(view, now);
    }

    /// The tree and its input state, for what the Island does with the
    /// focused node.
    pub fn parts(&mut self) -> (&mut Tree, &mut Interaction) {
        (&mut self.tree, &mut self.input)
    }

    fn set_theme(&mut self, theme: &Theme) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        true
    }

    fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome {
        let before = self.tree.highlight();
        let events = match ev {
            // The controls take their keys first, as in a window.
            InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | InputEvent::FocusLost => self
                .controls
                .key(ev, &mut self.tree)
                .unwrap_or_else(|| self.input.key(&mut self.tree, ev)),
            InputEvent::PopupClosed { .. } | InputEvent::FocusEnter { .. } => Vec::new(),
            _ => {
                let events = self.input.pointer(&mut self.tree, ev, now);
                self.controls.pointer(ev, &self.tree, events)
            }
        };
        let moved = self.tree.highlight() != before;
        self.highlight_moved |= moved;
        let changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..))) || moved;
        for event in events {
            match event {
                UiEvent::Escape => return BodyOutcome::Close,
                UiEvent::Click(key) => {
                    return BodyOutcome::Activate {
                        key,
                        keyboard: false,
                    }
                }
                UiEvent::Activate(key) => {
                    return BodyOutcome::Activate {
                        key,
                        keyboard: true,
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        BodyOutcome::Keep { changed }
    }
}

/// How a picture's tile is held: the pointer lifts its picture, never the
/// tile itself.
const QUIET: Held = Held {
    quiet: true,
    inside: 1.0,
};

/// The row of the workspaces list that is unfolded: its windows, where their
/// pictures go and the titles the pills show.
struct OpenRow {
    workspace: u64,
    windows: Vec<MissionWindow>,
    places: Vec<Place>,
    /// The title of each place's pill, in the places' order.
    titles: Vec<String>,
}

impl OpenRow {
    /// The row of `workspace` holding `windows`; a title whose window is
    /// still in `prev` with the same title keeps its cut.
    fn new(workspace: u64, windows: Vec<MissionWindow>, prev: Option<&OpenRow>) -> OpenRow {
        let sizes: Vec<(u64, (i32, i32))> = windows.iter().map(|w| (w.id, w.size)).collect();
        let places = spread(&sizes, (CARD_W, CARD_H)).places;
        let titles = places
            .iter()
            .map(|place| {
                let Some(window) = windows.iter().find(|w| w.id == place.window) else {
                    return String::new();
                };
                prev.and_then(|old| old.cut_of(window))
                    .map_or_else(|| truncate_title(&window.title), str::to_owned)
            })
            .collect();
        OpenRow {
            workspace,
            windows,
            places,
            titles,
        }
    }

    /// The cut title shown for `window`, when it was shown with the same
    /// title.
    fn cut_of(&self, window: &MissionWindow) -> Option<&str> {
        let at = self.places.iter().position(|p| p.window == window.id)?;
        self.windows
            .iter()
            .find(|old| old.id == window.id && old.title == window.title)?;
        self.titles.get(at).map(String::as_str)
    }

    fn shows(&self, window: u64) -> bool {
        self.places.iter().any(|p| p.window == window)
    }
}

/// The workspaces list shown as a capsule sheet (CEL-D-005): the list's tree
/// and its pointer and keyboard state. A row chosen is a workspace to focus.
/// A row with windows can unfold (CEL-D-027) into a card holding its
/// windows' pictures; the list then widens, and the other rows blur by their
/// distance from it.
pub struct WorkspacesBody {
    theme: Theme,
    size: (f32, f32),
    /// The workspaces the rows show, by id.
    ids: Vec<u64>,
    /// The list with no row unfolded, as the Island built it.
    base: View,
    tree: Tree,
    input: Interaction,
    reduced: bool,
    /// The open row's card: its box height, its content's blur and opacity.
    unfold: Unfold,
    /// The row unfolded, or folding.
    open: Option<OpenRow>,
    /// The other rows' blur.
    blurs: RowBlurs,
    /// The card's box height the tree was last built with (0: no card).
    applied_h: f32,
    /// The window whose picture is under the pointer.
    hovered: Option<u64>,
    /// The pictures of the windows, kept by id across folds.
    shots: Shots,
    /// Windows that left the open row: their pictures go once they fade.
    departed: HashSet<u64>,
    /// Every window an open row of this opening showed a place for: a
    /// picture asked for one of them is kept even when it comes back after
    /// its row folded or another row took over.
    placed: HashSet<u64>,
    /// The process-unique number of this opening of the menu.
    opening: u64,
    /// The pills' titles are not cut to the pictures shown now.
    uncut: bool,
    /// The rows' labels have not been given their common column yet.
    unaligned: bool,
    /// The list's height moved with the card at the last sync: the glass
    /// follows it frame by frame.
    following: bool,
    /// The window still has to scroll to show the open row.
    reveal: bool,
    /// Another row took over from one open or folding: the list's size
    /// when it did, which the list does not shrink under while the new card
    /// springs inside it, until that card lands or folds.
    held: Option<(f32, f32)>,
}

impl std::fmt::Debug for WorkspacesBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkspacesBody")
            .field("size", &self.size)
            .field("ids", &self.ids)
            .field("open", &self.open.as_ref().map(|o| o.workspace))
            .finish_non_exhaustive()
    }
}

impl WorkspacesBody {
    /// The body showing `view`, one row for each of `ids`.
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool, view: View, ids: Vec<u64>, now: Instant) -> Self {
        let mut tree = Tree::new(reduced, theme);
        tree.apply(workspaces::itemised(theme, view.clone(), &ids), now);
        WorkspacesBody {
            theme: theme.clone(),
            size: workspaces::list_size(theme, ids.len()),
            ids,
            base: view,
            tree,
            input: Interaction::new(),
            reduced,
            unfold: Unfold::closed(),
            open: None,
            blurs: RowBlurs::default(),
            applied_h: 0.0,
            hovered: None,
            shots: Shots::new(),
            departed: HashSet::new(),
            placed: HashSet::new(),
            opening: shots::next_opening(),
            uncut: true,
            unaligned: true,
            following: false,
            reveal: false,
            held: None,
        }
    }

    /// Shows `view` again, one row for each of `ids`: what the pointer and
    /// keyboard held stays, the sheet follows the new height. An open row
    /// whose workspace left the list goes at once.
    pub fn apply(&mut self, view: View, ids: Vec<u64>, now: Instant) {
        self.base = view;
        self.ids = ids;
        self.unaligned = true;
        if self
            .open
            .as_ref()
            .is_some_and(|open| !self.ids.contains(&open.workspace))
        {
            // Its windows may still be on screen, in another row: their
            // pictures go once faded, and the Island asks for them again
            // when a row shows them.
            if let Some(open) = &self.open {
                self.departed.extend(open.windows.iter().map(|w| w.id));
            }
            self.drop_open();
        }
        self.settle(now);
        self.rebuild(now);
    }

    /// Unfolds the row of `workspace` holding `windows` (its windows in the
    /// list's order); a row open or folding goes at once, one card at a time.
    /// `false`, and nothing done, when `windows` is empty or the row is not
    /// in the list.
    pub fn unfold(
        &mut self,
        workspace: u64,
        windows: Vec<MissionWindow>,
        reduced: bool,
        now: Instant,
    ) -> bool {
        if windows.is_empty() || !self.ids.contains(&workspace) {
            return false;
        }
        self.reduced = reduced;
        if self.unfolded() == Some(workspace) {
            self.apply_unfolded(windows, now);
            return true;
        }
        let floor = self.open.is_some().then_some(self.size);
        self.drop_open();
        self.held = floor;
        let open = OpenRow::new(workspace, windows, None);
        self.placed.extend(open.places.iter().map(|p| p.window));
        self.open = Some(open);
        self.unfold.open(
            CARD_H,
            reduced,
            &self.theme.motion,
            self.theme.overshoot,
            now,
        );
        self.hovered = None;
        self.uncut = true;
        self.reveal = true;
        self.settle(now);
        self.rebuild(now);
        true
    }

    /// Folds the open row; whether one was open. A picture holding the
    /// keyboard focus hands it to its row, before its tile goes.
    pub fn fold(&mut self, now: Instant) -> bool {
        if !self.unfold.is_open() {
            return false;
        }
        let on_tile = self
            .tree
            .highlight()
            .focused
            .and_then(|node| self.window_of(self.tree.key_of(node)))
            .is_some();
        if let (true, Some(open)) = (on_tile, &self.open) {
            let row = workspaces::row_key(open.workspace);
            self.input.focus_key(&mut self.tree, row);
        }
        self.unfold.fold(now);
        self.reveal = false;
        self.held = None;
        self.settle(now);
        self.rebuild(now);
        true
    }

    /// The workspace of the open row, not counting one that is folding.
    #[must_use]
    pub fn unfolded(&self) -> Option<u64> {
        self.open
            .as_ref()
            .filter(|_| self.unfold.is_open())
            .map(|open| open.workspace)
    }

    /// Shows `windows` in the open row in place: new places, the titles of
    /// the windows that stay kept. No windows left folds the row.
    pub fn apply_unfolded(&mut self, windows: Vec<MissionWindow>, now: Instant) {
        let Some(prev) = self.open.take() else {
            return;
        };
        if windows.is_empty() {
            self.departed.extend(prev.windows.iter().map(|w| w.id));
            self.open = Some(prev);
            self.fold(now);
            return;
        }
        let next = OpenRow::new(prev.workspace, windows, Some(&prev));
        for window in &prev.windows {
            if !next.windows.iter().any(|w| w.id == window.id) {
                self.departed.insert(window.id);
            }
        }
        for window in &next.windows {
            self.departed.remove(&window.id);
        }
        self.uncut |= next.windows != prev.windows || next.places != prev.places;
        self.hovered = self.hovered.filter(|&id| next.shows(id));
        self.placed.extend(next.places.iter().map(|p| p.window));
        self.open = Some(next);
        self.settle(now);
        self.rebuild(now);
    }

    /// The open row and its card go at once.
    fn drop_open(&mut self) {
        self.open = None;
        self.unfold = Unfold::closed();
        self.hovered = None;
        self.held = None;
    }

    /// The card's box height shown at `now`, when it is tall enough to draw.
    fn card_h(&self, now: Instant) -> Option<f32> {
        let h = self.unfold.height(now);
        (self.open.is_some() && h > 1.0).then_some(h)
    }

    /// Drops a card that is gone, sets the other rows' blur and the size.
    fn settle(&mut self, now: Instant) {
        if self.open.is_some() && self.unfold.gone(now) {
            self.drop_open();
        }
        if self.unfold.landed(now) {
            self.held = None;
        }
        let open = self
            .unfolded()
            .and_then(|ws| self.ids.iter().position(|&id| id == ws));
        self.blurs
            .set_open(open, self.ids.len(), self.reduced, &self.theme.motion, now);
        let size = match self.card_h(now) {
            Some(h) => workspaces::list_size_with(&self.theme, self.ids.len(), Some(h)),
            None => workspaces::list_size(&self.theme, self.ids.len()),
        };
        // Only the new card grows: the list keeps the size it had when the
        // row changed and widens no further than the unfolded width (the
        // spring's overshoot shows in the card's height alone); the rows
        // under the card move with it.
        self.size = self.held.map_or(size, |(w, h)| {
            (size.0.min(workspaces::WIDE_W).max(w), size.1.max(h))
        });
    }

    /// Builds the tree from the list, the open row and the pictures.
    fn rebuild(&mut self, now: Instant) {
        let shown = self.card_h(now);
        let view = self.view(now);
        let h = shown.unwrap_or(0.0);
        if self.open.is_some() && h != self.applied_h {
            // The rows under the card are where it puts them in the same
            // frame, from the first one (another row taking over starts at no
            // height): a slide of their own would draw them over the card.
            self.tree
                .slide_with(Duration::ZERO, celestina_ui::ONE_UI.into(), &[]);
        }
        self.tree.apply(view, now);
        self.applied_h = h;
        if let Some(open) = &self.open {
            for place in &open.places {
                self.tree
                    .set_held(workspaces::tile_key(place.window), Some(QUIET));
            }
        }
    }

    /// Follows the unfold's clocks at `now`: drops what is gone, moves the
    /// size and builds the tree again when the card's box moved.
    fn refresh(&mut self, now: Instant) {
        self.settle(now);
        if self.card_h(now).unwrap_or(0.0) != self.applied_h {
            self.rebuild(now);
        }
    }

    /// Aligns the rows' labels and cuts every pill's title to the room it has
    /// with `measure`; whether either changed. With the same rows, windows
    /// and theme as the last fit nothing is measured.
    pub fn fit(&mut self, now: Instant, measure: &mut Measure<'_>) -> bool {
        let aligned = std::mem::take(&mut self.unaligned) && self.align(measure);
        let cut = std::mem::take(&mut self.uncut) && self.cut_titles(measure);
        if aligned || cut {
            self.rebuild(now);
        }
        aligned || cut
    }

    /// Gives the rows' labels their common column; whether one changed.
    fn align(&mut self, measure: &mut Measure<'_>) -> bool {
        let mut base = self.base.clone();
        workspaces::align_labels(&self.theme, &mut base, &self.ids, &mut |text, style| {
            measure(text, style, None).0
        });
        let changed = base != self.base;
        self.base = base;
        changed
    }

    /// Cuts the open row's titles; whether one changed.
    fn cut_titles(&mut self, measure: &mut Measure<'_>) -> bool {
        let Some(open) = &self.open else {
            return false;
        };
        let style = text_style(
            self.theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let titles: Vec<String> = open
            .places
            .iter()
            .map(|place| {
                let title = open
                    .windows
                    .iter()
                    .find(|w| w.id == place.window)
                    .map_or("", |w| w.title.as_str());
                let room = (place.rect.w
                    - 2.0 * workspaces::PILL_PAD
                    - workspaces::PILL_ICON
                    - workspaces::PILL_ICON_GAP)
                    .max(0.0);
                fit_end(&truncate_title(title), room, |text| {
                    measure(text, &style, None).0
                })
            })
            .collect();
        if titles == open.titles {
            return false;
        }
        if let Some(open) = self.open.as_mut() {
            open.titles = titles;
        }
        true
    }

    /// The stretch of the body the window has to show at `now`: the open
    /// item at its target height, while the unfold moves and once more when
    /// it lands; then `None`.
    pub fn take_reveal(&mut self, now: Instant) -> Option<Rect> {
        if !self.reveal {
            return None;
        }
        let ws = self.unfolded()?;
        let pos = self.ids.iter().position(|&id| id == ws)?;
        self.reveal = self.unfold.moving(now);
        let (x, y) = workspaces::item_origin(&self.theme, pos);
        Some(Rect {
            x,
            y,
            w: (self.size.0 - 2.0 * self.theme.spacing.sm).max(0.0),
            h: self.theme.row_height + workspaces::CARD_GAP + CARD_H,
        })
    }

    /// The size the list is heading to: with its card at full height while a
    /// row is open or opening.
    #[must_use]
    pub fn target_size(&self) -> (f32, f32) {
        if self.unfolded().is_some() {
            workspaces::list_size_with(&self.theme, self.ids.len(), Some(CARD_H))
        } else {
            workspaces::list_size(&self.theme, self.ids.len())
        }
    }

    /// Whether Escape is the open row's (fold) rather than the window's.
    fn takes_escape(&self) -> bool {
        self.unfolded().is_some()
    }

    /// Whether the window's height follows the card at `now`.
    fn follows_height(&self, now: Instant) -> bool {
        self.following || self.unfold.moving(now)
    }

    /// The workspace of the row `key`, when it is one.
    fn workspace_of(&self, key: Key) -> Option<u64> {
        self.ids
            .iter()
            .copied()
            .find(|&id| workspaces::row_key(id) == key)
    }

    /// The window of the tile keyed `key`, when it is one.
    fn window_of(&self, key: Key) -> Option<u64> {
        self.open
            .as_ref()?
            .places
            .iter()
            .map(|p| p.window)
            .find(|&id| workspaces::tile_key(id) == key)
    }

    fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.unaligned = true;
        self.uncut = true;
        self.tree.set_theme(theme);
        self.rebuild(now);
        true
    }

    /// Takes in a new theme, the unfold's clocks and the pills' cuts;
    /// whether the look changed.
    fn sync(&mut self, theme: &Theme, now: Instant, measure: &mut Measure<'_>) -> bool {
        let before = self.size;
        let mut changed = self.set_theme(theme, now);
        self.refresh(now);
        changed |= self.fit(now, measure);
        changed |= self.open.is_some() && self.size != before;
        self.following = self.size != before || self.unfold.moving(now);
        changed
    }

    fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome {
        let before = self.tree.highlight();
        let events = match ev {
            InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | InputEvent::FocusLost => {
                self.input.key(&mut self.tree, ev)
            }
            InputEvent::PopupClosed { .. } | InputEvent::FocusEnter { .. } => Vec::new(),
            _ => self.input.pointer(&mut self.tree, ev, now),
        };
        let mut changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)))
            || self.tree.highlight() != before;
        for event in events {
            match event {
                UiEvent::Escape => {
                    if self.fold(now) {
                        return BodyOutcome::Keep { changed: true };
                    }
                    return BodyOutcome::Close;
                }
                UiEvent::Click(key) | UiEvent::Activate(key) => {
                    if let Some(id) = self.window_of(key) {
                        return BodyOutcome::FocusWindow(id);
                    }
                    if let Some(id) = self.workspace_of(key) {
                        return BodyOutcome::FocusWorkspace(id);
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        let hovered = self
            .tree
            .highlight()
            .hovered
            .and_then(|node| self.window_of(self.tree.key_of(node)));
        if hovered != self.hovered {
            self.hovered = hovered;
            self.rebuild(now);
            changed = true;
        }
        BodyOutcome::Keep { changed }
    }

    /// Lays the body out in its own size with `lay`.
    fn layout(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size;
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "workspaces sheet: layout fault");
        }
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now)
            || self.blurs.is_animating(now)
            || self.unfold.moving(now)
            || (self.open.is_some() && self.unfold.gone(now))
    }

    /// The blur and opacity of the row at place `pos` at `now` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn blur_of(&self, pos: usize, now: Instant) -> (f32, f32) {
        self.blurs.look(pos, now)
    }

    /// Whether a picture is kept for `window` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn has_shot(&self, window: u64) -> bool {
        self.shots.contains_key(&window)
    }

    /// The open row's places (tests).
    #[cfg(test)]
    #[must_use]
    pub fn places(&self) -> &[Place] {
        self.open.as_ref().map_or(&[], |open| &open.places)
    }

    /// The list, the open row and the pictures as the tree shows them at
    /// `now`.
    fn view(&self, now: Instant) -> View {
        let view = match (&self.open, self.card_h(now)) {
            (Some(open), Some(box_h)) => workspaces::unfold_view(
                &self.theme,
                self.base.clone(),
                &self.ids,
                &Unfolded {
                    workspace: open.workspace,
                    count: open.windows.len(),
                    windows: &open.windows,
                    places: &open.places,
                    titles: &open.titles,
                    box_h,
                    content: self.unfold.content(now),
                    hovered: self.hovered,
                    shots: &self.shots,
                },
            ),
            _ => workspaces::itemised(&self.theme, self.base.clone(), &self.ids),
        };
        if self.held.is_some() {
            view.width(self.size.0)
        } else {
            view
        }
    }

    /// The list as the tree is built from it at `now` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn shown_view(&self, now: Instant) -> View {
        self.view(now)
    }
}

/// The list's unfolded row draws its windows' pictures once it has landed.
impl ShotHolder for WorkspacesBody {
    fn opening(&self) -> u64 {
        self.opening
    }

    fn ready(&self, now: Instant) -> bool {
        self.open.is_some() && self.unfold.landed(now)
    }

    fn wishes(&self, dpr: f32) -> Vec<ShotWish> {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let device = |logical: f32| (logical * dpr).ceil() as u32;
        self.open.as_ref().map_or_else(Vec::new, |open| {
            open.places
                .iter()
                .map(|place| ShotWish {
                    window: place.window,
                    tile: (device(place.rect.w), device(place.rect.h)),
                })
                .collect()
        })
    }

    /// Keeps the picture of any window a row of this opening showed: a
    /// reply that lands after its row folded, or after another row took
    /// over, is there when the row unfolds again. Only a shown one rebuilds.
    fn set_shot(&mut self, window: u64, shot: Shot, now: Instant) -> bool {
        if !self.placed.contains(&window) {
            return false;
        }
        self.shots.insert(window, shot);
        if self.open.as_ref().is_some_and(|open| open.shows(window)) {
            self.rebuild(now);
        }
        true
    }

    fn take_gone_shots(&mut self, now: Instant) -> Vec<u64> {
        let faded = |window: u64| {
            self.tree
                .node_by_key(workspaces::tile_key(window))
                .is_none_or(|node| self.tree.effective_opacity(node, now) <= 0.0)
        };
        let shown = |window: u64| self.open.as_ref().is_some_and(|open| open.shows(window));
        let gone: Vec<u64> = self
            .shots
            .keys()
            .copied()
            .filter(|w| self.departed.contains(w) && !shown(*w) && faded(*w))
            .collect();
        for window in &gone {
            self.shots.remove(window);
            self.departed.remove(window);
        }
        gone
    }

    fn forget_shot(&mut self, window: u64, now: Instant) {
        if self.shots.remove(&window).is_some() {
            self.rebuild(now);
        }
    }

    fn clear_shots(&mut self, now: Instant) {
        if !self.shots.is_empty() {
            self.shots.clear();
            self.rebuild(now);
        }
    }
}

/// The tray's hidden apps shown as a capsule sheet (CEL-I-012): the list's
/// tree and its pointer and keyboard state, and under one app's row the card
/// its menu unfolds as (CEL-D-016). A row chosen is the app's to activate;
/// the Island reads the row as it reads a bar icon.
pub struct TrayOverflowBody {
    theme: Theme,
    size: (f32, f32),
    /// The apps the rows show, with their place in the tray's list.
    rows: Vec<(usize, TrayRow)>,
    /// The titles the rows show, cut to the room each has.
    titles: Vec<String>,
    tree: Tree,
    input: Interaction,
    /// The tallest the window gets.
    room: f32,
    reduced: bool,
    /// The open app's menu under its row, and the other rows' blur.
    card: CardSlot,
    /// The card the tree was last built with.
    applied: Option<CardView>,
    /// The window's height moved with the card at the last sync: the glass
    /// follows it frame by frame.
    following: bool,
    /// The window still has to scroll to show the card: its menu arrived,
    /// drilled or grew, and neither the card's height has settled nor the
    /// wheel taken the window since.
    reveal: bool,
    /// The wheel took the window since the card opened or drilled: a menu
    /// that only grows then leaves it where it is.
    taken: bool,
}

impl std::fmt::Debug for TrayOverflowBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayOverflowBody")
            .field("size", &self.size)
            .field("card", &self.card)
            .finish_non_exhaustive()
    }
}

impl TrayOverflowBody {
    /// The body showing one row for each of `rows`, in a window of at most
    /// `room` tall. The titles are whole until [`TrayOverflowBody::sync`]
    /// cuts them to the room they have.
    #[must_use]
    pub fn new(
        theme: &Theme,
        reduced: bool,
        rows: Vec<(usize, TrayRow)>,
        room: f32,
        now: Instant,
    ) -> Self {
        let mut body = TrayOverflowBody {
            theme: theme.clone(),
            size: tray_overflow::list_size(theme, 0),
            rows: Vec::new(),
            titles: Vec::new(),
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
            room,
            reduced,
            card: CardSlot::default(),
            applied: None,
            following: false,
            reveal: false,
            taken: false,
        };
        body.apply(rows, now);
        body
    }

    /// Shows `rows` again: what the pointer and keyboard held stays, the sheet
    /// follows the new height. A title already cut for the same text keeps its
    /// cut until the next fit. A card whose app left the list goes at once.
    pub fn apply(&mut self, rows: Vec<(usize, TrayRow)>, now: Instant) {
        let titles = rows
            .iter()
            .map(|(index, row)| {
                let old = self.rows.iter().position(|(i, r)| {
                    i == index && r.title == row.title && r.status == row.status
                });
                match old.and_then(|at| self.titles.get(at)) {
                    Some(cut) => cut.clone(),
                    None => display_title(row).to_owned(),
                }
            })
            .collect();
        self.rows = rows;
        self.titles = titles;
        self.settle(now);
        self.rebuild(now);
    }

    /// Takes a new tallest for the window (the output changed): an open card
    /// follows the room it leaves. Whether it differs.
    pub fn set_room(&mut self, room: f32, now: Instant) -> bool {
        let room = if room.is_finite() { room.max(0.0) } else { 0.0 };
        if (room - self.room).abs() <= f32::EPSILON {
            return false;
        }
        self.room = room;
        self.settle(now);
        self.rebuild(now);
        true
    }

    /// The place of the app at `index` in the rows.
    fn position_of(&self, index: usize) -> Option<usize> {
        self.rows.iter().position(|(i, _)| *i == index)
    }

    /// The tallest a card gets: the window less the card's own row and the
    /// room the window keeps over and under the two when it scrolls to show
    /// them. The rows take nothing from it: the window scrolls (CEL-D-028).
    fn cap(&self) -> f32 {
        card_cap(self.room, self.theme.row_height + 2.0 * REVEAL_MARGIN)
    }

    /// The card the list shows now.
    fn card_view(&self, now: Instant) -> Option<CardView> {
        self.card.view(now, self.cap())
    }

    /// Drops a card that is gone or whose app left, keeps the card on its
    /// app when the app's place in the list moved, takes the room the rows
    /// leave it, and sets the rows' blur and the size from what remains.
    fn settle(&mut self, now: Instant) {
        if self.card.card().is_some_and(|card| card.gone(now)) {
            self.card.drop_card();
        }
        let rows = &self.rows;
        self.card
            .follow(|item| rows.iter().find(|(_, r)| r.id == *item).map(|(i, _)| *i));
        let cap = self.cap();
        if let Some(card) = self.card.card_mut() {
            card.set_cap(cap, now);
        }
        let open = self.card.open_row().and_then(|row| self.position_of(row));
        self.card
            .blur_rows(open, self.rows.len(), self.reduced, &self.theme.motion, now);
        let view = self.card_view(now);
        let last = view.is_some_and(|v| self.rows.last().is_some_and(|(i, _)| *i == v.index));
        self.size = tray_overflow::list_size_with(
            &self.theme,
            self.rows.len(),
            view.map(|v| (v.box_h, last, v.w)),
        );
    }

    /// Builds the tree from the rows, the titles and the card.
    fn rebuild(&mut self, now: Instant) {
        let view = self.card_view(now);
        if let (Some(old), Some(new)) = (self.applied, view) {
            if old.index == new.index && old.box_h != new.box_h {
                // The rows under the card move with it, frame by frame: a
                // slide of their own would lag behind the window's glass.
                self.tree
                    .slide_with(Duration::from_millis(1), celestina_ui::ONE_UI.into(), &[]);
            }
        }
        let tree_view = tray_overflow::overflow_view(&self.theme, &self.rows, &self.titles, view);
        self.tree.apply(tree_view, now);
        self.applied = view;
    }

    /// Follows the card's clocks at `now`: drops what is gone, moves the
    /// size and builds the tree again when the card's box moved.
    fn refresh(&mut self, now: Instant) {
        self.settle(now);
        if self.card_view(now) != self.applied {
            self.rebuild(now);
        }
    }

    /// Cuts every title to the room its row leaves with `measure`; whether a
    /// title changed.
    pub fn fit(&mut self, now: Instant, measure: &mut Measure<'_>) -> bool {
        let open = self
            .card
            .card()
            .filter(|card| card.is_open())
            .map(MenuCard::row);
        let titles = tray_overflow::fit_titles(&self.theme, &self.rows, open, measure);
        if titles == self.titles {
            return false;
        }
        self.titles = titles;
        self.rebuild(now);
        true
    }

    /// Takes in a new theme, the card's clocks and the titles' and labels'
    /// cuts; whether the look changed.
    fn sync(&mut self, theme: &Theme, now: Instant, measure: &mut Measure<'_>) -> bool {
        let before = self.size;
        let themed = self.set_theme(theme, now);
        let mut changed = themed;
        if let Some(pane) = self.card.card_mut().and_then(MenuCard::pane_shown_mut) {
            changed |= pane.set_theme(theme, now);
            changed |= pane.fit_labels(measure, now);
        }
        self.refresh(now);
        changed |= self.fit(now, measure);
        changed |= self.card.card().is_some() && self.size != before;
        self.following = self.size != before || self.card.card().is_some_and(|c| c.moving(now));
        changed
    }

    fn set_theme(&mut self, theme: &Theme, _now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        true
    }

    /// Hangs a waiting card from the row of the app at `index`, or folds the
    /// card that hangs there. Another app's card (waiting, open or folding)
    /// is removed at once.
    pub fn toggle_card(
        &mut self,
        index: usize,
        item: ItemId,
        keyboard: bool,
        reduced: bool,
        now: Instant,
    ) -> CardToggle {
        self.reduced = reduced;
        let toggle = self.card.toggle(index, item, keyboard, now);
        self.refresh(now);
        toggle
    }

    /// Gives the card of `item` the app's menu: it unfolds, or shows the
    /// republish in place. `false` when no card of this body holds `item`.
    pub fn arrive_card(
        &mut self,
        item: &ItemId,
        theme: &Theme,
        tree: MenuTree,
        shell: Option<ShellEntry>,
        reduced: bool,
        now: Instant,
    ) -> bool {
        let cap = self.cap();
        let level = self.card_level();
        let tall = self.card_target();
        let Some(card) = self
            .card
            .card_mut()
            .filter(|card| card.item() == item && card.held())
        else {
            return false;
        };
        self.reduced = reduced;
        let frame = crate::tray::pane::PaneFrame::card_growing(
            tray_overflow::CARD_W,
            tray_overflow::CARD_W + tray_overflow::CARD_GROW,
        );
        card.arrive(theme, tree, shell, frame, cap, reduced, now);
        // The first answer opens the card (no level before it); a republish
        // can bring the entries of a submenu the card was waiting to enter,
        // or fill the level shown.
        if self.card_level() != level {
            self.follow_card();
        } else {
            self.reveal |= !self.taken && self.card_target() > tall;
        }
        self.refresh(now);
        true
    }

    /// Removes the card at once (its app did not answer, or left).
    pub fn drop_card(&mut self, now: Instant) {
        if self.card.drop_card() {
            self.refresh(now);
        }
    }

    /// The tray menu the card holds: its item and whether the app has not
    /// answered. `None` with no card, or a folding one.
    #[must_use]
    pub fn held_card(&self) -> Option<(ItemId, bool)> {
        self.card
            .held()
            .map(|card| (card.item().clone(), card.is_waiting()))
    }

    /// The card's box in body coordinates, while a pane is open in it.
    fn card_rect(&self) -> Option<Rect> {
        self.card.card().filter(|card| card.is_open())?;
        let id = self.tree.node_by_key(tray_overflow::card_key())?;
        let rect = self.tree.rect(id);
        (rect.h > 1.0).then_some(rect)
    }

    fn input(&mut self, ev: &InputEvent, now: Instant) -> BodyOutcome {
        let rect = self.card_rect();
        let depth = self.card_level();
        let (tree, input) = (&mut self.tree, &mut self.input);
        // The list's hover ends where the card's begins.
        let mut leave = || {
            input.pointer(tree, &InputEvent::PointerLeave, now);
        };
        let taken = self.card.input(ev, rect, now, &mut leave);
        let outcome = match taken {
            CardInput::List => None,
            CardInput::Taken | CardInput::Pane(MenuOutcome::Close) => {
                Some(BodyOutcome::Keep { changed: true })
            }
            CardInput::Pane(MenuOutcome::Keep { changed }) => Some(BodyOutcome::Keep { changed }),
            CardInput::Pane(other) => Some(BodyOutcome::TrayMenu(other)),
        };
        if let Some(outcome) = outcome {
            // A drill-in or its way back changes the card's height: the
            // window follows it again.
            if self.card_level() != depth {
                self.follow_card();
            }
            self.refresh(now);
            return outcome;
        }
        let before = self.tree.highlight();
        let events = match ev {
            InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | InputEvent::FocusLost => {
                self.input.key(&mut self.tree, ev)
            }
            InputEvent::PopupClosed { .. } | InputEvent::FocusEnter { .. } => Vec::new(),
            _ => self.input.pointer(&mut self.tree, ev, now),
        };
        let changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)))
            || self.tree.highlight() != before;
        for event in events {
            match event {
                UiEvent::Escape => return BodyOutcome::Close,
                UiEvent::Click(key) => {
                    return BodyOutcome::Activate {
                        key,
                        keyboard: false,
                    }
                }
                UiEvent::Activate(key) => {
                    return BodyOutcome::Activate {
                        key,
                        keyboard: true,
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        BodyOutcome::Keep { changed }
    }

    /// How many submenus the open card has drilled into.
    fn card_level(&self) -> Option<usize> {
        self.card
            .card()
            .and_then(MenuCard::pane_ref)
            .map(crate::tray::pane::MenuPane::depth)
    }

    /// The height the card is heading to (0 with none).
    fn card_target(&self) -> f32 {
        self.card.card().map_or(0.0, MenuCard::target_height)
    }

    /// The window follows the card from now on.
    fn follow_card(&mut self) {
        self.reveal = true;
        self.taken = false;
    }

    /// Scrolls the card's menu by what the window left of a wheel; whether it
    /// moved.
    pub(super) fn wheel_card(&mut self, vertical: f32, now: Instant) -> bool {
        self.card
            .card_mut()
            .and_then(MenuCard::pane_mut)
            .is_some_and(|pane| pane.wheel(vertical, now))
    }

    /// The stretch of the body the window has to show at `now`, as its top
    /// and height: the card's row and its box. `None` once it has been shown
    /// with the card's height at rest.
    pub(super) fn reveal_span(&mut self, now: Instant) -> Option<(f32, f32)> {
        if !self.reveal {
            return None;
        }
        let card = self.card.card().filter(|card| card.is_open())?;
        let moving = card.moving(now);
        let view = self.card_view(now)?;
        let pos = self.position_of(view.index)?;
        self.reveal = moving;
        let (row, gap) = (self.theme.row_height, tray_overflow::ROW_GAP);
        Some((
            tray_overflow::PAD + pos as f32 * (row + gap),
            row + gap + view.box_h,
        ))
    }

    /// The user turned the wheel: the window stops following the card, and
    /// once the wheel `moved` the window, a menu that grows leaves it there.
    pub(super) fn user_wheeled(&mut self, moved: bool) {
        self.reveal = false;
        self.taken |= moved;
    }

    /// Whether Escape is the card's (back, or fold) rather than the
    /// window's.
    fn takes_escape(&self) -> bool {
        self.card.held().is_some()
    }

    /// Whether the window's height follows the card at `now`.
    fn follows_height(&self, now: Instant) -> bool {
        self.following || self.card.card().is_some_and(|card| card.moving(now))
    }

    /// The focused row of the card's pane, in body coordinates.
    pub(super) fn focused_rect(&self) -> Option<Rect> {
        let origin = self.card_rect()?;
        let inner = self.card.card()?.pane_ref()?.focused_rect()?;
        Some(Rect {
            x: origin.x + inner.x,
            y: origin.y + inner.y,
            ..inner
        })
    }

    fn layout(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size;
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "tray overflow sheet: layout fault");
        }
        if let Some(pane) = self.card.card_mut().and_then(MenuCard::pane_shown_mut) {
            pane.layout(lay);
        }
    }

    /// The row of the list, or of the card's menu, that the piece `p` shows.
    fn paint_row(&mut self, painter: &mut Painter, p: &Piece, now: Instant) {
        let slot = self.tree.node_by_key(tray_overflow::card_key());
        let slot = slot.map(|id| self.tree.painted_rect(id, now));
        let middle = (p.home.x + p.home.w / 2.0, p.home.y + p.home.h / 2.0);
        if slot.is_some_and(|r| r.contains(middle.0, middle.1)) {
            let key = tray_overflow::card_key();
            let radius = self.theme.radius_md;
            self.card.paint_card(&self.tree, painter, now, key, radius);
            return;
        }
        let Some(key) = p.id.map(|id| self.tree.key_of(id)) else {
            return;
        };
        let place = self.rows.iter().position(|(i, _)| row_key(*i) == key);
        self.card
            .paint_row(&mut self.tree, painter, now, (key, place.unwrap_or(0)));
    }

    /// The fill the row of the app at `index` shows, the pointer's lift not
    /// counted (tests).
    #[cfg(test)]
    #[must_use]
    pub fn row_fill(&self, index: usize) -> Option<Role> {
        let id = self.tree.node_by_key(row_key(index))?;
        self.tree.box_roles(id).0
    }

    /// The weight of the title of the row of the app at `index` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn title_weight_of(&self, index: usize) -> Option<Weight> {
        fn find(view: &View, key: Key) -> Option<&View> {
            if view.key == key {
                return Some(view);
            }
            view.children.iter().find_map(|c| find(c, key))
        }
        let list =
            tray_overflow::overflow_view(&self.theme, &self.rows, &self.titles, self.applied);
        match &find(&list, Key::indexed("tray-title", index as u64))?.kind {
            celestina_ui::ViewKind::Text { style, .. } => Some(style.weight),
            _ => None,
        }
    }

    /// The blur and opacity of the row at place `pos` at `now` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn blur_of(&self, pos: usize, now: Instant) -> (f32, f32) {
        self.card.look(pos, now)
    }

    /// The card's rect in body coordinates (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_box(&self) -> Option<Rect> {
        self.applied.filter(|c| c.box_h > 1.0)?;
        let id = self.tree.node_by_key(tray_overflow::card_key())?;
        Some(self.tree.rect(id))
    }

    /// Whether a card is in the body, whatever phase it is in (tests).
    #[cfg(test)]
    #[must_use]
    pub fn has_card(&self) -> bool {
        self.card.card().is_some()
    }

    /// The rect of a row of the card's pane, in body coordinates (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_row_rect(&self, key: Key) -> Option<Rect> {
        let origin = self.card_rect()?;
        let tree = self.card.card()?.pane_ref()?.tree();
        let r = tree.rect(tree.node_by_key(key)?);
        Some(Rect {
            x: origin.x + r.x,
            y: origin.y + r.y,
            ..r
        })
    }

    /// Whether the card's pane scrolls (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_can_scroll(&self) -> bool {
        self.card
            .card()
            .and_then(MenuCard::pane_ref)
            .is_some_and(crate::tray::pane::MenuPane::can_scroll)
    }

    /// How far the card's pane is scrolled (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_scroll(&self) -> f32 {
        self.card
            .card()
            .and_then(MenuCard::pane_ref)
            .map_or(0.0, crate::tray::pane::MenuPane::offset)
    }

    /// How many submenus the card has open (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_depth(&self) -> usize {
        self.card
            .card()
            .and_then(MenuCard::pane_ref)
            .map_or(0, crate::tray::pane::MenuPane::depth)
    }

    /// Whether the card's pane has a focused row (tests).
    #[cfg(test)]
    #[must_use]
    pub fn card_focus(&self) -> Option<Rect> {
        self.focused_rect()
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.card.is_animating(now)
    }
}

/// A sheet's body.
#[derive(Debug)]
pub enum SheetBody {
    /// The volume's (or, later, the brightness') sliders and rows.
    Level(Box<LevelCore>),
    /// The session menu's rows and its confirmation card.
    Session(Box<SessionCore>),
    /// The capture menu (CEL-I-032).
    Screenshot(Box<CaptureCore>),
    /// The phone capsule's `"Una app"` menu (PHONE-BAR-1).
    PhoneApps(Box<AppsCore>),
    /// The removable devices' sheet (CEL-I-044).
    Storage(Box<StorageCore>),
    Peripherals(Box<PeripheralsCore>),
    /// An Island page: its content under the subtitle.
    Page(Box<PageBody>),
    /// The workspaces list: one row per workspace of the output.
    Workspaces(Box<WorkspacesBody>),
    /// The tray's hidden apps: one row per app the bar leaves out.
    TrayOverflow(Box<TrayOverflowBody>),
    /// A tray app's menu, from its bar icon (CEL-D-016).
    TrayMenu(Box<TrayMenuBody>),
    /// The mini mission control: one row of window tiles per workspace with
    /// windows (CEL-D-022).
    Mission(Box<MissionBody>),
    /// The minimized windows, from the Island's stack (CEL-D-056).
    Kept(Box<KeptBody>),
}

/// An unmarked row of a body and the span its glass takes, as x and width.
pub(super) struct BodyRow {
    pub out: PieceOut,
    pub span: (f32, f32),
}

/// The rows of the card's menu at `now`, in the coordinates of
/// the `tree` that holds its box, each with
/// what the card's box shows of it.
pub(super) fn card_rows(card: &CardSlot, tree: &Tree, now: Instant) -> Vec<BodyRow> {
    let shown = card.card().and_then(MenuCard::pane_shown);
    let slot = tree.node_by_key(tray_overflow::card_key());
    let (Some(pane), Some(slot)) = (shown, slot) else {
        return Vec::new();
    };
    let slot = tree.painted_rect(slot, now);
    let placed = |r: Rect| Rect {
        x: slot.x + r.x,
        y: slot.y + r.y - pane.offset(),
        ..r
    };
    // The card's box is a scrolled body of its own.
    let view = Some((slot.y, slot.y + slot.h));
    pane.tree()
        .pieces(now)
        .into_iter()
        .map(|out| PieceOut {
            rect: placed(out.rect),
            ink: placed(out.ink),
            view,
            ..out
        })
        .map(|out| BodyRow {
            out,
            span: (slot.x, slot.w),
        })
        .collect()
}

/// What a body asks of its sheet after an event.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyOutcome {
    /// The sheet stays; `changed` when the body looks different.
    Keep { changed: bool },
    /// The body is done (Escape): the sheet closes.
    Close,
    /// A session row was chosen: the sheet closes and the Island posts it.
    Session(SessionAction),
    /// The session menu opened its updates step: the app is asked for a
    /// check (CEL-I-043).
    UpdatesOpened,
    /// The updates step's Reintentar: the app is asked to check again.
    UpdatesRetry,
    /// The updates step's system button: the sheet closes and the app opens
    /// the terminal to update the repositories and the AUR.
    UpdateInTerminal,
    /// The updates step's Flatpak button: the sheet closes and the app opens
    /// the terminal to update Flatpak (CEL-I-053).
    UpdateFlatpakInTerminal,
    /// The capture menu closes with this choice (CEL-I-032).
    Capture(CaptureAction),
    /// The phone's `"Una app"` menu closes with this choice (PHONE-BAR-1).
    Phone(crate::phone::PhoneAction),
    /// A device row or its eject button was chosen (CEL-I-044): the Island
    /// hands it on, and closes the sheet for the ones that open a folder.
    Storage(StorageAction),
    /// The peripherals' sheet asked for Turmalina (TUR-1).
    Peripherals(crate::peripherals::PeripheralsAction),
    /// A node of a page body was clicked or activated (`keyboard`): the
    /// Island reads it as the page does.
    Activate { key: Key, keyboard: bool },
    /// A workspace row was chosen: the sheet closes and the Island posts it.
    FocusWorkspace(u64),
    /// A window's tile was chosen: the sheet closes and the Island posts it.
    FocusWindow(u64),
    /// A thumbnail was clicked, which closes the sheet, or its window is to
    /// close, which keeps it. Rects are in the body's coordinates.
    Kept(Act),
    /// The person chose something in a tray app's menu (CEL-D-016): an
    /// entry, the shell's entry, a submenu to ask the app about, or went
    /// back a level. The Island sends it for the item the body holds. The
    /// pane's own keep and close are [`BodyOutcome::Keep`] and
    /// [`BodyOutcome::Close`].
    TrayMenu(MenuOutcome),
}

/// The session menu's measure: a wrapped question's height and a line's
/// width, both from the sheet's `measure`.
struct SessionGauge<'a, 'm>(&'a mut Measure<'m>);

impl session_menu::Gauge for SessionGauge<'_, '_> {
    fn question(&mut self, text: &str, size: f32, width: f32) -> f32 {
        let style = text_style(size, Weight::Regular, false, Role::DangerFillInk);
        (self.0)(text, &style, Some(width)).1
    }

    fn line(&mut self, text: &str, style: &TextStyle) -> Option<f32> {
        Some((self.0)(text, style, None).0)
    }
}

impl SheetBody {
    /// The body box's size, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        match self {
            SheetBody::Level(core) => core.size(),
            SheetBody::Session(core) => core.size(),
            SheetBody::Screenshot(core) => core.size(),
            SheetBody::PhoneApps(core) => core.size(),
            SheetBody::Storage(core) => core.size(),
            SheetBody::Peripherals(core) => core.size(),
            SheetBody::Page(body) => body.size,
            SheetBody::Workspaces(body) => body.size,
            SheetBody::TrayOverflow(body) => body.size,
            SheetBody::TrayMenu(body) => body.size(),
            SheetBody::Mission(body) => body.size(),
            SheetBody::Kept(body) => body.size(),
        }
    }

    /// Whether the wheel at (`x`, `y`) of the body belongs to the body (a
    /// slider under the pointer) rather than to the sheet's scroll.
    #[must_use]
    pub fn takes_wheel(&self, x: f32, y: f32) -> bool {
        match self {
            SheetBody::Level(core) => core.slider_at(x, y).is_some(),
            SheetBody::TrayMenu(body) => body.takes_wheel(),
            SheetBody::Session(core) => core.takes_wheel(x, y),
            SheetBody::TrayOverflow(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_) => false,
        }
    }

    /// Whether the pointer is held on the body (a drag): every pointer event
    /// then belongs to it, wherever it is.
    #[must_use]
    pub fn held(&self) -> bool {
        match self {
            SheetBody::Level(core) => core.held(),
            SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => false,
        }
    }

    /// Sends what the body's throttle holds, now: the last thing the person
    /// chose is never lost to a close or a switch.
    pub fn flush(&mut self, now: Instant) {
        match self {
            SheetBody::Level(core) => {
                core.flush(now, true);
            }
            SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => {}
        }
    }

    /// Lays the body out in its own size with `lay`.
    pub fn layout(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        match self {
            SheetBody::Level(core) => core.layout_in(lay),
            SheetBody::Session(core) => core.layout_in(lay),
            SheetBody::Screenshot(core) => core.layout_in(lay),
            SheetBody::PhoneApps(core) => core.layout_in(lay),
            SheetBody::Storage(core) => core.layout_in(lay),
            SheetBody::Peripherals(core) => core.layout_in(lay),
            SheetBody::Page(body) => {
                let size = body.size;
                lay(&mut body.tree, size);
                if let Some(fault) = body.tree.take_fault() {
                    tracing::warn!(page = ?body.page, %fault, "page sheet: layout fault");
                }
            }
            SheetBody::Workspaces(body) => body.layout(lay),
            SheetBody::TrayOverflow(body) => body.layout(lay),
            SheetBody::TrayMenu(body) => body.layout(lay),
            SheetBody::Mission(body) => body.layout(lay),
            SheetBody::Kept(body) => body.layout(lay),
        }
    }

    /// Paints the unmarked row `p` at the body's own coordinates (the caller
    /// translates and clips to the row): the whole body, for what it draws
    /// outside its tree, or the row alone where its neighbours cost a layer.
    pub(super) fn paint_row(&mut self, painter: &mut Painter, p: &Piece, now: Instant) {
        match self {
            SheetBody::Level(core) => core.paint(painter, now),
            SheetBody::Session(core) => core.paint(painter, now),
            SheetBody::Screenshot(core) => core.paint(painter, now),
            SheetBody::PhoneApps(core) => core.paint(painter, now),
            SheetBody::Storage(core) => core.paint(painter, now),
            SheetBody::Peripherals(core) => core.paint(painter, now),
            SheetBody::Page(body) => body.tree.paint(painter, now),
            SheetBody::Workspaces(body) => body.tree.paint(painter, now),
            SheetBody::TrayOverflow(body) => body.paint_row(painter, p, now),
            SheetBody::TrayMenu(body) => body.paint(painter, now),
            SheetBody::Mission(body) => body.paint(painter, now),
            // All its rows are marked.
            SheetBody::Kept(body) => body.tree_mut().paint(painter, now),
        }
    }

    /// The tree of a body whose marked tiles are painted one by one; a tray
    /// menu marks its header alone.
    pub(super) fn tree_mut(&mut self) -> Option<&mut Tree> {
        match self {
            SheetBody::Level(core) => Some(core.tree_mut()),
            SheetBody::Session(core) => Some(core.tree_mut()),
            SheetBody::Screenshot(core) => Some(core.tree_mut()),
            SheetBody::PhoneApps(core) => Some(core.tree_mut()),
            SheetBody::Storage(core) => Some(core.tree_mut()),
            SheetBody::Peripherals(core) => Some(core.tree_mut()),
            SheetBody::Page(body) => Some(&mut body.tree),
            SheetBody::Workspaces(body) => Some(&mut body.tree),
            SheetBody::TrayOverflow(body) => Some(&mut body.tree),
            SheetBody::Mission(body) => Some(body.tree_mut()),
            SheetBody::Kept(body) => Some(body.tree_mut()),
            SheetBody::TrayMenu(body) => body.tree_mut(),
        }
    }

    /// Whether the body, laid out, has text straight on the background.
    pub(super) fn writes_bare(&self, now: Instant) -> bool {
        self.tree().is_some_and(|tree| match self {
            SheetBody::Kept(_) => !tree.pieces(now).is_empty(),
            _ => has_bare(tree, now),
        })
    }

    /// Whether the body writes a header of its own over unmarked rows: an
    /// app's menu in its own window.
    #[must_use]
    pub fn headed(&self) -> bool {
        matches!(self, SheetBody::TrayMenu(body) if body.headed())
    }

    /// The unmarked rows of the body at `now`, top to bottom, the ones of the
    /// app's menu open in the hidden-apps list among them.
    pub(super) fn rows(&self, now: Instant) -> Vec<BodyRow> {
        let span = (0.0, self.size().0);
        let own = match self {
            SheetBody::TrayMenu(body) => body.pane_pieces(now),
            _ => self.tree().map(|tree| tree.pieces(now)),
        };
        let mut rows: Vec<BodyRow> = own
            .into_iter()
            .flatten()
            .map(|out| BodyRow { out, span })
            .collect();
        if let SheetBody::TrayOverflow(list) = self {
            let card = card_rows(&list.card, &list.tree, now);
            if let Some(first) = card.first() {
                let at = rows.partition_point(|row| row.out.rect.y < first.out.rect.y);
                rows.splice(at..at, card);
            }
        }
        rows
    }

    /// The body's tree; `None` for a body that has none yet (a tray menu
    /// still waiting for its app).
    #[must_use]
    pub fn tree(&self) -> Option<&Tree> {
        match self {
            SheetBody::Level(core) => Some(core.tree()),
            SheetBody::Session(core) => Some(core.tree()),
            SheetBody::Screenshot(core) => Some(core.tree()),
            SheetBody::PhoneApps(core) => Some(core.tree()),
            SheetBody::Storage(core) => Some(core.tree()),
            SheetBody::Peripherals(core) => Some(core.tree()),
            SheetBody::Page(body) => Some(&body.tree),
            SheetBody::Workspaces(body) => Some(&body.tree),
            SheetBody::TrayOverflow(body) => Some(&body.tree),
            SheetBody::TrayMenu(body) => body.tree(),
            SheetBody::Mission(body) => Some(body.tree()),
            SheetBody::Kept(body) => Some(body.tree()),
        }
    }

    /// How long until the body's nodes that move on their own want a frame
    /// ([`Tree::ambient_wait`]): its tree's, and a tray card's menu, whose
    /// cut labels run.
    #[must_use]
    pub fn ambient_wait(&self, now: Instant) -> Option<Duration> {
        let own = self.tree().and_then(|tree| tree.ambient_wait(now));
        let card = match self {
            SheetBody::TrayOverflow(body) => body
                .card
                .card()
                .and_then(MenuCard::pane_ref)
                .and_then(|pane| pane.tree().ambient_wait(now)),
            _ => None,
        };
        own.into_iter().chain(card).min()
    }

    /// Whether the body's own animations still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        match self {
            SheetBody::Level(core) => core.is_animating(now),
            SheetBody::Session(core) => core.is_animating(now),
            SheetBody::Screenshot(core) => core.is_animating(now),
            SheetBody::PhoneApps(core) => core.is_animating(now),
            SheetBody::Storage(core) => core.is_animating(now),
            SheetBody::Peripherals(core) => core.is_animating(now),
            SheetBody::Page(body) => body.tree.is_animating(now) || body.controls.is_animating(now),
            SheetBody::Workspaces(body) => body.is_animating(now),
            SheetBody::TrayOverflow(body) => body.is_animating(now),
            SheetBody::TrayMenu(body) => body.is_animating(now),
            SheetBody::Mission(body) => body.is_animating(now),
            SheetBody::Kept(body) => body.tree().is_animating(now),
        }
    }

    /// How long until something the body holds is due (a throttled send, a
    /// level held while its monitor settles).
    #[must_use]
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        match self {
            SheetBody::Level(core) => [core.throttle_wait(now), core.graph_wait(now)]
                .into_iter()
                .flatten()
                .min(),
            SheetBody::Storage(core) => core.wait(now),
            SheetBody::Session(core) => core.wait(now),
            SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The rect of the body's node `key`, in body coordinates (tests).
    #[cfg(test)]
    #[must_use]
    pub fn node_rect(&self, key: celestina_ui::Key) -> Option<celestina_paint::Rect> {
        match self {
            SheetBody::Level(core) => core.node_rect(key),
            SheetBody::Session(core) => core.node_rect(key),
            SheetBody::Screenshot(core) => core.node_rect(key),
            SheetBody::PhoneApps(core) => core.node_rect(key),
            SheetBody::Storage(core) => core.node_rect(key),
            SheetBody::Peripherals(core) => core.node_rect(key),
            SheetBody::Page(body) => body.tree.node_by_key(key).map(|id| body.tree.rect(id)),
            SheetBody::Workspaces(body) => body.tree.node_by_key(key).map(|id| body.tree.rect(id)),
            SheetBody::TrayOverflow(body) => {
                body.tree.node_by_key(key).map(|id| body.tree.rect(id))
            }
            SheetBody::TrayMenu(body) => body
                .tree()
                .and_then(|tree| tree.node_by_key(key).map(|id| tree.rect(id))),
            SheetBody::Mission(body) => {
                let tree = body.tree();
                tree.node_by_key(key).map(|id| tree.rect(id))
            }
            SheetBody::Kept(body) => {
                let tree = body.tree();
                tree.node_by_key(key).map(|id| tree.rect(id))
            }
        }
    }

    /// Whether Escape is the body's own (the session's confirmation card goes
    /// back to the list) rather than the sheet's close.
    #[must_use]
    pub fn takes_escape(&self) -> bool {
        match self {
            SheetBody::Level(_) => false,
            SheetBody::Session(core) => core.takes_escape(),
            SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Storage(_)
            | SheetBody::Peripherals(_) => false,
            SheetBody::TrayMenu(body) => body.depth() > 0,
            SheetBody::TrayOverflow(body) => body.takes_escape(),
            SheetBody::Workspaces(body) => body.takes_escape(),
            SheetBody::Page(_) | SheetBody::Kept(_) | SheetBody::Mission(_) => false,
        }
    }

    /// Whether the window's height follows the body's own motion at `now`
    /// (a tray card unfolding or folding): the window's rect is then the
    /// body's size frame by frame, with no resize morph of its own.
    #[must_use]
    pub fn follows_height(&self, now: Instant) -> bool {
        match self {
            SheetBody::TrayOverflow(body) => body.follows_height(now),
            SheetBody::Workspaces(body) => body.follows_height(now),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayMenu(_) => false,
        }
    }

    /// The tray menu the body holds, with whether the app has not answered:
    /// a bar icon's menu window, or the hidden-apps card.
    #[must_use]
    pub fn held_menu(&self) -> Option<(ItemId, bool)> {
        match self {
            SheetBody::TrayMenu(body) => Some((body.item().clone(), body.is_waiting())),
            SheetBody::TrayOverflow(body) => body.held_card(),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_) => None,
        }
    }

    /// Gives the tray menu of `item` the app's `tree` (and the shell's
    /// entry): the window opens to its size, the card unfolds, or the
    /// republish shows in place. `false` when the body holds no menu of
    /// `item`.
    pub fn arrive_menu(
        &mut self,
        item: &ItemId,
        theme: &Theme,
        tree: MenuTree,
        shell: Option<ShellEntry>,
        reduced: bool,
        now: Instant,
    ) -> bool {
        match self {
            SheetBody::TrayMenu(body) if body.item() == item => {
                body.arrive(theme, tree, shell, reduced, now);
                true
            }
            SheetBody::TrayOverflow(body) => {
                body.arrive_card(item, theme, tree, shell, reduced, now)
            }
            SheetBody::TrayMenu(_)
            | SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_) => false,
        }
    }

    /// The rect of the row that holds the keyboard focus, in body
    /// coordinates: only a tray menu knows it.
    #[must_use]
    pub fn focused_rect(&self) -> Option<Rect> {
        match self {
            SheetBody::TrayMenu(body) => body.focused_rect(),
            SheetBody::TrayOverflow(body) => body.focused_rect(),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_) => None,
        }
    }

    /// The page the body shows, when it is an Island page.
    #[must_use]
    pub fn page(&self) -> Option<PageId> {
        match self {
            SheetBody::Page(body) => Some(body.page),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The page body, when it is one.
    #[must_use]
    pub fn page_body(&self) -> Option<&PageBody> {
        match self {
            SheetBody::Page(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The page body, when it is one.
    pub fn page_body_mut(&mut self) -> Option<&mut PageBody> {
        match self {
            SheetBody::Page(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The workspaces body, when it is one.
    pub fn workspaces_body_mut(&mut self) -> Option<&mut WorkspacesBody> {
        match self {
            SheetBody::Workspaces(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The body as a holder of window pictures, when it draws them
    /// (mission control; the workspaces list from CEL-D-027 Task 5).
    #[must_use]
    pub fn shot_holder(&self) -> Option<&dyn ShotHolder> {
        match self {
            SheetBody::Mission(body) => Some(body.as_ref()),
            SheetBody::Workspaces(body) => Some(body.as_ref()),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Kept(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The body as a holder of window pictures, when it draws them.
    pub fn shot_holder_mut(&mut self) -> Option<&mut dyn ShotHolder> {
        match self {
            SheetBody::Mission(body) => Some(body.as_mut()),
            SheetBody::Workspaces(body) => Some(body.as_mut()),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Kept(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The mission control body, when it is one.
    pub fn mission_body_mut(&mut self) -> Option<&mut MissionBody> {
        match self {
            SheetBody::Mission(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Kept(_)
            | SheetBody::Workspaces(_)
            | SheetBody::TrayOverflow(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The tray overflow body, when it is one.
    pub fn tray_overflow_body_mut(&mut self) -> Option<&mut TrayOverflowBody> {
        match self {
            SheetBody::TrayOverflow(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayMenu(_) => None,
        }
    }

    /// The tray menu body, when it is one.
    pub fn tray_menu_body_mut(&mut self) -> Option<&mut TrayMenuBody> {
        match self {
            SheetBody::TrayMenu(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_) => None,
        }
    }

    /// The tray menu body, when it is one.
    #[must_use]
    pub fn tray_menu_body(&self) -> Option<&TrayMenuBody> {
        match self {
            SheetBody::TrayMenu(body) => Some(body),
            SheetBody::Level(_)
            | SheetBody::Session(_)
            | SheetBody::Screenshot(_)
            | SheetBody::PhoneApps(_)
            | SheetBody::Peripherals(_)
            | SheetBody::Storage(_)
            | SheetBody::Page(_)
            | SheetBody::Workspaces(_)
            | SheetBody::Kept(_)
            | SheetBody::Mission(_)
            | SheetBody::TrayOverflow(_) => None,
        }
    }

    /// Whether the body waits for what it will show (a tray menu the app
    /// has not answered): its window holds as a drop until it arrives.
    #[must_use]
    pub fn is_waiting(&self) -> bool {
        matches!(self, SheetBody::TrayMenu(body) if body.is_waiting())
    }

    /// Keeps `h` as the height of a waiting tray menu: the window it takes
    /// over stays at it until the app answers.
    pub fn hold_height(&mut self, h: f32) {
        if let SheetBody::TrayMenu(body) = self {
            body.hold_height(h);
        }
    }

    /// Whether the body waits and keeps the height of the window it took
    /// over.
    #[must_use]
    pub fn holds_height(&self) -> bool {
        matches!(self, SheetBody::TrayMenu(body) if body.holds_height())
    }

    /// Whether the body is the volume's or brightness' level card.
    #[must_use]
    pub fn is_level(&self) -> bool {
        matches!(self, SheetBody::Level(_))
    }

    /// Handles `ev` (already in body coordinates). Names are cut with
    /// `measure`, in hand for this call only.
    pub fn input(
        &mut self,
        ev: &InputEvent,
        now: Instant,
        measure: &mut Measure<'_>,
    ) -> BodyOutcome {
        match self {
            SheetBody::Level(core) => {
                let style = core.name_style();
                let mut fit = |name: &str, width: f32| {
                    fit_middle(name, width, |text| measure(text, &style, None).0)
                };
                match core.input(ev, now, &mut fit) {
                    Outcome::Close => BodyOutcome::Close,
                    Outcome::Keep { changed } => BodyOutcome::Keep { changed },
                }
            }
            SheetBody::Session(core) => match core.input(ev, now, &mut SessionGauge(measure)) {
                session_menu::Outcome::Close(Some(action)) => BodyOutcome::Session(action),
                session_menu::Outcome::Close(None) => BodyOutcome::Close,
                session_menu::Outcome::UpdatesOpened => BodyOutcome::UpdatesOpened,
                session_menu::Outcome::UpdatesRetry => BodyOutcome::UpdatesRetry,
                session_menu::Outcome::UpdateInTerminal => BodyOutcome::UpdateInTerminal,
                session_menu::Outcome::UpdateFlatpakInTerminal => {
                    BodyOutcome::UpdateFlatpakInTerminal
                }
                session_menu::Outcome::Keep { changed } => BodyOutcome::Keep { changed },
            },
            SheetBody::PhoneApps(core) => match core.input(ev, now) {
                apps_menu::Outcome::Close(Some(action)) => BodyOutcome::Phone(action),
                apps_menu::Outcome::Close(None) => BodyOutcome::Close,
                apps_menu::Outcome::Keep { changed } => BodyOutcome::Keep { changed },
            },
            SheetBody::Screenshot(core) => match core.input(ev, now) {
                screenshot::Outcome::Close(Some(action)) => BodyOutcome::Capture(action),
                screenshot::Outcome::Close(None) => BodyOutcome::Close,
                screenshot::Outcome::Keep { changed } => BodyOutcome::Keep { changed },
            },
            SheetBody::Peripherals(core) => match core.input(ev, now) {
                peripherals_view::Outcome::Action(action) => BodyOutcome::Peripherals(action),
                peripherals_view::Outcome::Close => BodyOutcome::Close,
                peripherals_view::Outcome::Keep { changed } => BodyOutcome::Keep { changed },
            },
            SheetBody::Storage(core) => match core.input(ev, now) {
                storage_view::Outcome::Action(action) => BodyOutcome::Storage(action),
                storage_view::Outcome::Close => BodyOutcome::Close,
                storage_view::Outcome::Keep { changed } => BodyOutcome::Keep { changed },
            },
            SheetBody::Page(body) => body.input(ev, now),
            SheetBody::Workspaces(body) => body.input(ev, now),
            SheetBody::TrayOverflow(body) => body.input(ev, now),
            SheetBody::TrayMenu(body) => body.input(ev, now),
            SheetBody::Mission(body) => body.input(ev, now),
            SheetBody::Kept(body) => body.input(ev, now),
        }
    }

    /// Takes in a new theme and the app's newest readings, sends what is due
    /// and says whether the look changed. Names are cut with `measure`.
    pub fn sync(&mut self, theme: &Theme, now: Instant, measure: &mut Measure<'_>) -> bool {
        match self {
            SheetBody::Level(core) => {
                core.cut_monitors(theme, now, |name, width, weight: Weight| {
                    let style = text_style(theme.type_scale.body, weight, false, Role::TextHi);
                    fit_middle(name, width, |text| measure(text, &style, None).0)
                });
                let style = text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi);
                let changed = core.sync(theme, now, |name, width| {
                    fit_middle(name, width, |text| measure(text, &style, None).0)
                });
                core.flush(now, false);
                changed
            }
            SheetBody::Session(core) => {
                let mut gauge = SessionGauge(measure);
                let themed = core.set_theme(theme, now, &mut gauge);
                let turned = core.tick(now);
                let cut = core.fit_rows(now, &mut gauge);
                themed || turned || cut
            }
            SheetBody::Screenshot(core) => core.set_theme(theme, now),
            SheetBody::PhoneApps(core) => core.set_theme(theme, now),
            SheetBody::Storage(core) => core.sync(theme, now, measure),
            SheetBody::Peripherals(core) => core.sync(theme, now),
            SheetBody::Page(body) => body.set_theme(theme),
            SheetBody::Workspaces(body) => body.sync(theme, now, measure),
            SheetBody::TrayOverflow(body) => body.sync(theme, now, measure),
            SheetBody::TrayMenu(body) => body.sync(theme, now, measure),
            SheetBody::Kept(body) => body.set_theme(theme, now),
            SheetBody::Mission(body) => {
                let themed = body.set_theme(theme, now);
                let fitted = body.fit(now, measure);
                themed || fitted
            }
        }
    }
}

#[cfg(test)]
mod workspaces_tests {
    use celestina_paint::{PixmapId, TextStyle};
    use celestina_wayland::Modifiers;

    use super::*;
    use crate::{
        island::{pages::activity::MAX_TITLE_GRAPHEMES, workspaces::Row},
        tray::card::{blur_level, row_opacity},
    };

    const ESCAPE: u32 = 0xff1b;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn mwin(id: u64, title: &str, size: (i32, i32), focused: bool) -> MissionWindow {
        MissionWindow {
            id,
            title: title.to_owned(),
            icon: None,
            focused,
            size,
        }
    }

    fn three() -> Vec<MissionWindow> {
        vec![
            mwin(10, "one", (1600, 1000), true),
            mwin(11, "two", (800, 1000), false),
            mwin(12, "three", (1200, 700), false),
        ]
    }

    fn body_of(reduced: bool, now: Instant) -> WorkspacesBody {
        let rows: Vec<Row> = (1..=6)
            .map(|i| Row {
                id: i,
                text: i.to_string(),
                idx: i as u8,
                named: false,
                active: i == 1,
                columns: 0,
            })
            .collect();
        let view = workspaces::workspaces_view(&Theme::dark(), &rows, &[], None);
        let mut body = WorkspacesBody::new(&Theme::dark(), reduced, view, (1..=6).collect(), now);
        lay(&mut body);
        body
    }

    /// 7 px per char, 16 px tall.
    fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn lay(body: &mut WorkspacesBody) {
        body.layout(&mut |tree, size| tree.layout_measured(size, measure));
    }

    fn escape() -> InputEvent {
        InputEvent::Key {
            keysym: ESCAPE,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        }
    }

    fn centre(body: &WorkspacesBody, key: Key) -> (f32, f32) {
        let r = body.tree.rect(body.tree.node_by_key(key).expect("node"));
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    fn click(body: &mut WorkspacesBody, (x, y): (f32, f32), now: Instant) -> BodyOutcome {
        let button = celestina_ui::BTN_LEFT;
        body.input(
            &InputEvent::PointerPress {
                x,
                y,
                button,
                serial: 1,
            },
            now,
        );
        body.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button,
                serial: 2,
            },
            now,
        )
    }

    #[test]
    fn an_empty_workspace_does_not_unfold() {
        let now = Instant::now();
        let mut body = body_of(false, now);
        assert!(!body.unfold(2, Vec::new(), false, now));
        assert_eq!(body.unfolded(), None);
        assert!(!body.unfold(99, three(), false, now), "not in the list");
        assert_eq!(body.unfolded(), None);
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
    }

    #[test]
    fn unfolding_another_row_folds_the_first() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        assert!(body.unfold(2, three(), true, now));
        assert_eq!(body.unfolded(), Some(2));
        assert!(body.unfold(4, vec![mwin(40, "x", (100, 100), false)], true, now));
        assert_eq!(body.unfolded(), Some(4));
        assert_eq!(body.places().len(), 1);
        assert_eq!(body.places()[0].window, 40);
        // Without reduced motion: the first card goes at once, the second
        // springs from nothing inside a list that keeps its size.
        let mut body = body_of(false, now);
        body.unfold(2, three(), false, now);
        let later = now + ms(400);
        body.refresh(later);
        assert!(body.unfold(4, three(), false, later));
        assert_eq!(body.unfolded(), Some(4));
        assert_eq!(body.unfold.height(later), 0.0, "springs from nothing");
        assert!(body.unfold.moving(later + ms(10)));
        assert_eq!(body.size, (780.0, 638.0), "the list does not collapse");
    }

    #[test]
    fn switching_to_a_lower_row_never_draws_a_row_over_the_pressed_one() {
        let t0 = Instant::now();
        let theme = Theme::dark();
        let mut body = body_of(false, t0);
        body.unfold(2, three(), false, t0);
        let t1 = t0 + ms(400);
        body.sync(&theme, t1, &mut measure);
        lay(&mut body);
        body.sync(&theme, t1 + ms(400), &mut measure);
        lay(&mut body);
        let t2 = t1 + ms(800);
        assert!(body.unfold(4, three(), false, t2));
        lay(&mut body);
        for at in [0, 16, 50, 100, 200, 300] {
            let t = t2 + ms(at);
            body.sync(&theme, t, &mut measure);
            lay(&mut body);
            let ys: Vec<f32> = (1..=6)
                .map(|id| {
                    let node = body.tree.node_by_key(workspaces::row_key(id)).expect("row");
                    body.tree.painted_rect(node, t).y
                })
                .collect();
            // Row 4 is the pressed one: the row under it clears its card.
            let card = body.card_h(t).map_or(0.0, |h| workspaces::CARD_GAP + h);
            assert!(
                ys[4] - ys[3] >= Theme::dark().row_height + card - 0.5,
                "{at} ms: no row is drawn over the new card ({card}): {ys:?}"
            );
            assert!(
                ys.windows(2)
                    .all(|w| w[1] - w[0] >= Theme::dark().row_height - 0.5),
                "{at} ms: the rows keep their order and room: {ys:?}"
            );
        }
    }

    #[test]
    fn switching_rows_keeps_the_list_wide_while_the_new_card_springs() {
        let t0 = Instant::now();
        let theme = Theme::dark();
        let mut body = body_of(false, t0);
        body.unfold(2, three(), false, t0);
        let t1 = t0 + ms(400);
        body.sync(&theme, t1, &mut measure);
        assert_eq!(body.size, (780.0, 638.0));
        assert!(body.unfold(4, three(), false, t1));
        for at in [0, 16, 50, 100, 200, 349] {
            let t = t1 + ms(at);
            body.sync(&theme, t, &mut measure);
            lay(&mut body);
            assert_eq!(body.size.0, 780.0, "{at} ms: {:?}", body.size);
            assert!(body.size.1 >= 638.0, "{at} ms: {:?}", body.size);
            let list = body
                .tree
                .rect(body.tree.node_by_key(workspaces::list_key()).expect("list"));
            assert_eq!(list.w, 780.0, "{at} ms: the rows keep the width");
        }
        let t = t1 + ms(500);
        body.sync(&theme, t, &mut measure);
        assert_eq!(body.size, (780.0, 638.0));
        // A row late in its fold, unfolded again: the list grows from where
        // it is, with no jump to the full size.
        let t2 = t + ms(100);
        assert!(body.fold(t2));
        let t3 = t2 + ms(300);
        body.sync(&theme, t3, &mut measure);
        let before = body.size;
        assert!(before.0 < 780.0, "the fold narrows: {before:?}");
        assert!(body.unfold(4, three(), false, t3));
        body.sync(&theme, t3 + ms(16), &mut measure);
        assert!(
            body.size.0 >= before.0 && body.size.0 < 700.0,
            "no collapse, no jump: {before:?} -> {:?}",
            body.size
        );
        body.sync(&theme, t3 + ms(400), &mut measure);
        assert_eq!(body.size, (780.0, 638.0));
        let t2 = t3 + ms(400);
        assert!(body.unfold(2, three(), false, t2 + ms(100)));
        body.sync(&theme, t2 + ms(116), &mut measure);
        assert_eq!(body.size.0, 780.0, "a switch from a landed row stays wide");
        // A fold during the switch lets the list narrow with it.
        assert!(body.fold(t2 + ms(150)));
        body.sync(&theme, t2 + ms(166), &mut measure);
        assert!(body.size.0 < 780.0, "narrows at once: {:?}", body.size);
        body.sync(&theme, t2 + ms(600), &mut measure);
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
    }

    #[test]
    fn the_other_rows_blur_by_distance_and_sharpen_on_fold() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        assert!(body.unfold(3, three(), true, now));
        for pos in 0usize..6 {
            let d = pos.abs_diff(2);
            assert_eq!(
                body.blur_of(pos, now),
                (blur_level(d), row_opacity(d)),
                "row {pos}"
            );
        }
        assert!(body.fold(now));
        for pos in 0..6 {
            assert_eq!(body.blur_of(pos, now), (0.0, 1.0), "row {pos}");
        }
    }

    #[test]
    fn the_size_follows_the_unfold_frame_by_frame() {
        let t0 = Instant::now();
        let mut body = body_of(false, t0);
        let theme = Theme::dark();
        body.unfold(1, three(), false, t0);
        body.sync(&theme, t0, &mut measure);
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
        assert_eq!(body.size.0, 240.0);
        body.sync(&theme, t0 + ms(100), &mut measure);
        assert!(body.size.0 > 240.0 && body.size.1 > workspaces::list_size(&Theme::dark(), 6).1);
        assert!(body.follows_height(t0 + ms(100)));
        body.sync(&theme, t0 + ms(350), &mut measure);
        assert_eq!(body.size, body.target_size());
        assert_eq!(body.size, (780.0, 638.0));
        body.sync(&theme, t0 + ms(500), &mut measure);
        assert!(!body.follows_height(t0 + ms(500)));
        // The fold goes back to the list's own size.
        let t1 = t0 + ms(600);
        assert!(body.fold(t1));
        assert!(body.is_animating(t1 + ms(10)));
        assert_eq!(body.target_size(), workspaces::list_size(&Theme::dark(), 6));
        body.sync(&theme, t1 + ms(400), &mut measure);
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
        assert!(body.open.is_none());
        assert!(!body.is_animating(t1 + ms(700)));
    }

    #[test]
    fn reduced_motion_unfolds_at_once() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        body.unfold(1, three(), true, now);
        assert_eq!(body.size, (780.0, 638.0));
        assert_eq!(body.size, body.target_size());
        assert!(ShotHolder::ready(&body, now));
        assert!(body.fold(now));
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
        assert!(body.open.is_none());
    }

    #[test]
    fn escape_folds_first_then_closes() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        assert!(!body.takes_escape());
        body.unfold(1, three(), true, now);
        assert!(body.takes_escape());
        assert_eq!(
            body.input(&escape(), now),
            BodyOutcome::Keep { changed: true }
        );
        assert_eq!(body.unfolded(), None);
        assert!(!body.takes_escape());
        assert_eq!(body.input(&escape(), now), BodyOutcome::Close);
    }

    #[test]
    fn a_click_on_a_picture_focuses_its_window() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        body.unfold(1, three(), true, now);
        lay(&mut body);
        // The tiles fade in, as every node a view adds does.
        let later = now + ms(300);
        let at = centre(&body, workspaces::picture_key(11));
        assert_eq!(click(&mut body, at, later), BodyOutcome::FocusWindow(11));
        let header = centre(&body, workspaces::row_key(2));
        assert_eq!(
            click(&mut body, header, later),
            BodyOutcome::FocusWorkspace(2)
        );
    }

    #[test]
    fn the_last_window_gone_folds_the_row() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        body.unfold(1, three(), true, now);
        body.apply_unfolded(Vec::new(), now);
        assert_eq!(body.unfolded(), None);
        assert!(body.open.is_none());
        assert_eq!(body.size, workspaces::list_size(&Theme::dark(), 6));
    }

    #[test]
    fn windows_update_in_place() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        let mut windows = three();
        windows[0].title = "abcdefghij".repeat(4);
        body.unfold(1, windows.clone(), true, now);
        body.fit(now, &mut measure);
        let cut = body.open.as_ref().map(|o| o.titles.clone()).expect("open");
        assert_eq!(body.places().len(), 3);
        windows.push(mwin(13, "four", (1600, 1000), false));
        body.apply_unfolded(windows, now);
        assert_eq!(body.places().len(), 4);
        let ys: std::collections::BTreeSet<i32> = body
            .places()
            .iter()
            .map(|p| p.rect.y as i32 / 100)
            .collect();
        assert!(ys.len() >= 2, "two lines: {ys:?}");
        let titles = body.open.as_ref().map(|o| o.titles.clone()).expect("open");
        assert_eq!(&titles[..3], &cut[..], "the others keep their cut");
        assert_eq!(titles[3], "four");
        let (_, count) = (0, body.open.as_ref().map(|o| o.windows.len()));
        assert_eq!(count, Some(4));
    }

    #[test]
    fn the_reveal_is_the_open_item_until_it_lands() {
        let t0 = Instant::now();
        let mut body = body_of(false, t0);
        body.unfold(3, three(), false, t0);
        let want = workspaces::item_origin(&Theme::dark(), 2);
        for at in [0, 63, 219] {
            let r = body.take_reveal(t0 + ms(at)).expect("moving");
            assert_eq!((r.x, r.y, r.h), (want.0, want.1, 40.0 + 4.0 + 330.0));
        }
        assert!(body.take_reveal(t0 + ms(250)).is_some(), "once at landing");
        assert_eq!(body.take_reveal(t0 + ms(282)), None);
        let mut calm = body_of(false, t0);
        assert_eq!(calm.take_reveal(t0), None);
    }

    #[test]
    fn pictures_are_wished_once_landed_in_device_pixels() {
        let t0 = Instant::now();
        let mut body = body_of(false, t0);
        assert!(!ShotHolder::ready(&body, t0));
        assert!(ShotHolder::wishes(&body, 1.5).is_empty());
        body.unfold(1, three(), false, t0);
        assert!(!ShotHolder::ready(&body, t0 + ms(63)));
        assert!(!ShotHolder::ready(&body, t0 + ms(219)));
        assert!(ShotHolder::ready(&body, t0 + ms(250)));
        let wishes = ShotHolder::wishes(&body, 1.5);
        let want: Vec<(u64, (u32, u32))> = body
            .places()
            .iter()
            .map(|p| {
                (
                    p.window,
                    (
                        (p.rect.w * 1.5).ceil() as u32,
                        (p.rect.h * 1.5).ceil() as u32,
                    ),
                )
            })
            .collect();
        let got: Vec<(u64, (u32, u32))> = wishes.iter().map(|w| (w.window, w.tile)).collect();
        assert_eq!(got, want);
        assert_eq!(got.len(), 3);
        // A non-positive ratio counts as 1.
        assert_eq!(
            ShotHolder::wishes(&body, f32::NAN)[0].tile.0,
            body.places()[0].rect.w.ceil() as u32
        );
    }

    #[test]
    fn pictures_stay_across_folds_and_go_with_their_window() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        body.unfold(1, three(), true, now);
        let shot = Shot {
            id: PixmapId(3),
            size: (8, 8),
        };
        assert!(ShotHolder::set_shot(&mut body, 11, shot, now));
        assert!(!ShotHolder::set_shot(&mut body, 99, shot, now), "no tile");
        body.fold(now);
        assert!(ShotHolder::take_gone_shots(&mut body, now).is_empty());
        body.unfold(1, three(), true, now);
        assert!(body.shots.contains_key(&11), "kept across the fold");
        let rest: Vec<MissionWindow> = three().into_iter().filter(|w| w.id != 11).collect();
        body.apply_unfolded(rest, now);
        let later = now + ms(1000);
        body.refresh(later);
        assert_eq!(ShotHolder::take_gone_shots(&mut body, later), [11]);
        assert!(body.shots.is_empty());
    }

    #[test]
    fn a_hostile_title_is_cut_and_bounded() {
        let now = Instant::now();
        let mut body = body_of(true, now);
        let huge = "x".repeat(5 * 1024 * 1024);
        body.unfold(
            1,
            vec![
                mwin(10, &huge, (0, 0), true),
                mwin(11, "", (i32::MAX, 1), false),
                mwin(12, "ok", (-5, 10), false),
            ],
            true,
            now,
        );
        let titles = body.open.as_ref().map(|o| o.titles.clone()).expect("open");
        assert!(titles[0].chars().count() <= MAX_TITLE_GRAPHEMES);
        assert!(body.fit(now, &mut measure));
        let titles = body.open.as_ref().map(|o| o.titles.clone()).expect("open");
        let pill = |i: usize| {
            body.places()[i].rect.w
                - 2.0 * workspaces::PILL_PAD
                - workspaces::PILL_ICON
                - workspaces::PILL_ICON_GAP
        };
        assert!(7.0 * titles[0].chars().count() as f32 <= pill(0).max(7.0));
        assert!(body
            .places()
            .iter()
            .all(|p| p.rect.x.is_finite() && p.rect.w.is_finite() && p.rect.w >= 0.0));
        let view = body.shown_view(now);
        // The whole title would be 5 MB of it.
        assert!(format!("{view:?}").len() < 400_000);
    }
}
