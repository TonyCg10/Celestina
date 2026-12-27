//! Where every piece of the window sits (`siderita-qt-main-window.md` §1): a
//! pure function of the window size and a few facts, so tests need no tree.

use celestina_app::Rect;
use celestina_tokens::generated::{control, size};
use celestina_tokens::Metrics;

/// The side panel shows from this window width (token candidate).
pub const SIDE_MIN_WINDOW: f32 = 820.0;
/// Tab strip, shown from two tabs (token candidate).
pub const TAB_HEIGHT: f32 = 36.0;
/// Context header of search, recent and trash (token candidate).
pub const CONTEXT_HEIGHT: f32 = 40.0;
/// Header of the details view (`round(11 * 1.0) + 18`).
pub const DETAILS_HEIGHT: f32 = 29.0;
/// A list row's slot pads its plate this much a side.
pub const ROW_SLOT_INSET: f32 = 4.0;
/// Room under the list for the capsule: its height and 24.
pub fn footer(button: f32) -> f32 {
    button + 24.0
}
/// Bottom capsule's width (token candidate).
pub const CAPSULE_WIDTH: f32 = 102.0;
/// The search pill's widest (token candidate).
pub const SEARCH_MAX: f32 = 360.0;
/// The path pill's narrowest.
pub const PATH_MIN: f32 = 180.0;

/// What the layout depends on.
#[derive(Clone, Copy, Debug)]
pub struct LayoutInput {
    pub size: (f32, f32),
    pub metrics: Metrics,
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

/// The search pill's width: `round(max(h, min(360, W*0.42, W-188)))` for a
/// bar `bar_width` wide and pills `h` tall; `h` while collapsed.
pub fn search_width(bar_width: f32, expanded: bool, h: f32) -> f32 {
    if !expanded {
        return h;
    }
    h.max(SEARCH_MAX.min(bar_width * 0.42).min(bar_width - 188.0))
        .round()
}

impl Layout {
    pub fn new(input: LayoutInput) -> Layout {
        let (w, h) = input.size;
        let m = input.metrics;
        // The gap round the first-level boxes, between the floating pieces
        // and between stacked rows.
        let (margin, inset_px, row_gap) = (m.window_margin, m.spacing.md, m.spacing.sm);
        let (top_bar, panel_gap, pill) = (m.title_band, m.spacing.md, m.button);
        // The suite's list plate.
        let side_width = control::SIDEBAR_WIDTH - margin;
        let side_visible = w >= SIDE_MIN_WINDOW;
        let (side, info) = if side_visible {
            let top = h - margin - input.info_height;
            (
                Some(Rect {
                    x: margin,
                    y: top_bar,
                    w: side_width,
                    h: (top - panel_gap - top_bar).max(0.0),
                }),
                Some(Rect {
                    x: margin,
                    y: top,
                    w: side_width,
                    h: input.info_height,
                }),
            )
        } else {
            (None, None)
        };
        // On the line of the bar's title, as the shared page frame.
        let doc_x = if side_visible {
            control::SIDEBAR_WIDTH + margin + m.plate_padding
        } else {
            margin
        };
        // What keeps the list's square corners out of the window's: 16 px
        // from its edges, whatever the margin.
        let clear = (size::WINDOW_MARGIN - margin).max(0.0); // style: allow 16 px from the edges in every density
                                                             // The right end the title band's controls share.
        let end = celestina_app_kit::size::corner_inset(m.radius.window).max(margin);
        let doc = Rect {
            x: doc_x,
            y: top_bar,
            w: (w - doc_x - end).max(0.0),
            h: (h - top_bar - margin).max(0.0),
        };
        let inner_w = (doc.w - 2.0 * inset_px).max(0.0);
        let bar = Rect {
            x: doc.x + inset_px,
            y: doc.y + inset_px,
            w: inner_w,
            h: pill,
        };
        let search_w = input
            .search_shown
            .unwrap_or_else(|| search_width(inner_w, input.search_expanded, pill));
        let search_pill = Rect {
            x: bar.x + inner_w - search_w,
            y: bar.y,
            w: search_w,
            h: pill,
        };
        let path_pill = Rect {
            x: bar.x,
            y: bar.y,
            w: PATH_MIN.max(search_pill.x - row_gap - bar.x),
            h: pill,
        };
        let mut below = bar.y + pill;
        let mut inset = inset_px + pill;
        let mut stack = |height: f32| {
            let rect = Rect {
                x: bar.x,
                y: below + row_gap,
                w: inner_w,
                h: height,
            };
            below = rect.y + height;
            inset += row_gap + height;
            rect
        };
        let tabs = input.tabs.then(|| stack(TAB_HEIGHT));
        let context = input.context.then(|| stack(CONTEXT_HEIGHT));
        inset += row_gap;
        let card_y = bar.y - inset_px;
        let card = Rect {
            x: doc.x,
            y: card_y,
            w: doc.w,
            h: (doc.y + doc.h - card_y).max(0.0),
        };
        // As wide as a row's plate (the list's slot pads it 4 a side), so
        // the column titles stand over the columns.
        let details = input.details.then_some(Rect {
            x: card.x + clear + ROW_SLOT_INSET,
            y: card.y + inset,
            w: (card.w - 2.0 * (clear + ROW_SLOT_INSET)).max(0.0),
            h: DETAILS_HEIGHT,
        });
        let list_top = card.y
            + inset
            + if input.details {
                DETAILS_HEIGHT + inset_px
            } else {
                m.spacing.lg
            };
        let list = Rect {
            x: card.x + clear,
            y: list_top,
            w: (card.w - 2.0 * clear).max(0.0),
            h: (card.y + card.h - clear - list_top).max(0.0),
        };
        let capsule = Rect {
            x: card.x + inset_px,
            y: card.y + card.h - pill - inset_px,
            w: CAPSULE_WIDTH,
            h: pill,
        };
        Layout {
            side,
            info,
            doc,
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
