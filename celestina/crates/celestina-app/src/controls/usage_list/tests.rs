//! The usage list's tests: rows, share bars, marks and the empty text on the bench.

use celestina_paint::{IconKey, Role};
use celestina_ui::TextFit::{self, End, Middle};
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

fn fill_of(b: &Bench<Stage>, name: &str) -> Option<Role> {
    match &b.view_of(Key::named(name)).expect("row").kind {
        ViewKind::Box { fill, .. } => *fill,
        other => panic!("not a box: {other:?}"),
    }
}

fn width_of(part: &DrawPart) -> f32 {
    match &part.shape {
        DrawShape::Fill { rect, .. } => rect.w,
        other => panic!("not a fill: {other:?}"),
    }
}

#[test]
fn a_row_draws_the_share_bar_in_its_tone() {
    let b = bench(vec![row("movies", 0.5, Tone::Violet)]);
    let parts = draw(&b, "movies", "bar");
    let (track, fill) = (&parts[0], &parts[1]);
    assert_eq!(fill.ink.role, Role::GlyphAccentViolet);
    assert_eq!(width_of(fill), width_of(track) / 2.0);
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
    assert_eq!(fill_of(&b, "a"), Some(Role::SelectedWash));
    assert_eq!(fill_of(&b, "b"), None);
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
    assert_eq!(fill_of(&b, "b"), Some(Role::SelectedWash));
    assert_eq!(fill_of(&b, "a"), None);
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
    let fill_w = |name: &str| width_of(&draw(&b, name, "bar")[1]);
    assert_eq!(fill_w("nan"), 0.0);
    assert_eq!(fill_w("big"), width_of(&draw(&b, "big", "bar")[0]));
    let under = b
        .view_of(part(Key::named("sliver"), "detail"))
        .expect("detail");
    assert_eq!(text_of(under), "<1 %");
}

#[test]
fn long_texts_stay_whole_and_are_cut_at_the_laid_out_width() {
    let name = "a-very-long-file-name-that-cannot-possibly-fit-the-row.tar.gz";
    let b = bench(vec![row(name, 0.5, Tone::Blue)]);
    let fits: [(_, TextFit); 3] = [("name", Middle), ("size", End), ("detail", End)];
    for (part_name, want) in fits {
        let key = part(Key::named(name), part_name);
        let (rect, plate) = (b.rect(key), b.rect(Key::named(name)));
        assert!(rect.w > 0.0 && rect.x + rect.w <= plate.x + plate.w);
        let kind = &b.view_of(key).expect("text").kind;
        assert!(
            matches!(kind, ViewKind::Text { fit, text, .. } if *fit == want
                && (part_name != "name" || text == name)),
            "{part_name}"
        );
    }
}
