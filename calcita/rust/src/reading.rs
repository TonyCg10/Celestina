//! The dark reading mode's filter on a tile's raster (the Qt build's
//! `reading.frag`), the paper the pages lie on, and the restored reading.

use calcita_core::reading::Reading;

/// The shader's rows: a 180° luminance-preserving hue turn of `1 - rgb`.
pub const ROWS: [[f32; 3]; 3] = [
    [-0.574, 1.430, 0.144],
    [0.426, 0.430, 0.144],
    [0.426, 1.430, -0.856],
];

/// The paper under every page, `#fbf7ee` (the Qt build's `iconSheet`).
/// Token candidate.
pub const PAPER: [u8; 4] = [0xfb, 0xf7, 0xee, 0xff];

/// One straight colour through the reading matrix; alpha kept.
pub fn turn(px: [u8; 4]) -> [u8; 4] {
    let inv = [
        1.0 - f32::from(px[0]) / 255.0,
        1.0 - f32::from(px[1]) / 255.0,
        1.0 - f32::from(px[2]) / 255.0,
    ];
    let channel = |row: [f32; 3]| {
        let v = row[0] * inv[0] + row[1] * inv[1] + row[2] * inv[2];
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(ROWS[0]), channel(ROWS[1]), channel(ROWS[2]), px[3]]
}

/// A straight RGBA8 raster through the matrix; the source is left as it is
/// (the caches keep unfiltered tiles).
pub fn filtered(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&turn(*px));
    }
    out
}

/// The paper pixmap: a few pixels stretched over each page.
pub const PAPER_SIDE: u32 = 4;

pub fn paper(dark: bool) -> Vec<u8> {
    let px = if dark { turn(PAPER) } else { PAPER };
    px.repeat((PAPER_SIDE * PAPER_SIDE) as usize)
}

/// What a window records on close and restores on open.
pub fn reading_of(page: usize, zoom: calcita_core::zoom::ZoomMode, dark: bool) -> Reading {
    Reading {
        page: u32::try_from(page + 1).unwrap_or(u32::MAX),
        zoom,
        dark,
    }
}
