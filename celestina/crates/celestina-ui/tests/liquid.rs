//! A `View::liquid` box painted by the tree on a headless context: what lies
//! under it shows dimmed by the glass. Skipped where there is no GPU.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{default_font_dirs, Painter, Role, TextStyle, TextSystem, Theme};
use celestina_ui::{view, Key, Tree};
use celestina_wayland::egl::Egl;

const SIZE: (u32, u32) = (200, 120);

#[test]
fn a_liquid_box_shows_what_is_under_it_dimmed() {
    let egl = match Egl::headless() {
        Ok(egl) => egl,
        Err(err) => {
            eprintln!("skipped: no headless EGL (no GPU?): {err}");
            return;
        }
    };
    let fonts = TextSystem::new(&default_font_dirs()).expect("the fonts");
    let mut painter =
        Painter::new(&|name| egl.proc_address(name), Theme::dark(), fonts).expect("a painter");
    painter.begin((SIZE.0 as f32, SIZE.1 as f32), 1.0, false);
    painter.end();
    let now = Instant::now();
    let mut tree = Tree::new(false, &Theme::dark());
    // A near white page with a glass capsule over it.
    tree.apply(
        view::col(Key::named("page"))
            .size(SIZE.0 as f32, SIZE.1 as f32)
            .fill(Role::TextHi)
            .child(
                view::col(Key::named("glass"))
                    .size(160.0, 60.0)
                    .radius(30.0)
                    .liquid()
                    .absolute(20.0, 20.0),
            ),
        now,
    );
    tree.layout_measured(
        (SIZE.0 as f32, SIZE.1 as f32),
        |_: &str, _: &TextStyle, _: Option<f32>| (0.0, 0.0),
    );
    let picture = painter
        .render_offscreen(SIZE, |p| tree.paint(p, now))
        .expect("a picture");
    let red = picture.rgba[((50 * SIZE.0 + 100) * 4) as usize];
    // The knee brings the page's 247 down to about 107.
    assert!((100..=112).contains(&red), "{red}");
}
