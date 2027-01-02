//! Tests of the kept windows' thumbnails: sizes, rows, keys, clicks, names
//! and the halo that holds them.

use std::time::Duration;

use super::*;

const XKB_KEY_HOME: u32 = 0xff50;
const XKB_KEY_END: u32 = 0xff57;
const OUTPUT: (f32, f32) = (2560.0, 1440.0);

fn settings() -> IslandSettings {
    IslandSettings::default()
}

fn tile(window: u64, title: &str) -> Tile {
    Tile {
        window,
        title: title.to_owned(),
        icon: None,
        initial: "T".to_owned(),
        proportion: (1920.0, 1080.0),
        picture: None,
    }
}

fn place() -> Place {
    Place::under(CAPSULE_BOTTOM, OUTPUT, &settings())
}

/// `count` windows open on an output, laid out with a fixed text measure.
fn opened(count: u64) -> KeptBody {
    let tiles: Vec<Tile> = (1..=count).map(|id| tile(id, "a title")).collect();
    let theme = Theme::dark();
    let now = Instant::now();
    let mut body = KeptBody::new(tiles, &place(), &settings(), &theme, true, now);
    body.layout(&mut |tree, room| {
        tree.layout_measured(room, |text, _, _| (7.0 * text.chars().count() as f32, 14.0));
    });
    body
}

fn key(keysym: u32) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 0,
    }
}

fn click(body: &mut KeptBody, (x, y): (f32, f32), button: u32) -> Option<Act> {
    let now = Instant::now();
    let press = InputEvent::PointerPress {
        x,
        y,
        button,
        serial: 1,
    };
    let release = InputEvent::PointerRelease {
        x,
        y,
        button,
        serial: 2,
    };
    assert_eq!(asked(body.input(&press, now)), None);
    asked(body.input(&release, now + Duration::from_millis(20)))
}

fn asked(outcome: BodyOutcome) -> Option<Act> {
    match outcome {
        BodyOutcome::Kept(act) => Some(act),
        _ => None,
    }
}

fn centre(rect: Rect) -> (f32, f32) {
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

fn inside(grid: &Grid) -> bool {
    let (w, h) = grid.size;
    grid.cells
        .iter()
        .all(|c| c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= w && c.y + c.h <= h)
}

#[test]
fn the_body_is_as_big_as_its_thumbnails() {
    let s = settings();
    let one = grid(1, &place(), &s);
    let three = grid(3, &place(), &s);
    assert_eq!(one.size, (236.0, 4.0 + 140.0 + 34.0));
    assert_eq!(three.size, (3.0 * 236.0 + 2.0 * 8.0, 178.0));
    assert_eq!(three.thumb, (220.0, 140.0));
    let (first, last) = (three.cells[0], three.cells[2]);
    assert_eq!(first.x, three.size.0 - last.x - last.w);
    assert!(inside(&three));
}

#[test]
fn rows_that_overflow_shrink_to_the_output() {
    let s = settings();
    for output in [OUTPUT, (1920.0, 1080.0), (800.0, 600.0), (720.0, 1280.0)] {
        let place = Place::under(CAPSULE_BOTTOM, output, &s);
        for count in [1, 9, 30, 64, 400] {
            let grid = grid(count, &place, &s);
            assert!(inside(&grid), "{count} on {output:?}: {:?}", grid.size);
            assert!(grid.size.0 <= output.0 - 2.0 * SIDE_MARGIN + 1.0);
            assert!(WINDOW_TOP + grid.size.1 + PAGE_MARGIN <= output.1);
            // Centred without half a pixel.
            assert_eq!((output.0 - grid.size.0) % 2.0, 0.0);
            assert!(grid.cells.iter().all(|c| c.x.fract() == 0.0));
        }
    }
    let many = grid(30, &place(), &s);
    assert_eq!(many.cells.len(), 30);
    assert!(many.columns < 30);
    // A hostile setting or a tiny output still shows one.
    let mut wide = settings();
    (wide.windows_thumb_w, wide.windows_thumb_h) = (640, 480);
    let tiny = Place::under(CAPSULE_BOTTOM, (200.0, 120.0), &wide);
    assert_eq!(grid(3, &tiny, &wide).cells.len(), 1);
}

#[test]
fn the_rows_start_under_a_lower_island_and_where_the_settings_say() {
    let mut s = settings();
    assert_eq!(place().lead, LEAD);
    let lower = Place::under(CAPSULE_BOTTOM + 90.0, OUTPUT, &s);
    assert_eq!(lower.lead, LEAD + 90.0);
    s.windows_offset_y = 28;
    assert_eq!(Place::under(CAPSULE_BOTTOM, OUTPUT, &s).lead, LEAD + 20.0);
    s.windows_offset_y = 0;
    assert_eq!(Place::under(CAPSULE_BOTTOM, OUTPUT, &s).lead, 0.0);
}

#[test]
fn a_click_brings_the_window_back_from_its_picture_and_hides_it() {
    let mut body = opened(3);
    let cell = body.grid.cells[1];
    let from = body.thumbnail(2).expect("a thumbnail");
    // 1920x1080 in 220x140, standing on its title.
    let at = (cell.x + 8.0, cell.y + 16.0, 220.0, 124.0);
    assert_eq!((from.x, from.y, from.w, from.h), at);
    assert_eq!(
        click(&mut body, centre(cell), celestina_ui::BTN_LEFT),
        Some(Act::Restore { window: 2, from })
    );
    let left = body.tree.pieces(Instant::now());
    let keys: Vec<Key> = left.iter().map(|p| body.tree.key_of(p.id)).collect();
    assert_eq!(keys, [tile_key(1), tile_key(3)], "the others keep still");
}

#[test]
fn a_press_between_the_thumbnails_closes_them() {
    let mut body = opened(3);
    let cell = body.grid.cells[0];
    let press = |x: f32| InputEvent::PointerPress {
        x,
        y: cell.y + 20.0,
        button: celestina_ui::BTN_LEFT,
        serial: 1,
    };
    let now = Instant::now();
    let inside = body.input(&press(cell.x + 20.0), now);
    assert!(matches!(inside, BodyOutcome::Keep { .. }));
    let between = body.input(&press(cell.x + cell.w + 4.0), now);
    assert_eq!(between, BodyOutcome::Close);
}

#[test]
fn a_middle_click_closes_the_window_from_its_title_too() {
    let mut body = opened(3);
    let cell = body.grid.cells[0];
    let middle = crate::island::BTN_MIDDLE;
    let title = (cell.x + cell.w / 2.0, cell.y + cell.h - 6.0);
    assert_eq!(click(&mut body, title, middle), Some(Act::CloseWindow(1)));
    assert_eq!(body.tree.pieces(Instant::now()).len(), 3);
}

#[test]
fn every_window_is_reached_with_the_keyboard() {
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;
    const DELETE: u32 = 0xffff;
    let now = Instant::now();
    let mut body = opened(3);
    let mut press = |keysym| asked(body.input(&key(keysym), now));
    assert_eq!(press(RETURN), None);
    assert_eq!(press(XKB_KEY_RIGHT), None);
    assert_eq!(press(DELETE), Some(Act::CloseWindow(1)));
    press(XKB_KEY_RIGHT);
    press(XKB_KEY_TAB);
    assert_eq!(press(DELETE), Some(Act::CloseWindow(3)));
    press(XKB_KEY_HOME);
    assert_eq!(press(DELETE), Some(Act::CloseWindow(1)));
    press(XKB_KEY_END);
    assert!(matches!(
        press(RETURN),
        Some(Act::Restore { window: 3, .. })
    ));
    assert_eq!(body.input(&key(ESCAPE), now), BodyOutcome::Close);
    for window in 1..=2 {
        let name = body.tree.label_of(tile_key(window)).expect("a name");
        assert_eq!(name.as_str(), copy::bubble_restore("a title"));
    }
}

#[test]
fn the_picture_is_opaque_and_the_box_without_one_is_glass() {
    let mut body = opened(2);
    let now = Instant::now();
    let mut tiles = body.tiles.clone();
    tiles[0].picture = Some((PixmapId(7), (220, 124)));
    body.show(tiles, &place(), &settings(), true, now, |_| None);
    body.layout(&mut |tree, room| {
        tree.layout_measured(room, |_, _, _| (30.0, 14.0));
    });
    let faces: Vec<Face> = body
        .tree
        .pieces(now)
        .iter()
        .filter_map(|p| body.face_of(p.id))
        .collect();
    assert_eq!(
        faces.iter().map(|f| f.opaque).collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!((faces[0].rect.w, faces[0].rect.h), (220.0, 124.0));
    assert_eq!((faces[0].rect.x, faces[0].rect.y), (8.0, 16.0));
}

/// Whether the compositor's oval around `shapes` holds the point, as
/// `halo.frag` of the niri fork draws it at `reach`.
fn in_halo(shapes: &[Rect], reach: f32, (x, y): (f32, f32)) -> bool {
    let fold = |of: fn(&Rect) -> (f32, f32)| {
        let spans = shapes.iter().map(of);
        spans.fold((f32::MAX, f32::MIN), |(a, b), (p, q)| (a.min(p), b.max(q)))
    };
    let (left, right) = fold(|r| (r.x, r.x + r.w));
    let (top, bottom) = fold(|r| (r.y, r.y + r.h));
    let radius = |from: f32, to: f32| (to - from) / 2.0 * 1.4143 + reach * 0.7;
    let across = (x - (left + right) / 2.0) / radius(left, right);
    let down = (y - (top + bottom) / 2.0) / radius(top, bottom);
    across.hypot(down) <= 1.0
}

#[test]
fn the_halo_holds_every_title_at_its_shortest_reach() {
    let reach = celestina_settings::material::range::HALO_REACH.min;
    // A screen, two screens side by side, a strip and a phone.
    let kinds = [
        (1920.0, 1080.0),
        (3840.0, 1080.0),
        (1600.0, 200.0),
        (500.0, 1100.0),
    ];
    for proportion in kinds {
        for count in [1, 2, 3, 5, 9, 24, 60] {
            let grid = grid(count, &place(), &settings());
            let shapes: Vec<Rect> = grid
                .cells
                .iter()
                .map(|cell| fitted(*cell, grid.thumb, proportion))
                .collect();
            for (cell, at) in grid.cells.iter().zip(&shapes) {
                let half = cell.w.min(at.w + CAPTION_PAST) / 2.0;
                // The icon is the tallest thing of the line.
                let y = cell.y + grid.thumb.1 + (CAPTION_H + CAPTION_ICON) / 2.0;
                let x = cell.x + cell.w / 2.0;
                for point in [(x - half, y), (x + half, y)] {
                    assert!(
                        in_halo(&shapes, reach, point),
                        "{count} windows of {proportion:?}: {point:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_hostile_title_is_cut_and_an_empty_one_named() {
    let window = |title: Option<&str>, app: Option<&str>| Window {
        id: 1,
        app_id: app.map(str::to_owned),
        title: title.map(str::to_owned),
        icon_name: None,
    };
    let long = Tile::new(&window(Some(&"x".repeat(100_000)), None), (1.0, 1.0), None);
    assert!(long.title.chars().count() < 100);
    let blank = Tile::new(&window(Some(""), None), (1.0, 1.0), None);
    assert_eq!(blank.title, copy::WINDOW_UNTITLED);
    let named = Tile::new(&window(None, Some("zen")), (1.0, 1.0), None);
    assert_eq!((named.title.as_str(), named.initial.as_str()), ("zen", "Z"));
    // A side that is not a number takes the box.
    let cell = Rect {
        x: 0.0,
        y: 0.0,
        w: 220.0,
        h: 164.0,
    };
    let at = fitted(cell, (220.0, 140.0), (f32::NAN, 0.0));
    assert_eq!((at.w, at.h), (220.0, 140.0));
}
