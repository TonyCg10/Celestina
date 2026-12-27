//! A notification's picture as bounded square RGBA pixels: the `image-data`
//! hint (also `image_data`, `icon_data`) checked and scaled down. The bytes
//! are another process's and nothing about them is believed.

use std::{fmt, sync::Arc};

/// The longest side kept, px: the 32 px slot at an output scale of 3.
pub const PICTURE_SIDE: u32 = 96;
/// The longest side a pixel hint may announce.
pub const MAX_SOURCE_SIDE: u32 = 2048;
/// The longest side of a picture already decoded from a file.
const MAX_DECODED_SIDE: u32 = 16_384;

/// Straight (not premultiplied) RGBA8, square, at most [`PICTURE_SIDE`].
#[derive(Clone, PartialEq, Eq)]
pub struct Pixels {
    side: u32,
    rgba: Arc<[u8]>,
}

impl fmt::Debug for Pixels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pixels")
            .field("side", &self.side)
            .finish_non_exhaustive()
    }
}

/// The hint's `(width, height, rowstride, has_alpha, bits, channels, data)`.
#[derive(Clone, Copy)]
pub struct RawPicture<'a> {
    pub width: i32,
    pub height: i32,
    pub rowstride: i32,
    pub has_alpha: bool,
    pub bits_per_sample: i32,
    pub channels: i32,
    pub data: &'a [u8],
}

impl Pixels {
    #[must_use]
    pub fn side(&self) -> u32 {
        self.side
    }

    /// `side * side * 4` bytes.
    #[must_use]
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// The hint's picture, or `None` when its description does not hold:
    /// 8 bits, RGB or RGBA as `has_alpha` says, sides of 1 to
    /// [`MAX_SOURCE_SIDE`], a row no shorter than its pixels and data that
    /// covers every row.
    #[must_use]
    pub fn from_raw(raw: RawPicture<'_>) -> Option<Self> {
        let channels = if raw.has_alpha { 4 } else { 3 };
        if raw.bits_per_sample != 8 || raw.channels != channels {
            return None;
        }
        let width = side_of(raw.width)?;
        let height = side_of(raw.height)?;
        let channels = if raw.has_alpha { 4_usize } else { 3 };
        let stride = usize::try_from(raw.rowstride).ok()?;
        let row = width as usize * channels;
        // The last row may stop at its last pixel, as GdkPixbuf sends it.
        let needed = stride.checked_mul(height as usize - 1)?.checked_add(row)?;
        if stride < row || raw.data.len() < needed {
            return None;
        }
        Some(Self::scaled(width, height, |x, y| {
            let at = y as usize * stride + x as usize * channels;
            let pixel = &raw.data[at..at + channels];
            let alpha = if channels == 4 { pixel[3] } else { u8::MAX };
            [pixel[0], pixel[1], pixel[2], alpha]
        }))
    }

    /// A decoded straight RGBA8 picture of `width × height`, or `None` when
    /// the length does not match or a side is out of range.
    #[must_use]
    pub fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Option<Self> {
        let range = 1..=MAX_DECODED_SIDE;
        if !range.contains(&width)
            || !range.contains(&height)
            || rgba.len() != width as usize * height as usize * 4
        {
            return None;
        }
        Some(Self::scaled(width, height, |x, y| {
            let at = (y as usize * width as usize + x as usize) * 4;
            [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
        }))
    }

    /// Box-averages the source down to fit [`PICTURE_SIDE`] (never up),
    /// colours weighted by alpha, centred on a transparent square.
    fn scaled(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Self {
        let long = width.max(height);
        let side = long.min(PICTURE_SIDE);
        let fit = |v: u32| (u64::from(v) * u64::from(side) / u64::from(long)).max(1) as u32;
        let (w, h) = (fit(width), fit(height));
        let (left, top) = ((side - w) / 2, (side - h) / 2);
        let mut out = vec![0_u8; side as usize * side as usize * 4];
        // The source span of output cell `i` of `n` cells over `len` pixels.
        let span = |i: u32, n: u32, len: u32| {
            let from = (u64::from(i) * u64::from(len) / u64::from(n)) as u32;
            let to = (u64::from(i + 1) * u64::from(len) / u64::from(n)) as u32;
            from..to.max(from + 1)
        };
        for y in 0..h {
            for x in 0..w {
                let mut colour = [0_u64; 3];
                let (mut alpha, mut count) = (0_u64, 0_u64);
                for sy in span(y, h, height) {
                    for sx in span(x, w, width) {
                        let p = at(sx, sy);
                        for (sum, c) in colour.iter_mut().zip(p) {
                            *sum += u64::from(c) * u64::from(p[3]);
                        }
                        alpha += u64::from(p[3]);
                        count += 1;
                    }
                }
                let cell = ((top + y) as usize * side as usize + (left + x) as usize) * 4;
                for (k, sum) in colour.iter().enumerate() {
                    out[cell + k] = sum.checked_div(alpha).unwrap_or(0) as u8;
                }
                out[cell + 3] = (alpha / count) as u8;
            }
        }
        Self {
            side,
            rgba: out.into(),
        }
    }
}

/// A source side within range.
fn side_of(value: i32) -> Option<u32> {
    u32::try_from(value)
        .ok()
        .filter(|side| (1..=MAX_SOURCE_SIDE).contains(side))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(width: i32, height: i32, rowstride: i32, data: &[u8]) -> RawPicture<'_> {
        RawPicture {
            width,
            height,
            rowstride,
            has_alpha: false,
            bits_per_sample: 8,
            channels: 3,
            data,
        }
    }

    #[test]
    fn a_padded_rgb_picture_reads_without_its_padding() {
        // 1×2, stride 4, the last row unpadded.
        let data = [1, 2, 3, 99, 4, 5, 6];
        let p = Pixels::from_raw(raw(1, 2, 4, &data)).expect("picture");
        assert_eq!(p.side(), 2);
        assert_eq!(&p.rgba()[..4], &[1, 2, 3, 255]);
        assert_eq!(&p.rgba()[8..12], &[4, 5, 6, 255]);
        assert_eq!(&p.rgba()[4..8], &[0; 4], "the square's empty column");
    }

    #[test]
    fn a_description_that_does_not_hold_is_refused() {
        let data = [0_u8; 12];
        for bad in [
            raw(0, 1, 3, &data),
            raw(-1, 1, 3, &data),
            raw(1, i32::MAX, 3, &data),
            raw(2, 2, 3, &data),
            raw(2, 3, 6, &data),
            raw(1, 1, -3, &data),
            raw(2048, 2048, i32::MAX, &data),
            RawPicture {
                bits_per_sample: 16,
                ..raw(1, 1, 3, &data)
            },
            RawPicture {
                channels: 4,
                ..raw(1, 1, 4, &data)
            },
        ] {
            assert_eq!(Pixels::from_raw(bad), None);
        }
        assert_eq!(Pixels::from_rgba(&data, 2, 2), None);
    }

    #[test]
    fn a_large_picture_is_capped_and_transparent_colour_does_not_bleed() {
        let mut rgba = Vec::new();
        for i in 0..192_u32 * 192 {
            rgba.extend(if i % 2 == 0 {
                [200, 0, 0, 255]
            } else {
                [0, 255, 0, 0]
            });
        }
        let p = Pixels::from_rgba(&rgba, 192, 192).expect("picture");
        assert_eq!(p.side(), PICTURE_SIDE);
        assert_eq!(&p.rgba()[..4], &[200, 0, 0, 127]);
    }
}
