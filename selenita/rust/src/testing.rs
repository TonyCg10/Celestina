//! What the window's tests share: the view built through the real control
//! surface at the preview's width, and the lookups the assertions use.

use std::time::Instant;

use celestina_app::{mode::Mode, App, ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::{Role, Theme};
use celestina_ui::{Key, Tree, UiEvent, View, ViewKind};

use crate::app::{Effect, Selenita};

/// A window as wide as the preview's.
pub const WIDE: (f32, f32) = (560.0, 620.0);

/// `build`'s view through the real control surface, at the preview's width.
pub fn surface_view(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WIDE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

pub fn window(app: &Selenita) -> View {
    surface_view(|cx| app.view(cx))
}

pub fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

/// The node keyed `key`; the test fails when there is none.
#[track_caller]
pub fn node(view: &View, key: Key) -> &View {
    let found = find(view, key);
    assert!(found.is_some(), "no node keyed {key:?}");
    found.unwrap_or(view)
}

pub fn texts(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        texts(child, out);
    }
}

pub fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

pub fn fill_of(view: &View) -> Option<Role> {
    match &view.kind {
        ViewKind::Box { fill, .. } => *fill,
        _ => None,
    }
}

pub fn label_of(view: &View) -> String {
    view.label
        .as_ref()
        .map(|label| label.as_str().to_owned())
        .unwrap_or_default()
}

pub fn app() -> Selenita {
    Selenita::new(Mode::Fake)
}

pub fn click(app: &mut Selenita, key: Key) -> Vec<Effect> {
    app.react_event(&UiEvent::Click(key))
}
