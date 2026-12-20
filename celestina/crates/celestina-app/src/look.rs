//! The stored material (`appearance.toml` `[material]`) as the paint theme's overrides: the one
//! mapping the apps and the shell share.
#![forbid(unsafe_code)]

use celestina_paint::{Color, MaterialStyle};
use celestina_settings::Material;
use celestina_tokens::DARK;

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

/// The theme overrides of `m`: the rim, the ink, the weight, the shapes, the accent and the
/// strength of the selected and hover fills. What the material lacks stays the tokens'.
/// The stored strengths are absolute alphas; the theme takes multiples of the tokens' alphas.
pub fn material_style(m: &Material) -> MaterialStyle {
    let base = MaterialStyle::default();
    let mut style = base;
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
    style.radius_window = m.shapes.window_radius;
    style.radius_plate = m.plates.radius;
    style.radius_row = m.shapes.row_radius;
    style.inset = m.shapes.inset;
    style.plate_padding = m.shapes.plate_padding;
    style.accent = m.colors.accent;
    style.danger_glyph_only = m.colors.danger_glyph_only;
    style.selected_strength = multiple(m.colors.selected_strength, DARK.surface_selected.a);
    style.hover_strength = multiple(m.colors.hover_strength, DARK.content_hover.a);
    style
}

#[cfg(test)]
mod tests;
