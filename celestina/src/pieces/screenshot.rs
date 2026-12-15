//! The Capture piece (CEL-I-032): a camera before the Session piece. A click
//! grows its capsule into the capture menu's sheet; it has no page of its
//! own. While Selenita records, a click stops the recording and the context
//! click opens the menu. The camera turns into a stop in the danger tone only
//! when no recording capsule says so: the Qt build publishes no state, so its
//! recording shows here, as before the capsule.

use celestina_paint::Role;
use celestina_ui::{view, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, Piece, PieceAction, PieceId, PieceInput, SheetKind,
};
use crate::{
    copy,
    screenshot::{self, CaptureAction},
};

/// The glyph's size, logical px.
const GLYPH: f32 = 16.0;
/// The glyph's icon at rest.
const ICON: &str = "camera";

/// What the piece shows, and what its menu's subtitle repeats: the glyph and
/// no text (the subtitle then names the menu); `stop` while a recording runs
/// that no capsule shows.
#[must_use]
pub fn face(stop: bool) -> Face {
    Face {
        icon: if stop { screenshot::STOP_ICON } else { ICON },
        text: None,
    }
}

/// Whether the camera stands for a recording: Selenita records (niri's window
/// title says so) and the bar has no capsule for it.
fn stops(cx: &BarCx<'_>) -> bool {
    screenshot::recording(cx.model) && cx.recording.is_none()
}

/// The Capture piece.
#[derive(Clone, Copy, Debug)]
pub struct Screenshot;

fn node_key() -> Key {
    Key::named("screenshot")
}

impl Piece for Screenshot {
    fn id(&self) -> PieceId {
        PieceId("screenshot")
    }

    fn name(&self) -> &'static str {
        copy::PIECE_CAPTURE
    }

    /// As wide as the other lone glyphs, its smaller glyph in the middle.
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let stop = stops(cx);
        let tint = if stop { Role::Danger } else { Role::TextHi };
        let mut node = conn_glyph::tap(
            cx.theme,
            node_key(),
            [view::icon(Key::named("screenshot-icon"), face(stop).icon, GLYPH).tint(tint)],
        )
        .width(conn_glyph::LONE_W);
        node.style.justify_content = taffy::JustifyContent::CENTER;
        Some(node)
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        Some(face(stops(cx)))
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        if input.key != node_key() {
            return PieceAction::None;
        }
        match (input.gesture, screenshot::recording(input.cx.model)) {
            (Gesture::Primary, true) => PieceAction::Capture(CaptureAction::Record),
            (Gesture::Primary, false) | (Gesture::Context, true) => {
                PieceAction::Sheet(SheetKind::Screenshot)
            }
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        pieces::Axis,
        providers::niri::{NiriModel, Window},
    };

    fn recording_model() -> NiriModel {
        NiriModel {
            windows: vec![Window {
                app_id: Some("org.celestina.Selenita".to_owned()),
                title: Some("Grabando 00:03".to_owned()),
                ..Window::default()
            }],
            ..NiriModel::default()
        }
    }

    fn glyph(v: &View) -> (celestina_paint::IconKey, Option<Role>, f32) {
        let ViewKind::Icon { key, tint, size } = &v.children[0].kind else {
            panic!("an icon");
        };
        (key.clone(), *tint, *size)
    }

    #[test]
    fn the_piece_is_a_camera_that_opens_the_menu() {
        crate::pieces::tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |cx| {
                let v = Screenshot.bar(cx).expect("always shown");
                assert_eq!(v.key, node_key());
                assert!(v.interactive && v.focusable);
                assert_eq!(v.style.size.width, taffy::Dimension::length(28.0));
                assert_eq!(
                    glyph(&v),
                    (
                        celestina_paint::IconKey::Semantic("camera"),
                        Some(Role::TextHi),
                        16.0
                    )
                );
                let act = |key, gesture| Screenshot.activate(&PieceInput { key, gesture, cx });
                assert_eq!(
                    act(node_key(), Gesture::Primary),
                    PieceAction::Sheet(SheetKind::Screenshot)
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
        assert!(Screenshot.page().is_none());
        assert_eq!(Screenshot.id().as_str(), "screenshot");
        assert_eq!(Screenshot.name(), copy::PIECE_CAPTURE);
    }

    #[test]
    fn while_the_qt_build_records_the_piece_is_a_danger_stop_and_a_click_stops() {
        crate::pieces::tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |cx| {
                let model = recording_model();
                let cx = &BarCx {
                    model: Some(&model),
                    ..*cx
                };
                let v = Screenshot.bar(cx).expect("always shown");
                assert_eq!(
                    glyph(&v),
                    (
                        celestina_paint::IconKey::Semantic("circle-stop"),
                        Some(Role::Danger),
                        16.0
                    )
                );
                assert_eq!(v.style.size.width, taffy::Dimension::length(28.0));
                let act = |gesture| {
                    Screenshot.activate(&PieceInput {
                        key: node_key(),
                        gesture,
                        cx,
                    })
                };
                assert_eq!(
                    act(Gesture::Primary),
                    PieceAction::Capture(CaptureAction::Record)
                );
                assert_eq!(
                    act(Gesture::Context),
                    PieceAction::Sheet(SheetKind::Screenshot)
                );
                assert_eq!(act(Gesture::Middle), PieceAction::None);
            },
        );
    }

    #[test]
    fn beside_a_recording_capsule_the_piece_stays_a_camera() {
        crate::pieces::tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |cx| {
                let model = recording_model();
                let cx = &BarCx {
                    model: Some(&model),
                    recording: Some(crate::recording::view::CapsuleFace::default()),
                    ..*cx
                };
                let v = Screenshot.bar(cx).expect("always shown");
                assert_eq!(
                    glyph(&v),
                    (
                        celestina_paint::IconKey::Semantic("camera"),
                        Some(Role::TextHi),
                        16.0
                    )
                );
                assert_eq!(Screenshot.face(cx).map(|face| face.icon), Some("camera"));
            },
        );
    }
}
