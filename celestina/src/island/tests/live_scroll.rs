//! The "En vivo" page with more rows than room (CEL-D-050): the wheel and the
//! keyboard reach them, and the offset stays inside what is left.

use celestina_app_kit::fit::{check_fit, FitFault};
use celestina_shell::live::{Activity, Kind, Places};

use super::super::live::{sources::Privacy, LiveInput};
use super::super::{
    pages::{at_rest, live, page_view, PageCx},
    state::PAGE_SIZE,
};
use super::*;
use crate::pieces::tests_support::live_activity;

const W: f32 = 1920.0;

fn twelve() -> Vec<Activity> {
    (1..=12)
        .map(|id| live_activity(id, Kind::Progress))
        .collect()
}

fn frame(island: &mut Island, activities: &[Activity], now: Instant) {
    let input = LiveInput {
        activities,
        files: &[],
        settings: &Default::default(),
        privacy: &Privacy::default(),
        locked: false,
        due: None,
    };
    island.tick_live(&input, now);
    settle(island, now);
}

fn settle(island: &mut Island, now: Instant) {
    if island.stale {
        island.apply_views(now);
    }
    lay_fake(island, now);
}

/// The open "En vivo" page over `activities`, once it has grown.
fn open(activities: &[Activity]) -> (Island, Instant) {
    let (mut island, t0) = bar_island(W);
    island.set_output_height(600);
    island.stale = true;
    frame(&mut island, activities, t0);
    island.open(PageId::LIVE, t0);
    let t = t0 + Duration::from_secs(5);
    island.stale = true;
    settle(&mut island, t);
    (island, t)
}

fn rect(island: &Island, key: Key) -> Rect {
    let node = island.page.node_by_key(key).expect("the node");
    island.page.rect(node)
}

fn in_body(island: &Island, id: u64) -> bool {
    let body = rect(island, Key::named("body"));
    let row = rect(island, Key::indexed("live-row", id));
    row.y >= body.y - 0.5 && row.y + row.h <= body.y + body.h + 0.5
}

fn wheel(island: &mut Island, vertical: f32, now: Instant) {
    let (x, y) = centre(rect(island, Key::named("body")));
    feed(
        island,
        InputEvent::Axis {
            x,
            y,
            vertical,
            horizontal: 0.0,
            notches: 0.0,
        },
        now,
    );
    settle(island, now);
}

#[test]
fn every_row_is_reachable_by_scroll() {
    let list = twelve();
    let (mut island, t) = open(&list);
    let content = live::content_height(
        &island.theme,
        &list,
        &Places::default(),
        PAGE_SIZE.0 - 2.0 * island.theme.spacing.lg,
    );
    assert_eq!(rect(&island, Key::named("live-rows")).h, content);
    assert!(content > rect(&island, Key::named("body")).h, "premise");
    assert!(in_body(&island, 1) && !in_body(&island, 12));

    wheel(&mut island, 10_000.0, t);
    assert!(in_body(&island, 12) && !in_body(&island, 1));
    let body = rect(&island, Key::named("body"));
    let rows = rect(&island, Key::named("live-rows"));
    assert!((rows.y + rows.h - (body.y + body.h)).abs() < 0.5);

    wheel(&mut island, -10_000.0, t);
    assert_eq!(island.page_offset(), 0.0);
    assert!(in_body(&island, 1));
}

#[test]
fn focus_brings_its_row_into_view() {
    let list = twelve();
    let (mut island, t) = open(&list);
    let mut reached = [false; 12];
    for _ in 0..80 {
        feed(&mut island, key_event(0xff09), t);
        settle(&mut island, t);
        let Some(focused) = island.page.highlight().focused else {
            continue;
        };
        let at = island.page.rect(focused);
        let rows = rect(&island, Key::named("live-rows"));
        if at.y < rows.y || at.y + at.h > rows.y + rows.h {
            continue;
        }
        let body = rect(&island, Key::named("body"));
        assert!(at.y >= body.y - 0.5 && at.y + at.h <= body.y + body.h + 0.5);
        for (seen, id) in reached.iter_mut().zip(1..) {
            let row = rect(&island, Key::indexed("live-row", id));
            *seen |= at.y >= row.y && at.y < row.y + row.h;
        }
    }
    assert_eq!(reached, [true; 12]);
}

#[test]
fn the_offset_is_clamped_when_rows_leave() {
    let list = twelve();
    let (mut island, t) = open(&list);
    wheel(&mut island, 10_000.0, t);
    let deep = island.page_offset();
    frame(&mut island, &list[..11], t);
    assert!(island.page_offset() > 0.0 && island.page_offset() < deep);
    assert!(in_body(&island, 11));
    frame(&mut island, &list[..2], t);
    assert_eq!(island.page_offset(), 0.0);

    // Another page, and back: at the top.
    frame(&mut island, &list, t);
    wheel(&mut island, 10_000.0, t);
    assert!(island.page_offset() > 0.0);
    island.open(PageId::ACTIVITY, t);
    settle(&mut island, t);
    island.open(PageId::LIVE, t);
    settle(&mut island, t);
    assert_eq!(island.page_offset(), 0.0);
}

#[test]
fn the_rows_of_the_scrolled_page_fit() {
    let list = twelve()[..4].to_vec();
    let (island, _) = open(&list);
    let build = |theme: &Theme, size: (f32, f32)| {
        at_rest(theme, |controls| {
            let cx = PageCx {
                controls,
                ..island.page_cx(controls)
            };
            let page = page_view(PageId::LIVE);
            celestina_ui::view::col(Key::named("root"))
                .size(size.0, size.1)
                .padding(theme.spacing.xl)
                .child(
                    celestina_ui::view::col(Key::named("page"))
                        .width(cx.content_width())
                        .child(page.view(&cx)),
                )
        })
    };
    let mut faults = check_fit(&build, (crate::island::state::PAGE_SIZE.0 + 40.0, 1200.0));
    // The page is the Island's: the room beside it is the wallpaper.
    faults.retain(|fault| !matches!(fault, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
    assert_eq!(faults, vec![]);
}

#[test]
fn a_tall_live_sheet_scrolls_like_any_sheet() {
    let list = twelve();
    let (mut island, t0) = level_island();
    island.set_reduced_motion(true);
    frame(&mut island, &list, t0);
    assert!(island.open_page_sheet(volume(), PageId::LIVE, t0, &mut fake_measure));
    let t = t0 + ms(500);
    step(&mut island, t);
    let body = island.sheets.body_size().unwrap_or_default().1;
    assert!(
        body > live::content_height(
            &island.theme,
            &list,
            &Places::default(),
            PAGE_SIZE.0 - 2.0 * island.theme.spacing.lg,
        ),
        "all built"
    );
    assert!(island.sheets.scroll().can_scroll());
}

#[test]
fn a_capsule_sheet_lists_only_its_activity() {
    let list = twelve();
    let (mut island, t0) = level_island();
    island.set_reduced_motion(true);
    frame(&mut island, &list, t0);
    let capsule = list[2].id;
    // What `open_page_sheet` sets when a capsule's piece opens the sheet.
    island.live_only = Some(capsule);
    island.at_rest(|controls| {
        let cx = island.page_cx(controls);
        let panel = island.sheet_cx(PageId::LIVE, controls).live;
        assert_eq!(panel.listed().len(), 1);
        assert_eq!(cx.live.listed().len(), 12);
        assert_eq!(
            island.sheet_title(PageId::LIVE, "En vivo"),
            crate::copy::live_kind_title(Kind::Progress)
        );
    });
}
