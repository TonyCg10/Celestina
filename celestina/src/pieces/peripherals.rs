//! The Peripherals piece (TUR-1): the glyph and charge of the connected
//! peripheral that is lowest, on the bar only while one is at 20 % or less. A
//! click grows its capsule into the peripherals' sheet
//! ([`crate::peripherals::view`]); it has no page and no other gesture.

use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, Piece, PieceAction, PieceId, PieceInput, SheetKind,
};
use crate::{copy, island::view::text_style, peripherals};

/// The sheet's subtitle glyph.
pub const ICON: &str = "mouse";
/// The glyph while the lowest device charges.
const CHARGING_ICON: &str = "battery-charging";

/// What the sheet's subtitle shows: the mouse and the piece's name.
#[must_use]
pub fn sheet_face() -> Face {
    Face {
        icon: ICON,
        text: None,
    }
}

/// The Peripherals piece.
#[derive(Clone, Copy, Debug)]
pub struct Peripherals;

fn node_key() -> Key {
    Key::named("peripherals")
}

/// The device the piece shows, its percent and whether it charges.
fn shown<'a>(cx: &'a BarCx<'_>) -> Option<(&'a peripherals::Peripheral, u8)> {
    let worst = peripherals::worst(cx.peripherals)?;
    Some((worst, worst.percent?))
}

impl Piece for Peripherals {
    fn id(&self) -> PieceId {
        PieceId("peripherals")
    }

    fn name(&self) -> &'static str {
        copy::PIECE_PERIPHERALS
    }

    /// Nothing while every connected peripheral is above 20 %, or without the
    /// daemon. Charging, the glyph and figure take the normal tone: the piece
    /// leaves once the charge passes the limit.
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        let (device, percent) = shown(cx)?;
        let (glyph, role) = if device.charging {
            (CHARGING_ICON, Role::TextHi)
        } else {
            (device.glyph, Role::Warning)
        };
        Some(conn_glyph::tap(
            cx.theme,
            node_key(),
            [
                conn_glyph::icon(Key::named("peripherals-icon"), glyph, role),
                view::text(
                    Key::named("peripherals-percent"),
                    &percent.to_string(),
                    text_style(cx.theme.type_scale.caption, Weight::Semibold, true, role),
                ),
            ],
        ))
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        let Some((device, percent)) = shown(cx) else {
            return Some(sheet_face());
        };
        Some(Face {
            icon: if device.charging {
                CHARGING_ICON
            } else {
                device.glyph
            },
            text: Some(percent.to_string()),
        })
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match input.gesture {
            Gesture::Primary if input.key == node_key() => {
                PieceAction::Sheet(SheetKind::Peripherals)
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
        connectivity::state::ConnectivityState,
        peripherals::Peripheral,
        pieces::{tests_support, Axis},
    };

    fn device(name: &str, percent: Option<u8>, charging: bool, connected: bool) -> Peripheral {
        Peripheral {
            glyph: "keyboard",
            name: name.to_owned(),
            detail: String::new(),
            percent,
            charging,
            connected,
        }
    }

    fn with<R>(list: &[Peripheral], f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        tests_support::with_state(&ConnectivityState::default(), |base| {
            f(&BarCx {
                peripherals: list,
                ..*base
            })
        })
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn icon_of(v: &View) -> &'static str {
        let ViewKind::Icon { key, .. } =
            &find(v, Key::named("peripherals-icon")).expect("icon").kind
        else {
            panic!("an icon");
        };
        match key {
            celestina_paint::IconKey::Semantic(name) => name,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn piece_is_absent_above_the_threshold() {
        let list = [
            device("a", Some(21), false, true),
            device("b", Some(100), false, true),
            device("off", Some(3), false, false),
            device("none", None, false, true),
        ];
        with(&list, |cx| assert!(Peripherals.bar(cx).is_none()));
        with(&[], |cx| assert!(Peripherals.bar(cx).is_none()));
        let low = [device("a", Some(20), false, true)];
        with(&low, |cx| assert!(Peripherals.bar(cx).is_some()));
    }

    #[test]
    fn worst_device_wins() {
        let list = [
            device("a", Some(19), false, true),
            device("b", Some(8), false, true),
            device("c", Some(60), false, true),
        ];
        with(&list, |cx| {
            let v = Peripherals.bar(cx).expect("piece");
            assert!(v.interactive && v.focusable);
            let text = find(&v, Key::named("peripherals-percent")).expect("percent");
            assert!(matches!(&text.kind, ViewKind::Text { text, .. } if text == "8"));
            assert_eq!(
                Peripherals.face(cx).and_then(|f| f.text),
                Some("8".to_owned())
            );
        });
    }

    #[test]
    fn charging_shows_the_charging_glyph() {
        let low = [device("a", Some(14), false, true)];
        with(&low, |cx| {
            let v = Peripherals.bar(cx).expect("piece");
            assert_eq!(icon_of(&v), "keyboard");
        });
        let charging = [device("a", Some(14), true, true)];
        with(&charging, |cx| {
            let v = Peripherals.bar(cx).expect("piece");
            assert_eq!(icon_of(&v), "battery-charging");
            let ViewKind::Icon { tint, .. } =
                &find(&v, Key::named("peripherals-icon")).expect("icon").kind
            else {
                panic!("an icon");
            };
            assert_eq!(*tint, Some(Role::TextHi));
        });
    }

    #[test]
    fn a_click_opens_the_sheet_and_other_gestures_do_nothing() {
        let low = [device("a", Some(14), false, true)];
        with(&low, |cx| {
            let act = |key, gesture| Peripherals.activate(&PieceInput { key, gesture, cx });
            assert_eq!(
                act(node_key(), Gesture::Primary),
                PieceAction::Sheet(SheetKind::Peripherals)
            );
            for gesture in [
                Gesture::Middle,
                Gesture::Context,
                Gesture::Scroll(Axis::Vertical, 1),
            ] {
                assert_eq!(act(node_key(), gesture), PieceAction::None);
            }
            assert_eq!(act(Key::named("x"), Gesture::Primary), PieceAction::None);
            assert_eq!(Peripherals.page().map(|p| p.id), None);
            assert_eq!(Peripherals.name(), copy::PIECE_PERIPHERALS);
        });
    }
}
