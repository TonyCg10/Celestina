//! The stored material (`appearance.toml` `[material]`) as the paint theme's overrides: the one
//! mapping the apps and the shell share.

use celestina_paint::{Color, EdgeMode, GlassStyle, MaterialStyle, Theme};
use celestina_settings::{look::Look, ContentChange, Material, ScrollEdgeMode};

/// `stored` as a multiple of the token alpha `base`; the token's own when `base` is zero.
fn multiple(stored: f32, base: f32) -> f32 {
    if base > 0.0 {
        stored / base
    } else {
        1.0
    }
}

/// `c` with its alpha `alpha`.
fn with_alpha(c: Color, alpha: f32) -> Color {
    Color(c.0, c.1, c.2, alpha)
}

/// The theme overrides of `m`: the glass, the rim, the ink, the weight, the accent and the
/// strength of the hover fills. What the material lacks stays the tokens'.
/// The stored strengths are absolute alphas; the theme takes multiples of the tokens' alphas.
pub fn material_style(m: &Material) -> MaterialStyle {
    let base = MaterialStyle::default();
    let mut style = base;
    style.glass.sigma = GlassStyle::sigma_of(m.glass.passes, m.glass.offset);
    style.glass.brightness = m.glass.brightness;
    style.glass.ceiling = if m.contrast.knee_enabled {
        m.contrast.knee_ceiling
    } else {
        m.glass.brightness
    };
    style.rim.inset = with_alpha(base.rim.inset, m.glass.rim_inset_alpha);
    style.rim.inset_width = m.glass.rim_inset_width;
    style.rim.lit = with_alpha(base.rim.lit, m.glass.rim_lit_alpha);
    style.rim.lit_width = m.glass.rim_lit_width;
    style.rim.shade = with_alpha(base.rim.shade, m.glass.rim_shade_alpha);
    style.rim.shade_width = m.glass.rim_shade_width;
    style.rim.glow = with_alpha(base.rim.glow, m.glass.rim_glow_alpha);
    style.rim.glow_depth = m.glass.rim_glow_depth;
    style.ink.soft.color = with_alpha(base.ink.soft.color, m.text.ink_soft_alpha);
    style.ink.tight.color = with_alpha(base.ink.tight.color, m.text.ink_tight_alpha);
    style.text_weight = m.text.weight;
    style.accent = m.colors.accent;
    style.danger_glyph_only = m.colors.danger_glyph_only;
    let tokens = Theme::dark();
    style.hover_strength = multiple(m.colors.hover_strength, tokens.row_hover.3);
    style
}

/// The theme of `look`: material, density, roundness and text scale. The one
/// mapping for the shell; a window uses [`window_theme_of`].
pub fn theme_of(look: &Look) -> Theme {
    unscaled(look).scaled(look.appearance.text_scale.factor())
}

/// [`theme_of`] with the window type ladder and button anatomy.
pub fn window_theme_of(look: &Look) -> Theme {
    unscaled(look)
        .windowed()
        .scaled(look.appearance.text_scale.factor())
}

fn unscaled(look: &Look) -> Theme {
    let a = &look.appearance;
    let edge = match a.scroll_edge {
        ScrollEdgeMode::None => EdgeMode::None,
        ScrollEdgeMode::Fade => EdgeMode::Fade,
        ScrollEdgeMode::Shade => EdgeMode::Shade,
        ScrollEdgeMode::FadeBlur => EdgeMode::FadeBlur,
    };
    Theme::with_look(&material_style(&look.material), a.density, a.roundness)
        .with_motion(
            a.animation_speed.percent(),
            a.content_change == ContentChange::Instant,
        )
        .with_feel(a.press.percent(), a.bounce.percent())
        .with_scroll_edge(
            edge,
            f32::from(a.scroll_edge_height.get()),
            f32::from(a.scroll_shade.get()) / 100.0,
        )
}

#[cfg(test)]
mod tests;
