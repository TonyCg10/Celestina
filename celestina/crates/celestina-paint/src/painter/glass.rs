//! Liquid glass over content inside the window (a photograph, a film), where
//! the compositor cannot blur: the painter blurs and dims what lies under
//! the shape itself.
#![forbid(unsafe_code)]

use celestina_wayland::Rect;

use super::{blur_nested, layer_filter, Painter};
use crate::shadow::Caster;

impl Painter {
    /// Draws a piece of liquid glass on the rounded rect: its capsule shadow,
    /// then what `under` paints (the window behind it, over an opaque base)
    /// blurred, dimmed by the knee and cut to the shape, then the rim.
    /// `false`, with nothing of `under` drawn, when no layer is to be had
    /// (inside another blur, or the GPU cannot make one): the caller fills
    /// its own fallback. No refraction and no saturation.
    pub fn liquid_glass(
        &mut self,
        rect: Rect,
        radius: f32,
        under: &mut dyn FnMut(&mut Painter),
    ) -> bool {
        if blur_nested(self.blur_depth) || !(rect.w > 0.0 && rect.h > 0.0) {
            return false;
        }
        let radius = radius.clamp(0.0, rect.w.min(rect.h) / 2.0);
        let shadow = self.theme.material.capsule_shadow;
        let caster = Caster {
            rect,
            radius,
            weight: 1.0,
        };
        self.shadow(
            &shadow,
            &[caster],
            grown(rect, shadow.offset_y + shadow.blur * 2.0),
        );
        let glass = self.theme.material.glass;
        let reach = grown(rect, 3.0 * glass.sigma);
        let (veil, lift) = knee_passes(glass.brightness, glass.ceiling);
        self.push_clip(rect, radius);
        let drawn = self.offscreen_in(reach, layer_filter(glass.sigma * self.dpr), &mut |p| {
            under(p);
            p.backend.knee(reach, veil, lift);
        });
        self.pop_clip();
        if drawn {
            self.paint_rim(rect, radius);
        }
        drawn
    }
}

fn grown(rect: Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        w: rect.w + 2.0 * by,
        h: rect.h + 2.0 * by,
    }
}

/// The two passes of the knee, without a shader: black at the first value,
/// then `x + lift·x - x²` of what is left. Together they show a dark tone at
/// about `brightness` of itself and white at `ceiling`, so light text keeps
/// its contrast over any picture. Where no such curve exists (the values a
/// person may set reach that) it is a plain veil down to the lower of the two,
/// so white never shows above `ceiling`.
fn knee_passes(brightness: f32, ceiling: f32) -> (f32, f32) {
    let keep = (brightness - ceiling).max(0.0).sqrt();
    // Past twice `keep` the lift is over 1; under `keep` it is negative.
    if keep > 0.0 && brightness >= keep && brightness <= 2.0 * keep {
        (1.0 - keep, brightness / keep - 1.0)
    } else {
        (1.0 - brightness.min(ceiling).clamp(0.0, 1.0), 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_tokens::generated::material::{knee, liquid};

    fn shown(tone: f32) -> f32 {
        let (veil, lift) = knee_passes(liquid::BRIGHTNESS, knee::CEILING);
        let x = tone * (1.0 - veil);
        x + lift * x - x * x
    }

    #[test]
    fn white_stops_at_the_knee_ceiling_and_dark_keeps_the_brightness() {
        assert!((shown(1.0) - knee::CEILING).abs() < 1e-5);
        assert!((shown(0.01) / 0.01 - liquid::BRIGHTNESS).abs() < 0.01);
        assert_eq!(shown(0.0), 0.0);
    }

    #[test]
    fn a_lighter_tone_never_shows_darker() {
        let mut last = 0.0;
        for i in 0..=100u8 {
            let now = shown(f32::from(i) / 100.0);
            assert!(now >= last && now <= knee::CEILING + 1e-5, "{i}: {now}");
            last = now;
        }
    }

    #[test]
    fn white_never_passes_the_ceiling_at_any_setting() {
        for b in 30..=100u8 {
            for c in 0..=42u8 {
                let (brightness, ceiling) = (f32::from(b) / 100.0, f32::from(c) / 100.0);
                let (veil, lift) = knee_passes(brightness, ceiling);
                let x = 1.0 - veil;
                let white = x + lift * x - x * x;
                assert!(white <= ceiling.min(brightness) + 1e-5, "{b} {c}: {white}");
            }
        }
    }

    #[test]
    fn a_ceiling_the_curve_cannot_reach_is_a_plain_veil() {
        let (veil, lift) = knee_passes(0.5, 0.6);
        assert_eq!((veil, lift), (0.5, 0.0));
    }
}
