//! The Notifications page with more history than room (CEL-D-050): the wheel
//! and the keyboard reach every kept row, and a clipped row takes no click.

use super::super::pages::{notifications, HistoryRow, RowAction};
use super::*;

const W: f32 = 1920.0;
const BTN: u32 = BTN_LEFT;

/// Fifty rows, newest first; the last one still has a button.
fn fifty() -> Vec<HistoryRow> {
    (1..=50)
        .map(|id| HistoryRow {
            id,
            summary: format!("summary {id}"),
            body: format!("body {id}"),
            when: "12:00".to_owned(),
            live: id == 50,
            actions: if id == 50 {
                vec![RowAction {
                    key: "go".to_owned(),
                    label: "Go".to_owned(),
                    danger: false,
                }]
            } else {
                Vec::new()
            },
            ..HistoryRow::default()
        })
        .collect()
}

fn settle(island: &mut Island, now: Instant) {
    if island.stale {
        island.apply_views(now);
    }
    lay_fake(island, now);
}

fn show(island: &mut Island, rows: &[HistoryRow], now: Instant) {
    island.history = rows.to_vec();
    island.presented = rows.to_vec();
    island.stale = true;
    settle(island, now);
}

/// The open Notifications page over `rows`, once it has grown.
fn open(rows: &[HistoryRow]) -> (Island, Instant) {
    let (mut island, t0) = bar_island(W);
    island.set_output_height(600);
    island.set_reduced_motion(true);
    show(&mut island, rows, t0);
    island.open(PageId::NOTIFICATIONS, t0);
    let t = t0 + Duration::from_secs(5);
    island.stale = true;
    settle(&mut island, t);
    (island, t)
}

fn rect(island: &Island, key: Key) -> Rect {
    let node = island.page.node_by_key(key).expect("the node");
    island.page.rect(node)
}

fn in_body(island: &Island, key: Key) -> bool {
    let body = rect(island, Key::named("body"));
    let at = rect(island, key);
    at.y >= body.y - 0.5 && at.y + at.h <= body.y + body.h + 0.5
}

fn wheel(island: &mut Island, vertical: f32, now: Instant) {
    let (x, y) = centre(rect(island, Key::named("body")));
    let ev = InputEvent::Axis {
        x,
        y,
        vertical,
        horizontal: 0.0,
        notches: 0.0,
    };
    feed(island, ev, now);
    settle(island, now);
}

#[test]
fn every_kept_row_is_reachable_and_the_head_and_tabs_stay_put() {
    let rows = fifty();
    let (mut island, t) = open(&rows);
    let content = notifications::content_height(&island.theme, &rows);
    assert_eq!(rect(&island, Key::named("notifications-rows")).h, content);
    assert!(content > rect(&island, Key::named("body")).h, "premise");
    assert!(in_body(&island, notifications::row_key(1)));
    assert!(!in_body(&island, notifications::row_key(50)));
    let head = rect(&island, notifications::switch_key());
    let tab = rect(&island, tabs::tab_key(PageId::NOTIFICATIONS));

    wheel(&mut island, 100_000.0, t);
    assert!(in_body(&island, notifications::row_key(50)));
    assert!(!in_body(&island, notifications::row_key(1)));
    assert_eq!(rect(&island, notifications::switch_key()), head);
    assert_eq!(rect(&island, tabs::tab_key(PageId::NOTIFICATIONS)), tab);

    wheel(&mut island, -100_000.0, t);
    assert_eq!(island.page_offset(), 0.0);
}

#[test]
fn a_clipped_row_takes_no_click_and_a_scrolled_one_does() {
    let rows = fifty();
    let (mut island, t) = open(&rows);
    let remove = |id| IslandAction::Notification(NotificationsCommand::Remove(id));
    let body = rect(&island, Key::named("body"));
    // The first close button that lies wholly below the body.
    let hidden = (1..=50)
        .find(|id| rect(&island, notifications::dismiss_key(*id)).y >= body.y + body.h)
        .expect("a clipped row");
    let at = centre(rect(&island, notifications::dismiss_key(hidden)));
    assert!(!click_at(&mut island, at, BTN, t).contains(&remove(hidden)));
    // That place may be a tab's: a fresh page for the rest.
    let (mut island, t) = open(&rows);
    let body = rect(&island, Key::named("body"));

    wheel(&mut island, 100_000.0, t);
    // The nearest close button the body cut off at the top.
    let gone = (1..=50)
        .rev()
        .find(|id| {
            let at = rect(&island, notifications::dismiss_key(*id));
            at.y + at.h <= body.y
        })
        .expect("a row above");
    let at = centre(rect(&island, notifications::dismiss_key(gone)));
    assert!(!click_at(&mut island, at, BTN, t).contains(&remove(gone)));
    // A press between pieces closes the page: a fresh one, at its end.
    let (mut island, t) = open(&rows);
    wheel(&mut island, 100_000.0, t);
    settle(&mut island, t);
    let at = centre(rect(&island, notifications::action_key(50, 0)));
    assert_eq!(
        click_at(&mut island, at, BTN, t),
        [IslandAction::Notification(NotificationsCommand::Invoke(
            50,
            "go".to_owned()
        ))]
    );
    settle(&mut island, t);
    let at = centre(rect(&island, notifications::dismiss_key(49)));
    assert_eq!(click_at(&mut island, at, BTN, t), [remove(49)]);
}

#[test]
fn focus_brings_its_row_into_view() {
    let rows = fifty();
    let (mut island, t) = open(&rows);
    let mut reached = [false; 50];
    for _ in 0..80 {
        feed(&mut island, key_event(0xff09), t);
        settle(&mut island, t);
        let Some(focused) = island.page.highlight().focused else {
            continue;
        };
        let key = island.page.key_of(focused);
        for (seen, id) in reached.iter_mut().zip(1..) {
            if key == notifications::dismiss_key(id) {
                assert!(in_body(&island, notifications::dismiss_key(id)), "row {id}");
                *seen = true;
            }
        }
    }
    assert_eq!(reached, [true; 50]);
}

#[test]
fn the_offset_is_clamped_and_goes_back_to_the_top_on_a_new_page() {
    let rows = fifty();
    let (mut island, t) = open(&rows);
    wheel(&mut island, 100_000.0, t);
    let deep = island.page_offset();
    show(&mut island, &rows[..49], t);
    assert!(island.page_offset() > 0.0 && island.page_offset() < deep);
    show(&mut island, &rows[..1], t);
    assert_eq!(island.page_offset(), 0.0);

    // Another page that scrolls does not inherit it, nor does coming back.
    show(&mut island, &rows, t);
    wheel(&mut island, 100_000.0, t);
    island.open(PageId::LIVE, t);
    settle(&mut island, t);
    assert_eq!(island.page_offset(), 0.0);
    island.open(PageId::NOTIFICATIONS, t);
    settle(&mut island, t);
    assert_eq!(island.page_offset(), 0.0);
}

#[test]
fn a_long_notifications_sheet_scrolls_like_any_sheet() {
    let rows = fifty();
    let (mut island, t0) = level_island();
    island.set_reduced_motion(true);
    show(&mut island, &rows, t0);
    assert!(island.open_page_sheet(volume(), PageId::NOTIFICATIONS, t0, &mut fake_measure));
    let t = t0 + ms(500);
    step(&mut island, t);
    let body = island.sheets.body_size().unwrap_or_default().1;
    assert!(
        body > notifications::content_height(&island.theme, &rows),
        "all built"
    );
    assert!(island.sheets.scroll().can_scroll());
}
