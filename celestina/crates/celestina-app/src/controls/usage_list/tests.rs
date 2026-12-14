//! The usage list's tests: rows, share bars, marks and the empty text on the bench.

use celestina_paint::{IconKey, Role};
use celestina_ui::{DrawPart, DrawShape, Key, UiEvent, View, ViewKind};

use super::*;
use crate::controls::testing::{Bench, Stage};

fn list_key() -> Key {
    Key::named("usage")
}
const SIZE: (f32, f32) = (420.0, 200.0);

fn row(name: &str, share: f32, tone: Tone) -> UsageRow {
    UsageRow {
        key: Key::named(name),
        icon: Some(IconKey::Semantic("folder")),
        name: name.to_owned(),
        detail: String::new(),
        size: "1,0 GiB".to_owned(),
        share,
        tone,
        marked: false,
    }
}

fn bench(rows: Vec<UsageRow>) -> Bench<Stage> {
    let state = ListState::new();
    Bench::new(Stage::new(move |cx| {
        usage_list(list_key(), &state, &rows, SIZE, "Empty folder", cx)
    }))
}

fn draw(b: &Bench<Stage>, row: &str, part_name: &str) -> Vec<DrawPart> {
    match &b
        .view_of(part(Key::named(row), part_name))
        .expect("part")
        .kind
    {
        ViewKind::Draw { parts, .. } => parts.clone(),
        other => panic!("not a drawing: {other:?}"),
    }
}

fn text_of(view: &View) -> &str {
    match &view.kind {
        ViewKind::Text { text, .. } => text,
        other => panic!("not a text: {other:?}"),
    }
}

#[test]
fn a_row_draws_the_share_bar_in_its_tone() {
    let b = bench(vec![row("movies", 0.5, Tone::Violet)]);
    let parts = draw(&b, "movies", "bar");
    let (track, fill) = (&parts[0], &parts[1]);
    assert_eq!(fill.ink.role, Role::GlyphAccentViolet);
    let wide = |p: &DrawPart| match &p.shape {
        DrawShape::Fill { rect, .. } => rect.w,
        other => panic!("not a fill: {other:?}"),
    };
    assert_eq!(wide(fill), wide(track) / 2.0);
}

#[test]
fn an_empty_list_shows_the_given_text() {
    let b = bench(Vec::new());
    let empty = b
        .view_of(part(list_key(), "empty"))
        .expect("the empty text");
    assert_eq!(text_of(empty), "Empty folder");
}

#[test]
fn a_marked_row_shows_the_mark() {
    let mut marked = row("a", 0.3, Tone::Blue);
    marked.marked = true;
    let b = bench(vec![marked, row("b", 0.2, Tone::Blue)]);
    let icon_of = |name: &str| match &b
        .view_of(part(Key::named(name), "icon"))
        .expect("icon")
        .kind
    {
        ViewKind::Icon { key, .. } => key.clone(),
        other => panic!("not an icon: {other:?}"),
    };
    assert_eq!(icon_of("a"), IconKey::Semantic("check"));
    assert_eq!(icon_of("b"), IconKey::Semantic("folder"));
    let fill = |name: &str| match &b.view_of(Key::named(name)).expect("row").kind {
        ViewKind::Box { fill, .. } => *fill,
        other => panic!("not a box: {other:?}"),
    };
    assert_eq!(fill("a"), Some(Role::SurfaceSelected));
    assert_eq!(fill("b"), None);
}

#[test]
fn the_palette_order_is_blue_violet_cyan_green_amber_coral() {
    assert_eq!(
        Tone::PALETTE,
        [
            Tone::Blue,
            Tone::Violet,
            Tone::Cyan,
            Tone::Green,
            Tone::Amber,
            Tone::Coral
        ]
    );
}

#[test]
fn the_cursor_row_sits_on_the_selected_fill_and_a_click_reports_the_row() {
    let rows = vec![row("a", 0.3, Tone::Blue), row("b", 0.2, Tone::Cyan)];
    let state = {
        let mut s = ListState::new();
        s.set_cursor(Some(1));
        s
    };
    let mut b = Bench::new(Stage::new(move |cx| {
        usage_list(list_key(), &state, &rows, SIZE, "", cx)
    }));
    let fill = |name: &str| match &b.view_of(Key::named(name)).expect("row").kind {
        ViewKind::Box { fill, .. } => *fill,
        other => panic!("not a box: {other:?}"),
    };
    assert_eq!(fill("b"), Some(Role::SurfaceSelected));
    assert_eq!(fill("a"), None);
    b.click(Key::named("a"));
    assert!(b.events().contains(&UiEvent::Click(Key::named("a"))));
}

#[test]
fn a_share_that_is_not_a_number_or_beyond_the_range_is_clamped_and_a_sliver_reads_under_one() {
    let b = bench(vec![
        row("nan", f32::NAN, Tone::Blue),
        row("big", 3.0, Tone::Blue),
        row("sliver", 0.001, Tone::Blue),
    ]);
    let fill_w = |name: &str| match &draw(&b, name, "bar")[1].shape {
        DrawShape::Fill { rect, .. } => rect.w,
        other => panic!("not a fill: {other:?}"),
    };
    let track_w = match &draw(&b, "big", "bar")[0].shape {
        DrawShape::Fill { rect, .. } => rect.w,
        other => panic!("not a fill: {other:?}"),
    };
    assert_eq!(fill_w("nan"), 0.0);
    assert_eq!(fill_w("big"), track_w);
    let under = b
        .view_of(part(Key::named("sliver"), "detail"))
        .expect("detail");
    assert_eq!(text_of(under), "<1 %");
}
