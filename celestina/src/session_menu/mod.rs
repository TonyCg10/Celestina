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
//! opens a step in the same sheet, 420 px wide, with the pending packages and
//! the button that updates in the terminal. The app owns the pending list:
//! the core only reads the snapshot it was given.

mod view;

use std::time::Instant;

use celestina_paint::Theme;
use celestina_shell::{session::PowerAction, updates::Snapshot};
use celestina_ui::{Interaction, Key, Scroll, Tree, UiEvent};
use celestina_wayland::InputEvent;

pub use view::{
    ask_key, back_key, cancel_key, confirm_key, confirm_size, divider_key, do_key, list_key,
    list_size, menu_key, package_key, question_width, retry_key, row_kind, terminal_key,
    updates_row_extra, updates_row_key, updates_size, view, RowKind, LIST_CAP,
};
use view::{step_size_of, view_with, UpdatesCx};

use crate::{command::Verb, copy, island::menu::menu_events};

/// The menu's width, logical px.
pub const MENU_W: f32 = 240.0;
/// The updates step's width, logical px.
pub const UPDATES_W: f32 = 420.0;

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
    /// The accent button: the sheet closes and the app opens the terminal
    /// to update.
    UpdateInTerminal,
}

/// Measures a wrapped question: `(text, font size, width)` to its height.
pub type Fit<'f> = dyn FnMut(&str, f32, f32) -> f32 + 'f;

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
        };
        core.apply(now);
        core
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
            Mode::Updates => step_size_of(&self.theme, &self.updates),
        }
    }

    /// Builds the view of the mode and gives it to the tree.
    fn apply(&mut self, now: Instant) {
        self.now_unix = unix_now();
        let (rows, window) = (
            self.updates.count(),
            view::list_height(&self.theme, self.updates.count(), self.updates.has_error()),
        );
        self.scroll
            .set_extent(rows as f32 * self.theme.row_height, window);
        let cx = UpdatesCx {
            snapshot: &self.updates,
            now_unix: self.now_unix,
            scroll: self.scroll.offset(),
        };
        let v = view_with(&self.theme, self.mode, self.question_h, &cx);
        self.tree.apply(v, now);
    }

    fn show(&mut self, mode: Mode, now: Instant, fit: &mut Fit<'_>) {
        self.mode = mode;
        self.question_h = match mode.action().and_then(SessionAction::ask) {
            Some(ask) => fit(ask, self.theme.type_scale.body, question_width(&self.theme)),
            None => 0.0,
        };
        self.apply(now);
    }

    /// Takes in the pending updates the app last said; whether the look
    /// changed. A step whose list is gone (nothing pending, or no failure to
    /// say) goes back to the list.
    pub fn set_updates(&mut self, snapshot: &Snapshot, now: Instant) -> bool {
        if *snapshot == self.updates {
            return false;
        }
        self.updates = snapshot.clone();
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
        }
        true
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
        let window = view::list_height(&self.theme, self.updates.count(), self.updates.has_error());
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
        if let Some(ask) = self.mode.action().and_then(SessionAction::ask) {
            self.question_h = fit(ask, theme.type_scale.body, question_width(theme));
        }
        self.apply(now);
        true
    }

    /// Handles one event; `fit` is the caller's measure.
    pub fn input(&mut self, ev: &InputEvent, now: Instant, fit: &mut Fit<'_>) -> Outcome {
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
        let mut changed = !events.is_empty();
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
                | UiEvent::SliderChanged(..) => {}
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
            } else if key == retry_key() {
                Some(Outcome::UpdatesRetry)
            } else {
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

    /// The menu's tree (the sheet reads its subtitle's place from it).
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Whether the body's own animations (hover, focus) still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now)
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

    use super::*;
    use crate::island::view::text_style;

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
                assert_eq!(r.h, theme.row_height);
                r.y
            })
            .collect();
        let divider = rect_of(&core, divider_key());
        assert_eq!(divider.h, 1.0 + 2.0 * theme.spacing.xs);
        let subtitle = rect_of(&core, crate::sheet::subtitle::row_key());
        assert_eq!(
            (subtitle.y, subtitle.h),
            (theme.spacing.xs, crate::sheet::subtitle::SUBTITLE_H)
        );
        assert_eq!(ys[0], subtitle.y + subtitle.h, "the rows start under it");
        assert!(ys[0] < ys[1] && ys[1] < divider.y && divider.y < ys[2]);
        assert!(ys[2] < ys[3] && ys[3] < ys[4]);
        assert_eq!(ys[2], divider.y + divider.h);
        assert_eq!(
            ys[4] + theme.row_height + theme.spacing.sm,
            size.1,
            "the card ends under the last row"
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
            rect_of(&c, SessionAction::LogOut.key()).y + theme.row_height
        );
        assert_eq!(card.h, view::card_height(&theme, 16.0));
        // The way back shrinks it again.
        click(&mut c, cancel_key());
        assert_eq!(c.size(), list);
    }

    #[test]
    fn a_double_click_on_a_dangerous_row_never_reaches_its_action() {
        let theme = Theme::dark();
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
                    button.y >= row.y + theme.row_height,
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

    #[test]
    fn the_confirm_card_uses_the_danger_roles() {
        let theme = Theme::dark();
        let v = view(&theme, Mode::Confirm(SessionAction::Reboot), 16.0);
        let card = find(&v, confirm_key()).expect("the card");
        assert_eq!(
            card.kind,
            ViewKind::Box {
                fill: Some(Role::DangerFill),
                stroke: Some(Role::DangerBorder),
                stroke_width: 1.0,
                haze: false,
                radius: theme.radius_button
            }
        );
        let ask = find(card, ask_key()).expect("the question");
        let ViewKind::Text { text, style, .. } = &ask.kind else {
            panic!("a text");
        };
        assert_eq!(
            (text.as_str(), style.role),
            (copy::SESSION_ASK_REBOOT, Role::DangerFillInk)
        );
        let fill = |k| match find(card, k).map(|n| &n.kind) {
            Some(ViewKind::Box { fill, .. }) => *fill,
            other => panic!("{other:?}"),
        };
        assert_eq!(fill(cancel_key()), Some(Role::ControlFill));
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
        assert_eq!(lock.y, divider.y + divider.h, "then the divider, then Lock");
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
        // The label line: the split on the left, the age on the right.
        let mut said = Vec::new();
        texts_of(find(&v, view::label_key()).expect("label"), &mut said);
        assert_eq!(
            said,
            [
                (copy::updates_split(1, 1).to_uppercase(), Role::TextFaint),
                (copy::updates_checked(12), Role::TextLo)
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
        assert_eq!(
            said,
            [(copy::UPDATES_IN_TERMINAL.to_owned(), Role::AccentInk)]
        );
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
                (copy::UPDATES_OFFLINE.to_owned(), Role::DangerFillInk),
                (copy::updates_last_try(2), Role::DangerFillInk),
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
}
