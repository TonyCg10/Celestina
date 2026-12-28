//! Dragging a live activity from the Island to the bar and back (CEL-D-050),
//! and the capsules the bar has for those without a piece of their own.

use celestina_settings::island::IslandSettings;
use celestina_shell::live::{Action as LiveAction, Activity, Kind, Place};

use super::super::live::{
    sources::{self, Privacy},
    view as live_view, LiveInput,
};
use super::*;
use crate::bar::view::LIVE_ZONE;
use crate::pieces::{
    live as live_piece,
    tests_support::{live_activity, media_player, media_state},
};

const W: f32 = 1920.0;
/// Over the bar's band, on none of its capsules.
const BAR: (f32, f32) = (W / 4.0, 28.0);
const NOWHERE: (f32, f32) = (W / 4.0, 400.0);

fn settings(barred: &[Kind]) -> IslandSettings {
    let mut settings = IslandSettings::default();
    for kind in barred {
        settings.places.set(*kind, Place::Bar);
    }
    settings
}

fn frame(
    island: &mut Island,
    activities: &[Activity],
    settings: &IslandSettings,
    locked: bool,
    now: Instant,
) {
    let mut activities = activities.to_vec();
    sources::make_room(&mut activities, settings);
    let input = LiveInput {
        activities: &activities,
        files: &[],
        settings,
        privacy: &Privacy::default(),
        locked,
        due: None,
    };
    island.tick_live(&input, now);
    if island.stale {
        island.apply_views(now);
    }
    lay_fake(island, now);
}

/// An Island at rest that shows `activities`, their cards shut.
fn showing(activities: &[Activity], settings: &IslandSettings) -> (Island, Instant) {
    let (mut island, t0) = bar_island(W);
    island.clock = "17:45".to_owned();
    island.stale = true;
    frame(&mut island, activities, settings, false, t0);
    let t = t0 + Duration::from_secs(60);
    for _ in 0..2 {
        frame(&mut island, activities, settings, false, t);
    }
    (island, t)
}

fn segment(island: &Island, id: u64) -> (f32, f32) {
    let node = island.capsule.node_by_key(live_view::segment_key(id));
    let r = island.capsule.rect(node.expect("a segment"));
    (r.x + 3.0, r.y + r.h / 2.0)
}

fn card_open(island: &Island) -> bool {
    island.capsule.node_by_key(live_view::card_key()).is_some()
}

fn on_bar(island: &Island, id: u64) -> (f32, f32) {
    centre(bar_rect(island, live_piece::key(id)))
}

fn motion((x, y): (f32, f32)) -> InputEvent {
    InputEvent::PointerMotion { x, y }
}

/// Presses at `from`, moves to `to` and lets go.
fn drag(island: &mut Island, from: (f32, f32), to: (f32, f32), now: Instant) -> Vec<IslandAction> {
    let mut out = lift(island, from, to, now);
    out.extend(feed(island, release(to.0, to.1, BTN_LEFT), now));
    out
}

fn lift(island: &mut Island, from: (f32, f32), to: (f32, f32), now: Instant) -> Vec<IslandAction> {
    [motion(from), press(from.0, from.1, BTN_LEFT), motion(to)]
        .into_iter()
        .flat_map(|ev| feed(island, ev, now))
        .collect()
}

fn moved(id: u64, kind: Kind, action: LiveAction) -> Vec<IslandAction> {
    vec![IslandAction::Live { id, kind, action }]
}

#[test]
fn a_drag_to_the_bar_sets_the_place() {
    let job = live_activity(1, Kind::Progress);
    let (mut island, t) = showing(std::slice::from_ref(&job), &settings(&[]));
    let from = segment(&island, 1);
    assert!(lift(&mut island, from, BAR, t).is_empty());
    // It follows the pointer, in the blur region and not in the input one.
    frame(&mut island, &[job], &settings(&[]), false, t);
    let (lifted, _) = island.carry_shape(t).expect("carried");
    assert!(lifted.contains(BAR.0, BAR.1), "{lifted:?}");
    assert!(island
        .blur_bands(t)
        .iter()
        .any(|band| band.contains(BAR.0, BAR.1)));
    assert!(!island.shapes(t).iter().any(|(r, _)| *r == lifted));
    let segment = island.capsule.node_by_key(live_view::segment_key(1));
    let faded = t + Duration::from_secs(1);
    let left = segment.map(|id| island.capsule.effective_opacity(id, faded));
    assert_eq!(left, Some(0.0), "it is off its side");
    assert_eq!(
        feed(&mut island, release(BAR.0, BAR.1, BTN_LEFT), t),
        moved(1, Kind::Progress, LiveAction::ToBar)
    );
    assert!(island.carry_shape(t).is_none());
}

#[test]
fn a_drag_back_returns_it() {
    let kinds = [Kind::Command, Kind::Recording];
    let list = kinds.map(|kind| live_activity(kind as u64 + 1, kind));
    let (mut island, t) = bar_island(W);
    island.recording_face = Some(crate::recording::view::CapsuleFace {
        phase: crate::recording::Phase::Recording,
        ..Default::default()
    });
    island.invalidate_bar();
    frame(&mut island, &list, &settings(&kinds), false, t);
    let island_at = centre(island.rest_rect());
    let command = on_bar(&island, list[0].id);
    assert_eq!(
        drag(&mut island, command, island_at, t),
        moved(list[0].id, Kind::Command, LiveAction::ToIsland)
    );
    let button = |button| crate::recording::view::key(button);
    let time = centre(bar_rect(&island, button(crate::recording::Button::Time)));
    assert_eq!(
        drag(&mut island, time, island_at, t),
        moved(list[1].id, Kind::Recording, LiveAction::ToIsland)
    );
    // By a button of the capsule nothing is taken.
    let stop = centre(bar_rect(&island, button(crate::recording::Button::Stop)));
    lift(&mut island, stop, island_at, t);
    assert!(island.carry_shape(t).is_none());
}

#[test]
fn a_small_move_is_still_a_click() {
    let job = live_activity(1, Kind::Progress);
    let (mut island, t) = showing(std::slice::from_ref(&job), &settings(&[]));
    let from = segment(&island, 1);
    let near = (from.0 + 7.0, from.1);
    assert!(drag(&mut island, from, near, t).is_empty());
    frame(
        &mut island,
        std::slice::from_ref(&job),
        &settings(&[]),
        false,
        t,
    );
    assert!(card_open(&island), "its card opens");

    let (mut island, t) = showing(&[job], &settings(&[Kind::Progress]));
    let from = on_bar(&island, 1);
    let near = (from.0 + 7.0, from.1);
    assert!(drag(&mut island, from, near, t).is_empty());
    assert_eq!(island.sheets.page(), Some(PageId::LIVE));
}

#[test]
fn a_call_cannot_leave_the_island() {
    for kind in [Kind::Call, Kind::Attention, Kind::Windows] {
        let (mut island, t) = showing(&[live_activity(1, kind)], &settings(&[]));
        let from = segment(&island, 1);
        assert!(drag(&mut island, from, BAR, t).is_empty(), "{kind:?}");
        assert!(island.carry_shape(t).is_none());
    }
}

#[test]
fn a_lock_cancels_the_drag() {
    let list = [live_activity(1, Kind::Progress)];
    let (mut island, t) = showing(&list, &settings(&[]));
    let from = segment(&island, 1);
    lift(&mut island, from, BAR, t);
    frame(&mut island, &list, &settings(&[]), true, t);
    assert!(island.carry_shape(t).is_none());
    assert!(feed(&mut island, release(BAR.0, BAR.1, BTN_LEFT), t).is_empty());
    // Nor does a locked bar show its capsules.
    frame(&mut island, &list, &settings(&[Kind::Progress]), true, t);
    assert!(island.live.capsules().is_empty());
}

#[test]
fn let_go_anywhere_else_it_glides_back() {
    let list = [live_activity(1, Kind::Progress)];
    let (mut island, t) = showing(&list, &settings(&[]));
    let from = segment(&island, 1);
    for end in [
        release(NOWHERE.0, NOWHERE.1, BTN_LEFT),
        InputEvent::PointerLeave,
        InputEvent::FocusLost,
    ] {
        lift(&mut island, from, NOWHERE, t);
        assert!(feed(&mut island, end, t).is_empty());
        let start = island.carry_shape(t).expect("on its way").0;
        assert!(start.y > 300.0 && island.is_animating(t));
        let late = t + Duration::from_secs(1);
        let home = island.carry_shape(late).expect("not settled yet").0;
        assert!(home.y < 20.0, "{home:?}");
        frame(&mut island, &list, &settings(&[]), false, late);
        assert!(island.carry_shape(late).is_none());
    }
    island.set_reduced_motion(true);
    lift(&mut island, from, NOWHERE, t);
    feed(&mut island, InputEvent::PointerLeave, t);
    assert!(island.carry_shape(t).is_none(), "at once");
}

#[test]
fn an_open_card_is_taken_by_its_head_and_not_by_its_buttons() {
    let list = [live_activity(1, Kind::Progress)];
    let (mut island, t) = showing(&list, &settings(&[]));
    island.live_activate(live_view::segment_key(1), t);
    island.stale = true;
    frame(&mut island, &list, &settings(&[]), false, t);
    let at = |island: &Island, key: Key| {
        let node = island.capsule.node_by_key(key).expect("on the card");
        centre(island.capsule.rect(node))
    };
    let hide = at(&island, live_view::action_key(1, LiveAction::Hide));
    lift(&mut island, hide, BAR, t);
    assert!(island.carry_shape(t).is_none());
    feed(&mut island, InputEvent::PointerLeave, t);
    let title = at(&island, Key::named("live-card-title"));
    assert_eq!(
        drag(&mut island, title, BAR, t),
        moved(1, Kind::Progress, LiveAction::ToBar)
    );
    let late = t + Duration::from_secs(1);
    frame(&mut island, &list, &settings(&[]), false, late);
    frame(&mut island, &list, &settings(&[]), false, late);
    assert!(!card_open(&island), "the card shut");
}

#[test]
fn music_goes_back_when_the_bar_has_no_piece_for_it() {
    let mut song = live_activity(1, Kind::Music);
    song.no_bar = true;
    let (mut island, t) = showing(&[song], &settings(&[]));
    let from = segment(&island, 1);
    assert!(drag(&mut island, from, BAR, t).is_empty());
    assert!(island.carry_shape(t).is_some(), "on its way back");
}

#[test]
fn the_now_bar_comes_back_by_its_title_and_not_by_its_button() {
    let song = live_activity(1, Kind::Music);
    let (mut island, t) = bar_island(W);
    let mut layout = BarLayout::default();
    if !layout.holds("media") {
        layout.start.push("media".to_owned());
    }
    island.set_bar(&layout);
    island.media = media_state(vec![media_player(true, "Artist", "Title")]);
    island.invalidate_bar();
    frame(&mut island, &[song], &settings(&[Kind::Music]), false, t);
    let to = centre(island.rest_rect());
    let pause = centre(bar_rect(&island, Key::named("media-pause-button")));
    lift(&mut island, pause, to, t);
    assert!(island.carry_shape(t).is_none());
    feed(&mut island, InputEvent::PointerLeave, t);
    let title = centre(bar_rect(&island, crate::pieces::media::key()));
    assert_eq!(
        drag(&mut island, title, to, t),
        moved(1, Kind::Music, LiveAction::ToIsland)
    );
}

#[test]
fn the_bar_keeps_two_and_the_rest_stay() {
    let kinds = [Kind::Progress, Kind::Scan, Kind::Restart];
    let list = [
        live_activity(1, Kind::Progress),
        live_activity(2, Kind::Progress),
        live_activity(3, Kind::Restart),
        live_activity(4, Kind::Scan),
    ];
    let (island, _) = showing(&list, &settings(&kinds));
    let shown: Vec<u64> = island.live.capsules().iter().map(|a| a.id).collect();
    assert_eq!(shown, [4, 1], "by kind, then by age");
    let side = |id| island.capsule.node_by_key(live_view::segment_key(id));
    assert_eq!(
        [1, 2, 3, 4].map(|id| side(id).is_some()),
        [false, true, true, false]
    );
    for id in shown {
        assert!(bar_rect(&island, live_piece::key(id)).w > 0.0);
    }
}

#[test]
fn a_capsule_taken_off_the_bar_goes_whole_and_leaves_its_neighbour() {
    let kinds = [Kind::Progress, Kind::Command];
    let list = [
        live_activity(1, Kind::Progress),
        live_activity(2, Kind::Command),
    ];
    let (mut island, t) = showing(&list, &settings(&kinds));
    let zone = |island: &Island, id: u64| {
        let bar = island.bar.as_ref().expect("a bar");
        bar.zone_of(live_piece::key(id)).expect("a zone")
    };
    assert_eq!(
        [1, 2].map(|id| zone(&island, id)),
        [LIVE_ZONE, LIVE_ZONE + 1]
    );
    let from = on_bar(&island, 2);
    lift(&mut island, from, NOWHERE, t);
    let late = t + Duration::from_secs(1);
    let opacity = |island: &Island, id: u64| {
        let bar = island.bar.as_ref().expect("a bar");
        bar.capsule_opacity(zone(island, id), late)
    };
    frame(&mut island, &list, &settings(&kinds), false, t);
    assert_eq!([1, 2].map(|id| opacity(&island, id)), [1.0, 0.0]);
    // The one before it ends: it moves up a zone and is still the one lifted.
    frame(&mut island, &list[1..], &settings(&kinds), false, t);
    assert_eq!((zone(&island, 2), opacity(&island, 2)), (LIVE_ZONE, 0.0));
}
