//! The moving media capsule (CEL-D-035) asks for one frame every
//! [`AMBIENT_FRAME`] while something painted plays, and for none while the
//! player is paused, hidden, absent or under reduced motion.

use celestina_ui::{view as ui_view, WaveShape, AMBIENT_FRAME};

use super::*;
use crate::{
    bar::view::MEDIA_ZONE,
    pieces::SheetKind,
    sheet::{PageBody, SheetBody},
};

/// The media piece's island with one player shown, settled; the new time.
fn shown(playing: bool) -> (Island, Instant) {
    let (mut island, t0) = media_island();
    let t = give(&mut island, &[player(1, playing, "")], t0);
    (island, t)
}

/// Gives the island `players` (the first one shown) at `now` and runs the
/// frames until their entrance or exit has settled; the new time.
fn give(island: &mut Island, players: &[PlayerView], now: Instant) -> Instant {
    let active = players.first().map(|p| p.bus_name.as_str());
    island.set_media(&mut FakePixmaps::default(), true, players, active);
    step(island, now);
    run_frames(island, now, now + ms(1_000));
    now + ms(1_000)
}

fn media_capsule(island: &Island) -> Option<Rect> {
    island
        .bar
        .as_ref()
        .and_then(BarTree::placement)
        .and_then(|p| p.zone(MEDIA_ZONE))
}

/// A view with playing waves, which no page draws yet: what a tree that
/// holds a moving node looks like to the Island.
fn moving_view() -> View {
    ui_view::row(Key::named("test-moving"))
        .size(200.0, 40.0)
        .child(
            ui_view::waves(
                Key::named("test-waves"),
                true,
                WaveShape::Band { amplitude: 11.0 },
            )
            .size(200.0, 40.0),
        )
}

/// A paused player's island (its bar asks for nothing) with a sheet open on
/// the media capsule whose body moves, settled; the new time.
fn moving_sheet() -> (Island, Instant) {
    let (mut island, t0) = shown(false);
    let size = (200.0, 40.0);
    let body = PageBody::new(
        PageId::MEDIA,
        &island.theme,
        false,
        moving_view(),
        size,
        size,
        t0,
    );
    assert!(island.open_sheet_at(
        media_key(),
        SheetKind::Page(PageId::MEDIA),
        SheetBody::Page(Box::new(body)),
        t0,
    ));
    run_frames(&mut island, t0, t0 + ms(1_000));
    (island, t0 + ms(1_000))
}

#[test]
fn a_playing_capsule_on_the_bar_asks_for_a_frame_in_33_ms() {
    let (island, t) = shown(true);
    assert!(media_capsule(&island).is_some(), "premise: placed");
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
    assert_eq!(AMBIENT_FRAME, ms(33));
    // Nothing of it asks for the compositor's rate.
    assert!(!island.bar.as_ref().is_some_and(|b| b.is_animating(t)));
    assert!(!island.capsule.is_animating(t) && !island.page.is_animating(t));
    assert!(!island.state.wants_frame(t) && !island.sheets.wants_frame(t));
}

#[test]
fn a_paused_player_asks_for_no_frame() {
    let (mut island, t) = shown(false);
    assert!(media_capsule(&island).is_some(), "premise: placed");
    assert_eq!(island.ambient_wait(t), None);
    // Playing starts it; pausing ends it at once, the ramp included.
    let t = give(&mut island, &[player(1, true, "")], t);
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
    island.set_media(
        &mut FakePixmaps::default(),
        true,
        &[player(1, false, "")],
        Some("org.mpris.MediaPlayer2.p1"),
    );
    step(&mut island, t);
    assert_eq!(island.ambient_wait(t), None);
}

#[test]
fn a_capsule_jump_keeps_the_waves_ramp_running() {
    let (mut island, t) = shown(true);
    island.set_media(
        &mut FakePixmaps::default(),
        true,
        &[player(1, false, "")],
        Some("org.mpris.MediaPlayer2.p1"),
    );
    step(&mut island, t);
    let ramping = |island: &Island, at| island.bar.as_ref().is_some_and(|b| b.is_animating(at));
    let placed = |island: &Island| island.bar.as_ref().and_then(BarTree::placement);
    let mid = t + ms(100);
    assert!(ramping(&island, mid), "premise: the level ramps down");
    let before = placed(&island);
    // Other capsules move: the new placement jumps.
    island.size.0 = 1900.0;
    step(&mut island, mid);
    assert_ne!(placed(&island), before, "premise: it jumped");
    assert!(media_capsule(&island).is_some(), "premise: still placed");
    assert!(ramping(&island, mid), "the jump did not land the ramp");
}

#[test]
fn reduced_motion_asks_for_no_frame() {
    let (mut island, t) = shown(true);
    island.set_reduced_motion(true);
    step(&mut island, t);
    assert_eq!(island.ambient_wait(t), None);
    island.set_reduced_motion(false);
    step(&mut island, t);
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
}

#[test]
fn a_duty_off_or_a_player_gone_leaves_no_deadline() {
    for duty_on in [false, true] {
        let (mut island, t) = shown(true);
        island.set_media(&mut FakePixmaps::default(), duty_on, &[], None);
        step(&mut island, t);
        // While the capsule fades out, and once it has gone.
        for n in [0, 16, 200, 2_000] {
            assert_eq!(
                island.ambient_wait(t + ms(n)),
                None,
                "duty {duty_on} +{n} ms"
            );
        }
        run_frames(&mut island, t, t + ms(2_000));
        assert_eq!(island.ambient_wait(t + ms(2_000)), None);
    }
}

#[test]
fn a_capsule_the_bar_has_no_room_for_asks_for_no_frame() {
    let (mut island, t) = shown(true);
    island.size.0 = 600.0;
    step(&mut island, t);
    assert!(media_capsule(&island).is_none(), "premise: left out");
    for n in [0, 16, 200] {
        assert_eq!(island.ambient_wait(t + ms(n)), None, "+{n} ms");
    }
    run_frames(&mut island, t, t + ms(1_000));
    assert_eq!(island.ambient_wait(t + ms(1_000)), None);
    // Room again, and it moves again.
    let t = t + ms(1_000);
    island.size.0 = 1920.0;
    step(&mut island, t);
    run_frames(&mut island, t, t + ms(1_000));
    assert_eq!(island.ambient_wait(t + ms(1_000)), Some(AMBIENT_FRAME));
}

#[test]
fn a_player_leaving_with_its_sheet_open_leaves_no_deadline_once_faded() {
    let (mut island, t) = shown(true);
    let piece = centre(bar_rect(&island, media_key()));
    click_at(&mut island, piece, BTN_LEFT, t);
    run_frames(&mut island, t, t + ms(1_000));
    let t = t + ms(1_000);
    assert_eq!(island.sheets.page(), Some(PageId::MEDIA), "premise: open");
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
    island.set_media(&mut FakePixmaps::default(), true, &[], None);
    step(&mut island, t);
    run_frames(&mut island, t, t + ms(2_000));
    let t = t + ms(2_000);
    assert!(!island.sheets.any_on_screen(t), "premise: gone");
    assert_eq!(island.ambient_wait(t), None);
}

#[test]
fn an_open_sheets_body_asks_only_while_it_is_painted() {
    let (mut island, t) = moving_sheet();
    assert_eq!(
        island.sheets.page(),
        Some(PageId::MEDIA),
        "premise: the sheet is open"
    );
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
    island.close_sheet(t);
    // Past its close and not yet dropped: the body still plays, unpainted.
    let gone = t + ms(2_000);
    assert!(!island.sheets.is_shown(gone), "premise: closed");
    assert!(island.sheets.anchor_ids().is_some(), "premise: still held");
    assert_eq!(island.ambient_wait(gone), None);
    step(&mut island, gone);
    assert_eq!(island.ambient_wait(gone), None);
}

#[test]
fn reduced_motion_silences_a_sheet_that_was_already_open() {
    let (mut island, t) = moving_sheet();
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME), "premise");
    island.set_reduced_motion(true);
    step(&mut island, t);
    assert_eq!(island.ambient_wait(t), None);
}

#[test]
fn the_islands_page_asks_only_while_it_is_painted() {
    let (mut island, t0) = shown(false);
    island.open(PageId::MEDIA, t0);
    run_frames(&mut island, t0, t0 + ms(1_000));
    let t = t0 + ms(1_000);
    island.page.apply(moving_view(), t);
    lay_fake(&mut island, t);
    let t = t + ms(1_000);
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
    island.close(t);
    let gone = t + ms(2_000);
    assert_eq!(island.state.page_opacity(gone), 0.0, "premise: unpainted");
    assert!(
        island.page.ambient_wait(gone).is_some(),
        "premise: the closed page's tree still plays"
    );
    assert_eq!(island.ambient_wait(gone), None);
}

#[test]
fn a_cover_arriving_redraws_the_bar_once() {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    let art = "file:///a.png";
    let players = [player(1, true, art)];
    let bus = players[0].bus_name.clone();
    island.set_media(&mut px, true, &players, Some(&bus));
    step(&mut island, t0);
    let stale = |island: &Island| island.bar.as_ref().is_some_and(BarTree::is_stale);
    assert!(!stale(&island), "premise: the bar is built");
    assert!(island.set_media_cover(&mut px, &bus, art, Some(&cover([1; 4]))));
    assert!(stale(&island));
    step(&mut island, t0);
    // The loop repeats the cover and the players: nothing more to draw.
    assert!(!island.set_media(&mut px, true, &players, Some(&bus)));
    assert!(!island.set_media_cover(&mut px, &bus, art, Some(&cover([1; 4]))));
    assert!(!stale(&island));
}

#[test]
fn a_bar_left_with_no_capsule_beside_the_island_lays_out_again() {
    // The media piece alone, on outputs where an open page takes its room.
    for output in [1920.0, 900.0, 600.0, 400.0] {
        let (mut island, t0) = bar_island(output);
        let layout = BarLayout {
            start: Vec::new(),
            end: vec!["media".to_owned()],
            ..BarLayout::default()
        };
        island.set_bar(&layout);
        island.apply_views(t0);
        lay_fake(&mut island, t0);
        island.stale = false;
        let t = give(&mut island, &[player(1, false, "")], t0);
        assert!(island.command_at(&Verb::IslandOpen(PageId::MEDIA), t));
        step(&mut island, t);
        run_frames(&mut island, t, t + ms(1_000));
        let t = t + ms(1_000);
        assert!(island.command_at(&Verb::IslandClose, t));
        step(&mut island, t);
        run_frames(&mut island, t, t + ms(1_000));
        let t = give(&mut island, &[], t + ms(1_000));
        let t = give(&mut island, &[player(1, true, "")], t);
        assert_eq!(
            island.ambient_wait(t).is_some(),
            media_capsule(&island).is_some()
        );
    }
}
