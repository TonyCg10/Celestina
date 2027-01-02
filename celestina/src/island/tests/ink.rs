//! The ink of bare text: one capture per opening of the page or of a menu,
//! for the place it will fill, and only the answer it awaits.

use super::*;
use crate::{
    capture::ink::{InkRegion, InkReply, InkRequest, LumaGrid},
    sheet::ink::INK_WAIT,
    tray::{MenuEntry, MenuTree},
};

/// The frame's part of the ink at `now`, after its layout.
fn draw(island: &mut Island, now: Instant) -> Option<InkRequest> {
    step(island, now);
    island.ask_ink(now);
    island.take_ink_request()
}

fn asked(island: &mut Island, now: Instant) -> InkRequest {
    match draw(island, now) {
        Some(request) => request,
        None => panic!("no capture was asked for"),
    }
}

fn reply(request: &InkRequest, luma: Option<u8>) -> InkReply {
    InkReply {
        opening: request.opening,
        grid: luma.map(|luma| LumaGrid::of(request.region, |_, _| luma)),
    }
}

/// Whether the page's text shows, and in the dark ink.
fn page_ink(island: &Island) -> Option<bool> {
    let at = island.state.open_rect(island.size.0);
    island.page_ink.over(at).map(|over| over.is_some())
}

fn open_page() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    assert_eq!(draw(&mut island, t0), None, "nothing is asked at rest");
    island.open(PageId::ACTIVITY, t0);
    (island, t0)
}

#[test]
fn the_page_asks_once_for_the_place_it_grows_into() {
    let (mut island, t0) = open_page();
    let request = asked(&mut island, t0);
    let open = island.state.open_rect(1920.0);
    assert_eq!(request.output, "DP-1");
    assert_eq!(
        Some(request.region),
        InkRegion::clipped(open, (1920.0, 560.0))
    );
    assert_eq!(page_ink(&island), None, "the text waits");
    assert!(island.is_animating(t0));
    for t in [16, 32, 48] {
        assert_eq!(draw(&mut island, t0 + ms(t)), None);
    }
    assert!(island.menu_ink(&reply(&request, Some(240)), 0.0));
    assert_eq!(page_ink(&island), Some(true));
    // Another page of the same opening reads the same grid.
    island.open(PageId::CLOCK, t0 + ms(600));
    for t in [600, 700, 1200] {
        assert_eq!(draw(&mut island, t0 + ms(t)), None);
    }
    assert_eq!(page_ink(&island), Some(true));
}

#[test]
fn a_new_opening_asks_again_and_a_late_reply_is_dropped() {
    let (mut island, t0) = open_page();
    let first = asked(&mut island, t0);
    island.close(t0 + ms(20));
    assert!(
        !island.menu_ink(&reply(&first, Some(240)), 0.0),
        "it closed"
    );
    assert_eq!(draw(&mut island, t0 + ms(30)), None);
    island.open(PageId::ACTIVITY, t0 + ms(40));
    let second = asked(&mut island, t0 + ms(40));
    assert_ne!(first.opening, second.opening);
    assert!(
        !island.menu_ink(&reply(&first, Some(240)), 0.0),
        "of another"
    );
    assert_eq!(page_ink(&island), None);
    assert!(island.menu_ink(&reply(&second, Some(10)), 0.0));
    assert_eq!(page_ink(&island), Some(false));
    // The grid lasts while the page shrinks and goes with it.
    island.close(t0 + ms(900));
    assert_eq!(draw(&mut island, t0 + ms(910)), None);
    assert_eq!(page_ink(&island), Some(false));
    assert_eq!(draw(&mut island, t0 + ms(3000)), None);
    assert!(island.page_ink.is_unasked());
}

#[test]
fn a_failure_or_no_answer_gives_white_text() {
    let (mut island, t0) = open_page();
    let request = asked(&mut island, t0);
    assert!(island.menu_ink(&reply(&request, None), 0.0));
    assert_eq!(page_ink(&island), Some(false));

    let (mut island, t0) = open_page();
    let request = asked(&mut island, t0);
    assert_eq!(draw(&mut island, t0 + INK_WAIT), None);
    assert_eq!(page_ink(&island), Some(false));
    assert!(
        !island.menu_ink(&reply(&request, Some(240)), 0.0),
        "too late"
    );
}

/// The first request of the menu opened on `island` just before `t`, and how
/// many it made while it grew.
fn grow_menu(island: &mut Island, t: Instant) -> (Option<InkRequest>, usize) {
    let requests: Vec<_> = [0, 16, 60, 400]
        .into_iter()
        .filter_map(|dt| draw(island, t + ms(dt)))
        .collect();
    (requests.first().cloned(), requests.len())
}

#[test]
fn a_menu_asks_once_per_opening_for_the_place_it_grows_into() {
    let (mut island, t0) = level_island();
    let mut openings = Vec::new();
    for i in 0..2 {
        let t = t0 + ms(i * 3000);
        assert!(open_on(&mut island, volume(), t));
        let (request, times) = grow_menu(&mut island, t);
        assert_eq!(times, 1);
        let Some(request) = request else {
            panic!("no capture was asked for");
        };
        let target = island.sheets.targets(t + ms(400)).last();
        let region = target.and_then(|at| InkRegion::clipped(at, (1920.0, 560.0)));
        assert_eq!(Some(request.region), region);
        // The wait is over: the text is white already.
        assert!(!island.menu_ink(&reply(&request, Some(240)), 0.0));
        openings.push(request.opening);
        island.close_everything(t + ms(500));
        assert_eq!(draw(&mut island, t + ms(510)), None);
        assert_eq!(draw(&mut island, t + ms(2000)), None);
    }
    assert_ne!(openings[0], openings[1]);
}

#[test]
fn a_menu_that_closes_or_gives_way_drops_its_reply() {
    let (mut island, t0) = level_island();
    assert!(open_on(&mut island, volume(), t0));
    let first = asked(&mut island, t0);
    // The other menu takes the window over.
    assert!(open_on(&mut island, brightness_key(), t0 + ms(20)));
    let second = asked(&mut island, t0 + ms(20));
    assert!(!island.menu_ink(&reply(&first, Some(240)), 0.0));
    island.close_everything(t0 + ms(40));
    assert!(!island.menu_ink(&reply(&second, Some(240)), 0.0));
}

#[test]
fn a_tray_menu_asks_once_for_its_subtitle_and_not_again_for_its_rows() {
    let (mut island, t0) = bar_island(1920.0);
    let item = island.tray_rows[0].id.clone();
    let icon = centre(bar_rect(&island, tray_page::row_key(0)));
    click_at(&mut island, icon, BTN_RIGHT, t0);
    let (asked, count) = grow_menu(&mut island, t0);
    assert!(
        asked.is_some() && count == 1,
        "the subtitle of the waiting menu"
    );
    let tree = MenuTree {
        id: 0,
        entries: vec![MenuEntry {
            id: 1,
            label: "Entry".to_owned(),
            enabled: true,
            ..MenuEntry::default()
        }],
    };
    let t = t0 + ms(500);
    assert!(island.tray_menu_arrived(&item, tree, None, t));
    assert_eq!(grow_menu(&mut island, t), (None, 0));
    assert!(island.sheets.is_open());
}
