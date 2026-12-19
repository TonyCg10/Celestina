//! Offscreen pictures: a draw rendered into an RGBA8 image instead of a
//! window (Fluorita's saved edits); tile plan, readback unpremultiply, tile join.
#![forbid(unsafe_code)]

use crate::painter::PaintError;

/// The most pixels one picture may have: 1 GiB of RGBA8, past any photo the
/// editor saves.
pub(crate) const MAX_OFFSCREEN_PIXELS: usize = 1 << 28;

/// An RGBA8 picture, straight (not premultiplied) alpha, rows top first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba8Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One tile of a picture, in picture px.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tile {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The tiles of a `size` picture, none longer than `side`, rows first.
fn tiles((width, height): (u32, u32), side: u32) -> impl Iterator<Item = Tile> {
    let span =
        move |len: u32| (0..len.div_ceil(side)).map(move |k| (k * side, side.min(len - k * side)));
    span(height).flat_map(move |(y, h)| span(width).map(move |(x, w)| Tile { x, y, w, h }))
}

/// Turns premultiplied RGBA8 texels into straight alpha, rounding to nearest.
pub(crate) fn unpremultiply(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        for c in &mut px[..3] {
            *c = (u32::from(*c) * 255 + a / 2)
                .checked_div(a)
                .map_or(0, |v| v.min(255) as u8);
        }
    }
}

/// Renders a `size` picture as tiles no longer than `side`: `tile` returns
/// each tile's premultiplied texels, rows top first; the tiles are joined and
/// unpremultiplied.
pub(crate) fn render_tiled(
    size: (u32, u32),
    side: u32,
    mut tile: impl FnMut(Tile) -> Result<Vec<u8>, PaintError>,
) -> Result<Rgba8Image, PaintError> {
    let (width, height) = size;
    let pixels = (width as usize).checked_mul(height as usize);
    if width == 0 || height == 0 || side == 0 || pixels.is_none_or(|n| n > MAX_OFFSCREEN_PIXELS) {
        return Err(PaintError::OffscreenSize { width, height });
    }
    let stride = width as usize * 4;
    let mut rgba = vec![0; stride * height as usize];
    for t in tiles(size, side) {
        let px = tile(t)?;
        let row = t.w as usize * 4;
        if px.len() != row * t.h as usize {
            return Err(PaintError::OffscreenReadback {
                width: t.w,
                height: t.h,
                len: px.len(),
            });
        }
        for (k, src) in px.chunks_exact(row).enumerate() {
            let at = (t.y as usize + k) * stride + t.x as usize * 4;
            rgba[at..at + row].copy_from_slice(src);
        }
    }
    unpremultiply(&mut rgba);
    Ok(Rgba8Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A premultiplied scene in picture px, read through a tile as the GL
    /// readback would give it: `scene` sampled under the tile's translate.
    fn fake_tile(
        scene: impl Fn(u32, u32) -> [u8; 4],
    ) -> impl FnMut(Tile) -> Result<Vec<u8>, PaintError> {
        move |t: Tile| {
            let mut px = Vec::with_capacity((t.w * t.h * 4) as usize);
            for y in 0..t.h {
                for x in 0..t.w {
                    px.extend_from_slice(&scene(t.x + x, t.y + y));
                }
            }
            Ok(px)
        }
    }

    fn at(img: &Rgba8Image, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * img.width + x) * 4) as usize;
        [
            img.rgba[i],
            img.rgba[i + 1],
            img.rgba[i + 2],
            img.rgba[i + 3],
        ]
    }

    #[test]
    fn offscreen_draws_a_rect_where_asked() {
        let red = [200, 10, 20, 255];
        let rect = |x: u32, y: u32| (3..7).contains(&x) && (2..7).contains(&y);
        let mut calls = 0;
        let mut tile = fake_tile(move |x, y| if rect(x, y) { red } else { [0; 4] });
        let img = render_tiled((10, 8), 4096, |t| {
            calls += 1;
            tile(t)
        })
        .expect("renders");
        assert_eq!((img.width, img.height, img.rgba.len()), (10, 8, 10 * 8 * 4));
        assert_eq!(calls, 1, "within the texture side it is one picture");
        for y in 0..8 {
            for x in 0..10 {
                let want = if rect(x, y) { red } else { [0; 4] };
                assert_eq!(at(&img, x, y), want, "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn tiles_join_without_seams() {
        let scene = |x: u32, y: u32| [(x * 7) as u8, (y * 11) as u8, (x + y) as u8, 255];
        let mut seen = Vec::new();
        let mut tile = fake_tile(scene);
        let img = render_tiled((10, 7), 4, |t| {
            seen.push(t);
            tile(t)
        })
        .expect("renders");
        assert_eq!(seen.len(), 3 * 2, "10×7 at side 4 is 3×2 tiles");
        assert!(seen
            .iter()
            .all(|t| t.w <= 4 && t.h <= 4 && t.w > 0 && t.h > 0));
        let covered: u32 = seen.iter().map(|t| t.w * t.h).sum();
        assert_eq!(covered, 10 * 7, "tiles cover the picture once");
        for y in 0..7 {
            for x in 0..10 {
                assert_eq!(at(&img, x, y), scene(x, y), "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn readback_is_unpremultiplied() {
        let mut px = vec![
            128, 64, 0, 128, 0, 0, 0, 0, 10, 20, 30, 255, 1, 1, 1, 2, 200, 0, 0, 100,
        ];
        unpremultiply(&mut px);
        assert_eq!(
            px,
            vec![255, 128, 0, 128, 0, 0, 0, 0, 10, 20, 30, 255, 128, 128, 128, 2, 255, 0, 0, 100]
        );
        let img = render_tiled((1, 1), 4096, fake_tile(|_, _| [64, 32, 16, 128])).expect("renders");
        assert_eq!(img.rgba, vec![128, 64, 32, 128]);
    }

    #[test]
    fn an_empty_or_huge_picture_is_refused() {
        let never = |_: Tile| -> Result<Vec<u8>, PaintError> { Ok(Vec::new()) };
        assert!(render_tiled((0, 5), 4096, never).is_err());
        assert!(render_tiled((MAX_OFFSCREEN_PIXELS as u32, 2), 4096, never).is_err());
        assert!(render_tiled((2, 2), 0, never).is_err());
    }

    #[test]
    fn a_short_readback_is_refused() {
        let short = |_: Tile| -> Result<Vec<u8>, PaintError> { Ok(vec![0; 3]) };
        assert!(render_tiled((2, 2), 4096, short).is_err());
    }
}
