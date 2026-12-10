//! The mean colour of a decoded wallpaper (IDN-5, spec 2026-12-06 §5.2),
//! the input of `celestina_tokens::tint::wallpaper_tone`.
//!
//! It averages the picture as shown: [`Decoded`] is already the output's
//! buffer, with the bars of `fit` and `center` composited in, so they count.
//! The bytes are opaque sRGB RGBA8 (every alpha byte 255, nothing
//! premultiplied), so the first three bytes of each pixel are averaged as they
//! are. It runs on the wallpaper worker, beside the thumbnail.
#![forbid(unsafe_code)]

use super::decode::{Decoded, BAR_RGB};

/// Above this many pixels every second pixel of every second row is read.
pub const SAMPLE_ABOVE: u64 = 1_000_000;

/// The mean sRGB colour of `image`, each channel rounded to the nearest byte.
/// A picture over [`SAMPLE_ABOVE`] pixels is sampled every second pixel in
/// each direction. An empty picture (or one whose buffer holds no whole
/// pixel) is the bars' colour: all a picture with nothing in it shows.
#[must_use]
pub fn mean(image: &Decoded) -> [u8; 3] {
    let (width, height) = (image.width as usize, image.height as usize);
    let step = if u64::from(image.width) * u64::from(image.height) > SAMPLE_ABOVE {
        2
    } else {
        1
    };
    let mut sums = [0u64; 3];
    let mut count = 0u64;
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let at = (y * width + x) * 4;
            let Some(pixel) = image.rgba.get(at..at + 3) else {
                continue;
            };
            for (sum, &byte) in sums.iter_mut().zip(pixel) {
                *sum += u64::from(byte);
            }
            count += 1;
        }
    }
    if count == 0 {
        return BAR_RGB;
    }
    // Each sum is at most 255 * count, so the rounded quotient fits a byte.
    sums.map(|sum| u8::try_from((sum + count / 2) / count).unwrap_or(u8::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 3]) -> Decoded {
        let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = pixel(x, y);
                rgba.extend_from_slice(&[r, g, b, u8::MAX]);
            }
        }
        Decoded {
            rgba,
            width,
            height,
            source_px: (width, height),
        }
    }

    #[test]
    fn two_halves_average_to_their_middle() {
        let image = picture(4, 2, |x, _| if x < 2 { [10, 20, 30] } else { [30, 40, 50] });
        assert_eq!(mean(&image), [20, 30, 40]);
    }

    #[test]
    fn one_pixel_is_its_own_mean() {
        assert_eq!(mean(&picture(1, 1, |_, _| [7, 130, 251])), [7, 130, 251]);
    }

    #[test]
    fn the_bars_of_a_letterboxed_picture_count() {
        // Half the buffer is the bars' colour, as `fit` leaves it.
        let image = picture(2, 1, |x, _| if x == 0 { [200, 100, 50] } else { BAR_RGB });
        assert_eq!(mean(&image), [100, 50, 25]);
    }

    #[test]
    fn an_empty_or_short_buffer_does_not_divide_by_zero() {
        let empty = Decoded {
            rgba: Vec::new(),
            width: 0,
            height: 0,
            source_px: (0, 0),
        };
        assert_eq!(mean(&empty), BAR_RGB);
        let short = Decoded {
            rgba: vec![9, 9],
            width: 1,
            height: 1,
            source_px: (1, 1),
        };
        assert_eq!(mean(&short), BAR_RGB);
    }

    #[test]
    fn a_large_picture_is_sampled_every_second_pixel() {
        // 1001 x 1000 is over the bound: odd columns and odd rows are skipped,
        // so a pattern on them leaves no trace.
        let image = picture(1001, 1000, |x, y| {
            if x % 2 == 1 || y % 2 == 1 {
                [255, 255, 255]
            } else {
                [10, 20, 30]
            }
        });
        assert_eq!(mean(&image), [10, 20, 30]);
        // At the bound every pixel is read.
        let image = picture(1000, 1000, |x, _| {
            if x % 2 == 1 {
                [30, 40, 50]
            } else {
                [10, 20, 30]
            }
        });
        assert_eq!(mean(&image), [20, 30, 40]);
    }
}
