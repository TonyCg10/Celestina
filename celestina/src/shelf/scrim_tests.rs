//! Tests of the kept windows' thumbnails: sizes, rows, keys, clicks and names.

use std::time::Duration;

use super::*;

const OUTPUT: (f32, f32) = (2560.0, 1440.0);
const CAPTION: f32 = 24.0;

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

/// Three windows open on an output, laid out with a fixed text measure.
fn opened(count: u64) -> Scrim {
    let theme = Theme::dark();
    let place = Place::under(44.0, (2560, 1440), &settings());
    let mut scrim = Scrim::new(
        (OutputId(1), "DP-1".to_owned()),
        SurfaceId(9),
        SurfaceId(8),
        place,
        &theme,
        true,
    );
    let tiles: Vec<Tile> = (1..=count).map(|id| tile(id, "a title")).collect();
    scrim.show(&tiles, &settings(), &theme, Instant::now(), |_| None);
    lay(&mut scrim);
    scrim
}

fn lay(scrim: &mut Scrim) {
    let size = (scrim.grid.size.0 as f32, scrim.grid.size.1 as f32);
    scrim
        .tree
        .layout_measured(size, |text, _, _| (7.0 * text.chars().count() as f32, 14.0));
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

fn click(scrim: &mut Scrim, (x, y): (f32, f32), button: u32) -> Option<Act> {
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
    scrim
        .input(&press, now)
        .or_else(|| scrim.input(&release, now + Duration::from_millis(20)))
}

fn centre(rect: Rect) -> (f32, f32) {
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

fn inside(grid: &Grid) -> bool {
    let (w, h) = (grid.size.0 as f32, grid.size.1 as f32);
    grid.cells
        .iter()
        .all(|c| c.x >= 0.0 && c.y >= 0.0 && c.x + c.w <= w && c.y + c.h <= h)
}

#[test]
fn scrim_size_follows_count() {
    let s = settings();
    let one = grid(1, OUTPUT, 52.0, &s, CAPTION);
    let three = grid(3, OUTPUT, 52.0, &s, CAPTION);
    // The thumbnails and their gaps, and the blur's margin on both sides.
    assert_eq!(one.size, (220 + 240, 16 + 164 + 120));
    assert_eq!(three.size, (3 * 220 + 2 * 16 + 240, 16 + 164 + 120));
    assert_eq!(three.thumb, (220.0, 140.0));
    assert_eq!(three.cells.len(), 3);
    // Centred: as much on the left as on the right.
    let (first, last) = (three.cells[0], three.cells[2]);
    assert_eq!(first.x, three.size.0 as f32 - last.x - last.w);
    assert!(inside(&three));
}

#[test]
fn overflow_rows_fit_output() {
    let s = settings();
    for output in [OUTPUT, (1920.0, 1080.0), (800.0, 600.0), (720.0, 1280.0)] {
        for count in [1, 9, 30, 64, 400] {
            let grid = grid(count, output, 52.0, &s, CAPTION);
            assert!(inside(&grid), "{count} on {output:?}: {:?}", grid.size);
            assert!(grid.size.0 as f32 <= output.0);
            assert!(grid.size.1 as f32 + 52.0 <= output.1);
            // It is centred without half a pixel.
            assert_eq!((output.0 as u32 - grid.size.0) % 2, 0);
        }
    }
    let many = grid(30, OUTPUT, 52.0, &s, CAPTION);
    assert_eq!(many.cells.len(), 30);
    assert!(many.columns < 30);
    // A hostile setting or a tiny output still shows one.
    let mut wide = settings();
    (wide.windows_thumb_w, wide.windows_thumb_h) = (640, 480);
    let tiny = grid(3, (200.0, 120.0), 52.0, &wide, CAPTION);
    assert_eq!(tiny.cells.len(), 1);
}

#[test]
fn restore_from_thumbnail_anchor() {
    let mut scrim = opened(3);
    let cell = scrim.grid.cells[1];
    let from = scrim.thumbnail(2).expect("a thumbnail");
    // The surface is centred on its output, under the Island.
    let left = (2560.0 - scrim.grid.size.0 as f32) / 2.0;
    assert_eq!(from.x, left + cell.x);
    // 1920x1080 in 220x140 leaves 8 px above and below.
    assert_eq!((from.w, from.h), (220.0, 124.0));
    assert_eq!(from.y, 52.0 + cell.y + 8.0);
    assert_eq!(
        click(&mut scrim, centre(cell), celestina_ui::BTN_LEFT),
        Some(Act::Restore { window: 2, from })
    );
}

#[test]
fn a_middle_click_closes_the_window_and_a_press_beside_dismisses() {
    let mut scrim = opened(3);
    let cell = scrim.grid.cells[0];
    let middle = crate::island::BTN_MIDDLE;
    assert_eq!(
        click(&mut scrim, centre(cell), middle),
        Some(Act::CloseWindow(1))
    );
    assert_eq!(
        click(&mut scrim, (3.0, 200.0), celestina_ui::BTN_LEFT),
        Some(Act::Dismiss)
    );
    let now = Instant::now();
    assert_eq!(scrim.input(&InputEvent::FocusLost, now), Some(Act::Dismiss));
}

#[test]
fn every_window_is_reached_with_the_keyboard() {
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;
    const DELETE: u32 = 0xffff;
    let now = Instant::now();
    let mut scrim = opened(3);
    assert_eq!(scrim.input(&key(RETURN), now), None);
    assert_eq!(scrim.input(&key(XKB_KEY_RIGHT), now), None);
    assert!(matches!(
        scrim.input(&key(RETURN), now),
        Some(Act::Restore { window: 1, .. })
    ));
    scrim.input(&key(XKB_KEY_RIGHT), now);
    scrim.input(&key(XKB_KEY_TAB), now);
    assert!(matches!(
        scrim.input(&key(RETURN), now),
        Some(Act::Restore { window: 3, .. })
    ));
    scrim.input(&key(XKB_KEY_RIGHT), now);
    assert_eq!(scrim.input(&key(DELETE), now), Some(Act::CloseWindow(3)));
    assert_eq!(scrim.input(&key(ESCAPE), now), Some(Act::Dismiss));
    for window in 1..=3 {
        let name = scrim.tree.label_of(tile_key(window)).expect("a name");
        assert_eq!(name.as_str(), copy::bubble_restore("a title"));
    }
}

#[test]
fn no_compositor_rule_still_shows_thumbnails() {
    // The surface asks for no blur: what it shows is all its own.
    let scrim = opened(2);
    for name in ["kept-box", "kept-title"] {
        let id = scrim.tree.node_by_key(Key::named(name)).expect(name);
        let rect = scrim.tree.rect(id);
        assert!(
            scrim.tree.paints(id) && rect.w > 0.0 && rect.h > 0.0,
            "{name}"
        );
    }
    let spec = spec(OutputId(1), scrim.grid.size);
    assert_eq!(spec.namespace, "celestina-island-scrim");
    assert_eq!(spec.keyboard, KeyboardInteractivity::OnDemand);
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
