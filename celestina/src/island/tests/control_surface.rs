//! The seam between the Island's trees and the suite's controls (SC2, task
//! 1): the page is built over a `ViewCx` of its own tree, and a control that
//! moves on it keeps the Island asking for frames until it lands.

use super::*;

/// The Island's page open with the test glyph (on or off) for its content,
/// grown and settled; the time it settled at.
fn glyph_island(on: bool, reduced: bool) -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (760.0, 560.0));
    island.set_reduced_motion(reduced);
    island.test_glyph = Some(on);
    island.open(PageId::POWER, t0);
    let t = frames(&mut island, t0, t0 + ms(1_500));
    assert!(!island.is_animating(t), "the open page has settled");
    (island, t)
}

/// One frame's views and layout at `t`, as `Island::frame` builds them.
fn frame(island: &mut Island, t: Instant) {
    island.refresh_views(t);
    lay_fake(island, t);
}

/// Frames every 16 ms from `from` to `to`; `to`.
fn frames(island: &mut Island, from: Instant, to: Instant) -> Instant {
    let mut t = from;
    while t < to {
        t = (t + ms(16)).min(to);
        frame(island, t);
    }
    to
}

/// The glyph turns on at `t`: the page is built again.
fn turn_on(island: &mut Island, t: Instant) {
    island.test_glyph = Some(true);
    island.stale = true;
    frame(island, t);
}

#[test]
fn the_island_asks_for_frames_while_a_glyph_is_moving() {
    let (mut island, t) = glyph_island(false, false);
    turn_on(&mut island, t);
    let t = t + ms(16);
    frame(&mut island, t);
    assert!(
        island.is_animating(t),
        "the glyph is on its way to on: the Island wants the next frame"
    );
}

#[test]
fn the_island_stops_asking_when_the_glyph_has_landed() {
    let (mut island, t) = glyph_island(false, false);
    turn_on(&mut island, t);
    let t = frames(&mut island, t, t + ms(1_500));
    assert!(
        !island.is_animating(t),
        "the glyph has landed: no frame is asked for"
    );
}

#[test]
fn under_reduced_motion_the_glyph_changes_at_once() {
    let (mut island, t) = glyph_island(false, true);
    turn_on(&mut island, t);
    assert!(
        !island.is_animating(t),
        "reduced motion: the glyph is on at once and nothing moves"
    );
}

#[test]
fn a_page_view_reads_a_view_cx_over_the_pages_highlight() {
    let (mut island, t) = glyph_island(false, true);
    let tab = tabs::tab_key(PageId::CLOCK);
    let (x, y) = centre(page_rect(&island, tab));
    feed(&mut island, InputEvent::PointerMotion { x, y }, t);
    assert!(
        island.with_page_cx(t, |cx| cx.controls.lit(tab).hovered),
        "the page's ViewCx sees the pointer over the tab"
    );
    let other = tabs::tab_key(PageId::NETWORK);
    assert!(
        !island.with_page_cx(t, |cx| cx.controls.lit(other).hovered),
        "and nothing else lit"
    );
}

#[test]
fn the_views_are_built_once_more_at_the_frame_a_glyph_lands_on() {
    let (mut island, t) = glyph_island(false, false);
    turn_on(&mut island, t);
    let mut t = t;
    let mut was_moving = false;
    // Frame by frame: the frame after the last moving one still builds.
    for _ in 0..200 {
        t += ms(16);
        let moving = island.controls_moving(t);
        frame(&mut island, t);
        if was_moving && !moving {
            assert!(
                !island.controls_settling,
                "the landing frame was built and the settling is over"
            );
            return;
        }
        if moving {
            assert!(island.controls_settling, "a moving frame owes one more");
        }
        was_moving = moving;
    }
    panic!("the glyph never landed");
}

#[test]
fn a_hover_that_moves_marks_the_views_stale_for_the_controls_that_mirror_it() {
    let (mut island, t) = glyph_island(false, true);
    let tab = tabs::tab_key(PageId::CLOCK);
    let (x, y) = centre(page_rect(&island, tab));
    island.stale = false;
    feed(&mut island, InputEvent::PointerMotion { x, y }, t);
    assert!(island.stale, "the pointer moved the highlight: build again");
}
