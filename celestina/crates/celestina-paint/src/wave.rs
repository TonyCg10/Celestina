//! The waves of the bar's media capsule and of its progress bar (the Now Bar
//! design, "Waves"): three sine layers over a base line, each a closed path
//! the painter fills on its own. The crest is a function of the distance from
//! the wave's left end and of the seconds of motion, so nothing here keeps
//! state or asks for a frame.
#![forbid(unsafe_code)]

use std::{
    f32::consts::{PI, TAU},
    time::Duration,
};

use crate::shape::ShapePath;
use crate::theme::Role;

/// The least distance between two points of a wave, px: femtovg's fringe
/// spikes at a point repeated or nearly so. Also the least step and the least
/// amplitude that draw anything.
const MIN_GAP: f32 = 0.01;

/// One sine layer of the waves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// The first wavelength, px.
    pub l1: f32,
    /// The second wavelength, px.
    pub l2: f32,
    /// How fast the first term's phase runs, rad/s; the second runs 1.4 times
    /// as fast the other way.
    pub speed: f32,
    /// The first term's phase at time 0, rad; the second's is twice it.
    pub phase: f32,
    pub role: Role,
    /// The alpha the layer is filled at, over its role's colour.
    pub alpha: f32,
}

/// The seconds after which every term of every layer is back where it
/// started: all their rates are whole multiples of 0.02 rad/s.
pub const PERIOD: f64 = 100.0 * std::f64::consts::PI;

/// `moved` as the time [`path`] takes, wrapped at [`PERIOD`] in f64, so that
/// days of motion keep the step between two frames.
pub fn phase_time(moved: Duration) -> f32 {
    (moved.as_secs_f64() % PERIOD) as f32
}

/// The three layers, bottom first.
pub const LAYERS: [Layer; 3] = [
    Layer {
        l1: 96.0,
        l2: 61.0,
        speed: 1.7,
        phase: 0.0,
        role: Role::Accent,
        alpha: 0.60,
    },
    Layer {
        l1: 132.0,
        l2: 83.0,
        speed: -1.2,
        phase: 2.1,
        role: Role::AccentLink,
        alpha: 0.50,
    },
    Layer {
        l1: 74.0,
        l2: 49.0,
        speed: 2.3,
        phase: 4.2,
        role: Role::GlyphDevice,
        alpha: 0.45,
    },
];

/// The outline of `layer` from `x0` to `x1` after `t` seconds of motion: from
/// (`x0`, `base`) along the crest, a point every `step` px, to (`x1`, `base`),
/// closed along the base; clockwise on screen. The crest rises at most
/// `amplitude` px above the base and meets it at both ends. Empty when `x1 - x0`
/// leaves no room for a point between the ends, when `step` or `amplitude` is
/// under 0.01 px, or when an input or a crest point is not finite.
pub fn path(
    layer: &Layer,
    x0: f32,
    x1: f32,
    base: f32,
    amplitude: f32,
    step: f32,
    t: f32,
) -> ShapePath {
    let width = x1 - x0;
    let finite = [x0, x1, width, base, amplitude, step, t]
        .iter()
        .all(|v| v.is_finite());
    if !finite || step < MIN_GAP || amplitude < MIN_GAP || width < step {
        return ShapePath::new();
    }
    let mut crest = ShapePath::new();
    crest.move_to(x0, base);
    let mut points = 0_u32;
    loop {
        let along = (points + 1) as f32 * step;
        // The last sample keeps its distance from the end point.
        if along > width - MIN_GAP {
            break;
        }
        // Never negative: f32's pi lies a hair past pi, and a power of a
        // negative sine is NaN.
        let envelope = (PI * along / width).sin().max(0.0).powf(0.6);
        let swell = 0.55
            + 0.30 * (TAU * along / layer.l1 + t * layer.speed + layer.phase).sin()
            + 0.15 * (TAU * along / layer.l2 - 1.4 * t * layer.speed + 2.0 * layer.phase).sin();
        let y = base - envelope * amplitude * swell;
        if !y.is_finite() {
            return ShapePath::new();
        }
        crest.line_to(x0 + along, y);
        points += 1;
    }
    if points == 0 {
        return ShapePath::new();
    }
    crest.line_to(x1, base);
    crest.close();
    crest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Seg;

    /// Every point of the one contour of `path`.
    fn points(path: &ShapePath) -> Vec<(f32, f32)> {
        let polys = path.flatten(1);
        assert_eq!(polys.len(), 1, "one contour");
        polys.into_iter().flatten().collect()
    }

    #[test]
    fn the_motion_time_wraps_where_every_layer_repeats() {
        let at = |t: f32| path(&LAYERS[2], 0.0, 200.0, 40.0, 11.0, 2.0, t);
        let long = Duration::from_secs_f64(1000.0 * PERIOD + 1.25);
        let t = phase_time(long);
        assert!((t - 1.25).abs() < 1e-3, "{t}");
        for layer in &LAYERS {
            // Both terms turn a whole number of times in one period.
            for rate in [layer.speed, 1.4 * layer.speed] {
                let turns = f64::from(rate) * PERIOD / std::f64::consts::TAU;
                assert!((turns - turns.round()).abs() < 1e-4, "{rate}: {turns}");
            }
        }
        for (a, b) in points(&at(t)).iter().zip(points(&at(1.25)).iter()) {
            assert!((a.1 - b.1).abs() < 0.05, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_layers_are_the_designs_table() {
        let table: Vec<_> = LAYERS
            .iter()
            .map(|l| (l.l1, l.l2, l.speed, l.phase, l.role, l.alpha))
            .collect();
        assert_eq!(
            table,
            [
                (96.0, 61.0, 1.7, 0.0, Role::Accent, 0.60),
                (132.0, 83.0, -1.2, 2.1, Role::AccentLink, 0.50),
                (74.0, 49.0, 2.3, 4.2, Role::GlyphDevice, 0.45),
            ]
        );
    }

    #[test]
    fn a_wave_closes_on_its_base_and_stays_within_its_amplitude() {
        let p = path(&LAYERS[0], 10.0, 210.0, 40.0, 11.0, 3.0, 1.25);
        let b = p.bounds().expect("bounds");
        assert!(b.x >= 10.0 - 0.01 && b.x + b.w <= 210.0 + 0.01);
        assert!(b.y >= 29.0 && b.y + b.h <= 40.0 + 0.01);
        assert_eq!(p.segs().first(), Some(&Seg::Move(10.0, 40.0)));
        assert_eq!(
            p.segs().iter().rev().nth(1),
            Some(&Seg::Line(210.0, 40.0)),
            "the crest ends on the base"
        );
        assert_eq!(p.segs().last(), Some(&Seg::Close));
    }

    #[test]
    fn a_wave_runs_clockwise_on_screen_as_every_shape_path() {
        let pts = points(&path(&LAYERS[1], 10.0, 210.0, 40.0, 11.0, 3.0, 0.4));
        let twice: f32 = (0..pts.len())
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        assert!(twice > 0.0, "{twice}");
        assert!(
            pts.windows(2).all(|p| p[1].0 > p[0].0),
            "the crest never turns back, so the contour cannot cross itself"
        );
    }

    #[test]
    fn a_crest_point_follows_the_designs_formula() {
        // x0 = 10, x1 = 210, base 40, amplitude 11, t = 1.25; the values are
        // the design's formula evaluated apart from this module.
        for (layer, expected) in LAYERS.iter().zip([
            [37.782_72, 30.205_79, 34.763_6],
            [33.615_11, 35.119_95, 35.406_48],
            [35.677_59, 34.821_48, 36.131_96],
        ]) {
            let pts = points(&path(layer, 10.0, 210.0, 40.0, 11.0, 3.0, 1.25));
            for (x, y) in [40.0, 109.0, 187.0].into_iter().zip(expected) {
                let got = pts
                    .iter()
                    .find(|p| (p.0 - x).abs() < 1e-3)
                    .unwrap_or_else(|| panic!("no crest point at {x}"));
                assert!((got.1 - y).abs() < 1e-3, "x {x}: {} not {y}", got.1);
            }
        }
    }

    #[test]
    fn a_wave_is_the_same_shape_wherever_it_is_drawn() {
        let here = points(&path(&LAYERS[2], 10.0, 210.0, 40.0, 11.0, 3.0, 2.0));
        let there = points(&path(&LAYERS[2], 510.0, 710.0, 40.0, 11.0, 3.0, 2.0));
        assert_eq!(here.len(), there.len());
        for (a, b) in here.iter().zip(&there) {
            assert!((a.0 + 500.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3);
        }
    }

    #[test]
    fn a_wave_never_repeats_a_point() {
        // The last widths leave the end on, or a hair past, a sample.
        let ends = [210.0, 70.0, 70.000_01, 70.005, 70.02, 69.995, 13.5];
        for layer in &LAYERS {
            for x1 in ends {
                for t in [0.0, 1.25, 977.3] {
                    let pts = points(&path(layer, 10.0, x1, 40.0, 11.0, 3.0, t));
                    for i in 0..pts.len() {
                        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                        let gap = (b.0 - a.0).hypot(b.1 - a.1);
                        assert!(gap >= 0.01, "x1 {x1}, t {t}: {a:?} and {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_degenerate_wave_is_empty() {
        let l = &LAYERS[0];
        let good = [10.0, 210.0, 40.0, 11.0, 3.0, 1.25];
        let empty = |a: [f32; 6]| path(l, a[0], a[1], a[2], a[3], a[4], a[5]).is_empty();
        assert!(!empty(good));
        for i in 0..good.len() {
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                let mut args = good;
                args[i] = bad;
                assert!(empty(args), "argument {i} = {bad}");
            }
        }
        // No width, a width under one step or of exactly one, a reversed one.
        for x1 in [10.0, 12.9, 13.0, 2.0] {
            assert!(empty([10.0, x1, 40.0, 11.0, 3.0, 1.25]), "x1 {x1}");
        }
        // No step to walk with, and no height to show.
        for step in [0.0, -3.0, 0.001] {
            assert!(empty([10.0, 210.0, 40.0, 11.0, step, 1.25]), "step {step}");
        }
        for amplitude in [0.0, -11.0] {
            assert!(
                empty([10.0, 210.0, 40.0, amplitude, 3.0, 1.25]),
                "amplitude {amplitude}"
            );
        }
        let flat = Layer { l1: 0.0, ..*l };
        assert!(path(&flat, 10.0, 210.0, 40.0, 11.0, 3.0, 1.25).is_empty());
    }
}
