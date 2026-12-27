//! The material mapping: defaults are the tokens' theme, a change reaches its field.

use celestina_paint::{MaterialStyle, Theme};
use celestina_settings::Material;

use super::material_style;

#[test]
fn the_default_material_is_the_default_style() {
    let style = material_style(&Material::default());
    let base = MaterialStyle::default();
    assert_eq!(style.rim, base.rim);
    assert_eq!(style.ink, base.ink);
    assert_eq!(style.text_weight, base.text_weight);
    assert!((style.hover_strength - 1.0).abs() < 1e-6);
    assert_eq!(Theme::with_material(&style), Theme::dark());
}

#[test]
fn a_changed_value_reaches_the_theme() {
    let mut m = Material::default();
    m.text.weight = 600;
    m.glass.rim_lit_alpha = 0.2;
    m.colors.hover_strength *= 2.0;
    let theme = Theme::with_material(&material_style(&m));
    assert_eq!(theme.material.text_weight, 600);
    assert_eq!(theme.material.rim.lit.3, 0.2);
    let base = Theme::dark();
    assert!((theme.row_hover.3 - base.row_hover.3 * 2.0).abs() < 1e-4);
}

#[test]
fn the_danger_glyph_setting_reaches_the_style() {
    assert!(material_style(&Material::default()).danger_glyph_only);
    let mut m = Material::default();
    m.colors.danger_glyph_only = false;
    assert!(!material_style(&m).danger_glyph_only);
}
