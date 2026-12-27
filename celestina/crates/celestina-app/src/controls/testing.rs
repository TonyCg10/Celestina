//! What a view's tests share, for this crate's own and for an application's
//! (feature `test-support`): a fixed-advance measure and the lookups over a
//! laid-out tree or a view.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_ui::{Key, Tree, View, ViewKind};

#[cfg(feature = "test-support")]
pub mod fit;

#[cfg(test)]
pub(crate) use super::bench::*;

/// 7 px per char on one line 16 px tall, whatever the style.
pub fn measure(text: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * text.chars().count() as f32, 16.0)
}

/// `view` applied to a fresh dark tree and laid out in `size` with
/// [`measure`].
pub fn laid_out(view: View, size: (f32, f32)) -> Tree {
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(view, Instant::now());
    tree.layout_measured(size, measure);
    tree
}

/// The rect of the node keyed `key`; the test fails when there is none.
#[track_caller]
pub fn rect_of(tree: &Tree, key: Key) -> Rect {
    let id = tree.node_by_key(key);
    assert!(id.is_some(), "no node keyed {key:?}");
    tree.rect(id.unwrap_or_default())
}

/// Appends every text of `view` to `out`, in paint order.
pub fn texts(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        texts(child, out);
    }
}

/// The label of the node keyed `key` in `view`, if it has one.
pub fn label_in(view: &View, key: Key) -> Option<String> {
    if view.key == key {
        return view.label.as_ref().map(|l| l.as_str().to_owned());
    }
    view.children.iter().find_map(|child| label_in(child, key))
}

/// Fails for any text of `view`, laid out `width` px wide, that [`measure`]
/// finds wider than its node or running past the right edge of an ancestor
/// (a flex item keeps its text's width and overflows, so the paint is cut
/// there). A text whose key is in `ellipsis` is cut on purpose and passes.
/// The message names the node's key and its text. Texts that share a key (a
/// control's inner label) are checked each on its own node.
#[track_caller]
pub fn assert_no_cut_labels(mut view: View, width: f32, ellipsis: &[Key]) {
    let mut found = Vec::new();
    collect_texts(&mut view, &mut found);
    let tree = laid_out(view, (width, 100_000.0));
    for (probe, key, text, style, max_width) in found {
        if ellipsis.contains(&key) {
            continue;
        }
        let Some(id) = tree.node_by_key(probe) else {
            continue;
        };
        let (wanted, _) = measure(&text, &style, max_width);
        let rect = tree.rect(id);
        let mut limit = rect.x + rect.w;
        let mut up = tree.parent_of(id);
        while let Some(parent) = up {
            let outer = tree.rect(parent);
            limit = limit.min(outer.x + outer.w);
            up = tree.parent_of(parent);
        }
        let room = limit - rect.x;
        assert!(
            wanted <= room + 0.5,
            "text cut at {width} px: node {key:?} shows {text:?}, {wanted} px wide with {room} px of room"
        );
    }
}

/// A text's probe key (unique in the view), its own key, its words, style and width.
type FoundText = (Key, Key, String, TextStyle, Option<f32>);

/// Gives every text a key of its own so the layout can be asked about each one.
fn collect_texts(view: &mut View, out: &mut Vec<FoundText>) {
    if let ViewKind::Text {
        text,
        style,
        max_width,
        ..
    } = &view.kind
    {
        let probe = Key::indexed("cut-check", out.len() as u64);
        out.push((probe, view.key, text.clone(), *style, *max_width));
        view.key = probe;
    }
    let children = view.children.iter_mut();
    children.for_each(|child| collect_texts(child, out));
}

#[cfg(test)]
mod cut_tests {
    use celestina_paint::{Role, Weight};
    use celestina_ui::view;

    use super::*;

    fn style() -> TextStyle {
        TextStyle {
            size: 14.0,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        }
    }

    fn line(text: &str) -> View {
        view::row(Key::named("line"))
            .width(100.0)
            .child(view::text(Key::named("t"), text, style()))
    }

    #[test]
    fn a_text_that_fits_passes() {
        assert_no_cut_labels(line("short"), 100.0, &[]);
    }

    #[test]
    #[should_panic(expected = "this text is far too long")]
    fn a_text_that_does_not_fit_fails() {
        assert_no_cut_labels(line("this text is far too long"), 100.0, &[]);
    }

    #[test]
    fn a_text_marked_ellipsis_passes() {
        assert_no_cut_labels(line("this text is far too long"), 100.0, &[Key::named("t")]);
    }
}
