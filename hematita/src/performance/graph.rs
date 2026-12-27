//! The one graph of Hematita: a minute of a fraction as a monotone curve with
//! its area under it, oldest at the left. The big graph and the sparkline of a
//! row are the same function at two sizes.

use std::hash::{DefaultHasher, Hash, Hasher};

use celestina_paint::{shape::monotone, Role, Theme};
use celestina_tokens::generated::accent;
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
/// the width) inside the theme's smallest spacing on every side. Fewer than
/// two samples draw the plate alone.
///
/// The curve sits `shift` of a step (0 to 1) to the right
/// of where its newest sample rests: it runs left as the second goes by, so
/// a new sample comes in from the edge instead of the whole curve jumping a
/// step. The inset clips what runs past its sides.
pub fn scrolled(
    theme: &Theme,
    key: Key,
    samples: &[f32],
    kind: Kind,
    load: Load,
    size: (f32, f32),
    shift: f32,
) -> View {
    let (width, height) = (size.0.max(0.0), size.1.max(0.0));
    let inset = theme.spacing.xs;
    let plate = view::col(key)
        .size(width, height)
        .fill(Role::InputFill)
        .radius(theme.metrics.radius.sm)
        .padding(inset);
    let (plot_w, plot_h) = (
        (width - 2.0 * inset).max(0.0),
        (height - 2.0 * inset).max(0.0),
    );
    if samples.len() < 2 || plot_w <= 0.0 || plot_h <= 0.0 {
        return plate;
    }
    let shift = if shift.is_finite() {
        shift.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let step = plot_w / (samples.len() - 1) as f32;
    let at = |fraction: &f32| {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        plot_h * (1.0 - fraction)
    };
    let mut points: Vec<(f32, f32)> = Vec::with_capacity(samples.len() + 1);
    if shift > 0.0 {
        points.push((0.0, at(&samples[0])));
    }
    points.extend(
        samples
            .iter()
            .enumerate()
            .map(|(index, value)| ((index as f32 + shift) * step, at(value))),
    );
    let curve = monotone(&points);
    let mut area = curve.clone();
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        area.line_to(last.0, plot_h);
        area.line_to(first.0, plot_h);
        area.close();
    }
    let ink = Ink::of(trace_role(kind, load));
    let parts = vec![
        DrawPart {
            shape: DrawShape::Area { path: area },
            ink: ink.alpha(accent::SOFT_OPACITY),
        },
        DrawPart {
            shape: DrawShape::Line {
                path: curve,
                width: STROKE,
            },
            ink,
        },
    ];
    // The inner nodes are keyed from the graph's own key: a window holds
    // many graphs.
    let id = {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    };
    // The clip cuts only what runs past the sides: it reaches half a stroke
    // above and below the plot, so a curve at 0 or 100 % keeps its width.
    let trace = view::draw(Key::indexed("hematita-graph-trace", id), parts)
        .size(plot_w, plot_h)
        .absolute(0.0, STROKE / 2.0);
    plate.child(
        view::col(Key::indexed("hematita-graph-clip", id))
            .size(plot_w, plot_h + STROKE)
            .absolute(inset, inset - STROKE / 2.0)
            .clip()
            .child(trace),
    )
}
