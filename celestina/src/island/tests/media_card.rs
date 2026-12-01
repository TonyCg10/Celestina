//! The media menu as the Now Bar card (CEL-D-036): the window without a
//! subtitle row that hangs from the media capsule, its buttons, the frames it
//! asks for and the changes of state under it.

use celestina_ui::AMBIENT_FRAME;

use super::*;
use crate::{
    island::{
        pages::media as media_page,
        view::{sheet_more_key, PAGE_SHEET_W},
    },
    pieces::SheetKind,
    sheet::geometry,
};

const ART: &str = "file:///a.png";
const ENTER_KEY: u32 = 0xff0d;

fn card_key() -> Key {
    Key::named("media-card")
}

/// Gives the island `players` (the first one shown) at `now` and runs the
/// frames until what moves has settled; the new time.
fn give(
    island: &mut Island,
    px: &mut FakePixmaps,
    players: &[PlayerView],
    now: Instant,
) -> Instant {
    let active = players.first().map(|p| p.bus_name.as_str());
    island.set_media(px, true, players, active);
    step(island, now);
    run_frames(island, now, now + ms(1_000));
    now + ms(1_000)
}

/// The media window opened from the bell, a piece that stays on the bar when
/// the players leave, with `players`, settled.
fn open_on_the_bell(players: &[PlayerView]) -> (Island, FakePixmaps, Instant) {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    let t = give(&mut island, &mut px, players, t0);
    assert_eq!(
        island.sheet_request(
            Key::named("bell"),
            SheetKind::Page(PageId::MEDIA),
            t,
            &mut fake_measure
        ),
        None
    );
    run_frames(&mut island, t, t + ms(1_000));
    assert_eq!(island.sheets.page(), Some(PageId::MEDIA), "premise: open");
    (island, px, t + ms(1_000))
}

/// The media window opened from its capsule with `players`, settled.
fn open(players: &[PlayerView]) -> (Island, FakePixmaps, Instant) {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    let t = give(&mut island, &mut px, players, t0);
    let at = centre(bar_rect(&island, media_key()));
    click_at(&mut island, at, BTN_LEFT, t);
    run_frames(&mut island, t, t + ms(1_000));
    assert_eq!(island.sheets.page(), Some(PageId::MEDIA), "premise: open");
    (island, px, t + ms(1_000))
}

fn body_node(island: &Island, key: Key) -> Option<Rect> {
    island.sheets.body_node_rect(key)
}

fn body_tree(island: &mut Island) -> &mut Tree {
    match island.sheets.page_body_mut() {
        Some(body) => body.parts().0,
        None => panic!("no page body"),
    }
}

/// Whether the body draws the node `key` at `now`: one that left stays in
/// the tree, faded out, until a paint drops it.
fn body_draws(island: &mut Island, key: Key, now: Instant) -> bool {
    let tree = body_tree(island);
    tree.node_by_key(key)
        .is_some_and(|id| tree.effective_opacity(id, now) > 0.0)
}

/// What the open window alone asks for.
fn sheet_wait(island: &Island, now: Instant) -> Option<Duration> {
    let anchor = island.sheet_anchor(now).expect("the anchor");
    island.sheets.ambient_wait(&anchor, now)
}

/// The centre of the body's node `key` on the surface.
fn node_at(island: &Island, key: Key, now: Instant) -> (f32, f32) {
    let window = shown_rect(island, now);
    let r = body_node(island, key).expect("body node");
    (window.x + r.x + r.w / 2.0, window.y + r.y + r.h / 2.0)
}

#[test]
fn the_window_of_a_shown_player_is_the_card_from_its_top_edge() {
    let (island, _, t) = open(&[player(1, true, "")]);
    let window = shown_rect(&island, t);
    assert_eq!((window.w, window.h), (PAGE_SHEET_W, media_page::CARD_H));
    assert_eq!(media_page::SHEET_W, PAGE_SHEET_W);
    let card = body_node(&island, card_key()).expect("the card");
    assert_eq!((card.x, card.y, card.w, card.h), (0.0, 0.0, 420.0, 272.0));
    for key in [
        crate::sheet::subtitle::row_key(),
        Key::named("sheet-content"),
    ] {
        assert!(body_node(&island, key).is_none(), "{key:?}");
    }
}

#[test]
fn the_cards_window_follows_the_media_capsule() {
    let (mut island, _, t) = open(&[player(1, true, "")]);
    let at = |island: &Island, t| {
        let piece = island.sheet_anchor(t).expect("the anchor").pill;
        (piece.x, shown_rect(island, t).x)
    };
    let (piece, window) = at(&island, t);
    assert_eq!(window, piece - geometry::PIECE_LEAD);
    // The start capsule grows: the media capsule moves, and its window.
    let mut layout = BarLayout::default();
    layout.start.retain(|id| id != "workspaces");
    layout.end.push("media".to_owned());
    island.set_bar(&layout);
    step(&mut island, t);
    run_frames(&mut island, t, t + ms(1_000));
    let t = t + ms(1_000);
    let (moved, window) = at(&island, t);
    assert_ne!(moved, piece, "premise: the capsule moved");
    assert_eq!(window, moved - geometry::PIECE_LEAD);
}

#[test]
fn without_a_player_the_window_is_todays_menu() {
    let (mut island, mut px, t) = open_on_the_bell(&[player(1, true, "")]);
    island.set_media_unavailable(true);
    step(&mut island, t);
    run_frames(&mut island, t, t + ms(1_000));
    let t = t + ms(1_000);
    for key in [
        crate::sheet::subtitle::row_key(),
        Key::named("sheet-content"),
        Key::named("note"),
        sheet_more_key(),
    ] {
        assert!(body_node(&island, key).is_some(), "{key:?}");
    }
    assert!(
        !body_draws(&mut island, card_key(), t),
        "the card faded out"
    );
    assert!(shown_rect(&island, t).h < media_page::CARD_H);
    // Back again: the card.
    island.set_media_unavailable(false);
    let t = give(&mut island, &mut px, &[player(1, true, "")], t);
    assert!(body_draws(&mut island, card_key(), t));
    assert!(!body_draws(
        &mut island,
        crate::sheet::subtitle::row_key(),
        t
    ));
    assert_eq!(shown_rect(&island, t).h, media_page::CARD_H);
}

#[test]
fn the_cards_buttons_command_the_player_and_the_overflow_button_opens_the_menu() {
    let players = [player(1, true, ""), player(2, false, "")];
    let (mut island, _, t) = open(&players);
    for (key, want) in [
        (media_page::prev_key(), MediaCommand::Previous),
        (media_page::play_key(), MediaCommand::PlayPause),
        (media_page::next_key(), MediaCommand::Next),
        (
            media_page::player_key(&players[1].bus_name),
            MediaCommand::Pin(Some(players[1].bus_name.clone())),
        ),
    ] {
        let at = node_at(&island, key, t);
        assert_eq!(
            click_at(&mut island, at, BTN_LEFT, t),
            [IslandAction::Media(want)],
        );
    }
    let window = shown_rect(&island, t);
    let button = body_node(&island, sheet_more_key()).expect("the overflow button");
    let at = node_at(&island, sheet_more_key(), t);
    let asked = click_at(&mut island, at, BTN_LEFT, t);
    let [IslandAction::OpenMenu { more, keyboard }] = asked.as_slice() else {
        panic!("the button did not ask for the menu: {asked:?}");
    };
    assert!(!keyboard);
    assert!(near(
        *more,
        Rect {
            x: window.x + button.x,
            y: window.y + button.y,
            ..button
        }
    ));
    // By the keyboard too.
    let id = body_tree(&mut island)
        .node_by_key(sheet_more_key())
        .expect("the overflow button");
    let mut focused = false;
    for _ in 0..40 {
        feed(&mut island, key_event(0xff09), t);
        if body_tree(&mut island).highlight().focused == Some(id) {
            focused = true;
            break;
        }
    }
    assert!(focused, "the focus reaches the overflow button");
    assert!(matches!(
        feed(&mut island, key_event(ENTER_KEY), t).as_slice(),
        [IslandAction::OpenMenu { keyboard: true, .. }]
    ));
}

#[test]
fn the_open_window_of_a_playing_player_asks_for_a_frame_every_33_ms() {
    let (island, _, t) = open(&[player(1, true, "")]);
    assert_eq!(sheet_wait(&island, t), Some(AMBIENT_FRAME));
    assert_eq!(sheet_wait(&island, t + ms(60_000)), Some(AMBIENT_FRAME));
    assert_eq!(AMBIENT_FRAME, ms(33));
    assert!(!island.sheets.wants_frame(t), "never the compositor's rate");
}

#[test]
fn the_open_window_of_a_paused_player_asks_for_no_frame() {
    let (mut island, mut px, t) = open(&[player(1, false, "")]);
    assert_eq!(sheet_wait(&island, t), None);
    assert_eq!(island.ambient_wait(t), None);
    assert!(!island.sheets.wants_frame(t));
    // Playing starts it; pausing ends it at once, the waves' ramp included.
    let t = give(&mut island, &mut px, &[player(1, true, "")], t);
    assert_eq!(sheet_wait(&island, t), Some(AMBIENT_FRAME));
    island.set_media(
        &mut px,
        true,
        &[player(1, false, "")],
        Some("org.mpris.MediaPlayer2.p1"),
    );
    step(&mut island, t);
    assert_eq!(island.ambient_wait(t), None);
    run_frames(&mut island, t, t + ms(1_000));
    assert!(!island.sheets.wants_frame(t + ms(1_000)), "at rest");
}

#[test]
fn a_position_tick_keeps_the_title_node_and_moves_nothing() {
    let mut players = [player(1, true, "")];
    let (mut island, mut px, t) = open(&players);
    let title = Key::named("media-title");
    let before = body_tree(&mut island).node_by_key(title).expect("title");
    players[0].position_ms += 1_000;
    assert!(island.set_media(&mut px, true, &players, Some(&players[0].bus_name)));
    step(&mut island, t);
    let tree = body_tree(&mut island);
    assert_eq!(tree.node_by_key(title), Some(before), "the same node");
    assert!(!tree.is_animating(t), "nothing fades, slides or ramps");
    assert!(!island.sheets.wants_frame(t), "and no morph of the window");
}

#[test]
fn reduced_motion_reaches_the_open_windows_body() {
    let (mut island, _, t) = open(&[player(1, true, "")]);
    assert!(!body_tree(&mut island).reduced_motion(), "premise");
    island.set_reduced_motion(true);
    step(&mut island, t);
    let tree = body_tree(&mut island);
    assert!(tree.reduced_motion());
    assert_eq!(tree.ambient_wait(t), None);
    assert_eq!(island.ambient_wait(t), None);
    island.set_reduced_motion(false);
    step(&mut island, t);
    let tree = body_tree(&mut island);
    assert!(!tree.reduced_motion());
    assert_eq!(tree.ambient_wait(t), Some(AMBIENT_FRAME));
}

#[test]
fn reduced_motion_reaches_a_window_that_waits_for_the_islands_page() {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    let t = give(&mut island, &mut px, &[player(1, true, "")], t0);
    island.open(PageId::ACTIVITY, t);
    run_frames(&mut island, t, t + ms(1_000));
    let t = t + ms(1_000);
    assert_eq!(
        island.sheet_request(
            media_key(),
            SheetKind::Page(PageId::MEDIA),
            t,
            &mut fake_measure
        ),
        None
    );
    assert!(island.sheets.has_queued(), "premise: it waits");
    island.set_reduced_motion(true);
    run_frames(&mut island, t, t + ms(1_000));
    let t = t + ms(1_000);
    let tree = body_tree(&mut island);
    assert!(tree.reduced_motion());
    assert_eq!(tree.ambient_wait(t), None);
}

/// The states a player goes through under an open menu, frame by frame, some
/// changed again while the last one still fades.
fn churn(island: &mut Island, px: &mut FakePixmaps, mut t: Instant) -> Instant {
    let one = [player(1, true, ART)];
    let other = [player(1, true, "file:///b.png")];
    let two = [player(1, false, ART), player(2, true, "")];
    let bus = one[0].bus_name.clone();
    for (round, wait) in [16, 1_000].into_iter().cycle().take(4).enumerate() {
        for change in 0..8 {
            match change {
                0 => {
                    island.set_media(px, true, &one, Some(&bus));
                }
                1 => {
                    island.set_media_cover(px, &bus, ART, Some(&cover([1; 4])));
                }
                2 => {
                    island.set_media(px, true, &other, Some(&bus));
                }
                3 => {
                    island.set_media(px, true, &two, Some(&bus));
                }
                4 => {
                    island.set_media(px, true, &[], None);
                }
                5 => {
                    island.set_media(px, true, &two, Some(&bus));
                    island.set_media_cover(px, &bus, ART, Some(&cover([2; 4])));
                }
                6 => {
                    island.set_media_unavailable(true);
                }
                _ => {
                    island.set_media_unavailable(false);
                    island.set_media(px, round % 2 == 0, &[], None);
                }
            }
            step(island, t);
            if change == 5 {
                assert!(island.media.backdrop.is_some(), "premise: a cover");
            }
            run_frames(island, t, t + ms(wait));
            t += ms(wait);
        }
    }
    t
}

#[test]
fn the_open_window_survives_players_and_covers_coming_and_going() {
    let (mut island, mut px, t) = open_on_the_bell(&[player(1, true, "")]);
    let t = churn(&mut island, &mut px, t);
    let t = give(&mut island, &mut px, &[player(1, true, "")], t);
    assert_eq!(island.sheets.page(), Some(PageId::MEDIA));
    assert!(body_tree(&mut island).take_fault().is_none());
    assert_eq!(shown_rect(&island, t).h, media_page::CARD_H);
    assert!(body_node(&island, card_key()).is_some());
}

#[test]
fn the_islands_page_survives_the_same() {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    island.open(PageId::MEDIA, t0);
    run_frames(&mut island, t0, t0 + ms(1_000));
    let t = churn(&mut island, &mut px, t0 + ms(1_000));
    let t = give(&mut island, &mut px, &[player(1, true, "")], t);
    assert!(island.page.take_fault().is_none());
    // The card's parts are placed from the card, wherever the page puts it.
    let at = |name: &str| {
        let id = island.page.node_by_key(Key::named(name)).expect("node");
        island.page.rect(id)
    };
    let card = at("media-card");
    assert!(card.x > 0.0 && card.y > 0.0, "premise: {card:?}");
    assert_eq!(card.w, PAGE_SHEET_W - 2.0 * island.theme.spacing.lg);
    for name in ["media-veil", "media-placeholder"] {
        assert!(near(at(name), card), "{name}: {:?}", at(name));
    }
    assert_eq!(at("media-title").x, card.x + 20.0);
    assert_eq!(at("media-title").y, card.y + 152.0);
    assert_eq!(island.ambient_wait(t), Some(AMBIENT_FRAME));
}
