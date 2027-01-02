//! The session menu (CEL-I-006), a body of the Session capsule's sheet
//! (CEL-D-003). The lock and suspend rows choose at once; the log-out, reboot
//! and power-off rows swap their row for a danger card that asks first, and
//! the body grows (the sheet grows down with it).
//!
//! The body does not act: a choice comes out as [`Outcome::Close`] and the
//! Island posts it as one action; no popup grab is held, so the lock maps
//! over the closing sheet. Escape on the card goes back to the list, Escape
//! on the list closes the sheet. Nothing here stores a measure: the wrapped
//! question is measured with the caller's, in hand for the call.
//!
//! While updates wait (CEL-I-043) the list has a first row for them; it
//! opens a step in the same sheet, 420 px wide, with the pending packages,
//! filter chips when more than one origin has updates, a button that checks
//! again and the buttons that update in the terminal (CEL-I-053). The app
//! owns the pending list: the core only reads the snapshot it was given. The
//! rows' names and versions are cut to their column with the measure the
//! sheet passes ([`Gauge`]), cached until the snapshot changes.

mod view;

use std::time::Instant;

use celestina_app::{ControlSurface, SurfaceLook};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_shell::{session::PowerAction, updates::Snapshot};
use celestina_ui::{
    fit_end, fit_middle, Highlight, Interaction, Key, Scroll, Tree, UiEvent, AMBIENT_FRAME,
};
use celestina_wayland::InputEvent;

pub use view::{
    ask_key, back_key, cancel_key, chip_key, chips_key, confirm_key, confirm_size, divider_key,
    do_key, flatpak_key, list_key, list_size, menu_key, package_key, question_width, recheck_key,
    retry_key, row_kind, spinner_key, terminal_key, updates_row_extra, updates_row_key,
    updates_size, view, Filter, RowKind, LIST_CAP,
};
use view::{step_size_of, view_over, Cut, Cuts, UpdatesCx};

use crate::{
    command::Verb,
    copy,
    island::{text_scale_of, view::text_style},
    launcher::lookup::turned,
    popup_input::menu_events,
};

/// The menu's width, logical px.
pub const MENU_W: f32 = crate::widths::MENU_SHORT;
/// The updates step's width, logical px.
pub const UPDATES_W: f32 = crate::widths::SHEET_WIDE;

/// Seconds since the Unix epoch; zero before it.
pub(crate) fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// What a row asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAction {
    Lock,
    Suspend,
    LogOut,
    Reboot,
    PowerOff,
}

impl SessionAction {
    /// The rows, top to bottom.
    pub const ROWS: [SessionAction; 5] = [
        SessionAction::Lock,
        SessionAction::Suspend,
        SessionAction::LogOut,
        SessionAction::Reboot,
        SessionAction::PowerOff,
    ];

    /// Whether the row asks before it acts.
    #[must_use]
    pub fn needs_confirm(self) -> bool {
        matches!(
            self,
            SessionAction::LogOut | SessionAction::Reboot | SessionAction::PowerOff
        )
    }

    /// The command the app makes. Suspend is lock-and-suspend: the plain
    /// suspend verb is refused by design.
    #[must_use]
    pub fn verb(self) -> Verb {
        match self {
            SessionAction::Lock => Verb::Lock,
            SessionAction::Suspend => Verb::LockAndSuspend,
            SessionAction::LogOut => Verb::Session(PowerAction::LogOut),
            SessionAction::Reboot => Verb::Session(PowerAction::Reboot),
            SessionAction::PowerOff => Verb::Session(PowerAction::PowerOff),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            SessionAction::Lock => "lock",
            SessionAction::Suspend => "moon",
            SessionAction::LogOut => "log-out",
            SessionAction::Reboot => "rotate-ccw",
            SessionAction::PowerOff => "power",
        }
    }

    fn label(self) -> &'static str {
        match self {
            SessionAction::Lock => copy::SESSION_LOCK,
            SessionAction::Suspend => copy::SESSION_SUSPEND,
            SessionAction::LogOut => copy::SESSION_LOG_OUT,
            SessionAction::Reboot => copy::SESSION_REBOOT,
            SessionAction::PowerOff => copy::SESSION_POWER_OFF,
        }
    }

    /// The question a dangerous row asks.
    fn ask(self) -> Option<&'static str> {
        match self {
            SessionAction::LogOut => Some(copy::SESSION_ASK_LOG_OUT),
            SessionAction::Reboot => Some(copy::SESSION_ASK_REBOOT),
            SessionAction::PowerOff => Some(copy::SESSION_ASK_POWER_OFF),
            SessionAction::Lock | SessionAction::Suspend => None,
        }
    }

    /// The row's node key.
    #[must_use]
    pub fn key(self) -> Key {
        Key::named(match self {
            SessionAction::Lock => "session-lock",
            SessionAction::Suspend => "session-suspend",
            SessionAction::LogOut => "session-log-out",
            SessionAction::Reboot => "session-reboot",
            SessionAction::PowerOff => "session-power-off",
        })
    }

    fn of_key(key: Key) -> Option<SessionAction> {
        SessionAction::ROWS.into_iter().find(|a| a.key() == key)
    }
}

/// What the menu shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    List,
    /// This dangerous row is a confirmation card.
    Confirm(SessionAction),
    /// The step that lists the pending updates (CEL-I-043).
    Updates,
}

/// What the menu does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stays open; `changed` when its look did (a frame is due).
    Keep { changed: bool },
    /// Closes, with the chosen action if one was chosen.
    Close(Option<SessionAction>),
    /// The updates step opened: the app is asked for a check (a frame is
    /// due).
    UpdatesOpened,
    /// The error panel's Reintentar: the app is asked to check again.
    UpdatesRetry,
    /// The system button: the sheet closes and the app opens the terminal
    /// to update the repositories and the AUR.
    UpdateInTerminal,
    /// The Flatpak button: the sheet closes and the app opens the terminal
    /// to update Flatpak.
    UpdateFlatpakInTerminal,
}

/// What the menu measures with, in hand for one call.
pub trait Gauge {
    /// The height of a question wrapped at `width`: `(text, font size,
    /// width)`.
    fn question(&mut self, text: &str, size: f32, width: f32) -> f32;

    /// The width of `text` on one line in `style`; `None` for a gauge that
    /// measures only questions (the rows' texts then stay whole and clipped).
    fn line(&mut self, _text: &str, _style: &TextStyle) -> Option<f32> {
        None
    }
}

/// A closure `(text, font size, width)` to a question's height is a gauge
/// that cannot measure a line.
impl<F: FnMut(&str, f32, f32) -> f32> Gauge for F {
    fn question(&mut self, text: &str, size: f32, width: f32) -> f32 {
        self(text, size, width)
    }
}

/// The measure the menu takes.
pub type Fit<'f> = dyn Gauge + 'f;

/// The menu without its painter.
pub struct SessionCore {
    theme: Theme,
    mode: Mode,
    /// The wrapped question's height in the current mode.
    question_h: f32,
    tree: Tree,
    input: Interaction,
    /// The pending updates as the app last said them.
    updates: Snapshot,
    /// How far the step's list is scrolled.
    scroll: Scroll,
    /// The wall clock the ages in the view were read at.
    now_unix: u64,
    /// Whether the step shows its motion at rest (reduced motion).
    reduced: bool,
    /// The step's filter as chosen; the view shows [`view::effective`] of it.
    filter: Filter,
    /// The updates worker is running a check.
    checking: bool,
    /// When the spinner began to turn, while a check runs.
    spinning_since: Option<Instant>,
    /// The spinner's angle in the view, degrees.
    angle: f32,
    /// The rows' texts cut to their column.
    cuts: Cuts,
    /// The controls of the step (the back button), built over `tree`.
    controls: ControlSurface,
    /// A control moved at the last tick: the view is built once more.
    settling: bool,
    /// The highlight the view was last built over.
    lit: Highlight,
}

impl std::fmt::Debug for SessionCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionCore")
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl SessionCore {
    /// The list menu in `theme`, with the pending `updates`.
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool, now: Instant, updates: &Snapshot) -> SessionCore {
        let mut core = SessionCore {
            theme: theme.clone(),
            mode: Mode::List,
            question_h: 0.0,
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
            updates: updates.clone(),
            scroll: Scroll::default(),
            now_unix: unix_now(),
            reduced,
            filter: Filter::All,
            checking: false,
            spinning_since: None,
            angle: 0.0,
            cuts: Cuts::default(),
            controls: ControlSurface::new(),
            settling: false,
            lit: Highlight::default(),
        };
        core.apply(now);
        core
    }

    /// The filter the step shows.
    #[must_use]
    pub fn filter(&self) -> Filter {
        view::effective(&self.updates, self.filter)
    }

    /// How many rows the step lists under its filter.
    fn shown_len(&self) -> usize {
        view::shown_rows(&self.updates, self.filter()).len()
    }

    /// The size the menu has now, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        let extra = updates_row_extra(&self.theme, &self.updates);
        match self.mode {
            Mode::List => {
                let (w, h) = list_size(&self.theme);
                (w, h + extra)
            }
            Mode::Confirm(_) => {
                let (w, h) = confirm_size(&self.theme, self.question_h);
                (w, h + extra)
            }
            Mode::Updates => step_size_of(&self.theme, &self.updates, self.filter),
        }
    }

    /// The view of the mode in the state the core holds, at `now`.
    fn build(&self, now: Instant) -> celestina_ui::View {
        let cx = UpdatesCx {
            snapshot: &self.updates,
            now_unix: self.now_unix,
            scroll: self.scroll.offset(),
            filter: self.filter,
            checking: self.checking,
            angle: self.angle,
            cuts: Some(&self.cuts),
        };
        let look = SurfaceLook {
            theme: &self.theme,
            size: self.size(),
            text_scale: text_scale_of(&self.theme),
            reduced_motion: self.reduced,
        };
        self.controls.build(&look, &self.tree, now, |controls| {
            view_over(controls, self.mode, self.question_h, &cx)
        })
    }

    /// Builds the view of the mode and gives it to the tree.
    fn apply(&mut self, now: Instant) {
        self.now_unix = unix_now();
        let (rows, window) = (
            self.shown_len(),
            view::list_height(&self.theme, self.shown_len(), self.updates.has_error()),
        );
        self.scroll
            .set_extent(rows as f32 * self.theme.row_height, window);
        let v = self.build(now);
        self.tree.apply(v, now);
        self.lit = self.tree.highlight();
    }

    fn show(&mut self, mode: Mode, now: Instant, fit: &mut Fit<'_>) {
        self.mode = mode;
        self.question_h = match mode.action().and_then(SessionAction::ask) {
            Some(ask) => fit.question(ask, self.theme.type_scale.body, question_width(&self.theme)),
            None => 0.0,
        };
        self.apply(now);
        self.fit_rows(now, fit);
    }

    /// Takes in the pending updates the app last said; whether the look
    /// changed. A step whose list is gone (nothing pending, or no failure to
    /// say) goes back to the list.
    pub fn set_updates(&mut self, snapshot: &Snapshot, now: Instant) -> bool {
        if *snapshot == self.updates {
            return false;
        }
        self.updates = snapshot.clone();
        // The cuts are of the old list.
        self.cuts.clear();
        // A filter whose origin emptied is the whole list again, from the top.
        if self.filter != view::effective(&self.updates, self.filter) {
            self.filter = Filter::All;
            self.scroll = Scroll::default();
        }
        let left = self.mode == Mode::Updates && row_kind(&self.updates).is_none();
        let had_focus = self.tree.highlight().focused.is_some();
        if left {
            self.mode = Mode::List;
        }
        self.apply(now);
        if left && had_focus {
            // The step's buttons are gone: the keyboard goes to a row that
            // exists. A pointer user gets no ring.
            self.input
                .focus_key(&mut self.tree, SessionAction::ROWS[0].key());
        } else if had_focus && self.mode == Mode::Updates && self.tree.highlight().focused.is_none()
        {
            // A chip or the footer's other button is gone with its origin.
            self.input.focus_key(&mut self.tree, back_key());
        }
        true
    }

    /// Takes in whether the updates worker is running a check; whether the
    /// look changed (the spinner and the recheck button follow it).
    pub fn set_checking(&mut self, checking: bool, now: Instant) -> bool {
        if checking == self.checking {
            return false;
        }
        self.checking = checking;
        self.spinning_since = checking.then_some(now);
        self.angle = 0.0;
        if self.mode != Mode::Updates {
            return false;
        }
        self.apply(now);
        true
    }

    /// The spinner's angle at `now`, in degrees: it turns in steps (so a frame
    /// in the same step builds nothing new), is never wrapped to a turn (the
    /// tree turns the node on a spring toward each angle) and stays at 0
    /// under reduced motion.
    fn angle_at(&self, now: Instant) -> f32 {
        let Some(since) = self.spinning_since.filter(|_| !self.reduced) else {
            return 0.0;
        };
        turned(now.saturating_duration_since(since))
    }

    /// Moves the spinner and the step's controls to `now`; whether the view
    /// was built again.
    pub fn tick(&mut self, now: Instant) -> bool {
        let moving = self.controls.is_animating(now);
        let lit = moving || self.settling || self.tree.highlight() != self.lit;
        self.settling = moving;
        let angle = self.angle_at(now);
        if angle == self.angle && !lit {
            return false;
        }
        self.angle = angle;
        if self.mode != Mode::Updates {
            return false;
        }
        self.apply(now);
        true
    }

    /// When the menu next wants a frame on its own: the spinner's next step.
    #[must_use]
    pub fn wait(&self, _now: Instant) -> Option<std::time::Duration> {
        (self.mode == Mode::Updates && self.spinning_since.is_some() && !self.reduced)
            .then_some(AMBIENT_FRAME)
    }

    /// Cuts the shown rows' names (at the end) and versions (in the middle)
    /// to the text column with `fit`, where they have no cut yet for it;
    /// whether a cut is new (the view was built again). A gauge that cannot
    /// measure a line cuts nothing.
    pub fn fit_rows(&mut self, now: Instant, fit: &mut Fit<'_>) -> bool {
        if self.mode != Mode::Updates {
            return false;
        }
        let filter = self.filter();
        let shown = view::shown_rows(&self.updates, filter);
        let window = view::visible_rows(&self.theme, shown.len(), self.scroll.offset());
        let scale = self.theme.type_scale;
        let body = text_style(scale.body, Weight::Regular, false, Role::TextHi);
        let caption = text_style(scale.caption, Weight::Regular, false, Role::TextFaint);
        let versions_style = text_style(scale.caption, Weight::Regular, true, Role::TextLo);
        if fit.line("", &body).is_none() {
            return false;
        }
        if self.cuts.len() + window.len() > view::CUTS_KEPT {
            // Started again before the pass, so the window keeps its cuts.
            self.cuts.clear();
        }
        let mut grew = false;
        for &i in &shown[window] {
            let package = &self.updates.packages[i];
            let origin = (filter == Filter::All).then(|| {
                let text = match package.origin {
                    celestina_shell::updates::Origin::Repo => copy::UPDATES_OFFICIAL,
                    celestina_shell::updates::Origin::Aur => copy::UPDATES_AUR,
                    celestina_shell::updates::Origin::Flatpak => copy::UPDATES_ORIGIN_FLATPAK,
                };
                fit.line(text, &caption).unwrap_or(0.0)
            });
            let room = view::text_room(&self.theme, origin);
            if self.cuts.has(i, filter, room) {
                continue;
            }
            let texts = copy::updates_versions(&package.from, &package.to);
            let name = fit_end(&package.name, room, |t| fit.line(t, &body).unwrap_or(0.0));
            let versions = fit_middle(&texts, room, |t| {
                fit.line(t, &versions_style).unwrap_or(0.0)
            });
            self.cuts.put(
                i,
                filter,
                Cut {
                    width: room.to_bits(),
                    name,
                    versions,
                },
            );
            grew = true;
        }
        if grew {
            self.apply(now);
        }
        grew
    }

    /// Whether the wheel at (`x`, `y`) of the body scrolls the step's list
    /// rather than the sheet.
    #[must_use]
    pub fn takes_wheel(&self, x: f32, y: f32) -> bool {
        if self.mode != Mode::Updates || !self.scroll.can_scroll() {
            return false;
        }
        self.tree.node_by_key(list_key()).is_some_and(|id| {
            let r = self.tree.rect(id);
            x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
        })
    }

    /// A key that scrolls the step's list: Up and Down a row, Page Up and
    /// Page Down a window, Home and End the ends. `Some(moved)` when the key
    /// is the list's (the step shows a list taller than its window); `None`
    /// leaves it to the focus.
    fn scroll_key(&mut self, ev: &InputEvent) -> Option<bool> {
        const HOME: u32 = 0xff50;
        const UP: u32 = 0xff52;
        const DOWN: u32 = 0xff54;
        const PAGE_UP: u32 = 0xff55;
        const PAGE_DOWN: u32 = 0xff56;
        const END: u32 = 0xff57;
        let InputEvent::Key {
            keysym,
            pressed: true,
            modifiers,
            ..
        } = ev
        else {
            return None;
        };
        if self.mode != Mode::Updates
            || !self.scroll.can_scroll()
            || modifiers.ctrl
            || modifiers.alt
            || modifiers.logo
        {
            return None;
        }
        let row = self.theme.row_height;
        let window = view::list_height(&self.theme, self.shown_len(), self.updates.has_error());
        let delta = match *keysym {
            UP => -row,
            DOWN => row,
            PAGE_UP => -window,
            PAGE_DOWN => window,
            HOME => f32::MIN,
            END => f32::MAX,
            _ => return None,
        };
        Some(self.scroll.wheel(delta))
    }

    /// Rebuilds the view when the theme changed; whether it did. `fit` is the
    /// caller's measure.
    pub fn set_theme(&mut self, theme: &Theme, now: Instant, fit: &mut Fit<'_>) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        // The cuts are of the old sizes.
        self.cuts.clear();
        if let Some(ask) = self.mode.action().and_then(SessionAction::ask) {
            self.question_h = fit.question(ask, theme.type_scale.body, question_width(theme));
        }
        self.apply(now);
        true
    }

    /// Handles one event; `fit` is the caller's measure. Rows the event
    /// brought into view are cut before it returns.
    pub fn input(&mut self, ev: &InputEvent, now: Instant, fit: &mut Fit<'_>) -> Outcome {
        let out = self.handle(ev, now, fit);
        let cut = self.fit_rows(now, fit);
        match out {
            Outcome::Keep { changed } => Outcome::Keep {
                changed: changed || cut,
            },
            other => other,
        }
    }

    fn handle(&mut self, ev: &InputEvent, now: Instant, fit: &mut Fit<'_>) -> Outcome {
        if let InputEvent::Axis { x, y, vertical, .. } = *ev {
            if self.takes_wheel(x, y) {
                let moved = self.scroll.wheel(vertical);
                if moved {
                    self.apply(now);
                }
                return Outcome::Keep { changed: moved };
            }
        }
        if let Some(moved) = self.scroll_key(ev) {
            if moved {
                self.apply(now);
            }
            return Outcome::Keep { changed: moved };
        }
        let before = self.tree.highlight();
        let events = menu_events(&mut self.input, &mut self.tree, ev, now);
        let mut changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)));
        for event in &events {
            match event {
                UiEvent::Escape => match self.mode {
                    Mode::List => return Outcome::Close(None),
                    Mode::Confirm(action) => self.back(action.key(), now, fit),
                    Mode::Updates => self.back(updates_row_key(), now, fit),
                },
                UiEvent::Click(key) | UiEvent::Activate(key) => {
                    let keyboard = matches!(event, UiEvent::Activate(_));
                    if let Some(out) = self.chose(*key, keyboard, now, fit) {
                        return out;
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
        changed |= self.tree.highlight() != before;
        Outcome::Keep { changed }
    }

    /// Back to the list; the keyboard returns to the row it left.
    fn back(&mut self, row: Key, now: Instant, fit: &mut Fit<'_>) {
        self.show(Mode::List, now, fit);
        self.input.focus_key(&mut self.tree, row);
    }

    /// Shows `filter` from the top of its list.
    fn choose(&mut self, filter: Filter, now: Instant) {
        self.filter = filter;
        self.scroll = Scroll::default();
        self.apply(now);
    }

    fn chose(
        &mut self,
        key: Key,
        keyboard: bool,
        now: Instant,
        fit: &mut Fit<'_>,
    ) -> Option<Outcome> {
        if let Some(action) = SessionAction::of_key(key) {
            if action.needs_confirm() {
                self.show(Mode::Confirm(action), now, fit);
                self.input.focus_key(&mut self.tree, cancel_key());
                return None;
            }
            return Some(Outcome::Close(Some(action)));
        }
        if key == updates_row_key() && self.mode == Mode::List {
            self.scroll = Scroll::default();
            self.filter = Filter::All;
            self.show(Mode::Updates, now, fit);
            if keyboard {
                self.input.focus_key(&mut self.tree, back_key());
            }
            return Some(Outcome::UpdatesOpened);
        }
        if self.mode == Mode::Updates {
            return if key == back_key() {
                self.show(Mode::List, now, fit);
                if keyboard {
                    self.input.focus_key(&mut self.tree, updates_row_key());
                }
                None
            } else if key == terminal_key() {
                Some(Outcome::UpdateInTerminal)
            } else if key == flatpak_key() {
                Some(Outcome::UpdateFlatpakInTerminal)
            } else if key == retry_key() || key == recheck_key() {
                // A check is running: another would only queue behind it.
                (!self.checking).then_some(Outcome::UpdatesRetry)
            } else {
                if let Some(chip) = std::iter::once(Filter::All)
                    .chain(Filter::ORIGINS)
                    .find(|chip| chip_key(*chip) == key)
                {
                    self.choose(chip, now);
                }
                None
            };
        }
        let Mode::Confirm(action) = self.mode else {
            return None;
        };
        if key == do_key() {
            Some(Outcome::Close(Some(action)))
        } else if key == cancel_key() {
            self.show(Mode::List, now, fit);
            if keyboard {
                self.input.focus_key(&mut self.tree, action.key());
            }
            None
        } else {
            None
        }
    }
}

impl SessionCore {
    /// Whether the confirmation card or the updates step is shown: Escape
    /// then goes back to the list instead of closing.
    #[must_use]
    pub fn takes_escape(&self) -> bool {
        self.mode != Mode::List
    }

    /// Lays the body out in its own size with `lay`.
    pub fn layout_in(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size();
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "session body: layout fault");
        }
    }

    /// Paints the body at its own coordinates.
    pub fn paint(&mut self, painter: &mut celestina_paint::Painter, now: Instant) {
        self.tree.paint(painter, now);
    }

    /// The tree, for the sheet to paint its tiles one by one.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// The menu's tree (the sheet reads its subtitle's place from it).
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Whether the body's own animations (hover, focus) still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.controls.is_animating(now)
    }

    /// The rect of the body's node `key` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn node_rect(&self, key: Key) -> Option<celestina_paint::Rect> {
        self.tree.node_by_key(key).map(|id| self.tree.rect(id))
    }
}

impl Mode {
    fn action(self) -> Option<SessionAction> {
        match self {
            Mode::List | Mode::Updates => None,
            Mode::Confirm(a) => Some(a),
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::{Rect, Role, TextStyle, Weight};
    use celestina_shell::updates::{Origin, Package};
    use celestina_ui::{ViewKind, BTN_LEFT};
    use celestina_wayland::Modifiers;

    use super::{view::view_with, *};
    use crate::island::view::text_style;
    use crate::launcher::lookup::TURN;
    use crate::sheet::tile;

    const DOWN: u32 = 0xff54;
    const UP: u32 = 0xff52;
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;

    /// 7 px per char, 16 px a line, wrapped at the width when given.
    fn fake_measure(s: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
        let w = 7.0 * s.chars().count() as f32;
        let lines = max.map_or(1.0, |m| (w / m).ceil().max(1.0));
        (w.min(max.unwrap_or(w)), 16.0 * lines)
    }

    fn fit(s: &str, _size: f32, width: f32) -> f32 {
        fake_measure(
            s,
            &text_style(13.0, Weight::Regular, false, Role::TextHi),
            Some(width),
        )
        .1
    }

    fn core() -> SessionCore {
        core_with(&Snapshot::default())
    }

    fn core_with(updates: &Snapshot) -> SessionCore {
        let theme = Theme::dark();
        let mut core = SessionCore::new(&theme, false, Instant::now(), updates);
        core.tree.layout_measured(core.size(), fake_measure);
        core
    }

    /// `repo` repository and `aur` AUR updates, checked 12 minutes ago.
    fn waiting(repo: usize, aur: usize) -> Snapshot {
        let package = |i: usize, origin| Package {
            name: format!("pkg{i}"),
            from: format!("{i}.0-1"),
            to: format!("{i}.1-1"),
            origin,
        };
        let packages = (0..repo)
            .map(|i| package(i, Origin::Repo))
            .chain((repo..repo + aur).map(|i| package(i, Origin::Aur)))
            .collect();
        Snapshot {
            packages,
            checked_at_unix: Some(unix_now() - 12 * 60),
            failed_at_unix: None,
        }
    }

    /// `snapshot` after a check that failed two minutes ago.
    fn failed(snapshot: Snapshot) -> Snapshot {
        Snapshot {
            failed_at_unix: Some(unix_now() - 2 * 60),
            ..snapshot
        }
    }

    /// The failed check of a shell that never had a list.
    fn never_listed() -> Snapshot {
        failed(Snapshot::default())
    }

    fn relayout(core: &mut SessionCore) {
        let size = core.size();
        core.tree.layout_measured(size, fake_measure);
    }

    fn key(keysym: u32) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        }
    }

    fn press(core: &mut SessionCore, keysym: u32) -> Outcome {
        let out = core.input(&key(keysym), Instant::now(), &mut fit);
        relayout(core);
        out
    }

    fn rect_of(core: &SessionCore, key: Key) -> Rect {
        match core.tree.node_by_key(key) {
            Some(id) => core.tree.rect(id),
            None => panic!("no node for {key:?}"),
        }
    }

    fn focused(core: &SessionCore) -> Option<Key> {
        core.tree.highlight().focused.map(|id| core.tree.key_of(id))
    }

    fn click(core: &mut SessionCore, key: Key) -> Outcome {
        let r = rect_of(core, key);
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let now = Instant::now();
        let down = InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        };
        let up = InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 3,
        };
        core.input(&down, now, &mut fit);
        let out = core.input(&up, now, &mut fit);
        relayout(core);
        out
    }

    #[test]
    fn the_rows_are_lock_suspend_divider_log_out_reboot_power_off_in_order() {
        let theme = Theme::dark();
        let core = core();
        let size = core.size();
        assert_eq!(size, list_size(&theme));
        assert_eq!(size.0, 240.0);
        let card = rect_of(&core, menu_key());
        assert_eq!((card.w, card.h), size);
        let ys: Vec<f32> = SessionAction::ROWS
            .iter()
            .map(|a| {
                let r = rect_of(&core, a.key());
                assert_eq!((r.w, r.h), (tile::BUBBLE, tile::BUBBLE));
                assert_eq!(r.x + r.w, size.0 - theme.spacing.sm, "at the right");
                r.y
            })
            .collect();
        let divider = rect_of(&core, divider_key());
        assert_eq!(divider.h, theme.spacing.xs);
        let subtitle = rect_of(&core, crate::sheet::subtitle::row_key());
        assert_eq!(
            (subtitle.y, subtitle.h),
            (theme.spacing.xs, crate::sheet::subtitle::SUBTITLE_H)
        );
        assert_eq!(
            ys[0],
            subtitle.y + subtitle.h + theme.spacing.xs,
            "the bubbles start under it"
        );
        assert!(ys[0] < ys[1] && ys[1] < divider.y && divider.y < ys[2]);
        assert!(ys[2] < ys[3] && ys[3] < ys[4]);
        assert_eq!(ys[2], divider.y + divider.h + tile::GAP);
        assert_eq!(
            ys[4] + tile::BUBBLE + theme.spacing.sm,
            size.1,
            "the card ends under the last bubble"
        );
    }

    #[test]
    fn lock_and_suspend_close_at_once_with_their_choice() {
        for action in [SessionAction::Lock, SessionAction::Suspend] {
            let mut c = core();
            assert_eq!(click(&mut c, action.key()), Outcome::Close(Some(action)));
            let mut c = core();
            press(&mut c, DOWN);
            if action == SessionAction::Suspend {
                press(&mut c, DOWN);
            }
            assert_eq!(press(&mut c, RETURN), Outcome::Close(Some(action)));
        }
    }

    #[test]
    fn a_dangerous_row_asks_first_and_the_body_grows() {
        let theme = Theme::dark();
        let mut c = core();
        let list = c.size();
        let out = click(&mut c, SessionAction::Reboot.key());
        assert_eq!(out, Outcome::Keep { changed: true });
        let grown = c.size();
        assert!(grown.1 > list.1 && grown.0 == list.0);
        // The card took the row's place.
        let card = rect_of(&c, confirm_key());
        assert_eq!(
            card.y,
            rect_of(&c, SessionAction::LogOut.key()).y + tile::BUBBLE + tile::GAP
        );
        assert_eq!(card.h, view::card_height(&theme, 16.0));
        // The way back shrinks it again.
        click(&mut c, cancel_key());
        assert_eq!(c.size(), list);
    }

    #[test]
    fn a_double_click_on_a_dangerous_row_never_reaches_its_action() {
        for action in [
            SessionAction::LogOut,
            SessionAction::Reboot,
            SessionAction::PowerOff,
        ] {
            let mut c = core();
            let row = rect_of(&c, action.key());
            click(&mut c, action.key());
            let card = rect_of(&c, confirm_key());
            assert_eq!(card.y, row.y, "{action:?}: the card takes the row's place");
            for key in [do_key(), cancel_key()] {
                let button = rect_of(&c, key);
                assert!(
                    button.y >= row.y + row.h,
                    "{action:?}: {button:?} starts inside the row {row:?}"
                );
            }
        }
    }

    #[test]
    fn confirm_sends_the_action_and_cancel_returns_to_the_list() {
        for action in [
            SessionAction::LogOut,
            SessionAction::Reboot,
            SessionAction::PowerOff,
        ] {
            let mut c = core();
            click(&mut c, action.key());
            assert_eq!(click(&mut c, do_key()), Outcome::Close(Some(action)));
            let mut c = core();
            click(&mut c, action.key());
            assert_eq!(click(&mut c, cancel_key()), Outcome::Keep { changed: true });
            assert_eq!(c.mode, Mode::List);
            assert_eq!(c.size(), list_size(&Theme::dark()));
            assert_eq!(c.mode.action(), None);
            assert_eq!(
                click(&mut c, action.key()),
                Outcome::Keep { changed: true },
                "its row asks again"
            );
        }
    }

    #[test]
    fn escape_in_the_confirm_card_cancels_and_escape_in_the_list_closes_the_body() {
        let mut c = core();
        click(&mut c, SessionAction::PowerOff.key());
        assert_eq!(press(&mut c, ESCAPE), Outcome::Keep { changed: true });
        assert_eq!(c.mode, Mode::List);
        assert_eq!(focused(&c), Some(SessionAction::PowerOff.key()));
        assert_eq!(press(&mut c, ESCAPE), Outcome::Close(None));
    }

    #[test]
    fn the_keyboard_moves_through_the_rows_and_enter_chooses() {
        let mut c = core();
        assert_eq!(focused(&c), None);
        for action in SessionAction::ROWS {
            press(&mut c, DOWN);
            assert_eq!(focused(&c), Some(action.key()), "the divider is skipped");
        }
        press(&mut c, DOWN);
        assert_eq!(focused(&c), Some(SessionAction::Lock.key()), "wraps");
        press(&mut c, UP);
        assert_eq!(focused(&c), Some(SessionAction::PowerOff.key()));
        // Enter on a dangerous row asks, with the keyboard on Cancelar.
        assert_eq!(press(&mut c, RETURN), Outcome::Keep { changed: true });
        assert_eq!(c.mode, Mode::Confirm(SessionAction::PowerOff));
        assert_eq!(focused(&c), Some(cancel_key()));
        press(&mut c, DOWN);
        assert_eq!(focused(&c), Some(do_key()));
        assert_eq!(
            press(&mut c, RETURN),
            Outcome::Close(Some(SessionAction::PowerOff))
        );
    }

    #[test]
    fn each_action_is_the_verb_its_bus_word_names() {
        let parse = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
            Verb::parse(&words)
        };
        assert_eq!(parse(&["lock"]), Ok(SessionAction::Lock.verb()));
        assert_eq!(
            parse(&["lock", "suspend"]),
            Ok(SessionAction::Suspend.verb())
        );
        assert_eq!(SessionAction::Suspend.verb(), Verb::LockAndSuspend);
        assert_eq!(
            parse(&["session", "log-out"]),
            Ok(SessionAction::LogOut.verb())
        );
        assert_eq!(
            parse(&["session", "reboot"]),
            Ok(SessionAction::Reboot.verb())
        );
        assert_eq!(
            parse(&["session", "power-off"]),
            Ok(SessionAction::PowerOff.verb())
        );
        let asks: Vec<bool> = SessionAction::ROWS
            .iter()
            .map(|a| a.needs_confirm())
            .collect();
        assert_eq!(asks, [false, false, true, true, true]);
    }

    fn find(v: &celestina_ui::View, key: Key) -> Option<&celestina_ui::View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    /// The corner radius of the box keyed `key`.
    fn radius_of(v: &celestina_ui::View, key: Key) -> f32 {
        let ViewKind::Box { radius, .. } = &find(v, key).expect("a node").kind else {
            panic!("a box");
        };
        *radius
    }

    #[test]
    fn menus_follow_roundness() {
        use celestina_tokens::{Density, Roundness};

        use crate::{
            screenshot::{self, CaptureAction},
            tray::menu::{entry_key, shell_row, ShellEntry},
        };

        for roundness in Roundness::ALL {
            let mut theme = Theme::dark();
            theme.metrics = celestina_tokens::Metrics::of(Density::Normal, roundness);
            theme.radius_lg = theme.metrics.radius.plate;
            let row = theme.metrics.radius.row;
            let list = view_with(
                &theme,
                Mode::List,
                0.0,
                &UpdatesCx {
                    snapshot: &waiting(1, 0),
                    ..UpdatesCx::none()
                },
            );
            for action in SessionAction::ROWS {
                // A bubble is round whatever the setting.
                assert_eq!(radius_of(&list, action.key()), tile::BUBBLE / 2.0);
            }
            assert_eq!(radius_of(&list, updates_row_key()), row);
            let card = view(&theme, Mode::Confirm(SessionAction::Reboot), 16.0);
            let question = Key::named("session-question");
            assert_eq!(radius_of(&card, question), theme.radius_lg);
            for button in [cancel_key(), do_key()] {
                assert_eq!(radius_of(&card, button), theme.radius_lg.min(18.0));
            }
            assert_eq!(
                radius_of(&shell_row(&theme, 0, ShellEntry::Hide), entry_key(0)),
                row
            );
            let capture = screenshot::view(&theme, false);
            let [shots, records, tools] = CaptureAction::groups(false);
            for action in shots.iter().chain(records) {
                assert_eq!(
                    radius_of(&capture, action.key()),
                    tile::tall_radius(&theme),
                    "{roundness:?}"
                );
            }
            for action in tools {
                assert_eq!(radius_of(&capture, action.key()), tile::BUBBLE / 2.0);
            }
        }
    }

    #[test]
    fn danger_only_on_the_glyph() {
        fn roles(v: &celestina_ui::View, out: &mut Vec<Role>) {
            match &v.kind {
                ViewKind::Icon { tint, .. } => out.extend(*tint),
                ViewKind::Text { style, .. } => out.push(style.role),
                _ => {}
            }
            v.children.iter().for_each(|child| roles(child, out));
        }
        let of = |glyph_only: bool, action: SessionAction| {
            let mut theme = Theme::dark();
            theme.material.danger_glyph_only = glyph_only;
            let list = view(&theme, Mode::List, 0.0);
            let mut out = Vec::new();
            roles(find(&list, action.key()).expect("a row"), &mut out);
            out
        };
        for action in SessionAction::ROWS {
            let (on, off) = (of(true, action), of(false, action));
            if action.needs_confirm() {
                assert_eq!(on, [Role::Danger, Role::TextHi], "{action:?}");
                assert_eq!(off, [Role::Danger, Role::Danger], "{action:?}");
            } else {
                assert_eq!(on, [Role::TextHi, Role::TextHi], "{action:?}");
                assert_eq!(off, on, "{action:?}");
            }
        }
    }

    #[test]
    fn the_confirmation_is_plain_glass_with_danger_only_on_its_button() {
        let theme = Theme::dark();
        let v = view(&theme, Mode::Confirm(SessionAction::Reboot), 16.0);
        let card = find(&v, confirm_key()).expect("the card");
        let ask = find(card, ask_key()).expect("the question");
        let ViewKind::Text { text, style, .. } = &ask.kind else {
            panic!("a text");
        };
        assert_eq!(
            (text.as_str(), style.role),
            (copy::SESSION_ASK_REBOOT, Role::TextHi)
        );
        let fill = |k| match find(card, k).map(|n| &n.kind) {
            Some(ViewKind::Box { fill, .. }) => *fill,
            other => panic!("{other:?}"),
        };
        assert_eq!(fill(confirm_key()), None);
        assert_eq!(fill(Key::named("session-question")), None);
        assert_eq!(fill(cancel_key()), Some(Role::RowHover));
        assert_eq!(fill(do_key()), Some(Role::Danger));
        let label = |k: Key| match &find(
            find(card, k).unwrap(),
            Key::named(if k == cancel_key() {
                "session-cancel-label"
            } else {
                "session-do-label"
            }),
        )
        .unwrap()
        .kind
        {
            ViewKind::Text { text, style, .. } => (text.clone(), style.role),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            label(cancel_key()),
            (copy::SESSION_CANCEL.to_owned(), Role::TextHi)
        );
        assert_eq!(
            label(do_key()),
            (copy::SESSION_REBOOT.to_owned(), Role::DangerInk)
        );
    }

    #[test]
    fn the_icons_it_names_exist_in_the_icon_set() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../celestina-style/icons");
        for action in SessionAction::ROWS {
            assert!(
                dir.join(format!("{}.svg", action.icon())).is_file(),
                "{}",
                action.icon()
            );
        }
        assert!(dir.join("power.svg").is_file(), "the piece's glyph");
        // The updates step's glyphs. `package` is not here: it lands with
        // STYLE-ICONS-7 and this branch does not hold it yet.
        for name in ["chevron-right", "chevron-left", "circle-alert", "terminal"] {
            assert!(dir.join(format!("{name}.svg")).is_file(), "{name}");
        }
    }

    fn texts_of(v: &celestina_ui::View, out: &mut Vec<(String, Role)>) {
        if let ViewKind::Text { text, style, .. } = &v.kind {
            out.push((text.clone(), style.role));
        }
        for c in &v.children {
            texts_of(c, out);
        }
    }

    fn view_of(snapshot: &Snapshot, mode: Mode) -> celestina_ui::View {
        let cx = UpdatesCx {
            snapshot,
            now_unix: unix_now(),
            scroll: 0.0,
            filter: Filter::All,
            checking: false,
            angle: 0.0,
            cuts: None,
        };
        view_with(&Theme::dark(), mode, 0.0, &cx)
    }

    /// The step opened by a click on the row.
    fn step_of(snapshot: &Snapshot) -> SessionCore {
        let mut c = core_with(snapshot);
        assert_eq!(click(&mut c, updates_row_key()), Outcome::UpdatesOpened);
        c
    }

    #[test]
    fn the_updates_row_is_first_and_hidden_at_zero() {
        let theme = Theme::dark();
        let none = core();
        assert!(none.tree.node_by_key(updates_row_key()).is_none());
        assert!(none.tree.node_by_key(view::updates_divider_key()).is_none());
        assert_eq!(none.size(), list_size(&theme));
        // A good check with nothing pending shows nothing either.
        let zero = Snapshot {
            checked_at_unix: Some(unix_now()),
            ..Snapshot::default()
        };
        assert!(core_with(&zero)
            .tree
            .node_by_key(updates_row_key())
            .is_none());

        let c = core_with(&waiting(2, 1));
        let subtitle = rect_of(&c, crate::sheet::subtitle::row_key());
        let row = rect_of(&c, updates_row_key());
        let divider = rect_of(&c, view::updates_divider_key());
        let lock = rect_of(&c, SessionAction::Lock.key());
        assert_eq!(row.y, subtitle.y + subtitle.h, "first, under the subtitle");
        assert_eq!(row.h, theme.row_height, "an ordinary 40 px row");
        assert_eq!(divider.y, row.y + row.h);
        assert_eq!(
            lock.y,
            divider.y + divider.h + theme.spacing.xs,
            "then the gap, then Lock"
        );
        let (w, h) = c.size();
        assert_eq!(w, 240.0);
        assert_eq!(h, list_size(&theme).1 + row.h + divider.h);
        assert_eq!(
            rect_of(&c, menu_key()).h,
            h,
            "the card is as tall as the menu says"
        );
    }

    #[test]
    fn the_row_shows_the_count_and_opens_the_step() {
        let snapshot = waiting(2, 1);
        let v = view_of(&snapshot, Mode::List);
        let row = find(&v, updates_row_key()).expect("the row");
        assert!(row.interactive && row.focusable);
        let ViewKind::Icon { key, tint, .. } = &find(row, Key::named("session-updates-icon"))
            .expect("icon")
            .kind
        else {
            panic!("an icon");
        };
        assert_eq!(
            (key.clone(), *tint),
            (
                celestina_paint::IconKey::Semantic("package"),
                Some(Role::Accent)
            )
        );
        let mut said = Vec::new();
        texts_of(row, &mut said);
        assert_eq!(said, [(copy::updates_count(3), Role::TextHi)]);
        let ViewKind::Icon { key, tint, .. } = &find(row, Key::named("session-updates-chevron"))
            .expect("chevron")
            .kind
        else {
            panic!("an icon");
        };
        assert_eq!(
            (key.clone(), *tint),
            (
                celestina_paint::IconKey::Semantic("chevron-right"),
                Some(Role::TextFaint)
            )
        );
        let mut c = core_with(&snapshot);
        assert_eq!(click(&mut c, updates_row_key()), Outcome::UpdatesOpened);
        assert_eq!(c.mode, Mode::Updates);
        // One pending update is singular.
        let one = view_of(&waiting(1, 0), Mode::List);
        let mut said = Vec::new();
        texts_of(find(&one, updates_row_key()).expect("row"), &mut said);
        assert_eq!(said[0].0, copy::updates_count(1));
    }

    #[test]
    fn the_step_is_420_wide_and_the_list_is_capped_to_the_sheets_room() {
        let theme = Theme::dark();
        let c = step_of(&waiting(100, 0));
        assert_eq!(LIST_CAP, 392.0);
        assert_eq!(c.size(), updates_size(&theme, 100));
        assert_eq!(c.size().0, 420.0);
        let list = rect_of(&c, list_key());
        let cap = view::list_height(&theme, 100, false);
        assert!(
            cap < LIST_CAP,
            "the sheet's room is under the page lists' cap"
        );
        assert_eq!(list.h, cap, "100 rows of 40 px are capped");
        assert_eq!(
            c.size().1,
            crate::sheet::geometry::max_height((0.0, crate::island::state::BASE_SURFACE_H)),
            "the step fills the tallest window at rest, footer included"
        );
        assert_eq!(
            c.size().1,
            updates_size(&theme, 1000).1,
            "no taller for more"
        );
        assert_eq!(rect_of(&c, menu_key()).w, 420.0);
        // A short list is as tall as its rows, and the step with it.
        let short = step_of(&waiting(2, 0));
        assert_eq!(rect_of(&short, list_key()).h, 2.0 * theme.row_height);
        assert_eq!(
            updates_size(&theme, 100).1 - updates_size(&theme, 2).1,
            cap - 80.0
        );
        // The footer sits under the list and inside the card.
        let foot = rect_of(&c, terminal_key());
        assert!(foot.y >= list.y + list.h);
        assert!(foot.y + foot.h <= c.size().1);
    }

    #[test]
    fn the_step_lists_name_versions_and_origin() {
        let snapshot = waiting(1, 1);
        let v = view_of(&snapshot, Mode::Updates);
        let part = |part: &str, i: usize| find(&v, view::package_part_key(part, i)).expect(part);
        let text = |n: &celestina_ui::View| {
            let mut out = Vec::new();
            texts_of(n, &mut out);
            out.remove(0)
        };
        assert_eq!(text(part("name", 0)), ("pkg0".to_owned(), Role::TextHi));
        assert_eq!(
            text(part("versions", 0)),
            (copy::updates_versions("0.0-1", "0.1-1"), Role::TextLo)
        );
        assert_eq!(
            text(part("origin", 0)),
            (copy::UPDATES_OFFICIAL.to_owned(), Role::TextFaint)
        );
        assert_eq!(
            text(part("origin", 1)),
            (copy::UPDATES_AUR.to_owned(), Role::Warning)
        );
        let ViewKind::Text { style, .. } = &part("versions", 0).kind else {
            panic!("a text");
        };
        assert!(style.tabular, "versions in tabular figures");
        // The label line: the chips on the left, the age on the right.
        let mut said = Vec::new();
        texts_of(find(&v, view::label_key()).expect("label"), &mut said);
        assert_eq!(
            said,
            [
                (copy::UPDATES_ALL.to_owned(), Role::TextHi),
                ("2".to_owned(), Role::TextFaint),
                (copy::UPDATES_OFFICIAL.to_owned(), Role::TextLo),
                ("1".to_owned(), Role::TextFaint),
                (copy::UPDATES_AUR.to_owned(), Role::TextLo),
                ("1".to_owned(), Role::TextFaint),
                (copy::updates_age(12), Role::TextLo)
            ]
        );
        // With one origin there are no chips: the split is the label.
        let one = view_of(&waiting(3, 0), Mode::Updates);
        let mut said = Vec::new();
        texts_of(find(&one, view::label_key()).expect("label"), &mut said);
        assert_eq!(
            said,
            [
                (copy::updates_split_repo(3).to_uppercase(), Role::TextFaint),
                (copy::updates_age(12), Role::TextLo)
            ]
        );
        // The title is the count, after the back control.
        let mut head = Vec::new();
        texts_of(
            find(&v, crate::sheet::subtitle::row_key()).expect("subtitle"),
            &mut head,
        );
        assert_eq!(head, [(copy::updates_count(2), Role::TextHi)]);
        let back = find(&v, back_key()).expect("back");
        assert!(back.interactive && back.focusable);
        let ViewKind::Icon { key, .. } = &back.children[0].kind else {
            panic!("an icon");
        };
        assert_eq!(
            key.clone(),
            celestina_paint::IconKey::Semantic("chevron-left")
        );
    }

    #[test]
    fn a_long_list_scrolls_inside_the_step_and_keeps_few_nodes() {
        let mut c = step_of(&waiting(3000, 0));
        let list = rect_of(&c, list_key());
        let (x, y) = (list.x + list.w / 2.0, list.y + list.h / 2.0);
        assert!(c.takes_wheel(x, y));
        assert!(
            !c.takes_wheel(x, list.y - 5.0),
            "outside the list is the sheet's"
        );
        let wheel = InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical: 100.0,
            notches: 0.0,
        };
        assert_eq!(
            c.input(&wheel, Instant::now(), &mut fit),
            Outcome::Keep { changed: true }
        );
        relayout(&mut c);
        assert_eq!(c.scroll.offset(), 100.0);
        let shown = (0..3000)
            .filter(|i| c.tree.node_by_key(package_key(*i)).is_some())
            .count();
        assert!(shown > 9 && shown < 20, "{shown} rows built");
        assert!(
            c.tree.node_by_key(package_key(2)).is_some(),
            "row 2 is the first shown"
        );
        assert_eq!(
            rect_of(&c, package_key(2)).y,
            list.y - 20.0,
            "row 2 starts 20 px above the window: 100 scrolled, 80 above it"
        );
        // A short list does not take the wheel.
        let short = step_of(&waiting(3, 0));
        assert!(!short.takes_wheel(x, y));
    }

    #[test]
    fn escape_in_the_step_goes_back_then_closes() {
        let mut c = step_of(&waiting(2, 0));
        assert!(c.takes_escape());
        assert_eq!(press(&mut c, ESCAPE), Outcome::Keep { changed: true });
        assert_eq!(c.mode, Mode::List);
        assert_eq!(c.size(), list_size_with(&c));
        assert_eq!(focused(&c), Some(updates_row_key()));
        assert!(!c.takes_escape());
        assert_eq!(press(&mut c, ESCAPE), Outcome::Close(None));
        // The back control does the same.
        let mut c = step_of(&waiting(2, 0));
        assert_eq!(click(&mut c, back_key()), Outcome::Keep { changed: true });
        assert_eq!(c.mode, Mode::List);
    }

    fn list_size_with(c: &SessionCore) -> (f32, f32) {
        let (w, h) = list_size(&c.theme);
        (w, h + updates_row_extra(&c.theme, &c.updates))
    }

    #[test]
    fn opening_the_step_asks_for_a_check() {
        let mut c = core_with(&waiting(2, 0));
        assert_eq!(click(&mut c, updates_row_key()), Outcome::UpdatesOpened);
        // Nothing in the step asks again until it is opened again.
        let r = rect_of(&c, list_key());
        let hover = InputEvent::PointerMotion {
            x: r.x + 4.0,
            y: r.y + 4.0,
        };
        assert!(matches!(
            c.input(&hover, Instant::now(), &mut fit),
            Outcome::Keep { .. }
        ));
        click(&mut c, back_key());
        assert_eq!(click(&mut c, updates_row_key()), Outcome::UpdatesOpened);
        // The keyboard opens it too, with the back control focused.
        let mut c = core_with(&waiting(2, 0));
        press(&mut c, DOWN);
        assert_eq!(focused(&c), Some(updates_row_key()));
        assert_eq!(press(&mut c, RETURN), Outcome::UpdatesOpened);
        assert_eq!(focused(&c), Some(back_key()));
    }

    #[test]
    fn the_terminal_button_closes_with_update_in_terminal() {
        let mut c = step_of(&waiting(2, 0));
        let v = view_of(&waiting(2, 0), Mode::Updates);
        let button = find(&v, terminal_key()).expect("button");
        let ViewKind::Box { fill, .. } = &button.kind else {
            panic!("a box");
        };
        assert_eq!(*fill, Some(Role::Accent));
        let mut said = Vec::new();
        texts_of(button, &mut said);
        assert_eq!(said, [(copy::UPDATES_SYSTEM.to_owned(), Role::AccentInk)]);
        let ViewKind::Icon { key, .. } = &button.children[0].kind else {
            panic!("an icon");
        };
        assert_eq!(key.clone(), celestina_paint::IconKey::Semantic("terminal"));
        assert_eq!(click(&mut c, terminal_key()), Outcome::UpdateInTerminal);
    }

    #[test]
    fn the_error_row_has_no_dot_and_says_so() {
        let snapshot = never_listed();
        let c = core_with(&snapshot);
        assert_eq!(row_kind(&snapshot), Some(RowKind::Failed));
        assert!(c.tree.node_by_key(updates_row_key()).is_some());
        let v = view_of(&snapshot, Mode::List);
        let row = find(&v, updates_row_key()).expect("row");
        let mut said = Vec::new();
        texts_of(row, &mut said);
        assert_eq!(said, [(copy::UPDATES_NOT_CHECKED.to_owned(), Role::TextLo)]);
        let ViewKind::Icon { key, .. } = &find(row, Key::named("session-updates-icon"))
            .expect("icon")
            .kind
        else {
            panic!("an icon");
        };
        assert_eq!(
            key.clone(),
            celestina_paint::IconKey::Semantic("circle-alert")
        );
        assert!(!crate::pieces::session::dot(&snapshot));
        // Its step is the panel alone.
        let step = step_of(&snapshot);
        assert!(step.tree.node_by_key(view::panel_key()).is_some());
        assert!(step.tree.node_by_key(list_key()).is_none());
        assert!(step.tree.node_by_key(terminal_key()).is_none());
        assert_eq!(step.size(), view::step_size(&Theme::dark(), 0, true));
    }

    #[test]
    fn a_kept_list_shows_the_error_panel_above_it() {
        let theme = Theme::dark();
        let snapshot = failed(waiting(3, 0));
        let c = step_of(&snapshot);
        let panel = rect_of(&c, view::panel_key());
        let label = rect_of(&c, view::label_key());
        let list = rect_of(&c, list_key());
        assert!(
            panel.y + panel.h <= label.y,
            "the panel is above the label line"
        );
        assert!(label.y < list.y);
        assert!(
            c.tree.node_by_key(terminal_key()).is_some(),
            "the list is kept"
        );
        assert_eq!(c.size(), view::step_size(&theme, 3, true));
        assert!(c.size().1 > updates_size(&theme, 3).1);
        let v = view_of(&snapshot, Mode::Updates);
        let card = find(&v, view::panel_key()).expect("panel");
        let ViewKind::Box { fill, stroke, .. } = &card.kind else {
            panic!("a box");
        };
        assert_eq!(
            (*fill, *stroke),
            (Some(Role::DangerFill), Some(Role::DangerBorder))
        );
        let mut said = Vec::new();
        texts_of(card, &mut said);
        assert_eq!(
            said,
            [
                (copy::UPDATES_OFFLINE.to_owned(), Role::TextHi),
                (copy::updates_last_try(2), Role::TextHi),
                (copy::UPDATES_RETRY.to_owned(), Role::TextHi),
            ]
        );
        // The row of the menu still counts, and the piece keeps its dot.
        assert_eq!(row_kind(&snapshot), Some(RowKind::Count(3)));
        assert!(crate::pieces::session::dot(&snapshot));
    }

    #[test]
    fn the_retry_button_asks_for_a_check() {
        let mut c = step_of(&failed(waiting(3, 0)));
        assert_eq!(click(&mut c, retry_key()), Outcome::UpdatesRetry);
        assert_eq!(c.mode, Mode::Updates, "the step stays");
        let mut c = step_of(&never_listed());
        assert_eq!(click(&mut c, retry_key()), Outcome::UpdatesRetry);
    }

    #[test]
    fn the_retry_button_does_nothing_while_a_check_runs() {
        let mut c = step_of(&failed(waiting(3, 0)));
        assert!(c.set_checking(true, Instant::now()));
        assert!(matches!(click(&mut c, retry_key()), Outcome::Keep { .. }));
        c.set_checking(false, Instant::now());
        assert_eq!(click(&mut c, retry_key()), Outcome::UpdatesRetry);
    }

    #[test]
    fn the_step_follows_a_new_snapshot_and_leaves_when_nothing_is_left() {
        let theme = Theme::dark();
        let mut c = step_of(&waiting(3, 0));
        let now = Instant::now();
        assert!(!c.set_updates(&waiting(3, 0).clone(), now) || c.updates == waiting(3, 0));
        let five = waiting(5, 0);
        assert!(c.set_updates(&five, now));
        assert_eq!(c.size(), updates_size(&theme, 5));
        assert!(
            !c.set_updates(&five, now),
            "the same snapshot changes nothing"
        );
        // Nothing pending and no failure: the step has nothing to say.
        let empty = Snapshot {
            checked_at_unix: Some(unix_now()),
            ..Snapshot::default()
        };
        assert!(c.set_updates(&empty, now));
        assert_eq!(c.mode, Mode::List);
        assert_eq!(c.size(), list_size(&theme));
        // A row appears in an open list.
        assert!(c.set_updates(&waiting(2, 0), now));
        assert!(c.tree.node_by_key(updates_row_key()).is_some());
    }

    const PAGE_UP: u32 = 0xff55;
    const PAGE_DOWN: u32 = 0xff56;
    const HOME: u32 = 0xff50;
    const END: u32 = 0xff57;

    #[test]
    fn the_keyboard_scrolls_the_steps_list() {
        let theme = Theme::dark();
        let row = theme.row_height;
        let window = view::list_height(&theme, 3000, false);
        let mut c = step_of(&waiting(3000, 0));
        assert_eq!(press(&mut c, DOWN), Outcome::Keep { changed: true });
        assert_eq!(c.scroll.offset(), row);
        press(&mut c, DOWN);
        press(&mut c, UP);
        assert_eq!(c.scroll.offset(), row);
        press(&mut c, PAGE_DOWN);
        assert_eq!(c.scroll.offset(), row + window);
        press(&mut c, PAGE_UP);
        assert_eq!(c.scroll.offset(), row);
        press(&mut c, END);
        assert_eq!(c.scroll.offset(), 3000.0 * row - window);
        assert_eq!(press(&mut c, DOWN), Outcome::Keep { changed: false });
        press(&mut c, HOME);
        assert_eq!(c.scroll.offset(), 0.0);
        // The rows follow the offset.
        press(&mut c, PAGE_DOWN);
        assert!(c.tree.node_by_key(package_key(12)).is_some());
        assert_eq!(c.scroll.offset(), window);
        // A short list leaves the arrows to the focus.
        let mut short = step_of(&waiting(3, 0));
        press(&mut short, DOWN);
        assert_eq!(short.scroll.offset(), 0.0);
    }

    #[test]
    fn a_long_name_or_version_leaves_the_origin_in_view() {
        let long = "n".repeat(64);
        let snapshot = Snapshot {
            packages: vec![Package {
                name: long.clone(),
                from: long.clone(),
                to: long,
                origin: Origin::Aur,
            }],
            checked_at_unix: Some(unix_now()),
            failed_at_unix: None,
        };
        let c = step_of(&snapshot);
        let row = rect_of(&c, package_key(0));
        let origin = rect_of(&c, view::package_part_key("origin", 0));
        let texts = rect_of(&c, view::package_part_key("texts", 0));
        assert!(origin.w > 0.0);
        assert!(
            origin.x + origin.w <= row.x + row.w,
            "{origin:?} in {row:?}"
        );
        assert!(texts.x + texts.w <= origin.x, "{texts:?} before {origin:?}");
    }

    #[test]
    fn the_updates_row_is_not_focusable_under_a_confirmation() {
        let snapshot = waiting(2, 0);
        let v = view_of(&snapshot, Mode::List);
        let row = find(&v, updates_row_key()).expect("row");
        assert!(row.interactive && row.focusable);
        let v = view_of(&snapshot, Mode::Confirm(SessionAction::Reboot));
        let row = find(&v, updates_row_key()).expect("row");
        assert!(!row.interactive && !row.focusable);
    }

    #[test]
    fn a_step_sent_back_to_the_list_focuses_a_row_that_exists() {
        let mut c = step_of(&waiting(2, 0));
        press(&mut c, 0xff09);
        let empty = Snapshot {
            checked_at_unix: Some(unix_now()),
            ..Snapshot::default()
        };
        assert!(c.set_updates(&empty, Instant::now()));
        assert_eq!(c.mode, Mode::List);
        relayout(&mut c);
        assert_eq!(focused(&c), Some(SessionAction::ROWS[0].key()));
    }

    #[test]
    fn a_step_sent_back_under_the_pointer_shows_no_focus_ring() {
        let mut c = step_of(&waiting(2, 0));
        assert_eq!(focused(&c), None, "opened by a click");
        let empty = Snapshot {
            checked_at_unix: Some(unix_now()),
            ..Snapshot::default()
        };
        assert!(c.set_updates(&empty, Instant::now()));
        relayout(&mut c);
        assert_eq!(focused(&c), None);
    }

    #[test]
    fn the_age_is_read_again_when_the_view_is_rebuilt() {
        let mut c = core_with(&waiting(2, 0));
        c.now_unix = 0;
        let now = Instant::now();
        let mut theme = Theme::dark();
        theme.row_height += 1.0;
        c.set_theme(&theme, now, &mut fit);
        assert!(c.now_unix > 0, "a rebuilt view takes the clock again");
    }

    #[test]
    fn the_confirm_card_still_fits_under_the_updates_row() {
        let mut c = core_with(&waiting(2, 0));
        let list = c.size();
        click(&mut c, SessionAction::Reboot.key());
        assert!(c.size().1 > list.1);
        assert_eq!(rect_of(&c, menu_key()).h, c.size().1);
    }

    // CEL-I-053: the filtered step.

    const TAB: u32 = 0xff09;

    /// `repo`, `aur` and `flatpak` updates in that order, checked 12 minutes
    /// ago; names `pkg0`, `pkg1`, ... all through.
    fn mixed(repo: usize, aur: usize, flatpak: usize) -> Snapshot {
        let origins = [
            (Origin::Repo, repo),
            (Origin::Aur, aur),
            (Origin::Flatpak, flatpak),
        ];
        let mut packages = Vec::new();
        for (origin, n) in origins {
            for _ in 0..n {
                let i = packages.len();
                packages.push(Package {
                    name: format!("pkg{i}"),
                    from: format!("{i}.0-1"),
                    to: format!("{i}.1-1"),
                    origin,
                });
            }
        }
        Snapshot {
            packages,
            checked_at_unix: Some(unix_now() - 12 * 60),
            failed_at_unix: None,
        }
    }

    /// The step's view with `filter` and `checking`, and the `cuts` if any.
    fn view_with_state(
        snapshot: &Snapshot,
        filter: Filter,
        checking: bool,
        cuts: Option<&Cuts>,
    ) -> celestina_ui::View {
        let cx = UpdatesCx {
            snapshot,
            now_unix: unix_now(),
            scroll: 0.0,
            filter,
            checking,
            angle: 0.0,
            cuts,
        };
        view_with(&Theme::dark(), Mode::Updates, 0.0, &cx)
    }

    /// Whether the view the core shows has a node `key` (a node that left
    /// stays in the tree while it fades).
    fn has(c: &SessionCore, key: Key) -> bool {
        find(&c.build(Instant::now()), key).is_some()
    }

    fn fill_of(v: &celestina_ui::View, key: Key) -> Option<Role> {
        let ViewKind::Box { fill, .. } = &find(v, key).expect("a node").kind else {
            panic!("a box");
        };
        *fill
    }

    /// A gauge of a fixed advance per character, for the ellipsis tests.
    struct Fixed(f32);

    impl Gauge for Fixed {
        fn question(&mut self, _: &str, _: f32, _: f32) -> f32 {
            16.0
        }

        fn line(&mut self, text: &str, _: &TextStyle) -> Option<f32> {
            Some(self.0 * text.chars().count() as f32)
        }
    }

    #[test]
    fn chips_stand_for_each_origin_and_only_with_two_origins() {
        let c = step_of(&mixed(2, 1, 3));
        assert!(has(&c, chips_key()));
        for chip in [Filter::All, Filter::Repo, Filter::Aur, Filter::Flatpak] {
            let v = view_with_state(&mixed(2, 1, 3), Filter::All, false, None);
            let node = find(&v, chip_key(chip)).expect("a chip");
            assert!(node.interactive && node.focusable, "{chip:?}");
        }
        // Counts: all, then each origin that has updates.
        let v = view_with_state(&mixed(2, 1, 3), Filter::All, false, None);
        let mut said = Vec::new();
        texts_of(find(&v, chips_key()).expect("chips"), &mut said);
        let said: Vec<&str> = said.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            said,
            ["Todas", "6", "Oficial", "2", "AUR", "1", "Flatpak", "3"]
        );
        // An origin with none has no chip.
        let c = step_of(&mixed(2, 0, 3));
        assert!(has(&c, chip_key(Filter::Repo)) && has(&c, chip_key(Filter::Flatpak)));
        assert!(!has(&c, chip_key(Filter::Aur)));
        // One origin: no chips at all, the split says it.
        for one in [mixed(3, 0, 0), mixed(0, 3, 0), mixed(0, 0, 3)] {
            let c = step_of(&one);
            assert!(!has(&c, chips_key()));
            assert!(!has(&c, chip_key(Filter::All)));
        }
        let v = view_with_state(&mixed(0, 0, 3), Filter::All, false, None);
        let mut said = Vec::new();
        texts_of(find(&v, view::label_key()).expect("label"), &mut said);
        assert_eq!(said[0].0, "3 FLATPAK");
        let v = view_with_state(&mixed(0, 4, 0), Filter::All, false, None);
        let mut said = Vec::new();
        texts_of(find(&v, view::label_key()).expect("label"), &mut said);
        assert_eq!(said[0].0, "4 AUR");
    }

    #[test]
    fn the_pressed_chip_has_the_selected_fill_and_no_border() {
        let snapshot = mixed(2, 1, 3);
        let v = view_with_state(&snapshot, Filter::Flatpak, false, None);
        assert_eq!(
            fill_of(&v, chip_key(Filter::Flatpak)),
            Some(Role::SelectedWash)
        );
        let ViewKind::Box { stroke, .. } = &find(&v, chip_key(Filter::Flatpak)).expect("chip").kind
        else {
            panic!("a box");
        };
        assert_eq!(*stroke, None);
        assert_eq!(fill_of(&v, chip_key(Filter::All)), None);
        assert_eq!(fill_of(&v, chip_key(Filter::Aur)), None);
    }

    #[test]
    fn a_chip_lists_its_origin_only_and_drops_the_origin_caption() {
        let mut c = step_of(&mixed(2, 1, 3));
        for i in 0..6 {
            assert!(has(&c, package_key(i)), "all: row {i}");
            assert!(has(&c, view::package_part_key("origin", i)), "caption {i}");
        }
        assert_eq!(
            click(&mut c, chip_key(Filter::Flatpak)),
            Outcome::Keep { changed: true }
        );
        assert_eq!(c.filter(), Filter::Flatpak);
        for i in 0..3 {
            assert!(!has(&c, package_key(i)), "row {i} is hidden");
        }
        for i in 3..6 {
            assert!(has(&c, package_key(i)), "row {i} is shown");
            assert!(!has(&c, view::package_part_key("origin", i)), "no caption");
        }
        // The texts take the caption's width.
        let texts = rect_of(&c, view::package_part_key("texts", 3));
        let theme = Theme::dark();
        assert!(
            (texts.w - view::text_room(&theme, None)).abs() < 0.5,
            "{}",
            texts.w
        );
        // The size follows the rows listed.
        assert_eq!(c.size(), updates_size(&theme, 3));
        // Todas brings every row back.
        click(&mut c, chip_key(Filter::All));
        assert_eq!(c.size(), updates_size(&theme, 6));
        assert!(has(&c, package_key(0)) && has(&c, view::package_part_key("origin", 0)));
    }

    #[test]
    fn the_text_column_is_what_the_row_leaves() {
        let theme = Theme::dark();
        let c = step_of(&mixed(1, 1, 1));
        for (i, caption) in [
            copy::UPDATES_OFFICIAL,
            copy::UPDATES_AUR,
            copy::UPDATES_ORIGIN_FLATPAK,
        ]
        .into_iter()
        .enumerate()
        {
            let origin = fake_measure(
                caption,
                &text_style(11.0, Weight::Regular, false, Role::TextFaint),
                None,
            )
            .0;
            let texts = rect_of(&c, view::package_part_key("texts", i));
            let room = view::text_room(&theme, Some(origin));
            assert!(
                (texts.w - room).abs() < 0.5,
                "{caption}: {} vs {room}",
                texts.w
            );
        }
        assert_eq!(view::text_room(&theme, None), 344.0);
    }

    #[test]
    fn the_filter_starts_at_all_and_falls_back_when_its_origin_empties() {
        let mut c = step_of(&mixed(2, 1, 3));
        click(&mut c, chip_key(Filter::Aur));
        assert_eq!(c.filter(), Filter::Aur);
        // Leaving and opening again starts at Todas.
        assert_eq!(press(&mut c, ESCAPE), Outcome::Keep { changed: true });
        assert_eq!(click(&mut c, updates_row_key()), Outcome::UpdatesOpened);
        assert_eq!(c.filter(), Filter::All);
        // Its origin empties while it is shown.
        click(&mut c, chip_key(Filter::Aur));
        assert_eq!(c.filter(), Filter::Aur);
        assert!(c.set_updates(&mixed(2, 0, 3), Instant::now()));
        relayout(&mut c);
        assert_eq!(c.filter(), Filter::All);
        assert!(has(&c, package_key(0)) && has(&c, package_key(4)));
        // Down to one origin: the chosen one stays the whole list.
        click(&mut c, chip_key(Filter::Flatpak));
        assert_eq!(c.filter(), Filter::Flatpak);
        assert!(c.set_updates(&mixed(0, 0, 3), Instant::now()));
        assert_eq!(c.filter(), Filter::All);
        assert!(!has(&c, chips_key()));
    }

    #[test]
    fn enter_on_a_chip_selects_it_and_starts_the_list_over() {
        let mut c = step_of(&mixed(60, 0, 60));
        c.scroll.wheel(500.0);
        c.apply(Instant::now());
        assert!(c.scroll.offset() > 0.0);
        c.input.focus_key(&mut c.tree, chip_key(Filter::Flatpak));
        relayout(&mut c);
        assert_eq!(focused(&c), Some(chip_key(Filter::Flatpak)));
        press(&mut c, RETURN);
        assert_eq!(c.filter(), Filter::Flatpak);
        assert_eq!(c.scroll.offset(), 0.0);
        assert_eq!(
            focused(&c),
            Some(chip_key(Filter::Flatpak)),
            "the focus stays"
        );
        // Space does the same.
        c.input.focus_key(&mut c.tree, chip_key(Filter::Repo));
        relayout(&mut c);
        press(&mut c, 0x20);
        assert_eq!(c.filter(), Filter::Repo);
    }

    #[test]
    fn tab_goes_back_chips_recheck_then_the_buttons() {
        let mut c = step_of(&mixed(3, 1, 2));
        let mut order = Vec::new();
        for _ in 0..8 {
            press(&mut c, TAB);
            order.extend(focused(&c));
        }
        let first_lap: Vec<Key> = order.iter().take(7).copied().collect();
        assert_eq!(
            first_lap,
            [
                back_key(),
                chip_key(Filter::All),
                chip_key(Filter::Repo),
                chip_key(Filter::Aur),
                chip_key(Filter::Flatpak),
                recheck_key(),
                flatpak_key(),
            ]
        );
        assert_eq!(order[7], terminal_key());
    }

    #[test]
    fn recheck_sends_the_retry_and_is_off_while_checking() {
        let mut c = step_of(&mixed(2, 0, 0));
        assert_eq!(click(&mut c, recheck_key()), Outcome::UpdatesRetry);
        assert_eq!(c.mode, Mode::Updates, "the step stays");
        // The button: 24 px, the rotate glyph at 14.
        let idle = view_with_state(&mixed(2, 0, 0), Filter::All, false, None);
        let button = find(&idle, recheck_key()).expect("recheck");
        assert!(button.interactive && button.focusable);
        let ViewKind::Icon { key, size, .. } = &button.children[0].kind else {
            panic!("an icon");
        };
        assert_eq!(
            (key.clone(), *size),
            (celestina_paint::IconKey::Semantic("rotate-ccw"), 14.0)
        );
        assert_eq!(
            (rect_of(&c, recheck_key()).w, rect_of(&c, recheck_key()).h),
            (24.0, 24.0)
        );
        assert!(find(&idle, spinner_key()).is_none());
        // Checking: the spinner turns, the text says so, the button is off.
        let busy = view_with_state(&mixed(2, 0, 0), Filter::All, true, None);
        let button = find(&busy, recheck_key()).expect("recheck");
        assert!(!button.interactive && !button.focusable);
        let ViewKind::Icon { tint, .. } = &button.children[0].kind else {
            panic!("an icon");
        };
        assert_eq!(*tint, Some(Role::TextFaint));
        let ViewKind::Icon { key, .. } = &find(&busy, spinner_key()).expect("spinner").kind else {
            panic!("an icon");
        };
        assert_eq!(
            key.clone(),
            celestina_paint::IconKey::Semantic("loader-circle")
        );
        let mut said = Vec::new();
        texts_of(find(&busy, view::label_key()).expect("label"), &mut said);
        assert_eq!(
            said.last(),
            Some(&(copy::UPDATES_CHECKING.to_owned(), Role::TextLo))
        );
        // Through the core: checking turns it off, the end turns it on.
        let now = Instant::now();
        assert!(c.set_checking(true, now));
        relayout(&mut c);
        assert!(has(&c, spinner_key()));
        assert_eq!(
            click(&mut c, recheck_key()),
            Outcome::Keep { changed: false }
        );
        assert!(!c.set_checking(true, now), "no change, no frame");
        assert!(c.set_checking(false, now));
        relayout(&mut c);
        assert!(!has(&c, spinner_key()));
        assert_eq!(click(&mut c, recheck_key()), Outcome::UpdatesRetry);
    }

    #[test]
    fn the_spinner_turns_in_steps_and_rests_under_reduced_motion() {
        let mut c = step_of(&mixed(2, 0, 0));
        let t0 = Instant::now();
        assert_eq!(c.wait(t0), None, "nothing turns at rest");
        c.set_checking(true, t0);
        assert_eq!(c.wait(t0), Some(AMBIENT_FRAME));
        assert!(!c.tick(t0));
        assert!(c.tick(t0 + TURN / 2));
        assert_eq!(c.angle, 180.0);
        assert!(!c.tick(t0 + TURN / 2), "the same step builds nothing");
        c.set_checking(false, t0);
        assert_eq!(c.wait(t0), None);
        // Reduced motion: still.
        let theme = Theme::dark();
        let mut calm = SessionCore::new(&theme, true, t0, &mixed(2, 0, 0));
        calm.mode = Mode::Updates;
        calm.set_checking(true, t0);
        assert_eq!(calm.wait(t0), None);
        assert!(!calm.tick(t0 + TURN / 2));
        assert_eq!(calm.angle, 0.0);
    }

    #[test]
    fn a_session_menu_that_opens_during_a_check_shows_it() {
        let mut c = core_with(&mixed(2, 0, 0));
        // The step is not open: nothing to redraw.
        assert!(!c.set_checking(true, Instant::now()));
        click(&mut c, updates_row_key());
        relayout(&mut c);
        assert!(has(&c, spinner_key()));
    }

    #[test]
    fn the_footer_has_one_or_two_buttons_and_the_accent_goes_to_the_larger_group() {
        let roles = |snapshot: &Snapshot| {
            let v = view_with_state(snapshot, Filter::All, false, None);
            (
                find(&v, terminal_key()).map(|_| fill_of(&v, terminal_key())),
                find(&v, flatpak_key()).map(|_| fill_of(&v, flatpak_key())),
            )
        };
        let (acc, ctl) = (Some(Role::Accent), Some(Role::ControlFill));
        // More system: both, the system one accent and rightmost.
        assert_eq!(roles(&mixed(3, 1, 2)), (Some(acc), Some(ctl)));
        let c = step_of(&mixed(3, 1, 2));
        assert!(rect_of(&c, flatpak_key()).x < rect_of(&c, terminal_key()).x);
        let foot = rect_of(&c, terminal_key());
        let other = rect_of(&c, flatpak_key());
        assert_eq!(
            foot.x - (other.x + other.w),
            Theme::dark().spacing.sm,
            "gap 8"
        );
        // A tie goes to the system.
        assert_eq!(roles(&mixed(2, 0, 2)), (Some(acc), Some(ctl)));
        // More Flatpak: the Flatpak one is accent and rightmost.
        assert_eq!(roles(&mixed(1, 0, 4)), (Some(ctl), Some(acc)));
        let c = step_of(&mixed(1, 0, 4));
        assert!(rect_of(&c, terminal_key()).x < rect_of(&c, flatpak_key()).x);
        // One group: its button alone, in accent.
        assert_eq!(roles(&mixed(2, 1, 0)), (Some(acc), None));
        assert_eq!(roles(&mixed(0, 0, 2)), (None, Some(acc)));
        // The labels and the glyph.
        let v = view_with_state(&mixed(3, 1, 2), Filter::All, false, None);
        let mut said = Vec::new();
        texts_of(find(&v, flatpak_key()).expect("button"), &mut said);
        assert_eq!(said, [(copy::UPDATES_FLATPAK.to_owned(), Role::TextHi)]);
        let ViewKind::Icon { key, .. } = &find(&v, flatpak_key()).expect("b").children[0].kind
        else {
            panic!("an icon");
        };
        assert_eq!(key.clone(), celestina_paint::IconKey::Semantic("terminal"));
        // Both stay inside the card, under the list.
        let list = rect_of(&c, list_key());
        let flat = rect_of(&c, flatpak_key());
        assert!(flat.y >= list.y + list.h && flat.y + flat.h <= c.size().1);
    }

    #[test]
    fn the_flatpak_button_closes_with_its_own_outcome() {
        let mut c = step_of(&mixed(1, 0, 4));
        assert_eq!(
            click(&mut c, flatpak_key()),
            Outcome::UpdateFlatpakInTerminal
        );
        let mut c = step_of(&mixed(1, 0, 4));
        assert_eq!(click(&mut c, terminal_key()), Outcome::UpdateInTerminal);
    }

    #[test]
    fn the_step_is_as_tall_with_chips_as_without() {
        let theme = Theme::dark();
        let with = step_of(&mixed(2, 1, 3));
        assert_eq!(with.size(), updates_size(&theme, 6));
        let without = step_of(&mixed(6, 0, 0));
        assert_eq!(without.size(), updates_size(&theme, 6));
        assert_eq!(with.size(), without.size());
        assert_eq!(rect_of(&with, view::label_key()).h, 28.0);
        assert_eq!(rect_of(&without, view::label_key()).h, 28.0);
        assert!(rect_of(&with, chip_key(Filter::All)).h <= 28.0);
        // The same lists the same height as the layout gives it.
        assert_eq!(rect_of(&with, menu_key()).h, with.size().1);
    }

    #[test]
    fn the_long_list_scrolls_by_the_rows_the_filter_lists() {
        let mut c = step_of(&mixed(100, 0, 3));
        click(&mut c, chip_key(Filter::Flatpak));
        let theme = Theme::dark();
        assert_eq!(c.size(), updates_size(&theme, 3));
        let list = rect_of(&c, list_key());
        assert_eq!(list.h, 3.0 * theme.row_height);
        assert!(
            !c.takes_wheel(list.x + 5.0, list.y + 5.0),
            "three rows do not scroll"
        );
        click(&mut c, chip_key(Filter::All));
        assert!(c.takes_wheel(list.x + 5.0, list.y + 5.0));
    }

    #[test]
    fn long_names_and_versions_are_cut_to_the_column_with_an_ellipsis() {
        let theme = Theme::dark();
        let mut snapshot = mixed(1, 0, 1);
        snapshot.packages[0].name = "n".repeat(120);
        snapshot.packages[0].from = "1.2.3.4.5.6.7.8.9.10.11.12.13.14.15.16.17.18.19.20".to_owned();
        snapshot.packages[0].to = "2.2.3.4.5.6.7.8.9.10.11.12.13.14.15.16.17.18.19.20".to_owned();
        let mut c = step_of(&snapshot);
        let now = Instant::now();
        assert!(c.cuts.is_empty(), "a closure gauge cuts nothing");
        assert!(!c.fit_rows(now, &mut fit));
        let mut gauge = Fixed(7.0);
        assert!(c.fit_rows(now, &mut gauge));
        let caption = 7.0 * "Oficial".len() as f32;
        let room = view::text_room(&theme, Some(caption));
        let cut = c.cuts.get(0, Filter::All).expect("a cut").clone();
        assert!(cut.name.ends_with('\u{2026}'), "{}", cut.name);
        assert!(
            7.0 * cut.name.chars().count() as f32 <= room,
            "the name fits"
        );
        assert!(
            7.0 * (cut.name.chars().count() + 1) as f32 > room,
            "and is the longest"
        );
        let versions = &cut.versions;
        assert!(versions.contains('\u{2026}') && !versions.ends_with('\u{2026}'));
        assert!(
            versions.starts_with("1.2.3") && versions.ends_with("19.20"),
            "{versions}"
        );
        assert!(7.0 * versions.chars().count() as f32 <= room);
        // The short row is whole.
        let short = c.cuts.get(1, Filter::All).expect("a cut");
        assert_eq!(short.name, "pkg1");
        assert_eq!(short.versions, copy::updates_versions("1.0-1", "1.1-1"));
        // The view shows the cut.
        let v = view_with_state(&snapshot, Filter::All, false, Some(&c.cuts));
        let name = find(&v, view::package_part_key("name", 0)).expect("name");
        let mut said = Vec::new();
        texts_of(name, &mut said);
        assert_eq!(said[0].0, cut.name);
        // Nothing new to cut: no rebuild.
        assert!(!c.fit_rows(now, &mut gauge));
        // A filter has its own, wider column (no origin caption).
        click(&mut c, chip_key(Filter::Repo));
        assert!(c.fit_rows(now, &mut gauge));
        let wide = c.cuts.get(0, Filter::Repo).expect("a cut");
        assert!(wide.name.chars().count() > cut.name.chars().count());
        assert!(7.0 * wide.name.chars().count() as f32 <= view::text_room(&theme, None));
        // A new snapshot drops them all.
        assert!(c.set_updates(&mixed(1, 0, 2), now));
        assert!(c.cuts.is_empty());
        // So does a new theme.
        c.fit_rows(now, &mut gauge);
        assert!(!c.cuts.is_empty());
        let mut taller = Theme::dark();
        taller.row_height += 1.0;
        c.set_theme(&taller, now, &mut gauge);
        assert!(c.cuts.is_empty());
    }

    #[test]
    fn only_the_rows_in_the_window_are_cut() {
        let mut c = step_of(&mixed(500, 0, 0));
        assert!(c.fit_rows(Instant::now(), &mut Fixed(7.0)));
        assert!(c.cuts.len() < 20, "{} cuts for 500 rows", c.cuts.len());
        // Scrolling brings new rows in and cuts them in the same call.
        let before = c.cuts.len();
        let list = rect_of(&c, list_key());
        let wheel = InputEvent::Axis {
            x: list.x + 5.0,
            y: list.y + 5.0,
            horizontal: 0.0,
            vertical: 2000.0,
            notches: 0.0,
        };
        assert_eq!(
            c.input(&wheel, Instant::now(), &mut Fixed(7.0)),
            Outcome::Keep { changed: true }
        );
        assert!(c.cuts.len() > before);
        let first = (2000.0 / Theme::dark().row_height) as usize;
        assert!(c.cuts.get(first + 1, Filter::All).is_some());
    }
}
