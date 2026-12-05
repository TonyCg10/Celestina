//! The Session piece: a power glyph at the end of the bar. A click grows its
//! capsule into the session menu's sheet (CEL-I-006, CEL-D-003); it has no
//! page of its own.

use celestina_paint::Role;
use celestina_shell::updates::Snapshot;
use celestina_ui::{view, Key, View};

use super::{
    conn_glyph, notifications::attention_dot, BarCx, Face, Gesture, PageEntry, Piece, PieceAction,
    PieceId, PieceInput, SheetKind,
};
use crate::{copy, island::state::PILL_TOP};

/// The glyph's size, logical px.
const GLYPH: f32 = 16.0;
/// The glyph's icon.
const ICON: &str = "power";

/// What the piece shows, and what its menu's subtitle repeats: the power
/// glyph and no text (the subtitle then names the menu).
#[must_use]
pub fn face() -> Face {
    Face {
        icon: ICON,
        text: None,
    }
}

/// The Session piece.
#[derive(Clone, Copy, Debug)]
pub struct Session;

fn node_key() -> Key {
    Key::named("session")
}

fn dot_key() -> Key {
    Key::named("session-attention")
}

/// Whether the piece shows the attention dot (CEL-I-043): updates wait. A
/// failed check shows none unless a good list with updates is kept.
#[must_use]
pub fn dot(snapshot: &Snapshot) -> bool {
    snapshot.count() > 0
}

impl Session {
    /// The accessible name of the widget built from `cx`: the piece's name,
    /// with the updates that wait.
    #[must_use]
    pub fn label(cx: &BarCx<'_>) -> &'static str {
        if dot(cx.updates) {
            copy::PIECE_SESSION_UPDATES
        } else {
            copy::PIECE_SESSION
        }
    }
}

impl Piece for Session {
    fn id(&self) -> PieceId {
        PieceId("session")
    }

    fn name(&self) -> &'static str {
        copy::PIECE_SESSION
    }

    /// As wide as the other lone glyphs, its smaller glyph in the middle.
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let mut node = conn_glyph::tap(
            cx.theme,
            node_key(),
            [view::icon(Key::named("session-icon"), ICON, GLYPH).tint(Role::TextHi)]
                .into_iter()
                .chain(dot(cx.updates).then(|| {
                    // The bell's mark, on the same corner of the same box.
                    attention_dot(
                        dot_key(),
                        conn_glyph::LONE_W - conn_glyph::HIT_PAD - super::notifications::MARK,
                        conn_glyph::HIT_PAD / 2.0 - PILL_TOP,
                    )
                })),
        )
        .width(conn_glyph::LONE_W);
        node.style.justify_content = taffy::JustifyContent::CENTER;
        Some(node)
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    /// The power glyph and no text: the subtitle names the menu.
    fn face(&self, _cx: &BarCx<'_>) -> Option<Face> {
        Some(face())
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match (input.key == node_key(), input.gesture) {
            (true, Gesture::Primary) => PieceAction::Sheet(SheetKind::Session),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_shell::updates::{Origin, Package};
    use celestina_ui::ViewKind;

    use super::*;
    use crate::pieces::Axis;

    #[test]
    fn the_piece_is_a_power_glyph_that_opens_the_menu() {
        crate::pieces::tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |cx| {
                let v = Session.bar(cx).expect("always shown");
                assert_eq!(v.key, node_key());
                assert!(v.interactive && v.focusable);
                // A lone icon's 28 px, the 16 px glyph in the middle.
                assert_eq!(v.style.size.width, taffy::Dimension::length(28.0));
                assert_eq!(v.style.justify_content, taffy::JustifyContent::CENTER);
                let ViewKind::Icon { key, tint, size } = &v.children[0].kind else {
                    panic!("an icon");
                };
                assert_eq!(key.clone(), celestina_paint::IconKey::Semantic("power"));
                assert_eq!((*tint, *size), (Some(Role::TextHi), 16.0));
                let act = |key, gesture| Session.activate(&PieceInput { key, gesture, cx });
                assert_eq!(
                    act(node_key(), Gesture::Primary),
                    PieceAction::Sheet(SheetKind::Session)
                );
                for gesture in [
                    Gesture::Middle,
                    Gesture::Context,
                    Gesture::Scroll(Axis::Vertical, 1),
                ] {
                    assert_eq!(act(node_key(), gesture), PieceAction::None);
                }
                assert_eq!(act(Key::named("x"), Gesture::Primary), PieceAction::None);
            },
        );
        assert!(Session.page().is_none());
        assert_eq!(Session.id().as_str(), "session");
        assert_eq!(Session.name(), copy::PIECE_SESSION);
    }

    /// `snapshot` as the context's updates, `f` run on the piece's bar view.
    fn bar_with<R>(snapshot: &Snapshot, f: impl FnOnce(&BarCx<'_>, View) -> R) -> R {
        crate::pieces::tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |base| {
                let cx = BarCx {
                    updates: snapshot,
                    ..*base
                };
                let view = Session.bar(&cx).expect("always shown");
                f(&cx, view)
            },
        )
    }

    fn waiting(n: usize) -> Snapshot {
        let package = |i: usize| Package {
            name: format!("pkg{i}"),
            from: "1-1".to_owned(),
            to: "2-1".to_owned(),
            origin: Origin::Repo,
        };
        Snapshot {
            packages: (0..n).map(package).collect(),
            checked_at_unix: Some(1_000),
            failed_at_unix: None,
        }
    }

    fn dot_of(view: &View) -> Option<&View> {
        view.children.iter().find(|c| c.key == dot_key())
    }

    #[test]
    fn the_session_piece_shows_the_dot_while_updates_wait() {
        let snapshot = waiting(3);
        assert!(dot(&snapshot));
        bar_with(&snapshot, |cx, v| {
            let mark = dot_of(&v).expect("the dot");
            let ViewKind::Box { fill, radius, .. } = &mark.kind else {
                panic!("a box");
            };
            assert_eq!((*fill, *radius), (Some(Role::Accent), 3.5));
            assert_eq!(Session::label(cx), copy::PIECE_SESSION_UPDATES);
            // The glyph is still the first child, and the dot does not move it.
            assert!(matches!(v.children[0].kind, ViewKind::Icon { .. }));
        });
    }

    #[test]
    fn no_dot_at_zero() {
        let snapshot = waiting(0);
        assert!(!dot(&snapshot));
        bar_with(&snapshot, |cx, v| {
            assert!(dot_of(&v).is_none());
            assert_eq!(Session::label(cx), copy::PIECE_SESSION);
        });
    }

    #[test]
    fn no_dot_for_an_error_without_a_list() {
        let snapshot = Snapshot {
            failed_at_unix: Some(2_000),
            ..waiting(0)
        };
        assert!(snapshot.has_error());
        assert!(!dot(&snapshot));
        bar_with(&snapshot, |_, v| assert!(dot_of(&v).is_none()));
        // A kept list with updates keeps its dot through a failed check.
        let kept = Snapshot {
            failed_at_unix: Some(2_000),
            ..waiting(2)
        };
        assert!(dot(&kept));
    }

    #[test]
    fn the_dot_is_the_bells_mark_size() {
        bar_with(&waiting(1), |_, v| {
            let mark = dot_of(&v).expect("the dot");
            let side = taffy::Dimension::length(crate::pieces::notifications::MARK);
            assert_eq!(
                (mark.style.size.width, mark.style.size.height),
                (side, side)
            );
            assert_eq!(crate::pieces::notifications::MARK, 7.0);
            assert_eq!(mark.style.position, taffy::Position::Absolute);
        });
    }
}
