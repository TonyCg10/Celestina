//! Where every piece of the window sits (`siderita-qt-main-window.md` §1): a
//! pure function of the window size and a few facts, so tests need no tree.

use celestina_app::Rect;
use celestina_tokens::generated::{size, spacing};

/// Gap every first-level box keeps from the window edge.
pub const MARGIN: f32 = size::WINDOW_MARGIN;
/// Side panel width (token candidate; the style's 208 is not Siderita's).
pub const SIDE_WIDTH: f32 = 220.0;
/// The side panel shows from this window width (token candidate).
pub const SIDE_MIN_WINDOW: f32 = 820.0;
/// Gap between the side panel and the info panel.
pub const PANEL_GAP: f32 = spacing::MD;
/// Inset of the floating pieces inside the document region.
pub const INSET: f32 = spacing::MD;
/// Heading at rest (token candidate).
pub const HEADING_HEIGHT: f32 = 60.0;
/// Path and search pills (token candidate).
pub const PILL_HEIGHT: f32 = size::CONTROL_HEIGHT_LG;
/// Tab strip, shown from two tabs (token candidate).
pub const TAB_HEIGHT: f32 = 36.0;
/// Context header of search, recent and trash (token candidate).
pub const CONTEXT_HEIGHT: f32 = 40.0;
/// Header of the details view (`round(11 * 1.0) + 18`).
pub const DETAILS_HEIGHT: f32 = 29.0;
/// List row (token candidate).
pub const ROW_HEIGHT: f32 = size::ROW_HEIGHT_LG;
/// A list row's slot pads its plate this much a side.
pub const ROW_SLOT_INSET: f32 = 4.0;
/// Room under the list for the capsule (34 + 24).
pub const FOOTER: f32 = 58.0;
/// Bottom capsule (token candidate).
pub const CAPSULE_SIZE: (f32, f32) = (102.0, 34.0);
/// Gap between stacked floating rows.
pub const ROW_GAP: f32 = spacing::SM;
/// The search pill's widest (token candidate).
pub const SEARCH_MAX: f32 = 360.0;
/// The path pill's narrowest.
pub const PATH_MIN: f32 = 180.0;

/// What the layout depends on.
#[derive(Clone, Copy, Debug)]
pub struct LayoutInput {
    pub size: (f32, f32),
    /// How far the heading has retired, 0 (shown) to 1 (gone).
    pub retired: f32,
    pub tabs: bool,
    pub context: bool,
    pub details: bool,
    /// The info panel's height.
    pub info_height: f32,
    pub search_expanded: bool,
    /// The width the search pill shows mid-glide; `None` is its rest width.
    pub search_shown: Option<f32>,
}

/// Every rectangle, in window px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub side: Option<Rect>,
    pub info: Option<Rect>,
    pub doc: Rect,
    pub heading: Rect,
    pub bar: Rect,
    pub path_pill: Rect,
    pub search_pill: Rect,
    pub tabs: Option<Rect>,
    pub context: Option<Rect>,
    pub details: Option<Rect>,
    pub card: Rect,
    /// The list's viewport, inside the card.
    pub list: Rect,
    pub capsule: Rect,
}

/// The search pill's width: `round(max(42, min(360, W*0.42, W-188)))` for a
/// top bar `bar_width` wide, 42 while collapsed.
pub fn search_width(bar_width: f32, expanded: bool) -> f32 {
    if !expanded {
        return PILL_HEIGHT;
    }
    PILL_HEIGHT
        .max(SEARCH_MAX.min(bar_width * 0.42).min(bar_width - 188.0))
        .round()
}

impl Layout {
    pub fn new(input: LayoutInput) -> Layout {
        let (w, h) = input.size;
        let r = input.retired.clamp(0.0, 1.0);
        let side_visible = w >= SIDE_MIN_WINDOW;
        let (side, info) = if side_visible {
            let top = h - MARGIN - input.info_height;
            (
                Some(Rect {
                    x: MARGIN,
                    y: MARGIN,
                    w: SIDE_WIDTH,
                    h: (top - PANEL_GAP - MARGIN).max(0.0),
                }),
                Some(Rect {
                    x: MARGIN,
                    y: top,
                    w: SIDE_WIDTH,
                    h: input.info_height,
                }),
            )
        } else {
            (None, None)
        };
        let doc_x = if side_visible {
            MARGIN + SIDE_WIDTH + MARGIN
        } else {
            MARGIN
        };
        let doc = Rect {
            x: doc_x,
            y: MARGIN,
            w: (w - doc_x - MARGIN).max(0.0),
            h: (h - 2.0 * MARGIN).max(0.0),
        };
        let inner_w = (doc.w - 2.0 * INSET).max(0.0);
        let heading_h = (HEADING_HEIGHT * (1.0 - r)).round();
        let heading = Rect {
            x: doc.x + INSET,
            y: doc.y + INSET * (1.0 - r),
            w: inner_w,
            h: heading_h,
        };
        let bar_y = heading.y - doc.y + heading_h + 16.0 * (1.0 - r) + INSET * r;
        let bar = Rect {
            x: doc.x + INSET,
            y: doc.y + bar_y,
            w: inner_w,
            h: PILL_HEIGHT,
        };
        let search_w = input
            .search_shown
            .unwrap_or_else(|| search_width(inner_w, input.search_expanded));
        let search_pill = Rect {
            x: bar.x + inner_w - search_w,
            y: bar.y,
            w: search_w,
            h: PILL_HEIGHT,
        };
        let path_pill = Rect {
            x: bar.x,
            y: bar.y,
            w: PATH_MIN.max(search_pill.x - ROW_GAP - bar.x),
            h: PILL_HEIGHT,
        };
        let mut below = bar.y + PILL_HEIGHT;
        let mut inset = INSET + PILL_HEIGHT;
        let mut stack = |height: f32| {
            let rect = Rect {
                x: bar.x,
                y: below + ROW_GAP,
                w: inner_w,
                h: height,
            };
            below = rect.y + height;
            inset += ROW_GAP + height;
            rect
        };
        let tabs = input.tabs.then(|| stack(TAB_HEIGHT));
        let context = input.context.then(|| stack(CONTEXT_HEIGHT));
        inset += ROW_GAP;
        let card_y = bar.y - INSET;
        let card = Rect {
            x: doc.x,
            y: card_y,
            w: doc.w,
            h: (doc.y + doc.h - card_y).max(0.0),
        };
        // As wide as a row's plate (the list's slot pads it 4 a side), so
        // the column titles stand over the columns.
        let details = input.details.then_some(Rect {
            x: card.x + ROW_SLOT_INSET,
            y: card.y + inset,
            w: (card.w - 2.0 * ROW_SLOT_INSET).max(0.0),
            h: DETAILS_HEIGHT,
        });
        let list_top = card.y
            + inset
            + if input.details {
                DETAILS_HEIGHT + INSET
            } else {
                16.0
            };
        let list = Rect {
            x: card.x,
            y: list_top,
            w: card.w,
            h: (card.y + card.h - list_top).max(0.0),
        };
        let capsule = Rect {
            x: card.x + INSET,
            y: card.y + card.h - CAPSULE_SIZE.1 - INSET,
            w: CAPSULE_SIZE.0,
            h: CAPSULE_SIZE.1,
        };
        Layout {
            side,
            info,
            doc,
            heading,
            bar,
            path_pill,
            search_pill,
            tabs,
            context,
            details,
            card,
            list,
            capsule,
        }
    }
}

/// Room between the notices and the card's right edge (`ActivityStack`).
const NOTICE_INSET: f32 = 12.0;
/// Room between the notices and the capsule's row under them.
const NOTICE_LIFT: f32 = 8.0;

/// Where the window's notices sit (`siderita-qt-main-window.md` §8): at the
/// card's lower right, above the capsule's row, never wider than the room
/// beside the capsule.
pub fn notice_area(layout: &Layout) -> Rect {
    let card = layout.card;
    let right = card.x + card.w - NOTICE_INSET;
    let bottom = layout.capsule.y - NOTICE_LIFT;
    let left = layout.capsule.x + layout.capsule.w + NOTICE_INSET;
    Rect {
        x: left,
        y: card.y,
        w: (right - left).max(0.0),
        h: (bottom - card.y).max(0.0),
    }
}
