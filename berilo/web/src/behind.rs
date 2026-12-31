//! The page sunk behind what floats over it (Glance, finder): blurred, shrunk, rounded and dimmed.

use celestina_app::{Glide, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, Key, View};

use crate::{layer, stack};

/// All the way down (spec, section 2).
const BLUR: f32 = 10.0;
const SCALE: f32 = 0.95;
const RADIUS: f32 = 20.0;
const DIM: f32 = 0.45;

/// How far down the page is, 0 to 1, travelling there while something floats
/// over it (`open`); at once under reduced motion.
///
/// Read it in every frame: a track first read when already open does not travel.
pub fn at(open: bool, cx: &ViewCx<'_>) -> f32 {
    let glide = Glide::standard(cx.theme.motion.normal_time());
    cx.glide(Key::named("behind"), 0, f32::from(u8::from(open)), glide)
}

/// `page` sunk by `at`. The blur ends at the returned node's first child: what
/// floats over the page is its sibling, never its child, else it blurs too.
///
/// The nodes are there at 0 as well, so the page keeps what it holds (a typed
/// field) when something opens over it.
pub fn view(page: View, at: f32, cx: &ViewCx<'_>) -> View {
    let at = at.clamp(0.0, 1.0);
    let mut sunk = view::row(Key::named("behind-page"))
        .radius(RADIUS * at)
        .blur_now(BLUR * at)
        .zoom(1.0 - (1.0 - SCALE) * at)
        .child(page);
    if at > 0.0 {
        sunk = sunk.clip();
    }
    let dim = (at > 0.0).then(|| {
        // The scrim is the theme's black; its own alpha is scaled out.
        let opacity = DIM * at / cx.theme.color(Role::Scrim).3;
        let dim = view::row(Key::named("behind-dim"))
            .fill(Role::Scrim)
            .opacity_now(opacity)
            .at_once();
        layer(dim)
    });
    stack(Key::named("behind"))
        .grow()
        .child(layer(sunk))
        .children(dim)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{controls::testing::laid_out, ControlSurface, SurfaceLook};
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    const SIZE: (f32, f32) = (900.0, 700.0);

    /// Two frames on one surface: nothing over the page, then something.
    fn opening(reduced_motion: bool) -> [f32; 2] {
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        let surface = ControlSurface::new();
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion,
        };
        let now = Instant::now();
        [false, true].map(|open| {
            let mut read = 0.0;
            surface.build(&look, &tree, now, |cx| {
                read = at(open, cx);
                view::row(Key::named("root"))
            });
            read
        })
    }

    #[test]
    fn reduced_motion_lands_at_once() {
        assert_eq!(opening(true), [0.0, 1.0]);
        let [rest, first] = opening(false);
        assert_eq!(rest, 0.0);
        assert!(first < 0.5, "it travels: {first}");
    }

    #[test]
    fn the_blurred_page_holds_no_card() {
        let theme = Theme::dark();
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size: SIZE,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let shown = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            let page = view::row(Key::named("page-layers")).grow();
            let over = crate::glance::view(None, Vec::new(), cx);
            let area = view::raw_area(Key::named("page"))
                .size(SIZE.0, SIZE.1)
                .child(super::view(page, 1.0, cx));
            stack(Key::named("page-stack"))
                .size(SIZE.0, SIZE.1)
                .child(layer(area))
                .child(layer(over))
        });
        let tree = laid_out(shown, SIZE);
        let node = |key: Key| tree.node_by_key(key);
        assert!(node(Key::named("behind-page")).is_some());
        assert!(node(crate::glance::k_area()).is_some());
        for key in ["behind-page", "page-layers", "behind-dim"] {
            let rect = node(Key::named(key)).map(|id| tree.rect(id));
            let size = rect.map(|r| (r.w, r.h));
            assert_eq!(size, Some(SIZE), "{key} fills the page");
        }
        assert_eq!(blurred_keys(&tree), ["behind-page", "page-layers"]);
    }

    /// The names of the blurred node's subtree, from the ones that could be there.
    fn blurred_keys(tree: &Tree) -> Vec<&'static str> {
        let sunk = tree.node_by_key(Key::named("behind-page"));
        let inside = |key: Key| {
            let mut at = tree.node_by_key(key);
            while let Some(id) = at {
                if Some(id) == sunk {
                    return true;
                }
                at = tree.parent_of(id);
            }
            false
        };
        [
            ("behind-page", Key::named("behind-page")),
            ("page-layers", Key::named("page-layers")),
            ("behind-dim", Key::named("behind-dim")),
            ("glance-card", Key::named("glance-card")),
            ("glance-close", crate::glance::k_close()),
            ("glance-promote", crate::glance::k_promote()),
        ]
        .into_iter()
        .filter(|(_, key)| inside(*key))
        .map(|(name, _)| name)
        .collect()
    }
}
