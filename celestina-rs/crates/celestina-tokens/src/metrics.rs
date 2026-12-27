//! The metrics that follow the density and roundness settings (COH-1 §3):
//! one table for the theme, the settings and the lock. Numbers come from
//! `tokens.toml`.

use crate::{control, density, radius, roundness};

/// The person's density setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Density {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Normal, Self::Roomy];

    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Roomy => "roomy",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.as_str() == name)
    }
}

/// The person's roundness setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Roundness {
    Straight,
    Soft,
    #[default]
    Current,
}

impl Roundness {
    pub const ALL: [Self; 3] = [Self::Straight, Self::Soft, Self::Current];

    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::Soft => "soft",
            Self::Current => "current",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == name)
    }

    /// What the radius ladder is multiplied by.
    pub fn factor(self) -> f32 {
        match self {
            Self::Straight => roundness::STRAIGHT,
            Self::Soft => roundness::SOFT,
            Self::Current => roundness::CURRENT,
        }
    }
}

/// The spacing ladder of one density, logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpacingScale {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
    pub xxxl: f32,
}

/// Corner radii of one density and roundness, logical px. Switches and chips
/// are capsules at every step and have no entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    pub window: f32,
    pub plate: f32,
    /// A row inside a plate or a floating surface.
    pub row: f32,
    pub field: f32,
    /// `None` is a full capsule.
    pub button: Option<f32>,
    pub lg: f32,
    pub md: f32,
    pub sm: f32,
    pub xs: f32,
    /// A multi-line input area.
    pub input: f32,
}

/// Every size that a density or roundness setting changes, logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub spacing: SpacingScale,
    pub window_row: f32,
    pub floating_row: f32,
    pub large_row: f32,
    /// A compact control's height.
    pub control: f32,
    pub button: f32,
    pub field: f32,
    pub title_band: f32,
    /// A window's edge to its plates, and the gap between plates.
    pub window_margin: f32,
    pub plate_padding: f32,
    pub radius: Radii,
}

macro_rules! sizes {
    ($step:ident, $radius:expr) => {{
        use density::$step as d;
        Metrics {
            spacing: SpacingScale {
                xs: d::XS,
                sm: d::SM,
                md: d::MD,
                lg: d::LG,
                xl: d::XL,
                xxl: d::XXL,
                xxxl: d::XXXL,
            },
            window_row: d::WINDOW_ROW,
            floating_row: d::FLOATING_ROW,
            large_row: d::LARGE_ROW,
            control: d::CONTROL,
            button: d::BUTTON,
            field: d::FIELD,
            title_band: d::TITLE_BAND,
            window_margin: d::WINDOW_MARGIN,
            plate_padding: d::PLATE_PADDING,
            radius: $radius(d::PLATE_PADDING),
        }
    }};
}

impl Metrics {
    pub fn of(density: Density, roundness: Roundness) -> Metrics {
        let radii = |plate_padding: f32| {
            let k = roundness.factor();
            let plate = radius::LG * k;
            Radii {
                window: radius::WINDOW * k,
                plate,
                row: (plate - plate_padding).max(roundness::ROW_FLOOR),
                field: control::FIELD_RADIUS * k,
                button: (roundness != Roundness::Current).then_some(roundness::BUTTON * k),
                lg: radius::LG * k,
                md: radius::MD * k,
                sm: radius::SM * k,
                xs: radius::XS * k,
                input: roundness::INPUT * k,
            }
        };
        match density {
            Density::Compact => sizes!(compact, radii),
            Density::Normal => sizes!(normal, radii),
            Density::Roomy => sizes!(roomy, radii),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{material, size, spacing};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn normal_current_is_today() {
        let m = Metrics::of(Density::default(), Roundness::default());
        let s = m.spacing;
        assert_eq!(
            [s.xs, s.sm, s.md, s.lg, s.xl, s.xxl, s.xxxl],
            [
                spacing::XS,
                spacing::SM,
                spacing::MD,
                spacing::LG,
                spacing::XL,
                spacing::XXL,
                spacing::XXXL
            ]
        );
        assert_eq!(m.window_row, spacing::ROW_HEIGHT);
        assert_eq!(m.floating_row, material::layout::FLOATING_ROW_HEIGHT);
        assert_eq!(m.large_row, size::ROW_HEIGHT_LG);
        assert_eq!(m.control, control::HEIGHT);
        assert_eq!(m.button, control::WINDOW_CAPSULE_BUTTON_HEIGHT);
        assert_eq!(m.field, control::FIELD_HEIGHT);
        assert_eq!(m.title_band, spacing::TOP_BAR_HEIGHT);
        assert_eq!(m.window_margin, material::layout::INSET);
        assert_eq!(m.plate_padding, material::layout::PLATE_PADDING);
        let r = m.radius;
        assert_eq!(r.window, radius::WINDOW);
        assert_eq!(r.plate, material::plate::RADIUS);
        assert_eq!(r.row, radius::ROW);
        assert_eq!(r.field, control::FIELD_RADIUS);
        assert_eq!(r.button, None);
        assert_eq!(
            [r.lg, r.md, r.sm, r.xs],
            [radius::LG, radius::MD, radius::SM, radius::XS]
        );
        assert_eq!(r.input, 12.0);
    }

    #[test]
    fn the_density_table() {
        let table = |d| {
            let m = Metrics::of(d, Roundness::Current);
            let s = m.spacing;
            [
                s.xs,
                s.sm,
                s.md,
                s.lg,
                s.xl,
                s.xxl,
                s.xxxl,
                m.window_row,
                m.floating_row,
                m.large_row,
                m.control,
                m.button,
                m.field,
                m.title_band,
                m.window_margin,
                m.plate_padding,
            ]
        };
        assert_eq!(
            table(Density::Compact),
            [2., 6., 8., 12., 16., 18., 24., 32., 30., 44., 24., 30., 30., 40., 8., 6.]
        );
        assert_eq!(
            table(Density::Normal),
            [4., 8., 12., 16., 20., 24., 32., 40., 36., 52., 28., 36., 34., 48., 12., 8.]
        );
        assert_eq!(
            table(Density::Roomy),
            [6., 12., 16., 20., 24., 32., 40., 48., 44., 60., 34., 42., 40., 56., 16., 10.]
        );
    }

    #[test]
    fn rows_never_go_below_three() {
        for d in Density::ALL {
            for r in Roundness::ALL {
                let m = Metrics::of(d, r);
                let want = (m.radius.plate - m.plate_padding).max(3.0);
                assert!(close(m.radius.row, want), "{d:?} {r:?}");
                assert!(m.radius.row >= 3.0, "{d:?} {r:?}");
            }
        }
        let row = |r| Metrics::of(Density::Normal, r).radius.row;
        assert!(close(row(Roundness::Straight), 3.0));
        assert!(close(row(Roundness::Soft), 5.0));
        assert!(close(row(Roundness::Current), 12.0));
    }

    #[test]
    fn pill_only_at_current() {
        let radii = |r| Metrics::of(Density::Normal, r).radius;
        assert_eq!(radii(Roundness::Current).button, None);
        for (r, window, plate, field, button) in [
            (Roundness::Straight, 9.6, 6.0, 3.0, 4.2),
            (Roundness::Soft, 20.8, 13.0, 6.5, 9.1),
        ] {
            let got = radii(r);
            assert!(close(got.window, window) && close(got.plate, plate));
            assert!(close(got.field, field));
            assert!(got.button.is_some_and(|b| close(b, button)));
        }
    }

    #[test]
    fn names_round_trip() {
        for d in Density::ALL {
            assert_eq!(Density::from_name(d.as_str()), Some(d));
        }
        for r in Roundness::ALL {
            assert_eq!(Roundness::from_name(r.as_str()), Some(r));
        }
        assert_eq!(Density::from_name("Normal"), None);
        assert_eq!(Roundness::from_name(""), None);
    }
}
