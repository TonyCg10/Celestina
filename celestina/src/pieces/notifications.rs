//! The Notifications piece: a bell with a mark while something is unread,
//! and the Notifications page. A click opens the page.

use celestina_app::controls::ToggleGlyph;
use celestina_paint::Role;
use celestina_ui::{view, Key, Plate, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput,
};
use crate::{
    copy,
    island::{pages::notifications::Notifications as Page, state::PILL_TOP, view::centred},
};

/// The bell's icon size, logical px.
const BELL: f32 = 18.0;
/// The unread mark's diameter, logical px.
pub(super) const MARK: f32 = 7.0;
/// The space around the bell that still counts as the bell.
const HIT_PAD: f32 = 5.0;

/// The Notifications piece.
#[derive(Clone, Copy, Debug)]
pub struct Notifications;

/// The accent dot of a piece that wants a look (the bell's unread mark, the
/// tray chevron's attention dot): `MARK` px, `key`, at (`x`, `y`) of its
/// piece's box.
pub(super) fn attention_dot(key: Key, x: f32, y: f32) -> View {
    view::row(key)
        .fill(Role::Accent)
        .radius(MARK / 2.0)
        .size(MARK, MARK)
        .absolute(x, y)
}

fn bell_key() -> Key {
    Key::named("bell")
}

impl Notifications {
    /// The accessible name of the widget built from `cx`: the piece's name
    /// with its state, unread and do-not-disturb.
    #[must_use]
    pub fn label(cx: &BarCx<'_>) -> &'static str {
        copy::bar_notifications_state(unread(cx), cx.do_not_disturb)
    }
}

fn unread(cx: &BarCx<'_>) -> bool {
    cx.history.iter().any(|row| !row.read)
}

/// The bell's glyph: one function for the bar and the subtitle.
fn bell_icon(cx: &BarCx<'_>) -> &'static str {
    if cx.do_not_disturb {
        "bell-off"
    } else {
        "bell"
    }
}

impl Piece for Notifications {
    fn id(&self) -> PieceId {
        PieceId("notifications")
    }

    fn name(&self) -> &'static str {
        copy::PAGE_NOTIFICATIONS
    }

    /// The bell (crossed out while do-not-disturb is on), with the accent
    /// mark at its corner while a notification is unread. Always present.
    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        // The bell tips and strikes through as do-not-disturb flips; the
        // name `bell_icon` gives is the subtitle's.
        let icon = conn_glyph::glyph(
            cx,
            Key::named("bell-icon"),
            ToggleGlyph::Bell,
            cx.do_not_disturb,
            Role::TextHi,
        );
        let mark = unread(cx).then(|| {
            attention_dot(
                Key::named("bell-unread"),
                HIT_PAD + BELL - MARK,
                // 2.5 px under the capsule's top; the node itself starts
                // `PILL_TOP` lower than the capsule.
                HIT_PAD / 2.0 - PILL_TOP,
            )
        });
        Some(
            centred(view::row(bell_key()))
                .padding(HIT_PAD)
                .radius(cx.theme.radius_md)
                .interactive()
                .plate(Plate::Piece)
                .focusable()
                .child(icon)
                .children(mark),
        )
    }

    /// The glyph the bell shows, crossed out while do-not-disturb is on.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        Some(Face {
            icon: bell_icon(cx),
            text: None,
        })
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::NOTIFICATIONS,
            view: &Page,
        })
    }

    /// Opens the page; the wheel and the other buttons do nothing.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        match (input.key == bell_key(), input.gesture) {
            (true, Gesture::Primary) => PieceAction::OpenPage(PageId::NOTIFICATIONS),
            _ => PieceAction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::Theme;
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        island::pages::{HistoryRow, NameOwner},
        pieces::Axis,
    };

    fn row(read: bool) -> HistoryRow {
        HistoryRow {
            read,
            ..HistoryRow::default()
        }
    }

    fn with<R>(history: &[HistoryRow], dnd: bool, f: impl FnOnce(&BarCx<'_>) -> R) -> R {
        let theme = Theme::dark();
        let owners = NameOwner::default();
        f(&BarCx {
            storage: &crate::pieces::NO_STORAGE,
            peripherals: &[],
            controls: None,
            clipboard: &crate::island::pages::clipboard::NO_CLIPBOARD,
            theme: &theme,
            output: "DP-1",
            model: None,
            owners: &owners,
            do_not_disturb: dnd,
            history,
            items: &[],
            tray_hidden: &[],
            tray_open: false,
            tray_peek: None,
            sysmon: None,
            weather: None,
            today: None,
            connectivity: &crate::connectivity::state::ConnectivityState::default(),
            levels: crate::pieces::Levels::default(),
            phone: &celestina_shell::phone::PhoneState::Absent,
            media: &crate::island::pages::media::NO_MEDIA,
            updates: &crate::pieces::NO_UPDATES,
            recording: None,
            asking: None,
            live: &[],
        })
    }

    fn keys(v: &View) -> Vec<Key> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n.key);
            stack.extend(n.children.iter().rev());
        }
        out
    }

    #[test]
    fn the_bell_has_a_mark_only_while_something_is_unread() {
        let bell = Key::named("bell");
        let icon = Key::named("bell-icon");
        let mark = Key::named("bell-unread");
        for (history, expected) in [
            (vec![], vec![bell, icon]),
            (vec![row(true), row(true)], vec![bell, icon]),
            (vec![row(true), row(false)], vec![bell, icon, mark]),
        ] {
            let v = with(&history, false, |cx| Notifications.bar(cx)).expect("bell");
            assert_eq!(keys(&v), expected, "{history:?}");
            assert!(v.interactive && v.focusable);
        }
    }

    #[test]
    fn do_not_disturb_crosses_the_bell_out() {
        let parts = |dnd| {
            let v = with(&[], dnd, |cx| Notifications.bar(cx)).expect("bell");
            match &v.children[0].kind {
                ViewKind::Draw { parts, .. } => parts.clone(),
                other => panic!("not a drawing: {other:?}"),
            }
        };
        let (open, struck) = (parts(false), parts(true));
        assert_ne!(open, struck, "the bell is struck through");
        assert!(open
            .iter()
            .chain(&struck)
            .all(|p| p.ink.role == Role::TextHi));
    }

    fn act(key: Key, gesture: Gesture) -> PieceAction {
        with(&[], false, |cx| {
            Notifications.activate(&PieceInput { key, gesture, cx })
        })
    }

    #[test]
    fn a_primary_input_opens_the_page_and_nothing_else_does_anything() {
        assert_eq!(
            act(bell_key(), Gesture::Primary),
            PieceAction::OpenPage(PageId::NOTIFICATIONS)
        );
        for gesture in [
            Gesture::Middle,
            Gesture::Context,
            Gesture::Scroll(Axis::Vertical, 2),
            Gesture::Scroll(Axis::Horizontal, -2),
        ] {
            assert_eq!(act(bell_key(), gesture), PieceAction::None);
        }
        assert_eq!(
            act(Key::named("other"), Gesture::Primary),
            PieceAction::None
        );
    }

    #[test]
    fn the_label_carries_the_unread_and_do_not_disturb_state() {
        let labels: Vec<&str> = [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .map(|(unread, dnd)| {
                let history = if unread {
                    vec![row(false)]
                } else {
                    vec![row(true)]
                };
                with(&history, dnd, Notifications::label)
            })
            .collect();
        let distinct: std::collections::HashSet<&str> = labels.iter().copied().collect();
        assert_eq!(distinct.len(), 4, "{labels:?}");
        assert!(labels
            .iter()
            .all(|l| l.starts_with(copy::PAGE_NOTIFICATIONS)));
    }

    #[test]
    fn the_piece_opens_the_notifications_page() {
        assert_eq!(
            Notifications.page().map(|e| e.id),
            Some(PageId::NOTIFICATIONS)
        );
    }

    #[test]
    fn the_face_shows_the_glyph_the_bar_shows() {
        let icon = |dnd| with(&[], dnd, |cx| Notifications.face(cx)).map(|f| f.icon);
        assert_eq!(icon(false), Some("bell"));
        assert_eq!(icon(true), Some("bell-off"));
    }
}
