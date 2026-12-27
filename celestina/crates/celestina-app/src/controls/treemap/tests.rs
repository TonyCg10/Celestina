//! The treemap's tests: tiles, cursor, marks and clicks on the bench (a window host laid out with a fixed-advance measure).

use celestina_paint::Role;
use celestina_tokens::generated::opacity;
use celestina_ui::{DrawPart, DrawShape, Key, TextFit, UiEvent, View, ViewKind};

use super::*;
use crate::controls::{
    field::part,
    testing::{Bench, Stage},
};

fn map() -> Key {
    Key::named("map")
}
const SIZE: (f32, f32) = (300.0, 200.0);

fn key(name: &str) -> Key {
    Key::named(name)
}

fn tile(name: &str, rect: (f32, f32, f32, f32)) -> Tile {
    Tile {
        key: key(name),
        rect: Rect {
            x: rect.0,
            y: rect.1,
            w: rect.2,
            h: rect.3,
        },
        label: name.to_owned(),
        size: "1 GiB".to_owned(),
        tone: Tone::Blue,
        marked: false,
        dimmed: false,
        remainder: false,
    }
}

fn halves() -> Vec<Tile> {
    vec![
        tile("left", (0.0, 0.0, 0.5, 1.0)),
        tile("right", (0.5, 0.0, 0.5, 1.0)),
    ]
}

fn bench(tiles: Vec<Tile>, cursor: Option<usize>) -> Bench<Stage> {
    Bench::new(Stage::new(move |cx| {
        treemap(map(), &tiles, cursor, SIZE, cx)
    }))
}

fn parts(view: &View) -> &[DrawPart] {
    match &view.kind {
        ViewKind::Draw { parts, .. } => parts,
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn tiles_draw_at_their_rects_scaled_to_the_size() {
    let b = bench(halves(), None);
    let field = b.rect(part(map(), "field"));
    assert_eq!((field.w, field.h), (SIZE.0 - 16.0, SIZE.1 - 16.0));
    let left = b.rect(key("left"));
    let right = b.rect(key("right"));
    // The layout spans the field plus one gap; each tile gives the gap back.
    assert_eq!((left.x - field.x, left.y - field.y), (0.0, 0.0));
    assert_eq!(left.w, 0.5 * (field.w + 8.0) - 8.0);
    assert_eq!(left.h, field.h);
    assert_eq!(right.x - field.x, 0.5 * (field.w + 8.0));
    assert_eq!(
        right.x + right.w,
        field.x + field.w,
        "the last tile meets the edge"
    );
}

#[test]
fn the_cursor_tile_draws_the_focus_ring() {
    let mut b = bench(halves(), Some(1));
    b.tab();
    assert_eq!(
        b.focused(),
        Some(key("right")),
        "the map is one stop, on the cursor"
    );
    let right = b.view_of(key("right")).expect("tile");
    assert!(right.focusable && right.ring_outset > 0.0);
    assert!(!b.view_of(key("left")).expect("tile").focusable);
    assert!(parts(right)
        .iter()
        .any(|p| p.ink.role == Role::SelectedWash));
}

#[test]
fn a_marked_tile_draws_the_mark() {
    let mut tiles = halves();
    tiles[0].marked = true;
    let b = bench(tiles, None);
    let marked = parts(b.view_of(key("left")).expect("tile"));
    assert!(marked.iter().any(|p| p.ink.role == Role::SelectedWash));
    assert!(marked
        .iter()
        .any(|p| matches!(p.shape, DrawShape::Rim { .. }) && p.ink.role == Role::Accent));
    let plain = parts(b.view_of(key("right")).expect("tile"));
    assert!(!plain.iter().any(|p| p.ink.role == Role::SelectedWash));
}

#[test]
fn a_dimmed_tile_is_drawn_faded() {
    let mut tiles = halves();
    tiles[1].dimmed = true;
    let b = bench(tiles, None);
    assert_eq!(
        b.view_of(key("right")).expect("tile").opacity,
        opacity::UNAVAILABLE_CONTENT
    );
    assert_eq!(b.view_of(key("left")).expect("tile").opacity, 1.0);
}

#[test]
fn a_long_label_is_cut_at_its_tiles_width_and_a_tiny_tile_has_none() {
    let name = "a-very-long-folder-name-that-cannot-fit-its-tile.tar.gz";
    let small = tile("small", (0.9, 0.0, 0.1, 0.1));
    let b = bench(vec![tile(name, (0.0, 0.0, 0.5, 1.0)), small], None);
    let label = part(key(name), "label");
    let kind = &b.view_of(label).expect("label").kind;
    assert!(matches!(kind, ViewKind::Text { text, fit: TextFit::Middle, .. } if text == name));
    assert!(b.rect(label).w > 0.0 && b.rect(label).w <= b.rect(key(name)).w);
    assert!(b.view_of(key("small")).expect("tile").children.is_empty());
}

#[test]
fn a_click_on_a_tile_reports_its_key() {
    let mut b = bench(halves(), None);
    b.click(key("right"));
    assert!(b.events().contains(&UiEvent::Click(key("right"))));
}

#[test]
fn the_remainder_takes_no_pointer_and_is_plain() {
    let mut tiles = halves();
    tiles[1].remainder = true;
    let b = bench(tiles, Some(1));
    let rest = b.view_of(key("right")).expect("tile");
    assert!(!rest.interactive && !rest.focusable);
    assert_eq!(parts(rest)[0].ink.role, Role::ControlFill);
}

#[test]
fn tones_map_to_the_accent_roles_and_neutral_to_the_muted_text() {
    assert_eq!(Tone::Blue.role(), Role::GlyphAccentBlue);
    assert_eq!(Tone::Coral.role(), Role::GlyphAccentCoral);
    assert_eq!(Tone::Neutral.role(), Role::TextLo);
}

#[test]
fn with_no_cursor_or_one_on_the_remainder_the_first_real_tile_is_the_tab_stop() {
    let mut off = bench(halves(), None);
    off.tab();
    assert_eq!(off.focused(), Some(key("left")));
    let mut tiles = halves();
    tiles[1].remainder = true;
    let mut on_rest = bench(tiles, Some(1));
    on_rest.tab();
    assert_eq!(on_rest.focused(), Some(key("left")));
}

#[test]
fn a_rect_that_is_not_finite_is_placed_at_the_origin() {
    let mut tiles = halves();
    tiles[0].rect = Rect {
        x: f32::NAN,
        y: -3.0,
        w: 0.5,
        h: 1.0,
    };
    let b = bench(tiles, None);
    let field = b.rect(part(map(), "field"));
    let left = b.rect(key("left"));
    assert_eq!((left.x - field.x, left.y - field.y), (0.0, 0.0));
}

#[test]
fn a_tile_is_concentric_with_the_panel() {
    let b = bench(halves(), None);
    let expected = celestina_paint::Theme::dark().radius_lg - 8.0;
    match parts(b.view_of(key("left")).expect("tile"))[0].shape {
        DrawShape::Plate { radius } => assert_eq!(radius, expected),
        ref other => panic!("not a plate: {other:?}"),
    }
}
