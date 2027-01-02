//! The `Painter`: the one drawing API the product and the UI tree use, over
//! the private backend. One `Painter` per process; the runtime makes the GL
//! context current for a surface before `begin`. From the spike's
//! `src/paint/mod.rs`, plus the theme, the glyph atlas, icons and pixmaps.
#![forbid(unsafe_code)]

mod glass;
mod soft_scroll;

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::PathBuf;

use celestina_tokens::material::bare as bare_material;
use celestina_wayland::egl::{max_texture_side, EglError};
use celestina_wayland::Rect;

use crate::atlas::{Atlas, GlyphKey, PAGE};
use crate::backend::{Backend, BackendInit, GlyphQuad, GpuError, ImageHandle, ImageKind};
use crate::color::{unit, Color};
use crate::haze::{hairline_edge, HazePlan, HAIRLINE_WIDTH};
use crate::icon::{
    default_icon_dirs, device_size, file_path, rasterise_file, semantic_path, theme_path,
    IconCache, IconKey, PixmapId,
};
use crate::lines::TextLines;
use crate::marquee::by_alpha;
use crate::offscreen::{render_tiled, Rgba8Image};
use crate::shadow::Shadow;
use crate::shape::ShapePath;
use crate::soft_edge::{self, Cuts, SOFT_SIGMAS};
use crate::text::{TextRun, TextSystem};
use crate::theme::{Role, Theme};

/// The longest side of an uploaded pixmap, in px.
pub(crate) const MAX_PIXMAP_SIDE: u32 = 2048;

/// The longest wallpaper side assumed when the driver does not report
/// `GL_MAX_TEXTURE_SIZE`: an 8K output's 7680 px fit, and a driver that is
/// smaller still refuses the upload with a typed `PaintError::Gpu`.
pub(crate) const FALLBACK_WALLPAPER_SIDE: u32 = 8192;

/// Transparent texels around each glyph in the atlas, so linear sampling
/// under a transform never bleeds a neighbour in.
const GLYPH_PAD: u32 = 1;

/// Rasterised blank glyphs remembered at most, so spaces are not
/// re-rasterised every frame.
const BLANK_LIMIT: usize = 1024;

const WHITE: Color = Color(0xff, 0xff, 0xff, 1.0);

/// Why the painter could not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum PaintError {
    #[error("cannot create the GL renderer")]
    Renderer(#[source] EglError),
    #[error("cannot {what}")]
    Gpu {
        what: &'static str,
        #[source]
        source: GpuError,
    },
    #[error("a {width}×{height} ARGB pixmap cannot be {len} bytes (sides 1..={MAX_PIXMAP_SIDE})")]
    Pixmap { width: u32, height: u32, len: usize },
    #[error("a {width}×{height} wallpaper exceeds the GL texture side of {max_side} px")]
    WallpaperTooLarge {
        width: u32,
        height: u32,
        max_side: u32,
    },
    #[error("a {width}×{height} RGBA wallpaper cannot be {len} bytes")]
    WallpaperTexels { width: u32, height: u32, len: usize },
    #[error("a {width}×{height} offscreen picture is empty or too large")]
    OffscreenSize { width: u32, height: u32 },
    #[error("a {width}×{height} offscreen tile read back {len} bytes")]
    OffscreenReadback { width: u32, height: u32, len: usize },
}

fn gpu(what: &'static str) -> impl FnOnce(GpuError) -> PaintError {
    move |source| PaintError::Gpu { what, source }
}

/// Converts ARGB32 texels in network byte order (StatusNotifierItem and
/// notification pixmaps) to straight RGBA.
pub(crate) fn argb_to_rgba(argb: &[u8], width: u32, height: u32) -> Result<Vec<u8>, PaintError> {
    let refuse = || PaintError::Pixmap {
        width,
        height,
        len: argb.len(),
    };
    let sides = 1..=MAX_PIXMAP_SIDE;
    if !sides.contains(&width) || !sides.contains(&height) {
        return Err(refuse());
    }
    if argb.len() != width as usize * height as usize * 4 {
        return Err(refuse());
    }
    Ok(argb
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[1], p[2], p[3], p[0]])
        .collect())
}

/// Checks straight RGBA texels bound for a pixmap: both sides in
/// `1..=MAX_PIXMAP_SIDE` and exactly `width`×`height` texels.
pub(crate) fn check_rgba(len: usize, width: u32, height: u32) -> Result<(), PaintError> {
    let sides = 1..=MAX_PIXMAP_SIDE;
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if !sides.contains(&width) || !sides.contains(&height) || expected != Some(len) {
        return Err(PaintError::Pixmap { width, height, len });
    }
    Ok(())
}

/// Checks a wallpaper's straight RGBA texels before they reach the GPU:
/// both sides in `1..=max_side` (the GL limit) and exactly `width`×`height`
/// texels.
pub(crate) fn check_wallpaper(
    len: usize,
    width: u32,
    height: u32,
    max_side: u32,
) -> Result<(), PaintError> {
    if width == 0 || height == 0 || width > max_side || height > max_side {
        return Err(PaintError::WallpaperTooLarge {
            width,
            height,
            max_side,
        });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if expected != Some(len) {
        return Err(PaintError::WallpaperTexels { width, height, len });
    }
    Ok(())
}

/// Tracks the global alpha so `opacity` can multiply and nest.
#[derive(Debug)]
struct AlphaStack {
    current: f32,
    /// Whether text and glyphs get their ink ([`Painter::set_ink`]); saved
    /// and restored with the opacity.
    ink: bool,
    /// The ink is over glass this painter blurred itself, so it draws with
    /// no compositor blur ([`Painter::set_glass_ink`]).
    own_glass: bool,
    saved: Vec<(f32, bool, bool)>,
}

impl AlphaStack {
    fn new() -> Self {
        Self {
            current: 1.0,
            ink: false,
            own_glass: false,
            saved: Vec::new(),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn push(&mut self) {
        self.saved.push((self.current, self.ink, self.own_glass));
    }

    fn pop(&mut self) {
        if let Some((a, ink, own_glass)) = self.saved.pop() {
            self.current = a;
            self.ink = ink;
            self.own_glass = own_glass;
        }
    }

    fn multiply(&mut self, alpha: f32) -> f32 {
        self.current = unit(self.current * unit(alpha));
        self.current
    }
}

/// Where a glyph sits in the atlas page relative to its pen position.
#[derive(Clone, Copy, Debug)]
struct GlyphMeta {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
    color: bool,
}

/// The glyph atlas's occupancy: the glyphs it holds and the texels they
/// take out of its one page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasUsage {
    pub glyphs: usize,
    pub texels: u64,
    pub page_texels: u64,
}

impl AtlasUsage {
    /// The occupied share of the page, 0..=1.
    pub fn fraction(&self) -> f64 {
        if self.page_texels == 0 {
            0.0
        } else {
            self.texels as f64 / self.page_texels as f64
        }
    }
}

/// A row cut by a window: drawn whole into `image` (the row's rect, larger
/// than the window so the blur has content past the edges), then shown
/// through `window` with the progressive blur at the cut sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutRow {
    pub image: Rect,
    pub window: Rect,
    pub radius: f32,
    pub cuts: Cuts,
}

/// The least blur, in buffer px, worth an offscreen layer.
const MIN_BLUR_PX: f32 = 0.5;
/// The strongest blur femtovg's Gaussian filter takes exactly, in buffer px:
/// it clamps the sigma there and samples about 3 sigma of taps.
const MAX_TAP_SIGMA_PX: f32 = 8.0;

/// How a blur of `sigma_px` buffer px is drawn: the layer at `1 / k` of the
/// resolution, blurred by the returned sigma (in the layer's px, at most
/// [`MAX_TAP_SIGMA_PX`]), which comes to `sigma_px` once scaled back up.
fn blur_plan(sigma_px: f32) -> (u32, f32) {
    let k = (sigma_px / MAX_TAP_SIGMA_PX).ceil().max(1.0);
    (k as u32, sigma_px / k)
}

/// The pixel size of the offscreen layer of `rect` at `dpr` and the logical
/// position of its first pixel, or `None` when `rect` is empty, not finite or
/// beyond the GPU's `max_side`.
fn layer_px(rect: Rect, dpr: f32, max_side: u32) -> Option<(u32, u32, (f32, f32))> {
    let side = |len: f32, at: f32| {
        if len <= 0.0 {
            return None;
        }
        let origin = (at * dpr).floor();
        let px = ((at + len) * dpr).ceil() - origin;
        (px.is_finite() && px >= 1.0 && px <= max_side as f32).then_some(px as u32)
    };
    let (w, h) = (side(rect.w, rect.x)?, side(rect.h, rect.y)?);
    Some((
        w,
        h,
        ((rect.x * dpr).floor() / dpr, (rect.y * dpr).floor() / dpr),
    ))
}

/// How a layer's content is drawn back: `None` plainly, `Some` blurred as
/// [`blur_plan`] says. `None` for a sigma under [`MIN_BLUR_PX`] or not
/// finite.
fn layer_filter(sigma_px: f32) -> Option<(u32, f32)> {
    (sigma_px.is_finite() && sigma_px >= MIN_BLUR_PX).then(|| blur_plan(sigma_px))
}

/// Whether a layer, a blur or a cut row begun while `depth` of them are open
/// draws plainly: femtovg's offscreen targets do not nest (ending one sets
/// the target back to the screen), so only the outermost layer is made.
fn blur_nested(depth: u32) -> bool {
    depth > 0
}

/// Which icon themes a painter may look names up in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconThemes {
    /// The user's icon theme and hicolor, in the XDG icon directories: what
    /// the shell draws applications and tray items with. Finding the theme's
    /// name reads the GTK settings files and runs `gsettings`, once.
    #[default]
    System,
    /// The suite's own semantic icons only. Nothing is asked of the system:
    /// no settings file is read, no program is run, no XDG icon directory is
    /// looked at, and an [`IconKey::Theme`] draws the missing-icon glyph. For a process that
    /// must not depend on the user's desktop, such as the login screen.
    SuiteOnly,
}

impl IconThemes {
    /// The theme name to look names up in. `lookup` is the system's answer
    /// and is called only for [`IconThemes::System`].
    fn resolve(self, lookup: impl FnOnce() -> Option<String>) -> Option<String> {
        match self {
            IconThemes::System => lookup(),
            IconThemes::SuiteOnly => None,
        }
    }

    /// The file of the theme icon `name`, through `find` (the XDG lookup),
    /// which is called only for [`IconThemes::System`].
    fn path(self, find: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
        match self {
            IconThemes::System => find(),
            IconThemes::SuiteOnly => None,
        }
    }
}

/// Drawn for a theme or file icon that cannot be loaded.
const MISSING_ICON: &str = "app-window";

/// The one painter of the process.
pub struct Painter {
    pub(crate) backend: Backend,
    pub(crate) theme: Theme,
    text: TextSystem,
    atlas: Atlas<GlyphKey, GlyphMeta>,
    atlas_page: ImageHandle,
    blanks: HashSet<GlyphKey>,
    atlas_full_warned: bool,
    icons: IconCache<ImageHandle>,
    /// The semantic icons in their heavier stroke ([`Painter::set_bare`]).
    bare_icons: IconCache<ImageHandle>,
    bare: bool,
    /// The colour of every text and tinted icon ([`Painter::recolor`]).
    over: Option<Color>,
    icon_dirs: Vec<PathBuf>,
    icon_theme: Option<String>,
    icon_themes: IconThemes,
    pixmaps: HashMap<PixmapId, ImageHandle>,
    next_pixmap: u32,
    /// The longest texture side the GL context accepts (wallpapers).
    max_texture_side: u32,
    alpha: AlphaStack,
    dpr: f32,
    pub(crate) blur_available: bool,
    /// Whether the missing row images were already warned about.
    row_warned: bool,
    /// Whether the missing blur images were already warned about.
    blur_warned: bool,
    /// How many offscreen layers (group layers, blurs and cut rows) are
    /// being drawn.
    blur_depth: u32,
}

impl std::fmt::Debug for Painter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Painter")
            .field("dpr", &self.dpr)
            .field("blur_available", &self.blur_available)
            .field("glyphs", &self.atlas.len())
            .field("pixmaps", &self.pixmaps.len())
            .finish_non_exhaustive()
    }
}

impl Painter {
    /// Builds the painter on the current GL context; `proc_address` is
    /// `FrameCx::proc_address`. It draws theme icons from the user's icon
    /// theme ([`IconThemes::System`]).
    pub fn new(
        proc_address: &dyn Fn(&str) -> *const c_void,
        theme: Theme,
        fonts: TextSystem,
    ) -> Result<Painter, PaintError> {
        Painter::with_icon_themes(proc_address, theme, fonts, IconThemes::System)
    }

    /// [`Painter::new`] with the icon themes it may use. With
    /// [`IconThemes::SuiteOnly`] the system is never asked for a theme.
    pub fn with_icon_themes(
        proc_address: &dyn Fn(&str) -> *const c_void,
        theme: Theme,
        fonts: TextSystem,
        icon_themes: IconThemes,
    ) -> Result<Painter, PaintError> {
        let mut backend = Backend::new(proc_address).map_err(|e| match e {
            BackendInit::Renderer(e) => PaintError::Renderer(e),
            BackendInit::Canvas(source) => PaintError::Gpu {
                what: "create the canvas",
                source,
            },
        })?;
        let max_texture_side = max_texture_side(proc_address).unwrap_or_else(|| {
            tracing::warn!(
                fallback = FALLBACK_WALLPAPER_SIDE,
                "the driver reports no GL_MAX_TEXTURE_SIZE"
            );
            FALLBACK_WALLPAPER_SIDE
        });
        let atlas_page = backend
            .create_atlas(PAGE)
            .map_err(gpu("create the glyph atlas"))?;
        let mut fonts = fonts;
        fonts.set_weights(theme.weights);
        Ok(Painter {
            backend,
            theme,
            text: fonts,
            atlas: Atlas::new(),
            atlas_page,
            blanks: HashSet::new(),
            atlas_full_warned: false,
            icons: IconCache::new(),
            bare_icons: IconCache::new(),
            bare: false,
            over: None,
            icon_dirs: default_icon_dirs(),
            icon_theme: icon_themes.resolve(crate::icon::default_theme),
            icon_themes,
            pixmaps: HashMap::new(),
            next_pixmap: 0,
            max_texture_side,
            alpha: AlphaStack::new(),
            dpr: 1.0,
            blur_available: false,
            row_warned: false,
            blur_warned: false,
            blur_depth: 0,
        })
    }

    /// Starts a frame of `logical` px at `dpr`, cleared to transparent;
    /// `blur_available` says whether the compositor blurs behind the surface.
    pub fn begin(&mut self, logical: (f32, f32), dpr: f32, blur_available: bool) {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let buffer = |side: f32| {
            let px = (side * dpr).round();
            if px.is_finite() && px >= 1.0 {
                px as u32
            } else {
                1
            }
        };
        self.dpr = dpr;
        self.blur_available = blur_available;
        self.alpha.reset();
        self.atlas.begin_frame();
        self.backend
            .begin(buffer(logical.0), buffer(logical.1), dpr);
    }

    /// Flushes the recorded commands to GL.
    pub fn end(&mut self) {
        let leaked = self.alpha.saved.len();
        if leaked > 0 {
            tracing::warn!(depth = leaked, "unbalanced push_state/pop_state");
            // `begin`'s reset clears only the current state, not femtovg's
            // save stack: unwind the leaked levels so they cannot pile up
            // across frames.
            for _ in 0..leaked {
                self.backend.restore();
            }
            self.alpha.reset();
        }
        self.backend.flush();
    }

    /// Draws `draw` into a `size` px picture and reads it back, straight
    /// alpha. Call it outside a frame, with the GL context current (as after
    /// `end`). A picture longer than the GL texture side is drawn as tiles:
    /// `draw` runs once per tile, translated so it paints in picture px.
    /// Drawing is at a dpr of 1 with no compositor blur.
    pub fn render_offscreen(
        &mut self,
        size: (u32, u32),
        mut draw: impl FnMut(&mut Painter),
    ) -> Result<Rgba8Image, PaintError> {
        let saved = (
            self.dpr,
            self.blur_available,
            std::mem::replace(&mut self.alpha, AlphaStack::new()),
        );
        self.dpr = 1.0;
        self.blur_available = false;
        let picture = render_tiled(size, self.max_texture_side, |tile| {
            let (w, h) = (tile.w, tile.h);
            let target = self
                .backend
                .begin_picture((w, h), (tile.x as f32, tile.y as f32))
                .map_err(gpu("create an offscreen picture"))?;
            draw(self);
            for _ in 0..self.alpha.saved.len() {
                self.backend.restore();
            }
            self.alpha.reset();
            self.backend
                .end_picture(target, (w, h))
                .map_err(gpu("read back an offscreen picture"))
        });
        (self.dpr, self.blur_available, self.alpha) = saved;
        picture
    }

    /// How full the one glyph atlas page is (design §9: the atlas is
    /// bounded and measured).
    pub fn atlas_usage(&self) -> AtlasUsage {
        AtlasUsage {
            glyphs: self.atlas.len(),
            texels: self.atlas.occupied_texels(),
            page_texels: u64::from(PAGE) * u64::from(PAGE),
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Swaps the theme. The text weight changes with it: lay text out again
    /// afterwards, as for a new text scale.
    pub fn set_theme(&mut self, theme: Theme) {
        self.text.set_weights(theme.weights);
        self.theme = theme;
    }

    /// The colour of `role` in the theme.
    pub fn color(&self, role: Role) -> Color {
        self.theme.color(role)
    }

    pub fn text(&mut self) -> &mut TextSystem {
        &mut self.text
    }

    pub fn fill_rounded(&mut self, rect: Rect, radius: f32, color: Color) {
        self.backend.fill_rounded(rect, radius, color);
    }

    /// Fills `rect` with a vertical linear gradient whose line runs down the
    /// rect's left edge from `from` (a y and the colour there) to `to`; past
    /// either end the end colour holds, so `rect` may be longer than the
    /// line. Colours are interpolated premultiplied, as in CSS; `opacity`
    /// applies.
    pub fn fill_vertical_gradient(&mut self, rect: Rect, from: (f32, Color), to: (f32, Color)) {
        self.backend.fill_vertical_gradient(rect, from, to);
    }

    /// Fills the rounded rect with a linear gradient along the line from
    /// point `from` to point `to` through `stops` (offsets along that line,
    /// 0..=1, in order); past either end of the line the end colour holds.
    /// No stops fill nothing; `opacity` applies. Two stops at 0 and 1 are
    /// mixed premultiplied; any other list is mixed straight by femtovg,
    /// which differs only between stops that differ in both colour and alpha.
    pub fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, Color)],
    ) {
        self.backend.fill_gradient(rect, radius, from, to, stops);
    }

    /// Takes away what was drawn under the rounded rect, as far as the
    /// current opacity says (all of it at full opacity): what lies outside
    /// stays. A shadow drawn first and erased so falls outside its box alone.
    pub fn erase_rounded(&mut self, rect: Rect, radius: f32) {
        self.backend.erase_rounded(rect, radius);
    }

    /// [`Painter::erase_rounded`] under `path`, filled non-zero: a joined
    /// glass's whole union.
    pub fn erase_path(&mut self, path: &ShapePath) {
        self.backend.erase_path(path);
    }

    /// A rounded outline of `width` centred on the rect edge.
    pub fn stroke_rounded(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        self.backend.stroke_rounded(rect, radius, width, color);
    }

    /// The Haze material over the rounded rect. Over the compositor's blur
    /// the surface is the liquid itself, so only the rim is drawn
    /// ([`Painter::rim`]); without the blur, the opaque fallback fill and
    /// the floating hairline 1 px inside the edge. No grain, no shadow, and
    /// nothing drawn outside the rect.
    pub fn haze(&mut self, rect: Rect, radius: f32) {
        let plan = HazePlan::for_(&self.theme, self.blur_available);
        if plan.rim {
            self.rim(rect, radius);
        }
        if let Some(fill) = plan.fill {
            self.backend.fill_rounded(rect, radius, fill);
        }
        if let (Some(edge), Some((edge_rect, edge_radius))) =
            (plan.edge, hairline_edge(rect, radius))
        {
            self.backend
                .stroke_rounded(edge_rect, edge_radius, HAIRLINE_WIDTH, edge);
        }
    }

    /// The opaque fill that stands for the glass; `None` over the
    /// compositor's blur.
    #[must_use]
    pub fn glass_fallback(&self) -> Option<Color> {
        HazePlan::for_(&self.theme, self.blur_available).fill
    }

    /// Fills `path` non-zero with `color`, with no haze.
    pub fn fill_path(&mut self, path: &ShapePath, color: Color) {
        self.backend.fill_path(path, color);
    }

    /// Fills `path` even-odd with `color`, with no haze: a sub-path inside
    /// another is a hole, whichever way it runs.
    pub fn fill_path_even_odd(&mut self, path: &ShapePath, color: Color) {
        self.backend.fill_path_by(path, color, true);
    }

    /// Fills `path` with a vertical gradient, `top` at y0 to `bottom` at y1
    /// (the end colours hold past them), non-zero or `even_odd`; no haze.
    pub fn fill_path_vertical_gradient(
        &mut self,
        path: &ShapePath,
        top: (f32, Color),
        bottom: (f32, Color),
        even_odd: bool,
    ) {
        self.backend.fill_path_gradient(path, top, bottom, even_odd);
    }

    /// Strokes `path` `width` logical px wide, centred on it, with round
    /// caps and round joins: a drawn glyph's lines. An open sub-path stays
    /// open, and a stroke that crosses itself is drawn once, so a translucent
    /// colour does not darken where it does.
    pub fn stroke_path(&mut self, path: &ShapePath, width: f32, color: Color) {
        self.backend.stroke_path(path, width, color);
    }

    /// Draws `run` with its top-left corner at (`x`, `y`) in `color`.
    pub fn glyphs(&mut self, run: &TextRun, x: f32, y: f32, color: Color) {
        let (coverage, colored) = self.glyph_quads(run, x, y);
        if !coverage.is_empty() || !colored.is_empty() {
            self.draw_glyph_run(coverage, colored, color);
        }
    }

    /// [`Painter::glyphs`] through `window`: what lies outside it is cut off,
    /// and the [`FADE`](crate::marquee::FADE) px beside each edge asked for
    /// (`left`, `right`) fade to nothing at that edge, in steps of 2 px (the
    /// title marquee). Each alpha of the fade is one draw.
    pub fn glyphs_windowed(
        &mut self,
        run: &TextRun,
        x: f32,
        y: f32,
        color: Color,
        window: Rect,
        left: bool,
        right: bool,
    ) {
        let (coverage, colored) = self.glyph_quads(run, x, y);
        for group in by_alpha(coverage, colored, window, left, right) {
            self.push_state();
            self.opacity(group.alpha);
            self.draw_glyph_run(group.coverage, group.colored, color);
            self.pop_state();
        }
    }

    /// Turns the ink on or off for what is drawn until the enclosing
    /// `pop_state` (off at the start of a frame). Ink is the pair of dark
    /// shadows behind text and glyphs that lift them off the liquid: set it
    /// for what lies on the liquid, not on a plate or a filled control. It
    /// draws only while the compositor blurs behind the surface.
    pub fn set_ink(&mut self, on: bool) {
        self.alpha.ink = on;
        self.alpha.own_glass = false;
    }

    /// [`Painter::set_ink`] on, for what lies on [`Painter::liquid_glass`]:
    /// that glass blurs by itself, so the ink needs no compositor blur.
    pub fn set_glass_ink(&mut self) {
        self.alpha.ink = true;
        self.alpha.own_glass = true;
    }

    /// Whether text and glyphs are drawn with their ink now.
    pub fn inking(&self) -> bool {
        self.alpha.ink
            && (self.blur_available || self.alpha.own_glass)
            && self.theme.material.ink.strength > 0.0
    }

    /// The ink's colour for a shadow of the theme under content drawn in a
    /// colour of alpha `content`: black at the shadow's alpha, its strength
    /// and the content's own.
    fn ink_color(&self, shadow: Shadow, content: f32) -> Color {
        let Color(r, g, b, a) = shadow.color;
        Color(
            r,
            g,
            b,
            (a * self.theme.material.ink.strength * content).clamp(0.0, 1.0),
        )
    }

    /// Draws every text and tinted icon in `over` from now on, each at its own
    /// alpha; `None` gives them their own colour back.
    pub fn recolor(&mut self, over: Option<Color>) {
        self.over = over;
    }

    /// While `on`, semantic icons are drawn with the heavier stroke of what
    /// lies straight on the background.
    pub fn set_bare(&mut self, on: bool) {
        self.bare = on;
    }

    /// `own` as [`Painter::recolor`] has it.
    fn recoloured(&self, own: Color) -> Color {
        self.over.map_or(own, |over| over.with_alpha(own.3))
    }

    /// Draws the glyph quads: the ink pass under the coverage glyphs when
    /// inking (the soft shadow lowered, then the tight one in place), then
    /// the glyphs. Colour glyphs get no ink.
    fn draw_glyph_run(&mut self, coverage: Vec<GlyphQuad>, colored: Vec<GlyphQuad>, color: Color) {
        let color = self.recoloured(color);
        if self.inking() && !coverage.is_empty() {
            let ink = self.theme.material.ink;
            for shadow in [ink.soft, ink.tight] {
                let quads = coverage
                    .iter()
                    .map(|q| q.lowered(shadow.offset_y))
                    .collect();
                let tone = self.ink_color(shadow, color.3);
                self.backend
                    .draw_glyphs(self.atlas_page, quads, Vec::new(), tone);
            }
        }
        self.backend
            .draw_glyphs(self.atlas_page, coverage, colored, color);
    }

    /// The atlas quads of `run` with its top-left corner at (`x`, `y`): the
    /// coverage glyphs and the colour ones.
    fn glyph_quads(&mut self, run: &TextRun, x: f32, y: f32) -> (Vec<GlyphQuad>, Vec<GlyphQuad>) {
        let mut coverage = Vec::new();
        let mut colored = Vec::new();
        for glyph in run.glyphs() {
            if let Some((quad, color)) = self.glyph_quad(glyph, run.dpr, x, y) {
                if color {
                    colored.push(quad);
                } else {
                    coverage.push(quad);
                }
            }
        }
        (coverage, colored)
    }

    /// Draws line `line` of `lines` with its top-left corner at (`x`, `y`),
    /// each glyph in the colour `ink` gives its byte; only glyphs whose x
    /// from the line's left edge lies in `xs` (logical px) are drawn. One
    /// draw per colour.
    pub fn text_line(
        &mut self,
        lines: &TextLines,
        line: usize,
        (x, y): (f32, f32),
        xs: (f32, f32),
        ink: &mut dyn FnMut(usize) -> Color,
    ) {
        let dpr = lines.dpr();
        let mut groups: Vec<(Color, Vec<GlyphQuad>, Vec<GlyphQuad>)> = Vec::new();
        for (byte, glyph) in lines.glyphs(line, (xs.0 * dpr, xs.1 * dpr)) {
            let Some((quad, colored)) = self.glyph_quad(glyph, dpr, x, y) else {
                continue;
            };
            let color = ink(byte);
            let at = match groups.iter().position(|g| g.0 == color) {
                Some(at) => at,
                None => {
                    groups.push((color, Vec::new(), Vec::new()));
                    groups.len() - 1
                }
            };
            if let Some(group) = groups.get_mut(at) {
                if colored {
                    group.2.push(quad);
                } else {
                    group.1.push(quad);
                }
            }
        }
        for (color, coverage, colored) in groups {
            self.draw_glyph_run(coverage, colored, color);
        }
    }

    /// The atlas quad of one glyph positioned from (`x`, `y`) and whether
    /// it is a colour glyph.
    fn glyph_quad(
        &mut self,
        glyph: crate::text::RunGlyph,
        dpr: f32,
        x: f32,
        y: f32,
    ) -> Option<(GlyphQuad, bool)> {
        let (ox, oy) = ((x * dpr).round(), (y * dpr).round());
        {
            let key = GlyphKey::from_cache_key(&glyph.cache_key);
            let (slot, meta) = self.glyph_slot(key, glyph.cache_key)?;
            let x0 = (ox + (glyph.x + meta.left) as f32) / dpr;
            let y0 = (oy + (glyph.y - meta.top) as f32) / dpr;
            let page = PAGE as f32;
            let (sx, sy) = (slot.x + GLYPH_PAD, slot.y + GLYPH_PAD);
            let quad = GlyphQuad {
                x0,
                y0,
                x1: x0 + meta.width as f32 / dpr,
                y1: y0 + meta.height as f32 / dpr,
                s0: sx as f32 / page,
                t0: sy as f32 / page,
                s1: (sx + meta.width) as f32 / page,
                t1: (sy + meta.height) as f32 / page,
            };
            Some((quad, meta.color))
        }
    }

    /// The atlas slot of a glyph, rasterising and uploading it on a miss.
    fn glyph_slot(
        &mut self,
        key: GlyphKey,
        cache_key: cosmic_text::CacheKey,
    ) -> Option<(crate::atlas::Slot, GlyphMeta)> {
        if let Some((slot, meta)) = self.atlas.get(&key) {
            return Some((slot, *meta));
        }
        if self.blanks.contains(&key) {
            return None;
        }
        let Some(bitmap) = self.text.rasterise(cache_key) else {
            if self.blanks.len() >= BLANK_LIMIT {
                self.blanks.clear();
            }
            self.blanks.insert(key);
            return None;
        };
        let meta = GlyphMeta {
            left: bitmap.left,
            top: bitmap.top,
            width: bitmap.width,
            height: bitmap.height,
            color: bitmap.color,
        };
        let Some(slot) = self.atlas.insert(
            key,
            bitmap.width + 2 * GLYPH_PAD,
            bitmap.height + 2 * GLYPH_PAD,
            meta,
        ) else {
            if !self.atlas_full_warned {
                self.atlas_full_warned = true;
                tracing::warn!(
                    glyphs = self.atlas.len(),
                    "the glyph atlas is full this frame; glyphs are skipped"
                );
            }
            return None;
        };
        // The padding is cleared with the glyph so an evicted neighbour's
        // texels never show at the edge.
        let (pw, ph) = (slot.w, slot.h);
        let mut padded = vec![0u8; pw as usize * ph as usize * 4];
        let row = bitmap.width as usize * 4;
        for (y, src) in bitmap.rgba.chunks_exact(row).enumerate() {
            let at = ((y + GLYPH_PAD as usize) * pw as usize + GLYPH_PAD as usize) * 4;
            if let Some(dst) = padded.get_mut(at..at + row) {
                dst.copy_from_slice(src);
            }
        }
        if let Err(err) =
            self.backend
                .update_image(self.atlas_page, (slot.x, slot.y), (pw, ph), &padded)
        {
            // Roll the insert back: a live entry would draw stale texels.
            self.atlas.remove(&key);
            tracing::warn!(error = %err, "cannot upload a glyph to the atlas");
            return None;
        }
        Some((slot, meta))
    }

    /// Draws an icon fitted and centred in `rect`. Semantic (Lucide) icons
    /// are white and take `tint`; theme icons and pixmaps keep their own
    /// colours unless tinted.
    pub fn icon(&mut self, key: &IconKey, rect: Rect, tint: Option<Color>) {
        let tint = tint.map_or(WHITE, |own| self.recoloured(own));
        if let IconKey::Pixmap(id) = key {
            self.draw_pixmap(*id, rect, tint);
            return;
        }
        let size = device_size(rect, self.dpr);
        let bare = self.bare && matches!(key, IconKey::Semantic(_));
        let cached = match self.icons_of(bare).get(key, size) {
            Some(cached) => cached.texture,
            None => {
                let texture = self.load_icon(key, size, bare);
                let evicted = self.icons_of(bare).insert(key.clone(), size, texture);
                if let Some(evicted) = evicted {
                    self.backend.delete_image(evicted);
                }
                texture
            }
        };
        let Some((image, w, h)) = cached else {
            // Another application's icon that cannot be drawn leaves no hole.
            if matches!(key, IconKey::Theme(_) | IconKey::File(_)) {
                self.icon(&IconKey::Semantic(MISSING_ICON), rect, Some(tint));
            }
            return;
        };
        let (lw, lh) = (w as f32 / self.dpr, h as f32 / self.dpr);
        let placed = Rect {
            x: rect.x + (rect.w - lw) / 2.0,
            y: rect.y + (rect.h - lh) / 2.0,
            w: lw,
            h: lh,
        };
        if self.inking() && matches!(key, IconKey::Semantic(_)) {
            let ink = self.theme.material.ink;
            for shadow in [ink.soft, ink.tight] {
                let tone = self.ink_color(shadow, tint.3);
                let lowered = Rect {
                    y: placed.y + shadow.offset_y,
                    ..placed
                };
                self.backend.fill_image(lowered, 0.0, image, lowered, tone);
            }
        }
        self.backend.fill_image(placed, 0.0, image, placed, tint);
    }

    /// The cache of the semantic icons in their `bare` stroke, or of every
    /// icon as it ships.
    fn icons_of(&mut self, bare: bool) -> &mut IconCache<ImageHandle> {
        if bare {
            &mut self.bare_icons
        } else {
            &mut self.icons
        }
    }

    /// Resolves, rasterises and uploads a file icon, with the `bare` stroke or
    /// its own; `None` is cached so a missing icon is warned about once.
    fn load_icon(
        &mut self,
        key: &IconKey,
        size: u32,
        bare: bool,
    ) -> Option<(ImageHandle, u32, u32)> {
        let path = match key {
            IconKey::Semantic(name) => semantic_path(&self.icon_dirs, name),
            IconKey::Theme(name) => self
                .icon_themes
                .path(|| theme_path(self.icon_theme.as_deref(), name, size)),
            IconKey::File(path) => file_path(path),
            IconKey::Pixmap(_) => None,
        };
        let Some(path) = path else {
            tracing::warn!(icon = ?key, "no such icon");
            return None;
        };
        let image = match rasterise_file(&path, size, bare.then_some(bare_material::ICON_STROKE)) {
            Ok(image) => image,
            Err(err) => {
                tracing::warn!(icon = ?key, error = %err, "cannot rasterise the icon");
                return None;
            }
        };
        match self.backend.create_image(
            image.width,
            image.height,
            &image.rgba,
            ImageKind::Premultiplied,
        ) {
            Ok(handle) => Some((handle, image.width, image.height)),
            Err(err) => {
                tracing::warn!(icon = ?key, error = %err, "cannot upload the icon");
                None
            }
        }
    }

    /// Draws an uploaded pixmap stretched over `rect` at `alpha`.
    pub fn image(&mut self, id: PixmapId, rect: Rect, alpha: f32) {
        self.draw_pixmap(id, rect, WHITE.with_alpha(alpha));
    }

    fn draw_pixmap(&mut self, id: PixmapId, rect: Rect, tint: Color) {
        match self.pixmaps.get(&id) {
            Some(&image) => self.backend.fill_image(rect, 0.0, image, rect, tint),
            None => tracing::debug!(?id, "drawing a released pixmap"),
        }
    }

    /// Draws an uploaded picture of `size` px inside `rect` rounded by
    /// `radius`: scaled to cover it from its top left corner and cut to its
    /// shape, so nothing is stretched. A released id draws nothing.
    pub fn picture(&mut self, id: PixmapId, rect: Rect, radius: f32, size: (u32, u32)) {
        match self.pixmaps.get(&id) {
            Some(&image) => {
                let placement = cover_placement(rect, size);
                self.backend
                    .fill_image(rect, radius, image, placement, WHITE);
            }
            None => tracing::debug!(?id, "drawing a released pixmap"),
        }
    }

    /// Whether the icon theme has an icon `name` near `size` device px, so
    /// a caller can choose a fallback before a frame draws nothing. A
    /// filesystem lookup through the theme's index; call it when a list
    /// changes, not per frame.
    #[must_use]
    pub fn has_theme_icon(&self, name: &str, size: u32) -> bool {
        self.icon_themes
            .path(|| theme_path(self.icon_theme.as_deref(), name, size))
            .is_some()
    }

    /// Uploads an ARGB32 pixmap (network byte order, as StatusNotifierItem
    /// and notification images carry it).
    pub fn upload_pixmap(
        &mut self,
        argb: &[u8],
        width: u32,
        height: u32,
    ) -> Result<PixmapId, PaintError> {
        let rgba = argb_to_rgba(argb, width, height)?;
        let image = self
            .backend
            .create_image(width, height, &rgba, ImageKind::Straight)
            .map_err(gpu("upload a pixmap"))?;
        Ok(self.register_pixmap(image))
    }

    /// Uploads a straight (not premultiplied) RGBA8 image, such as the
    /// overview's opaque workspace preview, sides up to 2048 px. Freed with
    /// `release_pixmap`; draw it with `image` or an `Image` view.
    pub fn upload_rgba(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<PixmapId, PaintError> {
        check_rgba(rgba.len(), width, height)?;
        let image = self
            .backend
            .create_image(width, height, rgba, ImageKind::Straight)
            .map_err(gpu("upload an RGBA image"))?;
        Ok(self.register_pixmap(image))
    }

    /// Uploads a wallpaper: opaque straight RGBA texels at the output's
    /// device size, each side up to the GL context's maximum texture side
    /// (not the 2048 px of `upload_pixmap`). Freed with `release_pixmap`.
    pub fn upload_wallpaper(
        &mut self,
        rgba: &[u8],
        width: u32,
        height: u32,
    ) -> Result<PixmapId, PaintError> {
        check_wallpaper(rgba.len(), width, height, self.max_texture_side)?;
        let image = self
            .backend
            .create_image(width, height, rgba, ImageKind::Straight)
            .map_err(gpu("upload a wallpaper"))?;
        Ok(self.register_pixmap(image))
    }

    /// Draws an uploaded wallpaper over `dest` as it is: no tint, at full
    /// opacity whatever `opacity` is in effect, and without the
    /// antialiased fringe a path fill adds at its edges. A released id
    /// draws nothing.
    pub fn draw_wallpaper(&mut self, id: PixmapId, dest: Rect) {
        let Some(&image) = self.pixmaps.get(&id) else {
            tracing::debug!(?id, "drawing a released wallpaper");
            return;
        };
        self.backend.save();
        self.backend.set_global_alpha(1.0);
        self.backend.blit_image(dest, image);
        self.backend.restore();
    }

    /// Keeps an uploaded texture under a fresh id.
    fn register_pixmap(&mut self, image: ImageHandle) -> PixmapId {
        self.next_pixmap = self.next_pixmap.wrapping_add(1);
        let id = PixmapId(self.next_pixmap);
        if let Some(stale) = self.pixmaps.insert(id, image) {
            self.backend.delete_image(stale);
        }
        id
    }

    /// Shows the GL texture `texture` of `size` px (straight RGBA8, top row
    /// first), which the caller owns and deletes, as a pixmap: a video
    /// frame drawn into it outside the painter. [`Painter::release_pixmap`]
    /// forgets it without deleting the texture.
    pub fn adopt_texture(
        &mut self,
        texture: std::num::NonZeroU32,
        size: (u32, u32),
    ) -> Result<PixmapId, PaintError> {
        let image = self
            .backend
            .adopt_texture(texture, size.0, size.1)
            .map_err(gpu("adopt a texture"))?;
        Ok(self.register_pixmap(image))
    }

    /// Frees an uploaded pixmap's texture (only forgets an adopted one);
    /// drawing it afterwards draws nothing.
    pub fn release_pixmap(&mut self, id: PixmapId) {
        if let Some(image) = self.pixmaps.remove(&id) {
            self.backend.delete_image(image);
        }
    }

    /// `push_state` plus a rounded-rect clip.
    pub fn push_clip(&mut self, rect: Rect, radius: f32) {
        self.push_state();
        self.backend.clip_rounded(rect, radius);
    }

    pub fn pop_clip(&mut self) {
        self.pop_state();
    }

    /// Saves clip, transform and opacity until the matching `pop_state`.
    pub fn push_state(&mut self) {
        self.backend.save();
        self.alpha.push();
    }

    pub fn pop_state(&mut self) {
        self.backend.restore();
        self.alpha.pop();
    }

    /// Multiplies the alpha of subsequent draws until the enclosing
    /// `pop_state` / `pop_clip` (or the next `begin`).
    pub fn opacity(&mut self, multiply: f32) {
        let alpha = self.alpha.multiply(multiply);
        self.backend.set_global_alpha(alpha);
    }

    /// Moves subsequent draws by (`dx`, `dy`) logical px, rounded to device
    /// px; scoped by the enclosing `push_state` / `pop_state`.
    pub fn translate(&mut self, dx: f32, dy: f32) {
        let snap = |v: f32| {
            let px = (v * self.dpr).round() / self.dpr;
            if px.is_finite() {
                px
            } else {
                0.0
            }
        };
        self.backend.translate(snap(dx), snap(dy));
    }

    /// Draws a row through a window that cuts it: `draw` paints the whole
    /// row, and the window shows it with a progressive blur and fade at the
    /// sides that cut. A side with no cut shows the row sharp to the window's
    /// edge. If the GPU images cannot be made, the window hard-clips the row.
    pub fn cut_row(&mut self, row: &CutRow, draw: &mut dyn FnMut(&mut Painter)) {
        let window = row.window;
        if !(window.w > 0.0 && window.h > 0.0) {
            return;
        }
        let layers = if blur_nested(self.blur_depth) {
            None
        } else {
            self.row_layers(row)
        };
        if let Some(layers) = layers {
            let dpr = self.dpr;
            let (ox, oy) = (
                (row.image.x * dpr).floor() / dpr,
                (row.image.y * dpr).floor() / dpr,
            );
            self.push_state();
            self.backend.begin_row(&layers, (ox, oy), dpr);
            self.alpha.current = 1.0;
            self.blur_depth += 1;
            draw(self);
            self.blur_depth -= 1;
            self.backend.end_row();
            self.pop_state();
            let band = soft_edge::band_width(window.w);
            let stops = [0, 1, 2, 3].map(|k| soft_edge::level_stops(k, window.w, band, row.cuts));
            self.backend.compose_row(
                &layers,
                SOFT_SIGMAS.map(|s| s * dpr),
                ((window.x - ox) * dpr, window.w * dpr),
                &stops,
            );
            let (w, h) = layers.size();
            let drawn = Rect {
                x: ox,
                y: oy,
                w: w as f32 / dpr,
                h: h as f32 / dpr,
            };
            self.push_clip(window, row.radius);
            self.backend.draw_row(&layers, drawn);
            self.pop_clip();
        } else {
            self.push_clip(window, row.radius);
            draw(self);
            self.pop_clip();
        }
    }

    /// Draws `draw` through a uniform Gaussian blur of `sigma` logical px:
    /// an offscreen layer of `rect` (cut to the GPU's texture side), blurred
    /// and drawn back at the current opacity. femtovg's blur is exact only up
    /// to a sigma of [`MAX_TAP_SIGMA_PX`] buffer px, so a stronger blur draws
    /// the layer at `1 / k` of the resolution (see [`blur_plan`]) and scales
    /// it back up. With `sigma` near 0, or when the layer cannot be made, it
    /// draws plainly. `rect` should hold what `draw` paints, plus the blur's
    /// reach (about 3 `sigma`).
    pub fn blurred(&mut self, rect: Rect, sigma: f32, draw: &mut dyn FnMut(&mut Painter)) {
        match layer_filter(sigma * self.dpr) {
            Some(filter) => self.offscreen(rect, Some(filter), draw),
            None => draw(self),
        }
    }

    /// Draws `draw` in an offscreen layer of `rect` and back at the current
    /// opacity, so what it paints fades as one thing; through a blur of
    /// `sigma` logical px when the sigma is worth one. Inside another layer
    /// or blur, and when the layer cannot be made, it draws plainly. `rect`
    /// should hold what `draw` paints, plus the blur's reach (about 3
    /// `sigma`).
    pub fn layer(&mut self, rect: Rect, sigma: f32, draw: &mut dyn FnMut(&mut Painter)) {
        self.offscreen(rect, layer_filter(sigma * self.dpr), draw);
    }

    /// The shared body of [`Painter::layer`] and [`Painter::blurred`]: draws
    /// `draw` in a layer of `rect` and back through `filter`, as
    /// [`layer_filter`] gives it; or plainly when no layer is to be had.
    fn offscreen(
        &mut self,
        rect: Rect,
        filter: Option<(u32, f32)>,
        draw: &mut dyn FnMut(&mut Painter),
    ) {
        if !self.offscreen_in(rect, filter, draw) {
            draw(self);
        }
    }

    /// [`Painter::offscreen`] that draws nothing and says so when no layer is
    /// to be had, for what cannot be drawn plainly.
    pub(crate) fn offscreen_in(
        &mut self,
        rect: Rect,
        filter: Option<(u32, f32)>,
        draw: &mut dyn FnMut(&mut Painter),
    ) -> bool {
        let scale = self.dpr / filter.map_or(1, |(k, _)| k) as f32;
        let made = if blur_nested(self.blur_depth) {
            None
        } else {
            self.blur_layer(rect, scale)
        };
        let Some((layer, origin)) = made else {
            return false;
        };
        self.push_state();
        self.backend.begin_blur(&layer, origin, scale);
        self.alpha.current = 1.0;
        self.blur_depth += 1;
        draw(self);
        self.blur_depth -= 1;
        self.backend.end_blur();
        self.pop_state();
        let (w, h) = layer.size();
        let drawn = Rect {
            x: origin.0,
            y: origin.1,
            w: w as f32 / scale,
            h: h as f32 / scale,
        };
        match filter {
            Some((_, sigma_layer)) => self.backend.draw_blur(&layer, sigma_layer, drawn),
            None => self.backend.draw_layer(&layer, drawn),
        }
        true
    }

    /// The offscreen pair for a layer of `rect` at `scale` buffer px per
    /// logical px and the logical origin of its pixels, or `None` for plain
    /// drawing (warned once per painter).
    fn blur_layer(
        &mut self,
        rect: Rect,
        scale: f32,
    ) -> Option<(crate::backend::BlurLayer, (f32, f32))> {
        let (w, h, origin) = layer_px(rect, scale, self.max_texture_side)?;
        let layer = self.backend.blur_layer(w, h);
        if layer.is_none() && !self.blur_warned {
            self.blur_warned = true;
            tracing::warn!(w, h, "cannot make the blur images; layers are drawn plain");
        }
        Some((layer?, origin))
    }

    /// The offscreen images for `row`, or `None` for a hard clip: no cut, a
    /// row too big for the GPU, or an image that cannot be made (warned
    /// once per painter).
    fn row_layers(&mut self, row: &CutRow) -> Option<crate::backend::RowLayers> {
        if !(row.cuts.left || row.cuts.right) {
            return None;
        }
        let dpr = self.dpr;
        let side = |len: f32, at: f32| {
            let origin = (at * dpr).floor();
            let end = ((at + len) * dpr).ceil();
            let px = end - origin;
            (px.is_finite() && px >= 1.0 && px <= self.max_texture_side as f32).then_some(px as u32)
        };
        let (w, h) = (
            side(row.image.w, row.image.x)?,
            side(row.image.h, row.image.y)?,
        );
        let layers = self.backend.row_layers(w, h);
        if layers.is_none() && !self.row_warned {
            self.row_warned = true;
            tracing::warn!(
                w,
                h,
                "cannot make the row images; cut rows are hard-clipped"
            );
        }
        layers
    }

    /// Scales subsequent draws by (`sx`, `sy`) about the origin of the
    /// current transform (translate first to scale about a point); scoped by
    /// the enclosing `push_state` / `pop_state`.
    pub fn scale(&mut self, sx: f32, sy: f32) {
        self.backend.scale(sx, sy);
    }

    /// Scales subsequent draws by `s` about (`cx`, `cy`), for the press
    /// recoil; scoped by the enclosing `push_state` / `pop_state`.
    pub fn scale_about(&mut self, cx: f32, cy: f32, s: f32) {
        self.backend.scale_about(cx, cy, s);
    }

    /// Turns subsequent draws by `degrees` (clockwise) about (`cx`, `cy`),
    /// for a glyph that turns; scoped by the enclosing `push_state` /
    /// `pop_state`. A non-finite angle turns nothing.
    pub fn rotate_about(&mut self, cx: f32, cy: f32, degrees: f32) {
        if degrees.is_finite() && cx.is_finite() && cy.is_finite() {
            self.backend.rotate_about(cx, cy, degrees);
        }
    }
}

/// Where a picture of `size` px is mapped so that it covers `rect` from its
/// top left corner and keeps its shape: scaled by the larger of the two side
/// ratios, so the excess falls past the right or the bottom edge. A picture
/// with a zero side has no shape to keep and is mapped onto `rect`.
pub(crate) fn cover_placement(rect: Rect, size: (u32, u32)) -> Rect {
    let (width, height) = size;
    if width == 0 || height == 0 {
        return rect;
    }
    let (width, height) = (width as f32, height as f32);
    let scale = (rect.w / width).max(rect.h / height);
    Rect {
        x: rect.x,
        y: rect.y,
        w: width * scale,
        h: height * scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The login screen's painter must not ask the system for an icon theme:
    /// the lookup (GTK settings files, `gsettings`) is a closure here, so the
    /// test sees whether it ran without anything being spawned.
    #[test]
    fn suite_only_icon_themes_never_consult_the_system_lookup() {
        let asked = std::cell::Cell::new(0);
        let lookup = || {
            asked.set(asked.get() + 1);
            Some("Adwaita".to_owned())
        };
        assert_eq!(IconThemes::SuiteOnly.resolve(lookup), None);
        assert_eq!(asked.get(), 0, "the default-theme lookup was not run");
        // Nor is a theme icon looked for in the XDG directories.
        let find = || {
            asked.set(asked.get() + 1);
            Some(PathBuf::from("/usr/share/icons/hicolor/48x48/apps/a.png"))
        };
        assert_eq!(IconThemes::SuiteOnly.path(find), None);
        assert_eq!(asked.get(), 0, "no XDG icon directory was looked at");
    }

    /// The shell's path is what it was: the lookup runs once and its answer
    /// is the theme, and a theme icon is looked for.
    #[test]
    fn system_icon_themes_use_the_lookup_as_before() {
        let asked = std::cell::Cell::new(0);
        let theme = IconThemes::System.resolve(|| {
            asked.set(asked.get() + 1);
            Some("Adwaita".to_owned())
        });
        assert_eq!(theme.as_deref(), Some("Adwaita"));
        assert_eq!(asked.get(), 1);
        assert_eq!(IconThemes::System.resolve(|| None), None);
        let file = PathBuf::from("/usr/share/icons/hicolor/48x48/apps/a.png");
        assert_eq!(IconThemes::System.path(|| Some(file.clone())), Some(file));
        assert_eq!(IconThemes::default(), IconThemes::System);
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_wide_picture_covers_from_the_top_left() {
        let placed = cover_placement(rect(10.0, 20.0, 80.0, 64.0), (640, 320));
        assert_eq!(placed, rect(10.0, 20.0, 128.0, 64.0));
    }

    #[test]
    fn a_tall_picture_covers_from_the_top_left() {
        let placed = cover_placement(rect(0.0, 0.0, 80.0, 64.0), (100, 400));
        assert_eq!(placed, rect(0.0, 0.0, 80.0, 320.0));
    }

    #[test]
    fn a_picture_without_a_size_fills_the_rect() {
        let slot = rect(10.0, 20.0, 80.0, 64.0);
        assert_eq!(cover_placement(slot, (0, 5)), slot);
        assert_eq!(cover_placement(slot, (5, 0)), slot);
    }

    #[test]
    fn a_blur_inside_a_blur_draws_plain() {
        // Only the outermost layer is made: femtovg's offscreen targets do
        // not nest.
        assert!(!blur_nested(0));
        assert!(blur_nested(1));
        assert!(blur_nested(2));
    }

    #[test]
    fn a_layer_blurs_only_when_the_sigma_is_worth_it() {
        for sigma in [0.0, 0.49, f32::NAN, -1.0] {
            assert_eq!(layer_filter(sigma), None, "{sigma}");
        }
        assert_eq!(layer_filter(0.5), Some((1, 0.5)));
        assert_eq!(layer_filter(18.0), Some(blur_plan(18.0)));
        // A layer begun inside another one draws plainly, as a blur does.
        assert!(blur_nested(1));
    }

    #[test]
    fn a_strong_blur_is_drawn_at_a_lower_resolution_to_keep_its_sigma() {
        // Up to the filter's own limit nothing changes.
        assert_eq!(blur_plan(4.0), (1, 4.0));
        assert_eq!(blur_plan(8.0), (1, 8.0));
        // 12 logical px at 1.5 is 18 buffer px: a third of the resolution, sigma 6.
        let (k, sigma) = blur_plan(18.0);
        assert_eq!(k, 3);
        assert!((sigma * k as f32 - 18.0).abs() < 1e-4);
        for px in [8.5, 12.0, 18.0, 24.0, 40.0] {
            let (k, sigma) = blur_plan(px);
            assert!(sigma <= MAX_TAP_SIGMA_PX + 1e-4, "{px}: {sigma}");
            assert!((sigma * k as f32 - px).abs() < 1e-3);
        }
        // The layer has 1 / k of the pixels: 276 x 292 logical px at scale 1.5 / 3.
        let rect = Rect {
            x: 0.0,
            y: 0.0,
            w: 276.0,
            h: 292.0,
        };
        let (w, h, _) = layer_px(rect, 1.5 / 3.0, 4096).expect("fits");
        assert_eq!((w, h), (138, 146));
    }

    #[test]
    fn a_blur_layer_is_cut_to_whole_pixels_and_to_the_gpu() {
        let rect = Rect {
            x: 10.3,
            y: 5.0,
            w: 100.0,
            h: 50.0,
        };
        let (w, h, origin) = layer_px(rect, 2.0, 4096).expect("fits");
        assert_eq!((w, h), (201, 100));
        assert_eq!(origin, (10.0, 5.0));
        assert!(layer_px(rect, 2.0, 150).is_none(), "too wide for the GPU");
        let empty = Rect { w: 0.0, ..rect };
        assert!(layer_px(empty, 2.0, 4096).is_none());
        let nan = Rect {
            x: f32::NAN,
            ..rect
        };
        assert!(layer_px(nan, 2.0, 4096).is_none());
    }

    #[test]
    fn opacity_multiplies_and_is_scoped() {
        let mut a = AlphaStack::new();
        assert_eq!(a.multiply(0.5), 0.5);
        assert_eq!(a.multiply(0.5), 0.25);
        a.push();
        assert_eq!(a.multiply(0.5), 0.125);
        a.pop();
        assert_eq!(a.current, 0.25);
        a.push();
        a.reset();
        assert_eq!(a.current, 1.0);
        assert!(a.saved.is_empty());
    }

    #[test]
    fn ink_is_scoped_with_the_state_and_off_at_a_frame_start() {
        let mut a = AlphaStack::new();
        assert!(!a.ink);
        a.ink = true;
        a.push();
        a.ink = false;
        a.pop();
        assert!(a.ink);
        a.reset();
        assert!(!a.ink);
    }

    #[test]
    fn an_ink_quad_is_the_glyph_quad_lowered() {
        let q = GlyphQuad {
            x0: 1.0,
            y0: 2.0,
            x1: 3.0,
            y1: 5.0,
            s0: 0.1,
            t0: 0.2,
            s1: 0.3,
            t1: 0.4,
        };
        let low = q.lowered(1.0);
        assert_eq!((low.y0, low.y1, low.x0, low.t1), (3.0, 6.0, 1.0, 0.4));
    }

    #[test]
    fn opacity_is_clamped_to_the_unit_range() {
        let mut a = AlphaStack::new();
        assert_eq!(a.multiply(2.0), 1.0);
        assert_eq!(a.multiply(f32::NAN), 0.0);
    }

    #[test]
    fn argb_pixmaps_become_straight_rgba() {
        // Two pixels in network byte order: opaque red, half-transparent blue.
        let argb = [255, 255, 0, 0, 128, 0, 0, 255];
        assert_eq!(
            argb_to_rgba(&argb, 2, 1).ok(),
            Some(vec![255, 0, 0, 255, 0, 0, 255, 128])
        );
    }

    #[test]
    fn argb_pixmaps_of_the_wrong_length_or_size_are_refused() {
        assert!(matches!(
            argb_to_rgba(&[0; 7], 2, 1),
            Err(PaintError::Pixmap { .. })
        ));
        assert!(matches!(
            argb_to_rgba(&[], 0, 0),
            Err(PaintError::Pixmap { .. })
        ));
        let huge = MAX_PIXMAP_SIDE + 1;
        assert!(matches!(
            argb_to_rgba(&[], huge, 1),
            Err(PaintError::Pixmap { .. })
        ));
    }

    #[test]
    fn rgba_images_need_whole_texels_within_the_pixmap_limit() {
        assert!(check_rgba(8, 2, 1).is_ok());
        assert!(check_rgba(4 * MAX_PIXMAP_SIDE as usize, MAX_PIXMAP_SIDE, 1).is_ok());
        for (len, w, h) in [
            (7, 2, 1),
            (0, 0, 1),
            (0, 1, 0),
            (0, MAX_PIXMAP_SIDE + 1, 1),
            (usize::MAX, u32::MAX, u32::MAX),
        ] {
            assert!(matches!(
                check_rgba(len, w, h),
                Err(PaintError::Pixmap { .. })
            ));
        }
    }

    #[test]
    fn wallpapers_up_to_the_gl_side_pass_beyond_the_pixmap_limit() {
        let (w, h) = (MAX_PIXMAP_SIDE * 2, 3);
        let len = w as usize * h as usize * 4;
        assert!(check_wallpaper(len, w, h, FALLBACK_WALLPAPER_SIDE).is_ok());
        assert!(
            check_wallpaper(4, 1, 1, 1).is_ok(),
            "the limit is inclusive"
        );
    }

    #[test]
    fn oversize_or_empty_wallpapers_are_refused() {
        let over = FALLBACK_WALLPAPER_SIDE + 1;
        for (w, h) in [(over, 1), (1, over), (0, 1), (1, 0)] {
            assert!(matches!(
                check_wallpaper(0, w, h, FALLBACK_WALLPAPER_SIDE),
                Err(PaintError::WallpaperTooLarge { max_side, .. })
                    if max_side == FALLBACK_WALLPAPER_SIDE
            ));
        }
    }

    #[test]
    fn wallpapers_of_the_wrong_length_are_refused() {
        assert!(matches!(
            check_wallpaper(7, 2, 1, 16),
            Err(PaintError::WallpaperTexels { len: 7, .. })
        ));
        assert!(matches!(
            check_wallpaper(usize::MAX, u32::MAX, u32::MAX, u32::MAX),
            Err(PaintError::WallpaperTexels { .. })
        ));
    }
}
