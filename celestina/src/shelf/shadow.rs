//! The pre-blurred shadow of a kept window's thumbnail: a rounded box, black at
//! [`OPACITY`], blurred once on the CPU and kept as one texture per box size.
//! It holds nothing of any window.

use std::collections::BTreeMap;

use celestina_paint::{Painter, PixmapId};
use celestina_shell::thumbnail::Baked;

use crate::wallpaper::thumbnail::box_blur;

/// How far below its box a shadow is drawn, in logical px.
pub const OFFSET: f32 = 8.0;
/// The blur's Gaussian sigma, in logical px.
pub const SIGMA: f32 = 11.0;
/// 3 sigma: the transparent margin on every side, texels.
pub const REACH: u32 = 33;
/// The shadow's opacity under its box.
pub const OPACITY: f32 = 0.45;
/// How many box sizes are kept.
pub const MAX_SHADOWS: usize = 96;
/// The longest box side a shadow is made for.
const MAX_SIDE: u32 = 640;
/// The radii of the three box blurs that stand for the Gaussian of [`SIGMA`]:
/// widths of 21, 21 and 23 texels, a variance of (440 + 440 + 528) / 12, so a
/// sigma of 10.8. Together they spread 31 texels, inside [`REACH`].
const RADII: [usize; 3] = [10, 10, 11];

/// The shadow of a rounded box of `size` logical px (one texel per px):
/// straight RGBA, black, (w + 2 REACH) by (h + 2 REACH). `None` for a zero side
/// or one above [`MAX_SIDE`]. `radius` is used clamped to half the shorter side. The
/// [`Baked`] is a plain width, height and RGBA here: it has no baked border, so
/// its `content()` means nothing.
#[must_use]
pub fn shadow(size: (u32, u32), radius: u32) -> Option<Baked> {
    let (w, h) = size;
    let sides = 1..=MAX_SIDE;
    if !sides.contains(&w) || !sides.contains(&h) {
        return None;
    }
    let (width, height) = (w + 2 * REACH, h + 2 * REACH);
    let (across, down) = (width as usize, height as usize);
    let r = f64::from(radius.min(w.min(h) / 2));
    // How far past the straight part of an edge `at` lies, in a side `length`.
    let past = |at: u32, length: u32| {
        let centre = f64::from(at) + 0.5;
        (r - centre).max(centre - (f64::from(length) - r)).max(0.0)
    };
    let ink = (OPACITY * 255.0).round() as u8;
    let mut rgba = vec![0u8; across * down * 4];
    // The box itself, hard-edged: the blur is far wider than a texel.
    for (y, row) in (0..h).zip(rgba.chunks_exact_mut(across * 4).skip(REACH as usize)) {
        let texels = row.as_chunks_mut::<4>().0.iter_mut().skip(REACH as usize);
        for (x, texel) in (0..w).zip(texels) {
            if past(x, w).hypot(past(y, h)) <= r {
                texel[3] = ink;
            }
        }
    }
    for radius in RADII {
        box_blur(&mut rgba, (across, down), radius, 1);
    }
    Some(Baked {
        width,
        height,
        rgba,
    })
}

/// The uploaded shadows by box size.
#[derive(Debug, Default)]
pub struct Shadows {
    /// `None` is a size whose upload failed: not tried again until the cache
    /// is emptied.
    kept: BTreeMap<(u32, u32), Option<PixmapId>>,
    /// The textures of an emptied cache. The frame that emptied it may have
    /// queued one, and a release deletes at once: they wait to be freed
    /// outside a frame.
    retired: Vec<PixmapId>,
}

impl Shadows {
    /// The shadow's texture for a box of `size`, made and uploaded on first
    /// use; when [`MAX_SHADOWS`] are kept the cache is emptied first. A size
    /// is made with the radius of its first call: the thumbnails have one. Called
    /// during a frame, so it releases nothing: an emptied cache's textures
    /// wait for [`Shadows::take_retired`].
    pub fn get(
        &mut self,
        size: (u32, u32),
        radius: u32,
        painter: &mut Painter,
    ) -> Option<PixmapId> {
        if let Some(&known) = self.kept.get(&size) {
            return known;
        }
        let picture = shadow(size, radius)?;
        self.make_room();
        let texture = painter
            .upload_rgba(&picture.rgba, picture.width, picture.height)
            .inspect_err(|err| {
                tracing::warn!(
                    %err,
                    width = picture.width,
                    height = picture.height,
                    "kept windows: a shadow could not be uploaded"
                );
            })
            .ok();
        self.kept.insert(size, texture);
        texture
    }

    /// Empties a full cache, keeping its textures to be freed later.
    pub(super) fn make_room(&mut self) {
        if self.kept.len() >= MAX_SHADOWS {
            let emptied = std::mem::take(&mut self.kept);
            self.retired.extend(emptied.into_values().flatten());
        }
    }

    /// The textures of emptied caches, for the caller to free outside a frame.
    pub fn take_retired(&mut self) -> Vec<PixmapId> {
        std::mem::take(&mut self.retired)
    }

    /// Records `texture` as the shadow of a box of `size`, as an upload would.
    #[cfg(test)]
    pub(super) fn keep(&mut self, size: (u32, u32), texture: Option<PixmapId>) {
        self.kept.insert(size, texture);
    }

    /// Forgets every shadow; the textures, those of emptied caches too, are
    /// for the caller to free.
    pub fn clear(&mut self) -> Vec<PixmapId> {
        let mut freed = self.take_retired();
        let kept = std::mem::take(&mut self.kept);
        freed.extend(kept.into_values().flatten());
        freed
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::PixmapId;
    use celestina_shell::thumbnail::Baked;

    use super::*;

    fn alpha(picture: &Baked, x: u32, y: u32) -> u8 {
        picture.rgba[((y * picture.width + x) * 4 + 3) as usize]
    }

    #[test]
    fn the_shadow_is_dark_under_the_box_and_gone_at_its_reach() {
        let picture = shadow((160, 108), 8).expect("a shadow");
        assert_eq!((picture.width, picture.height), (226, 174));
        assert_eq!(picture.rgba.len(), 226 * 174 * 4);
        let centre = alpha(&picture, 113, 87);
        assert!((112..=118).contains(&centre), "{centre}");
        assert_eq!(alpha(&picture, 0, 0), 0);
        // The whole outline of the picture is clear.
        for x in 0..226 {
            assert_eq!((alpha(&picture, x, 0), alpha(&picture, x, 173)), (0, 0));
        }
        for y in 0..174 {
            assert_eq!((alpha(&picture, 0, y), alpha(&picture, 225, y)), (0, 0));
        }
        let edge = alpha(&picture, REACH, REACH + 54);
        assert!((40..=75).contains(&edge), "{edge}");
        assert!(picture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|texel| texel[..3] == [0, 0, 0]));
    }

    #[test]
    fn the_shadow_is_symmetric() {
        let picture = shadow((160, 108), 8).expect("a shadow");
        let (w, h) = (picture.width, picture.height);
        for y in 0..h {
            for x in 0..w {
                let here = alpha(&picture, x, y);
                assert!(here.abs_diff(alpha(&picture, w - 1 - x, y)) <= 1);
                assert!(here.abs_diff(alpha(&picture, x, h - 1 - y)) <= 1);
            }
        }
    }

    #[test]
    fn a_round_corner_casts_less_than_a_square_one() {
        let square = shadow((160, 108), 0).expect("a shadow");
        let round = shadow((160, 108), 54).expect("a shadow");
        assert!(alpha(&round, REACH, REACH) < alpha(&square, REACH, REACH));
    }

    #[test]
    fn a_tiny_or_hostile_size_is_safe() {
        let tiny = shadow((1, 1), 0).expect("a shadow");
        assert_eq!((tiny.width, tiny.height), (67, 67));
        assert_eq!(shadow((0, 5), 8), None);
        assert_eq!(shadow((5, 0), 8), None);
        assert_eq!(shadow((641, 5), 8), None);
        assert_eq!(shadow((5, 641), 8), None);
        assert_eq!(shadow((u32::MAX, u32::MAX), u32::MAX), None);
        assert!(shadow((640, 640), 8).is_some());
        assert_eq!(shadow((160, 108), 999), shadow((160, 108), 54));
    }

    #[test]
    fn the_three_boxes_make_the_sigma_within_the_reach() {
        let variance: f32 = RADII
            .iter()
            .map(|&radius| {
                let width = (2 * radius + 1) as f32;
                (width * width - 1.0) / 12.0
            })
            .sum();
        assert!(
            (variance.sqrt() - SIGMA).abs() < 0.25,
            "{}",
            variance.sqrt()
        );
        assert!(RADII.iter().sum::<usize>() < REACH as usize);
    }

    #[test]
    fn the_cache_is_emptied_only_when_it_is_full() {
        let mut shadows = Shadows::default();
        for n in 1..MAX_SHADOWS as u32 {
            shadows.kept.insert((n, 1), Some(PixmapId(n)));
        }
        shadows.make_room();
        assert_eq!(shadows.take_retired(), [PixmapId(0); 0]);
        assert_eq!(shadows.kept.len(), MAX_SHADOWS - 1);
        // A size whose upload failed takes a place and holds no texture.
        shadows.kept.insert((200, 1), None);
        shadows.make_room();
        assert!(shadows.kept.is_empty());
        assert_eq!(shadows.take_retired().len(), MAX_SHADOWS - 1);
        assert_eq!(shadows.take_retired(), [PixmapId(0); 0]);
    }

    #[test]
    fn clearing_gives_back_what_an_emptied_cache_left_too() {
        let mut shadows = Shadows::default();
        for n in 0..MAX_SHADOWS as u32 {
            shadows.keep((n + 1, 1), Some(PixmapId(n)));
        }
        shadows.make_room();
        shadows.keep((200, 1), Some(PixmapId(200)));
        let mut freed = shadows.clear();
        freed.sort_by_key(|id| id.0);
        let left = (0..MAX_SHADOWS as u32).chain([200]);
        assert_eq!(freed, left.map(PixmapId).collect::<Vec<_>>());
        assert_eq!(shadows.clear(), [PixmapId(0); 0]);
    }

    #[test]
    fn clearing_gives_every_texture_back_once() {
        let mut shadows = Shadows::default();
        shadows.kept.insert((10, 10), Some(PixmapId(1)));
        shadows.kept.insert((20, 10), None);
        shadows.kept.insert((30, 10), Some(PixmapId(2)));
        assert_eq!(shadows.clear(), [PixmapId(1), PixmapId(2)]);
        assert_eq!(shadows.clear(), [PixmapId(0); 0]);
    }
}
