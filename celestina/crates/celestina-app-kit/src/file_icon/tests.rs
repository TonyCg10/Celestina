//! Tests of the filled icons: folder parts, washes, ink and the shape table.

use celestina_paint::Seg;

use super::*;

const BLUE: Rgba = Rgba {
    r: 0x5a,
    g: 0x7f,
    b: 0xb0,
    a: 1.0,
};

fn bounds(path: &ShapePath) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut at = |p: (f32, f32)| {
        b = (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1));
    };
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) | Seg::Line(x, y) => at((x, y)),
            Seg::Cubic { to, .. } => at(to),
            Seg::Close => {}
        }
    }
    b
}

fn near(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn folder_parts_follow_the_tokens() {
    let g = folder_geometry(100.0);
    let (x0, y0, x1, y1) = bounds(&g.back);
    assert!(near(x0, 6.0, 1e-3) && near(x1, 94.0, 1e-3));
    assert!(near(y0, 12.0, 1e-3) && near(y1, 88.0, 1e-3));
    assert!(near(g.tab.x + g.tab.w, 6.0 + 88.0 * 0.52, 1e-3));
    assert!(near(g.tab.y, 12.0, 1e-3) && near(g.tab.y + g.tab.h, 26.0, 1e-3));
    let (fx0, fy0, fx1, fy1) = bounds(&g.front);
    assert!(near(fx0, 6.0, 1e-3) && near(fx1, 94.0, 1e-3));
    assert!(near(fy0, 42.0, 1e-3) && near(fy1, 88.0, 1e-3));
    let sheet = bounds(&g.sheet.unwrap_or_default());
    assert!(near(sheet.1, 31.0, 1e-3) && near(sheet.0, 12.0, 1e-3));
    // The emblem is 40 px, centred in the pocket.
    assert!(near(g.emblem.w, 40.0, 1e-3) && near(g.emblem.x, 30.0, 1e-3));
    assert!(near(g.emblem.y, 42.0 + (46.0 - 40.0) / 2.0, 1e-3));
}

#[test]
fn sheet_only_from_20_px() {
    assert!(folder_geometry(19.9).sheet.is_none());
    assert!(folder_geometry(20.0).sheet.is_some());
}

#[test]
fn gradient_lifts_and_turns_the_tone() {
    let (l, c, h) = oklch(BLUE);
    let (top, bottom) = gradient(BLUE);
    let (tl, tc, th) = oklch(top);
    let (bl, bc, bh) = oklch(bottom);
    assert!(near(tl, l + 0.05, 0.01) && near(bl, l - 0.05, 0.01));
    assert!(tc < c && bc > c);
    assert!(near(th, h - 5.0, 2.0) && near(bh, h + 5.0, 2.0));
    assert_eq!((top.a, bottom.a), (1.0, 1.0));
    let (bdl, _, bdh) = oklch(backdrop(BLUE));
    assert!(near(bdl, l - 0.13, 0.01) && near(bdh, h, 2.0));
}

#[test]
fn out_of_gamut_tones_reduce_chroma() {
    let c = from_oklch(0.9, 0.35, 140.0, 0.5);
    let (l, chroma, h) = oklch(c);
    assert!(chroma < 0.35 && chroma > 0.05, "chroma {chroma}");
    assert!(near(l, 0.9, 0.02) && near(h, 140.0, 3.0));
    assert_eq!(c.a, 0.5);
}

#[test]
fn emblem_ink_flips_at_the_threshold() {
    let dark = Rgba {
        r: 0x20,
        g: 0x3a,
        b: 0x70,
        a: 1.0,
    };
    assert_eq!(emblem_ink(dark), icon::SHEET);
    let light = Rgba {
        r: 0xf0,
        g: 0xd0,
        b: 0x70,
        a: 1.0,
    };
    let ink = emblem_ink(light);
    assert!(near(oklch(ink).0, 0.26, 0.02), "{ink:?}");
    // Right at the edge: a pocket at the threshold keeps the sheet.
    let (l, c, h) = oklch(gradient(BLUE).1);
    assert!(l <= 0.62, "fixture pocket {l}");
    let edge = from_oklch(0.62 + 0.05, c, h, 1.0);
    assert_ne!(emblem_ink(edge), icon::SHEET);
}

#[test]
fn every_shape_parses() {
    assert_eq!(FileShape::ALL.len(), 32);
    for shape in FileShape::ALL {
        assert_eq!(FileShape::from_name(shape.name()), Some(shape));
        assert!(!shape.paths().is_empty(), "{shape:?}");
        for d in shape.paths() {
            let path = parse_path(d).unwrap_or_default();
            assert!(!path.is_empty(), "{shape:?} {d}");
            let (x0, y0, x1, y1) = bounds(&path);
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= SHAPE_BOX && y1 <= SHAPE_BOX);
            assert_eq!(path.segs().last(), Some(&Seg::Close));
        }
    }
    assert!(parse_path("M 1 2 Q 3 4").is_none());
    assert!(parse_path("M 1").is_none());
}

fn draw_parts(view: &celestina_ui::View) -> Vec<celestina_ui::DrawPart> {
    match &view.kind {
        celestina_ui::ViewKind::Draw { parts, .. } => parts.clone(),
        other => panic!("not a drawing: {other:?}"),
    }
}

#[test]
fn file_icon_draws_a_folder_tile() {
    use celestina_ui::{DrawShape, Key};
    let view = file_icon(
        Key::named("f"),
        &Glyph::Folder {
            tone: BLUE,
            emblem: Some("star"),
        },
        64.0,
    );
    let parts = draw_parts(&view);
    // Back, sheet, then the pocket's gradient.
    assert_eq!(parts.len(), 3);
    assert!(matches!(parts[0].shape, DrawShape::Area { .. }));
    assert!(matches!(
        parts[2].shape,
        DrawShape::Gradient {
            even_odd: false,
            ..
        }
    ));
    assert!(parts.iter().all(|p| p.ink.literal.is_some()));
    assert_eq!(view.children.len(), 1, "the emblem");
    // Under the sheet's size there is no sheet.
    let small = file_icon(
        Key::named("s"),
        &Glyph::Folder {
            tone: BLUE,
            emblem: None,
        },
        16.0,
    );
    assert_eq!(draw_parts(&small).len(), 2);
    assert!(small.children.is_empty());
}

#[test]
fn a_file_icon_is_filled_even_odd() {
    use celestina_ui::{DrawShape, Key};
    let shape = FileShape::ALL[0];
    let view = file_icon(Key::named("d"), &Glyph::File { shape, tone: BLUE }, 32.0);
    let parts = draw_parts(&view);
    assert!(!parts.is_empty());
    assert!(parts.iter().all(|p| matches!(
        p.shape,
        DrawShape::Gradient { even_odd: true, .. } | DrawShape::EvenOdd { .. }
    )));
}
