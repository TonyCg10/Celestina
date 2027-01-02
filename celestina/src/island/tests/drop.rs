//! A menu hangs from the capsule of its piece and has no box: the blur
//! region holds its pieces and the capsules (CEL-D-056), and its motion
//! holds, travels and gives back the bar's piece (CEL-D-013).

use celestina_settings::{island::IslandSettings, shell_file::BarLayout};
use celestina_shell::live::{Kind, Place};

use super::super::live::{sources::Privacy, LiveInput};
use super::*;
use crate::{
    bar::view::{LIVE_ZONE, MEDIA_ZONE},
    pieces::{tests_support::live_activity, tray::chevron_key, SheetKind},
    sheet::{
        drop::DropFrame,
        geometry::{self, Hit},
        liquid,
    },
};

fn extent(island: &Island, zone: usize, now: Instant) -> Option<Rect> {
    island
        .bar
        .as_ref()
        .and_then(|bar| bar.capsule_extent(zone, now))
}

fn middle(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// The zones the menus painted at `now` hang from.
fn zones(island: &Island, now: Instant) -> Vec<usize> {
    let anchor = island.sheet_anchor(now).expect("an anchor");
    let glass = island.sheets.glass(Some(&anchor), island.size, now);
    glass.iter().map(|g| g.zone).collect()
}

#[test]
fn the_media_window_hangs_from_the_media_capsule() {
    let (mut island, t0) = media_island();
    let mut px = FakePixmaps::default();
    let players = [player(1, true, "")];
    assert!(island.set_media(&mut px, true, &players, Some(&players[0].bus_name)));
    step(&mut island, t0);
    // The capsule that just appeared has faded in.
    let t0 = t0 + ms(500);
    step(&mut island, t0);
    let capsule = extent(&island, MEDIA_ZONE, t0).expect("the media capsule");
    assert!(island.shapes(t0).iter().any(|s| s.0 == capsule));
    assert_eq!(
        island.sheet_request(
            media_key(),
            SheetKind::Page(PageId::MEDIA),
            t0,
            &mut fake_measure
        ),
        None
    );
    for n in (0..=500).step_by(10) {
        let now = t0 + ms(n);
        step(&mut island, now);
        assert_eq!(zones(&island, now), [MEDIA_ZONE], "+{n} ms");
    }
    let now = t0 + ms(500);
    let piece = island
        .sheet_anchor(now)
        .map(|a| a.pill)
        .expect("the anchor");
    let window = shown_rect(&island, now);
    assert_eq!(
        window.x,
        (piece.x - geometry::PIECE_LEAD).max(geometry::SIDE_MARGIN)
    );
    // An output with no room for the capsule closes its menu.
    assert!(island.sheets.is_open(), "premise");
    island.size.0 = 800.0;
    step(&mut island, now + ms(10));
    assert!(!island.sheets.is_open());
}

#[test]
fn a_live_window_hangs_from_the_capsule_of_its_activity() {
    let (mut island, t0) = level_island();
    let mut settings = IslandSettings::default();
    settings.places.set(Kind::Progress, Place::Bar);
    let activities = [1, 2].map(|id| live_activity(id, Kind::Progress));
    let input = LiveInput {
        activities: &activities,
        files: &[],
        settings: &settings,
        privacy: &Privacy::default(),
        locked: false,
        due: None,
    };
    island.tick_live(&input, t0);
    island.apply_views(t0);
    step(&mut island, t0);
    // The capsules that just appeared have faded in.
    let t0 = t0 + ms(500);
    step(&mut island, t0);
    let second = LIVE_ZONE + 1;
    assert!(extent(&island, second, t0).is_some(), "premise");
    let at = centre(bar_rect(&island, crate::pieces::live::key(2)));
    assert!(click_at(&mut island, at, BTN_LEFT, t0).is_empty());
    assert_eq!(island.sheets.page(), Some(PageId::LIVE));
    for n in (0..=500).step_by(10) {
        let now = t0 + ms(n);
        step(&mut island, now);
        assert_eq!(zones(&island, now), [second], "+{n} ms");
    }
}

#[test]
fn the_tray_chevron_window_hangs_from_the_capsule_that_holds_the_chevron() {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (1920.0, 560.0));
    island.model = Some(model("DP-1", 1));
    island.rows = rows_for(&model("DP-1", 1), "DP-1");
    island.tray_rows = ["a", "b", "c", "d"]
        .iter()
        .enumerate()
        .map(|(n, sni)| TrayRow {
            id: ItemId {
                bus_name: format!(":1.{n}"),
                path: "/StatusNotifierItem".to_owned(),
            },
            sni_id: (*sni).to_owned(),
            title: format!("app {n}"),
            has_menu: true,
            ..TrayRow::default()
        })
        .collect();
    island.set_bar(&BarLayout {
        tray_hidden: vec!["a".to_owned(), "c".to_owned()],
        ..BarLayout::default()
    });
    island.apply_views(t0);
    lay_fake(&mut island, t0);
    let t = t0 + Duration::from_secs(1);
    let zone = island
        .bar
        .as_ref()
        .and_then(|b| b.zone_of(chevron_key()))
        .expect("the zone holding the chevron");
    let at = centre(bar_rect(&island, chevron_key()));
    click_at(&mut island, at, BTN_LEFT, t);
    assert_eq!(island.sheets.piece(), Some(chevron_key()));
    let now = t + ms(350);
    step(&mut island, now);
    assert_eq!(zones(&island, now), [zone]);
    let capsule = extent(&island, zone, now).expect("the capsule");
    let chevron = bar_rect(&island, chevron_key());
    assert!(
        capsule.w > chevron.w,
        "premise: the capsule is more than the chevron"
    );
}

fn covers(bands: &[Rect], at: (f32, f32)) -> bool {
    bands.iter().any(|b| b.contains(at.0, at.1))
}

/// Every piece the menus paint at `now` has a band at its centre, and the
/// region holds nothing else than the pieces and the capsules.
fn assert_covered(island: &mut Island, now: Instant, label: &str) {
    step(island, now);
    let bands = island.blur_bands(now);
    let pieces = island.piece_shapes(now);
    for (rect, _) in pieces.iter().filter(|(r, _)| r.w >= 2.0 && r.h >= 2.0) {
        assert!(
            covers(&bands, middle(*rect)),
            "{label}: {rect:?} has no band"
        );
    }
    let mut shapes = island.shapes(now);
    shapes.extend(pieces);
    assert_eq!(bands, silhouette::blur(&shapes), "{label}");
}

#[test]
fn the_region_holds_every_piece_through_a_whole_open_and_close() {
    let (mut island, t0) = level_island();
    assert!(open_on(&mut island, volume(), t0));
    for n in (0..=480).step_by(20) {
        assert_covered(&mut island, t0 + ms(n), &format!("open +{n} ms"));
    }
    assert!(
        !island.piece_shapes(t0 + ms(480)).is_empty(),
        "premise: pieces"
    );
    let t = t0 + ms(500);
    step(&mut island, t);
    island.close_sheet(t);
    for n in (0..=420).step_by(20) {
        assert_covered(&mut island, t + ms(n), &format!("close +{n} ms"));
    }
}

/// The region's pixels above the rows a drop's liquid starts on: the
/// capsules' own.
fn capsule_region(bands: &[Rect]) -> std::collections::BTreeSet<(i32, i32)> {
    let rows = (geometry::CAPSULE_BOTTOM - liquid::TOP_MARGIN) as i32;
    (0..rows)
        .flat_map(|y| (0..1920).map(move |x| (x, y)))
        .filter(|&(x, y)| covers(bands, (x as f32 + 0.5, y as f32 + 0.5)))
        .collect()
}

#[test]
fn the_capsules_blur_region_is_the_same_with_its_menu_open() {
    // The compositor blurs what the region holds: a capsule with a menu must hold
    // the pixels it holds at rest, or its outline changes as the menu opens
    // (CEL-D-024).
    let (mut island, t0) = level_island();
    step(&mut island, t0);
    let rest = capsule_region(&island.blur_bands(t0));
    assert!(!rest.is_empty(), "premise: the capsules are in the region");
    assert!(open_on(&mut island, volume(), t0));
    for n in (0..=700).step_by(50) {
        step(&mut island, t0 + ms(n));
        let now = capsule_region(&island.blur_bands(t0 + ms(n)));
        assert!(now == rest, "open +{n} ms");
    }
    let close = t0 + ms(800);
    island.close_sheet(close);
    for n in (0..=560).step_by(40) {
        step(&mut island, close + ms(n));
        let now = capsule_region(&island.blur_bands(close + ms(n)));
        assert!(now == rest, "close +{n} ms");
    }
}

#[test]
fn the_region_covers_two_menus_at_once() {
    let (mut island, t) = settled();
    let bell = Key::named("bell");
    let at = centre(bar_rect(&island, bell));
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    assert!(island.sheets.is_leaving(), "premise: two menus");
    for n in (10..=410).step_by(40) {
        assert_covered(&mut island, t + ms(n), &format!("two menus +{n} ms"));
    }
}

#[test]
fn the_region_keeps_a_closing_menus_pieces_until_it_is_reaped() {
    let (mut island, t) = settled();
    island.close_sheet(t);
    for n in [1, 63, 125] {
        assert_covered(&mut island, t + ms(n), &format!("close +{n} ms"));
        assert!(!island.piece_shapes(t + ms(n)).is_empty(), "+{n} ms");
    }
}

#[test]
fn after_the_close_no_region_of_the_old_window_is_left() {
    let (mut island, t) = settled();
    let window = shown_rect(&island, t);
    island.close_sheet(t);
    let before = t + ms(249);
    step(&mut island, before);
    assert!(island.sheets.is_shown(before));
    let after = t + ms(250);
    step(&mut island, after);
    assert!(
        island.piece_shapes(after).is_empty(),
        "no piece once reaped"
    );
    let bands = island.blur_bands(after);
    assert!(!covers(&bands, middle(window)), "the window's region");
    assert_eq!(
        bands,
        silhouette::blur(&island.shapes(after)),
        "only the capsules and the Island are left"
    );
}

/// The bar's open pill and the held piece, as the bar has them at `now`.
fn pill_alpha(island: &Island, now: Instant) -> f32 {
    island
        .bar
        .as_ref()
        .and_then(|b| b.pill(now).first().map(|p| p.alpha))
        .unwrap_or(0.0)
}

fn held(island: &Island) -> Option<Key> {
    island.bar.as_ref().and_then(|b| b.open_piece())
}

fn content_opacity(island: &Island, key: Key, now: Instant) -> f32 {
    island
        .bar
        .as_ref()
        .map_or(1.0, |b| b.content_opacity(key, now))
}

#[test]
fn the_pill_and_the_opacity_return_at_80_percent_of_the_close() {
    let (mut island, t) = settled();
    step(&mut island, t);
    assert!(near_f(pill_alpha(&island, t), 1.0), "premise: the pill");
    island.close_sheet(t);
    assert_eq!(island.sheets.held_piece(t), Some(volume()));
    assert_eq!(island.sheets.held_piece(t + ms(199)), Some(volume()));
    assert_eq!(island.sheets.held_piece(t + ms(200)), None);
    // Until the merge the pill stays whole and the piece stays muted.
    for n in [0, 63, 105, 157, 199] {
        let now = t + ms(n);
        step(&mut island, now);
        assert_eq!(held(&island), Some(volume()), "+{n} ms");
        assert!(near_f(pill_alpha(&island, now), 1.0), "+{n} ms: the pill");
        assert!(
            near_f(content_opacity(&island, volume(), now), 0.8),
            "+{n} ms: the piece"
        );
    }
    // At the merge the pill fades out over 90 ms and the piece goes back
    // to whole over 120 ms.
    let merge = t + ms(200);
    step(&mut island, merge);
    assert_eq!(held(&island), None);
    assert!(near_f(pill_alpha(&island, merge), 1.0), "starts whole");
    let mid = merge + ms(45);
    step(&mut island, mid);
    let want = 1.0 - celestina_ui::EXIT.eval(0.5);
    assert!(near_f(pill_alpha(&island, mid), want));
    step(&mut island, merge + ms(90));
    assert!(island
        .bar
        .as_ref()
        .is_some_and(|b| b.pill(merge + ms(90)).is_empty()));
    step(&mut island, merge + ms(120));
    assert_eq!(content_opacity(&island, volume(), merge + ms(120)), 1.0);
}

#[test]
fn reduced_motion_changes_the_pill_and_the_opacity_at_once() {
    let (mut island, t0) = level_island();
    island.set_reduced_motion(true);
    assert!(open_on(&mut island, volume(), t0));
    // Open: the pill shows and the piece mutes at the first frame.
    assert!(near_f(pill_alpha(&island, t0), 1.0), "the pill at once");
    assert!(
        near_f(content_opacity(&island, volume(), t0), 0.8),
        "the piece at once"
    );
    let t = t0 + ms(500);
    step(&mut island, t);
    island.close_sheet(t);
    // Close: no drop to wait for, so both go back on the close's first frame
    // with no fade, while the window's own 150 ms fade runs.
    assert_eq!(island.sheets.held_piece(t), None);
    step(&mut island, t);
    assert_eq!(held(&island), None);
    assert!(
        island.bar.as_ref().is_some_and(|b| b.pill(t).is_empty()),
        "no pill left to fade"
    );
    assert_eq!(content_opacity(&island, volume(), t), 1.0);
    assert!(island.sheets.is_shown(t + ms(75)), "the window still fades");
    // An open that is still running when it closes does the same.
    let again = t + ms(600);
    assert!(open_on(&mut island, volume(), again));
    island.close_sheet(again + ms(40));
    assert_eq!(island.sheets.held_piece(again + ms(40)), None);
}

fn near_f(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn near_r(a: Rect, b: Rect) -> bool {
    near_f(a.x, b.x) && near_f(a.y, b.y) && near_f(a.w, b.w) && near_f(a.h, b.h)
}

/// The sheet's frame at `now`.
fn sheet_frame(island: &Island, now: Instant) -> DropFrame {
    let anchor = island.sheet_anchor(now).expect("an anchor");
    island.sheets.frame(&anchor, now).expect("a shown window")
}

/// That the window shown at `now` is a plain travelling window: drawn, with
/// no liquid left and a corner radius on its way to the theme's large one.
fn assert_travelling(island: &Island, frame: DropFrame, label: &str) {
    assert!(frame.drawn, "{label}: drawn");
    assert!(frame.liquid.is_none(), "{label}: no thread or tip");
    assert!(
        frame.radius <= island.theme.radius_lg + 1e-3,
        "{label}: radius {}",
        frame.radius
    );
}

#[test]
fn a_switch_mid_drop_travels_from_the_shown_frame() {
    // Each instant is a phase of the open: the swell, the fall (liquid only),
    // the first frames of the window and its overshoot.
    for n in [60u64, 100, 184, 235, 245, 322, 400] {
        let (mut island, t0) = level_island();
        assert!(open_on(&mut island, volume(), t0));
        let now = t0 + ms(n);
        step(&mut island, now);
        let shown = sheet_frame(&island, now);
        let core = volume_core(&island.theme);
        assert!(island.open_level_sheet_at(brightness_key(), core, now));
        step(&mut island, now);
        // One window, on its way from what was shown; nothing is left of the
        // drop and no second window starts from the piece.
        let first = sheet_frame(&island, now);
        assert!(
            near_r(first.rect, shown.rect),
            "+{n} ms: {first:?} {shown:?}"
        );
        assert_travelling(&island, first, &format!("+{n} ms"));
        assert!(
            near_f(first.radius, shown.radius),
            "+{n} ms: starts from the radius shown, {} against {}",
            first.radius,
            shown.radius
        );
        assert!(!island.sheets.is_leaving(), "+{n} ms: one window");
        let anchor = island.sheet_anchor(now).expect("an anchor");
        let glass = island.sheets.glass(Some(&anchor), island.size, now);
        assert_eq!(glass.len(), 1, "+{n} ms");
        assert!(glass[0].frame.liquid.is_none() && glass[0].frame.drawn);
        // It travels: from the shown rect towards the target, the old
        // content on its way out and the new one coming in.
        let target = sheet_frame(&island, now + ms(400)).rect;
        let mid = sheet_frame(&island, now + ms(60));
        assert_travelling(&island, mid, &format!("+{n}+60 ms"));
        let (a, b) = (first.rect, mid.rect);
        let between = |lo: f32, hi: f32, v: f32| v >= lo.min(hi) - 0.01 && v <= lo.max(hi) + 0.01;
        assert!(
            between(a.w, target.w, b.w) && between(a.h, target.h, b.h),
            "+{n} ms: {a:?} {b:?} {target:?}"
        );
        let end = sheet_frame(&island, now + ms(300));
        assert!(near_r(end.rect, target), "+{n} ms: it arrives");
        assert!(near_f(end.radius, island.theme.radius_lg), "+{n} ms");
        assert_eq!(end.content, 1.0);
    }
}

#[test]
fn a_switch_from_the_bulb_starts_from_the_bulbs_box_without_its_liquid() {
    // The swell: only the bulb shows. The travel starts from its box at the
    // radius the bulb shows (a circle) and the liquid goes.
    let (mut island, t0) = level_island();
    assert!(open_on(&mut island, volume(), t0));
    let now = t0 + ms(63);
    step(&mut island, now);
    let bulb = sheet_frame(&island, now);
    assert!(!bulb.drawn && bulb.liquid.is_some(), "premise: only liquid");
    let core = volume_core(&island.theme);
    assert!(island.open_level_sheet_at(brightness_key(), core, now));
    step(&mut island, now);
    let first = sheet_frame(&island, now);
    assert!(near_r(first.rect, bulb.rect));
    assert!(first.drawn && first.liquid.is_none());
    assert!(near_f(first.radius, bulb.radius));
    assert!(first.rect.w <= 2.0 * first.radius + 1e-3 && first.rect.h <= 2.0 * first.radius + 1e-3);
    // No content yet: the old one was hidden, the new one starts at 0.
    assert_eq!(first.content, 0.0);
}

#[test]
fn reopening_during_the_close_travels_from_the_shown_frame() {
    // The gather (a drawn window shrinking), the rise (liquid only) and the
    // absorb, with the pill held, and after the merge with it gone.
    for n in [13u64, 63, 105, 138, 188, 206, 238] {
        let (mut island, t) = settled();
        island.close_sheet(t);
        let now = t + ms(n);
        step(&mut island, now);
        let shown = sheet_frame(&island, now);
        // A press on the same piece does not close it again: it asks for the
        // menu once more.
        let asked = island.sheet_request(
            volume(),
            crate::pieces::SheetKind::Volume,
            now,
            &mut fake_measure,
        );
        assert!(
            matches!(asked, Some(IslandAction::OpenLevelSheet { .. })),
            "+{n} ms: {asked:?}"
        );
        let core = volume_core(&island.theme);
        assert!(island.open_level_sheet_at(volume(), core, now));
        step(&mut island, now);
        assert!(island.sheets.is_open(), "+{n} ms: open again");
        assert!(!island.sheets.is_leaving(), "+{n} ms: one window");
        let first = sheet_frame(&island, now);
        assert!(
            near_r(first.rect, shown.rect),
            "+{n} ms: {first:?} {shown:?}"
        );
        assert_travelling(&island, first, &format!("+{n} ms"));
        assert!(
            near_f(first.radius, shown.radius),
            "+{n} ms: starts from the radius shown"
        );
        // Never a new drop from the piece: the window stays out of the
        // liquid-only phase to its end.
        for m in (0..=300).step_by(20) {
            let at = now + ms(m);
            let f = sheet_frame(&island, at);
            assert!(f.drawn && f.liquid.is_none(), "+{n}+{m} ms");
            step(&mut island, at);
        }
        // The piece is held again, pill and all, once it is open.
        assert_eq!(island.sheets.held_piece(now + ms(10)), Some(volume()));
        step(&mut island, now + ms(400));
        assert_eq!(held(&island), Some(volume()), "+{n} ms");
        assert!(near_f(pill_alpha(&island, now + ms(400)), 1.0), "+{n} ms");
    }
}

#[test]
fn another_capsule_opens_at_once_while_the_first_drops_back() {
    let (mut island, t) = settled();
    let bell = Key::named("bell");
    let bell_zone = island
        .bar
        .as_ref()
        .and_then(|b| b.zone_of(bell))
        .expect("the bell's zone");
    assert_ne!(bell_zone, 3, "premise: another capsule");
    let before = sheet_frame(&island, t);
    let at = centre(bar_rect(&island, bell));
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    // At once: nothing waits, the new menu is open and the old window closes
    // on its own clock towards its own piece.
    assert!(!island.sheets.has_queued());
    assert!(island.sheets.is_open());
    assert_eq!(island.sheets.piece(), Some(bell));
    assert_eq!(island.sheets.leaving_pieces(t + ms(10)), [volume()]);
    let anchor = island.sheet_anchor(t).expect("an anchor");
    let first = island.sheets.glass(Some(&anchor), island.size, t);
    assert_eq!(
        first.iter().map(|g| g.zone).collect::<Vec<_>>(),
        [3, bell_zone],
        "two windows, two zones"
    );
    // The old window starts its close from the frame it showed; the new one
    // starts its drop from the bell's piece.
    assert!(near_r(first[0].frame.rect, before.rect));
    assert!(!first[1].frame.drawn && first[1].frame.liquid.is_some());
    for n in [31, 94, 188, 249] {
        let now = t + ms(n);
        let anchor = island.sheet_anchor(now).expect("an anchor");
        let glass = island.sheets.glass(Some(&anchor), island.size, now);
        assert_eq!(glass.len(), 2, "+{n} ms");
        assert_ne!(glass[0].zone, glass[1].zone, "+{n} ms");
        assert!(island.sheets.is_leaving(), "+{n} ms");
    }
    // The old one is reaped at the end of its close; the new one goes on.
    let done = t + ms(250);
    step(&mut island, done);
    let anchor = island.sheet_anchor(done).expect("an anchor");
    let glass = island.sheets.glass(Some(&anchor), island.size, done);
    assert_eq!(
        glass.iter().map(|g| g.zone).collect::<Vec<_>>(),
        [bell_zone]
    );
}

#[test]
fn a_press_on_the_falling_bulb_does_not_reach_the_body() {
    // During the fall only liquid shows: its bulb's box is no window, so a
    // press there is a press outside, as one on a closing window is.
    let (mut island, t0) = level_island();
    assert!(open_on(&mut island, volume(), t0));
    let now = t0 + ms(113);
    step(&mut island, now);
    let frame = sheet_frame(&island, now);
    assert!(!frame.drawn, "premise: only liquid at +113 ms");
    let at = middle(frame.rect);
    assert!(
        matches!(geometry::hit(frame.rect, at.0, at.1), Hit::Body),
        "premise: the box would be the body's"
    );
    assert!(island.sheets.is_open());
    assert!(click_at(&mut island, at, BTN_LEFT, now).is_empty());
    assert!(
        !island.sheets.is_open(),
        "outside the window: the press closes it"
    );
    // A drawn window still takes its own presses.
    let (mut island, t) = settled();
    assert!(sheet_frame(&island, t).drawn);
    let body = off_controls(&island, t);
    assert!(click_at(&mut island, body, BTN_LEFT, t).is_empty());
    assert!(island.sheets.is_open());
}

/// The pills the bar paints at `now`, by zone.
fn pill_in_zone(island: &Island, zone: usize, now: Instant) -> Option<f32> {
    island
        .bar
        .as_ref()
        .and_then(|b| b.pill(now).into_iter().find(|p| p.zone == zone))
        .map(|p| p.alpha)
}

#[test]
fn a_window_closing_on_another_capsule_holds_its_piece_until_its_merge() {
    let (mut island, t) = settled();
    let bell = Key::named("bell");
    let bell_zone = island
        .bar
        .as_ref()
        .and_then(|b| b.zone_of(bell))
        .expect("the bell's zone");
    let at = centre(bar_rect(&island, bell));
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    assert!(island.sheets.is_leaving(), "premise: the old window closes");
    assert_eq!(island.sheets.held_pieces(t + ms(10)), [bell, volume()]);
    // The old window's pill stays whole and its piece muted until its drop
    // merges at 200 ms; the new window's are whole from the first frame.
    for n in [10, 63, 157, 199] {
        let now = t + ms(n);
        step(&mut island, now);
        assert!(
            near_f(pill_in_zone(&island, 3, now).unwrap_or(-1.0), 1.0),
            "+{n} ms: the old pill"
        );
        assert!(
            near_f(content_opacity(&island, volume(), now), 0.8),
            "+{n} ms: the old piece"
        );
        assert!(
            near_f(pill_in_zone(&island, bell_zone, now).unwrap_or(-1.0), 1.0),
            "+{n} ms: the new pill"
        );
    }
    // At its merge it gives them back on the exit fade and the 120 ms return.
    let merge = t + ms(200);
    step(&mut island, merge);
    assert_eq!(island.sheets.held_pieces(merge), [bell]);
    assert!(near_f(pill_in_zone(&island, 3, merge).unwrap_or(-1.0), 1.0));
    step(&mut island, merge + ms(45));
    let want = 1.0 - celestina_ui::EXIT.eval(0.5);
    assert!(near_f(
        pill_in_zone(&island, 3, merge + ms(45)).unwrap_or(-1.0),
        want
    ));
    step(&mut island, merge + ms(90));
    assert_eq!(pill_in_zone(&island, 3, merge + ms(90)), None);
    step(&mut island, merge + ms(120));
    assert_eq!(content_opacity(&island, volume(), merge + ms(120)), 1.0);
    // The new window's piece is held throughout.
    assert!(near_f(content_opacity(&island, bell, merge + ms(120)), 0.8));
}

#[test]
fn under_reduced_motion_the_leaving_windows_piece_goes_back_at_once() {
    let (mut island, t0) = level_island();
    island.set_reduced_motion(true);
    assert!(open_on(&mut island, volume(), t0));
    let t = t0 + ms(500);
    step(&mut island, t);
    let bell = Key::named("bell");
    let at = centre(bar_rect(&island, bell));
    assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty());
    assert!(island.sheets.is_leaving());
    assert_eq!(island.sheets.held_pieces(t), [bell]);
    step(&mut island, t);
    // The old pill is gone at once: no fade under reduced motion.
    assert_eq!(pill_in_zone(&island, 3, t), None);
    assert_eq!(content_opacity(&island, volume(), t), 1.0);
}
