//! The Antivirus page as a whole: the tabs over the scrolling column, and which board stands in for
//! the page or for one tab when Calisto's scans or quarantine cannot be read.

use calisto_client::{proto::EngineState, Area, AreaState, Link};
use celestina_app::{controls::segmented, View, ViewCx};
use celestina_tokens::generated::control;
use celestina_ui::{view, Key};

use super::{engine, keeps_tabs, quarantine, quarantine_readable, rows::key, scan, Antivirus, Tab};
use crate::{
    app::Section,
    copy::{self, antivirus as words},
    source::Env,
    states,
    widgets::{column_width, page_area},
};

/// What stands where the whole page would: `None` when there is something to do on it. A file that
/// can be given back is never hidden by what the scanner says.
pub fn board(env: &Env, cx: &ViewCx<'_>) -> Option<View> {
    let link = matches!(env.source.link(), Link::ReadOnly | Link::Ready);
    let listed = env.source.area(Area::Quarantine);
    if link && listed.state == AreaState::Ready && !listed.items.is_empty() {
        return None;
    }
    states::board(env, Section::Antivirus, cx)
}

pub(super) fn view(page: &Antivirus, env: &Env, cx: &ViewCx<'_>) -> View {
    let area = page_area(cx);
    let engine = engine(env);
    let down = |area| {
        engine.as_ref().and_then(|engine| match engine.state {
            EngineState::Missing => Some(scan::missing(area, cx)),
            EngineState::Off => Some(scan::off(area, cx)),
            _ => None,
        })
    };
    if !keeps_tabs(env) {
        if let Some(board) = down(area) {
            return board;
        }
        if engine.is_none() {
            return states::area_board(env, Area::Scans, copy::section::ANTIVIRUS, area, cx)
                .unwrap_or_else(|| states::loading(area, cx));
        }
    }
    let width = column_width(area.0);
    let quarantine_tab = words::tab_quarantine(Antivirus::count(env));
    let tabs = segmented(
        Antivirus::tabs_key(),
        &[words::TAB_SCAN, &quarantine_tab],
        usize::from(page.tab == Tab::Quarantine),
        cx,
    );
    let mut blocks = vec![view::row(key("tabs-row", 0)).width(width).child(tabs)];
    // A board inside the column takes what the tabs leave.
    let gap = cx.theme.spacing.sm;
    let room = (area.1 - control::SEGMENT_HEIGHT - gap).max(0.0);
    let held = |board: View| {
        view::col(Key::named("barita-av-tab-board"))
            .size(width, room)
            .child(board)
    };
    match page.tab {
        Tab::Scan => match (&engine, down((width, room))) {
            (_, Some(board)) => blocks.push(held(board)),
            (Some(engine), None) => blocks.extend(scan::blocks(page, env, engine, width, cx)),
            (None, None) => {
                let board = states::area_board(
                    env,
                    Area::Scans,
                    copy::section::ANTIVIRUS,
                    (width, room),
                    cx,
                );
                blocks.push(held(
                    board.unwrap_or_else(|| states::loading((width, room), cx)),
                ));
            }
        },
        Tab::Quarantine if quarantine_readable(env) => {
            blocks.extend(quarantine::blocks(page, env, width, cx));
        }
        Tab::Quarantine => {
            let board = states::area_board(
                env,
                Area::Quarantine,
                copy::section::ANTIVIRUS,
                (width, room),
                cx,
            );
            blocks.extend(board.map(held));
        }
    }
    let content = view::col(key("content", 0))
        .width(width)
        .gap(gap)
        .children(blocks);
    page.scroll.view(Antivirus::page_key(), content, area.1)
}
