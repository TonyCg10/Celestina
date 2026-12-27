//! Tests of the text fits: wrap, line limit, end and middle elision, and
//! what an unchanged frame measures.
#![forbid(unsafe_code)]

use std::{cell::Cell, time::Instant};

use celestina_paint::{TextStyle, Theme};

use crate::{
    key::Key,
    testing::{body, id, system, AVAILABLE},
    tree::Tree,
    view::{self, View, ViewKind},
};

const WORDS: &str = "aaaa bbbb cccc ddddd";

/// 7 px per char and 16 px per line, breaking at spaces and inside a word
/// wider than the line.
fn wrapping(s: &str, _: &TextStyle, max: Option<f32>) -> (f32, f32) {
    let fits = max.map_or(usize::MAX, |w| ((w / 7.0) as usize).max(1));
    let (mut lines, mut line, mut widest) = (1, 0, 0);
    for word in s.split(' ') {
        let mut n = word.chars().count();
        if line > 0 && line + 1 + n > fits {
            lines += 1;
            line = 0;
        }
        while n > fits {
            widest = fits;
            lines += 1;
            n -= fits;
        }
        line += n + usize::from(line > 0);
        widest = widest.max(line);
    }
    (7.0 * widest as f32, 16.0 * lines as f32)
}

fn label(s: &str) -> View {
    view::text(Key::named("t"), s, body())
}

fn laid_out(root: View) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(root, Instant::now());
    tree.layout_measured(AVAILABLE, wrapping);
    tree
}

fn boxed(width: f32, child: View) -> View {
    view::row(Key::named("box")).width(width).child(child)
}

/// What is painted of the text node, and the width it wraps at.
fn shown(tree: &Tree) -> (String, Option<f32>) {
    let slot = tree.slot(id(tree, Key::named("t"))).expect("the text");
    let ViewKind::Text {
        text,
        max_width,
        fit,
        ..
    } = &slot.kind
    else {
        panic!("not a text");
    };
    let (text, wrap) = slot.text.painted(text, *fit, *max_width);
    (text.to_owned(), wrap)
}

fn size(tree: &Tree) -> (f32, f32) {
    let rect = tree.rect(id(tree, Key::named("t")));
    (rect.w, rect.h)
}

#[test]
fn wrapped_text_takes_the_width_it_is_given() {
    let tree = laid_out(boxed(70.0, label(WORDS).wrap()));
    let (w, h) = size(&tree);
    assert!(w <= 70.0, "{w}");
    assert_eq!(h, 32.0);
    assert_eq!(shown(&tree), (WORDS.to_owned(), Some(w)));
}

#[test]
fn wrapped_text_in_a_row_pushes_its_sibling_down() {
    let below = Key::named("below");
    let tree = laid_out(boxed(
        70.0,
        view::col(Key::named("col"))
            .child(label(WORDS).wrap())
            .child(view::col(below).size(10.0, 10.0)),
    ));
    assert_eq!(tree.rect(id(&tree, below)).y, 32.0);
}

#[test]
fn wrapped_text_shrinks_no_further_than_its_longest_word() {
    let tree = laid_out(boxed(14.0, label(WORDS).wrap()));
    assert_eq!(size(&tree).0, 35.0);
}

#[test]
fn end_elision_fits_the_node() {
    let tree = laid_out(boxed(70.0, label("abcdefghijklmnopqrst").elide()));
    assert_eq!(size(&tree), (70.0, 16.0));
    let (text, wrap) = shown(&tree);
    assert!(text.chars().count() <= 10 && text.ends_with('…'), "{text}");
    assert_eq!(wrap, None);
}

#[test]
fn an_elided_text_yields_its_width_to_a_fixed_sibling() {
    let mut icon = view::col(Key::named("icon")).size(30.0, 10.0);
    icon.style.flex_shrink = 0.0;
    let root = |width| boxed(width, label("abcdefghijklmnopqrst").elide()).child(icon.clone());
    assert_eq!(size(&laid_out(root(100.0))).0, 70.0);
    // With no room left it shows nothing instead of running over the icon.
    let tree = laid_out(root(30.0));
    assert_eq!((size(&tree).0, shown(&tree).0.as_str()), (0.0, ""));
}

#[test]
fn middle_elision_keeps_the_extension() {
    let tree = laid_out(boxed(98.0, label("informe-muy-largo.md").elide_middle()));
    let (text, _) = shown(&tree);
    assert!(text.ends_with(".md") && text.contains('…'), "{text}");
    assert!(text.chars().count() <= 14, "{text}");
}

#[test]
fn a_cut_text_shows_whole_again_with_room_and_keeps_its_full_text() {
    let mut tree = laid_out(boxed(70.0, label(WORDS).elide()));
    let node = id(&tree, Key::named("t"));
    assert!(matches!(
        tree.slot(node).map(|s| &s.kind),
        Some(ViewKind::Text { text, .. }) if text == WORDS
    ));
    tree.apply(boxed(300.0, label(WORDS).elide()), Instant::now());
    tree.layout_measured(AVAILABLE, wrapping);
    assert_eq!(shown(&tree).0, WORDS);
}

#[test]
fn max_lines_cuts_the_last_line() {
    let five = "aaaaaaaa bbbbbbbb cccccccc dddddddd eeeeeeee";
    let tree = laid_out(boxed(70.0, label(five).wrap_lines(2)));
    assert_eq!(size(&tree).1, 32.0);
    let (text, wrap) = shown(&tree);
    assert!(text.starts_with("aaaaaaaa bbbb") && text.ends_with('…'));
    assert_eq!(wrapping(&text, &body(), wrap).1, 32.0);
    // A text within its lines is left whole.
    let tree = laid_out(boxed(70.0, label(WORDS).wrap_lines(2)));
    assert_eq!(shown(&tree).0, WORDS);
}

#[test]
fn max_lines_with_a_middle_cut_keeps_the_extension() {
    let name = "informe-trimestral-de-verdad.odt";
    let tree = laid_out(boxed(70.0, label(name).wrap_lines_middle(2)));
    assert_eq!(size(&tree).1, 32.0);
    let (text, wrap) = shown(&tree);
    assert!(
        text.starts_with("informe") && text.ends_with(".odt"),
        "{text}"
    );
    assert!(text.contains('…'), "{text}");
    assert_eq!(wrapping(&text, &body(), wrap).1, 32.0);
    // A long extension outlasts its share of the cut.
    let tree = laid_out(boxed(
        70.0,
        label("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.gschema").wrap_lines_middle(1),
    ));
    assert!(shown(&tree).0.ends_with(".gschema"), "{}", shown(&tree).0);
    // A text within its lines is left whole.
    let tree = laid_out(boxed(70.0, label(WORDS).wrap_lines_middle(2)));
    assert_eq!(shown(&tree).0, WORDS);
}

#[test]
fn natural_text_is_unchanged() {
    let tree = laid_out(boxed(70.0, label(WORDS)));
    assert_eq!(size(&tree), (140.0, 16.0));
    let tree = laid_out(boxed(300.0, label(WORDS).max_width(70.0)));
    assert_eq!(size(&tree), (70.0, 32.0));
    assert_eq!(shown(&tree), (WORDS.to_owned(), Some(70.0)));
    // Held narrower than itself it still ends in the mark.
    let tree = laid_out(boxed(300.0, label(WORDS).width(70.0)));
    assert_eq!(size(&tree), (70.0, 16.0));
    assert!(shown(&tree).0.ends_with('…'));
}

#[test]
fn an_unchanged_frame_shapes_nothing() {
    let calls = Cell::new(0);
    let counting = |s: &str, st: &TextStyle, m: Option<f32>| {
        calls.set(calls.get() + 1);
        wrapping(s, st, m)
    };
    for text in [
        label(WORDS).width(70.0),
        label(WORDS).elide(),
        label(WORDS).elide_middle(),
        label(WORDS).wrap(),
        label(WORDS).wrap_lines(1),
        label(WORDS).wrap_lines_middle(1),
    ] {
        let root = |below: f32| {
            view::col(Key::named("root"))
                .width(70.0)
                .child(text.clone())
                .child(view::col(Key::named("below")).height(below))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(root(10.0), Instant::now());
        tree.layout_measured(AVAILABLE, counting);
        assert!(calls.replace(0) > 0);
        tree.apply(root(10.0), Instant::now());
        tree.layout_measured(AVAILABLE, counting);
        assert_eq!(calls.get(), 0, "the same view");
        // A relayout for something else asks nothing of the text either.
        tree.apply(root(20.0), Instant::now());
        tree.layout_measured(AVAILABLE, counting);
        assert_eq!(calls.get(), 0, "a sibling's change");
    }
}

#[test]
fn a_fit_change_lays_the_text_out_again() {
    let mut tree = laid_out(boxed(70.0, label(WORDS).elide()));
    tree.apply(boxed(70.0, label(WORDS).wrap()), Instant::now());
    tree.layout_measured(AVAILABLE, wrapping);
    assert_eq!(size(&tree).1, 32.0);
    assert_eq!(shown(&tree).0, WORDS);
}

/// The run painted breaks into the lines the measure counted, at a device
/// ratio whose widths are no whole logical pixels.
#[test]
fn the_painted_wrap_is_as_tall_as_the_box_with_real_text() {
    let mut text = system();
    let prose = "The file cannot be opened because another application is using it";
    for width in 60..160 {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(boxed(width as f32, label(prose).wrap()), Instant::now());
        tree.layout(AVAILABLE, &mut text, 1.3);
        let (shown, wrap) = shown(&tree);
        let painted = text.measure(&shown, &body(), wrap, 1.3).1;
        let height = size(&tree).1;
        assert!(
            (painted - height).abs() <= 1.0,
            "{width}: {painted} {height}"
        );
    }
}

#[test]
fn a_hidden_text_is_neither_measured_nor_cut() {
    let calls = Cell::new(0);
    let counting = |s: &str, st: &TextStyle, m: Option<f32>| {
        calls.set(calls.get() + 1);
        wrapping(s, st, m)
    };
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(
        boxed(70.0, label(WORDS).elide()).hidden(true),
        Instant::now(),
    );
    tree.layout_measured(AVAILABLE, counting);
    assert_eq!(calls.get(), 0);
    assert_eq!(shown(&tree).0, WORDS, "cut to no room");
}

#[test]
fn an_elided_text_with_line_breaks_shows_one_line() {
    for text in [
        label("aa\nbb\r\ncc").elide(),
        label("aa\nbb\r\ncc").elide_middle(),
    ] {
        let tree = laid_out(boxed(300.0, text));
        assert_eq!(shown(&tree).0, "aa bb cc");
    }
}
