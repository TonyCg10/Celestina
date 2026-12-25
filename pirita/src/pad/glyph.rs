//! Pad button glyphs for the hint bars: which icon each action wears on each kind of pad, and the fade between sets.

use std::time::Duration;

use celestina_app::{Glide, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, Key, View};

use pirita_io::pad::{InputDevice, LastInput, PadKind};

/// How long a hint bar takes to change to another device's glyphs.
pub const FADE: Duration = Duration::from_millis(200);

/// What a hint says a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Move,
    Accept,
    Back,
    Menu,
}

/// An icon file, and the file of the part Kenney marks in red, drawn over it in the accent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub plain: &'static str,
    pub mark: Option<&'static str>,
}

const fn flat(plain: &'static str) -> Glyph {
    Glyph { plain, mark: None }
}

const fn marked(plain: &'static str, mark: &'static str) -> Glyph {
    Glyph {
        plain,
        mark: Some(mark),
    }
}

/// Every glyph file, for the test that each resolves.
pub const ALL: [Glyph; 10] = [
    flat("pad-cross"),
    flat("pad-circle"),
    flat("pad-square"),
    flat("pad-triangle"),
    flat("pad-options"),
    flat("pad-dpad"),
    flat("pad-menu"),
    marked("pad-dpad-lr", "pad-dpad-lr-mark"),
    marked("pad-south", "pad-south-mark"),
    marked("pad-east", "pad-east-mark"),
];

/// The glyph of `action` on a pad of `kind`; a generic pad's face buttons go by position.
pub fn glyph(kind: PadKind, action: Action) -> Glyph {
    match (kind, action) {
        (_, Action::Move) => marked("pad-dpad-lr", "pad-dpad-lr-mark"),
        (PadKind::Sony, Action::Accept) => flat("pad-cross"),
        (PadKind::Sony, Action::Back) => flat("pad-circle"),
        (PadKind::Sony, Action::Menu) => flat("pad-options"),
        (PadKind::Generic, Action::Accept) => marked("pad-south", "pad-south-mark"),
        (PadKind::Generic, Action::Back) => marked("pad-east", "pad-east-mark"),
        (PadKind::Generic, Action::Menu) => flat("pad-menu"),
    }
}

/// The glyph as a `size` square: the plain icon in `plain_role`, the marked part over it in the accent.
pub fn glyph_view(key: Key, glyph: Glyph, size: f32, plain_role: Role, index: u64) -> View {
    let mut node = view::col(key).size(size, size).child(
        view::icon(Key::indexed("pad-glyph", index), glyph.plain, size)
            .tint(plain_role)
            .absolute(0.0, 0.0),
    );
    if let Some(mark) = glyph.mark {
        node = node.child(
            view::icon(Key::indexed("pad-glyph-mark", index), mark, size)
                .tint(Role::Accent)
                .absolute(0.0, 0.0),
        );
    }
    node
}

/// Which kind of pad's glyphs show, or none for the keyboard.
pub fn pad_of(input: InputDevice) -> Option<PadKind> {
    match input {
        InputDevice::Keys => None,
        InputDevice::Pad(kind) => Some(kind),
    }
}

/// How far the hint bar's fade-in has come, 0..1. `value` is the glide of the change count.
pub fn fade_in(value: f32, changes: u32) -> f32 {
    (value - (changes as f32 - 1.0)).clamp(0.0, 1.0)
}

/// The opacity of the bar named `key`: each change of device starts one fade-in; none under reduced motion.
pub fn bar_opacity(cx: &ViewCx<'_>, key: Key, last: &LastInput) -> f32 {
    let value = cx.glide(key, 0, last.changes() as f32, Glide::linear(FADE));
    fade_in(value, last.changes())
}
