//! What the connectivity pieces (network, Bluetooth, battery, power
//! profile) share: a small clickable glyph in the bar, built the way the
//! notification bell is, and the accessible name their states give it.

use crate::bar::PART_GAP;
use std::time::Instant;

use celestina_app::{
    controls::{icon_toggle_glyph_in, ToggleGlyph},
    ControlSurface, SurfaceLook,
};
use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, Plate, Tree, View};

use super::BarCx;
use crate::island::view::centred;

/// A glyph's size, logical px.
pub const ICON: f32 = 18.0;
/// The space around a glyph that still counts as the glyph.
pub const HIT_PAD: f32 = 5.0;
/// How wide a piece that is a lone glyph is: its pill, and 4 px less than its
/// cell on each side.
pub const LONE_W: f32 = ICON + 2.0 * HIT_PAD;

/// The clickable node `key` around `children` (already sized to the glyph
/// box): keyed, interactive and focusable.
#[must_use]
pub fn tap(theme: &Theme, key: Key, children: impl IntoIterator<Item = View>) -> View {
    centred(view::row(key))
        .padding(HIT_PAD)
        .gap(PART_GAP)
        .radius(theme.radius_md)
        .interactive()
        .plate(Plate::Piece)
        .focusable()
        .children(children)
}

/// An icon `name` in `role`, in a [`ICON`] square.
#[must_use]
pub fn icon(key: Key, name: &'static str, role: Role) -> View {
    view::icon(key, name, ICON).tint(role)
}

/// The moving glyph `glyph` in `role`, in a [`ICON`] square, in the state
/// `on` (the glyph's own meaning of it): the controls' glyph, drawn so that
/// a change of state moves it. Built with the bar's controls (`cx.controls`),
/// whose clock is what moves it. A context with none (a test, which draws
/// nothing) takes a surface of its own, at rest with no motion: the one way
/// a glyph is built without the bar's controls.
#[must_use]
pub fn glyph(cx: &BarCx<'_>, key: Key, glyph: ToggleGlyph, on: bool, role: Role) -> View {
    if let Some(controls) = cx.controls {
        return icon_toggle_glyph_in(key, glyph, on, ICON, role, controls.0);
    }
    let look = SurfaceLook {
        theme: cx.theme,
        size: (ICON, ICON),
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &Tree::new(true, cx.theme), Instant::now(), |vcx| {
        icon_toggle_glyph_in(key, glyph, on, ICON, role, vcx)
    })
}

/// What the pieces' tests read of a moving glyph.
#[cfg(test)]
pub(crate) mod tests_support {
    use celestina_ui::ViewKind;

    use super::*;

    /// The ink of the first drawing in `v`'s subtree: a glyph drawn in one
    /// fixed ink has the one.
    pub(crate) fn ink_of(v: &View) -> Option<Role> {
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            if let ViewKind::Draw { parts, .. } = &n.kind {
                return parts.first().map(|p| p.ink.role);
            }
            stack.extend(n.children.iter());
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        connectivity::state::{sample, ConnectivityState},
        pieces::{
            bluetooth::Bluetooth, level, network::Network, notifications::Notifications,
            tests_support::with_state, volume::Volume, AudioLevels, Level, Levels, Piece,
        },
    };

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    /// The shape of a piece's node: what a change of state must not touch.
    fn shape_of(v: &View, glyph: Key) -> (Plate, bool, bool, taffy::Style, taffy::Style) {
        let g = find(v, glyph).expect("the glyph");
        assert!(matches!(g.kind, ViewKind::Draw { .. }), "{glyph:?} draws");
        let plain = icon(glyph, "x", Role::TextHi);
        assert_eq!(g.style.size, plain.style.size, "an 18 px glyph");
        (
            v.plate,
            v.interactive,
            v.focusable,
            v.style.clone(),
            g.style.clone(),
        )
    }

    #[test]
    fn the_piece_keeps_its_size_plate_and_text() {
        let state = sample::ready();
        with_state(&state, |base| {
            for (piece, node, glyph) in [
                (&Network as &dyn Piece, "network", "network-glyph"),
                (&Bluetooth, "bluetooth", "bluetooth-glyph"),
                (&Notifications, "bell", "bell-icon"),
            ] {
                let shapes: Vec<_> = [false, true]
                    .into_iter()
                    .map(|dnd| {
                        let cx = BarCx {
                            do_not_disturb: dnd,
                            ..*base
                        };
                        let v = piece.bar(&cx).expect("a piece");
                        assert_eq!(v.key, Key::named(node));
                        assert_eq!(v.plate, Plate::Piece);
                        assert!(v.interactive && v.focusable);
                        shape_of(&v, Key::named(glyph))
                    })
                    .collect();
                assert_eq!(shapes[0], shapes[1], "{node}");
            }
            // The volume piece: the glyph and the level's text, muted or not.
            let node_of = |muted| {
                let cx = BarCx {
                    levels: Levels {
                        audio: AudioLevels {
                            output: Some(Level { percent: 60, muted }),
                            input: None,
                        },
                        brightness: None,
                    },
                    ..*base
                };
                let v = Volume.bar(&cx).expect("a piece");
                assert_eq!(v.key, Key::named("volume"));
                let shape = shape_of(&v, Key::named("volume-icon"));
                let text = find(&v, Key::named("volume-percent")).expect("the text");
                match &text.kind {
                    ViewKind::Text { text: t, .. } => assert_eq!(*t, level::percent_text(60)),
                    other => panic!("not text: {other:?}"),
                }
                shape
            };
            assert_eq!(node_of(false), node_of(true));
        });
    }

    #[test]
    fn a_glyph_without_the_bars_controls_is_built_at_rest() {
        with_state(&ConnectivityState::default(), |cx| {
            let key = Key::named("g");
            let a = glyph(cx, key, ToggleGlyph::Bell, true, Role::TextHi);
            let b = glyph(cx, key, ToggleGlyph::Bell, true, Role::TextHi);
            assert_eq!(a, b);
            assert_ne!(a, glyph(cx, key, ToggleGlyph::Bell, false, Role::TextHi));
        });
    }
}
