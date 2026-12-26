//! The transfer capsule (BT-1): the file that arrives over Bluetooth, as a
//! capsule after the phone's in the bar's own transfer zone
//! (`crate::bar::view::TRANSFER_ZONE`). Not in the pieces table: no layout
//! names it and the bar draws it while a transfer runs. Left to right: the
//! `bluetooth` glyph, the file's name and a progress ring; pressing it opens
//! the Bluetooth sheet, whose transfer row has "Cancelar".

use celestina_paint::{Role, ShapePath, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput,
};
use crate::{
    connectivity::TransferState,
    copy,
    island::{
        state::CAPSULE_H,
        view::{centred, text_style},
    },
};

/// The id the capsule's piece answers to; no layout can name it.
pub const PIECE_ID: &str = "transfer";
/// The glyph's size and the ring's, logical px.
const GLYPH: f32 = 16.0;
const RING: f32 = 16.0;
/// The ring's stroke and its radius inside [`RING`].
const RING_STROKE: f32 = 2.5;
const RING_RADIUS: f32 = (RING - RING_STROKE) / 2.0;
/// Space before the glyph and after the ring, and between the parts.
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
/// The room the name has, and the most characters of it shown before an
/// ellipsis.
const NAME_W: f32 = 150.0;
const NAME_CHARS: usize = 24;
/// The capsule's width: fixed, so the bar places it without measuring.
pub const WIDTH: f32 = 2.0 * PAD + GLYPH + GAP + NAME_W + GAP + RING;
/// Segments of a full turn of the ring.
const TURN_SEGMENTS: f32 = 48.0;
/// The share of the ring drawn when the size is not known.
const UNKNOWN_SHARE: f32 = 0.25;

/// The capsule's node.
#[must_use]
pub fn key() -> Key {
    Key::named("transfer-open")
}

/// The share of the file that arrived, `0.0..=1.0`; `None` when the size is
/// not known.
#[must_use]
pub fn share(transfer: &TransferState) -> Option<f32> {
    let size = transfer.size.filter(|&size| size > 0)?;
    Some((transfer.transferred as f64 / size as f64).clamp(0.0, 1.0) as f32)
}

/// The width of what [`Transfer::bar`] draws for `cx`; `0.0` with no
/// transfer.
#[must_use]
pub fn width(cx: &BarCx<'_>) -> f32 {
    if cx.connectivity.transfer().is_some() {
        WIDTH
    } else {
        0.0
    }
}

/// A circle (or the first `share` of one, from the top, clockwise) as a
/// stroked path.
fn arc(share: f32) -> ShapePath {
    let mut path = ShapePath::new();
    let steps = ((TURN_SEGMENTS * share).ceil() as usize).max(1);
    let centre = RING / 2.0;
    for i in 0..=steps {
        let turn = share * i as f32 / steps as f32;
        let angle = turn * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (x, y) = (
            centre + RING_RADIUS * angle.cos(),
            centre + RING_RADIUS * angle.sin(),
        );
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path
}

/// The progress ring: a faint track and the accent arc over it.
fn ring(transfer: &TransferState) -> View {
    let share = share(transfer).unwrap_or(UNKNOWN_SHARE);
    let mut parts = vec![DrawPart {
        shape: DrawShape::Line {
            path: arc(1.0),
            width: RING_STROKE,
        },
        ink: Ink::of(Role::ControlFill),
    }];
    if share > 0.0 {
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path: arc(share),
                width: RING_STROKE,
            },
            ink: Ink::of(Role::Accent),
        });
    }
    view::draw(Key::named("transfer-ring"), parts).size(RING, RING)
}

/// `name` whole while it fits `most` characters, else its start and an
/// ellipsis.
#[must_use]
pub fn short(name: &str, most: usize) -> String {
    if name.chars().count() <= most {
        return name.to_owned();
    }
    let head: String = name.chars().take(most - 1).collect();
    format!("{head}\u{2026}")
}

/// The capsule's content for `transfer`.
#[must_use]
pub fn capsule(cx: &BarCx<'_>, transfer: &TransferState) -> View {
    let theme = cx.theme;
    let glyph = view::icon(Key::named("transfer-glyph"), "bluetooth", GLYPH).tint(Role::AccentLink);
    let name = view::text(
        Key::named("transfer-name"),
        &short(&transfer.name, NAME_CHARS),
        text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextHi,
        ),
    )
    .width(NAME_W);
    let mut open = conn_glyph::tap(theme, key(), [glyph, name, ring(transfer)])
        .label(copy::bt_receiving(&transfer.name));
    open = open.gap(GAP).padding_xy(PAD, 0.0);
    centred(view::row(Key::named("transfer-capsule")))
        .size(WIDTH, CAPSULE_H)
        .child(open)
}

/// The transfer piece.
#[derive(Clone, Copy, Debug)]
pub struct Transfer;

impl Piece for Transfer {
    fn id(&self) -> PieceId {
        PieceId::transfer()
    }

    fn name(&self) -> &'static str {
        copy::PAGE_BLUETOOTH
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        cx.connectivity
            .transfer()
            .map(|transfer| capsule(cx, transfer))
    }

    fn page(&self) -> Option<PageEntry> {
        None
    }

    fn face(&self, _cx: &BarCx<'_>) -> Option<Face> {
        None
    }

    /// Primary opens the Bluetooth sheet on the transfer row.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        if input.gesture == Gesture::Primary && input.key == key() {
            PieceAction::OpenPage(PageId::BLUETOOTH)
        } else {
            PieceAction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use celestina_ui::ViewKind;

    use super::*;
    use crate::{
        connectivity::{state::ConnectivityState, ConnectivityEvent},
        pieces::tests_support::with_state,
    };

    fn state(transferred: u64, size: Option<u64>) -> ConnectivityState {
        let mut state = ConnectivityState::default();
        state.apply(&ConnectivityEvent::Transfer(TransferState {
            alias: "Pixel 8".to_owned(),
            name: "foto.jpg".to_owned(),
            transferred,
            size,
        }));
        state
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|child| find(child, key))
    }

    fn texts(v: &View) -> Vec<String> {
        let mut out = Vec::new();
        if let ViewKind::Text { text, .. } = &v.kind {
            out.push(text.clone());
        }
        for child in &v.children {
            out.extend(texts(child));
        }
        out
    }

    #[test]
    fn transfer_capsule_shows_name_and_progress() {
        with_state(&state(1_000, Some(4_000)), |cx| {
            let v = Transfer.bar(cx).expect("capsule while a file arrives");
            assert_eq!(width(cx), WIDTH);
            assert!(texts(&v).contains(&"foto.jpg".to_owned()));
            let open = find(&v, key()).expect("the node that opens the sheet");
            assert!(open.interactive && open.focusable);
            assert!(find(&v, Key::named("transfer-glyph")).is_some());
            // The ring: its track and one arc.
            let ring = find(&v, Key::named("transfer-ring")).expect("ring");
            match &ring.kind {
                ViewKind::Draw { parts, .. } => assert_eq!(parts.len(), 2),
                other => panic!("not a drawing: {other:?}"),
            }
            let act = |gesture| {
                Transfer.activate(&PieceInput {
                    key: key(),
                    gesture,
                    cx,
                })
            };
            assert_eq!(
                act(Gesture::Primary),
                PieceAction::OpenPage(PageId::BLUETOOTH)
            );
            assert_eq!(act(Gesture::Middle), PieceAction::None);
        });
        with_state(&ConnectivityState::default(), |cx| {
            assert!(Transfer.bar(cx).is_none(), "nothing arrives");
            assert_eq!(width(cx), 0.0);
        });
    }

    #[test]
    fn the_ring_follows_the_share_that_arrived() {
        let share_of = |done, size| {
            share(&TransferState {
                alias: String::new(),
                name: String::new(),
                transferred: done,
                size,
            })
        };
        assert_eq!(share_of(1_000, Some(4_000)), Some(0.25));
        assert_eq!(share_of(9_000, Some(4_000)), Some(1.0), "never past full");
        assert_eq!(share_of(10, None), None);
        assert_eq!(share_of(10, Some(0)), None);
    }

    #[test]
    fn a_long_name_is_cut_with_an_ellipsis_for_the_capsule_only() {
        let long = "x".repeat(60);
        let cut = short(&long, NAME_CHARS);
        assert_eq!(cut.chars().count(), NAME_CHARS);
        assert!(cut.ends_with('\u{2026}'));
        assert_eq!(short("foto.jpg", NAME_CHARS), "foto.jpg");
    }
}
