//! The live piece (CEL-D-049): no capsule of its own, only the Island's "En
//! vivo" page, first among the tabs.

use celestina_ui::View;

use super::{BarCx, Face, PageEntry, PageId, Piece, PieceAction, PieceId, PieceInput};
use crate::{copy, island::pages::live::LivePage};

/// The live piece.
#[derive(Clone, Copy, Debug)]
pub struct Live;

impl Piece for Live {
    fn id(&self) -> PieceId {
        PieceId("live")
    }

    fn name(&self) -> &'static str {
        copy::PAGE_LIVE
    }

    fn bar(&self, _cx: &BarCx<'_>) -> Option<View> {
        None
    }

    fn page(&self) -> Option<PageEntry> {
        Some(PageEntry {
            id: PageId::LIVE,
            view: &LivePage,
        })
    }

    fn face(&self, _cx: &BarCx<'_>) -> Option<Face> {
        None
    }

    fn activate(&self, _input: &PieceInput<'_>) -> PieceAction {
        PieceAction::None
    }
}
