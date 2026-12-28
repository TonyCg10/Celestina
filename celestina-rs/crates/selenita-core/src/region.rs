//! A region of the desktop as a crop of one output's picture, for recording
//! an area (`--record-region`): slurp answers in logical pixels, the stream
//! comes in the output's physical ones.

use crate::geometry::Geometry;
use crate::niri::Output;

/// The smallest side, physical px, that hardware H.264 takes.
pub const MIN_SIDE: u32 = 128;

/// What to cut from each side of `output`'s picture, physical px.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegionCrop {
    pub output: String,
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// Why a region cannot be recorded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegionError {
    /// No single output holds it.
    SpansOutputs,
    /// Its output is rotated or mirrored.
    Transformed,
    /// A side under [`MIN_SIDE`].
    TooSmall,
}

/// The alpha under which a pixel is never the window: shadows stay below.
const SHADOW: u8 = 128;
/// How far under the window's own opacity its pixels may still be.
const SLACK: u8 = 4;

/// The frame around an RGBA picture `w` px wide that is not the window, as
/// `[left, top, right, bottom]`: what an app draws around itself (its
/// shadow), which a video without alpha would show black. The window's
/// opacity is the one most of its pixels have, so a translucent window is
/// measured against itself and not against solid text. All zeros for a
/// picture with nothing to cut, or of another size than said.
#[must_use]
pub fn transparent_margins(rgba: &[u8], w: u32, h: u32) -> [u32; 4] {
    let (wide, high) = (w as usize, h as usize);
    if wide == 0 || rgba.len() != wide * high * 4 {
        return [0; 4];
    }
    let mut counts = [0_usize; 256];
    for pixel in rgba.chunks_exact(4) {
        counts[usize::from(pixel[3])] += 1;
    }
    let body = (SHADOW..=u8::MAX)
        .max_by_key(|alpha| counts[usize::from(*alpha)])
        .filter(|alpha| counts[usize::from(*alpha)] > 0);
    let Some(body) = body else {
        return [0; 4];
    };
    let least = body.saturating_sub(SLACK).max(SHADOW);
    let solid = |x: usize, y: usize| rgba[(y * wide + x) * 4 + 3] >= least;
    let row = |y: usize| (0..wide).any(|x| solid(x, y));
    let column = |x: usize| (0..high).any(|y| solid(x, y));
    let (Some(top), Some(left)) = ((0..high).position(row), (0..wide).position(column)) else {
        return [0; 4];
    };
    let bottom = (0..high).rev().position(row).unwrap_or(0);
    let right = (0..wide).rev().position(column).unwrap_or(0);
    [left, top, right, bottom].map(|side| u32::try_from(side).unwrap_or(0))
}

/// The size of the RGBA picture in what `gst-launch-1.0 -v` prints.
#[must_use]
pub fn rgba_size(log: &str) -> Option<(u32, u32)> {
    let line = log
        .lines()
        .rev()
        .find(|line| line.contains("format=(string)RGBA"))?;
    let side = |key: &str| {
        let rest = line.split_once(key)?.1;
        let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse::<u32>().ok()
    };
    Some((side("width=(int)")?, side("height=(int)")?))
}

/// The crop that leaves `region` of the output that holds all of it. Offsets
/// are rounded down and the sides made even, as the encoder needs.
///
/// # Errors
///
/// [`RegionError`].
pub fn crop_for(region: Geometry, outputs: &[Output]) -> Result<RegionCrop, RegionError> {
    let wide = |value: i32| i64::from(value);
    let output = outputs
        .iter()
        .find(|output| {
            let whole = output.logical;
            wide(region.x) >= wide(whole.x)
                && wide(region.y) >= wide(whole.y)
                && wide(region.x) + i64::from(region.w) <= wide(whole.x) + i64::from(whole.w)
                && wide(region.y) + i64::from(region.h) <= wide(whole.y) + i64::from(whole.h)
        })
        .ok_or(RegionError::SpansOutputs)?;
    if output.transformed {
        return Err(RegionError::Transformed);
    }
    let physical = |logical: i64| {
        u32::try_from(logical * i64::from(output.scale120) / 120).unwrap_or(u32::MAX)
    };
    let (mode_w, mode_h) = output.mode;
    let left = physical(wide(region.x) - wide(output.logical.x)).min(mode_w);
    let top = physical(wide(region.y) - wide(output.logical.y)).min(mode_h);
    let width = physical(i64::from(region.w)).min(mode_w - left) & !1;
    let height = physical(i64::from(region.h)).min(mode_h - top) & !1;
    if width < MIN_SIDE || height < MIN_SIDE {
        return Err(RegionError::TooSmall);
    }
    Ok(RegionCrop {
        output: output.name.clone(),
        left,
        top,
        right: mode_w - left - width,
        bottom: mode_h - top - height,
    })
}
