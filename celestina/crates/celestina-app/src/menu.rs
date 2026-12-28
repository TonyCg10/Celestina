//! The context menu of an app window (app base, unit A3; the context-menu
//! board of the Cuprita preview): an `xdg_popup` of the window, hung
//! under its anchor with the right edges aligned, the size of the menu and
//! with no drop shadow. The compositor may flip or slide it, and it may leave
//! the window.
//!
//! The menu is the liquid itself: the compositor's blur with the rim the
//! painter draws on it (the opaque fallback inside the `HairlineFloating`
//! edge without the blur), its rows concentric with it. The popup sends its blur region in slices that stay
//! inside its radius, and its input region over the menu only.
//!
//! [`MenuCore`] is the menu without its surface: its own tree, the pointer
//! and keyboard state and the item chosen, so the tests drive it without a
//! compositor. [`MenuPopup`] draws it with the window's painter and feeds it
//! the popup's input. The menu does not call the app: it leaves the chosen
//! item in its core and closes, and the host reads it when the window gets
//! `InputEvent::PopupClosed`.
//!
//! A menu that closes (a choice, Escape, a press in the window, its parent
//! closing) leaves as app content swaps out: its surface stays
//! the swap-out step while what it shows fades and blurs, without the
//! compositor's blur and deaf to input, then the popup closes itself. Under
//! reduced motion, and when the compositor dismisses it, it goes at once.
#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_tokens::generated::motion;
use celestina_ui::{blur_reach, Motion, SWAP_BLUR};

pub(crate) use celestina_app_kit::menu::{glass_blur_region, placement, placement_at};
use celestina_app_kit::menu::{
    item_key, menu_size, menu_view as menu_rows, step_selectable, submenu_entry,
};
pub use celestina_app_kit::menu::{MenuIcon, MenuItem, MenuItemKind};
use celestina_paint::{Painter, Rect, Role, Theme};
use celestina_ui::{Interaction, Key, Tree, UiEvent, View};
use celestina_wayland::{
    AnchorEdge, FrameCx, Gravity, InputEvent, Placement, PopupAction, PopupId, PopupShell,
    SurfaceCtl,
};

use crate::controls::field::ghost_ink;
use crate::controls::{state_amounts, StateRoles};
use crate::motion::{LitKeys, Motions};
use crate::ViewCx;

#[cfg(test)]
mod tests;

/// `XKB_KEY_Up` and `XKB_KEY_Down`: they move over the enabled items.
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
/// `XKB_KEY_Left` and `XKB_KEY_Right`: they leave and enter a submenu.
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;
/// `XKB_KEY_Return`, `XKB_KEY_KP_Enter` and `XKB_KEY_space`: they choose.
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_SPACE: u32 = 0x20;
/// `XKB_KEY_Escape`: it closes the menu with no choice.
const XKB_KEY_ESCAPE: u32 = 0xff1b;

/// The window's painter, which a popup's frame borrows too: the window's
/// frame and a popup's never run at once. `None` until the window's first
/// frame makes it.
pub(crate) type SharedPainter = Rc<RefCell<Option<Painter>>>;

/// The menu of `items` on the liquid; each selectable row's plate takes its
/// states from the row's pointer glide.
fn menu_view(items: &[MenuItem], cx: &ViewCx<'_>) -> View {
    menu_rows(items, cx.theme, &mut |index, item| {
        let key = item_key(index);
        let lit = cx.lit(key);
        if item.kind == (MenuItemKind::Choice { current: true }) {
            StateRoles {
                rest: Role::SelectedWash,
                hover: Role::SurfaceHover,
                pressed: Role::RowPressed,
            }
            .ink(state_amounts(cx, key, 0, lit))
        } else {
            ghost_ink(cx, key, lit, Role::ControlPressed)
        }
    })
}

/// What the menu does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuOutcome {
    /// Stays open; `changed` when its look did (a frame is due).
    Keep { changed: bool },
    /// Closes; the item chosen, if one was, waits in the core.
    Close,
}

/// The share of a reveal at which a menu's glass is half faded in (its fade
/// runs over 0.2..0.7 of it).
const GLASS_AFTER: f32 = 0.45;

/// A menu's tree: it opens fading in sharpening, as app content swaps.
fn menu_tree(reduced_motion: bool, theme: &Theme) -> Tree {
    let mut tree = Tree::new(reduced_motion, theme);
    tree.reveal_by_fading();
    tree.fade_in_first();
    tree
}

/// The menu without its surface.
pub(crate) struct MenuCore {
    anchor: Key,
    items: Vec<MenuItem>,
    theme: Theme,
    text_scale: f32,
    reduced_motion: bool,
    tree: Tree,
    input: Interaction,
    motions: Motions,
    /// Opened from the keyboard and not drawn yet: the first frame focuses
    /// the current choice, or the first enabled item.
    focus_first: bool,
    /// The item chosen, until the host takes it.
    picked: Option<usize>,
    /// The row whose submenu has the keys, and the item focused inside it.
    /// Its popup is [`MenuPopup`]'s.
    entered: Option<(usize, Option<usize>)>,
    /// The submenu's popup is open for the entered row.
    sub_open: bool,
    /// When its first frame was built: the menu fades in from then.
    opened: Option<Instant>,
    /// When it started leaving ([`MenuCore::leave`]).
    leaving: Option<Instant>,
    /// Its own popup, once open: it closes itself after it left.
    pub(crate) popup: Option<PopupId>,
}

impl MenuCore {
    /// The menu of `items` opened on `anchor` in `theme`, at `text_scale`
    /// (already in the theme's type) and under `reduced_motion`. Opened from
    /// the `keyboard`, it starts with an item focused.
    pub(crate) fn new(
        anchor: Key,
        items: Vec<MenuItem>,
        theme: &Theme,
        text_scale: f32,
        reduced_motion: bool,
        keyboard: bool,
    ) -> MenuCore {
        MenuCore {
            anchor,
            items,
            theme: theme.clone(),
            text_scale,
            reduced_motion,
            tree: menu_tree(reduced_motion, theme),
            input: Interaction::new(),
            motions: Motions::default(),
            focus_first: keyboard,
            picked: None,
            entered: None,
            sub_open: false,
            opened: None,
            leaving: None,
            popup: None,
        }
    }

    /// Starts leaving at `now`, once; `false` under reduced motion, when it
    /// has to close at once.
    pub(crate) fn leave(&mut self, now: Instant) -> bool {
        if self.reduced_motion {
            return false;
        }
        self.leaving.get_or_insert(now);
        true
    }

    /// How far it has left at `now`: its opacity and blur, `None` while it
    /// does not leave. Its time is up once the opacity is 0.
    pub(crate) fn exit_at(&self, now: Instant) -> Option<(f32, f32)> {
        let elapsed = now.saturating_duration_since(self.leaving?);
        let out = self.theme.motion.ms(motion::SWAP_OUT_MS);
        let share = (elapsed.as_secs_f32() / out.as_secs_f32()).min(1.0);
        Some((1.0 - share, SWAP_BLUR * share))
    }

    /// The menu of `items` that is the submenu of this one: the same look,
    /// the same anchor.
    fn child(&self, items: Vec<MenuItem>) -> MenuCore {
        MenuCore::new(
            self.anchor,
            items,
            &self.theme,
            self.text_scale,
            self.reduced_motion,
            false,
        )
    }

    /// The index [`App::menu_picked`](crate::App::menu_picked) gets for item
    /// `child` of the submenu of `row`, or for `row` itself when `child` is
    /// `None`: items counted depth first, a row with a submenu before its
    /// children.
    fn flat_index(&self, row: usize, child: Option<usize>) -> usize {
        let before: usize = self.items[..row]
            .iter()
            .map(|item| 1 + item.submenu.len())
            .sum();
        before + child.map_or(0, |child| 1 + child)
    }

    /// The submenu that should open and has not: its row, its items and
    /// where it hangs (the row's right, level with its top less the padding;
    /// the compositor flips it left when it would leave the screen).
    fn sub_request(&mut self) -> Option<(usize, Vec<MenuItem>, Placement)> {
        let (row, _) = self.entered.filter(|_| !self.sub_open)?;
        let at = self.tree.rect(self.tree.node_by_key(item_key(row))?);
        let anchor = Rect {
            x: 0.0,
            y: at.y - self.theme.metrics.plate_padding,
            w: self.size().0,
            h: at.h,
        };
        self.sub_open = true;
        let placement = Placement {
            anchor,
            anchor_edge: AnchorEdge::TopRight,
            gravity: Gravity::BottomRight,
            offset: (0, 0),
        };
        Some((row, self.items[row].submenu.clone(), placement))
    }

    /// The submenu's popup is gone (`row` was entered): the keys come back
    /// to the menu. Whether the menu closes, a child having been chosen.
    fn sub_closed(&mut self) -> bool {
        self.sub_open = false;
        self.entered = self.entered.filter(|_| self.picked.is_some());
        self.picked.is_some()
    }

    /// Item `child` of the entered submenu was chosen with the pointer.
    fn pick_child(&mut self, child: usize) {
        if let Some((row, _)) = self.entered {
            self.picked = Some(self.flat_index(row, Some(child)));
        }
    }

    /// Focuses item `at` of this (sub)menu, as the keys of its parent move it.
    fn focus_item(&mut self, at: Option<usize>) -> bool {
        at.filter(|&index| self.focused() != Some(index))
            .is_some_and(|index| self.input.focus_key(&mut self.tree, item_key(index)))
    }

    /// The node the menu was opened on.
    pub(crate) fn anchor(&self) -> Key {
        self.anchor
    }

    /// The logical size of the menu, which its popup takes.
    pub(crate) fn size(&self) -> (f32, f32) {
        menu_size(&self.items, &self.theme)
    }

    /// The item chosen, once: the host takes it when the popup is gone.
    pub(crate) fn take_pick(&mut self) -> Option<usize> {
        self.picked.take()
    }

    /// Chooses item `index`, as a press on it does.
    #[cfg(test)]
    pub(crate) fn pick(&mut self, index: usize) {
        self.picked = Some(index);
    }

    /// Forgets the item chosen: the window is closing.
    pub(crate) fn cancel(&mut self) {
        self.picked = None;
    }

    /// Follows the painter's theme (a new text scale).
    fn set_theme(&mut self, theme: &Theme) {
        if *theme != self.theme {
            self.theme = theme.clone();
            self.tree.set_theme(theme);
        }
    }

    /// The view at `now`.
    fn view(&self, now: Instant) -> View {
        let cx = ViewCx {
            theme: &self.theme,
            size: self.size(),
            text_scale: self.text_scale,
            reduced_motion: self.reduced_motion,
            activated: true,
            scale: 1.0,
            now,
            window: None,
            lit: LitKeys::of(&self.tree, self.tree.highlight()),
            motions: &self.motions,
        };
        self.motions.begin();
        let view = menu_view(&self.items, &cx);
        self.motions.end();
        view
    }

    /// Builds and applies the view at `now`; the first build of a menu
    /// opened from the keyboard focuses its first item.
    fn build(&mut self, now: Instant) {
        self.opened.get_or_insert(now);
        let view = self.view(now);
        self.tree.apply(view, now);
        if std::mem::take(&mut self.focus_first) {
            let current = self.items.iter().position(|item| {
                item.selectable() && item.kind == MenuItemKind::Choice { current: true }
            });
            let first = current.or_else(|| step_selectable(&self.items, None, true));
            if let Some(index) = first {
                self.input.focus_key(&mut self.tree, item_key(index));
            }
        }
    }

    /// Whether the tree or a row's plate moves at `now`.
    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.motions.is_animating(now)
    }

    /// The index of the item whose row `key` is.
    fn index_of(&self, key: Key) -> Option<usize> {
        (0..self.items.len()).find(|&index| item_key(index) == key)
    }

    /// The index of the item that has the keyboard focus.
    fn focused(&self) -> Option<usize> {
        let node = self.tree.highlight().focused?;
        self.index_of(self.tree.key_of(node))
    }

    /// Moves the focus to the next enabled item `down` or up, stopping at
    /// the ends. Whether it moved.
    fn step(&mut self, down: bool) -> bool {
        step_selectable(&self.items, self.focused(), down)
            .is_some_and(|index| self.input.focus_key(&mut self.tree, item_key(index)))
    }

    /// Gives the keys to the submenu of `row`. Whether it has one.
    fn enter(&mut self, row: Option<usize>) -> bool {
        self.entered = row
            .and_then(|row| submenu_entry(&self.items, row))
            .or(self.entered);
        row.is_some_and(|row| self.entered.is_some_and(|(at, _)| at == row))
    }

    /// Moves inside the entered submenu, stopping at the ends. Whether it moved.
    fn sub_step(&mut self, down: bool) -> bool {
        let Some((row, at)) = self.entered else {
            return false;
        };
        let next = step_selectable(&self.items[row].submenu, at, down);
        if next.is_some() {
            self.entered = Some((row, next));
        }
        next.is_some()
    }

    /// The row whose submenu has the keys, and the item focused inside it.
    #[cfg(test)]
    pub(crate) fn entered(&self) -> Option<(usize, Option<usize>)> {
        self.entered
    }

    /// Handles one event of the popup. Up and Down (and their repeats) move
    /// over the enabled items; Enter and Space choose the focused one, a
    /// click the one under the pointer; Escape closes. Every other key is
    /// taken and does nothing: no key of an open menu reaches the window.
    pub(crate) fn input(&mut self, ev: &InputEvent, now: Instant) -> MenuOutcome {
        match *ev {
            InputEvent::Key {
                keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
                pressed: true,
                ..
            }
            | InputEvent::KeyRepeat {
                keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
                ..
            } => MenuOutcome::Keep {
                changed: if self.entered.is_some() {
                    self.sub_step(keysym == XKB_KEY_DOWN)
                } else {
                    self.step(keysym == XKB_KEY_DOWN)
                },
            },
            InputEvent::Key {
                keysym: XKB_KEY_RIGHT,
                pressed: true,
                ..
            } => MenuOutcome::Keep {
                changed: self.entered.is_none() && self.enter(self.focused()),
            },
            InputEvent::Key {
                keysym: XKB_KEY_LEFT,
                pressed: true,
                ..
            } => MenuOutcome::Keep {
                changed: self.entered.take().is_some(),
            },
            InputEvent::Key {
                keysym: XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE,
                pressed: true,
                ..
            } if self.entered.is_some() => match self.entered {
                Some((row, Some(child))) => {
                    self.picked = Some(self.flat_index(row, Some(child)));
                    MenuOutcome::Close
                }
                _ => MenuOutcome::Keep { changed: false },
            },
            InputEvent::Key {
                keysym: XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE,
                pressed: true,
                ..
            } => match self.focused() {
                Some(row) if self.enter(Some(row)) => MenuOutcome::Keep { changed: true },
                Some(index) => {
                    self.picked = Some(self.flat_index(index, None));
                    MenuOutcome::Close
                }
                None => MenuOutcome::Keep { changed: false },
            },
            InputEvent::Key {
                keysym: XKB_KEY_ESCAPE,
                pressed: true,
                ..
            } => MenuOutcome::Close,
            InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. } => {
                let before = self.tree.highlight();
                let events = self.input.pointer(&mut self.tree, ev, now);
                for event in &events {
                    if let UiEvent::Click(key) = *event {
                        if let Some(index) = self.index_of(key) {
                            if self.enter(Some(index)) {
                                return MenuOutcome::Keep { changed: true };
                            }
                            self.picked = Some(self.flat_index(index, None));
                            return MenuOutcome::Close;
                        }
                    }
                }
                MenuOutcome::Keep {
                    changed: !events.is_empty() || self.tree.highlight() != before,
                }
            }
            _ => MenuOutcome::Keep { changed: false },
        }
    }

    /// Builds and lays out the menu at `now` with `measure` instead of the
    /// painter's text system, as a frame does.
    #[cfg(test)]
    pub(crate) fn lay_out_measured(
        &mut self,
        now: Instant,
        measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) {
        self.build(now);
        self.tree.layout_measured(self.size(), measure);
    }

    #[cfg(test)]
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The view the next frame would build at `now`.
    #[cfg(test)]
    pub(crate) fn view_at(&self, now: Instant) -> View {
        self.view(now)
    }

    /// The key of the row that has the keyboard focus.
    #[cfg(test)]
    pub(crate) fn focused_key(&self) -> Option<Key> {
        self.focused().map(item_key)
    }
}

/// The menu as a popup of the window, drawn with the window's painter.
pub(crate) struct MenuPopup {
    core: Rc<RefCell<MenuCore>>,
    painter: SharedPainter,
    /// The popup of the entered row's submenu, and that row.
    sub: Option<(PopupId, usize)>,
    /// The menu this one is the submenu of: it takes the focus its keys
    /// move and the choice made here.
    parent: Option<Rc<RefCell<MenuCore>>>,
}

impl MenuPopup {
    pub(crate) fn new(core: Rc<RefCell<MenuCore>>, painter: SharedPainter) -> MenuPopup {
        MenuPopup {
            core,
            painter,
            sub: None,
            parent: None,
        }
    }

    /// Opens the submenu popup the core asks for, without a grab: the keys
    /// stay with this menu and move through the core's `entered`.
    fn open_sub(&mut self, core: &mut MenuCore, ctl: &mut SurfaceCtl<'_>) {
        let Some((row, items, placement)) = core.sub_request() else {
            return;
        };
        let sub = core.child(items);
        let size = sub.size();
        let shell_core = Rc::new(RefCell::new(sub));
        let shell = MenuPopup {
            core: Rc::clone(&shell_core),
            painter: Rc::clone(&self.painter),
            sub: None,
            parent: Some(Rc::clone(&self.core)),
        };
        let id = ctl.open_passive_popup(placement, size, Box::new(shell));
        if let Ok(mut sub) = shell_core.try_borrow_mut() {
            sub.popup = Some(id);
        }
        self.sub = Some((id, row));
    }
}

/// After an input of the menu `core`: a submenu hands its pick to its
/// `parent`; the top menu (no parent) keeps it for the host, which takes it
/// when the popup closes.
pub(crate) fn hand_pick_up(core: &mut MenuCore, parent: Option<&Rc<RefCell<MenuCore>>>) {
    let Some(parent) = parent else {
        return;
    };
    if let Some(child) = core.take_pick() {
        if let Ok(mut parent) = parent.try_borrow_mut() {
            parent.pick_child(child);
        }
    }
}

impl PopupShell for MenuPopup {
    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        // Every measure below goes through this borrow of the painter: a
        // second borrow inside the frame would fail.
        let (Ok(mut core), Ok(mut slot)) =
            (self.core.try_borrow_mut(), self.painter.try_borrow_mut())
        else {
            tracing::warn!("menu: the painter or the menu is in use; frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        // The window drew a frame before anything could open a menu.
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let (now, dpr) = (cx.now, cx.scale as f32);
        // A submenu leaves with its menu, which closes it.
        let parent_leaving = self
            .parent
            .as_ref()
            .and_then(|parent| parent.try_borrow().ok()?.leaving);
        if let Some(at) = parent_leaving {
            core.leaving.get_or_insert(at);
        }
        core.set_theme(painter.theme());
        core.build(now);
        let entered = self
            .parent
            .as_ref()
            .and_then(|parent| parent.try_borrow().ok()?.entered)
            .and_then(|(_, at)| at);
        if core.focus_item(entered) {
            cx.ctl.request_redraw();
        }
        core.tree.layout(cx.size, painter.text(), dpr);
        if let Some(fault) = core.tree.take_fault() {
            tracing::warn!(%fault, "menu: layout fault");
        }
        let whole = Rect::whole(cx.size);
        painter.begin(cx.size, dpr, cx.blur_available);
        let exit = core.exit_at(now);
        match exit {
            Some((opacity, blur)) => {
                painter.push_state();
                painter.opacity(opacity);
                let tree = &mut core.tree;
                painter.layer(blur_reach(whole, blur), blur, &mut |p| tree.paint(p, now));
                painter.pop_state();
            }
            None => core.tree.paint(painter, now),
        }
        painter.end();
        // The compositor's blur is all or nothing: it comes once the glass
        // fading in over it is half there, not as a bare blur first, and it
        // goes as the menu starts leaving.
        if exit.is_some() {
            cx.ctl.set_blur_region(&[]);
        } else if cx.blur_available
            && core.opened.is_some_and(|at| {
                now >= at
                    + Motion::Normal
                        .duration(&core.theme.motion)
                        .mul_f32(GLASS_AFTER)
            })
        {
            cx.ctl
                .set_blur_region(&glass_blur_region(whole, painter.theme().radius_lg));
        }
        cx.ctl.set_input_region(&[whole]);
        if let Some((sub, _)) = self.sub.filter(|_| exit.is_some()) {
            cx.ctl.redraw_popup(sub);
        }
        match (exit, core.popup) {
            (Some((opacity, _)), Some(id)) if opacity <= 0.0 => {
                if parent_leaving.is_none() {
                    cx.ctl.close_popup(id);
                }
            }
            _ if exit.is_some() || core.is_animating(now) => cx.ctl.request_redraw(),
            _ => {}
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) -> PopupAction {
        // A handle of its own, so the borrow below leaves `self` free.
        let mine = Rc::clone(&self.core);
        let Ok(mut core) = mine.try_borrow_mut() else {
            return PopupAction::Keep;
        };
        if let InputEvent::PopupClosed { id, .. } = ev {
            if self.sub.is_some_and(|(sub, _)| sub == id) {
                self.sub = None;
                if core.sub_closed() {
                    return PopupAction::Close;
                }
                ctl.request_redraw();
            }
            return PopupAction::Keep;
        }
        if core.leaving.is_some() {
            return PopupAction::Keep;
        }
        let now = Instant::now();
        let outcome = core.input(&ev, now);
        hand_pick_up(&mut core, self.parent.as_ref());
        let wanted = core.entered.map(|(row, _)| row);
        if let Some((id, row)) = self.sub.filter(|&(_, row)| wanted != Some(row)) {
            ctl.close_popup(id);
            core.sub_open = false;
            self.sub = None;
            tracing::trace!(row, "menu: submenu left");
        }
        self.open_sub(&mut core, ctl);
        match outcome {
            MenuOutcome::Close if core.leave(now) => {
                // A submenu's choice closes its menu: both leave together.
                let parent = self.parent.as_ref().and_then(|p| p.try_borrow_mut().ok());
                if let Some(mut parent) = parent {
                    parent.leave(now);
                    if let Some(id) = parent.popup {
                        ctl.redraw_popup(id);
                    }
                }
                ctl.request_redraw();
                PopupAction::Keep
            }
            MenuOutcome::Close => PopupAction::Close,
            MenuOutcome::Keep { changed } => {
                if changed {
                    ctl.request_redraw();
                }
                PopupAction::Keep
            }
        }
    }

    fn dismissed(&mut self) {
        tracing::debug!("menu: dismissed by the compositor");
    }
}
