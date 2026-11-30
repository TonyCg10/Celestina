//! The baked picture of one window: fitted, opaque over a backing colour,
//! rounded, hairlined and wrapped in a transparent border.
//!
//! The shelf draws a minimized window's picture turned in perspective. The
//! texture it samples is made here, on the capture worker's thread, from the
//! hostile frame: the frame is validated first, the output size comes from the
//! fit and never from the announced numbers, and no pixel leaves through a
//! `Debug` form or a log line.

use std::fmt;

use super::{box_means, validate, Frame, PixelFormat, ThumbError, PREVIEW_MAX_SIDE};

/// The transparent texels around a baked picture, on every side.
pub const BAKE_BORDER: u32 = 2;

/// The largest size of `source`'s proportion that fits `within`, never larger
/// than `source`, each side at least 1 and at most [`PREVIEW_MAX_SIDE`]. The
/// side that binds takes the box's; the other is rounded to nearest. `None`
/// when any of the four numbers is zero.
#[must_use]
pub fn fit_size(source: (u32, u32), within: (u32, u32)) -> Option<(u32, u32)> {
    if source.0 == 0 || source.1 == 0 || within.0 == 0 || within.1 == 0 {
        return None;
    }
    let (sw, sh) = (u64::from(source.0), u64::from(source.1));
    let cap = u64::from(PREVIEW_MAX_SIDE);
    let bw = u64::from(within.0).min(sw).min(cap);
    let bh = u64::from(within.1).min(sh).min(cap);
    let (w, h) = if bw * sh <= bh * sw {
        (bw, ((sh * bw * 2 + sw) / (sw * 2)).clamp(1, bh))
    } else {
        (((sw * bh * 2 + sh) / (sh * 2)).clamp(1, bw), bh)
    };
    Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?))
}

/// How a picture is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BakeStyle {
    /// The opaque colour under the picture: red, green, blue.
    pub backing: [u8; 3],
    /// The inner hairline, straight red, green, blue, alpha.
    pub hairline: [u8; 4],
    /// The corner radius in texels; used clamped to half the shorter side.
    pub radius: u32,
}

/// A baked picture: straight RGBA8 rows, the picture in the middle and
/// [`BAKE_BORDER`] transparent texels around it.
#[derive(Clone, PartialEq, Eq)]
pub struct Baked {
    /// Width in texels, border included.
    pub width: u32,
    /// Height in texels, border included.
    pub height: u32,
    /// `width * height * 4` bytes: red, green, blue, alpha.
    pub rgba: Vec<u8>,
}

impl Baked {
    /// The picture's own size, without the border.
    #[must_use]
    pub fn content(&self) -> (u32, u32) {
        (
            self.width.saturating_sub(2 * BAKE_BORDER),
            self.height.saturating_sub(2 * BAKE_BORDER),
        )
    }
}

impl fmt::Debug for Baked {
    /// Size and length only: a window's pixels never reach a log line.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Baked")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("bytes", &self.rgba.len())
            .finish()
    }
}

/// The coverage, 0 to 1, of texel `(x, y)` by a rounded rectangle of `w` by
/// `h` texels and corner radius `r`: inside a corner square, `r - d + 0.5`
/// clamped, `d` being the distance from the corner circle's centre to the
/// texel's centre; elsewhere 1.
fn coverage(w: u32, h: u32, r: u32, x: u32, y: u32) -> f64 {
    let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    let cx = if x < r {
        f64::from(r)
    } else if x >= w.saturating_sub(r) {
        f64::from(w - r)
    } else {
        return 1.0;
    };
    let cy = if y < r {
        f64::from(r)
    } else if y >= h.saturating_sub(r) {
        f64::from(h - r)
    } else {
        return 1.0;
    };
    let d = (fx - cx).hypot(fy - cy);
    (f64::from(r) - d + 0.5).clamp(0.0, 1.0)
}

/// `value` rounded to nearest and clamped to a byte.
fn byte(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// The baked picture of `frame`, fitted inside `within` (see [`fit_size`]).
///
/// # Errors
/// As [`super::crop_scale`]; [`ThumbError::EmptyCrop`] when `within` has a
/// zero side.
pub fn bake(frame: &Frame<'_>, within: (u32, u32), style: &BakeStyle) -> Result<Baked, ThumbError> {
    validate(frame)?;
    let (w, h) = fit_size((frame.width, frame.height), within).ok_or(ThumbError::EmptyCrop)?;
    let mut means: Vec<[u8; 4]> = Vec::with_capacity(
        usize::try_from(u64::from(w) * u64::from(h)).map_err(|_| ThumbError::EmptyCrop)?,
    );
    box_means(
        frame,
        (0, 0, u64::from(frame.width), u64::from(frame.height)),
        (u64::from(w), u64::from(h)),
        &mut |px| means.push(px),
    )?;

    let r = style.radius.min(w.min(h) / 2);
    let [hr, hg, hb, ha] = style.hairline;
    let hairline = [hr, hg, hb];
    let strength = f64::from(ha) / 255.0;
    // Each picture texel, finished: straight R, G, B, A, row by row.
    let mut picture: Vec<[u8; 4]> = Vec::with_capacity(means.len());
    for (i, mean) in means.iter().enumerate() {
        let i = u32::try_from(i).map_err(|_| ThumbError::EmptyCrop)?;
        let (x, y) = (i % w, i / w);
        let alpha = match frame.format {
            PixelFormat::Argb8888 => u32::from(mean[3]),
            PixelFormat::Xrgb8888 => 255,
        };
        // Premultiplied over the backing: every texel is now opaque.
        let over = |src: u8, back: u8| -> u8 {
            let under = (u32::from(back) * (255 - alpha) + 127) / 255;
            u8::try_from((u32::from(src) + under).min(255)).unwrap_or(u8::MAX)
        };
        let colour = [
            over(mean[2], style.backing[0]),
            over(mean[1], style.backing[1]),
            over(mean[0], style.backing[2]),
        ];
        let outer = coverage(w, h, r, x, y);
        let on_edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
        let inner = if on_edge {
            0.0
        } else {
            coverage(w - 2, h - 2, r.saturating_sub(1), x - 1, y - 1)
        };
        let ring = (outer - inner).clamp(0.0, 1.0);
        let mut texel = [0u8, 0, 0, byte(outer * 255.0)];
        for ((out, c), line) in texel.iter_mut().zip(colour).zip(hairline) {
            *out = byte(f64::from(c) + (f64::from(line) - f64::from(c)) * ring * strength);
        }
        picture.push(texel);
    }

    let (ow, oh) = (w + 2 * BAKE_BORDER, h + 2 * BAKE_BORDER);
    let mut rgba = Vec::with_capacity(
        usize::try_from(u64::from(ow) * u64::from(oh) * 4).map_err(|_| ThumbError::EmptyCrop)?,
    );
    for oy in 0..oh {
        let py = oy.saturating_sub(BAKE_BORDER).min(h - 1);
        for ox in 0..ow {
            let px = ox.saturating_sub(BAKE_BORDER).min(w - 1);
            let inside = (BAKE_BORDER..BAKE_BORDER + w).contains(&ox)
                && (BAKE_BORDER..BAKE_BORDER + h).contains(&oy);
            let at = usize::try_from(py * w + px).map_err(|_| ThumbError::EmptyCrop)?;
            let mut texel = picture.get(at).copied().ok_or(ThumbError::EmptyCrop)?;
            if !inside {
                texel[3] = 0;
            }
            rgba.extend_from_slice(&texel);
        }
    }
    Ok(Baked {
        width: ow,
        height: oh,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: BakeStyle = BakeStyle {
        backing: [11, 12, 16],
        hairline: [255, 255, 255, 0],
        radius: 0,
    };

    /// Bytes B, G, R, A of a frame from `f(x, y)`, tightly packed.
    fn build(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut data = Vec::new();
        for y in 0..h {
            for x in 0..w {
                data.extend_from_slice(&f(x, y));
            }
        }
        data
    }

    fn frame(w: u32, h: u32, format: PixelFormat, data: &[u8]) -> Frame<'_> {
        Frame {
            width: w,
            height: h,
            stride: w * 4,
            format,
            data,
        }
    }

    fn at(baked: &Baked, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * baked.width + x) * 4) as usize;
        [
            baked.rgba[i],
            baked.rgba[i + 1],
            baked.rgba[i + 2],
            baked.rgba[i + 3],
        ]
    }

    #[test]
    fn fit_size_keeps_the_proportion_inside_the_box() {
        assert_eq!(fit_size((1884, 2040), (170, 115)), Some((106, 115)));
        assert_eq!(fit_size((1884, 2040), (424, 287)), Some((265, 287)));
        assert_eq!(fit_size((3840, 2160), (170, 115)), Some((170, 96)));
        assert_eq!(fit_size((100, 50), (170, 115)), Some((100, 50)));
        assert_eq!(fit_size((1, 1), (170, 115)), Some((1, 1)));
        assert_eq!(fit_size((8000, 10), (170, 115)), Some((170, 1)));
        assert_eq!(fit_size((5000, 5000), (4000, 4000)), Some((640, 640)));
        assert_eq!(fit_size((0, 5), (170, 115)), None);
        assert_eq!(fit_size((5, 5), (0, 115)), None);
        assert_eq!(fit_size((5, 5), (170, 0)), None);
    }

    #[test]
    fn the_bake_is_the_fitted_size_plus_the_border() {
        let data = build(8, 4, |_, _| [1, 2, 3, 255]);
        let f = frame(8, 4, PixelFormat::Argb8888, &data);
        let baked = bake(&f, (8, 4), &PLAIN).unwrap();
        assert_eq!((baked.width, baked.height), (12, 8));
        assert_eq!(baked.rgba.len(), 384);
        assert_eq!(baked.content(), (8, 4));
    }

    #[test]
    fn a_translucent_source_is_opaque_over_the_backing() {
        let data = build(4, 4, |_, _| [0, 0, 120, 128]);
        let f = frame(4, 4, PixelFormat::Argb8888, &data);
        let baked = bake(&f, (4, 4), &PLAIN).unwrap();
        assert_eq!(at(&baked, 3, 3), [125, 6, 8, 255]);
    }

    #[test]
    fn xrgb_ignores_the_padding_byte() {
        let data = build(4, 4, |_, _| [1, 2, 3, 0]);
        let f = frame(4, 4, PixelFormat::Xrgb8888, &data);
        let baked = bake(&f, (4, 4), &PLAIN).unwrap();
        assert_eq!(at(&baked, 3, 3), [3, 2, 1, 255]);
    }

    #[test]
    fn the_corners_are_cut_and_the_centre_is_whole() {
        let data = build(40, 30, |_, _| [1, 2, 3, 255]);
        let f = frame(40, 30, PixelFormat::Argb8888, &data);
        let style = BakeStyle { radius: 8, ..PLAIN };
        let baked = bake(&f, (40, 30), &style).unwrap();
        assert_eq!(at(&baked, 2, 2)[3], 0);
        assert_eq!(at(&baked, 41, 31)[3], 0);
        assert_eq!(at(&baked, 4, 4)[3], 184);
        assert_eq!(at(&baked, 10, 2)[3], 255);
        assert_eq!(at(&baked, 22, 17)[3], 255);
    }

    #[test]
    fn the_hairline_is_one_texel_inside_the_edge() {
        let data = build(40, 30, |_, _| [30, 20, 10, 255]);
        let f = frame(40, 30, PixelFormat::Argb8888, &data);
        let style = BakeStyle {
            hairline: [255, 255, 255, 36],
            ..PLAIN
        };
        let baked = bake(&f, (40, 30), &style).unwrap();
        for (x, y) in [(20, 0), (0, 15), (39, 15), (20, 29)] {
            assert_eq!(at(&baked, x + 2, y + 2), [45, 53, 62, 255], "({x}, {y})");
        }
        for (x, y) in [(20, 1), (20, 15)] {
            assert_eq!(at(&baked, x + 2, y + 2), [10, 20, 30, 255], "({x}, {y})");
        }
    }

    #[test]
    fn the_border_is_transparent_and_repeats_the_edge_colour() {
        let data = build(40, 30, |x, _| [0, 0, u8::try_from(5 * x).unwrap(), 255]);
        let f = frame(40, 30, PixelFormat::Argb8888, &data);
        let baked = bake(&f, (40, 30), &PLAIN).unwrap();
        for (x, y) in [(0, 10), (1, 10)] {
            assert_eq!((at(&baked, x, y)[0], at(&baked, x, y)[3]), (0, 0));
        }
        for (x, y) in [(42, 10), (43, 10)] {
            assert_eq!((at(&baked, x, y)[0], at(&baked, x, y)[3]), (195, 0));
        }
        assert_eq!(at(&baked, 0, 0)[3], 0);
        assert_eq!(at(&baked, 43, 33)[3], 0);
        for y in 0..baked.height {
            for x in 0..baked.width {
                let inside = (2..42).contains(&x) && (2..32).contains(&y);
                assert_eq!(at(&baked, x, y)[3] != 0, inside, "({x}, {y})");
            }
        }
    }

    #[test]
    fn a_one_by_one_window_bakes() {
        let data = [30, 20, 10, 255];
        let f = frame(1, 1, PixelFormat::Argb8888, &data);
        let style = BakeStyle { radius: 8, ..PLAIN };
        let baked = bake(&f, (170, 115), &style).unwrap();
        assert_eq!((baked.width, baked.height), (5, 5));
        for y in 0..5 {
            for x in 0..5 {
                let want = if (x, y) == (2, 2) {
                    [10, 20, 30, 255]
                } else {
                    [10, 20, 30, 0]
                };
                assert_eq!(at(&baked, x, y), want, "({x}, {y})");
            }
        }
    }

    #[test]
    fn a_zero_box_or_a_hostile_frame_is_refused() {
        let data = build(2, 2, |_, _| [1, 2, 3, 255]);
        let ok = frame(2, 2, PixelFormat::Argb8888, &data);
        assert_eq!(bake(&ok, (0, 115), &PLAIN), Err(ThumbError::EmptyCrop));
        assert_eq!(bake(&ok, (170, 0), &PLAIN), Err(ThumbError::EmptyCrop));
        let wide = frame(8193, 1, PixelFormat::Argb8888, &data);
        assert_eq!(
            bake(&wide, (170, 115), &PLAIN),
            Err(ThumbError::BadDimensions {
                width: 8193,
                height: 1
            })
        );
        let thin = Frame { stride: 4, ..ok };
        assert_eq!(
            bake(&thin, (170, 115), &PLAIN),
            Err(ThumbError::BadStride {
                stride: 4,
                width: 2
            })
        );
        let short = frame(2, 2, PixelFormat::Argb8888, &data[..3]);
        assert_eq!(
            bake(&short, (170, 115), &PLAIN),
            Err(ThumbError::ShortData { needed: 16, got: 3 })
        );
    }

    #[test]
    fn a_baked_picture_prints_sizes_not_pixels() {
        let baked = Baked {
            width: 2,
            height: 1,
            rgba: vec![201, 202, 203, 204, 205, 206, 207, 208],
        };
        assert_eq!(
            format!("{baked:?}"),
            "Baked { width: 2, height: 1, bytes: 8 }"
        );
    }
}
