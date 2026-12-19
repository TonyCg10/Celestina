//! The context menu of an app window (app base, unit A3; the context-menu
//! board of the Cuprita preview): an `xdg_popup` of the window, hung
//! under its anchor with the right edges aligned, the size of the menu and
//! with no drop shadow. The compositor may flip or slide it, and it may leave
//! the window.
//!
//! The menu is level 3 glass: `GlassTint` over the compositor's blur (the
//! opaque fallback without it) inside the `HairlineFloating` edge, its rows
//! concentric with it. The popup sends its blur region in slices that stay
//! inside its radius, and its input region over the menu only.
//!
//! [`MenuCore`] is the menu without its surface: its own tree, the pointer
//! and keyboard state and the item chosen, so the tests drive it without a
//! compositor. [`MenuPopup`] draws it with the window's painter and feeds it
//! the popup's input. The menu does not call the app: it leaves the chosen
//! item in its core and closes, and the host reads it when the window gets
//! `InputEvent::PopupClosed`.
#![forbid(unsafe_code)]

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::{silhouette_slices_within, Painter, Rect, Role, Theme, Weight};
use celestina_tokens::{border, control, icon, opacity, radius, size};
use celestina_ui::{view, Interaction, Key, Tree, UiEvent, View};
use celestina_wayland::{
    AnchorEdge, FrameCx, Gravity, InputEvent, Placement, PopupAction, PopupShell, SurfaceCtl,
};
use taffy::LengthPercentageAuto;

use crate::controls::field::{centred, ghost_ink, part, plate, text_style};
use crate::controls::{state_amounts, StateRoles};
use crate::motion::{LitKeys, Motions};
use crate::{Lit, ViewCx};

#[cfg(test)]
mod tests;

/// The tallest slice of the menu's blur region, logical px: the shell's
/// silhouette step (design §5.2, at most 2 logical px; the Cuprita
/// prototype's `silhouette_slices_within(…, 2)`). No token names it.
const BLUR_STEP: f32 = 2.0;

/// `XKB_KEY_Up` and `XKB_KEY_Down`: they move over the enabled items.
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
/// `XKB_KEY_Return`, `XKB_KEY_KP_Enter` and `XKB_KEY_space`: they choose.
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_SPACE: u32 = 0x20;
/// `XKB_KEY_Escape`: it closes the menu with no choice.
const XKB_KEY_ESCAPE: u32 = 0xff1b;

/// What an item of a menu is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItemKind {
    /// An action.
    Action,
    /// One option of a set; the `current` one is marked with a check and the
    /// accent.
    Choice { current: bool },
    /// An action that destroys something, in the danger tone.
    Destructive,
}

/// One item of a menu ([`crate::AppCx::open_menu`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub kind: MenuItemKind,
    /// A disabled item is shown dimmed; the keys and the pointer skip it.
    pub enabled: bool,
}

/// The window's painter, which a popup's frame borrows too: the window's
/// frame and a popup's never run at once. `None` until the window's first
/// frame makes it.
pub(crate) type SharedPainter = Rc<RefCell<Option<Painter>>>;

/// The menu's card.
fn menu_key() -> Key {
    Key::named("app-menu")
}

/// The row of item `index`.
pub(crate) fn item_key(index: usize) -> Key {
    Key::indexed("app-menu-item", index as u64)
}

/// The check that marks the current choice of the row keyed `row`.
pub(crate) fn check_key(row: Key) -> Key {
    part(row, "check")
}

/// The label of the row keyed `row`.
pub(crate) fn label_key(row: Key) -> Key {
    part(row, "label")
}

/// The logical size of a menu of `count` items: the menu's width, and a row
/// of the control height per item inside the menu's padding. The popup's
/// surface is exactly this: it carries no shadow.
pub(crate) fn menu_size(count: usize) -> (f32, f32) {
    (
        control::MENU_WIDTH,
        count as f32 * size::CONTROL_HEIGHT + 2.0 * control::MENU_PADDING,
    )
}

/// The menu hangs from the bottom-right corner of `anchor` (logical px of
/// the window), growing down and left, the extra-small spacing below it (the
/// preview's `+ 4`); the compositor may flip and slide it.
pub(crate) fn placement(anchor: Rect, theme: &Theme) -> Placement {
    Placement {
        anchor,
        anchor_edge: AnchorEdge::BottomRight,
        gravity: Gravity::BottomLeft,
        offset: (0, theme.spacing.xs.round() as i32),
    }
}

/// The fill of level 3 glass, which the menu and the label share:
/// `GlassTint` over the compositor's blur, the opaque fallback without it.
pub(crate) fn glass_fill(blur: bool) -> Role {
    if blur {
        Role::GlassTint
    } else {
        Role::CompositorGlassFallback
    }
}

/// The blur region of a level 3 glass surface covering `whole` at `radius`:
/// slices that stay inside its rounded corners.
pub(crate) fn glass_blur_region(whole: Rect, radius: f32) -> Vec<Rect> {
    silhouette_slices_within(whole, radius, BLUR_STEP)
}

/// The menu of `items`: level 3 glass (`GlassTint`, or the opaque fallback
/// when the compositor cannot `blur`) inside the floating hairline, with the
/// large radius, the menu's padding and one row per item.
fn menu_view(items: &[MenuItem], blur: bool, cx: &ViewCx<'_>) -> View {
    let (w, h) = menu_size(items.len());
    view::col(menu_key())
        .fill(glass_fill(blur))
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::LG)
        .clip()
        .size(w, h)
        .padding(control::MENU_PADDING)
        .children(
            items
                .iter()
                .enumerate()
                .map(|(index, item)| item_row(index, item, cx)),
        )
}

/// The row of item `index`, the preview's `.mi`: the control height, the
/// menu-row radius, the label and, on the current choice, a check. Its plate
/// is nothing at rest and `SurfaceHover` under the pointer, held down
/// `ControlPressed`; the current choice rests on `BadgeAccentFill` and lifts
/// to `SurfaceSelected`. A disabled row is dimmed and takes nothing.
fn item_row(index: usize, item: &MenuItem, cx: &ViewCx<'_>) -> View {
    let key = item_key(index);
    let current = item.kind == MenuItemKind::Choice { current: true };
    let lit = if item.enabled {
        cx.lit(key)
    } else {
        Lit::default()
    };
    let ink = if current {
        StateRoles {
            rest: Role::BadgeAccentFill,
            hover: Role::SurfaceSelected,
            pressed: Role::SurfaceSelected,
        }
        .ink(state_amounts(cx, key, 0, lit))
    } else {
        ghost_ink(cx, key, lit, Role::ControlPressed)
    };
    let tone = if !item.enabled {
        Role::TextFaint
    } else {
        match item.kind {
            MenuItemKind::Action | MenuItemKind::Choice { current: false } => Role::TextHi,
            MenuItemKind::Choice { current: true } => Role::AccentLink,
            MenuItemKind::Destructive => Role::Danger,
        }
    };
    let mut label = view::text(
        label_key(key),
        &item.label,
        text_style(cx.theme.type_scale.body, Weight::Regular, tone),
    )
    .grow();
    label.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut row = centred(view::draw(key, plate(control::MENU_ROW_RADIUS, ink)))
        .radius(control::MENU_ROW_RADIUS)
        .height(size::CONTROL_HEIGHT)
        .padding_xy(cx.theme.spacing.md, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(label);
    if current {
        row = row.child(view::icon(check_key(key), "check", icon::SM).tint(Role::AccentLink));
    }
    if item.enabled {
        row.interactive().focusable()
    } else {
        row.opacity(opacity::DISABLED_CONTENT)
    }
}

/// What the menu does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuOutcome {
    /// Stays open; `changed` when its look did (a frame is due).
    Keep { changed: bool },
    /// Closes; the item chosen, if one was, waits in the core.
    Close,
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
            tree: Tree::new(reduced_motion, theme),
            input: Interaction::new(),
            motions: Motions::default(),
            focus_first: keyboard,
            picked: None,
        }
    }

    /// The node the menu was opened on.
    pub(crate) fn anchor(&self) -> Key {
        self.anchor
    }

    /// The logical size of the menu, which its popup takes.
    pub(crate) fn size(&self) -> (f32, f32) {
        menu_size(self.items.len())
    }

    /// The item chosen, once: the host takes it when the popup is gone.
    pub(crate) fn take_pick(&mut self) -> Option<usize> {
        self.picked.take()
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

    /// The view at `now`, with the material `blur` asks for.
    fn view(&self, now: Instant, blur: bool) -> View {
        let cx = ViewCx {
            theme: &self.theme,
            size: self.size(),
            text_scale: self.text_scale,
            reduced_motion: self.reduced_motion,
            activated: true,
            now,
            window: None,
            lit: LitKeys::of(&self.tree, self.tree.highlight()),
            motions: &self.motions,
        };
        self.motions.begin();
        let view = menu_view(&self.items, blur, &cx);
        self.motions.end();
        view
    }

    /// Builds and applies the view at `now`; the first build of a menu
    /// opened from the keyboard focuses its first item.
    fn build(&mut self, now: Instant, blur: bool) {
        let view = self.view(now, blur);
        self.tree.apply(view, now);
        if std::mem::take(&mut self.focus_first) {
            let current = self.items.iter().position(|item| {
                item.enabled && item.kind == MenuItemKind::Choice { current: true }
            });
            let first = current.or_else(|| self.enabled().next());
            if let Some(index) = first {
                self.input.focus_key(&mut self.tree, item_key(index));
            }
        }
    }

    /// Whether the tree or a row's plate moves at `now`.
    fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.motions.is_animating(now)
    }

    /// The indices of the enabled items, in order.
    fn enabled(&self) -> impl DoubleEndedIterator<Item = usize> + '_ {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.enabled)
            .map(|(index, _)| index)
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
    /// the ends; with none focused, Down takes the first and Up the last.
    /// Whether it moved.
    fn step(&mut self, down: bool) -> bool {
        let at = self.focused();
        let next = match (at, down) {
            (None, true) => self.enabled().next(),
            (None, false) => self.enabled().next_back(),
            (Some(at), true) => self.enabled().find(|&index| index > at),
            (Some(at), false) => self.enabled().rev().find(|&index| index < at),
        };
        next.is_some_and(|index| self.input.focus_key(&mut self.tree, item_key(index)))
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
                changed: self.step(keysym == XKB_KEY_DOWN),
            },
            InputEvent::Key {
                keysym: XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE,
                pressed: true,
                ..
            } => match self.focused() {
                Some(index) => {
                    self.picked = Some(index);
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
                            self.picked = Some(index);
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
        self.build(now, true);
        self.tree.layout_measured(self.size(), measure);
    }

    #[cfg(test)]
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The view the next frame would build at `now`, over the blur.
    #[cfg(test)]
    pub(crate) fn view_at(&self, now: Instant) -> View {
        self.view(now, true)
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
}

impl MenuPopup {
    pub(crate) fn new(core: Rc<RefCell<MenuCore>>, painter: SharedPainter) -> MenuPopup {
        MenuPopup { core, painter }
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
        core.set_theme(painter.theme());
        core.build(now, cx.blur_available);
        core.tree.layout(cx.size, painter.text(), dpr);
        if let Some(fault) = core.tree.take_fault() {
            tracing::warn!(%fault, "menu: layout fault");
        }
        painter.begin(cx.size, dpr, cx.blur_available);
        core.tree.paint(painter, now);
        painter.end();
        let whole = Rect::whole(cx.size);
        if cx.blur_available {
            cx.ctl
                .set_blur_region(&glass_blur_region(whole, radius::LG));
        }
        cx.ctl.set_input_region(&[whole]);
        if core.is_animating(now) {
            cx.ctl.request_redraw();
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) -> PopupAction {
        let Ok(mut core) = self.core.try_borrow_mut() else {
            return PopupAction::Keep;
        };
        match core.input(&ev, Instant::now()) {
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
