//! The live activities on the resting Island (CEL-D-049): the clock stays in
//! the middle, the card grows the Island and its regions with it, what comes
//! is announced and folds, and every button has a name and a key.

use celestina_settings::island::{IslandSettings, Trace};
use celestina_shell::live::{
    Action as LiveAction, Activity, ActivityIcon, Kind, NoticeButton, NoticeVerb, Place,
};

use super::super::live::{
    drag::Dragged,
    files::Files,
    slot::{self, Slot},
    sources::{Camera, Microphone, Privacy, PrivacyAct, Screen},
    view as live_view, LiveInput,
};
use super::{notice_card::notice, *};
use crate::{
    notifications::island_notice::{FaceKind, IslandNotice, Level as NoticeLevel},
    recording::{Phase, Published, DISCARD_ARM},
};

const W: f32 = 1920.0;

fn activity(id: u64, kind: Kind) -> Activity {
    Activity {
        id,
        kind,
        title: format!("title {id}"),
        detail: "02:14".to_owned(),
        progress: None,
        started_ms: id,
        wide: false,
        paused: false,
        ringing: false,
        armed: false,
        ending: false,
        no_bar: false,
        no_room: false,
        no_window: false,
        no_phone: false,
        no_scan: false,
        quiet: false,
        buttons: Vec::new(),
        icon: Default::default(),
    }
}

fn recording_now() -> Published {
    Published {
        phase: Phase::Recording,
        elapsed: 3,
        present: true,
    }
}

fn copying(id: u64, percent: u8) -> Activity {
    Activity {
        progress: Some(percent),
        ..activity(id, Kind::Transfer)
    }
}

fn weathered() -> (Island, Instant) {
    let (mut island, t) = bar_island(W);
    island.clock = "17:45".to_owned();
    island.mirror_weather(Some(&some_weather()));
    island.set_today(1_798_329_600, 0);
    island.set_output_height(1080);
    island.stale = true;
    show(&mut island, &[], t);
    (island, t)
}

/// A frame at `now` with `activities` running under `settings`.
fn frame(
    island: &mut Island,
    activities: &[Activity],
    settings: &IslandSettings,
    locked: bool,
    now: Instant,
) -> Option<Duration> {
    let input = LiveInput {
        activities,
        files: &[],
        settings,
        privacy: &Privacy::default(),
        locked,
        due: None,
    };
    hand(island, &input, now)
}

fn dots(island: &mut Island, privacy: &Privacy, locked: bool, now: Instant) {
    let input = LiveInput {
        activities: &[],
        files: &[],
        settings: &IslandSettings::default(),
        privacy,
        locked,
        due: None,
    };
    hand(island, &input, now);
}

fn hand(island: &mut Island, input: &LiveInput<'_>, now: Instant) -> Option<Duration> {
    let wait = island.tick_live(input, now);
    if island.stale {
        island.apply_views(now);
    }
    lay_fake(island, now);
    wait
}

fn show(island: &mut Island, activities: &[Activity], now: Instant) -> Option<Duration> {
    frame(island, activities, &IslandSettings::default(), false, now)
}

fn rect_of(island: &Island, key: Key) -> Option<Rect> {
    Some(island.capsule.rect(island.capsule.node_by_key(key)?))
}

fn clock_centre(island: &Island) -> f32 {
    let clock = rect_of(island, view::capsule_key()).unwrap_or_else(|| panic!("no clock"));
    clock.x + clock.w / 2.0
}

fn hover(island: &mut Island, at: (f32, f32), now: Instant) {
    feed(island, InputEvent::PointerMotion { x: at.0, y: at.1 }, now);
}

fn segment_at(island: &Island, id: u64) -> (f32, f32) {
    // Its start: a segment's buttons are at its end.
    let r = rect_of(island, live_view::segment_key(id)).unwrap_or_else(|| panic!("no segment"));
    (r.x + 3.0, r.y + r.h / 2.0)
}

#[test]
fn rest_height_grows_with_a_card() {
    let (mut island, t) = weathered();
    let rest = island.rest_rect();
    assert_eq!(rest.h, state::CAPSULE_H);
    let list = [copying(1, 40)];
    show(&mut island, &list, t);
    let card = rect_of(&island, live_view::card_key()).unwrap_or_else(|| panic!("no card"));
    let grown = island.rest_rect();
    assert!(card.h > 0.0);
    assert_eq!(grown.h, (state::CAPSULE_H + card.h).ceil());
    assert_eq!((grown.x, grown.w), (card.x, card.w), "as wide as the card");
    assert!(grown.w >= 420.0);
    // It grows there instead of jumping.
    assert_eq!(island.state.rect(t, W).h, rest.h);
    assert!(island.state.wants_frame(t));
    let half = island.state.rect(t + ms(100), W).h;
    assert!(half > rest.h && half < grown.h);
    assert_eq!(island.state.rect(t + ms(300), W), grown);
}

#[test]
fn a_restart_announced_before_comes_without_its_card() {
    let (mut island, t) = weathered();
    let restart = Activity {
        quiet: true,
        ..activity(1, Kind::Restart)
    };
    show(&mut island, &[restart], t);
    assert!(rect_of(&island, live_view::segment_key(1)).is_some());
    assert!(rect_of(&island, live_view::card_key()).is_none());
}

#[test]
fn reduced_motion_grows_in_one_step() {
    let (mut island, t) = weathered();
    island.set_reduced_motion(true);
    show(&mut island, &[copying(1, 40)], t);
    assert_eq!(island.state.rect(t, W), island.rest_rect());
    assert!(island.rest_rect().h > state::CAPSULE_H);
    assert!(!island.state.wants_frame(t));
}

#[test]
fn a_card_taller_than_the_surface_grows_it_up_to_the_output() {
    let (mut island, t) = weathered();
    assert_eq!(island.surface_height(t), 560);
    let settings = IslandSettings {
        card_padding: 400,
        ..IslandSettings::default()
    };
    frame(&mut island, &[copying(1, 40)], &settings, false, t);
    let wanted = island.surface_height(t);
    assert!(wanted > 560, "{wanted}");
    assert_eq!(wanted as f32, island.rest_rect().h + 16.0);
    island.set_output_height(700);
    island.stale = true;
    frame(&mut island, &[copying(1, 40)], &settings, false, t);
    let after = t + ms(1_000);
    assert_eq!(island.surface_height(after), 700, "never past the output");
}

#[test]
fn exclusive_zone_unchanged() {
    let (mut island, t) = weathered();
    let zone = island.exclusive_zone();
    show(&mut island, &[copying(1, 40), activity(2, Kind::Music)], t);
    assert!(island.rest_rect().h > state::CAPSULE_H, "premise");
    assert_eq!(island.exclusive_zone(), zone);
}

#[test]
fn blur_and_input_follow_the_grown_shape() {
    let (mut island, t) = weathered();
    show(&mut island, &[copying(1, 40)], t);
    for at in [0, 80, 160, 300, 1_000] {
        let now = t + ms(at);
        let shape = (island.state.rect(now, W), island.theme.radius_lg);
        let shapes = island.shapes(now);
        assert!(shapes.contains(&shape), "{at} ms");
        // The blur stays a pixel inside the glass, down to its last row.
        let bands = island.blur_bands(now);
        assert_eq!(bands, silhouette::blur(&shapes), "{at} ms");
        let bottom = shape.0.y + shape.0.h;
        let reached = bands.iter().map(|b| b.y + b.h).fold(0.0, f32::max);
        assert!((bottom - 2.0..=bottom).contains(&reached), "{at} ms");
        let input = silhouette::input_region(&shapes, false, island.size);
        assert_regions_follow(&shapes, &input, W as i32, 200);
    }
}

#[test]
fn clock_date_weather_present_in_every_layout() {
    let (mut island, t) = weathered();
    let recording = activity(1, Kind::Recording);
    let music = activity(2, Kind::Music);
    let mut call = activity(3, Kind::Call);
    call.wide = true;
    call.ringing = true;
    let lists: [Vec<Activity>; 6] = [
        vec![],
        vec![recording.clone()],
        vec![recording.clone(), music.clone()],
        vec![recording.clone(), music.clone(), copying(4, 10)],
        vec![recording, music, copying(4, 10), call.clone()],
        vec![call],
    ];
    let centre = clock_centre(&island);
    let mut now = t;
    for (i, list) in lists.iter().enumerate() {
        // Announced, then folded.
        for wait in [0, 5_000] {
            now += ms(wait);
            show(&mut island, list, now);
            for name in ["clock", "capsule-date", "capsule-weather"] {
                let r = rect_of(&island, Key::named(name)).unwrap_or_else(|| panic!("no {name}"));
                assert!(r.w > 0.0, "{name} in list {i}");
            }
            assert!((clock_centre(&island) - centre).abs() < 0.51, "list {i}");
            let rest = island.rest_rect();
            let clock = rect_of(&island, view::capsule_key()).unwrap_or(rest);
            assert!(rest.x <= clock.x + 0.51 && clock.x + clock.w <= rest.x + rest.w + 0.51);
        }
    }
}

#[test]
fn a_very_long_name_is_cut_and_the_clock_stays_in_the_middle() {
    let (mut island, t) = weathered();
    let centre = clock_centre(&island);
    let mut music = activity(1, Kind::Music);
    music.title = "a very long song name ".repeat(40);
    show(&mut island, &[music.clone()], t);
    let card = rect_of(&island, live_view::card_key()).unwrap_or_else(|| panic!("no card"));
    assert_eq!(card.w, 420.0, "the card does not widen for it");
    let title = rect_of(&island, Key::named("live-card-title")).unwrap_or(card);
    let hide = rect_of(&island, live_view::action_key(1, LiveAction::Hide)).unwrap_or(card);
    assert!(title.x + title.w <= hide.x, "and its buttons stay");
    show(&mut island, &[music], t + ms(5_000));
    let segment = rect_of(&island, live_view::segment_key(1)).unwrap_or(card);
    assert_eq!(segment.w, 180.0);
    assert!((clock_centre(&island) - centre).abs() < 0.51);
}

#[test]
fn announce_collapses_after_time() {
    let (mut island, t) = weathered();
    let list = [copying(1, 40)];
    let wait = show(&mut island, &list, t);
    assert_eq!(wait, Some(ms(4_000)), "one wake, when it folds");
    show(&mut island, &list, t + ms(3_999));
    assert!(island.capsule.node_by_key(live_view::card_key()).is_some());
    let folded = t + ms(4_000);
    assert_eq!(show(&mut island, &list, folded), None);
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    assert!(rect_of(&island, live_view::segment_key(1)).is_some_and(|r| r.w > 0.0));
    // The same activity moving on is not news.
    show(&mut island, &[copying(1, 41)], folded + ms(16));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    // Gone, the Island is the capsule again.
    show(&mut island, &[], folded + ms(32));
    let end = folded + ms(1_000);
    assert_eq!(island.state.rect(end, W), island.rest_rect());
    assert_eq!(
        Some(island.rest_rect().w),
        rect_of(&island, view::capsule_key()).map(|r| (r.w / 2.0).ceil() * 2.0)
    );
}

#[test]
fn a_ringing_call_never_folds_by_itself() {
    let (mut island, t) = weathered();
    let mut call = activity(1, Kind::Call);
    call.wide = true;
    call.ringing = true;
    show(&mut island, &[call.clone()], t);
    show(&mut island, &[call.clone()], t + ms(60_000));
    assert!(island.rest_rect().h > state::CAPSULE_H);
    call.ringing = false;
    show(&mut island, &[call], t + ms(60_016));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
}

#[test]
fn a_page_lets_go_of_the_card_the_pointer_held() {
    let (mut island, t0) = weathered();
    let list = [copying(1, 40)];
    show(&mut island, &list, t0);
    let t = t0 + ms(5_000);
    show(&mut island, &list, t);
    let open_card = |island: &mut Island, now| {
        let key = live_view::segment_key(1);
        assert_eq!(island.on_event(UiEvent::Activate(key), now), None);
        show(island, &list, now);
        assert!(island.rest_rect().h > state::CAPSULE_H, "premise");
    };
    open_card(&mut island, t);
    island.open(PageId::LIVE, t);
    show(&mut island, &list, t);
    assert_eq!(island.rest_rect().h, state::CAPSULE_H, "as it opens");
    assert_eq!(island.live_wait(t), None, "nothing left to wait for");

    // And on the way back, whatever was opened meanwhile.
    open_card(&mut island, t + ms(500));
    island.close(t + ms(600));
    show(&mut island, &list, t + ms(600));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);

    // A notice that borrows the Island is no page: the card waits.
    let t = t + ms(2_000);
    open_card(&mut island, t);
    island.lend_capsule_at(true, t);
    island.lend_capsule_at(false, t);
    show(&mut island, &list, t);
    assert!(island.rest_rect().h > state::CAPSULE_H);
}

#[test]
fn a_call_that_rings_takes_the_card_the_pointer_or_a_dot_held() {
    let mut call = activity(9, Kind::Call);
    call.wide = true;
    call.ringing = true;
    let answer = live_view::action_key(9, LiveAction::Answer);
    let privacy = Privacy {
        mic: Some(Microphone {
            who: "Zen".to_owned(),
            muted: false,
        }),
        camera: Vec::new(),
        screen: None,
    };
    for held in [live_view::segment_key(1), live_view::mic_key()] {
        let (mut island, t0) = weathered();
        let settings = IslandSettings::default();
        let with = |island: &mut Island, activities: &[Activity], now| {
            let input = LiveInput {
                activities,
                files: &[],
                settings: &settings,
                privacy: &privacy,
                locked: false,
                due: None,
            };
            hand(island, &input, now);
        };
        with(&mut island, &[copying(1, 40)], t0);
        let t = t0 + ms(5_000);
        with(&mut island, &[copying(1, 40)], t);
        assert_eq!(island.on_event(UiEvent::Activate(held), t), None);
        with(&mut island, &[copying(1, 40), call.clone()], t);
        assert!(rect_of(&island, answer).is_some_and(|r| r.w > 0.0));
        let mute = island.capsule.node_by_key(live_view::mute_key());
        let left = mute
            .and_then(|id| island.capsule.blur_of(id, t))
            .is_none_or(|(_, leaving)| leaving);
        assert!(left, "one card, the call's");
    }
}

#[test]
fn the_pointer_opens_and_closes_the_card_with_its_delays() {
    let (mut island, t0) = weathered();
    let list = [copying(1, 40)];
    show(&mut island, &list, t0);
    let t = t0 + ms(5_000);
    show(&mut island, &list, t);
    let at = segment_at(&island, 1);
    let before = island.rest_rect();
    hover(&mut island, at, t);
    assert_eq!(island.live_wait(t), Some(ms(120)));
    show(&mut island, &list, t + ms(119));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    let opened = t + ms(120);
    show(&mut island, &list, opened);
    let open = island.rest_rect();
    assert!(open.h > state::CAPSULE_H);
    assert!(open.x <= before.x && open.x + open.w >= before.x + before.w);
    assert!(open.contains(at.0, at.1), "the pointer is still over it");
    // Its segment is gone; resting there keeps the card.
    hover(&mut island, at, opened + ms(16));
    assert_eq!(island.live_wait(opened + ms(16)), None);

    let left = opened + ms(500);
    feed(&mut island, InputEvent::PointerLeave, left);
    show(&mut island, &list, left + ms(399));
    assert!(island.rest_rect().h > state::CAPSULE_H);
    show(&mut island, &list, left + ms(400));
    assert_eq!(island.rest_rect(), before);
}

#[test]
fn a_segments_button_is_pressed_without_opening_the_card() {
    let (mut island, t0) = weathered();
    // No pulse: the only wake left is the hover's.
    island.set_reduced_motion(true);
    let list = [activity(1, Kind::Recording)];
    show(&mut island, &list, t0);
    let t = t0 + ms(5_000);
    show(&mut island, &list, t);
    let stop = centre(
        rect_of(&island, live_view::action_key(1, LiveAction::Stop))
            .unwrap_or_else(|| panic!("no stop")),
    );
    hover(&mut island, stop, t);
    assert_eq!(island.live_wait(t), None, "nothing opens under the button");
    assert_eq!(
        click_at(&mut island, stop, BTN_LEFT, t),
        [IslandAction::Live {
            id: 1,
            kind: Kind::Recording,
            action: LiveAction::Stop
        }]
    );
}

#[test]
fn a_click_on_a_segment_opens_its_card_and_on_the_clock_the_live_page() {
    let (mut island, t0) = weathered();
    let list = [copying(1, 40)];
    show(&mut island, &list, t0);
    let t = t0 + ms(5_000);
    show(&mut island, &list, t);
    let at = segment_at(&island, 1);
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    show(&mut island, &list, t);
    assert!(island.rest_rect().h > state::CAPSULE_H);
    assert!(!island.state.is_open());
    let at = (W / 2.0, 28.0);
    click_at(&mut island, at, BTN_LEFT, t + ms(16));
    assert_eq!(island.page(), Some(PageId::LIVE));
}

#[test]
fn every_action_has_a_name_and_a_key() {
    let (mut island, t0) = weathered();
    island.recording.set(recording_now(), t0);
    let mut now = t0;
    let mut next_id = 1;
    for kind in Kind::ALL {
        for state in [false, true] {
            let a = Activity {
                paused: state,
                ringing: state && kind == Kind::Call,
                // Short ones fit the card's head, long ones go under it.
                buttons: [
                    "Pausar",
                    if state {
                        "Cancelar la copia entera"
                    } else {
                        "Parar"
                    },
                ]
                .map(|label| NoticeButton {
                    label: label.to_owned(),
                    verb: None,
                })
                .into(),
                ..activity(next_id, kind)
            };
            next_id += 1;
            now += ms(1_000);
            show(&mut island, std::slice::from_ref(&a), now);
            // Without a card its buttons are only on the "En vivo" page.
            for action in a.actions(Place::Island) {
                if !a.has_card() {
                    continue;
                }
                assert!(!live_view::action_name(&a, action).is_empty());
                let key = live_view::action_key(a.id, action);
                assert_eq!(live_view::action_of(a.id, key), Some(action));
                let at = rect_of(&island, key).unwrap_or_else(|| panic!("{kind:?} {action:?}"));
                assert!(at.w > 0.0);
                // The keyboard's way in asks for the same as the pointer's.
                let asked = IslandAction::Live {
                    id: a.id,
                    kind,
                    action,
                };
                if action == LiveAction::Discard {
                    // The first press only arms (CEL-D-049).
                    assert_eq!(island.on_event(UiEvent::Activate(key), now), None);
                }
                assert_eq!(
                    island.on_event(UiEvent::Activate(key), now),
                    Some(asked),
                    "{kind:?} {action:?}"
                );
            }
            // An action the activity does not have now does nothing.
            let foreign = live_view::action_key(a.id, LiveAction::ToIsland);
            assert_eq!(island.live_activate(foreign, now), None);
        }
    }
}

#[test]
fn every_button_takes_the_focus_and_says_what_it_is() {
    fn walk(v: &View, out: &mut Vec<View>) {
        out.push(v.clone());
        v.children.iter().for_each(|c| walk(c, out));
    }
    let (mut island, t) = weathered();
    let mut call = activity(4, Kind::Call);
    call.ringing = true;
    call.wide = true;
    let list = [
        activity(1, Kind::Recording),
        activity(2, Kind::Music),
        copying(3, 5),
        activity(5, Kind::Eject),
        call,
    ];
    show(&mut island, &list, t);
    let mut nodes = Vec::new();
    walk(&island.capsule_view(), &mut nodes);
    let own: Vec<&View> = nodes
        .iter()
        .filter(|n| n.interactive && n.key != view::capsule_key())
        .collect();
    assert_eq!(
        own.len(),
        2 + 2 + 1 + 3,
        "sides, their buttons, +N, the call"
    );
    for node in own {
        assert!(node.focusable, "{:?}", node.key);
        let named = node.label.is_some() || !texts_of(node).is_empty();
        assert!(named, "{:?}", node.key);
    }
}

#[test]
fn a_third_one_is_counted_and_the_trace_follows_the_setting() {
    let (mut island, t0) = weathered();
    let list = [
        activity(1, Kind::Recording),
        activity(2, Kind::Eject),
        copying(3, 62),
        activity(4, Kind::Music),
    ];
    show(&mut island, &list, t0);
    let mut now = t0 + ms(5_000);
    show(&mut island, &list, now);
    assert!(texts_of(&island.capsule_view()).contains(&"+2".to_owned()));
    assert!(rect_of(&island, live_view::more_key()).is_some_and(|r| r.w > 0.0));

    // Nothing on a side, only its progress on the clock.
    let mut wide = copying(9, 62);
    wide.wide = true;
    for (trace, ring, dot) in [
        (Trace::Ring, true, false),
        (Trace::Dot, false, true),
        (Trace::Off, false, false),
    ] {
        let (mut island, t0) = weathered();
        let settings = IslandSettings {
            trace,
            ..IslandSettings::default()
        };
        frame(&mut island, &[wide.clone()], &settings, false, t0);
        now = t0 + ms(5_000);
        frame(&mut island, &[wide.clone()], &settings, false, now);
        let has = |name: &str| island.capsule.node_by_key(Key::named(name)).is_some();
        assert_eq!((has("live-trace-ring"), has("live-trace-dot")), (ring, dot));
    }
}

#[test]
fn a_locked_session_shows_no_activity() {
    let (mut island, t) = weathered();
    let mut call = activity(1, Kind::Call);
    call.title = "Ana".to_owned();
    call.ringing = true;
    let list = [call, activity(2, Kind::Music)];
    let settings = IslandSettings::default();
    show(&mut island, &list, t);
    assert!(texts_of(&island.capsule_view()).contains(&"Ana".to_owned()));
    frame(&mut island, &list, &settings, true, t + ms(16));
    let texts = texts_of(&island.capsule_view());
    assert!(
        !texts.iter().any(|s| s == "Ana" || s == "title 2"),
        "{texts:?}"
    );
    assert!(texts.contains(&"17:45".to_owned()));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    frame(&mut island, &list, &settings, false, t + ms(32));
    assert!(texts_of(&island.capsule_view()).contains(&"Ana".to_owned()));
}

#[test]
fn a_hidden_activity_leaves_the_island_and_two_islands_open_apart() {
    let (mut one, t0) = weathered();
    let (mut two, _) = weathered();
    let list = [activity(1, Kind::Music)];
    let t = t0 + ms(5_000);
    for island in [&mut one, &mut two] {
        show(island, &list, t0);
        show(island, &list, t);
    }
    let at = segment_at(&one, 1);
    hover(&mut one, at, t);
    show(&mut one, &list, t + ms(200));
    show(&mut two, &list, t + ms(200));
    assert!(one.rest_rect().h > state::CAPSULE_H);
    assert_eq!(two.rest_rect().h, state::CAPSULE_H, "the other output's");

    let mut settings = IslandSettings::default();
    settings.places.set(Kind::Music, Place::Hidden);
    frame(&mut one, &list, &settings, false, t + ms(216));
    assert!(!texts_of(&one.capsule_view()).contains(&"title 1".to_owned()));
    assert_eq!(one.rest_rect().h, state::CAPSULE_H);
    // Back, it does not open under a pointer that is no longer known there.
    show(&mut one, &list, t + ms(232));
    assert_eq!(one.rest_rect().h, state::CAPSULE_H);
}

#[test]
fn notice_over_a_live_card_takes_its_place_and_gives_it_back() {
    let (mut island, t) = weathered();
    let list = [copying(1, 40)];
    show(&mut island, &list, t);
    let t = t + ms(1_000);
    show(&mut island, &list, t);
    let open = island.rest_rect();
    assert!(open.h > state::CAPSULE_H, "premise: the card is announced");

    let mut notices = IslandNotice::new(&Theme::dark(), false);
    notices.set_rest(island.shown_for_notices(t), t);
    assert_eq!(notices.look(t).island.0, open, "it starts as the Island is");
    let toast = notice(7, &[]);
    notices.set_toasts(std::slice::from_ref(&toast), t);
    island.lend_capsule_at(true, t);
    let up = t + ms(1_000);
    let look = notices.look(up);
    assert_eq!(look.island.0.h, state::CAPSULE_H + 88.0);
    assert_eq!(look.faces.len(), 1, "the card is not under the notice");
    assert_eq!(look.faces[0].kind, FaceKind::Notice(7));

    // However long the notice stays, the card waits: no wake for it.
    let late = t + ms(20_000);
    assert_eq!(show(&mut island, &list, late), None);
    assert_eq!(island.rest_rect(), open);
    notices.set_rest(island.rest_for_notices(), late);
    notices.set_toasts(&[], late);
    let back = late + ms(1_000);
    assert!(notices.at_rest(back));
    let look = notices.look(back);
    assert_eq!((look.island.0, look.faces[0].kind), (open, FaceKind::Rest));

    // Given back, it folds after the three seconds it had left.
    island.lend_capsule_at(false, back);
    assert_eq!(show(&mut island, &list, back), Some(ms(3_000)));
    show(&mut island, &list, back + ms(2_999));
    assert_eq!(island.rest_rect(), open);
    show(&mut island, &list, back + ms(3_000));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
}

#[test]
fn what_comes_under_a_notice_is_announced_whole_after_it() {
    let (mut island, t) = weathered();
    island.lend_capsule_at(true, t);
    show(&mut island, &[copying(1, 40)], t + ms(3_000));
    let back = t + ms(9_000);
    island.lend_capsule_at(false, back);
    let wait = show(&mut island, &[copying(1, 40)], back);
    assert_eq!(wait, Some(ms(4_000)));
}

#[test]
fn lend_and_release_still_hold() {
    let (mut island, t0) = weathered();
    island.set_reduced_motion(true);
    let list = [activity(1, Kind::Recording), copying(2, 40)];
    show(&mut island, &list, t0);
    let t = t0 + ms(5_000);
    show(&mut island, &list, t);
    let rest = island.rest_rect();
    let stop = live_view::action_key(1, LiveAction::Stop);
    let stop_at = centre(rect_of(&island, stop).unwrap_or_else(|| panic!("no stop")));

    // Lent at rest, the line answers: its buttons act and light up.
    island.lend_capsule_at(true, t);
    assert!(island.capsule_lent() && !island.paints_capsule(t));
    assert!(island.own_caster(t).is_none());
    assert_eq!(island.lent_input(t), Some(rest));
    island.take_rebuilt();
    hover(&mut island, stop_at, t);
    assert!(island.capsule.highlight().hovered.is_some());
    show(&mut island, &list, t);
    assert!(island.take_rebuilt(), "the notices surface draws the hover");
    assert!(!island.take_rebuilt(), "once");
    let asked = click_at(&mut island, stop_at, BTN_LEFT, t);
    assert_eq!(
        asked,
        [IslandAction::Live {
            id: 1,
            kind: Kind::Recording,
            action: LiveAction::Stop
        }]
    );
    // Off the line the panel lets go.
    hover(&mut island, (stop_at.0, rest.y + rest.h + 30.0), t);
    assert!(island.capsule.highlight().hovered.is_none());

    // Released, it is the panel's again, as it was.
    island.lend_capsule_at(false, t);
    assert!(island.paints_capsule(t));
    assert_eq!((island.lent_input(t), island.rest_rect()), (None, rest));

    // A segment has no card to open under a notice: it opens the page, and
    // the page takes the Island back.
    island.lend_capsule_at(true, t);
    let at = segment_at(&island, 1);
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    assert_eq!(island.page(), Some(PageId::LIVE));
    assert!(!island.capsule_lent());
}

#[test]
fn a_locked_session_gives_the_notices_no_activity() {
    let (mut island, t) = weathered();
    let list = [copying(1, 40)];
    let settings = IslandSettings::default();
    show(&mut island, &list, t);
    island.lend_capsule_at(true, t);
    let locked = t + ms(1_000);
    frame(&mut island, &list, &settings, true, locked);
    let tree = island.capsule_tree();
    assert!(tree.node_by_key(live_view::segment_key(1)).is_none());
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    let level = NoticeLevel {
        kind: celestina_shell::osd::Kind::Volume,
        percent: 40,
        muted: false,
    };
    let settled = locked + ms(1_000);
    let mut notices = IslandNotice::new(&Theme::dark(), false);
    notices.set_rest(island.rest_for_notices(), settled);
    notices.set_level(Some(level), settled);
    let shown = notices.look(settled + ms(1_000)).island.0;
    assert_eq!(shown.h, state::CAPSULE_H + 40.0);
}

#[test]
fn discard_keeps_its_double_press() {
    let (mut island, t0) = weathered();
    island.recording.set(recording_now(), t0);
    let list = [activity(1, Kind::Recording)];
    show(&mut island, &list, t0 + ms(16));
    let key = live_view::action_key(1, LiveAction::Discard);
    let name =
        |island: &Island, text: &'static str| island.capsule.label_of(key) == Some(&text.into());
    let asked = || IslandAction::Live {
        id: 1,
        kind: Kind::Recording,
        action: LiveAction::Discard,
    };
    assert_eq!(island.live_activate(key, t0 + ms(32)), Some(None));
    show(&mut island, &list, t0 + ms(48));
    assert!(name(&island, crate::copy::RECORDING_DISCARD_ARMED));
    assert_eq!(island.live_activate(key, t0 + ms(64)), Some(Some(asked())));

    // Too late a second press arms again.
    let later = t0 + ms(80);
    assert_eq!(island.live_activate(key, later), Some(None));
    let expired = later + DISCARD_ARM;
    island.recording.tick(expired);
    show(&mut island, &list, expired);
    assert!(name(&island, crate::copy::RECORDING_DISCARD));
    assert_eq!(island.live_activate(key, expired), Some(None));
}

#[test]
fn opens_on_live_when_something_runs() {
    let (mut island, t0) = weathered();
    let toggle = |island: &mut Island, at| {
        assert!(island.command_at(&Verb::IslandToggle, at));
        island.page()
    };
    click_at(&mut island, (W / 2.0, 28.0), BTN_LEFT, t0);
    assert_eq!(island.page(), Some(PageId::CLOCK), "as before");
    assert!(island.command_at(&Verb::IslandClose, t0));

    let t = t0 + ms(2_000);
    show(&mut island, &[activity(1, Kind::Music)], t);
    assert_eq!(toggle(&mut island, t), Some(PageId::LIVE));
    // With nothing left it does not come back to an empty page.
    assert!(island.command_at(&Verb::IslandClose, t));
    let later = t + ms(2_000);
    show(&mut island, &[], later);
    assert_eq!(toggle(&mut island, later), Some(PageId::ACTIVITY));
}

#[test]
fn hidden_can_come_back() {
    let (mut island, t0) = weathered();
    let settings = IslandSettings {
        places: {
            let mut places = IslandSettings::default().places;
            places.set(Kind::Music, Place::Hidden);
            places
        },
        ..IslandSettings::default()
    };
    let list = [activity(1, Kind::Music)];
    frame(&mut island, &list, &settings, false, t0);
    assert!(island.command_at(&Verb::IslandOpen(PageId::LIVE), t0));
    frame(&mut island, &list, &settings, false, t0 + ms(500));
    let back = live_view::action_key(1, LiveAction::ToIsland);
    assert!(
        island.page.node_by_key(back).is_some(),
        "listed while hidden"
    );
    assert_eq!(
        island.on_event(UiEvent::Activate(back), t0 + ms(500)),
        Some(IslandAction::Live {
            id: 1,
            kind: Kind::Music,
            action: LiveAction::ToIsland
        })
    );
}

#[test]
fn the_camera_dot_opens_a_row_for_each_application() {
    let (mut island, t) = weathered();
    let camera = |who: &str| Camera {
        who: who.to_owned(),
        since: "21:09".to_owned(),
    };
    let privacy = Privacy {
        camera: vec![camera("Chromium"), camera("Zen")],
        ..Privacy::default()
    };
    dots(&mut island, &privacy, false, t);
    assert!(rect_of(&island, live_view::camera_key()).is_some_and(|r| r.w > 0.0));
    assert_eq!(
        island.on_event(UiEvent::Activate(live_view::camera_key()), t),
        None
    );
    dots(&mut island, &privacy, false, t + ms(10));
    for place in 0..2 {
        let row = Key::indexed("live-privacy-camera", place);
        assert!(rect_of(&island, row).is_some_and(|r| r.h > 0.0));
    }
}

#[test]
fn the_privacy_dots_open_a_card_with_their_buttons() {
    let (mut island, t) = weathered();
    let centre = clock_centre(&island);
    let privacy = Privacy {
        mic: Some(Microphone {
            who: "Zen".to_owned(),
            muted: false,
        }),
        camera: Vec::new(),
        screen: Some(Screen { sessions: vec![7] }),
    };
    dots(&mut island, &privacy, false, t);
    assert!((clock_centre(&island) - centre).abs() < 0.51);
    assert_eq!(island.rest_rect().h, state::CAPSULE_H, "nothing announces");
    for key in [live_view::mic_key(), live_view::screen_key()] {
        assert!(rect_of(&island, key).is_some_and(|r| r.w > 0.0));
    }

    // A dot opens the card, and the pointer on the card keeps it.
    assert_eq!(
        island.on_event(UiEvent::Activate(live_view::mic_key()), t),
        None
    );
    dots(&mut island, &privacy, false, t + ms(10));
    let card = rect_of(&island, live_view::card_key()).unwrap_or_else(|| panic!("no card"));
    hover(
        &mut island,
        (card.x + 3.0, card.y + card.h - 3.0),
        t + ms(20),
    );
    dots(&mut island, &privacy, false, t + ms(2_000));
    assert!(rect_of(&island, live_view::card_key()).is_some());
    for (key, act) in [
        (live_view::mute_key(), PrivacyAct::MuteMic(true)),
        (live_view::stop_share_key(), PrivacyAct::StopShare),
    ] {
        assert!(rect_of(&island, key).is_some_and(|r| r.w > 0.0));
        assert_eq!(
            island.on_event(UiEvent::Activate(key), t + ms(2_000)),
            Some(IslandAction::Privacy(act))
        );
    }

    // Locked: neither dot nor card.
    dots(&mut island, &privacy, true, t + ms(2_100));
    let gone = |island: &Island, key: Key| {
        island
            .capsule
            .node_by_key(key)
            .and_then(|id| island.capsule.blur_of(id, t))
            .is_none_or(|(_, leaving)| leaving)
    };
    for key in [live_view::mic_key(), live_view::card_key()] {
        assert!(gone(&island, key));
    }
    // Gone with its source.
    dots(&mut island, &privacy, false, t + ms(2_200));
    assert!(!gone(&island, live_view::screen_key()));
    dots(&mut island, &Privacy::default(), false, t + ms(2_300));
    assert!(gone(&island, live_view::screen_key()));
}

fn kept_windows(id: u64, count: usize) -> Activity {
    let shown = count.min(3);
    Activity {
        detail: count.to_string(),
        icon: ActivityIcon::Apps(vec!["app".to_owned(); shown], count - shown),
        ..activity(id, Kind::Windows)
    }
}

#[test]
fn anchor_is_the_stack_rect() {
    let (mut island, t) = weathered();
    let clock = rect_of(&island, view::capsule_key());
    assert_eq!(island.kept_rect(), clock, "nothing kept yet: the clock");

    show(&mut island, &[kept_windows(7, 3)], t);
    let segment = rect_of(&island, live_view::segment_key(7)).expect("the segment");
    let stack = rect_of(&island, live_view::pile_key());
    assert!(stack.is_some_and(|r| r.w > 0.0 && r.x >= segment.x && r.w < segment.w));
    assert_eq!(island.kept_rect(), stack);

    // Without a side, it is one of the `+N`.
    let busy = [
        activity(1, Kind::Recording),
        activity(2, Kind::Music),
        kept_windows(7, 3),
    ];
    show(&mut island, &busy, t + Duration::from_secs(20));
    assert_eq!(island.kept_rect(), rect_of(&island, live_view::more_key()));
}

#[test]
fn the_stack_opens_the_windows_and_no_card() {
    let (mut island, t) = weathered();
    show(&mut island, &[kept_windows(7, 3)], t);
    let segment = live_view::segment_key(7);
    let r = rect_of(&island, segment).expect("the stack");
    let over = InputEvent::PointerMotion {
        x: r.x + r.w / 2.0,
        y: r.y + r.h / 2.0,
    };
    island.live_pointer(&over, t);
    let later = t + Duration::from_secs(5);
    show(&mut island, &[kept_windows(7, 3)], later);
    assert_eq!(rect_of(&island, live_view::card_key()), None);
    assert_eq!(
        island.live_activate(segment, later),
        Some(Some(IslandAction::KeptWindows))
    );
    // Its row on the page does the same.
    assert_eq!(
        island.live_activate(super::super::pages::live::open_key(7), later),
        Some(Some(IslandAction::KeptWindows))
    );
}

/// The node keyed `key` in the resting Island's view.
fn node_of(island: &Island, key: Key) -> Option<View> {
    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|child| find(child, key))
    }
    find(&island.capsule_view(), key).cloned()
}

#[test]
fn the_last_kept_is_in_front() {
    let (mut island, t) = weathered();
    show(&mut island, &[kept_windows(7, 5)], t);
    let x = |place| rect_of(&island, live_view::pile_icon_key(place)).map(|r| r.x);
    assert!(x(2) < x(1) && x(1) < x(0), "the newest is first");
    let pile = node_of(&island, live_view::pile_key()).expect("the pile");
    // Painted last, so over the others.
    let top = pile.children.last().map(|child| child.key);
    assert_eq!(top, Some(live_view::pile_icon_key(2)));
    assert_eq!(x(3), None, "the other two are only counted");
    assert!(node_of(&island, Key::named("live-text")).is_some());

    show(&mut island, &[kept_windows(7, 2)], t + ms(100));
    assert!(node_of(&island, Key::named("live-text")).is_none());
}

#[test]
fn a_window_without_icon_gets_the_glyph() {
    let (mut island, t) = weathered();
    let bare = Activity {
        icon: ActivityIcon::Apps(vec![String::new()], 0),
        ..kept_windows(7, 1)
    };
    show(&mut island, &[bare], t);
    let art = node_of(&island, Key::named("live-stack-art")).expect("an icon");
    let glyph = celestina_ui::view::icon(Key::named("live-stack-art"), "app-window", 18.0);
    let drawn = |node: &View| match &node.kind {
        celestina_ui::ViewKind::Icon { key, .. } => Some(key.clone()),
        _ => None,
    };
    assert_eq!(drawn(&art), drawn(&glyph));
}

#[test]
fn contract_actions_are_glyphs_that_keep_their_names() {
    let (mut island, t) = weathered();
    let button = |label: &str, verb| NoticeButton {
        label: label.to_owned(),
        verb,
    };
    let work = Activity {
        buttons: vec![
            button("Cancelar la copia", Some(NoticeVerb::Cancel)),
            button("Pausar la copia", Some(NoticeVerb::Pause)),
        ],
        ..activity(1, Kind::Progress)
    };
    show(&mut island, std::slice::from_ref(&work), t);
    let key = |index| live_view::action_key(1, LiveAction::Notice(index));
    for (index, glyph, name) in [
        (0, "x", "Cancelar la copia"),
        (1, "media-pause", "Pausar la copia"),
    ] {
        let node = node_of(&island, key(index)).expect("a button");
        assert_eq!(node.label.as_ref().map(|l| l.as_str()), Some(name));
        let glyph = celestina_ui::view::icon(Key::named("g"), glyph, 16.0);
        let drawn = |node: &View| match &node.kind {
            celestina_ui::ViewKind::Icon { key, .. } => Some(key.clone()),
            _ => None,
        };
        let inside: Vec<_> = node.children.iter().filter_map(drawn).collect();
        assert_eq!(inside, drawn(&glyph).into_iter().collect::<Vec<_>>());
    }
    // Cancel goes last, as the preview draws the pair.
    let x = |index| rect_of(&island, key(index)).map(|r| r.x);
    assert!(x(1) < x(0));
}

#[test]
fn a_live_job_that_is_due_wakes_the_island() {
    let (mut island, t) = weathered();
    let settings = IslandSettings::default();
    let input = LiveInput {
        activities: &[],
        files: &[],
        settings: &settings,
        privacy: &Privacy::default(),
        locked: false,
        due: Some(t + ms(3_000)),
    };
    assert_eq!(hand(&mut island, &input, t), Some(ms(3_000)));
    assert_eq!(hand(&mut island, &input, t + ms(2_900)), Some(ms(100)));
}

#[test]
fn a_live_job_without_a_percentage_draws_no_bar_and_keeps_its_buttons_inside() {
    let (mut island, t) = weathered();
    let long = "x".repeat(24);
    let work = Activity {
        buttons: vec![
            NoticeButton {
                label: long.clone(),
                verb: None,
            },
            NoticeButton {
                label: long,
                verb: None,
            },
        ],
        ..activity(1, Kind::Progress)
    };
    show(&mut island, std::slice::from_ref(&work), t);
    let bar = |island: &Island| rect_of(island, Key::named("live-card-progress"));
    assert_eq!(bar(&island), None);
    let card = rect_of(&island, live_view::card_key()).expect("a card");
    for index in [0, 1] {
        let key = live_view::action_key(1, LiveAction::Notice(index));
        let at = rect_of(&island, key).expect("a button");
        assert!(at.w > 0.0 && at.x >= card.x && at.x + at.w <= card.x + card.w);
        assert!(at.y + at.h <= card.y + card.h);
    }
    let known = Activity {
        progress: Some(40),
        ..work
    };
    show(&mut island, &[known], t + ms(100));
    assert!(bar(&island).is_some());
}

fn slot_rect(island: &Island) -> Option<Rect> {
    rect_of(island, slot::slot_key())
}

#[test]
fn the_told_area_is_the_grown_one() {
    let (mut island, t) = weathered();
    let settings = IslandSettings::default();
    let told = island.drop_area().expect("an area");
    show(&mut island, &[], t);
    assert_eq!(island.rest_rect().h, state::CAPSULE_H, "nothing shows yet");
    assert!(island.set_drop_slot(Slot::Open));
    show(&mut island, &[], t);
    let grown = island.rest_rect();
    assert_eq!((told.x, told.w), (grown.x, grown.w));
    assert_eq!((told.y, told.h), (0.0, grown.y + grown.h));
    assert_eq!(island.drop_area(), Some(told), "opening it moves nothing");
    let slot = slot_rect(&island).expect("the slot");
    assert!(slot.w >= settings.drop_slot_w as f32);
    assert_eq!(slot.h, settings.drop_slot_h as f32);
    assert_eq!(slot.x - grown.x, 6.0);
    assert_eq!(grown.y + grown.h - (slot.y + slot.h), 6.0);

    // A page has no slot, nor an area.
    island.open(PageId::ACTIVITY, t);
    assert_eq!(island.drop_area(), None);
    assert!(!island.set_drop_slot(Slot::Open));
}

#[test]
fn the_slot_lights_when_over_it() {
    let (mut island, t) = weathered();
    let zone = island.exclusive_zone();
    show(&mut island, &[copying(1, 40)], t);
    assert!(rect_of(&island, live_view::card_key()).is_some(), "premise");
    let ink = |island: &Island| {
        let text = node_of(island, Key::named("live-drop-text")).expect("the slot's text");
        match text.kind {
            celestina_ui::ViewKind::Text { style, .. } => style.role,
            other => panic!("{other:?}"),
        }
    };
    assert!(island.set_drop_slot(Slot::Open));
    show(&mut island, &[copying(1, 40)], t);
    assert!(node_of(&island, live_view::card_key()).is_none(), "closed");
    assert_eq!(ink(&island), celestina_paint::Role::TextLo);
    assert!(island.set_drop_slot(Slot::Lit));
    assert!(!island.set_drop_slot(Slot::Lit), "no frame for the same");
    show(&mut island, &[copying(1, 40)], t);
    assert_eq!(ink(&island), celestina_paint::Role::TextHi);
    assert_eq!(island.exclusive_zone(), zone);

    assert!(island.set_drop_slot(Slot::Closed));
    show(&mut island, &[copying(1, 40)], t + ms(1_000));
    assert_eq!(island.rest_rect().h, state::CAPSULE_H);
    assert!(island.state.wants_frame(t + ms(1_000)), "it shrinks back");
    assert!(node_of(&island, slot::slot_key()).is_none());
}

#[test]
fn the_slot_yields_to_a_ringing_call() {
    let (mut island, t) = weathered();
    let call = Activity {
        wide: true,
        ringing: true,
        ..activity(1, Kind::Call)
    };
    island.set_drop_slot(Slot::Open);
    show(&mut island, std::slice::from_ref(&call), t);
    assert!(node_of(&island, slot::slot_key()).is_none());
    assert!(node_of(&island, live_view::card_key()).is_some());
    assert_eq!(island.drop_area(), None);
}

#[test]
fn a_locked_island_shows_no_slot_and_has_no_drop_area() {
    let (mut island, t) = weathered();
    island.set_drop_slot(Slot::Open);
    frame(&mut island, &[], &IslandSettings::default(), true, t);
    assert_eq!(island.drop_area(), None);
    assert!(node_of(&island, slot::slot_key()).is_none());
}

#[test]
fn the_minimize_anchor_is_in_output_coordinates() {
    // The surface spans the output's top edge, so its margin over the Island
    // is inside the surface's own coordinates.
    assert_eq!(
        crate::bar::layout::anchoring(),
        celestina_wayland::Anchoring::TopWide
    );
    let (mut island, t) = weathered();
    let clock = island.kept_rect().expect("the clock");
    assert_eq!(clock.y, state::TOP_GAP);
    assert!((clock.x + clock.w / 2.0 - W / 2.0).abs() < 0.51);
    show(&mut island, &[kept_windows(7, 3)], t);
    let (pile, line) = (island.kept_rect().expect("the pile"), island.rest_rect());
    assert!(pile.x >= line.x && pile.x + pile.w <= line.x + line.w);
    assert!(pile.y >= state::TOP_GAP && pile.y + pile.h <= state::TOP_GAP + state::CAPSULE_H);
}

fn show_files(island: &mut Island, files: &Files, now: Instant) {
    let mut tray = activity(9, Kind::Files);
    tray.title = "2 archivos".to_owned();
    let input = LiveInput {
        activities: &[tray],
        files: files.list(),
        settings: &IslandSettings::default(),
        privacy: &Privacy::default(),
        locked: false,
        due: None,
    };
    hand(island, &input, now);
}

#[test]
fn the_files_card_shows_every_file_over_its_buttons() {
    let (mut island, t) = weathered();
    let mut files = Files::default();
    let long = "a very long name that does not fit its tile at all";
    let drop: String = (0..30)
        .map(|n| format!("file:///n/{n}%20{long}.png\n"))
        .collect();
    files.keep(drop.replace(' ', "%20").as_bytes(), 30);
    files.get_mut(1).expect("kept").gone = true;
    show_files(&mut island, &files, t);
    show_files(&mut island, &files, t + ms(1_000));
    assert!(island.files_open());
    let card = rect_of(&island, live_view::card_key()).expect("the card");
    let tiles: Vec<Rect> = files
        .list()
        .iter()
        .filter_map(|file| rect_of(&island, live_view::file_key(file.id)))
        .collect();
    assert_eq!(tiles.len(), 20, "the rest is a number");
    let empty = rect_of(&island, live_view::action_key(9, LiveAction::Empty)).expect("a button");
    for tile in &tiles {
        assert!(
            tile.x >= card.x && tile.x + tile.w <= card.x + card.w,
            "{tile:?}"
        );
        assert!(tile.y + tile.h <= empty.y);
    }
    assert!(empty.y + empty.h <= card.y + card.h);
    let gone = node_of(&island, live_view::file_key(1)).expect("the tile");
    let here = node_of(&island, live_view::file_key(2)).expect("the tile");
    assert!(gone.opacity < here.opacity);
}

#[test]
fn a_file_is_dragged_out_once_the_pointer_has_moved_far_enough() {
    let (mut island, t) = weathered();
    let mut files = Files::default();
    files.keep(b"file:///n/a\nfile:///n/b\n", 20);
    files.get_mut(2).expect("kept").gone = true;
    show_files(&mut island, &files, t);
    let centre = |island: &Island, key: Key| {
        let r = rect_of(island, key).expect("laid out");
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    let pull = |island: &mut Island, from: (f32, f32), by: f32| {
        let press = InputEvent::PointerPress {
            x: from.0,
            y: from.1,
            button: BTN_LEFT,
            serial: 77,
        };
        island.live_pointer(&press, t);
        let moved = InputEvent::PointerMotion {
            x: from.0 + by,
            y: from.1,
        };
        island.live_pointer(&moved, t);
        let first = island.take_dragged();
        island.live_pointer(&moved, t);
        assert_eq!(island.take_dragged(), None, "one drag for one press");
        island.live_pointer(&InputEvent::PointerLeave, t);
        first
    };
    let drag = |what| Some(IslandAction::Drag { what, serial: 77 });
    let file = centre(&island, live_view::file_key(1));
    assert_eq!(pull(&mut island, file, 7.0), None);
    assert_eq!(pull(&mut island, file, 8.0), drag(Dragged::File(1)));
    let gone = centre(&island, live_view::file_key(2));
    assert_eq!(pull(&mut island, gone, 8.0), None);
    let title = centre(&island, Key::named("live-card-title"));
    assert_eq!(pull(&mut island, title, 8.0), drag(Dragged::Files));
    let hide = centre(&island, live_view::action_key(9, LiveAction::Hide));
    assert_eq!(pull(&mut island, hide, 8.0), None, "a button is pressed");
    // A release forgets the press.
    let (x, y) = file;
    for ev in [
        InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 78,
        },
        InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 79,
        },
        InputEvent::PointerMotion { x: x + 50.0, y },
    ] {
        island.live_pointer(&ev, t);
    }
    assert_eq!(island.take_dragged(), None);
}

/// Three minimized windows open from the Island's stack, at rest by `t`.
fn kept_opened() -> (Island, Instant) {
    let (mut island, t) = weathered();
    show(&mut island, &[kept_windows(7, 3)], t);
    let windows: Vec<_> = (1..=3)
        .map(|id| celestina_shell::melibea::Window {
            id,
            app_id: None,
            title: Some("a title".to_owned()),
            icon_name: None,
        })
        .collect();
    let opened = island.open_kept_at(
        |place| crate::shelf::test_body(&windows, place, &IslandSettings::default(), t),
        t,
    );
    assert!(opened && island.kept_open());
    (island, t)
}

#[test]
fn the_minimized_windows_come_out_of_the_stack() {
    let (mut island, t) = kept_opened();
    lay_fake(&mut island, t);
    let stack = island.kept_rect().expect("the stack");
    let early = island.piece_shapes(t + ms(40));
    lay_fake(&mut island, t + ms(900));
    let rest = island.piece_shapes(t + ms(900));
    assert_eq!(rest.len(), 3, "their pictures, and no glass for the titles");
    let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let way = |(r, _): &(Rect, f32)| {
        let (a, b) = (middle(*r), middle(stack));
        (a.0 - b.0).hypot(a.1 - b.1)
    };
    let far = |shapes: &[(Rect, f32)]| shapes.iter().map(way).fold(0.0, f32::max);
    assert!(far(&early) < far(&rest) / 2.0, "{early:?} {rest:?}");
    // Centred on the output, each box as big as the settings say.
    let (left, right) = (
        rest.iter().map(|(r, _)| r.x),
        rest.iter().map(|(r, _)| r.x + r.w),
    );
    let (left, right) = (left.fold(W, f32::min), right.fold(0.0, f32::max));
    assert!((left + right - W).abs() < 0.1, "{left} {right}");
    assert!(rest.iter().all(|(r, _)| r.w == 220.0));
}

#[test]
fn a_thumbnail_says_where_it_is_on_the_output_and_its_menu_closes() {
    let (mut island, t) = kept_opened();
    let t = t + ms(900);
    lay_fake(&mut island, t);
    let shapes = island.piece_shapes(t);
    let middle = shapes
        .iter()
        .map(|(r, _)| *r)
        .find(|r| (r.x + r.w / 2.0 - W / 2.0).abs() < 1.0)
        .expect("the middle one");
    let at = (middle.x + 20.0, middle.y + 20.0);
    let mut press = |x: f32, y: f32| {
        let (button, serial) = (BTN_LEFT, 1);
        let down = InputEvent::PointerPress {
            x,
            y,
            button,
            serial,
        };
        let up = InputEvent::PointerRelease {
            x,
            y,
            button,
            serial,
        };
        let mut out = feed(&mut island, down, t);
        out.extend(feed(&mut island, up, t + ms(20)));
        (out, island.kept_open())
    };
    let (out, open) = press(at.0, at.1);
    let [IslandAction::Kept(crate::shelf::body::Act::Restore { window: 2, from })] = out[..] else {
        panic!("{out:?}");
    };
    assert_eq!((from.x, from.y), (middle.x, middle.y));
    assert!(!open, "the menu closes");
}

#[test]
fn a_press_beside_the_thumbnails_and_escape_close_them() {
    for press in [true, false] {
        let (mut island, t) = kept_opened();
        let t = t + ms(900);
        lay_fake(&mut island, t);
        let ev = if press {
            InputEvent::PointerPress {
                x: 30.0,
                y: 300.0,
                button: BTN_LEFT,
                serial: 1,
            }
        } else {
            InputEvent::Key {
                keysym: super::super::sheets::XKB_KEY_ESCAPE,
                code: 0,
                utf8: None,
                modifiers: Default::default(),
                pressed: true,
                serial: 0,
            }
        };
        assert!(feed(&mut island, ev, t).is_empty());
        assert!(!island.kept_open());
    }
}

#[test]
fn many_rows_of_minimized_windows_ask_for_their_height() {
    let (mut island, t) = weathered();
    let base = island.surface_height(t);
    let windows: Vec<_> = (1..=30)
        .map(|id| celestina_shell::melibea::Window {
            id,
            app_id: None,
            title: None,
            icon_name: None,
        })
        .collect();
    let settings = IslandSettings::default();
    island.open_kept_at(
        |place| crate::shelf::test_body(&windows, place, &settings, t),
        t,
    );
    let tall = island.surface_height(t);
    assert!(tall > base && tall <= 1080, "{tall}");
}
