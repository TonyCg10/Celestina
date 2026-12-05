//! The Storage piece (CEL-I-044): a drive glyph that is on the bar only while
//! something removable is mounted. A click grows its capsule into the
//! devices' sheet ([`crate::storage::view`]); it has no page of its own and
//! no other gesture.

use celestina_paint::Role;
use celestina_ui::{view, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, Piece, PieceAction, PieceId, PieceInput, SheetKind,
};
use crate::copy;

/// The glyph's size, logical px.
const GLYPH: f32 = 16.0;
/// The glyph's icon; the sheet's subtitle repeats it.
pub const ICON: &str = "hard-drive";

/// What the piece shows, and what its sheet's subtitle repeats: the drive
/// glyph and no text (the subtitle then names the sheet, [`copy::PIECE_STORAGE`]).
#[must_use]
pub fn face() -> Face {
    Face {
        icon: ICON,
        text: None,
    }
}

/// The Storage piece.
#[derive(Clone, Copy, Debug)]
pub struct Storage;

fn node_key() -> Key {
    Key::named("storage")
}

impl Piece for Storage {
    fn id(&self) -> PieceId {
        PieceId("storage")
    }

    fn name(&self) -> &'static str {
        copy::PIECE_STORAGE
    }

    /// As wide as the other lone glyphs, its smaller glyph in the middle;
    /// nothing while no device is mounted (so also with the duty off).
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        cx.storage.mounted_devices().next()?;
        let mut node = conn_glyph::tap(
            cx.theme,
            node_key(),
            [view::icon(Key::named("storage-icon"), ICON, GLYPH).tint(Role::TextHi)],
        )
        .width(conn_glyph::LONE_W);
        node.style.justify_content = taffy::JustifyContent::CENTER;
        Some(node)
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn face(&self, _cx: &BarCx<'_>) -> Option<Face> {
        Some(face())
    }

    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match input.gesture {
            Gesture::Primary if input.key == node_key() => PieceAction::Sheet(SheetKind::Storage),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_shell::storage::{FsState, Kind, StorageState};
    use celestina_ui::ViewKind;

    use super::*;
    use crate::pieces::{tests_support, Axis};

    fn with_storage<R>(storage: &StorageState, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |base| f(&BarCx { storage, ..*base }),
        )
    }

    fn glyph(v: &View) -> (celestina_paint::IconKey, Option<Role>, f32) {
        let ViewKind::Icon { key, tint, size } = &v.children[0].kind else {
            panic!("an icon");
        };
        (key.clone(), *tint, *size)
    }

    #[test]
    fn the_piece_is_hidden_while_nothing_is_mounted() {
        let empty = StorageState::default();
        with_storage(&empty, |cx| assert!(Storage.bar(cx).is_none()));
        let mut unmounted = StorageState::default();
        unmounted.devices.push(tests_support::storage_device(
            "KINGSTON",
            Kind::Usb,
            FsState::Unmounted,
        ));
        with_storage(&unmounted, |cx| assert!(Storage.bar(cx).is_none()));
        // The duty off: the context reads the empty slice.
        tests_support::with_state(
            &crate::connectivity::state::ConnectivityState::default(),
            |cx| assert!(Storage.bar(cx).is_none()),
        );
    }

    #[test]
    fn the_piece_is_a_16px_hard_drive_glyph_in_a_28px_capsule() {
        let mut state = StorageState::default();
        let mut views = Vec::new();
        for (name, kind) in [("KINGSTON", Kind::Usb), ("WD Elements", Kind::Disk)] {
            state.devices.push(tests_support::storage_device(
                name,
                kind,
                FsState::Mounted(vec!["/run/media/x".into()]),
            ));
            let v = with_storage(&state, |cx| Storage.bar(cx).expect("mounted"));
            assert_eq!(v.key, node_key());
            assert!(v.interactive && v.focusable);
            assert_eq!(v.style.size.width, taffy::Dimension::length(28.0));
            assert_eq!(
                glyph(&v),
                (
                    celestina_paint::IconKey::Semantic("hard-drive"),
                    Some(Role::TextHi),
                    16.0
                )
            );
            views.push(v);
        }
        assert_eq!(views[0], views[1], "one or two devices draw the same view");
    }

    #[test]
    fn a_click_opens_the_sheet_and_other_gestures_do_nothing() {
        let mut state = StorageState::default();
        state.devices.push(tests_support::storage_device(
            "KINGSTON",
            Kind::Usb,
            FsState::Mounted(vec!["/run/media/x".into()]),
        ));
        with_storage(&state, |cx| {
            let act = |key, gesture| Storage.activate(&PieceInput { key, gesture, cx });
            assert_eq!(
                act(node_key(), Gesture::Primary),
                PieceAction::Sheet(SheetKind::Storage)
            );
            for gesture in [
                Gesture::Middle,
                Gesture::Context,
                Gesture::Scroll(Axis::Vertical, 1),
            ] {
                assert_eq!(act(node_key(), gesture), PieceAction::None);
            }
            assert_eq!(act(Key::named("x"), Gesture::Primary), PieceAction::None);
            assert_eq!(Storage.page().map(|p| p.id), None);
            assert_eq!(Storage.name(), copy::PIECE_STORAGE);
            assert_eq!(
                Storage.face(cx),
                Some(Face {
                    icon: "hard-drive",
                    text: None
                })
            );
        });
    }
}
