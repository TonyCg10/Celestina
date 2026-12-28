//! The live piece (CEL-D-049): the Island's "En vivo" page, first among the
//! tabs, and the capsules of the activities the bar has no other piece for
//! (CEL-D-050). No layout names it: the bar puts it first in its end zone.

use celestina_paint::{Role, Weight};
use celestina_shell::live::{Activity, Kind};
use celestina_ui::{view, Key, View};

use super::{
    conn_glyph, BarCx, Face, Gesture, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput,
};
use crate::{
    bar::PIECE_GAP,
    copy,
    island::{
        live::view::{glyph, kind_icon, name_of, segment_text},
        pages::live::LivePage,
        state::PILL_H,
        view::{centred, text_style},
    },
};

/// The id the capsules' piece answers to.
pub const PIECE_ID: &str = "live";

/// The widest a capsule's text gets, logical px: the transfer capsule's.
const TEXT_W: f32 = 150.0;

/// The live piece.
#[derive(Clone, Copy, Debug)]
pub struct Live;

/// Whether this piece draws the capsule of `kind`; music, a recording and a
/// received file have their own.
#[must_use]
pub fn draws(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Scan | Kind::Eject | Kind::Progress | Kind::Command | Kind::Restart
    )
}

/// The capsule of activity `id`.
#[must_use]
pub fn key(id: u64) -> Key {
    Key::indexed("bar-live", id)
}

fn capsule(activity: &Activity, cx: &BarCx<'_>) -> View {
    let theme = cx.theme;
    let text = view::text(
        Key::named("bar-live-text"),
        &segment_text(activity),
        text_style(theme.type_scale.body, Weight::Semibold, true, Role::TextHi),
    )
    .elide()
    .min_width(0.0)
    .max_width(TEXT_W);
    // Steady: the bar is not built again for a pulse.
    let mark = glyph(activity, 1.0).shrink(0.0);
    conn_glyph::tap(theme, key(activity.id), [mark, text])
        .height(PILL_H)
        .label(name_of(activity))
}

impl Piece for Live {
    fn id(&self) -> PieceId {
        PieceId(PIECE_ID)
    }

    fn name(&self) -> &'static str {
        copy::PAGE_LIVE
    }

    fn bar(&self, cx: &BarCx<'_>) -> Option<View> {
        (!cx.live.is_empty()).then(|| {
            centred(view::row(Key::named("bar-live-row")))
                .gap(PIECE_GAP)
                .children(cx.live.iter().map(|activity| capsule(activity, cx)))
        })
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::LIVE,
            view: &LivePage,
        })
    }

    /// The first capsule's.
    fn face(&self, cx: &BarCx<'_>) -> Option<Face> {
        cx.live.first().map(|activity| Face {
            icon: kind_icon(activity.kind),
            text: Some(segment_text(activity)),
        })
    }

    /// Primary opens the "En vivo" page.
    fn activate(&self, input: &PieceInput<'_>) -> PieceAction {
        let ours = input.cx.live.iter().any(|a| key(a.id) == input.key);
        if ours && input.gesture == Gesture::Primary {
            PieceAction::OpenPage(PageId::LIVE)
        } else {
            PieceAction::None
        }
    }
}
