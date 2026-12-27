//! The backdrop under the screen (greeter design §5.4, reading side): the
//! file the shell writes, decoded, and the geometry that places it.
//!
//! Everything here is pure. The texture upload (`Painter::upload_rgba`) and
//! the painting belong to the Wayland app: it uploads each block as a texture,
//! draws it with [`cover`], lays [`SCRIM`] over it, and, for an output with no
//! block, draws [`gradient`] under the same scrim.
//!
//! [`SCRIM`] is the lock's dimming (`celestina-lock/src/view.rs`), written
//! again here: the greeter does not depend on the lock.
#![forbid(unsafe_code)]

use celestina_lock_proto::{decode, FileMeta, OutputBlock};
use celestina_tokens::{Rgba, DARK};

/// The dimming laid over the backdrop, black at 60 %. Chosen so that the ink
/// of the text over the whitest possible backdrop, scrim included, still
/// reaches 4.5:1.
// style: allow a scrim, no theme role
pub const SCRIM: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0.60,
};

/// The blocks of the backdrop file `bytes`, `FileMeta { size, seals_ok: true }`
/// (a regular file carries no seals). Never fails: a file that is not a valid
/// bundle yields no blocks, and a block that breaks a bound ends the list
/// there (`celestina_lock_proto::decode` keeps the ones before it).
#[must_use]
pub fn decode_backdrop(bytes: &[u8]) -> Vec<OutputBlock> {
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    decode(
        bytes,
        FileMeta {
            size,
            seals_ok: true,
        },
    )
    .bundle
    .outputs
}

/// The block drawn behind the output called `connector`, if the file has one.
#[must_use]
pub fn block_for<'a>(blocks: &'a [OutputBlock], connector: &str) -> Option<&'a OutputBlock> {
    blocks.iter().find(|block| block.name() == connector)
}

/// A rectangle in logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Where a picture of `picture` px is drawn so that it covers an output of
/// `output` logical px: scaled up (or down) until both sides are covered,
/// centred, the overflow outside the output. An empty or non-finite size on
/// either side gives the output's own rectangle.
#[must_use]
pub fn cover(picture: (u32, u32), output: (f32, f32)) -> Placed {
    let whole = |(w, h): (f32, f32)| Placed {
        x: 0.0,
        y: 0.0,
        w: if w.is_finite() { w.max(0.0) } else { 0.0 },
        h: if h.is_finite() { h.max(0.0) } else { 0.0 },
    };
    let (pw, ph) = (picture.0 as f32, picture.1 as f32);
    let usable = |v: f32| v.is_finite() && v > 0.0;
    if !(usable(pw) && usable(ph) && usable(output.0) && usable(output.1)) {
        return whole(output);
    }
    let scale = (output.0 / pw).max(output.1 / ph);
    let (w, h) = (pw * scale, ph * scale);
    Placed {
        x: (output.0 - w) / 2.0,
        y: (output.1 - h) / 2.0,
        w,
        h,
    }
}

/// The fallback under the scrim for an output with no block: the canvas
/// gradient's three tokens at 0, 0.5 and 1, top to bottom.
#[must_use]
pub fn gradient() -> [(f32, Rgba); 3] {
    [
        (0.0, DARK.gradient_start),
        (0.5, DARK.gradient_mid),
        (1.0, DARK.gradient_end),
    ]
}

#[cfg(test)]
mod tests {
    use celestina_lock_proto::{encode, Bundle};

    use super::*;

    fn block(name: &str, w: u16, h: u16) -> OutputBlock {
        let pixels = vec![0x80; usize::from(w) * usize::from(h) * 4];
        OutputBlock::new(name, w, h, pixels).unwrap()
    }

    fn file(blocks: Vec<OutputBlock>) -> Vec<u8> {
        encode(&Bundle {
            outputs: blocks,
            ..Bundle::default()
        })
    }

    #[test]
    fn a_bad_backdrop_file_yields_no_blocks() {
        assert!(decode_backdrop(&[]).is_empty(), "empty");
        assert!(decode_backdrop(b"CLK").is_empty(), "shorter than the magic");
        assert!(decode_backdrop(&[0xff; 4096]).is_empty(), "noise");
        assert!(
            decode_backdrop(b"CLKB\x09\0\0\0\0\0\0\0\0").is_empty(),
            "version"
        );
        let good = file(vec![block("DP-1", 4, 2)]);
        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert!(decode_backdrop(&bad_magic).is_empty(), "magic");
        let mut truncated = good.clone();
        truncated.truncate(good.len() - 1);
        assert!(decode_backdrop(&truncated).is_empty(), "truncated");
        let mut trailing = good;
        trailing.push(0);
        assert!(decode_backdrop(&trailing).is_empty(), "trailing bytes");
    }

    #[test]
    fn a_good_backdrop_file_yields_its_blocks_by_connector() {
        let blocks = decode_backdrop(&file(vec![block("DP-1", 4, 2), block("HDMI-A-1", 2, 2)]));
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            block_for(&blocks, "HDMI-A-1").map(|b| (b.width(), b.height())),
            Some((2, 2))
        );
        assert!(block_for(&blocks, "eDP-1").is_none());
    }

    #[test]
    fn the_picture_covers_the_output_centred() {
        // A wide picture on a tall output: the height decides, the width spills.
        let wide = cover((400, 200), (100.0, 100.0));
        assert_eq!((wide.h, wide.w), (100.0, 200.0));
        assert_eq!((wide.x, wide.y), (-50.0, 0.0));
        // A tall picture on a wide output: the width decides.
        let tall = cover((200, 400), (100.0, 100.0));
        assert_eq!((tall.w, tall.h), (100.0, 200.0));
        assert_eq!((tall.x, tall.y), (0.0, -50.0));
        // The same shape fills it exactly.
        let same = cover((640, 360), (2560.0, 1440.0));
        assert_eq!((same.x, same.y, same.w, same.h), (0.0, 0.0, 2560.0, 1440.0));
    }

    #[test]
    fn a_degenerate_size_covers_the_output_itself() {
        for (picture, output) in [
            ((0, 10), (100.0, 50.0)),
            ((10, 0), (100.0, 50.0)),
            ((10, 10), (0.0, 50.0)),
            ((10, 10), (f32::NAN, 50.0)),
            ((10, 10), (100.0, f32::INFINITY)),
        ] {
            let placed = cover(picture, output);
            assert!(placed.w.is_finite() && placed.h.is_finite(), "{picture:?}");
            if output.0.is_finite() && output.1.is_finite() {
                assert_eq!(
                    (placed.x, placed.y, placed.w, placed.h),
                    (0.0, 0.0, output.0, output.1)
                );
            }
        }
    }

    #[test]
    fn the_fallback_gradient_is_the_three_canvas_tokens() {
        let stops = gradient();
        assert_eq!(stops[0], (0.0, DARK.gradient_start));
        assert_eq!(stops[1], (0.5, DARK.gradient_mid));
        assert_eq!(stops[2], (1.0, DARK.gradient_end));
    }

    #[test]
    fn the_scrim_is_black_at_sixty_percent() {
        assert_eq!((SCRIM.r, SCRIM.g, SCRIM.b), (0, 0, 0));
        assert_eq!(SCRIM.a, 0.60);
    }
}
