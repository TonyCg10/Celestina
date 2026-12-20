//! `ext_background_effect_v1` binding and the region helpers shared by the
//! blur and input regions: a cache so a region is only re-sent when its
//! pixels changed, and the `wl_region` builder.
#![forbid(unsafe_code)]

use smithay_client_toolkit::{
    background_effect::BackgroundEffectState,
    compositor::{CompositorState, Region},
    error::GlobalError,
    globals::GlobalData,
};
use wayland_client::{globals::GlobalList, protocol::wl_surface::WlSurface, Dispatch, QueueHandle};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

use crate::geometry::{to_pixel_rects, PixelRect, Rect};

/// Remembers the last region sent to the compositor.
#[derive(Debug, Default)]
pub struct RegionCache {
    last: Option<Vec<PixelRect>>,
}

impl RegionCache {
    /// Whether no region was ever sent.
    pub fn is_unset(&self) -> bool {
        self.last.is_none()
    }

    /// Returns the pixel rectangles to send when they differ from the last
    /// ones sent (the very first call always counts as a change).
    pub fn update(&mut self, rects: &[Rect]) -> Option<&[PixelRect]> {
        let pixels = to_pixel_rects(rects);
        if self.last.as_ref() == Some(&pixels) {
            return None;
        }
        Some(self.last.insert(pixels).as_slice())
    }
}

/// Builds a `wl_region` covering `rects`. An empty slice yields an empty
/// region (which, as an input region, means pass-through).
pub fn build_region(
    compositor: &CompositorState,
    rects: &[PixelRect],
) -> Result<Region, GlobalError> {
    let region = Region::new(compositor)?;
    for r in rects {
        region.add(r.x, r.y, r.w, r.h);
    }
    Ok(region)
}

/// The rectangles of a `w`×`h` rounded rectangle with corner radius `radius`
/// (px), from the origin: one band per run of rows with the same corner
/// inset. The arc is rounded outwards, so the bands always cover the true
/// silhouette. A radius of 0 is the one whole rectangle; one past half the
/// shorter side is cut to it. Empty for a zero side.
pub fn rounded_rects(w: i32, h: i32, radius: i32) -> Vec<PixelRect> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let radius = radius.clamp(0, w.min(h) / 2);
    let inset = |row: i32| -> i32 {
        let from_edge = row.min(h - 1 - row);
        if from_edge >= radius {
            return 0;
        }
        // The arc is furthest out at the row's lower edge.
        let dy = f64::from(radius - from_edge - 1);
        let r = f64::from(radius);
        (r - (r * r - dy * dy).sqrt()).floor() as i32
    };
    let mut bands: Vec<PixelRect> = Vec::new();
    for row in 0..h {
        let inset = inset(row);
        match bands.last_mut() {
            Some(last) if last.x == inset => last.h += 1,
            _ => bands.push(PixelRect {
                x: inset,
                y: row,
                w: w - 2 * inset,
                h: 1,
            }),
        }
    }
    bands
}

/// The `ext_background_effect_manager_v1` global, if the compositor has it.
pub struct Blur {
    state: BackgroundEffectState,
    available: bool,
}

impl Blur {
    /// Binds the global; logs a warning and disables blur if it is absent.
    pub fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>) -> Self
    where
        D: Dispatch<ExtBackgroundEffectManagerV1, GlobalData> + 'static,
    {
        let state = BackgroundEffectState::new(globals, qh);
        let available = state.ext_background_effect_manager_v1().is_ok();
        if available {
            tracing::info!("ext_background_effect_v1 bound");
        } else {
            tracing::warn!("compositor has no ext_background_effect_v1: continuing without blur");
        }
        Self { state, available }
    }

    /// Whether the compositor offers the blur protocol at all: the painter
    /// uses the opaque fallback when it does not.
    pub fn available(&self) -> bool {
        self.available
    }

    pub fn state_mut(&mut self) -> &mut BackgroundEffectState {
        &mut self.state
    }

    /// The blur object for `surface`, or `None` when the global is absent.
    pub fn surface<D>(&self, surface: &WlSurface, qh: &QueueHandle<D>) -> Option<BlurSurface>
    where
        D: Dispatch<ExtBackgroundEffectSurfaceV1, GlobalData> + 'static,
    {
        self.state
            .get_background_effect(surface, qh)
            .ok()
            .map(BlurSurface)
    }
}

/// The per-surface `ext_background_effect_surface_v1`, destroyed on drop.
pub struct BlurSurface(ExtBackgroundEffectSurfaceV1);

impl BlurSurface {
    /// `None` disables blur; the request takes effect on the next commit.
    pub fn set_blur_region(&self, region: Option<&Region>) {
        self.0.set_blur_region(region.map(Region::wl_region));
    }
}

impl Drop for BlurSurface {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{PixelRect, Rect};

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn cache_reports_first_value_even_when_empty() {
        let mut cache = RegionCache::default();
        assert_eq!(cache.update(&[]), Some(&[][..]));
        assert_eq!(cache.update(&[]), None);
    }

    #[test]
    fn a_cache_is_unset_until_its_first_region_is_sent() {
        let mut cache = RegionCache::default();
        assert!(cache.is_unset());
        cache.update(&[]);
        assert!(!cache.is_unset());
    }

    #[test]
    fn cache_only_reports_changes() {
        let mut cache = RegionCache::default();
        let a = [r(240.0, 0.0, 280.0, 40.0)];
        let expected = [PixelRect {
            x: 240,
            y: 0,
            w: 280,
            h: 40,
        }];
        assert_eq!(cache.update(&a), Some(&expected[..]));
        assert_eq!(cache.update(&a), None);
        // A sub-pixel move that rounds to the same pixels is not a change.
        assert_eq!(cache.update(&[r(240.2, 0.0, 279.5, 40.0)]), None);
        let b = [r(240.0, 0.0, 280.0, 60.0)];
        assert_eq!(
            cache.update(&b),
            Some(
                &[PixelRect {
                    x: 240,
                    y: 0,
                    w: 280,
                    h: 60
                }][..]
            )
        );
        assert_eq!(cache.update(&[]), Some(&[][..]));
    }

    fn area(rects: &[PixelRect]) -> i64 {
        rects.iter().map(|r| i64::from(r.w) * i64::from(r.h)).sum()
    }

    fn covers(rects: &[PixelRect], x: i32, y: i32) -> bool {
        rects
            .iter()
            .any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
    }

    #[test]
    fn a_zero_radius_is_the_whole_rectangle() {
        let whole = PixelRect {
            x: 0,
            y: 0,
            w: 80,
            h: 40,
        };
        assert_eq!(rounded_rects(80, 40, 0), vec![whole]);
        assert_eq!(rounded_rects(80, 40, -3), vec![whole]);
    }

    #[test]
    fn an_empty_size_has_no_rectangles() {
        assert!(rounded_rects(0, 40, 8).is_empty());
        assert!(rounded_rects(40, 0, 8).is_empty());
    }

    #[test]
    fn the_bands_cover_the_silhouette_and_cut_the_corner() {
        let (w, h, radius) = (100, 60, 20);
        let rects = rounded_rects(w, h, radius);
        assert!(area(&rects) < i64::from(w * h));
        assert!(!covers(&rects, 0, 0), "the corner pixel is outside");
        assert!(covers(&rects, 50, 0));
        assert!(covers(&rects, 0, 30));
        let (cx, cy, r) = (f64::from(radius), f64::from(radius), f64::from(radius));
        for y in 0..radius {
            for x in 0..radius {
                let (dx, dy) = (f64::from(x) + 0.5 - cx, f64::from(y) + 0.5 - cy);
                if dx * dx + dy * dy <= r * r {
                    assert!(covers(&rects, x, y), "({x}, {y}) is inside the arc");
                }
            }
        }
    }

    #[test]
    fn the_bands_are_symmetric_and_few() {
        let rects = rounded_rects(100, 60, 20);
        assert!(rects.len() <= 2 * 20 + 1);
        for y in 0..60 {
            for x in 0..100 {
                assert_eq!(covers(&rects, x, y), covers(&rects, 99 - x, y));
                assert_eq!(covers(&rects, x, y), covers(&rects, x, 59 - y));
            }
        }
    }

    #[test]
    fn a_radius_past_half_the_shorter_side_is_cut_to_it() {
        assert_eq!(rounded_rects(40, 20, 99), rounded_rects(40, 20, 10));
    }
}
