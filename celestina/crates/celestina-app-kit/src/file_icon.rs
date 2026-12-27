//! Filled folder and file icons (SID-RUST-1): the folder's parts, the Phosphor
//! shapes, and the OKLCH washes of `CelestinaFolderIcon.qml` / `CelestinaTheme.qml`.
#![forbid(unsafe_code)]

use celestina_paint::{Seg, ShapePath, KAPPA};
use celestina_tokens::generated::{icon, Rgba};
use celestina_wayland::Rect;

mod control;
mod shapes;
pub use control::file_icon;
pub use shapes::FileShape;

/// The grid every [`FileShape`] path is written on.
pub const SHAPE_BOX: f32 = 256.0;
/// The smallest side that shows the folder's sheet; under it the sheet is a
/// one-px streak. The preview's and the Qt consumers' rule.
pub const SHEET_MIN_SIZE: f32 = 20.0;
/// The emblem's side as a fraction of the folder's.
pub const EMBLEM_SCALE: f32 = 0.4;

/// The bisection steps that cut a chroma to the gamut.
const GAMUT_STEPS: usize = 12;
/// How far a channel may overshoot 0..1 and still count as inside the gamut.
const GAMUT_SLACK: f32 = 0.002;

/// What an icon of the file manager shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Glyph {
    /// A folder, with the semantic icon of its emblem if it has one.
    Folder {
        tone: Rgba,
        emblem: Option<&'static str>,
    },
    File {
        shape: FileShape,
        tone: Rgba,
    },
}

/// The parts of a folder at one size, in logical px from its top left.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderParts {
    /// The silhouette: tab, shoulder and body in one outline.
    pub back: ShapePath,
    /// The tab's extent, in the back's outline.
    pub tab: Rect,
    /// The sheet that peeks out; `None` under [`SHEET_MIN_SIZE`].
    pub sheet: Option<ShapePath>,
    /// The front pocket, where the gradient lives.
    pub front: ShapePath,
    /// The square the emblem is centred in and sized by.
    pub emblem: Rect,
}

/// One filled piece of an icon: the path and how it is filled.
#[derive(Clone, Debug, PartialEq)]
pub struct IconPart {
    pub path: ShapePath,
    pub fill: Fill,
}

/// The paint of an [`IconPart`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    Flat(Rgba),
    /// Top to bottom between the two y of the part's own box (logical px).
    Vertical {
        top: Rgba,
        bottom: Rgba,
        y0: f32,
        y1: f32,
    },
}

/// The pieces of `glyph` at `size`, back to front, and the emblem (name,
/// square, ink) a folder carries. File shapes are filled even-odd by the
/// source: a hole is a sub-path wound the other way.
pub fn parts(glyph: &Glyph, size: f32) -> (Vec<IconPart>, Option<(&'static str, Rect, Rgba)>) {
    match glyph {
        Glyph::Folder { tone, emblem } => {
            let geo = folder_geometry(size);
            let (top, bottom) = gradient(*tone);
            let back_tone = backdrop(*tone);
            let mut out = vec![IconPart {
                path: geo.back,
                fill: Fill::Flat(back_tone),
            }];
            if let Some(sheet) = geo.sheet {
                out.push(IconPart {
                    path: sheet,
                    fill: Fill::Flat(sheet_tone(*tone)),
                });
            }
            out.push(IconPart {
                path: geo.front,
                fill: Fill::Vertical {
                    top,
                    bottom,
                    y0: size * POCKET_TOP,
                    y1: size * EDGE_BOTTOM,
                },
            });
            let emblem = emblem.map(|name| (name, geo.emblem, emblem_ink(*tone)));
            (out, emblem)
        }
        Glyph::File { shape, tone } => {
            let (top, bottom) = gradient(*tone);
            let k = size / SHAPE_BOX;
            let out = shape
                .paths()
                .iter()
                .filter_map(|d| parse_path(d))
                .map(|path| IconPart {
                    path: scaled(&path, k),
                    fill: Fill::Vertical {
                        top,
                        bottom,
                        y0: 0.0,
                        y1: size,
                    },
                })
                .collect();
            (out, None)
        }
    }
}

// Folder anatomy, fractions of the side (`CelestinaFolderIcon.qml`).
const INSET: f32 = 0.06;
const TAB_TOP: f32 = 0.12;
const BODY_TOP: f32 = 0.26;
const SHEET_TOP: f32 = 0.31;
const POCKET_TOP: f32 = 0.42;
const EDGE_BOTTOM: f32 = 0.88;

/// The folder's parts at `size` px a side.
pub fn folder_geometry(size: f32) -> FolderParts {
    let s = size;
    let (left, right) = (s * INSET, s - s * INSET);
    let (tab_top, body_top) = (s * TAB_TOP, s * BODY_TOP);
    let (sheet_top, pocket_top, bottom) = (s * SHEET_TOP, s * POCKET_TOP, s * EDGE_BOTTOM);
    let r = s * icon::FOLDER_CORNER;
    let tab_right = left + (right - left) * icon::FOLDER_TAB;
    let run = s * icon::FOLDER_SHOULDER;

    let mut back = ShapePath::new();
    back.move_to(left, tab_top + r);
    quarter(
        &mut back,
        (left + r, tab_top + r),
        (left, tab_top + r),
        (left + r, tab_top),
    );
    back.line_to(tab_right - run, tab_top);
    back.cubic_to(
        (tab_right - run * 0.25, tab_top),
        (tab_right - run * 0.75, body_top),
        (tab_right, body_top),
    );
    back.line_to(right - r, body_top);
    quarter(
        &mut back,
        (right - r, body_top + r),
        (right - r, body_top),
        (right, body_top + r),
    );
    back.line_to(right, bottom - r);
    quarter(
        &mut back,
        (right - r, bottom - r),
        (right, bottom - r),
        (right - r, bottom),
    );
    back.line_to(left + r, bottom);
    quarter(
        &mut back,
        (left + r, bottom - r),
        (left + r, bottom),
        (left, bottom - r),
    );
    back.close();

    let sheet = (size >= SHEET_MIN_SIZE).then(|| {
        let x = left + s * 0.06;
        let w = (right - left) - s * 0.12;
        let h = pocket_top - sheet_top + s * 0.06;
        rect_corners(
            Rect {
                x,
                y: sheet_top,
                w,
                h,
            },
            [r * 0.55, r * 0.55, 0.0, 0.0],
        )
    });
    let front = rect_corners(
        Rect {
            x: left,
            y: pocket_top,
            w: right - left,
            h: bottom - pocket_top,
        },
        [r * 0.35, r * 0.35, r, r],
    );
    let em = (s * EMBLEM_SCALE).round();
    FolderParts {
        back,
        tab: Rect {
            x: left,
            y: tab_top,
            w: tab_right - left,
            h: body_top - tab_top,
        },
        sheet,
        front,
        emblem: Rect {
            x: left + (right - left - em) / 2.0,
            y: pocket_top + (bottom - pocket_top - em) / 2.0,
            w: em,
            h: em,
        },
    }
}

/// A quarter circle about `centre` from `from` to `to` (both a radius away,
/// a quarter turn apart) as one cubic.
fn quarter(path: &mut ShapePath, centre: (f32, f32), from: (f32, f32), to: (f32, f32)) {
    let (a, b) = (
        (from.0 - centre.0, from.1 - centre.1),
        (to.0 - centre.0, to.1 - centre.1),
    );
    path.cubic_to(
        (from.0 + b.0 * KAPPA, from.1 + b.1 * KAPPA),
        (to.0 + a.0 * KAPPA, to.1 + a.1 * KAPPA),
        to,
    );
}

/// A clockwise rectangle with its own radius at each corner, in the order
/// top left, top right, bottom right, bottom left.
fn rect_corners(rect: Rect, radii: [f32; 4]) -> ShapePath {
    let Rect { x, y, w, h } = rect;
    let (right, bottom) = (x + w, y + h);
    let [tl, tr, br, bl] = radii.map(|r| r.clamp(0.0, w.min(h) / 2.0));
    let mut p = ShapePath::new();
    p.move_to(x + tl, y);
    p.line_to(right - tr, y);
    if tr > 0.0 {
        quarter(
            &mut p,
            (right - tr, y + tr),
            (right - tr, y),
            (right, y + tr),
        );
    }
    p.line_to(right, bottom - br);
    if br > 0.0 {
        quarter(
            &mut p,
            (right - br, bottom - br),
            (right, bottom - br),
            (right - br, bottom),
        );
    }
    p.line_to(x + bl, bottom);
    if bl > 0.0 {
        quarter(
            &mut p,
            (x + bl, bottom - bl),
            (x + bl, bottom),
            (x, bottom - bl),
        );
    }
    p.line_to(x, y + tl);
    if tl > 0.0 {
        quarter(&mut p, (x + tl, y + tl), (x, y + tl), (x + tl, y));
    }
    p.close();
    p
}

/// `path` with every coordinate times `k`.
fn scaled(path: &ShapePath, k: f32) -> ShapePath {
    let mut out = ShapePath::new();
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => out.move_to(x * k, y * k),
            Seg::Line(x, y) => out.line_to(x * k, y * k),
            Seg::Cubic { c1, c2, to } => out.cubic_to(
                (c1.0 * k, c1.1 * k),
                (c2.0 * k, c2.1 * k),
                (to.0 * k, to.1 * k),
            ),
            Seg::Close => out.close(),
        }
    }
    out
}

/// Parses SVG path data made of absolute `M`, `L`, `C` and `Z` commands, the
/// only ones the catalogue uses; a sub-path left open is closed at the next
/// `M` and at the end. `None` on any other command or a short operand list.
pub fn parse_path(data: &str) -> Option<ShapePath> {
    let mut out = ShapePath::new();
    let mut tokens = data.split_whitespace();
    let mut open = false;
    while let Some(cmd) = tokens.next() {
        match cmd {
            "M" => {
                if open {
                    out.close();
                }
                out.move_to(num(&mut tokens)?, num(&mut tokens)?);
                open = true;
            }
            "L" if open => out.line_to(num(&mut tokens)?, num(&mut tokens)?),
            "C" if open => {
                let c1 = (num(&mut tokens)?, num(&mut tokens)?);
                let c2 = (num(&mut tokens)?, num(&mut tokens)?);
                out.cubic_to(c1, c2, (num(&mut tokens)?, num(&mut tokens)?));
            }
            "Z" if open => {
                out.close();
                open = false;
            }
            _ => return None,
        }
    }
    if open {
        out.close();
    }
    (!out.is_empty()).then_some(out)
}

fn num(tokens: &mut std::str::SplitWhitespace<'_>) -> Option<f32> {
    tokens.next()?.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// The two stops of the pocket's (and a file's) gradient: the tone lifted and
/// turned one way, then dropped, turned the other way and a little richer.
pub fn gradient(tone: Rgba) -> (Rgba, Rgba) {
    let (l, c, h) = oklch(tone);
    let top = from_oklch(
        (l + icon::GRADIENT_LIFT).min(1.0),
        c * (1.0 - icon::GRADIENT_CHROMA * 0.5),
        (h - icon::GRADIENT_TURN + 360.0) % 360.0,
        tone.a,
    );
    let bottom = from_oklch(
        (l - icon::GRADIENT_DROP).max(0.0),
        c * (1.0 + icon::GRADIENT_CHROMA),
        (h + icon::GRADIENT_TURN) % 360.0,
        tone.a,
    );
    (top, bottom)
}

/// The folder's back: the tone settled darker, hue kept.
pub fn backdrop(tone: Rgba) -> Rgba {
    let (l, c, h) = oklch(tone);
    from_oklch(
        (l - icon::BACKDROP_DROP).max(0.0),
        c * (1.0 + icon::GRADIENT_CHROMA * 0.5),
        h,
        tone.a,
    )
}

/// The ink on `ground`: the warm sheet while the ground is at or under the
/// threshold lightness, else a deep ink of the ground's hue.
fn ink_on(ground: Rgba, alpha: f32) -> Rgba {
    let (l, c, h) = oklch(ground);
    if l <= icon::EMBLEM_INK_THRESHOLD {
        // style: allow an OKLCH conversion result, not a chosen colour
        Rgba {
            a: alpha,
            ..icon::SHEET
        }
    } else {
        from_oklch(icon::EMBLEM_INK_LIGHTNESS, c * 0.85, h, alpha)
    }
}

/// The emblem's ink: pairs with the pocket it sits on.
pub fn emblem_ink(tone: Rgba) -> Rgba {
    ink_on(gradient(tone).1, tone.a)
}

/// The sheet's tone: the same rule against the folder's back.
pub fn sheet_tone(tone: Rgba) -> Rgba {
    ink_on(backdrop(tone), tone.a)
}

fn lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Lightness, chroma and hue (degrees) of `c` in OKLCH.
pub fn oklch(c: Rgba) -> (f32, f32, f32) {
    let [r, g, b] = [c.r, c.g, c.b].map(|v| lin(f32::from(v) / 255.0));
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let big_l = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (
        big_l,
        a.hypot(bb),
        bb.atan2(a).to_degrees().rem_euclid(360.0),
    )
}

fn channels(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let lc = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let mc = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let sc = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        gamma(4.076_741_7 * lc - 3.307_711_6 * mc + 0.230_969_94 * sc),
        gamma(-1.268_438 * lc + 2.609_757_4 * mc - 0.341_319_4 * sc),
        gamma(-0.004_196_086_3 * lc - 0.703_418_6 * mc + 1.707_614_7 * sc),
    ]
}

fn fits(ch: [f32; 3]) -> bool {
    ch.iter()
        .all(|v| (-GAMUT_SLACK..=1.0 + GAMUT_SLACK).contains(v))
}

/// An sRGB colour from OKLCH; a chroma outside the gamut is cut by bisection
/// with lightness and hue kept.
pub fn from_oklch(l: f32, c: f32, h: f32, alpha: f32) -> Rgba {
    let mut ch = channels(l, c, h);
    if !fits(ch) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..GAMUT_STEPS {
            let mid = (lo + hi) / 2.0;
            if fits(channels(l, mid, h)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ch = channels(l, lo, h);
    }
    let [r, g, b] = ch.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    // style: allow an OKLCH conversion result, not a chosen colour
    Rgba { r, g, b, a: alpha }
}

#[cfg(test)]
mod tests;
