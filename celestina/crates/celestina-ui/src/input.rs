//! Interaction: hit-test, hover and press with the recoil, click, scroll,
//! keyboard focus in Tab order, activation and Escape.
//!
//! `Interaction` keeps the hovered, pressed and focused nodes and mirrors
//! them into the tree (`Tree::set_highlight`) after every event, so the
//! paint walk needs no other input; the tree forgets ids it prunes, and
//! `Interaction` reads the mirror back before each event.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::Rect;
use celestina_wayland::{CursorShape, InputEvent, Modifiers};

use crate::{
    curve::{Motion, ONE_UI},
    editor::{EditorId, EditorOp},
    editor_input::{editor_edit, editor_id, is_editor},
    field::{EditOp, FieldId},
    highlight::{Highlight, Plate},
    key::Key,
    pointer::{area_spec, takes, Areas, PointerEvent, PointerPhase, BTN_RIGHT},
    tree::{NodeId, Tree},
    view::ViewKind,
};

/// Linux `BTN_LEFT`; the only button that presses and clicks.
pub const BTN_LEFT: u32 = 0x110;
/// Linux `BTN_MIDDLE`; it clicks ([`UiEvent::MiddleClick`]) but never presses.
pub const BTN_MIDDLE: u32 = 0x112;

pub(crate) const XKB_KEY_SPACE: u32 = 0x20;
pub(crate) const XKB_KEY_TAB: u32 = 0xff09;
pub(crate) const XKB_KEY_RETURN: u32 = 0xff0d;
pub(crate) const XKB_KEY_KP_ENTER: u32 = 0xff8d;
pub(crate) const XKB_KEY_ESCAPE: u32 = 0xff1b;
pub(crate) const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const XKB_KEY_BACKSPACE: u32 = 0xff08;
pub(crate) const XKB_KEY_HOME: u32 = 0xff50;
pub(crate) const XKB_KEY_LEFT: u32 = 0xff51;
pub(crate) const XKB_KEY_UP: u32 = 0xff52;
pub(crate) const XKB_KEY_RIGHT: u32 = 0xff53;
pub(crate) const XKB_KEY_DOWN: u32 = 0xff54;
pub(crate) const XKB_KEY_PAGE_UP: u32 = 0xff55;
pub(crate) const XKB_KEY_PAGE_DOWN: u32 = 0xff56;
pub(crate) const XKB_KEY_END: u32 = 0xff57;
const XKB_KEY_DELETE: u32 = 0xffff;
const XKB_KEY_LOWER_A: u32 = 0x61;
const XKB_KEY_UPPER_A: u32 = 0x41;
const XKB_KEY_CONTROL_L: u32 = 0xffe3;
const XKB_KEY_CONTROL_R: u32 = 0xffe4;
const XKB_KEY_SHIFT_L: u32 = 0xffe1;
const XKB_KEY_SHIFT_R: u32 = 0xffe2;

/// What the user did, naming the node by its key.
#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    /// A left press and release inside the same interactive node.
    Click(Key),
    /// A middle press and release inside the same interactive node.
    MiddleClick(Key),
    HoverChanged(Key, bool),
    /// Enter or Space on the focused node.
    Activate(Key),
    /// The Escape key; the surface decides what it closes.
    Escape,
    /// The action button of the window's notice fired (a click, or Enter or
    /// Space with the focus on it): the id the app gave it. The notice has
    /// gone.
    NoticeAction(u32),
    /// A scroll over the topmost interactive node: horizontal, vertical,
    /// in logical px.
    Scroll(Key, f32, f32),
    /// An edit changed the text, the cursor, the selection or the
    /// composition of the field the product named so; the product reads the
    /// text through `Tree::field`.
    FieldChanged(FieldId),
    /// An edit, a motion, a press or a scroll changed the editor the
    /// product named so; it drains the edits with `TextEditor::take_changes`.
    EditorChanged(EditorId),
    /// A press, a drag or a key moved the slider keyed so to this level;
    /// the tree already shows it.
    SliderChanged(Key, u8),
    /// A list key the focused node (keyed so) did not use itself: no field
    /// edit, slider move, Tab, Activate or Escape took it. The product's
    /// list moves its cursor with it. Repeats of a held key arrive too, but for
    /// [`ListKey::Char`].
    Key(Key, ListKey, KeyMods),
    /// The pointer, pressed on the node keyed so, moved past the drag
    /// threshold: the product may start a drag of it now (the app host
    /// sends it; `Interaction` never does).
    DragStart(Key),
    /// The drag the product started from the node keyed so is over.
    /// `dropped`: a target took it (also when it cancelled afterwards).
    DragEnded {
        key: Key,
        dropped: bool,
    },
    /// A drag of the type the window takes is over the node keyed so,
    /// one the product accepts drops on; `None` when it is over none, or
    /// left (the app host sends it).
    DropHover {
        key: Option<Key>,
    },
    /// The bytes dropped on the node keyed so, exactly as the drag's
    /// source wrote them (the app host sends it).
    Dropped {
        key: Key,
        bytes: Vec<u8>,
    },
    /// The pointer over, or captured by, the pointer area keyed so
    /// (`view::pointer_area`).
    Pointer(Key, PointerEvent),
}

/// The keys a product's list or table answers to when the focused node does
/// not use them (see [`UiEvent::Key`]). Enter and Space stay
/// [`UiEvent::Activate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    /// A character typed, with no Ctrl, Alt or Super, not Space and not
    /// repeated, on a node that is no field, editor or pointer area: a
    /// list jumps to the name it starts.
    Char(char),
}

/// The modifiers held with a [`ListKey`] or a pointer area's event. Alt or
/// Super held means no [`UiEvent::Key`] at all, so they are not here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
}

/// The list key a key event is, with its modifiers; `None` for any other
/// key and when Alt or Super is held.
fn list_key(keysym: u32, m: Modifiers) -> Option<(ListKey, KeyMods)> {
    if m.alt || m.logo {
        return None;
    }
    let key = match keysym {
        XKB_KEY_UP => ListKey::Up,
        XKB_KEY_DOWN => ListKey::Down,
        XKB_KEY_LEFT => ListKey::Left,
        XKB_KEY_RIGHT => ListKey::Right,
        XKB_KEY_HOME => ListKey::Home,
        XKB_KEY_END => ListKey::End,
        XKB_KEY_PAGE_UP => ListKey::PageUp,
        XKB_KEY_PAGE_DOWN => ListKey::PageDown,
        XKB_KEY_DELETE => ListKey::Delete,
        XKB_KEY_BACKSPACE => ListKey::Backspace,
        _ => return None,
    };
    Some((
        key,
        KeyMods {
            shift: m.shift,
            ctrl: m.ctrl,
        },
    ))
}

/// The one printable character `utf8` is, unless Ctrl, Alt or Super is held.
fn typed(utf8: Option<&str>, m: Modifiers) -> Option<char> {
    let mut chars = utf8?.chars();
    let c = chars
        .next()
        .filter(|c| !c.is_control() && !c.is_whitespace())?;
    (chars.next().is_none() && !m.ctrl && !m.alt && !m.logo).then_some(c)
}

/// The lowercase letter a key event is (or a square bracket, which walks an
/// editor's marks), unless Ctrl, Alt or Super is held.
fn letter(keysym: u32, m: Modifiers) -> Option<char> {
    if m.ctrl || m.alt || m.logo {
        return None;
    }
    match keysym {
        0x61..=0x7a => char::from_u32(keysym),
        0x41..=0x5a => char::from_u32(keysym + 0x20),
        0x5b | 0x5d => char::from_u32(keysym),
        _ => None,
    }
}

/// The pointer and keyboard state of one surface.
#[derive(Debug, Default)]
pub struct Interaction {
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    /// The node a middle press began on.
    middle: Option<NodeId>,
    focused: Option<NodeId>,
    ring_shown: bool,
    /// Where the pointer last was over this surface; `None` once it left.
    pointer: Option<(f32, f32)>,
    /// Shift and Ctrl held; with Ctrl a wheel over an editor is the
    /// product's (text size). See [`Interaction::track_mods`].
    mods: KeyMods,
    areas: Areas,
}

impl Interaction {
    /// Where the pointer last was over this surface, logical px; `None`
    /// once it left.
    pub fn pointer_at(&self) -> Option<(f32, f32)> {
        self.pointer
    }

    pub fn new() -> Interaction {
        Interaction::default()
    }

    /// Pointer events only (others are ignored): hit-tests the topmost
    /// interactive node, emits `HoverChanged` on enter and leave, starts
    /// the press recoil (scale → the theme's press scale, `Fast`) on a left
    /// press, restores it (→ 1, `Slow`) on release or leave, emits `Click`
    /// on a release inside the pressed node and `Scroll` for an axis event.
    /// A left press on a text field focuses it and places its cursor (no
    /// recoil), and motion while it is held selects (`FieldChanged`). A
    /// left press on a slider sets the level under the pointer, motion
    /// while it is held drags it (saturating past the track's ends, on or
    /// off the node) and the release sets it where it lands, each emitting
    /// `SliderChanged` when the level changes; a slider neither recoils,
    /// takes the focus on a press, nor clicks. A pointer area neither
    /// recoils nor clicks either: it hears [`UiEvent::Pointer`], and a press
    /// of a button it takes captures the pointer until that button's
    /// release (`crate::pointer`).
    pub fn pointer(&mut self, tree: &mut Tree, ev: &InputEvent, now: Instant) -> Vec<UiEvent> {
        self.sync(tree);
        let mut out = Vec::new();
        match *ev {
            InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. }
            | InputEvent::Axis { x, y, .. } => self.pointer = Some((x, y)),
            InputEvent::PointerLeave => self.pointer = None,
            _ => {}
        }
        if self.areas.captured(tree, ev, self.mods, &mut out) {
            self.publish(tree);
            tree.glide_lifts(now);
            return out;
        }
        match *ev {
            InputEvent::PointerMotion { x, y } => {
                let hit = hit(tree, x, y, now);
                self.hover(tree, hit, &mut out);
                self.hover_areas(tree, true, &mut out);
                if let Some(id) = self.pressed.filter(|&p| is_field(tree, p)) {
                    self.edit_at(tree, id, x, EditOp::PointerDrag, &mut out);
                }
                if let Some(id) = self.pressed.filter(|&p| is_slider(tree, p)) {
                    slide_to(tree, id, x, &mut out);
                }
                if let Some(id) = self.pressed.filter(|&p| is_editor(tree, p)) {
                    edit_editor_at(tree, id, x, y, |x, y| EditorOp::Drag { x, y }, &mut out);
                }
            }
            InputEvent::PointerPress { x, y, button, .. } => {
                self.ring_shown = false;
                self.hover(tree, hit(tree, x, y, now), &mut out);
                self.hover_areas(tree, false, &mut out);
                if let Some(id) =
                    press_hit(tree, x, y, now).and_then(|id| right_area(tree, id, button))
                {
                    if let Some(press) = self.areas.press(tree, id, ev, now, self.mods) {
                        out.push(press);
                        if tree.slot(id).is_some_and(|s| s.focusable) {
                            self.focused = Some(id);
                        }
                    }
                } else if button == BTN_MIDDLE {
                    self.middle = press_hit(tree, x, y, now);
                } else if button == BTN_LEFT && self.pressed.is_none() {
                    if let Some(id) = press_hit(tree, x, y, now) {
                        self.pressed = Some(id);
                        if is_field(tree, id) {
                            self.focused = Some(id);
                            self.edit_at(tree, id, x, EditOp::PointerDown, &mut out);
                        } else if is_editor(tree, id) {
                            self.focused = Some(id);
                            let press = |x, y| EditorOp::Press { x, y, now };
                            edit_editor_at(tree, id, x, y, press, &mut out);
                        } else if is_slider(tree, id) {
                            slide_to(tree, id, x, &mut out);
                        } else {
                            recoil(tree, id, press_scale(tree, id), Motion::Fast, now);
                        }
                    }
                }
            }
            InputEvent::PointerRelease { x, y, button, .. } => {
                self.hover(tree, hit(tree, x, y, now), &mut out);
                self.hover_areas(tree, false, &mut out);
                if button == BTN_MIDDLE {
                    if let Some(id) = self.middle.take() {
                        if press_hit(tree, x, y, now) == Some(id) {
                            out.push(UiEvent::MiddleClick(tree.key_of(id)));
                        }
                    }
                }
                if button == BTN_LEFT {
                    if let Some(id) = self.pressed.take() {
                        if is_slider(tree, id) {
                            slide_to(tree, id, x, &mut out);
                        } else if is_editor(tree, id) {
                            // A press in an editor placed the cursor: it
                            // neither recoils nor clicks.
                        } else {
                            recoil(tree, id, 1.0, Motion::Slow, now);
                            if press_hit(tree, x, y, now) == Some(id) {
                                out.push(UiEvent::Click(tree.key_of(id)));
                            }
                        }
                    }
                }
            }
            InputEvent::PointerLeave => {
                self.hover(tree, None, &mut out);
                self.hover_areas(tree, false, &mut out);
                self.middle = None;
                if let Some(id) = self.pressed.take().filter(|&p| !is_slider(tree, p)) {
                    recoil(tree, id, 1.0, Motion::Slow, now);
                }
            }
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                notches,
            } => {
                self.hover(tree, hit(tree, x, y, now), &mut out);
                self.hover_areas(tree, false, &mut out);
                if let Some(id) = press_hit(tree, x, y, now) {
                    let turn = (horizontal, vertical, notches);
                    if let Some(wheel) = self.areas.wheel(tree, id, (x, y), turn, self.mods) {
                        out.push(wheel);
                    } else if is_editor(tree, id) && !self.mods.ctrl {
                        let wheel = |_, _| EditorOp::Wheel {
                            dx: horizontal,
                            dy: vertical,
                        };
                        edit_editor_at(tree, id, x, y, wheel, &mut out);
                    } else {
                        out.push(UiEvent::Scroll(tree.key_of(id), horizontal, vertical));
                    }
                }
            }
            _ => {}
        }
        self.publish(tree);
        tree.glide_lifts(now);
        out
    }

    /// Hit-tests again at the pointer's last position, for a frame whose
    /// layout or scroll offsets moved under a still pointer: the hover
    /// follows what is under it now, with `HoverChanged` only when the
    /// hovered node changes (so a glide emits one pair per row crossed).
    /// Nothing while the pointer is away.
    pub fn rehover(&mut self, tree: &mut Tree, now: Instant) -> Vec<UiEvent> {
        let mut out = Vec::new();
        let Some((x, y)) = self.pointer else {
            return out;
        };
        self.sync(tree);
        self.hover(tree, hit(tree, x, y, now), &mut out);
        self.hover_areas(tree, false, &mut out);
        self.publish(tree);
        tree.glide_lifts(now);
        out
    }

    /// The cursor the pointer areas ask for after the last pointer event:
    /// the captured area's drag cursor, else the region or cursor of the
    /// hovered one; `None` over no area, so the surface picks its own.
    pub fn cursor(&self, tree: &Tree) -> Option<CursorShape> {
        self.areas.cursor(tree, self.pointer)
    }

    /// Escape pressed while a pointer area holds a capture: the capture
    /// ends with [`crate::PointerPhase::Cancel`], which is returned, and the
    /// key does nothing else. `None` for any other event or with nothing
    /// captured. A surface whose shortcuts see keys before
    /// [`Interaction::key`] asks this first.
    pub fn cancel_capture(&mut self, ev: &InputEvent) -> Option<UiEvent> {
        let escape = matches!(
            ev,
            InputEvent::Key {
                keysym: XKB_KEY_ESCAPE,
                pressed: true,
                ..
            }
        );
        if escape {
            self.areas.cancel(self.mods)
        } else {
            None
        }
    }

    /// The pointer areas follow the hovered node; `moved` is a motion.
    fn hover_areas(&mut self, tree: &Tree, moved: bool, out: &mut Vec<UiEvent>) {
        let hovered = self.hovered;
        self.areas
            .hover(tree, hovered, self.pointer, moved, self.mods, out);
    }

    /// Key and focus events only: Tab and Shift+Tab (`ISO_Left_Tab`, or Tab
    /// with Shift held) cycle the focus through the focusable nodes in tree
    /// order; Enter, keypad Enter and Space emit `Activate` for the focused
    /// node; Escape emits `Escape`; `FocusLost` clears the focus.
    ///
    /// While a text field has the focus it consumes the keys it edits with
    /// (see [`Interaction::field_consumes`]) and they do nothing else:
    /// printable keys, Space included, insert; the left and right arrows
    /// (Ctrl by word, Shift to select), Home, End, Backspace and Delete (Ctrl by word) move
    /// and delete; Ctrl+A selects all. Tab, Enter, Escape and the up and down
    /// arrows pass through to the rules above and to the surface. The input
    /// method's `Preedit` and `CommitText` and the clipboard's `Paste` edit
    /// the focused field too; without one they are dropped.
    ///
    /// While an enabled slider has the focus it consumes its keys (see
    /// [`Interaction::slider_consumes`]): the arrows, Page Up, Page Down,
    /// Home and End move its level, emitting `SliderChanged` when it
    /// changes.
    ///
    /// A key no rule above used reaches the product as [`UiEvent::Key`] when
    /// it is an arrow, Home, End, Page Up, Page Down, Delete, BackSpace or a
    /// character typed ([`ListKey::Char`], never on a repeat), with the focused node's key (nothing focused, nothing emitted) and no
    /// Alt or Super held.
    ///
    /// A `KeyRepeat` is a held key repeating: only a focused field's edits, a
    /// focused slider's moves and [`UiEvent::Key`] take it, so a held Space
    /// types spaces in a field. Tab, Enter, Escape and Space on anything else
    /// act on their press only, so their repeats do nothing.
    pub fn key(&mut self, tree: &mut Tree, ev: &InputEvent) -> Vec<UiEvent> {
        self.sync(tree);
        if reveals_ring(ev) {
            self.ring_shown = true;
        }
        self.track_mods(ev);
        if let Some(cancel) = self.cancel_capture(ev) {
            return vec![cancel];
        }
        let mut out = Vec::new();
        if let Some((id, op)) = editor_edit(tree, self.focused, ev) {
            if let Some(editor) = tree.slot_mut(id).and_then(|s| s.editor.as_deref_mut()) {
                if editor.edit(op) {
                    out.extend(editor_id(tree, id).map(UiEvent::EditorChanged));
                }
            }
            self.publish(tree);
            return out;
        }
        if let Some((id, op)) = field_edit(tree, self.focused, ev) {
            if let Some(field) = tree.slot_mut(id).and_then(|s| s.field.as_mut()) {
                if field.edit(op) {
                    out.extend(field_id(tree, id).map(UiEvent::FieldChanged));
                }
            }
            self.publish(tree);
            return out;
        }
        if let Some((id, value)) = slider_key(tree, self.focused, ev) {
            set_slider(tree, id, value, &mut out);
            self.publish(tree);
            return out;
        }
        match ev {
            InputEvent::Key {
                keysym,
                utf8,
                modifiers,
                pressed: true,
                ..
            } => match *keysym {
                XKB_KEY_TAB if modifiers.shift => self.cycle_focus(tree, -1),
                XKB_KEY_TAB => self.cycle_focus(tree, 1),
                XKB_KEY_ISO_LEFT_TAB => self.cycle_focus(tree, -1),
                XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE => {
                    if let Some(id) = self.focused.filter(|&f| tree.is_shown(f)) {
                        out.push(UiEvent::Activate(tree.key_of(id)));
                    }
                }
                XKB_KEY_ESCAPE => out.push(UiEvent::Escape),
                _ => {
                    self.push_list_key(tree, *keysym, *modifiers, utf8.as_deref(), false, &mut out)
                }
            },
            InputEvent::KeyRepeat {
                keysym, modifiers, ..
            } => self.push_list_key(tree, *keysym, *modifiers, None, true, &mut out),
            InputEvent::FocusLost => self.focused = None,
            _ => {}
        }
        self.publish(tree);
        out
    }

    /// Shows the focus ring when `ev` is Tab or Shift+Tab, for a surface
    /// that handles some keys before [`Interaction::key`] (its shortcuts, a
    /// group's arrows, a slider's keys): only Tab makes the focus seen.
    pub fn note_key(&mut self, tree: &mut Tree, ev: &InputEvent) {
        self.track_mods(ev);
        self.sync(tree);
        if reveals_ring(ev) && !self.ring_shown {
            self.ring_shown = true;
            self.publish(tree);
        }
    }

    /// Whether Shift and Ctrl are held after `ev`. A key carries the
    /// modifiers from before it when the compositor sends `wl_keyboard.key`
    /// ahead of `modifiers` (smithay at Melibea's pin), so a modifier's own
    /// press and release decide, and other keys only confirm. Called from
    /// `note_key` too: a shortcut such as Ctrl+F stops before
    /// [`Interaction::key`].
    fn track_mods(&mut self, ev: &InputEvent) {
        match ev {
            InputEvent::Key {
                keysym: XKB_KEY_CONTROL_L | XKB_KEY_CONTROL_R,
                pressed,
                ..
            } => self.mods.ctrl = *pressed,
            InputEvent::Key {
                keysym: XKB_KEY_SHIFT_L | XKB_KEY_SHIFT_R,
                pressed,
                ..
            } => self.mods.shift = *pressed,
            InputEvent::Modifiers(m)
            | InputEvent::Key { modifiers: m, .. }
            | InputEvent::KeyRepeat { modifiers: m, .. } => {
                self.mods = KeyMods {
                    shift: m.shift,
                    ctrl: m.ctrl,
                }
            }
            InputEvent::FocusLost => self.mods = KeyMods::default(),
            _ => {}
        }
    }

    /// Emits [`UiEvent::Key`] for a list key the focused node did not use; a
    /// letter or what `utf8` typed only on the press, never on a `repeat`.
    fn push_list_key(
        &self,
        tree: &Tree,
        keysym: u32,
        m: Modifiers,
        utf8: Option<&str>,
        repeat: bool,
        out: &mut Vec<UiEvent>,
    ) {
        let Some(id) = self.focused.filter(|&f| tree.is_shown(f)) else {
            return;
        };
        if let Some((key, mods)) = list_key(keysym, m) {
            out.push(UiEvent::Key(tree.key_of(id), key, mods));
        } else if area_spec(tree, id).is_some() {
            if let Some(letter) = letter(keysym, m).filter(|_| !repeat) {
                out.push(UiEvent::Pointer(
                    tree.key_of(id),
                    PointerEvent {
                        phase: PointerPhase::Letter(letter),
                        pos: (0.0, 0.0),
                        button: None,
                        mods: KeyMods {
                            shift: m.shift,
                            ctrl: false,
                        },
                        clicks: 0,
                    },
                ));
            }
        } else if let Some(c) = typed(utf8, m).filter(|_| !repeat) {
            let mods = KeyMods {
                shift: m.shift,
                ctrl: false,
            };
            out.push(UiEvent::Key(tree.key_of(id), ListKey::Char(c), mods));
        }
    }

    /// Focuses the shown focusable node keyed `key`, the way a surface
    /// restores the keyboard's place after it replaced the node that had it.
    /// Returns whether such a node exists; the focus is left alone when not.
    pub fn focus_key(&mut self, tree: &mut Tree, key: Key) -> bool {
        self.sync(tree);
        let Some(id) = focus_order(tree)
            .into_iter()
            .find(|&id| tree.key_of(id) == key)
        else {
            return false;
        };
        self.focused = Some(id);
        self.publish(tree);
        true
    }

    /// Whether the focused text field edits with the key event `ev`, so the
    /// surface leaves it alone instead of treating it as a shortcut.
    pub fn field_consumes(&self, tree: &Tree, ev: &InputEvent) -> bool {
        field_edit(tree, tree.highlight().focused, ev).is_some()
    }

    /// Whether the focused editor edits or moves with the key event `ev`,
    /// so the surface leaves it alone instead of treating it as a shortcut.
    pub fn editor_consumes(&self, tree: &Tree, ev: &InputEvent) -> bool {
        editor_edit(tree, tree.highlight().focused, ev).is_some()
    }

    /// Whether the focused slider moves with the key event `ev`, so the
    /// surface leaves it alone instead of treating it as a shortcut; a
    /// slider already at the end a key moves to still takes the key.
    pub fn slider_consumes(&self, tree: &Tree, ev: &InputEvent) -> bool {
        slider_key(tree, tree.highlight().focused, ev).is_some()
    }

    /// Edits field node `id` with `op` for a pointer at window x `x`.
    fn edit_at(
        &self,
        tree: &mut Tree,
        id: NodeId,
        x: f32,
        op: fn(f32) -> EditOp,
        out: &mut Vec<UiEvent>,
    ) {
        let Some(slot) = tree.slot_mut(id) else {
            return;
        };
        let Some(field) = slot.field.as_mut() else {
            return;
        };
        let local = x - slot.rect.x + field.scroll_x();
        if field.edit(op(local)) {
            out.extend(field_id(tree, id).map(UiEvent::FieldChanged));
        }
    }

    /// Takes back the state published last time, as the tree has kept it:
    /// reconciliation keeps the ids of surviving keys, drops the focus of
    /// leaving nodes and forgets pruned ids before any reuse.
    fn sync(&mut self, tree: &Tree) {
        let h = tree.highlight();
        self.hovered = h.hovered;
        self.pressed = h.pressed;
        self.focused = h.focused;
        self.ring_shown = h.ring_shown;
    }

    fn hover(&mut self, tree: &Tree, new: Option<NodeId>, out: &mut Vec<UiEvent>) {
        if new == self.hovered {
            return;
        }
        if let Some(old) = self.hovered {
            out.push(UiEvent::HoverChanged(tree.key_of(old), false));
        }
        if let Some(id) = new {
            out.push(UiEvent::HoverChanged(tree.key_of(id), true));
        }
        self.hovered = new;
    }

    /// Moves the focus `step` places through the focus order, wrapping;
    /// from nothing, Tab goes to the first and Shift+Tab to the last.
    fn cycle_focus(&mut self, tree: &Tree, step: isize) {
        let order = focus_order(tree);
        let count = order.len();
        if count == 0 {
            self.focused = None;
            return;
        }
        let current = self
            .focused
            .and_then(|f| order.iter().position(|&id| id == f));
        let next = match current {
            Some(i) => (i as isize + step).rem_euclid(count as isize) as usize,
            None if step > 0 => 0,
            None => count - 1,
        };
        self.focused = order.get(next).copied();
    }

    fn publish(&self, tree: &mut Tree) {
        tree.set_highlight(Highlight {
            hovered: self.hovered,
            pressed: self.pressed,
            focused: self.focused,
            ring_shown: self.ring_shown,
        });
    }
}

/// Whether key event `ev` shows the focus ring: Tab or Shift+Tab
/// (`ISO_Left_Tab`) pressed or repeating, and nothing else (the author's
/// rule of 2026-12-19: Space, arrows, shortcuts and clicks frame nothing).
fn reveals_ring(ev: &InputEvent) -> bool {
    match ev {
        InputEvent::Key {
            keysym,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat { keysym, .. } => {
            matches!(*keysym, XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB)
        }
        _ => false,
    }
}

/// The area a press of `button` on `id` is the area's: `id` itself when it
/// is one; for the right button, which nothing else answers, the nearest
/// area above an interactive node that takes it (the menu of a row).
fn right_area(tree: &Tree, id: NodeId, button: u32) -> Option<NodeId> {
    if is_area(tree, id) {
        return Some(id);
    }
    if button != BTN_RIGHT {
        return None;
    }
    let mut at = tree.parent_of(id);
    while let Some(up) = at {
        if area_spec(tree, up).is_some_and(|spec| takes(spec, button)) {
            return Some(up);
        }
        at = tree.parent_of(up);
    }
    None
}

fn is_area(tree: &Tree, id: NodeId) -> bool {
    area_spec(tree, id).is_some()
}

fn is_field(tree: &Tree, id: NodeId) -> bool {
    tree.slot(id).is_some_and(|s| s.field.is_some())
}

impl Tree {
    /// Whether the node holding the keyboard focus is a text field, which
    /// takes plain letters, Space and the editing keys before a shortcut.
    pub fn field_focused(&self) -> bool {
        self.highlight().focused.is_some_and(|f| is_field(self, f))
    }

    /// Whether the focused node is a text field or an editor.
    pub fn text_focused(&self) -> bool {
        self.highlight()
            .focused
            .is_some_and(|f| is_field(self, f) || is_editor(self, f))
    }
}

/// Edits editor node `id` with `op` at window (`x`, `y`) made node-local.
fn edit_editor_at(
    tree: &mut Tree,
    id: NodeId,
    x: f32,
    y: f32,
    op: impl FnOnce(f32, f32) -> EditorOp,
    out: &mut Vec<UiEvent>,
) {
    let Some(slot) = tree.slot_mut(id) else {
        return;
    };
    let (lx, ly) = (x - slot.rect.x, y - slot.rect.y);
    let Some(editor) = slot.editor.as_deref_mut() else {
        return;
    };
    if editor.edit(op(lx, ly)) {
        out.extend(editor_id(tree, id).map(UiEvent::EditorChanged));
    }
}

fn is_slider(tree: &Tree, id: NodeId) -> bool {
    tree.slot(id)
        .is_some_and(|s| matches!(s.kind, ViewKind::Slider(_)))
}

/// Moves slider node `id` to the level a pointer at window x `x` names.
fn slide_to(tree: &mut Tree, id: NodeId, x: f32, out: &mut Vec<UiEvent>) {
    let metrics = tree.slider_metrics;
    if let Some(rect) = tree.slot(id).map(|s| s.rect) {
        set_slider(tree, id, metrics.value_at(rect, x), out);
    }
}

/// Sets enabled slider node `id` to `value`, emitting `SliderChanged` when
/// the level changes.
fn set_slider(tree: &mut Tree, id: NodeId, value: u8, out: &mut Vec<UiEvent>) {
    let Some(slot) = tree.slot_mut(id) else {
        return;
    };
    let ViewKind::Slider(slider) = &mut slot.kind else {
        return;
    };
    if !slider.enabled() || slider.value() == value {
        return;
    }
    *slider = slider.with_value(value);
    out.push(UiEvent::SliderChanged(slot.key, slider.value()));
}

/// The node and the level the focused node, when it is a shown, enabled
/// slider, moves to with the key event `ev`.
fn slider_key(tree: &Tree, focused: Option<NodeId>, ev: &InputEvent) -> Option<(NodeId, u8)> {
    let id = focused.filter(|&f| tree.is_shown(f))?;
    let ViewKind::Slider(slider) = tree.slot(id)?.kind else {
        return None;
    };
    let (InputEvent::Key {
        keysym,
        modifiers,
        pressed: true,
        ..
    }
    | InputEvent::KeyRepeat {
        keysym, modifiers, ..
    }) = ev
    else {
        return None;
    };
    if !slider.enabled() {
        return None;
    }
    Some((id, slider.key_value(*keysym, *modifiers)?))
}

fn field_id(tree: &Tree, id: NodeId) -> Option<FieldId> {
    match tree.slot(id)?.kind {
        ViewKind::Field { id, .. } => Some(id),
        _ => None,
    }
}

/// The edit the focused node, when it is a shown text field, makes with the
/// key event `ev`.
fn field_edit(tree: &Tree, focused: Option<NodeId>, ev: &InputEvent) -> Option<(NodeId, EditOp)> {
    let id = focused.filter(|&f| tree.is_shown(f) && is_field(tree, f))?;
    let op = match ev {
        InputEvent::Key {
            keysym,
            utf8,
            modifiers,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym,
            utf8,
            modifiers,
            ..
        } => key_to_edit(*keysym, utf8.as_deref(), *modifiers)?,
        InputEvent::Preedit { text, cursor } => EditOp::Preedit {
            text: text.clone(),
            cursor: *cursor,
        },
        InputEvent::CommitText(text) => EditOp::CommitPreedit(text.clone()),
        InputEvent::Paste(text) => EditOp::Paste(text.clone()),
        _ => return None,
    };
    Some((id, op))
}

/// What a field does with a key press, if it takes the key at all.
fn key_to_edit(keysym: u32, utf8: Option<&str>, m: Modifiers) -> Option<EditOp> {
    let (select, word) = (m.shift, m.ctrl);
    let plain = !m.ctrl && !m.alt && !m.logo;
    match keysym {
        XKB_KEY_LEFT if !m.alt && !m.logo => Some(EditOp::Left { select, word }),
        XKB_KEY_RIGHT if !m.alt && !m.logo => Some(EditOp::Right { select, word }),
        XKB_KEY_HOME if !m.alt && !m.logo => Some(EditOp::Home { select }),
        XKB_KEY_END if !m.alt && !m.logo => Some(EditOp::End { select }),
        XKB_KEY_BACKSPACE if m.ctrl && !m.alt && !m.logo => Some(EditOp::DeleteWordBack),
        XKB_KEY_DELETE if m.ctrl && !m.alt && !m.logo => Some(EditOp::DeleteWordForward),
        XKB_KEY_BACKSPACE if plain => Some(EditOp::Backspace),
        XKB_KEY_DELETE if plain => Some(EditOp::Delete),
        XKB_KEY_LOWER_A | XKB_KEY_UPPER_A if m.ctrl && !m.alt && !m.logo => Some(EditOp::SelectAll),
        _ => utf8
            .filter(|s| plain && !s.is_empty() && !s.chars().any(char::is_control))
            .map(|s| EditOp::Insert(s.to_owned())),
    }
}

/// The focusable nodes in tree order, leaving out hidden and leaving
/// subtrees and the hover-only nodes.
pub(crate) fn focus_order(tree: &Tree) -> Vec<NodeId> {
    let mut order = Vec::new();
    let mut stack: Vec<NodeId> = tree.roots.iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        let Some(slot) = tree.slot(id) else {
            continue;
        };
        if slot.hidden() || slot.leaving {
            continue;
        }
        if slot.focusable && !slot.hover_only {
            order.push(id);
        }
        stack.extend(slot.children.iter().rev());
    }
    order
}

/// The topmost interactive or hover-only node under (`x`, `y`): the last in paint order
/// whose laid-out rect (or the one [`Tree::set_hit_rect`] gave it) holds the
/// point, inside every ancestor's clip, drawn with an effective opacity above
/// 0 at `now`, and neither hidden nor in a leaving subtree. Slides and the
/// recoil scale are visual only, unless the tree asks to hit what is painted
/// ([`Tree::set_hit_painted`]).
pub(crate) fn hit(tree: &Tree, x: f32, y: f32, now: Instant) -> Option<NodeId> {
    hit_where(tree, x, y, now, true)
}

/// The topmost interactive node under (`x`, `y`), as [`hit`] finds it but
/// looking through hover-only nodes: a press, a release or a scroll on one
/// reaches the interactive node under it, as it did before it had a label.
pub(crate) fn press_hit(tree: &Tree, x: f32, y: f32, now: Instant) -> Option<NodeId> {
    hit_where(tree, x, y, now, false)
}

fn hit_where(tree: &Tree, x: f32, y: f32, now: Instant, with_hover_only: bool) -> Option<NodeId> {
    let mut found = None;
    visit_under(tree, x, y, now, |id, slot| {
        let answers_here = if with_hover_only {
            slot.interactive || slot.hover_only
        } else {
            slot.interactive && !slot.hover_only
        };
        if answers_here {
            found = Some(id);
        }
    });
    found
}

/// The keys of every node under (`x`, `y`), interactive or not, as [`hit`]
/// sees them (visible, inside every clip), the topmost first.
pub(crate) fn keys_under(tree: &Tree, x: f32, y: f32, now: Instant) -> Vec<crate::Key> {
    let mut keys = Vec::new();
    visit_under(tree, x, y, now, |_, slot| keys.push(slot.key));
    keys.reverse();
    keys
}

/// Calls `visit` for each node whose hit rectangle holds (`x`, `y`), drawn
/// with an effective opacity above 0 at `now`, inside every ancestor's clip
/// and neither hidden nor leaving, in paint order (the topmost last).
fn visit_under(
    tree: &Tree,
    x: f32,
    y: f32,
    now: Instant,
    mut visit: impl FnMut(NodeId, &crate::tree::Slot),
) {
    let mut stack: Vec<(NodeId, Option<Rect>, f32)> =
        tree.roots.iter().rev().map(|&r| (r, None, 1.0)).collect();
    while let Some((id, clip, parent_opacity)) = stack.pop() {
        let Some(slot) = tree.slot(id) else {
            continue;
        };
        if slot.hidden() || slot.leaving {
            continue;
        }
        // A node fading in answers from its first frame, before it shows.
        let opacity = parent_opacity * slot.opacity.value(now).max(slot.opacity.target());
        let inside_clip = clip.is_none_or(|c| c.contains(x, y));
        let rect = if tree.hit_painted {
            tree.painted_rect(id, now)
        } else {
            slot.rect
        };
        let answers = tree.hit_rect_of(slot.key).unwrap_or(rect);
        if opacity > 0.0 && inside_clip && answers.contains(x, y) {
            visit(id, slot);
        }
        let child_clip = if slot.clip && matches!(slot.kind, ViewKind::Box { .. }) {
            Some(clip.map_or(rect, |c| intersect(c, rect)))
        } else {
            clip
        };
        stack.extend(
            slot.children
                .iter()
                .rev()
                .map(|&c| (c, child_clip, opacity)),
        );
    }
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect {
        x,
        y,
        w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0),
        h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0),
    }
}

/// How far node `id` sinks on a press: a row's plate by the theme's smaller
/// row recoil, anything else by the press scale (DESIGN §7).
fn press_scale(tree: &Tree, id: NodeId) -> f32 {
    match tree.slot(id).map(|slot| slot.plate) {
        Some(Plate::Row) => tree.row_press_scale,
        Some(Plate::Field) => 1.0,
        _ => tree.press_scale,
    }
}

fn recoil(tree: &mut Tree, id: NodeId, to: f32, motion: Motion, now: Instant) {
    let reduced = tree.spatial();
    let duration = tree.duration(motion);
    if let Some(slot) = tree.slot_mut(id) {
        slot.scale.animate_to(to, duration, ONE_UI, now, reduced);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_wayland::Modifiers;

    use celestina_paint::{Role, Theme};

    use super::*;
    use crate::{
        curve::Motion,
        key::Key,
        testing::{card, card_with_rows, dur, fake_measure, id, row_key, row_view, AVAILABLE},
        tree::NodeId,
        view::{self, View},
    };

    fn setup() -> (Tree, Interaction, [NodeId; 3]) {
        let (tree, _, rows) = card_with_rows();
        (tree, Interaction::new(), rows)
    }

    fn motion(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    fn press(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        }
    }

    fn release(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        }
    }

    fn key_with(keysym: u32, shift: bool, pressed: bool) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            pressed,
            serial: 3,
        }
    }

    fn key(keysym: u32) -> InputEvent {
        key_with(keysym, false, true)
    }

    #[test]
    fn ctrl_backspace_and_ctrl_delete_map_to_word_deletions() {
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        let ctrl_alt = Modifiers {
            ctrl: true,
            alt: true,
            ..Modifiers::default()
        };
        assert_eq!(
            key_to_edit(XKB_KEY_BACKSPACE, None, ctrl),
            Some(EditOp::DeleteWordBack)
        );
        assert_eq!(
            key_to_edit(XKB_KEY_DELETE, None, ctrl),
            Some(EditOp::DeleteWordForward)
        );
        assert_eq!(key_to_edit(XKB_KEY_BACKSPACE, None, ctrl_alt), None);
        assert_eq!(key_to_edit(XKB_KEY_DELETE, None, ctrl_alt), None);
    }

    /// A card with a text field, a slider and a row, each focusable, applied
    /// and laid out; the keys are `field`, `level` and row 0's.
    fn field_slider_row() -> (Tree, Interaction) {
        let mut tree = Tree::new(false, &Theme::dark());
        let style = celestina_paint::TextStyle {
            size: 14.0,
            weight: celestina_paint::Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let view = view::col(Key::named("card"))
            .width(300.0)
            .padding(20.0)
            .child(
                view::field(Key::named("field"), FieldId(1), "", style)
                    .width(260.0)
                    .height(30.0),
            )
            .child(
                view::slider(Key::named("level"), crate::Slider::new(50))
                    .width(260.0)
                    .height(24.0),
            )
            .child(row_view(0));
        tree.apply(view, Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        (tree, Interaction::new())
    }

    fn key_mods(keysym: u32, modifiers: Modifiers) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers,
            pressed: true,
            serial: 3,
        }
    }

    #[test]
    fn a_focused_list_hears_the_character_typed() {
        let (mut tree, mut ia, _) = setup();
        let _ = ia.key(&mut tree, &key(XKB_KEY_TAB));
        let typed = InputEvent::Key {
            keysym: XKB_KEY_LOWER_A,
            code: 0,
            utf8: Some("a".to_owned()),
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        };
        assert_eq!(
            ia.key(&mut tree, &typed),
            vec![UiEvent::Key(
                row_key(0),
                ListKey::Char('a'),
                KeyMods::default()
            )]
        );
    }

    #[test]
    fn arrows_reach_the_product_when_nothing_else_uses_them() {
        let (mut tree, mut ia, rows) = setup();
        assert!(ia.focus_key(&mut tree, row_key(0)));
        let none = KeyMods::default();
        for (sym, want) in [
            (XKB_KEY_UP, ListKey::Up),
            (XKB_KEY_DOWN, ListKey::Down),
            (XKB_KEY_LEFT, ListKey::Left),
            (XKB_KEY_RIGHT, ListKey::Right),
            (XKB_KEY_HOME, ListKey::Home),
            (XKB_KEY_END, ListKey::End),
            (XKB_KEY_PAGE_UP, ListKey::PageUp),
            (XKB_KEY_PAGE_DOWN, ListKey::PageDown),
            (XKB_KEY_DELETE, ListKey::Delete),
            (XKB_KEY_BACKSPACE, ListKey::Backspace),
        ] {
            assert_eq!(
                ia.key(&mut tree, &key(sym)),
                vec![UiEvent::Key(row_key(0), want, none)],
                "{want:?}"
            );
        }
        // Shift and Ctrl travel with the key; a held key repeats.
        let both = Modifiers {
            shift: true,
            ctrl: true,
            ..Modifiers::default()
        };
        assert_eq!(
            ia.key(&mut tree, &key_mods(XKB_KEY_DOWN, both)),
            vec![UiEvent::Key(
                row_key(0),
                ListKey::Down,
                KeyMods {
                    shift: true,
                    ctrl: true
                }
            )]
        );
        let repeat = InputEvent::KeyRepeat {
            keysym: XKB_KEY_DOWN,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 3,
        };
        assert_eq!(
            ia.key(&mut tree, &repeat),
            vec![UiEvent::Key(row_key(0), ListKey::Down, none)]
        );
        // A release, a plain letter and Enter are not list keys.
        assert!(ia
            .key(&mut tree, &key_with(XKB_KEY_DOWN, false, false))
            .is_empty());
        assert!(ia.key(&mut tree, &key(XKB_KEY_LOWER_A)).is_empty());
        assert_eq!(
            ia.key(&mut tree, &key(XKB_KEY_RETURN)),
            vec![UiEvent::Activate(row_key(0))]
        );
        // Nothing focused, nothing emitted.
        let _ = rows;
        let (mut tree, mut ia, _) = setup();
        assert!(ia.key(&mut tree, &key(XKB_KEY_DOWN)).is_empty());
    }

    #[test]
    fn arrows_in_a_text_field_move_the_caret_and_do_not_reach_the_product() {
        let (mut tree, mut ia) = field_slider_row();
        assert!(ia.focus_key(&mut tree, Key::named("field")));
        for sym in [
            XKB_KEY_LEFT,
            XKB_KEY_RIGHT,
            XKB_KEY_HOME,
            XKB_KEY_END,
            XKB_KEY_DELETE,
            XKB_KEY_BACKSPACE,
        ] {
            let out = ia.key(&mut tree, &key(sym));
            assert!(
                out.iter().all(|e| !matches!(e, UiEvent::Key(..))),
                "{sym:#x} reached the product: {out:?}"
            );
        }
        // Up and Down are not the field's: the product may take them.
        assert_eq!(
            ia.key(&mut tree, &key(XKB_KEY_DOWN)),
            vec![UiEvent::Key(
                Key::named("field"),
                ListKey::Down,
                KeyMods::default()
            )]
        );
    }

    #[test]
    fn arrows_on_a_slider_stay_with_the_slider() {
        let (mut tree, mut ia) = field_slider_row();
        assert!(ia.focus_key(&mut tree, Key::named("level")));
        let out = ia.key(&mut tree, &key(XKB_KEY_RIGHT));
        assert_eq!(out, vec![UiEvent::SliderChanged(Key::named("level"), 51)]);
        // A slider at its end still takes the key.
        for sym in [XKB_KEY_LEFT, XKB_KEY_RIGHT, XKB_KEY_HOME, XKB_KEY_END] {
            let out = ia.key(&mut tree, &key(sym));
            assert!(
                out.iter().all(|e| !matches!(e, UiEvent::Key(..))),
                "{out:?}"
            );
        }
        assert!(ia
            .key(&mut tree, &key(XKB_KEY_END))
            .iter()
            .all(|e| !matches!(e, UiEvent::Key(..))));
    }

    #[test]
    fn alt_arrow_is_not_a_list_key() {
        let (mut tree, mut ia, _) = setup();
        assert!(ia.focus_key(&mut tree, row_key(0)));
        let alt = Modifiers {
            alt: true,
            ..Modifiers::default()
        };
        let logo = Modifiers {
            logo: true,
            ..Modifiers::default()
        };
        assert!(ia.key(&mut tree, &key_mods(XKB_KEY_DOWN, alt)).is_empty());
        assert!(ia.key(&mut tree, &key_mods(XKB_KEY_DOWN, logo)).is_empty());
        assert!(ia.key(&mut tree, &key_mods(XKB_KEY_DELETE, alt)).is_empty());
    }

    fn hover(i: u64, on: bool) -> UiEvent {
        UiEvent::HoverChanged(row_key(i), on)
    }

    #[test]
    fn a_tree_that_hits_what_is_painted_follows_the_slides() {
        let (mut tree, _, rows) = card_with_rows();
        let t0 = Instant::now();
        if let Some(slot) = tree.slot_mut(rows[0]) {
            slot.offset_y = crate::anim::Animated::new(130.0);
        }
        // Slides are visual only by default.
        assert_eq!(hit(&tree, 100.0, 25.0, t0), Some(rows[0]));
        assert_eq!(hit(&tree, 100.0, 170.0, t0), None);
        tree.set_hit_painted(true);
        assert_eq!(hit(&tree, 100.0, 25.0, t0), None);
        assert_eq!(hit(&tree, 100.0, 170.0, t0), Some(rows[0]));
    }

    // Rows are at y 20..60, 60..100, 100..140 and x 20..280.

    #[test]
    fn fully_transparent_nodes_and_subtrees_are_not_hit() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let mut ia = Interaction::new();
        // Own opacity 0: the row is skipped.
        tree.apply(
            card((0..3).map(|i| {
                if i == 0 {
                    row_view(i).opacity(0.0)
                } else {
                    row_view(i)
                }
            })),
            t0,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        assert!(ia.pointer(&mut tree, &motion(100.0, 30.0), t0).is_empty());
        assert!(ia.pointer(&mut tree, &press(100.0, 30.0), t0).is_empty());
        assert_eq!(tree.highlight().pressed, None);
        ia.pointer(&mut tree, &release(100.0, 30.0), t0);
        // An ancestor at opacity 0 hides every row below it.
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card((0..3).map(row_view)).opacity(0.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert!(ia.pointer(&mut tree, &motion(100.0, 70.0), t0).is_empty());
        // Partially visible is still hit.
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card((0..3).map(row_view)).opacity(0.3), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 70.0), t0),
            vec![hover(1, true)]
        );
    }

    #[test]
    fn hover_enters_and_leaves_the_topmost_interactive_node() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 30.0), t0),
            vec![hover(0, true)]
        );
        assert_eq!(tree.highlight().hovered, Some(rows[0]));
        assert!(ia.pointer(&mut tree, &motion(120.0, 35.0), t0).is_empty());
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 70.0), t0),
            vec![hover(0, false), hover(1, true)]
        );
        // The card itself is not interactive: its padding hovers nothing.
        assert_eq!(
            ia.pointer(&mut tree, &motion(5.0, 5.0), t0),
            vec![hover(1, false)]
        );
        assert_eq!(tree.highlight().hovered, None);
        assert!(ia
            .pointer(&mut tree, &InputEvent::PointerLeave, t0)
            .is_empty());
    }

    #[test]
    fn the_last_child_wins_the_hit_test_and_non_interactive_is_skipped() {
        let t0 = Instant::now();
        let fill = |name: &str| {
            let mut v = view::col(Key::named(name));
            v.style.position = taffy::Position::Absolute;
            v.style.inset = taffy::Rect::length(0.0);
            v
        };
        let rows = (0..3).map(|i| {
            if i == 2 {
                let mut r = row_view(i)
                    .child(fill("overlay").interactive())
                    .child(fill("top"));
                r.style.position = taffy::Position::Relative;
                r
            } else {
                row_view(i)
            }
        });
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card(rows), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let mut ia = Interaction::new();
        assert_eq!(
            tree.rect(id(&tree, Key::named("top"))),
            tree.rect(id(&tree, row_key(2)))
        );
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 120.0), t0),
            vec![UiEvent::HoverChanged(Key::named("overlay"), true)]
        );
    }

    /// A 30 x 10 root row holding two interactive 10 x 10 boxes, `a` at x 0
    /// and `b` at x 20; `root` may dress the row. Returns `a`.
    fn two_boxes(root: impl FnOnce(View) -> View) -> (Tree, NodeId) {
        let child = |name: &str, x: f32| {
            view::col(Key::named(name))
                .absolute(x, 0.0)
                .size(10.0, 10.0)
                .interactive()
        };
        let row = view::row(Key::named("root"))
            .size(30.0, 10.0)
            .child(child("a", 0.0))
            .child(child("b", 20.0));
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(root(row), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let a = id(&tree, Key::named("a"));
        (tree, a)
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The node a pointer motion at (`x`, 5) hovers.
    fn hovered_at(tree: &mut Tree, x: f32) -> Option<NodeId> {
        Interaction::new().pointer(tree, &motion(x, 5.0), Instant::now());
        tree.highlight().hovered
    }

    #[test]
    fn a_hit_rect_widens_where_a_node_answers() {
        let (mut tree, a) = two_boxes(|row| row);
        let key = Key::named("a");
        tree.set_hit_rect(key, Some(rect(0.0, 0.0, 15.0, 10.0)));
        assert_eq!(tree.hit_rect_of(key), Some(rect(0.0, 0.0, 15.0, 10.0)));
        assert_eq!(hovered_at(&mut tree, 12.0), Some(a));
        assert_eq!(hovered_at(&mut tree, 16.0), None);
        tree.set_hit_rect(key, None);
        assert_eq!(hovered_at(&mut tree, 12.0), None);
        assert_eq!(tree.hit_rect_of(key), None);
    }

    #[test]
    fn the_hover_fill_stays_on_the_node_rect() {
        let (mut tree, a) = two_boxes(|row| row);
        tree.set_hit_rect(Key::named("a"), Some(rect(0.0, 0.0, 15.0, 10.0)));
        assert_eq!(hovered_at(&mut tree, 12.0), Some(a));
        assert_eq!(tree.box_roles(a), (Some(Role::ControlHover), None));
        assert_eq!(tree.rect(a), rect(0.0, 0.0, 10.0, 10.0));
        assert_eq!(
            tree.painted_rect(a, Instant::now()),
            rect(0.0, 0.0, 10.0, 10.0)
        );
    }

    #[test]
    fn a_hit_rect_never_reaches_past_an_ancestors_clip() {
        let (mut tree, a) = two_boxes(View::clip);
        tree.set_hit_rect(Key::named("a"), Some(rect(-10.0, 0.0, 25.0, 10.0)));
        assert_eq!(hovered_at(&mut tree, -5.0), None);
        assert_eq!(hovered_at(&mut tree, 12.0), Some(a));
    }

    #[test]
    fn a_hit_rect_follows_the_painted_hit_mode() {
        let (mut tree, a) = two_boxes(|row| row);
        if let Some(slot) = tree.slot_mut(a) {
            slot.offset_x = crate::anim::Animated::new(100.0);
        }
        tree.set_hit_painted(true);
        tree.set_hit_rect(Key::named("a"), Some(rect(0.0, 0.0, 15.0, 10.0)));
        // As given: the node's slide is not added to it.
        assert_eq!(hovered_at(&mut tree, 12.0), Some(a));
        assert_eq!(hovered_at(&mut tree, 112.0), None);
    }

    #[test]
    fn a_row_plate_sinks_by_the_smaller_row_recoil() {
        // A wide row recoiling by a button's 0.96 visibly slides its
        // content inwards; the row recoil is DESIGN §7's 0.985.
        let mut tree = Tree::new(false, &Theme::dark());
        let rows = (0..3).map(|i| row_view(i).plate(crate::Plate::Row));
        tree.apply(card(rows), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let row = id(&tree, row_key(0));
        let mut ia = Interaction::new();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        let sunk = tree.scale(row, t0 + dur(Motion::Fast));
        assert!(
            (sunk - Theme::dark().row_press_scale).abs() < 1e-6,
            "{sunk}"
        );
        assert!((sunk - 0.985).abs() < 1e-6);
    }

    #[test]
    fn press_recoils_and_release_inside_clicks() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &motion(100.0, 30.0), t0);
        assert!(ia.pointer(&mut tree, &press(100.0, 30.0), t0).is_empty());
        assert_eq!(tree.highlight().pressed, Some(rows[0]));
        assert!(tree.is_animating(t0));
        assert!((tree.scale(rows[0], t0 + dur(Motion::Fast)) - 0.96).abs() < 1e-6);
        assert!(!tree.is_animating(t0 + dur(Motion::Fast)));

        let t1 = t0 + Duration::from_millis(300);
        assert_eq!(
            ia.pointer(&mut tree, &release(110.0, 40.0), t1),
            vec![UiEvent::Click(row_key(0))]
        );
        assert_eq!(tree.highlight().pressed, None);
        assert!(tree.is_animating(t1 + Duration::from_millis(150)));
        assert!(!tree.is_animating(t1 + dur(Motion::Slow)));
        assert_eq!(tree.scale(rows[0], t1 + dur(Motion::Slow)), 1.0);
    }

    #[test]
    fn a_middle_press_and_release_inside_a_node_middle_clicks_it() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        let middle = |x, y, press: bool| {
            let button = BTN_MIDDLE;
            if press {
                InputEvent::PointerPress {
                    x,
                    y,
                    button,
                    serial: 1,
                }
            } else {
                InputEvent::PointerRelease {
                    x,
                    y,
                    button,
                    serial: 2,
                }
            }
        };
        ia.pointer(&mut tree, &motion(100.0, 30.0), t0);
        assert!(ia
            .pointer(&mut tree, &middle(100.0, 30.0, true), t0)
            .is_empty());
        assert_eq!(tree.highlight().pressed, None);
        assert_eq!(
            ia.pointer(&mut tree, &middle(110.0, 40.0, false), t0),
            vec![UiEvent::MiddleClick(row_key(0))]
        );
        // Pressed on one node and released over another: no click.
        ia.pointer(&mut tree, &middle(100.0, 30.0, true), t0);
        let out = ia.pointer(&mut tree, &middle(100.0, 90.0, false), t0);
        assert!(!out.iter().any(|e| matches!(e, UiEvent::MiddleClick(_))));
    }

    #[test]
    fn reduced_motion_makes_the_recoil_a_step() {
        let (mut tree, mut ia, rows) = setup();
        tree.set_reduced_motion(true);
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        assert!((tree.scale(rows[0], t0) - 0.96).abs() < 1e-6);
        assert!(!tree.is_animating(t0));
        ia.pointer(&mut tree, &release(100.0, 30.0), t0);
        assert_eq!(tree.scale(rows[0], t0), 1.0);
    }

    #[test]
    fn a_field_plate_changes_nothing_on_its_own() {
        use crate::highlight::{box_fill, box_wash, Plate};
        let rest = Some(Role::InputFill);
        assert!(box_wash(rest, Plate::Field, true, true, true).is_none());
        assert_eq!(box_fill(rest, Plate::Field, true, true, true), rest);
    }

    #[test]
    fn a_field_does_not_sink_on_a_press() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            view::row(Key::named("box"))
                .size(40.0, 20.0)
                .interactive()
                .plate(crate::Plate::Field),
            t0,
        );
        let Some(id) = tree.node_by_key(Key::named("box")) else {
            panic!("no node");
        };
        assert_eq!(press_scale(&tree, id), 1.0);
    }

    #[test]
    fn release_outside_does_not_click_but_restores_the_scale() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        let events = ia.pointer(&mut tree, &release(100.0, 70.0), t0);
        assert_eq!(events, vec![hover(0, false), hover(1, true)]);
        assert_eq!(tree.highlight().pressed, None);
        let later = t0 + dur(Motion::Slow);
        assert_eq!(tree.scale(rows[0], later), 1.0);
        assert_eq!(tree.scale(rows[1], later), 1.0);
    }

    #[test]
    fn pointer_leave_cancels_the_press() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        assert_eq!(
            ia.pointer(&mut tree, &InputEvent::PointerLeave, t0),
            vec![hover(0, false)]
        );
        assert_eq!(tree.highlight().pressed, None);
        assert_eq!(tree.scale(rows[0], t0 + dur(Motion::Slow)), 1.0);
        // A release that arrives later re-hovers but never clicks.
        let events = ia.pointer(&mut tree, &release(100.0, 30.0), t0);
        assert_eq!(events, vec![hover(0, true)]);
    }

    #[test]
    fn only_the_left_button_presses() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        let right = InputEvent::PointerPress {
            x: 100.0,
            y: 30.0,
            button: 0x111,
            serial: 1,
        };
        ia.pointer(&mut tree, &right, t0);
        assert_eq!(tree.highlight().pressed, None);
        assert_eq!(tree.scale(rows[0], t0), 1.0);
        assert!(!tree.is_animating(t0));
        ia.pointer(&mut tree, &press(5.0, 5.0), t0);
        assert_eq!(
            tree.highlight().pressed,
            None,
            "pressing a non-interactive area"
        );
    }

    #[test]
    fn a_removed_key_drops_its_highlight_once_pruned() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, tree.node_by_key(row_key(0)));
        tree.apply(card([]), t0);
        // Leaving nodes lose focus at once; hover and press go when the
        // pointer moves or the node is pruned.
        assert_eq!(tree.highlight().focused, None);
        let settled = t0 + dur(Motion::Exit);
        tree.apply(card([]), settled);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.node_by_key(row_key(0)), None);
        assert!(ia
            .pointer(&mut tree, &release(100.0, 30.0), settled)
            .is_empty());
        assert_eq!(
            tree.highlight(),
            Highlight {
                ring_shown: true,
                ..Highlight::default()
            }
        );
    }

    #[test]
    fn hover_follows_pointer_after_scroll() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 30.0), t0),
            vec![hover(0, true)]
        );
        assert!(ia.rehover(&mut tree, t0).is_empty(), "nothing moved");
        // The content moves up a row under the still pointer.
        tree.apply(card([row_view(1), row_view(2)]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let settled = t0 + Duration::from_secs(5);
        assert_eq!(
            ia.rehover(&mut tree, settled),
            vec![hover(0, false), hover(1, true)]
        );
        assert_eq!(tree.highlight().hovered, Some(id(&tree, row_key(1))));
        assert!(
            ia.rehover(&mut tree, settled).is_empty(),
            "one pair per row crossed"
        );
        ia.pointer(&mut tree, &InputEvent::PointerLeave, settled);
        assert!(
            ia.rehover(&mut tree, settled).is_empty(),
            "the pointer is away"
        );
    }

    #[test]
    fn a_press_on_a_leaving_node_never_clicks() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        tree.apply(card([row_view(1), row_view(2)]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        // Row 1 slid under the pointer; the leaving row 0 is not hit.
        let events = ia.pointer(&mut tree, &release(100.0, 30.0), t0);
        assert_eq!(events, vec![hover(0, false), hover(1, true)]);
    }

    #[test]
    fn an_unrelated_change_keeps_press_hover_and_focus() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, Some(rows[0]));
        // Something else is rebuilt while the button is held.
        let with_child = |child: bool| {
            card((0..3).map(move |i| {
                if i == 2 && child {
                    row_view(i).child(view::col(Key::named("extra")))
                } else {
                    row_view(i)
                }
            }))
        };
        tree.apply(with_child(true), t0);
        tree.apply(with_child(false), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(
            ia.pointer(&mut tree, &release(100.0, 30.0), t0),
            vec![UiEvent::Click(row_key(0))]
        );
        assert_eq!(tree.highlight().hovered, Some(rows[0]));
        assert_eq!(tree.highlight().focused, Some(rows[0]));
    }

    #[test]
    fn a_click_hides_the_focus_ring_until_tab() {
        // A list a click hands the focus to keeps it for its arrows but
        // frames nothing; only Tab brings the ring back.
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert!(tree.rings(rows[0], row_key(0)), "Tab shows the ring");
        ia.pointer(&mut tree, &press(100.0, 70.0), t0);
        ia.pointer(&mut tree, &release(100.0, 70.0), t0);
        assert!(ia.focus_key(&mut tree, row_key(1)));
        assert_eq!(tree.highlight().focused, Some(rows[1]));
        assert!(!tree.rings(rows[1], row_key(1)), "after a click: no ring");
        // A modifier, Space or an arrow does not bring it back.
        for k in [0xffe3, 0x20, XKB_KEY_DOWN] {
            ia.key(&mut tree, &key(k));
            assert!(!tree.rings(rows[1], row_key(1)), "key {k:#x}: no ring");
        }
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert!(tree.rings(rows[2], row_key(2)), "Tab shows it again");
    }

    #[test]
    fn a_focused_editor_shows_its_caret_and_never_the_ring() {
        let style = crate::EditorStyle {
            font_px: 14.0,
            line_height: 1.5,
            wrap: false,
            gutter: true,
        };
        let text = Key::named("text");
        let mut tree = Tree::new(false, &Theme::dark());
        let page = card([view::editor(text, crate::EditorId(1), style).size(260.0, 200.0)]);
        tree.apply(page, Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let mut ia = Interaction::new();
        assert!(ia.focus_key(&mut tree, text));
        let editor = id(&tree, text);
        ia.key(&mut tree, &key(u32::from(b'a')));
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, Some(editor));
        assert!(!tree.rings(editor, text), "typing frames no editor");
    }

    #[test]
    fn only_tab_the_surface_handles_first_brings_the_ring_back() {
        // `note_key` stands for a key a host shortcut or a surface takes
        // before `key` sees it: AltGr and a held arrow do not count, Tab does.
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &press(100.0, 70.0), t0);
        ia.pointer(&mut tree, &release(100.0, 70.0), t0);
        assert!(ia.focus_key(&mut tree, row_key(1)));
        ia.note_key(&mut tree, &key(0xfe03));
        assert!(!tree.rings(rows[1], row_key(1)), "AltGr: still no ring");
        let held = InputEvent::KeyRepeat {
            keysym: XKB_KEY_DOWN,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 3,
        };
        ia.note_key(&mut tree, &held);
        assert!(!tree.rings(rows[1], row_key(1)), "a held arrow: no ring");
        ia.note_key(&mut tree, &key(XKB_KEY_ISO_LEFT_TAB));
        assert!(tree.rings(rows[1], row_key(1)), "Shift+Tab shows it");
    }

    #[test]
    fn a_focused_node_can_send_its_ring_to_another() {
        let mut tree = Tree::new(false, &Theme::dark());
        let host = row_view(0).ring_on(row_key(2));
        tree.apply(card([host, row_view(1), row_view(2)]), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let rows = [0, 1, 2].map(|i| id(&tree, row_key(i)));
        let mut ia = Interaction::new();
        assert!(ia.focus_key(&mut tree, row_key(0)));
        assert!(!tree.rings(rows[2], row_key(2)), "no ring before Tab");
        ia.note_key(&mut tree, &key(XKB_KEY_TAB));
        assert!(!tree.rings(rows[0], row_key(0)), "not around itself");
        assert!(!tree.rings(rows[1], row_key(1)));
        assert!(tree.rings(rows[2], row_key(2)), "around the node it names");
    }

    #[test]
    fn tab_skips_hidden_nodes() {
        let (mut tree, mut ia, rows) = setup();
        let t0 = Instant::now();
        tree.apply(card((0..3).map(|i| row_view(i).hidden(i == 1))), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, Some(rows[2]));
    }

    /// A card of three focusable rows whose middle one is hover-only, and an
    /// interactive button inside the last. Returns the tree and the rows.
    fn hover_only_card() -> (Tree, [NodeId; 3]) {
        let rows = (0..3).map(|i| {
            let r = row_view(i);
            if i == 1 {
                r.hover_only()
            } else {
                r
            }
        });
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card(rows), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let ids = [0, 1, 2].map(|i| id(&tree, row_key(i)));
        (tree, ids)
    }

    #[test]
    fn a_hover_only_node_takes_hover_and_nothing_else() {
        let (mut tree, rows) = hover_only_card();
        let mut ia = Interaction::new();
        let t0 = Instant::now();
        // Hover is reported, with the node's key.
        assert_eq!(
            ia.pointer(&mut tree, &motion(100.0, 80.0), t0),
            vec![UiEvent::HoverChanged(row_key(1), true)]
        );
        assert_eq!(tree.highlight().hovered, Some(rows[1]));
        // No press, no recoil, no click, no scroll.
        assert!(ia.pointer(&mut tree, &press(100.0, 80.0), t0).is_empty());
        assert_eq!(tree.highlight().pressed, None);
        assert_eq!(tree.scale(rows[1], t0), 1.0);
        assert!(ia.pointer(&mut tree, &release(100.0, 80.0), t0).is_empty());
        let axis = InputEvent::Axis {
            x: 100.0,
            y: 80.0,
            horizontal: 0.0,
            vertical: 1.0,
            notches: 0.0,
        };
        assert!(ia.pointer(&mut tree, &axis, t0).is_empty());
        // Focus and activation cannot reach it, even when it is marked
        // focusable.
        assert!(!ia.focus_key(&mut tree, row_key(1)));
        assert_eq!(tree.highlight().focused, None);
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        let out = ia.key(&mut tree, &key(XKB_KEY_RETURN));
        assert_eq!(out, vec![UiEvent::Activate(row_key(2))]);
    }

    #[test]
    fn tab_skips_a_hover_only_node() {
        let (mut tree, rows) = hover_only_card();
        let mut ia = Interaction::new();
        for want in [rows[0], rows[2], rows[0]] {
            ia.key(&mut tree, &key(XKB_KEY_TAB));
            assert_eq!(tree.highlight().focused, Some(want));
        }
        ia.key(&mut tree, &key(XKB_KEY_ISO_LEFT_TAB));
        assert_eq!(tree.highlight().focused, Some(rows[2]));
    }

    #[test]
    fn a_label_is_kept_on_the_laid_out_node() {
        let mut tree = Tree::new(false, &Theme::dark());
        let named = |text: crate::LabelText| card([row_view(0).label(text), row_view(1)]);
        tree.apply(named("Refresh".into()), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(
            tree.label_of(row_key(0)).map(|l| l.as_str()),
            Some("Refresh")
        );
        assert_eq!(tree.label_of(row_key(1)), None);
        // A reconcile replaces it, and an owned string works too.
        tree.apply(named(String::from("Reload").into()), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(
            tree.label_of(row_key(0)).map(|l| l.as_str()),
            Some("Reload")
        );
    }

    #[test]
    fn an_interactive_node_inside_a_hover_only_one_still_takes_presses() {
        let button = view::row(Key::named("button")).height(40.0).interactive();
        let wrapper = view::col(Key::named("wrapper")).hover_only().child(button);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card([wrapper]), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let button = id(&tree, Key::named("button"));
        let mut ia = Interaction::new();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &motion(100.0, 30.0), t0);
        assert_eq!(tree.highlight().hovered, Some(button));
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        assert_eq!(tree.highlight().pressed, Some(button));
        assert_eq!(
            ia.pointer(&mut tree, &release(100.0, 30.0), t0),
            vec![UiEvent::Click(Key::named("button"))]
        );
    }

    #[test]
    fn a_press_or_scroll_on_a_hover_only_node_reaches_the_interactive_one_under_it() {
        let off = view::row(Key::named("off"))
            .width(40.0)
            .height(20.0)
            .hover_only();
        let row = view::row(Key::named("row"))
            .height(40.0)
            .interactive()
            .child(off);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card([row]), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        let (off, row) = (id(&tree, Key::named("off")), id(&tree, Key::named("row")));
        let mut ia = Interaction::new();
        let t0 = Instant::now();
        ia.pointer(&mut tree, &motion(30.0, 30.0), t0);
        assert_eq!(tree.highlight().hovered, Some(off));
        ia.pointer(&mut tree, &press(30.0, 30.0), t0);
        assert_eq!(tree.highlight().pressed, Some(row));
        assert_eq!(
            ia.pointer(&mut tree, &release(30.0, 30.0), t0),
            vec![UiEvent::Click(Key::named("row"))]
        );
        let axis = InputEvent::Axis {
            x: 30.0,
            y: 30.0,
            horizontal: 0.0,
            vertical: 12.0,
            notches: 0.0,
        };
        assert_eq!(
            ia.pointer(&mut tree, &axis, t0),
            vec![UiEvent::Scroll(Key::named("row"), 0.0, 12.0)]
        );
    }

    #[test]
    fn tab_cycles_focusables_and_wraps() {
        let (mut tree, mut ia, rows) = setup();
        assert_eq!(tree.highlight().focused, None);
        for want in [rows[0], rows[1], rows[2], rows[0]] {
            assert!(ia.key(&mut tree, &key(XKB_KEY_TAB)).is_empty());
            assert_eq!(tree.highlight().focused, Some(want));
        }
        for want in [rows[2], rows[1], rows[0], rows[2]] {
            ia.key(&mut tree, &key(XKB_KEY_ISO_LEFT_TAB));
            assert_eq!(tree.highlight().focused, Some(want));
        }
        // Shift+Tab delivered as Tab with Shift held also goes back.
        ia.key(&mut tree, &key_with(XKB_KEY_TAB, true, true));
        assert_eq!(tree.highlight().focused, Some(rows[1]));
        // Key releases do nothing.
        ia.key(&mut tree, &key_with(XKB_KEY_TAB, false, false));
        assert_eq!(tree.highlight().focused, Some(rows[1]));
    }

    #[test]
    fn focus_key_moves_the_focus_to_a_shown_focusable_node_only() {
        let (mut tree, mut ia, rows) = setup();
        assert!(ia.focus_key(&mut tree, row_key(2)));
        assert_eq!(tree.highlight().focused, Some(rows[2]));
        assert!(!ia.focus_key(&mut tree, Key::named("nowhere")));
        assert_eq!(tree.highlight().focused, Some(rows[2]), "left alone");
    }

    #[test]
    fn enter_and_space_activate_the_focused_node() {
        let (mut tree, mut ia, rows) = setup();
        assert!(ia.key(&mut tree, &key(XKB_KEY_RETURN)).is_empty());
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        for sym in [XKB_KEY_RETURN, XKB_KEY_KP_ENTER, XKB_KEY_SPACE] {
            assert_eq!(
                ia.key(&mut tree, &key(sym)),
                vec![UiEvent::Activate(row_key(0))]
            );
        }
        assert_eq!(tree.highlight().focused, Some(rows[0]));
        assert!(ia.key(&mut tree, &InputEvent::FocusLost).is_empty());
        assert_eq!(tree.highlight().focused, None);
    }

    #[test]
    fn escape_is_an_event_with_or_without_focus() {
        let (mut tree, mut ia, _) = setup();
        assert_eq!(
            ia.key(&mut tree, &key(XKB_KEY_ESCAPE)),
            vec![UiEvent::Escape]
        );
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(
            ia.key(&mut tree, &key(XKB_KEY_ESCAPE)),
            vec![UiEvent::Escape]
        );
        assert!(ia
            .key(&mut tree, &key_with(XKB_KEY_ESCAPE, false, false))
            .is_empty());
    }

    #[test]
    fn tab_with_no_focusables_is_a_no_op() {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(view::col(Key::named("root")), Instant::now());
        let mut ia = Interaction::new();
        assert!(ia.key(&mut tree, &key(XKB_KEY_TAB)).is_empty());
        assert_eq!(tree.highlight().focused, None);
    }

    #[test]
    fn axis_scrolls_the_topmost_interactive_node() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        let axis = |x: f32, y: f32| InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical: 12.0,
            notches: 0.0,
        };
        assert_eq!(
            ia.pointer(&mut tree, &axis(100.0, 70.0), t0),
            vec![hover(1, true), UiEvent::Scroll(row_key(1), 0.0, 12.0)]
        );
        assert_eq!(
            ia.pointer(&mut tree, &axis(5.0, 5.0), t0),
            vec![hover(1, false)]
        );
    }

    #[test]
    fn a_node_hidden_while_focused_loses_the_focus() {
        let (mut tree, mut ia, _) = setup();
        let t0 = Instant::now();
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, tree.node_by_key(row_key(0)));
        tree.apply(card((0..3).map(|i| row_view(i).hidden(i == 0))), t0);
        assert_eq!(tree.highlight().focused, None);
        assert!(ia.key(&mut tree, &key(XKB_KEY_RETURN)).is_empty());

        // An ancestor hidden takes the focus too.
        tree.apply(card((0..3).map(row_view)), t0);
        ia.key(&mut tree, &key(XKB_KEY_TAB));
        assert_eq!(tree.highlight().focused, tree.node_by_key(row_key(0)));
        tree.apply(card((0..3).map(row_view)).hidden(true), t0);
        assert_eq!(tree.highlight().focused, None);
        assert!(ia.key(&mut tree, &key(XKB_KEY_SPACE)).is_empty());
    }

    #[test]
    fn the_recoil_follows_the_tree_s_theme() {
        let mut theme = Theme::dark();
        theme.press_scale = 0.9;
        theme.motion.fast = 50;
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &theme);
        tree.apply(card((0..3).map(row_view)), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let mut ia = Interaction::new();
        ia.pointer(&mut tree, &press(100.0, 30.0), t0);
        let row = id(&tree, row_key(0));
        assert!(tree.is_animating(t0 + Duration::from_millis(49)));
        assert!(!tree.is_animating(t0 + Duration::from_millis(50)));
        assert!((tree.scale(row, t0 + Duration::from_millis(50)) - 0.9).abs() < 1e-6);
        // A new theme applies to the next recoil.
        theme.press_scale = 0.8;
        tree.set_theme(&theme);
        ia.pointer(&mut tree, &release(100.0, 30.0), t0);
        ia.pointer(
            &mut tree,
            &press(100.0, 30.0),
            t0 + Duration::from_millis(400),
        );
        assert!((tree.scale(row, t0 + Duration::from_millis(500)) - 0.8).abs() < 1e-6);
    }
}
