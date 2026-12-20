//! The liquid glass material's settings: the `[material]` table of `appearance.toml`, its
//! ranges and defaults (from tokens). The compositor's share goes out through `niri_material`.

use std::path::Path;

use celestina_core::atomic_file;
use celestina_tokens::material as token;
use celestina_tokens::type_scale;

use crate::appearance::{
    classify, code, key_value, located, scalar, trailing_comment, Line, Scalar, READ_LIMIT,
};
use crate::SettingsError;

const TABLE: &str = "[material]";

/// A closed interval a value is clamped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f32,
    pub max: f32,
}

impl Range {
    /// `value` inside the interval; a non-finite value is the minimum.
    #[must_use]
    pub fn clamp(self, value: f32) -> f32 {
        if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.min
        }
    }
}

/// The one owner of every range; Cuprita's sliders read them from here.
pub mod range {
    use super::{token, Range};

    pub const PASSES: Range = Range { min: 1.0, max: 6.0 };
    pub const OFFSET: Range = Range { min: 0.0, max: 8.0 };
    pub const SATURATION: Range = Range { min: 0.0, max: 2.0 };
    pub const BRIGHTNESS: Range = Range { min: 0.3, max: 1.0 };
    pub const PLATE_BRIGHTNESS: Range = Range {
        min: 0.3,
        max: token::clamp::PLATE_BRIGHTNESS,
    };
    pub const ALPHA: Range = Range { min: 0.0, max: 1.0 };
    pub const WIDTH: Range = Range { min: 0.0, max: 8.0 };
    pub const GLOW_DEPTH: Range = Range {
        min: 0.0,
        max: 60.0,
    };
    pub const REACH: Range = Range {
        min: 0.0,
        max: 140.0,
    };
    pub const BAND: Range = Range {
        min: 0.0,
        max: 60.0,
    };
    pub const THIN_FACTOR: Range = Range { min: 0.0, max: 1.0 };
    pub const KNEE_START: Range = Range { min: 0.0, max: 1.0 };
    pub const KNEE_CEILING: Range = Range {
        min: 0.0,
        max: token::clamp::KNEE_CEILING,
    };
    pub const RADIUS: Range = Range {
        min: 0.0,
        max: 48.0,
    };
    pub const SPACE: Range = Range {
        min: 0.0,
        max: 48.0,
    };
    pub const STRENGTH: Range = Range { min: 0.0, max: 1.0 };
    /// The weights the suite's font ships.
    pub const WEIGHTS: [u16; 3] = [400, 500, 600];
}

/// Blur, saturation and brightness of the liquid base, and the rim painted on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Glass {
    pub passes: f32,
    pub offset: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub rim_inset_alpha: f32,
    pub rim_inset_width: f32,
    pub rim_lit_alpha: f32,
    pub rim_lit_width: f32,
    pub rim_shade_alpha: f32,
    pub rim_shade_width: f32,
    pub rim_glow_alpha: f32,
    pub rim_glow_depth: f32,
}

/// The edge refraction: how far in it samples, its band, and the factor on thin surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Refraction {
    pub reach: f32,
    pub band: f32,
    pub thin_factor: f32,
}

/// The local knee that keeps text at 4.5:1.
#[derive(Clone, Debug, PartialEq)]
pub struct Contrast {
    pub knee_enabled: bool,
    pub knee_start: f32,
    pub knee_ceiling: f32,
}

/// The shell's own liquid (bar, Island, menus, notices): the windows' blur, refraction and
/// knee, kept apart so each can be tuned alone. The rim and everything else stay common.
#[derive(Clone, Debug, PartialEq)]
pub struct Liquid {
    pub passes: f32,
    pub offset: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub refraction: Refraction,
    pub contrast: Contrast,
}

/// The strong plates under a window's content.
#[derive(Clone, Debug, PartialEq)]
pub struct Plates {
    pub passes: f32,
    pub offset: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub radius: f32,
}

/// Text weight (400, 500 or 600) and the two ink alphas behind text on the liquid.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub weight: u16,
    pub ink_soft_alpha: f32,
    pub ink_tight_alpha: f32,
}

/// Radii and spacing.
#[derive(Clone, Debug, PartialEq)]
pub struct Shapes {
    pub window_radius: f32,
    pub inset: f32,
    pub plate_padding: f32,
    pub row_radius: f32,
}

/// The accent and how selected and hovered rows show.
#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub accent: [u8; 3],
    pub selected_strength: f32,
    pub hover_strength: f32,
    /// Danger red on the glyph only (true) or on the whole row (false).
    pub danger_glyph_only: bool,
}

/// Every value of the material. The compositor reads `glass` (liquid part),
/// `refraction`, `contrast` for windows, `shell` for layer surfaces, and `plates` and
/// `shapes.window_radius` for both; the apps read the rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub glass: Glass,
    pub refraction: Refraction,
    pub contrast: Contrast,
    pub shell: Liquid,
    pub plates: Plates,
    pub text: Text,
    pub shapes: Shapes,
    pub colors: Colors,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            passes: token::liquid::PASSES,
            offset: token::liquid::OFFSET,
            saturation: token::liquid::SATURATION,
            brightness: token::liquid::BRIGHTNESS,
            rim_inset_alpha: token::rim::INSET.a,
            rim_inset_width: token::rim::INSET_WIDTH,
            rim_lit_alpha: token::rim::LIT.a,
            rim_lit_width: token::rim::LIT_WIDTH,
            rim_shade_alpha: token::rim::SHADE.a,
            rim_shade_width: token::rim::SHADE_WIDTH,
            rim_glow_alpha: token::rim::GLOW.a,
            rim_glow_depth: token::rim::GLOW_DEPTH,
        }
    }
}

impl Default for Refraction {
    fn default() -> Self {
        Self {
            reach: token::refraction::REACH,
            band: token::refraction::BAND,
            thin_factor: token::refraction::THIN_FACTOR,
        }
    }
}

impl Default for Contrast {
    fn default() -> Self {
        Self {
            knee_enabled: token::knee::ENABLED,
            knee_start: token::knee::START,
            knee_ceiling: token::knee::CEILING,
        }
    }
}

impl Default for Liquid {
    fn default() -> Self {
        Self {
            passes: token::liquid::PASSES,
            offset: token::liquid::OFFSET,
            saturation: token::liquid::SATURATION,
            brightness: token::liquid::BRIGHTNESS,
            refraction: Refraction::default(),
            contrast: Contrast::default(),
        }
    }
}

impl Default for Plates {
    fn default() -> Self {
        Self {
            passes: token::plate::PASSES,
            offset: token::plate::OFFSET,
            saturation: token::plate::SATURATION,
            brightness: token::plate::BRIGHTNESS,
            radius: token::plate::RADIUS,
        }
    }
}

impl Default for Text {
    fn default() -> Self {
        Self {
            weight: type_scale::WEIGHT_BODY,
            ink_soft_alpha: token::ink::SOFT.a,
            ink_tight_alpha: token::ink::TIGHT.a,
        }
    }
}

impl Default for Shapes {
    fn default() -> Self {
        Self {
            window_radius: celestina_tokens::radius::WINDOW,
            inset: token::layout::INSET,
            plate_padding: token::layout::PLATE_PADDING,
            row_radius: celestina_tokens::radius::MD,
        }
    }
}

impl Default for Colors {
    fn default() -> Self {
        let accent = token::colors::ACCENT;
        Self {
            accent: [accent.r, accent.g, accent.b],
            selected_strength: celestina_tokens::DARK.surface_selected.a,
            hover_strength: celestina_tokens::DARK.content_hover.a,
            danger_glyph_only: true,
        }
    }
}

impl Material {
    /// Each group back to the token defaults.
    pub fn reset_glass(&mut self) {
        self.glass = Glass::default();
    }
    pub fn reset_refraction(&mut self) {
        self.refraction = Refraction::default();
    }
    pub fn reset_contrast(&mut self) {
        self.contrast = Contrast::default();
    }
    pub fn reset_shell(&mut self) {
        self.shell = Liquid::default();
    }
    pub fn reset_plates(&mut self) {
        self.plates = Plates::default();
    }
    pub fn reset_text(&mut self) {
        self.text = Text::default();
    }
    pub fn reset_shapes(&mut self) {
        self.shapes = Shapes::default();
    }
    pub fn reset_colors(&mut self) {
        self.colors = Colors::default();
    }
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Every value inside its range; a weight snaps to the nearest shipped one.
    #[must_use]
    pub fn clamped(mut self) -> Self {
        for (_, kind) in FIELDS {
            match kind {
                Kind::Float(field, bounds) => {
                    let slot = field(&mut self);
                    *slot = bounds.clamp(*slot);
                }
                Kind::Weight => self.text.weight = nearest_weight(self.text.weight),
                Kind::Bool(_) | Kind::Accent => {}
            }
        }
        // The compositor takes whole blur passes.
        self.glass.passes = self.glass.passes.round();
        self.shell.passes = self.shell.passes.round();
        self.plates.passes = self.plates.passes.round();
        self
    }
}

fn nearest_weight(weight: u16) -> u16 {
    range::WEIGHTS
        .into_iter()
        .min_by_key(|candidate| candidate.abs_diff(weight))
        .unwrap_or(type_scale::WEIGHT_BODY)
}

type FloatField = fn(&mut Material) -> &mut f32;

enum Kind {
    Float(FloatField, Range),
    Bool(fn(&mut Material) -> &mut bool),
    Weight,
    Accent,
}

/// The `[material]` keys, in the order they are written.
const FIELDS: &[(&str, Kind)] = &[
    (
        "liquid_passes",
        Kind::Float(|m| &mut m.glass.passes, range::PASSES),
    ),
    (
        "liquid_offset",
        Kind::Float(|m| &mut m.glass.offset, range::OFFSET),
    ),
    (
        "liquid_saturation",
        Kind::Float(|m| &mut m.glass.saturation, range::SATURATION),
    ),
    (
        "liquid_brightness",
        Kind::Float(|m| &mut m.glass.brightness, range::BRIGHTNESS),
    ),
    (
        "rim_inset_alpha",
        Kind::Float(|m| &mut m.glass.rim_inset_alpha, range::ALPHA),
    ),
    (
        "rim_inset_width",
        Kind::Float(|m| &mut m.glass.rim_inset_width, range::WIDTH),
    ),
    (
        "rim_lit_alpha",
        Kind::Float(|m| &mut m.glass.rim_lit_alpha, range::ALPHA),
    ),
    (
        "rim_lit_width",
        Kind::Float(|m| &mut m.glass.rim_lit_width, range::WIDTH),
    ),
    (
        "rim_shade_alpha",
        Kind::Float(|m| &mut m.glass.rim_shade_alpha, range::ALPHA),
    ),
    (
        "rim_shade_width",
        Kind::Float(|m| &mut m.glass.rim_shade_width, range::WIDTH),
    ),
    (
        "rim_glow_alpha",
        Kind::Float(|m| &mut m.glass.rim_glow_alpha, range::ALPHA),
    ),
    (
        "rim_glow_depth",
        Kind::Float(|m| &mut m.glass.rim_glow_depth, range::GLOW_DEPTH),
    ),
    (
        "refraction_reach",
        Kind::Float(|m| &mut m.refraction.reach, range::REACH),
    ),
    (
        "refraction_band",
        Kind::Float(|m| &mut m.refraction.band, range::BAND),
    ),
    (
        "refraction_thin_factor",
        Kind::Float(|m| &mut m.refraction.thin_factor, range::THIN_FACTOR),
    ),
    ("knee_enabled", Kind::Bool(|m| &mut m.contrast.knee_enabled)),
    (
        "knee_start",
        Kind::Float(|m| &mut m.contrast.knee_start, range::KNEE_START),
    ),
    (
        "knee_ceiling",
        Kind::Float(|m| &mut m.contrast.knee_ceiling, range::KNEE_CEILING),
    ),
    (
        "shell_liquid_passes",
        Kind::Float(|m| &mut m.shell.passes, range::PASSES),
    ),
    (
        "shell_liquid_offset",
        Kind::Float(|m| &mut m.shell.offset, range::OFFSET),
    ),
    (
        "shell_liquid_saturation",
        Kind::Float(|m| &mut m.shell.saturation, range::SATURATION),
    ),
    (
        "shell_liquid_brightness",
        Kind::Float(|m| &mut m.shell.brightness, range::BRIGHTNESS),
    ),
    (
        "shell_refraction_reach",
        Kind::Float(|m| &mut m.shell.refraction.reach, range::REACH),
    ),
    (
        "shell_refraction_band",
        Kind::Float(|m| &mut m.shell.refraction.band, range::BAND),
    ),
    (
        "shell_refraction_thin",
        Kind::Float(|m| &mut m.shell.refraction.thin_factor, range::THIN_FACTOR),
    ),
    (
        "shell_knee",
        Kind::Bool(|m| &mut m.shell.contrast.knee_enabled),
    ),
    (
        "shell_knee_start",
        Kind::Float(|m| &mut m.shell.contrast.knee_start, range::KNEE_START),
    ),
    (
        "shell_knee_ceiling",
        Kind::Float(|m| &mut m.shell.contrast.knee_ceiling, range::KNEE_CEILING),
    ),
    (
        "plate_passes",
        Kind::Float(|m| &mut m.plates.passes, range::PASSES),
    ),
    (
        "plate_offset",
        Kind::Float(|m| &mut m.plates.offset, range::OFFSET),
    ),
    (
        "plate_saturation",
        Kind::Float(|m| &mut m.plates.saturation, range::SATURATION),
    ),
    (
        "plate_brightness",
        Kind::Float(|m| &mut m.plates.brightness, range::PLATE_BRIGHTNESS),
    ),
    (
        "plate_radius",
        Kind::Float(|m| &mut m.plates.radius, range::RADIUS),
    ),
    ("text_weight", Kind::Weight),
    (
        "ink_soft_alpha",
        Kind::Float(|m| &mut m.text.ink_soft_alpha, range::ALPHA),
    ),
    (
        "ink_tight_alpha",
        Kind::Float(|m| &mut m.text.ink_tight_alpha, range::ALPHA),
    ),
    (
        "window_radius",
        Kind::Float(|m| &mut m.shapes.window_radius, range::RADIUS),
    ),
    (
        "window_inset",
        Kind::Float(|m| &mut m.shapes.inset, range::SPACE),
    ),
    (
        "plate_padding",
        Kind::Float(|m| &mut m.shapes.plate_padding, range::SPACE),
    ),
    (
        "row_radius",
        Kind::Float(|m| &mut m.shapes.row_radius, range::RADIUS),
    ),
    ("accent", Kind::Accent),
    (
        "selected_strength",
        Kind::Float(|m| &mut m.colors.selected_strength, range::STRENGTH),
    ),
    (
        "hover_strength",
        Kind::Float(|m| &mut m.colors.hover_strength, range::STRENGTH),
    ),
    (
        "danger_glyph_only",
        Kind::Bool(|m| &mut m.colors.danger_glyph_only),
    ),
];

/// A float as the files spell it: shortest round-trip form, `1.0` not `1`.
pub(crate) fn number(value: f32) -> String {
    format!("{value:?}")
}

fn hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.is_ascii() {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The value of one key as the file spells it.
fn spelled(kind: &Kind, material: &Material) -> String {
    let mut copy = material.clone();
    match kind {
        Kind::Float(field, _) => number(*field(&mut copy)),
        Kind::Bool(field) => field(&mut copy).to_string(),
        Kind::Weight => material.text.weight.to_string(),
        Kind::Accent => format!("\"{}\"", hex(material.colors.accent)),
    }
}

/// Sets one key from the text after its `=`; says why when it cannot.
fn apply(kind: &Kind, material: &mut Material, raw: &str) -> Result<(), &'static str> {
    let value = scalar(raw);
    match (kind, value) {
        (Kind::Float(field, bounds), Scalar::Bare(text)) => {
            let parsed: f32 = text.parse().map_err(|_| "not a number")?;
            if !parsed.is_finite() {
                return Err("not a finite number");
            }
            *field(material) = bounds.clamp(parsed);
            Ok(())
        }
        (Kind::Bool(field), Scalar::Bare(text)) => {
            *field(material) = match text {
                "true" => true,
                "false" => false,
                _ => return Err("not true or false"),
            };
            Ok(())
        }
        (Kind::Weight, Scalar::Bare(text)) => {
            material.text.weight = nearest_weight(text.parse().map_err(|_| "not a weight")?);
            Ok(())
        }
        (Kind::Accent, Scalar::Text(text)) => {
            material.colors.accent = parse_hex(text).ok_or("not a \"#rrggbb\" colour")?;
            Ok(())
        }
        _ => Err("not the right kind of value"),
    }
}

fn field(key: &str) -> Option<&'static Kind> {
    FIELDS
        .iter()
        .find_map(|(name, kind)| (*name == key).then_some(kind))
}

/// Where the `[material]` table's lines are (header excluded), if there is one.
fn table_range(lines: &[&str], kinds: &[Line<'_>]) -> Option<std::ops::Range<usize>> {
    let header = lines
        .iter()
        .zip(kinds)
        .position(|(line, kind)| matches!(kind, Line::Header) && code(line) == TABLE)?;
    let end = kinds[header + 1..]
        .iter()
        .position(|kind| matches!(kind, Line::Header))
        .map_or(kinds.len(), |offset| header + 1 + offset);
    Some(header + 1..end)
}

/// A `key = value` line of the table: the key and the text after `=`.
fn entry<'a>(line: &'a str, kind: &Line<'_>) -> Option<(&'a str, &'a str)> {
    match kind {
        Line::Other if !line.trim_start().starts_with('#') => key_value(line),
        _ => None,
    }
}

/// The material a file's text holds: defaults for a missing table or key, clamped
/// values, and an English diagnostic for a value that cannot be read.
pub(crate) fn parse(text: &str, name: &Path) -> Material {
    let lines: Vec<&str> = text.lines().collect();
    let kinds = classify(&lines);
    let mut material = Material::default();
    let Some(range) = table_range(&lines, &kinds) else {
        return material;
    };
    for index in range {
        let Some((key, raw)) = entry(lines[index], &kinds[index]) else {
            continue;
        };
        let Some(kind) = field(key) else { continue };
        if let Err(reason) = apply(kind, &mut material, raw) {
            eprintln!(
                "celestina-settings: using the default {key}: {} line {}: {reason}",
                name.display(),
                index + 1
            );
        }
    }
    material
}

/// `existing` with every material key written in `[material]`: known lines replaced
/// in place (a trailing comment kept, a repeat dropped), missing ones added after the
/// table's last non-blank line, the table itself added at the end if absent.
pub(crate) fn rewrite(existing: &str, material: &Material) -> String {
    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let pieces: Vec<&str> = existing.split_inclusive('\n').collect();
    let bodies: Vec<&str> = pieces
        .iter()
        .map(|piece| {
            piece
                .strip_suffix('\n')
                .map_or(*piece, |body| body.strip_suffix('\r').unwrap_or(body))
        })
        .collect();
    let kinds = classify(&bodies);
    let range = table_range(&bodies, &kinds);
    let insert_at = range.as_ref().map(|range| {
        (range.start..range.end)
            .rev()
            .find(|&index| !bodies[index].trim().is_empty())
            .map_or(range.start, |last| last + 1)
    });
    let mut written = vec![false; FIELDS.len()];
    let mut output = String::with_capacity(existing.len() + 1024);
    let missing = |written: &[bool], output: &mut String| {
        for (index, (key, kind)) in FIELDS.iter().enumerate() {
            if !written[index] {
                output.push_str(&format!("{key} = {}{eol}", spelled(kind, material)));
            }
        }
    };
    for (index, piece) in pieces.iter().enumerate() {
        if insert_at == Some(index) {
            if !output.ends_with('\n') && !output.is_empty() {
                output.push_str(eol);
            }
            missing(&written, &mut output);
            written.iter_mut().for_each(|done| *done = true);
        }
        if range.as_ref().is_some_and(|range| range.contains(&index)) {
            if let Some((key, raw)) = entry(bodies[index], &kinds[index]) {
                if let Some(slot) = FIELDS.iter().position(|(name, _)| *name == key) {
                    if !std::mem::replace(&mut written[slot], true) {
                        output.push_str(&format!(
                            "{key} = {}{}{eol}",
                            spelled(&FIELDS[slot].1, material),
                            trailing_comment(raw)
                        ));
                    }
                    continue;
                }
            }
        }
        output.push_str(piece);
    }
    if insert_at == Some(pieces.len()) {
        if !output.ends_with('\n') && !output.is_empty() {
            output.push_str(eol);
        }
        missing(&written, &mut output);
    } else if range.is_none() {
        if !output.is_empty() {
            if !output.ends_with('\n') {
                output.push_str(eol);
            }
            output.push_str(eol);
        }
        output.push_str(TABLE);
        output.push_str(eol);
        missing(&written, &mut output);
    }
    output
}

/// The current material: the file's, or the defaults for a missing, unreadable
/// or malformed file or key (logged).
#[must_use]
pub fn load_material() -> Material {
    located().map_or_else(Material::default, |path| load_from(&path))
}

pub(crate) fn load_from(path: &Path) -> Material {
    match atomic_file::read_bounded(path, READ_LIMIT) {
        Ok(Some(bytes)) => match String::from_utf8(bytes) {
            Ok(text) => parse(&text, path),
            Err(_) => {
                eprintln!(
                    "celestina-settings: using the default material: {} is not UTF-8",
                    path.display()
                );
                Material::default()
            }
        },
        Ok(None) => Material::default(),
        Err(error) => {
            eprintln!("celestina-settings: using the default material: {error}");
            Material::default()
        }
    }
}

/// Writes the material's keys into `[material]`, atomically, keeping every other
/// line. Values are clamped first. Does not write the compositor's file.
///
/// # Errors
///
/// As [`crate::save`].
pub fn save_material(material: &Material) -> Result<(), SettingsError> {
    let path = located().ok_or(SettingsError::NoConfigHome)?;
    let existing = match atomic_file::read_bounded(&path, READ_LIMIT) {
        Ok(Some(bytes)) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return Err(SettingsError::NotText { path }),
        },
        Ok(None) => String::new(),
        Err(source) => return Err(SettingsError::Read { path, source }),
    };
    let text = rewrite(&existing, &material.clone().clamped());
    atomic_file::replace(&path, text.as_bytes())
        .map_err(|source| SettingsError::Write { path, source })
}

#[cfg(test)]
mod tests {
    use super::{parse, range, rewrite, Material};
    use std::path::Path;

    fn read(text: &str) -> Material {
        parse(text, Path::new("test.toml"))
    }

    #[test]
    fn defaults_round_trip_through_a_new_table() {
        let text = rewrite("reduced_motion = false\n", &Material::default());
        assert!(text.starts_with("reduced_motion = false\n\n[material]\nliquid_passes = 1.0\n"));
        assert_eq!(read(&text), Material::default());
    }

    #[test]
    fn a_changed_value_round_trips_and_unknown_lines_stay() {
        let existing = "# mine\nx = 1\n[material]\n# note\nliquid_brightness = 0.5 # dim\nfuture = \"y\"\n\n[other]\nz = 2\n";
        let mut value = Material::default();
        value.glass.brightness = 0.66;
        value.colors.accent = [1, 2, 255];
        let text = rewrite(existing, &value);
        assert!(text.starts_with(
            "# mine\nx = 1\n[material]\n# note\nliquid_brightness = 0.66 # dim\nfuture = \"y\"\n"
        ));
        assert!(text.contains("accent = \"#0102ff\"\n"));
        assert!(text.ends_with("\n\n[other]\nz = 2\n"));
        assert_eq!(read(&text), value);
        assert_eq!(rewrite(&text, &value), text);
    }

    #[test]
    fn blur_passes_are_whole_numbers() {
        let mut material = Material::default();
        material.glass.passes = 2.6;
        material.plates.passes = 3.4;
        let clamped = material.clamped();
        assert_eq!((clamped.glass.passes, clamped.plates.passes), (3.0, 3.0));
    }

    #[test]
    fn values_are_clamped_and_bad_ones_are_defaults() {
        let value = read(
            "[material]\nknee_ceiling = 0.9\nplate_brightness = 0.58\nliquid_passes = 99\nrim_lit_alpha = -1\nliquid_offset = \"x\"\nwindow_radius = nan\ntext_weight = 580\nknee_enabled = 3\n",
        );
        assert_eq!(value.contrast.knee_ceiling, range::KNEE_CEILING.max);
        assert_eq!(value.plates.brightness, range::PLATE_BRIGHTNESS.max);
        assert_eq!(value.glass.passes, 6.0);
        assert_eq!(value.glass.rim_lit_alpha, 0.0);
        assert_eq!(value.glass.offset, Material::default().glass.offset);
        assert_eq!(value.shapes.window_radius, 32.0);
        assert_eq!(value.text.weight, 600);
        assert!(value.contrast.knee_enabled);
    }

    #[test]
    fn a_repeated_key_is_written_once() {
        let text = rewrite(
            "[material]\nrow_radius = 1\nrow_radius = 2\n",
            &Material::default(),
        );
        assert_eq!(text.matches("row_radius").count(), 1);
    }

    #[test]
    fn a_group_resets_to_the_defaults() {
        let mut value = Material::default();
        value.plates.radius = 5.0;
        value.text.weight = 600;
        value.reset_plates();
        assert_eq!(value.plates, Material::default().plates);
        assert_eq!(value.text.weight, 600);
        value.reset_all();
        assert_eq!(value, Material::default());
    }

    #[test]
    fn crlf_stays_crlf() {
        let text = rewrite("[material]\r\nrow_radius = 4\r\n", &Material::default());
        assert!(!text.replace("\r\n", "").contains('\n'));
    }
}
