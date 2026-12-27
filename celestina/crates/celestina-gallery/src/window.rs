//! Gallery sections for the window ladder, the capsule's states, section
//! labels, side-list entries and page kinds of an app window.

use celestina_app::{
    controls::{button, button_with_icon, card, first_section, row, section, ButtonKind, RowState},
    nav::{self, NavEntry},
    page, ViewCx,
};
use celestina_app_pieces::{start, Start};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, View};
use taffy::AlignItems;

use super::{board_key, caption, control_key, shown, states};

/// The content widths the card boards lay out for: one column to four at
/// `contentColumnMin` (480) and the 24 gap.
const CARD_WIDTHS: [f32; 4] = [480.0, 984.0, 1488.0, 1992.0];

/// The widths the graph height is sampled at: under, inside and over its clamp.
const GRAPH_WIDTHS: [f32; 3] = [400.0, 900.0, 1600.0];

/// The window widths of the side-list boards: a list and a rail.
const NAV_WIDTHS: [f32; 2] = [900.0, 640.0];

/// The heights of a side-list board and the start board. No token names them.
const NAV_BOARD_HEIGHT: f32 = 420.0;
const START_BOARD: (f32, f32) = (900.0, 420.0);

/// The views of the section `name`, or `None` when it is not drawn here.
pub(crate) fn section_views(name: &str, cx: &ViewCx<'_>) -> Option<Vec<View>> {
    Some(match name {
        "window-ladder" => vec![ladder(name, cx)],
        "capsule-states" => vec![
            states(name, 0, cx, |key, enabled| {
                button(key, "Normal", ButtonKind::Normal, enabled, cx)
            }),
            states(name, 4, cx, |key, enabled| {
                button_with_icon(key, "settings", "Main", ButtonKind::Main, enabled, cx)
            }),
        ],
        "section" => vec![sections(name, cx)],
        "nav-entries" => vec![nav_boards(name, cx)],
        "page-kinds" => vec![page_kinds(name, cx)],
        _ => return None,
    })
}

/// Every step of the window ladder, set in its size and role weight.
fn ladder(name: &str, cx: &ViewCx<'_>) -> View {
    let t = &cx.theme.type_scale;
    let steps: [(&str, f32, Weight); 9] = [
        ("mini", t.mini, Weight::Label),
        ("caption", t.caption, Weight::Regular),
        ("rowSecondary", t.row_secondary, Weight::Regular),
        ("body", t.body, Weight::Regular),
        ("rowTitle", t.row_title, Weight::Regular),
        ("title", t.title, Weight::Semibold),
        ("headerCollapsed", t.header_collapsed, Weight::Semibold),
        ("headerExpanded", t.header_expanded, Weight::Semibold),
        ("display", t.display, Weight::Semibold),
    ];
    let rows = steps
        .into_iter()
        .enumerate()
        .map(|(n, (role, size, weight))| {
            view::row(board_key(name, n as u64)).child(view::text(
                control_key(name, n as u64),
                &format!("{role} {size}"),
                TextStyle {
                    size,
                    weight,
                    tabular: false,
                    role: Role::TextHi,
                },
            ))
        });
    view::col(board_key(name, 99))
        .gap(cx.theme.spacing.sm)
        .children(rows)
}

/// The width of the section board.
const SECTIONS_W: f32 = 420.0;

/// A section label over a card: the page's first one, then one that follows.
fn sections(name: &str, cx: &ViewCx<'_>) -> View {
    let body = |n: u64, text: &str| {
        card(
            board_key(name, 10 + n),
            vec![caption(board_key(name, 20 + n), text, cx)],
            cx,
        )
    };
    view::col(board_key(name, 0))
        .width(SECTIONS_W)
        .child(first_section(
            control_key(name, 0),
            "Networks",
            body(0, "The first section has nothing above it"),
            cx,
        ))
        .child(section(
            control_key(name, 1),
            "Devices",
            body(1, "A section after another sits one section gap below"),
            cx,
        ))
}

/// The side list as a list and as a rail: groups, items with a badge, status
/// rows and the footer.
fn nav_boards(name: &str, cx: &ViewCx<'_>) -> View {
    let entries = [
        NavEntry::Group("Library"),
        NavEntry::Item {
            icon: "settings",
            title: "Programs",
            badge: 3,
        },
        NavEntry::Item {
            icon: "settings",
            title: "A title long enough that it has to be cut short",
            badge: 12,
        },
        NavEntry::Group("Devices"),
        NavEntry::Status {
            icon: "settings",
            title: "Phone",
            detail: Some(nav::Detail {
                text: "100 %",
                warning: false,
            }),
            muted: false,
        },
        NavEntry::Status {
            icon: "settings",
            title: "Tablet",
            detail: Some(nav::Detail {
                text: "9 %",
                warning: true,
            }),
            muted: true,
        },
    ];
    let boards = NAV_WIDTHS.iter().enumerate().map(|(n, width)| {
        let footer = button_with_icon(
            control_key(name, 50 + n as u64),
            "settings",
            "Add program",
            ButtonKind::Normal,
            true,
            cx,
        );
        let list = nav::side_list_entries(
            cx.theme,
            &format!("gallery-nav-{n}"),
            &entries,
            1,
            *width,
            Some(footer),
        );
        let mode = nav::mode(*width);
        let board = view::col(board_key(name, n as u64))
            .size(nav::width(mode), NAV_BOARD_HEIGHT)
            .child(list);
        shown(
            name,
            n as u64,
            &format!("window {width} wide: {mode:?}"),
            board,
            cx,
        )
    });
    let mut line = view::row(board_key(name, 90)).gap(cx.theme.spacing.xxxl);
    line.style.align_items = AlignItems::START;
    line.children(boards)
}

/// Cards in one to four columns, the start screen and the graph heights.
fn page_kinds(name: &str, cx: &ViewCx<'_>) -> View {
    let mut kinds = Vec::new();
    for (n, width) in CARD_WIDTHS.iter().enumerate() {
        let sections: Vec<(View, usize)> = (0u64..4)
            .map(|i| {
                let key = 100 * (n as u64 + 1) + i;
                let count = (i % 2) + 1;
                let rows = (0..count)
                    .map(|r| {
                        row(
                            board_key(name, key * 10 + r),
                            vec![caption(board_key(name, key * 100 + r), "A row", cx)],
                            RowState::Static,
                            cx,
                        )
                    })
                    .collect();
                let body = card(board_key(name, key), rows, cx);
                (
                    section(control_key(name, key), "Section", body, cx),
                    count as usize,
                )
            })
            .collect();
        let cards = page::cards(&format!("gallery-cards-{n}"), *width, sections);
        kinds.push(shown(
            name,
            n as u64,
            &format!("cards, content {width} wide"),
            cards,
            cx,
        ));
    }
    let actions = vec![
        button(
            control_key(name, 500),
            "Open file",
            ButtonKind::Main,
            true,
            cx,
        ),
        button(
            control_key(name, 501),
            "New document",
            ButtonKind::Normal,
            true,
            cx,
        ),
    ];
    // `start` sizes itself by the window: build it against the board's size.
    let board = ViewCx {
        theme: cx.theme,
        size: START_BOARD,
        text_scale: cx.text_scale,
        reduced_motion: cx.reduced_motion,
        activated: cx.activated,
        scale: cx.scale,
        now: cx.now,
        window: cx.window,
        lit: cx.lit,
        motions: cx.motions,
    };
    let screen = start(
        "gallery-start",
        Start {
            icon: "file-text",
            title: "No document",
            lead: Some("Open a file or start a new one."),
            actions,
            refusal: None,
            recents: None,
        },
        &board,
    );
    kinds.push(shown(
        name,
        10,
        "start",
        view::col(board_key(name, 600))
            .size(START_BOARD.0, START_BOARD.1)
            .child(screen),
        cx,
    ));
    let heights = GRAPH_WIDTHS
        .iter()
        .map(|w| format!("{w} wide: {} high", page::graph_height(*w)))
        .collect::<Vec<_>>()
        .join(" · ");
    kinds.push(caption(
        board_key(name, 700),
        &format!("graph height: {heights}"),
        cx,
    ));
    view::col(board_key(name, 800))
        .gap(cx.theme.spacing.xl)
        .children(kinds)
}
