//! `Painter::liquid_glass` drawn by a real GPU on a headless context: what
//! the knee shows of white, grey and black. Skipped where there is no GPU.
#![forbid(unsafe_code)]

use celestina_paint::{default_font_dirs, Color, Painter, Rect, TextSystem, Theme};
use celestina_wayland::egl::Egl;

const SIZE: (u32, u32) = (200, 120);
const GLASS: Rect = Rect {
    x: 20.0,
    y: 20.0,
    w: 160.0,
    h: 60.0,
};

fn whole() -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w: SIZE.0 as f32,
        h: SIZE.1 as f32,
    }
}

/// The red of the pixel at (`x`, `y`) of glass over a flat `grey`.
fn over(painter: &mut Painter, grey: u8, (x, y): (u32, u32)) -> u8 {
    let tone = Color(grey, grey, grey, 1.0);
    let picture = painter
        .render_offscreen(SIZE, |p| {
            p.fill_rounded(whole(), 0.0, tone);
            assert!(p.liquid_glass(GLASS, 30.0, &mut |p| p.fill_rounded(whole(), 0.0, tone)));
        })
        .expect("a picture");
    picture.rgba[((y * SIZE.0 + x) * 4) as usize]
}

#[test]
fn glass_dims_white_to_the_knee_and_leaves_black() {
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
    let centre = (100, 50);
    // 0.42 of white, 0.78·0.5 − 0.36·0.25 of the half grey, black as it was.
    for (grey, want) in [(255, 107), (128, 77), (0, 0)] {
        let got = over(&mut painter, grey, centre);
        assert!(got.abs_diff(want) <= 3, "{grey}: {got}, not {want}");
    }
    // Outside the shape there is only the shadow, which falls below.
    assert!(over(&mut painter, 255, (100, 2)) > 250);
    assert!(over(&mut painter, 255, (100, 90)) < 250);
}
