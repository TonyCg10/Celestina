//! What a view's tests share, for this crate's own and for an application's
//! (feature `test-support`): a fixed-advance measure and the lookups over a
//! laid-out tree or a view.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_ui::{Key, Tree, View, ViewKind};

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
