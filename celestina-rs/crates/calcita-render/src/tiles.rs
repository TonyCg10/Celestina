//! A tile's place on a scaled page, and the page-size clamp.

use crate::RenderError;

pub const MAX_TILE_SIDE: u32 = 1024;

/// A rectangle in device px of the scaled page, origin top left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PxRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl PxRect {
    pub fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    pub(crate) fn check(&self) -> Result<(), RenderError> {
        let side = 1..=MAX_TILE_SIDE;
        if side.contains(&self.w) && side.contains(&self.h) {
            Ok(())
        } else {
            Err(RenderError::BadRegion)
        }
    }
}

/// Factor that brings the longer page side down to `max_pt`; 1 when it fits.
pub(crate) fn clamp_factor(width: f32, height: f32, max_pt: f32) -> f32 {
    let longest = width.max(height);
    if longest > max_pt && max_pt > 0.0 {
        max_pt / longest
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_sides_are_bounded() {
        assert!(PxRect::new(5, 5, 1024, 1).check().is_ok());
        assert_eq!(
            PxRect::new(0, 0, 1025, 10).check(),
            Err(RenderError::BadRegion)
        );
        assert_eq!(
            PxRect::new(0, 0, 10, 0).check(),
            Err(RenderError::BadRegion)
        );
    }

    #[test]
    fn only_a_longer_page_is_clamped() {
        assert_eq!(clamp_factor(600.0, 800.0, 14_400.0), 1.0);
        assert_eq!(clamp_factor(28_800.0, 100.0, 14_400.0), 0.5);
    }
}
