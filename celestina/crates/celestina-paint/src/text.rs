//! Text: a cosmic-text `FontSystem` with Geist plus the system's
//! fonts for fallback, laid out once per change into a `TextRun` whose glyphs
//! the painter draws from the atlas. Layout runs at whole device-pixel font
//! sizes, so a run is sharp at a fractional scale and its glyph keys are
//! exact; measurement uses the same `Buffer`, so what the layout measures is
//! what is painted.
#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;

use cosmic_text::{
    fontdb, Align, Attrs, Buffer, CacheKey, Cursor, Family, FeatureTag, FontFeatures, FontSystem,
    Metrics, Shaping, SwashCache, SwashContent, Wrap,
};

use crate::atlas::size_px;
#[cfg(test)]
use crate::atlas::GlyphKey;
use crate::theme::{Role, TextWeights};

/// The face the style ships (`celestina-style/fonts`).
const FONT_FILE: &str = "Geist-Variable.ttf";

/// Its monospaced sibling, beside it: [`Weight::Mono`] text and the editor.
/// Without it the system's monospace family stands in.
const MONO_FILE: &str = "GeistMono-Variable.ttf";

/// Line height as a multiple of the font size; a view that clamps text to
/// whole lines sizes its clip with it.
pub const LINE_HEIGHT: f32 = 1.25;

/// The ends of the variable face's weight axis.
pub(crate) const MIN_WEIGHT: u16 = 100;
pub(crate) const MAX_WEIGHT: u16 = 900;

/// The weight of [`Weight::Bare`] beside text set at `weight`.
pub(crate) fn bare_weight(weight: u16) -> u16 {
    let step = celestina_tokens::material::bare::WEIGHT_STEP as u16;
    weight.saturating_add(step).min(MAX_WEIGHT)
}

/// The faces of the style: the theme's body, title and label weights for the
/// proportional roles, and the monospaced face at 400 for code, line numbers
/// and paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
    /// A tracked section label, set at the theme's label weight.
    Label,
    Mono,
    /// Written straight on what lies behind, with no glass under it: heavier
    /// than the body by the theme's step.
    Bare,
}

impl Weight {
    /// The weight this face is set in under `weights`.
    fn wght(self, weights: &TextWeights) -> cosmic_text::Weight {
        match self {
            Weight::Mono => cosmic_text::Weight::NORMAL,
            Weight::Regular => cosmic_text::Weight(weights.body),
            Weight::Semibold => cosmic_text::Weight(weights.title),
            Weight::Label => cosmic_text::Weight(weights.label),
            Weight::Bare => cosmic_text::Weight(weights.bare),
        }
    }
}

/// How a run of text is set: size in logical px, weight, tabular figures
/// (`tnum`) and the role it is painted in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
    pub tabular: bool,
    pub role: Role,
}

/// The fonts could not be loaded.
#[derive(Debug, thiserror::Error)]
pub enum TextError {
    #[error("{FONT_FILE} is in none of {searched:?}")]
    FontMissing { searched: Vec<PathBuf> },
    #[error("cannot load {path:?}")]
    Load {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path:?} holds no font face")]
    NoFace { path: PathBuf },
}

/// One glyph of a run: its rasterisation key and its pen position in device
/// pixels from the run's top-left corner (y is the baseline).
#[derive(Clone, Copy, Debug)]
pub(crate) struct RunGlyph {
    pub cache_key: CacheKey,
    pub x: i32,
    pub y: i32,
}

/// A laid-out run of text, painted with [`crate::Painter::glyphs`].
#[derive(Debug)]
pub struct TextRun {
    text: String,
    /// The shaped and laid-out buffer the size was measured from.
    buffer: Buffer,
    size: (f32, f32),
    pub(crate) dpr: f32,
}

impl TextRun {
    /// Width and height in logical px.
    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The x, in logical px from the run's left edge, of the caret before
    /// byte `index` of a single-line run (`index` is clamped to the text and
    /// to a character boundary); 0 for an empty run.
    pub fn caret_x(&self, index: usize) -> f32 {
        let cursor = Cursor::new(0, boundary(&self.text, index));
        self.buffer
            .cursor_position(&cursor)
            .map_or(0.0, |(x, _)| x / self.dpr)
    }

    /// The byte index of the caret nearest to `x` logical px from the
    /// run's left edge in a single-line run: 0 left of the text, the text's
    /// length right of it.
    pub fn index_at(&self, x: f32) -> usize {
        if !x.is_finite() {
            return 0;
        }
        self.buffer
            .hit(x * self.dpr, 0.0)
            .map_or(0, |c| boundary(&self.text, c.index))
    }

    /// The span, in logical px from the run's left edge, covered by bytes
    /// `start..end` of a single-line run; `None` for an empty range.
    pub fn span(&self, start: usize, end: usize) -> Option<(f32, f32)> {
        let (start, end) = (boundary(&self.text, start), boundary(&self.text, end));
        if start >= end {
            return None;
        }
        let (a, b) = (Cursor::new(0, start), Cursor::new(0, end));
        let mut span: Option<(f32, f32)> = None;
        for run in self.buffer.layout_runs() {
            for (x, w) in run.highlight(a, b) {
                span = Some(span.map_or((x, x + w), |(lo, hi)| (lo.min(x), hi.max(x + w))));
            }
        }
        span.map(|(lo, hi)| (lo / self.dpr, hi / self.dpr))
    }

    /// The run's glyphs, positioned from the layout (no reshaping).
    pub(crate) fn glyphs(&self) -> impl Iterator<Item = RunGlyph> + '_ {
        self.buffer.layout_runs().flat_map(|run| {
            run.glyphs.iter().map(move |glyph| {
                let physical = glyph.physical((0.0, run.line_y), 1.0);
                RunGlyph {
                    cache_key: physical.cache_key,
                    x: physical.x,
                    y: physical.y,
                }
            })
        })
    }
}

/// Loads Geist Mono from `path` and makes it the monospace family; a missing
/// or broken file leaves the system's.
fn load_mono(fonts: &mut FontSystem, path: &std::path::Path) {
    let before: HashSet<fontdb::ID> = fonts.db().faces().map(|face| face.id).collect();
    if let Err(error) = fonts.db_mut().load_font_file(path) {
        tracing::warn!(?path, %error, "no Geist Mono; the system's monospace stands in");
        return;
    }
    let name = fonts
        .db()
        .faces()
        .filter(|face| !before.contains(&face.id))
        .find_map(|face| face.families.first().map(|(name, _)| name.clone()));
    if let Some(name) = name {
        fonts.db_mut().set_monospace_family(name);
    }
}

/// `index` clamped to `text` and moved down to a character boundary.
fn boundary(text: &str, index: usize) -> usize {
    let mut i = index.min(text.len());
    while !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// A glyph rasterised for the atlas: RGBA texels (coverage in every channel
/// for an outline glyph, colour for an emoji) and its placement from the pen
/// position, in device pixels.
#[derive(Clone, Debug)]
pub(crate) struct GlyphBitmap {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub color: bool,
    pub rgba: Vec<u8>,
}

/// Fonts, shaping and rasterisation.
pub struct TextSystem {
    fonts: FontSystem,
    swash: SwashCache,
    /// Geist's family name as the face declares it.
    pub(crate) family: String,
    /// The weights of proportional text (the theme's).
    weights: TextWeights,
}

impl std::fmt::Debug for TextSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextSystem")
            .field("family", &self.family)
            .finish_non_exhaustive()
    }
}

/// The cosmic-text attributes of a style over `family`.
pub(crate) fn attrs_for<'a>(
    style: &TextStyle,
    family: &'a str,
    weights: &TextWeights,
) -> Attrs<'a> {
    let mut features = FontFeatures::new();
    if style.tabular {
        features.enable(FeatureTag::new(b"tnum"));
    }
    let family = match style.weight {
        Weight::Mono => Family::Monospace,
        Weight::Regular | Weight::Semibold | Weight::Label | Weight::Bare => Family::Name(family),
    };
    let attrs = Attrs::new()
        .family(family)
        .weight(style.weight.wght(weights))
        .font_features(features);
    if style.weight == Weight::Label {
        attrs.letter_spacing(weights.label_tracking_em)
    } else {
        attrs
    }
}

/// Where Geist is looked for: `CELESTINA_FONTS`, the checkout's
/// `celestina-style/fonts`, then `$prefix/share/celestina/fonts` beside the
/// installed binary.
pub fn default_font_dirs() -> Vec<PathBuf> {
    font_dirs_from(
        std::env::var_os("CELESTINA_FONTS"),
        std::env::current_exe().ok(),
    )
}

pub(crate) fn font_dirs_from(over: Option<OsString>, exe: Option<PathBuf>) -> Vec<PathBuf> {
    crate::style_asset_dirs(over, exe, "fonts")
}

impl TextSystem {
    /// Loads Geist from the first of `font_dirs` that holds it, and
    /// the system's fonts for fallback.
    pub fn new(font_dirs: &[PathBuf]) -> Result<TextSystem, TextError> {
        let path = font_dirs
            .iter()
            .map(|dir| dir.join(FONT_FILE))
            .find(|path| path.is_file())
            .ok_or_else(|| TextError::FontMissing {
                searched: font_dirs.to_vec(),
            })?;
        let mut fonts = FontSystem::new();
        let system: HashSet<fontdb::ID> = fonts.db().faces().map(|face| face.id).collect();
        fonts
            .db_mut()
            .load_font_file(&path)
            .map_err(|source| TextError::Load {
                path: path.clone(),
                source,
            })?;
        let family = fonts
            .db()
            .faces()
            .filter(|face| !system.contains(&face.id))
            .find_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .ok_or_else(|| TextError::NoFace { path: path.clone() })?;
        load_mono(&mut fonts, &path.with_file_name(MONO_FILE));
        tracing::debug!(%family, faces = system.len(), "fonts loaded");
        Ok(TextSystem {
            fonts,
            swash: SwashCache::new(),
            family,
            weights: TextWeights {
                body: celestina_tokens::type_scale::WEIGHT_BODY,
                title: celestina_tokens::type_scale::WEIGHT_BODY,
                label: celestina_tokens::type_scale::WEIGHT_BODY,
                bare: bare_weight(celestina_tokens::type_scale::WEIGHT_BODY),
                label_tracking_em: 0.0,
            },
        })
    }

    /// Sets the weights proportional text is laid out in from now on; text
    /// laid out before keeps the old ones until it is laid out again.
    pub fn set_weights(&mut self, weights: TextWeights) {
        let clamp = |w: u16| w.clamp(MIN_WEIGHT, MAX_WEIGHT);
        self.weights = TextWeights {
            body: clamp(weights.body),
            title: clamp(weights.title),
            label: clamp(weights.label),
            bare: clamp(weights.bare),
            label_tracking_em: weights.label_tracking_em,
        };
    }

    /// The font system, for the editor's lines (`crate::lines`).
    pub(crate) fn fonts(&mut self) -> &mut FontSystem {
        &mut self.fonts
    }

    /// Shapes and lays out `text` at `dpr`, wrapping at `max_width` logical
    /// px when given.
    pub fn layout(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        dpr: f32,
    ) -> TextRun {
        self.shape(text, style, max_width, None, dpr)
    }

    /// [`TextSystem::layout`] with each line centred in `max_width`; its size
    /// is the same.
    pub fn layout_centred(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        dpr: f32,
    ) -> TextRun {
        self.shape(text, style, max_width, Some(Align::Center), dpr)
    }

    fn shape(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        align: Option<Align>,
        dpr: f32,
    ) -> TextRun {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let font_px = size_px(style.size, dpr) as f32;
        let line_px = (font_px * LINE_HEIGHT).round().max(1.0);
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(font_px, line_px));
        let width_px = max_width
            .filter(|w| w.is_finite())
            .map(|w| (w * dpr).max(1.0));
        buffer.set_wrap(if width_px.is_some() {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        });
        buffer.set_size(width_px, None);
        let attrs = attrs_for(style, &self.family, &self.weights);
        buffer.set_text(text, &attrs, Shaping::Advanced, align);
        buffer.shape_until_scroll(&mut self.fonts, false);

        let mut width: f32 = 0.0;
        let mut height: f32 = 0.0;
        for run in buffer.layout_runs() {
            width = width.max(run.line_w);
            height = height.max(run.line_top + run.line_height);
        }
        TextRun {
            text: text.to_owned(),
            buffer,
            size: (width.ceil() / dpr, height.max(line_px) / dpr),
            dpr,
        }
    }

    /// The logical size [`TextSystem::layout`] gives the same arguments.
    pub fn measure(
        &mut self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        dpr: f32,
    ) -> (f32, f32) {
        self.layout(text, style, max_width, dpr).size()
    }

    /// Rasterises one glyph; `None` for a glyph with no ink (a space) or one
    /// the font cannot render.
    pub(crate) fn rasterise(&mut self, key: CacheKey) -> Option<GlyphBitmap> {
        let image = self.swash.get_image_uncached(&mut self.fonts, key)?;
        let (width, height) = (image.placement.width, image.placement.height);
        let texels = (width as usize).checked_mul(height as usize)?;
        if texels == 0 {
            return None;
        }
        let (color, rgba) = match image.content {
            SwashContent::Mask if image.data.len() == texels => (
                false,
                image.data.iter().flat_map(|&a| [a, a, a, a]).collect(),
            ),
            SwashContent::Color if image.data.len() == texels.checked_mul(4)? => (true, image.data),
            _ => return None,
        };
        Some(GlyphBitmap {
            left: image.placement.left,
            top: image.placement.top,
            width,
            height,
            color,
            rgba,
        })
    }

    #[cfg(test)]
    fn family_of(&self, id: fontdb::ID) -> Option<String> {
        let face = self.fonts.db().face(id)?;
        face.families.first().map(|(name, _)| name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_text::{Family, FeatureTag};
    use std::sync::{Mutex, OnceLock};

    fn style(weight: Weight, tabular: bool) -> TextStyle {
        TextStyle {
            size: 14.0,
            weight,
            tabular,
            role: Role::TextHi,
        }
    }

    /// One `TextSystem` for the module: loading the system's fonts is slow.
    fn system() -> std::sync::MutexGuard<'static, TextSystem> {
        static SYSTEM: OnceLock<Mutex<TextSystem>> = OnceLock::new();
        let lock = SYSTEM.get_or_init(|| {
            let dirs = font_dirs_from(None, None);
            Mutex::new(TextSystem::new(&dirs).expect("Geist in the checkout"))
        });
        lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn tabular_style_sets_tnum_and_every_proportional_face_takes_the_text_weight() {
        let flat = TextWeights {
            body: 500,
            title: 500,
            label: 500,
            bare: 700,
            label_tracking_em: 0.0,
        };
        let attrs = attrs_for(&style(Weight::Semibold, true), "Geist", &flat);
        assert_eq!(attrs.weight, cosmic_text::Weight(500));
        assert_eq!(attrs.family, Family::Name("Geist"));
        let tnum = FeatureTag::new(b"tnum");
        assert!(attrs
            .font_features
            .features
            .iter()
            .any(|f| f.tag == tnum && f.value == 1));

        let attrs = attrs_for(&style(Weight::Regular, false), "Geist", &flat);
        assert_eq!(attrs.weight, cosmic_text::Weight(500));
        let mono = attrs_for(&style(Weight::Mono, false), "Geist", &flat);
        assert_eq!(
            mono.weight,
            cosmic_text::Weight(400),
            "code keeps its weight"
        );
        assert!(attrs.font_features.features.iter().all(|f| f.tag != tnum));
    }

    #[test]
    fn bare_text_is_a_step_heavier_up_to_the_faces_heaviest() {
        assert_eq!(bare_weight(500), 700);
        assert_eq!(bare_weight(800), MAX_WEIGHT);
        assert_eq!(bare_weight(u16::MAX), MAX_WEIGHT);
        let weights = TextWeights {
            body: 400,
            title: 400,
            label: 400,
            bare: bare_weight(400),
            label_tracking_em: 0.0,
        };
        let bare = attrs_for(&style(Weight::Bare, false), "Geist", &weights);
        assert_eq!(bare.weight, cosmic_text::Weight(600));
        assert_eq!(bare.family, Family::Name("Geist"));
    }

    #[test]
    fn label_weight_sets_tracking() {
        let window = TextWeights {
            body: 500,
            title: 600,
            label: 650,
            bare: 700,
            label_tracking_em: 0.05,
        };
        let label = attrs_for(&style(Weight::Label, false), "Geist", &window);
        assert_eq!(label.weight, cosmic_text::Weight(650));
        assert_eq!(
            label.letter_spacing_opt,
            Some(cosmic_text::LetterSpacing(0.05))
        );
        let title = attrs_for(&style(Weight::Semibold, false), "Geist", &window);
        assert_eq!(title.weight, cosmic_text::Weight(600));
        assert_eq!(title.letter_spacing_opt, None);
        let body = attrs_for(&style(Weight::Regular, false), "Geist", &window);
        assert_eq!(body.weight, cosmic_text::Weight(500));
    }

    #[test]
    fn font_dirs_put_the_override_first_then_the_checkout_then_the_prefix() {
        let dirs = font_dirs_from(
            Some("/opt/fonts".into()),
            Some("/usr/local/bin/celestina".into()),
        );
        assert_eq!(dirs[0], PathBuf::from("/opt/fonts"));
        assert!(dirs[1].ends_with("celestina-style/fonts"), "{:?}", dirs[1]);
        assert_eq!(
            dirs[2],
            PathBuf::from("/usr/local/bin/../share/celestina/fonts")
        );
        assert_eq!(font_dirs_from(None, None).len(), 1);
    }

    #[test]
    fn a_missing_face_is_a_typed_error() {
        let err = TextSystem::new(&[PathBuf::from("/nonexistent/celestina-fonts")]);
        assert!(matches!(err, Err(TextError::FontMissing { .. })), "{err:?}");
    }

    #[test]
    fn centred_lines_keep_the_size_and_move_to_the_middle() {
        let mut text = system();
        let s = style(Weight::Regular, false);
        let start = |run: &TextRun| {
            run.buffer
                .layout_runs()
                .next()
                .and_then(|line| line.glyphs.first().map(|g| g.x))
        };
        let left = text.layout("ab", &s, Some(200.0), 1.0);
        let centred = text.layout_centred("ab", &s, Some(200.0), 1.0);
        assert_eq!(left.size(), centred.size());
        assert_eq!(start(&left), Some(0.0));
        assert!(start(&centred).is_some_and(|x| x > 80.0));
    }

    #[test]
    fn layout_measures_what_it_paints() {
        let mut text = system();
        let s = style(Weight::Regular, false);
        let run = text.layout("Espacio de trabajo 3", &s, None, 1.5);
        assert_eq!(run.text(), "Espacio de trabajo 3");
        assert_eq!(
            text.measure("Espacio de trabajo 3", &s, None, 1.5),
            run.size()
        );
        let (w, h) = run.size();
        assert!(w > 50.0 && h >= 14.0, "{w}×{h}");
        assert!(run.glyphs().next().is_some());
        let (longer, _) = text.measure("Espacio de trabajo 3 y 4", &s, None, 1.5);
        assert!(longer > w);
        let (narrow, tall) = text.measure("Espacio de trabajo 3", &s, Some(60.0), 1.5);
        assert!(narrow <= 60.0 + 0.5 && tall > h, "{narrow}×{tall} wraps");
    }

    #[test]
    fn logical_size_does_not_depend_on_the_device_ratio() {
        let mut text = system();
        let s = style(Weight::Regular, false);
        let (w1, h1) = text.measure("Notificaciones", &s, None, 1.0);
        let (w2, h2) = text.measure("Notificaciones", &s, None, 2.0);
        assert!(
            (w1 - w2).abs() < 2.0 && (h1 - h2).abs() < 1.0,
            "{w1}×{h1} vs {w2}×{h2}"
        );
    }

    #[test]
    fn tabular_digits_share_one_advance() {
        let mut text = system();
        let tab = style(Weight::Regular, true);
        let prop = style(Weight::Regular, false);
        let (ones, _) = text.measure("1111", &tab, None, 1.0);
        let (eights, _) = text.measure("8888", &tab, None, 1.0);
        assert!((ones - eights).abs() < 0.01, "tnum: {ones} vs {eights}");
        let (ones, _) = text.measure("1111", &prop, None, 1.0);
        let (eights, _) = text.measure("8888", &prop, None, 1.0);
        assert!(eights - ones > 1.0, "proportional: {ones} vs {eights}");
    }

    #[test]
    fn glyphs_are_laid_out_in_the_shipped_face_and_rasterise_to_a_mask() {
        let mut text = system();
        assert_eq!(text.family, "Geist");
        let run = text.layout("A", &style(Weight::Semibold, false), None, 1.5);
        let glyph = run.glyphs().next().expect("one glyph");
        let family = text.family_of(glyph.cache_key.font_id);
        assert_eq!(family.as_deref(), Some(text.family.as_str()));
        assert_eq!(GlyphKey::from_cache_key(&glyph.cache_key).size_px, 21);
        let bitmap = text.rasterise(glyph.cache_key).expect("an outline glyph");
        assert!(bitmap.width > 0 && bitmap.height > 0);
        assert!(!bitmap.color);
        assert_eq!(
            bitmap.rgba.len(),
            (bitmap.width * bitmap.height * 4) as usize
        );
        assert!(bitmap
            .rgba
            .as_chunks::<4>()
            .0
            .contains(&[255, 255, 255, 255]));
    }

    #[test]
    fn caret_hit_and_span_follow_the_layout() {
        let mut text = system();
        let s = style(Weight::Regular, false);
        let run = text.layout("hello world", &s, None, 1.5);
        let width = run.size().0;
        assert_eq!(run.caret_x(0), 0.0);
        let end = run.caret_x(11);
        assert!((end - width).abs() < 1.5, "{end} vs {width}");
        let mid = run.caret_x(5);
        assert!(mid > 0.0 && mid < end);
        // Clamped past the end and off a character boundary.
        assert_eq!(run.caret_x(99), end);
        let accented = text.layout("\u{e9}!", &s, None, 1.0);
        assert_eq!(accented.caret_x(1), accented.caret_x(0));
        // Hit-testing returns the index of the nearest caret.
        assert_eq!(run.index_at(-5.0), 0);
        assert_eq!(run.index_at(width + 50.0), 11);
        assert_eq!(run.index_at(mid + 0.5), 5);
        assert_eq!(run.index_at(f32::NAN), 0);
        // A span covers exactly the carets of its ends.
        let (lo, hi) = run.span(0, 5).expect("a span");
        assert!(lo.abs() < 0.5 && (hi - mid).abs() < 1.0, "{lo}..{hi}");
        assert_eq!(run.span(3, 3), None);
        assert_eq!(run.span(5, 2), None);
        // Empty text has a caret at 0 and nothing to hit.
        let empty = text.layout("", &s, None, 1.0);
        assert_eq!((empty.caret_x(0), empty.index_at(10.0)), (0.0, 0));
    }
}
