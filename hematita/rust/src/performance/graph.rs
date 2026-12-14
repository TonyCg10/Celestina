//! The one graph of Hematita: a minute of a fraction as a monotone curve with
//! its area under it, oldest at the left. The big graph and the sparkline of a
//! row are the same function at two sizes.

use celestina_paint::{shape::monotone, Rect, Role};
use celestina_tokens::generated::{accent, radius, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use hematita_engine::publish::{self, Kind};

/// The curve's stroke width: twice a hairline, as the Qt build draws it.
const STROKE: f32 = 2.0;

/// The state of a resource's load, which overrides its kind's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Normal,
    Elevated,
    Critical,
}

impl Load {
    /// The load of `percent`: elevated from 80, critical from 90 (the
    /// engine's two policy numbers).
    pub fn of_percent(percent: u8) -> Load {
        match publish::load_name(percent) {
            "critical" => Load::Critical,
            "elevated" => Load::Elevated,
            _ => Load::Normal,
        }
    }
}

/// The colour of a resource kind (the Qt build's: CPU blue, memory violet,
/// GPU coral, disks amber, networks green).
pub fn kind_role(kind: Kind) -> Role {
    match kind {
        Kind::Cpu => Role::GlyphAccentBlue,
        Kind::Memory => Role::GlyphAccentViolet,
        Kind::Gpu => Role::GlyphAccentCoral,
        Kind::Disk => Role::GlyphAccentAmber,
        Kind::Network => Role::GlyphAccentGreen,
    }
}

/// The colour of a trace: the kind's, unless the load is elevated (warning)
/// or critical (danger).
pub fn trace_role(kind: Kind, load: Load) -> Role {
    match load {
        Load::Critical => Role::Danger,
        Load::Elevated => Role::Warning,
        Load::Normal => kind_role(kind),
    }
}

/// The graph keyed `key`, `size` wide and tall: a plate, then the area and
/// the curve of `samples` (fractions 0 to 1, oldest first, one per step of
/// the width) inside an inset of [`spacing::XS`] on every side. Fewer than
/// two samples draw the plate alone.
pub fn history(key: Key, samples: &[f32], kind: Kind, load: Load, size: (f32, f32)) -> View {
    let (width, height) = (size.0.max(0.0), size.1.max(0.0));
    let mut parts = vec![DrawPart {
        shape: DrawShape::Fill {
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: width,
                h: height,
            },
            radius: radius::SM,
        },
        ink: Ink::of(Role::InputFill),
    }];
    let (plot_w, plot_h) = (
        (width - 2.0 * spacing::XS).max(0.0),
        (height - 2.0 * spacing::XS).max(0.0),
    );
    if samples.len() >= 2 && plot_w > 0.0 && plot_h > 0.0 {
        let step = plot_w / (samples.len() - 1) as f32;
        let points: Vec<(f32, f32)> = samples
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let fraction = if value.is_finite() {
                    value.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (
                    spacing::XS + index as f32 * step,
                    spacing::XS + plot_h * (1.0 - fraction),
                )
            })
            .collect();
        let curve = monotone(&points);
        let mut area = curve.clone();
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            let floor = spacing::XS + plot_h;
            area.line_to(last.0, floor);
            area.line_to(first.0, floor);
            area.close();
        }
        let ink = Ink::of(trace_role(kind, load));
        parts.push(DrawPart {
            shape: DrawShape::Area { path: area },
            ink: ink.alpha(accent::SOFT_OPACITY),
        });
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path: curve,
                width: STROKE,
            },
            ink,
        });
    }
    view::draw(key, parts).size(width, height)
}
