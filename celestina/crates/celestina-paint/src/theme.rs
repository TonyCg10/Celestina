//! The theme the painter and the UI tree draw with: one colour per semantic
//! role plus the shape, density, type and motion scalars.
//!
//! The theme is built from `celestina_tokens::DARK`, the crate's scalar
//! modules (`radius`, `spacing`, `type_scale`, `motion`, `control`,
//! `opacity`, `material`), which are generated from `celestina-style/tokens.toml`,
//! and a [`MaterialStyle`] of overrides (what Cuprita changes); no value lives
//! here.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_tokens::{
    accent as recipe, control, material, motion, opacity, radius, ref_palette as reference,
    type_scale, type_scale::window, Density, Metrics, Rgba, Roundness, Scheme,
};

use crate::color::Color;
use crate::contrast::{mix, ratio, readable, states, WHITE};
use crate::shadow::Shadow;
use crate::text::{bare_weight, MAX_WEIGHT, MIN_WEIGHT};

/// How far a hover or press fill is from its rest, as a WCAG ratio.
const STATE_RATIO: f32 = 1.15;
/// The floor of a link over the window.
const TEXT_RATIO: f32 = 4.5;
/// The floor of a focus ring or a slider knob.
const GRAPHIC_RATIO: f32 = 3.0;
/// A muted slider's fill: white at this alpha.
const MUTED_FILL_ALPHA: f32 = 0.30;

/// A semantic colour role.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Canvas,
    Card,
    TextHi,
    TextLo,
    TextFaint,
    Accent,
    AccentInk,
    Divider,
    /// The hairline that has to read over a picture, such as a thumbnail's
    /// edge (the scheme's `divider_strong`).
    DividerStrong,
    ControlFill,
    ControlHover,
    ControlPressed,
    FocusRing,
    GlassTint,
    GlassFallback,
    Danger,
    /// The dim under a modal layer (the scheme's `scrim`).
    Scrim,
    /// Ink on a [`Role::Danger`] fill (the scheme's `danger_ink`).
    DangerInk,
    /// The danger card's fill (the scheme's `danger_fill`).
    DangerFill,
    /// The danger card's outline (the scheme's `danger_border`).
    DangerBorder,
    /// Text on the danger card (the scheme's `danger_fill_ink`).
    DangerFillInk,
    /// The soft accent wash behind the current row (the scheme's
    /// `accent_soft`).
    AccentSoft,
    /// The one-px outline of the soft accent wash (the scheme's
    /// `accent_soft_border`).
    AccentSoftBorder,
    /// A finished action's mark, such as a copy done (the scheme's
    /// `success`).
    Success,
    /// The accent as a link, one step lighter (the scheme's `accent_link`).
    AccentLink,
    /// The cyan of connected hardware (the scheme's `glyph_device`).
    GlyphDevice,
    /// The floor that keeps text readable over artwork (the scheme's
    /// `media_scrim`).
    MediaScrim,
    /// The played part of a media progress bar (the scheme's
    /// `media_progress`).
    MediaProgress,
    /// The track of a media progress bar (the scheme's
    /// `media_progress_track`).
    MediaProgressTrack,
    /// The placeholder artwork gradient's first stop (the scheme's
    /// `media_artwork_start`).
    MediaArtworkStart,
    /// The placeholder artwork gradient's middle stop (the scheme's
    /// `media_artwork_mid`).
    MediaArtworkMid,
    /// The placeholder artwork gradient's last stop (the scheme's
    /// `media_artwork_end`).
    MediaArtworkEnd,
    /// The media surface gradient's first stop (the scheme's
    /// `media_surface_start`).
    MediaSurfaceStart,
    /// The media surface gradient's middle stop (the scheme's
    /// `media_surface_mid`).
    MediaSurfaceMid,
    /// The media surface gradient's last stop (the scheme's
    /// `media_surface_end`).
    MediaSurfaceEnd,
    /// The warning tone (the scheme's `warning`).
    Warning,
    /// A bar piece under the pointer (the scheme's `piece_hover`).
    PieceHover,
    /// A bar piece pressed or held open on its sheet (the scheme's
    /// `piece_pressed`): stronger than its hover.
    PiecePressed,
    /// A list or menu row under the pointer, or the row a selection rests on
    /// (the scheme's `content_hover`).
    RowHover,
    /// A list or menu row pressed (the scheme's `pressed_wash`): stronger
    /// than its hover.
    RowPressed,
    /// A card's hairline, level 1 (the scheme's `hairline_card`).
    HairlineCard,
    /// A control's hairline at rest, level 2 (the scheme's
    /// `hairline_control`).
    HairlineControl,
    /// A control's hairline under the pointer (the scheme's
    /// `hairline_control_hover`).
    HairlineControlHover,
    /// A floating surface's hairline, level 3 (the scheme's
    /// `hairline_floating`).
    HairlineFloating,
    /// An application window's tint over the compositor's blur, level 0
    /// (the scheme's `compositor_glass_tint`).
    CompositorGlassTint,
    /// An application window's hairline, level 0 (the scheme's
    /// `hairline_window`).
    HairlineWindow,
    /// The hairline of a control whose edge is its only boundary: a check
    /// capsule when off, a slider's channel, a field (the scheme's
    /// `hairline_control_strong`).
    HairlineControlStrong,
    /// That hairline under the pointer, and while the control is pressed (the
    /// scheme's `hairline_control_strong_hover`).
    HairlineControlStrongHover,
    /// A danger fill under the pointer (the scheme's `danger_hover`).
    DangerHover,
    /// A danger fill pressed (the scheme's `danger_pressed`).
    DangerPressed,
    /// An accent fill under the pointer (the scheme's `accent_hover`).
    AccentHover,
    /// An accent fill pressed (the scheme's `accent_pressed`).
    AccentPressed,
    /// A disabled primary action's fill (the scheme's
    /// `accent_disabled_fill`).
    AccentDisabledFill,
    /// A disabled primary action's ink (the scheme's `accent_disabled_ink`).
    AccentDisabledInk,
    /// A text field's fill (the scheme's `input_fill`).
    InputFill,
    /// A plate with no fill of its own under the pointer: a text-only or icon
    /// button, a segment, a navigation row (the scheme's `surface_hover`).
    SurfaceHover,
    /// The wash behind the chosen one of a set: a row, a segment, a tile.
    SelectedWash,
    /// The leading bar of a chosen row and the outline of a chosen tile.
    SelectedBar,
    /// A slider's knob over its accent fill; muted, the knob is
    /// [`Role::TextHi`].
    SliderKnob,
    /// A muted slider's fill.
    SliderFillMuted,
    /// An application window's fill when the compositor cannot blur behind
    /// it (the scheme's `compositor_glass_fallback`).
    CompositorGlassFallback,
    /// The current row of a menu, under its accent text (the scheme's
    /// `badge_accent_fill`).
    BadgeAccentFill,
    /// The blue icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_blue`).
    GlyphAccentBlue,
    /// The violet icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_violet`).
    GlyphAccentViolet,
    /// The cyan icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_cyan`).
    GlyphAccentCyan,
    /// The green icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_green`).
    GlyphAccentGreen,
    /// The amber icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_amber`).
    GlyphAccentAmber,
    /// The coral icon accent: a graph's kind colour, a usage tone (the
    /// scheme's `glyph_accent_coral`).
    GlyphAccentCoral,
    /// Code keywords (the scheme's `code_keyword`).
    CodeKeyword,
    /// Code string literals (the scheme's `code_string`).
    CodeString,
    /// Code numbers (the scheme's `code_number`).
    CodeNumber,
    /// Code comments (the scheme's `code_comment`).
    CodeComment,
    /// Ink on the media scrim (the scheme's `media_scrim_ink`).
    MediaScrimInk,
}

impl Role {
    /// Every role, in declaration order.
    pub const ALL: [Role; 73] = [
        Role::Canvas,
        Role::Card,
        Role::TextHi,
        Role::TextLo,
        Role::TextFaint,
        Role::Accent,
        Role::AccentInk,
        Role::Divider,
        Role::DividerStrong,
        Role::ControlFill,
        Role::ControlHover,
        Role::ControlPressed,
        Role::FocusRing,
        Role::GlassTint,
        Role::GlassFallback,
        Role::Danger,
        Role::Scrim,
        Role::DangerInk,
        Role::DangerFill,
        Role::DangerBorder,
        Role::DangerFillInk,
        Role::AccentSoft,
        Role::AccentSoftBorder,
        Role::Success,
        Role::AccentLink,
        Role::GlyphDevice,
        Role::MediaScrim,
        Role::MediaProgress,
        Role::MediaProgressTrack,
        Role::MediaArtworkStart,
        Role::MediaArtworkMid,
        Role::MediaArtworkEnd,
        Role::Warning,
        Role::PieceHover,
        Role::PiecePressed,
        Role::RowHover,
        Role::RowPressed,
        Role::HairlineCard,
        Role::HairlineControl,
        Role::HairlineControlHover,
        Role::HairlineFloating,
        Role::CompositorGlassTint,
        Role::HairlineWindow,
        Role::HairlineControlStrong,
        Role::HairlineControlStrongHover,
        Role::DangerHover,
        Role::DangerPressed,
        Role::AccentHover,
        Role::AccentPressed,
        Role::AccentDisabledFill,
        Role::AccentDisabledInk,
        Role::InputFill,
        Role::SurfaceHover,
        Role::SelectedWash,
        Role::SelectedBar,
        Role::SliderKnob,
        Role::SliderFillMuted,
        Role::CompositorGlassFallback,
        Role::BadgeAccentFill,
        Role::GlyphAccentBlue,
        Role::GlyphAccentViolet,
        Role::GlyphAccentCyan,
        Role::GlyphAccentGreen,
        Role::GlyphAccentAmber,
        Role::GlyphAccentCoral,
        Role::MediaSurfaceStart,
        Role::MediaSurfaceMid,
        Role::MediaSurfaceEnd,
        Role::CodeKeyword,
        Role::CodeString,
        Role::CodeNumber,
        Role::CodeComment,
        Role::MediaScrimInk,
    ];
}

/// The spacing ladder in logical px (DESIGN.md §5.1, `CelestinaTheme.space*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spacing {
    pub xs: f32,
    pub sm: f32,
    pub md: f32,
    pub lg: f32,
    pub xl: f32,
    pub xxl: f32,
    pub xxxl: f32,
}

/// The nine type roles in logical px (DESIGN.md §5.4); only these scale with
/// the host's text scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeScale {
    pub mini: f32,
    pub caption: f32,
    pub row_secondary: f32,
    pub body: f32,
    pub row_title: f32,
    pub title: f32,
    pub header_collapsed: f32,
    pub header_expanded: f32,
    pub display: f32,
}

impl TypeScale {
    /// Every role at `round(base × factor)`, as `CelestinaTheme.font*` does.
    fn scaled(&self, factor: f64) -> TypeScale {
        let s = |base: f32| (f64::from(base) * factor).round() as f32;
        TypeScale {
            mini: s(self.mini),
            caption: s(self.caption),
            row_secondary: s(self.row_secondary),
            body: s(self.body),
            row_title: s(self.row_title),
            title: s(self.title),
            header_collapsed: s(self.header_collapsed),
            header_expanded: s(self.header_expanded),
            display: s(self.display),
        }
    }
}

/// The weights text is set in: the body, the titles and the tracked section
/// labels. The shell sets all three at its one text weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextWeights {
    /// `Weight::Regular`.
    pub body: u16,
    /// `Weight::Semibold`.
    pub title: u16,
    /// `Weight::Label`.
    pub label: u16,
    /// `Weight::Bare`.
    pub bare: u16,
    /// The tracking of `Weight::Label`, in em.
    pub label_tracking_em: f32,
}

/// The anatomy a button takes from the theme, so a window and the shell
/// differ by values and not by code.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlMetrics {
    /// A capsule button's height.
    pub capsule_height: f32,
    /// A button's horizontal padding.
    pub button_padding: f32,
    /// A button label's size, at the current text scale.
    pub button_text: f32,
    /// Whether a cancel button has the ordinary plate at rest; the shell's
    /// shows none until the pointer comes.
    pub cancel_plate: bool,
}

/// The duration ladder in milliseconds (DESIGN.md §5.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MotionMs {
    pub fast: u32,
    pub normal: u32,
    pub slow: u32,
    pub exit: u32,
    /// The hard ceiling no transition exceeds.
    pub ceiling: u32,
    /// Content that replaces content fades in over this.
    pub swap_in: u32,
    /// What it replaces fades out over this.
    pub swap_out: u32,
    /// The person's animation speed, as a percent of the token ladder's
    /// durations; the steps above already have it applied.
    pub percent: u32,
}

impl MotionMs {
    /// `base`, a duration written for the normal speed, at this ladder's.
    #[must_use]
    pub fn time(&self, base: Duration) -> Duration {
        base * self.percent / 100
    }

    /// The fast step as a duration.
    #[must_use]
    pub fn fast_time(&self) -> Duration {
        self.step(self.fast)
    }

    /// The normal step as a duration.
    #[must_use]
    pub fn normal_time(&self) -> Duration {
        self.step(self.normal)
    }

    /// The slow step as a duration.
    #[must_use]
    pub fn slow_time(&self) -> Duration {
        self.step(self.slow)
    }

    /// The departure step as a duration.
    #[must_use]
    pub fn exit_time(&self) -> Duration {
        self.step(self.exit)
    }

    /// A step's own milliseconds, under the ceiling.
    fn step(&self, ms: u32) -> Duration {
        Duration::from_millis(u64::from(ms.min(self.ceiling)))
    }

    /// `ms`, as [`MotionMs::time`].
    #[must_use]
    pub fn ms(&self, ms: u32) -> Duration {
        self.time(Duration::from_millis(u64::from(ms)))
    }
}

/// What a scrolled area does at an edge with content left to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeMode {
    None,
    /// The content fades to nothing into what is behind it.
    #[default]
    Fade,
    /// A dark band over the content.
    Shade,
    /// The fade, blurring as it goes.
    FadeBlur,
}

/// The scroll edge effect (DESIGN.md §5.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollEdge {
    pub mode: EdgeMode,
    /// The band's height at the edge, logical px.
    pub height: f32,
    /// The shade's opacity at the edge, 0 to 1.
    pub shade: f32,
    /// The blur sigma of [`EdgeMode::FadeBlur`], logical px.
    pub blur: f32,
}

impl ScrollEdge {
    /// How far into a scrolled body the edge reaches: what a revealed row
    /// has to stay clear of.
    #[must_use]
    pub fn reach(&self) -> f32 {
        match self.mode {
            EdgeMode::None => 0.0,
            _ => self.height,
        }
    }
}

/// The shadows glass casts, by surface (direction §5.1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadows {
    /// Under a bar capsule, and under a notice banner.
    pub capsule: Shadow,
    /// Under a floating card (the launcher).
    pub floating: Shadow,
}

/// The rim the painter draws on the liquid's edge ([`Painter::rim`]
/// (crate::Painter::rim)): four strokes and an inner glow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimStyle {
    /// The line all round, inside the edge.
    pub inset: Color,
    pub inset_width: f32,
    /// The crescent along the top and left edges.
    pub lit: Color,
    pub lit_width: f32,
    /// The crescent along the bottom and right edges.
    pub shade: Color,
    pub shade_width: f32,
    /// The glow that fades inwards from the edge.
    pub glow: Color,
    pub glow_depth: f32,
    /// The glow's depth on a capsule (a surface whose radius is half its
    /// short side).
    pub capsule_glow_depth: f32,
}

/// The ink behind text and glyphs on the liquid: two shadows, the soft one
/// lowered and the tight one in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkStyle {
    pub soft: Shadow,
    pub tight: Shadow,
    /// Multiplies both shadows' alpha: 0 is no ink.
    pub strength: f32,
}

/// The liquid the painter makes itself ([`crate::Painter::liquid_glass`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassStyle {
    /// The blur of what lies under, logical px.
    pub sigma: f32,
    /// How a dark tone shows through it, as a fraction of itself.
    pub brightness: f32,
    /// How white shows through it; `brightness` or more is a plain veil.
    pub ceiling: f32,
}

impl GlassStyle {
    /// The blur of one pass at offset 1.0, logical px (DESIGN.md §5.2).
    pub const PASS_SIGMA: f32 = 2.0;

    /// The sigma of the compositor's `passes` and `offset`: each pass past
    /// the first halves the buffer, so doubles the reach.
    pub fn sigma_of(passes: f32, offset: f32) -> f32 {
        (Self::PASS_SIGMA * offset * 2f32.powf(passes - 1.0)).clamp(0.0, 24.0)
    }
}

impl Default for GlassStyle {
    fn default() -> GlassStyle {
        use material::{knee, liquid};
        GlassStyle {
            sigma: Self::sigma_of(liquid::PASSES, liquid::OFFSET),
            brightness: liquid::BRIGHTNESS,
            ceiling: knee::CEILING,
        }
    }
}

/// What the person changes in Cuprita and the toolkit draws with: the
/// app-side values of the liquid material. `Default` is the tokens; the
/// settings crate maps its stored table onto this (paint cannot depend on it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialStyle {
    pub rim: RimStyle,
    pub glass: GlassStyle,
    /// Under a window, a menu or a popup.
    pub shadow: Shadow,
    /// Under a capsule.
    pub capsule_shadow: Shadow,
    pub ink: InkStyle,
    /// The weight of every text role, titles too.
    pub text_weight: u16,
    pub text_hi: [u8; 3],
    pub text_lo: [u8; 3],
    pub text_faint: [u8; 3],
    /// What is on: switch, check, slider fill.
    pub accent: [u8; 3],
    pub danger: [u8; 3],
    /// Multiplies the alpha of every hover and press fill.
    pub hover_strength: f32,
    /// The hard edge of a plate.
    pub plate_edge: Color,
    /// A destructive menu item shows its glyph in the danger tone and its
    /// label in the normal one; off, the label is red as well.
    pub danger_glyph_only: bool,
}

impl Default for MaterialStyle {
    fn default() -> MaterialStyle {
        use material::{colors, ink, plate, rim, shadow};
        let rgb = |c: Rgba| [c.r, c.g, c.b];
        MaterialStyle {
            glass: GlassStyle::default(),
            rim: RimStyle {
                inset: color_of(rim::INSET),
                inset_width: rim::INSET_WIDTH,
                lit: color_of(rim::LIT),
                lit_width: rim::LIT_WIDTH,
                shade: color_of(rim::SHADE),
                shade_width: rim::SHADE_WIDTH,
                glow: color_of(rim::GLOW),
                glow_depth: rim::GLOW_DEPTH,
                capsule_glow_depth: rim::CAPSULE_GLOW_DEPTH,
            },
            shadow: Shadow {
                offset_y: shadow::OFFSET_Y,
                blur: shadow::BLUR,
                color: color_of(shadow::COLOR),
            },
            capsule_shadow: Shadow {
                offset_y: shadow::CAPSULE_OFFSET_Y,
                blur: shadow::CAPSULE_BLUR,
                color: color_of(shadow::CAPSULE_COLOR),
            },
            ink: InkStyle {
                soft: Shadow {
                    offset_y: ink::SOFT_OFFSET_Y,
                    blur: ink::SOFT_BLUR,
                    color: color_of(ink::SOFT),
                },
                tight: Shadow {
                    offset_y: 0.0,
                    blur: ink::TIGHT_BLUR,
                    color: color_of(ink::TIGHT),
                },
                strength: 1.0,
            },
            text_weight: type_scale::WEIGHT_BODY,
            text_hi: rgb(celestina_tokens::DARK.text),
            text_lo: rgb(celestina_tokens::DARK.text_muted_floating),
            text_faint: rgb(celestina_tokens::DARK.text_muted_floating),
            accent: rgb(colors::ACCENT),
            danger: rgb(colors::DANGER),
            hover_strength: 1.0,
            plate_edge: color_of(plate::EDGE),
            danger_glyph_only: true,
        }
    }
}

/// Colours per role and the shape, density, type and motion scalars.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// The sizes of the density and roundness this theme was built with.
    pub metrics: Metrics,
    /// The overrides this theme was built with: the rim, the shadows, the
    /// ink and the shape the painter and layout read.
    pub material: MaterialStyle,
    pub canvas: Color,
    pub card: Color,
    pub text_hi: Color,
    pub text_lo: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub divider: Color,
    /// The strong hairline.
    pub divider_strong: Color,
    pub control_fill: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub focus_ring: Color,
    pub glass_tint: Color,
    pub glass_fallback: Color,
    pub danger: Color,
    /// Ink on a danger fill.
    pub danger_ink: Color,
    /// The danger card's fill.
    pub danger_fill: Color,
    /// The danger card's outline.
    pub danger_border: Color,
    /// Text on the danger card.
    pub danger_fill_ink: Color,
    /// The soft accent wash behind the current row.
    pub accent_soft: Color,
    /// The outline of the soft accent wash.
    pub accent_soft_border: Color,
    /// A finished action's mark.
    pub success: Color,
    /// The accent as a link.
    pub accent_link: Color,
    /// The cyan of connected hardware.
    pub glyph_device: Color,
    /// The floor that keeps text readable over artwork.
    pub media_scrim: Color,
    /// The played part of a media progress bar.
    pub media_progress: Color,
    /// The track of a media progress bar.
    pub media_progress_track: Color,
    /// The placeholder artwork gradient's first stop.
    pub media_artwork_start: Color,
    /// The placeholder artwork gradient's middle stop.
    pub media_artwork_mid: Color,
    /// The placeholder artwork gradient's last stop.
    pub media_artwork_end: Color,
    /// The media surface gradient's first stop.
    pub media_surface_start: Color,
    /// The media surface gradient's middle stop.
    pub media_surface_mid: Color,
    /// The media surface gradient's last stop.
    pub media_surface_end: Color,
    /// The warning tone.
    pub warning: Color,
    /// A bar piece under the pointer.
    pub piece_hover: Color,
    /// A bar piece pressed or held open.
    pub piece_pressed: Color,
    /// A row under the pointer.
    pub row_hover: Color,
    /// A row pressed.
    pub row_pressed: Color,
    /// A card's hairline.
    pub hairline_card: Color,
    /// A control's hairline at rest.
    pub hairline_control: Color,
    /// A control's hairline under the pointer.
    pub hairline_control_hover: Color,
    /// A floating surface's hairline.
    pub hairline_floating: Color,
    /// An application window's tint over the compositor's blur.
    pub compositor_glass_tint: Color,
    /// An application window's hairline.
    pub hairline_window: Color,
    /// The hairline of a control whose edge is its only boundary: a check
    /// capsule when off, a slider's channel, a field (the scheme's
    /// `hairline_control_strong`).
    pub hairline_control_strong: Color,
    /// That hairline under the pointer, and while the control is pressed (the
    /// scheme's `hairline_control_strong_hover`).
    pub hairline_control_strong_hover: Color,
    /// A danger fill under the pointer (the scheme's `danger_hover`).
    pub danger_hover: Color,
    /// A danger fill pressed (the scheme's `danger_pressed`).
    pub danger_pressed: Color,
    /// An accent fill under the pointer (the scheme's `accent_hover`).
    pub accent_hover: Color,
    /// An accent fill pressed (the scheme's `accent_pressed`).
    pub accent_pressed: Color,
    /// A disabled primary action's fill (the scheme's
    /// `accent_disabled_fill`).
    pub accent_disabled_fill: Color,
    /// A disabled primary action's ink (the scheme's `accent_disabled_ink`).
    pub accent_disabled_ink: Color,
    /// A text field's fill (the scheme's `input_fill`).
    pub input_fill: Color,
    /// A plate with no fill of its own under the pointer: a text-only or icon
    /// button, a segment, a navigation row (the scheme's `surface_hover`).
    pub surface_hover: Color,
    /// The accent wash behind the chosen one of a set.
    pub selected_wash: Color,
    /// The leading bar and outline of the chosen one.
    pub selected_bar: Color,
    /// A slider's knob: white on a dark accent, dark on a light one.
    pub slider_knob: Color,
    /// A muted slider's fill.
    pub slider_fill_muted: Color,
    /// An application window's fill when the compositor cannot blur behind
    /// it (the scheme's `compositor_glass_fallback`).
    pub compositor_glass_fallback: Color,
    /// The current row of a menu, under its accent text (the scheme's
    /// `badge_accent_fill`).
    pub badge_accent_fill: Color,
    /// The blue icon accent.
    pub glyph_accent_blue: Color,
    /// The violet icon accent.
    pub glyph_accent_violet: Color,
    /// The cyan icon accent.
    pub glyph_accent_cyan: Color,
    /// The green icon accent.
    pub glyph_accent_green: Color,
    /// The amber icon accent.
    pub glyph_accent_amber: Color,
    /// The coral icon accent.
    pub glyph_accent_coral: Color,
    pub code_keyword: Color,
    pub code_string: Color,
    pub code_number: Color,
    pub code_comment: Color,
    /// Ink on the media scrim.
    pub media_scrim_ink: Color,
    /// The dim a modal layer lays over the output.
    pub scrim: Color,
    pub radius_lg: f32,
    pub radius_md: f32,
    pub radius_sm: f32,
    /// The smallest corner radius (a checkbox's box).
    pub radius_xs: f32,
    pub radius_button: f32,
    pub row_height: f32,
    pub top_bar: f32,
    pub spacing: Spacing,
    /// The type ladder at the current text scale.
    pub type_scale: TypeScale,
    /// The text weights and the label tracking.
    pub weights: TextWeights,
    /// What a button takes from the theme.
    pub control: ControlMetrics,
    pub motion: MotionMs,
    pub scroll_edge: ScrollEdge,
    /// The press recoil scale.
    pub press_scale: f32,
    /// The smaller recoil of the plate behind a row (DESIGN §7).
    pub row_press_scale: f32,
    /// The overshoot of the emphasized (OutBack) easing.
    pub overshoot: f32,
    /// A linear track's height (slider, progress).
    pub linear_track_height: f32,
    /// A checkbox indicator's side.
    pub checkbox_indicator_size: f32,
    /// A slider handle's diameter.
    pub slider_handle_size: f32,
    /// The alpha a disabled control is drawn at.
    pub disabled_opacity: f32,
    /// The alpha of a control's content while it is held open, as the open
    /// piece in the bar.
    pub muted_content_opacity: f32,
    pub shadow: Shadows,
    /// The type ladder at text scale 1, so `scaled` never compounds.
    type_base: TypeScale,
    /// The button label's size at text scale 1.
    button_text_base: f32,
}

/// A token colour as the painter's colour: the same bytes and alpha.
fn color_of(c: Rgba) -> Color {
    Color(c.r, c.g, c.b, c.a)
}

impl From<&Scheme> for Theme {
    /// The theme of `scheme` with the token defaults of the material.
    fn from(scheme: &Scheme) -> Theme {
        Theme::from_scheme(scheme, &MaterialStyle::default())
    }
}

/// `c` with its alpha multiplied by `k`, kept in 0..=1.
fn strength(c: Color, k: f32) -> Color {
    Color(c.0, c.1, c.2, (c.3 * k).clamp(0.0, 1.0))
}

/// `c` with its colour `to` where it was `from`, its alpha kept.
fn swap_rgb(c: Color, from: [u8; 3], to: [u8; 3]) -> Color {
    if [c.0, c.1, c.2] == from {
        Color(to[0], to[1], to[2], c.3)
    } else {
        c
    }
}

impl Theme {
    /// The theme of `scheme` with `m` laid over it; the scalars not in `m` are
    /// the crate's, the same for every scheme.
    pub fn from_scheme(scheme: &Scheme, m: &MaterialStyle) -> Theme {
        Theme::build(
            scheme,
            m,
            Metrics::of(Density::default(), Roundness::default()),
        )
    }

    fn build(scheme: &Scheme, m: &MaterialStyle, metrics: Metrics) -> Theme {
        let (space, radii) = (metrics.spacing, metrics.radius);
        let type_base = TypeScale {
            mini: type_scale::MINI,
            caption: type_scale::CAPTION,
            row_secondary: type_scale::ROW_SECONDARY,
            body: type_scale::BODY,
            row_title: type_scale::ROW_TITLE,
            title: type_scale::TITLE,
            header_collapsed: type_scale::HEADER_COLLAPSED,
            header_expanded: type_scale::HEADER_EXPANDED,
            display: type_scale::DISPLAY,
        };
        let mut theme = Theme {
            metrics,
            material: *m,
            canvas: color_of(scheme.canvas),
            card: color_of(scheme.card),
            text_hi: color_of(scheme.text),
            // The shell is all floating surface (level 3): its quiet text is
            // the floating tone, which today equals `text_muted` and
            // `text_faint`; a card inside a floating menu uses it too.
            text_lo: color_of(scheme.text_muted_floating),
            text_faint: color_of(scheme.text_muted_floating),
            accent: color_of(scheme.accent),
            accent_ink: color_of(scheme.accent_ink),
            divider: color_of(scheme.divider),
            divider_strong: color_of(scheme.divider_strong),
            control_fill: color_of(scheme.control_fill),
            control_hover: color_of(scheme.control_hover),
            control_pressed: color_of(scheme.control_pressed),
            focus_ring: color_of(scheme.focus_ring),
            glass_tint: color_of(scheme.glass_tint),
            // What Haze paints when it cannot blur: the opaque canvas. The
            // QML theme defines `glassFallback: canvas`, a relation and not a
            // role of the scheme, so it follows the canvas here too.
            glass_fallback: color_of(scheme.canvas),
            danger: color_of(scheme.danger),
            danger_ink: color_of(scheme.danger_ink),
            danger_fill: color_of(scheme.danger_fill),
            danger_border: color_of(scheme.danger_border),
            danger_fill_ink: color_of(scheme.danger_fill_ink),
            accent_soft: color_of(scheme.accent_soft),
            accent_soft_border: color_of(scheme.accent_soft_border),
            success: color_of(scheme.success),
            accent_link: color_of(scheme.accent_link),
            glyph_device: color_of(scheme.glyph_device),
            media_scrim: color_of(scheme.media_scrim),
            media_progress: color_of(scheme.media_progress),
            media_progress_track: color_of(scheme.media_progress_track),
            media_artwork_start: color_of(scheme.media_artwork_start),
            media_artwork_mid: color_of(scheme.media_artwork_mid),
            media_artwork_end: color_of(scheme.media_artwork_end),
            media_surface_start: color_of(scheme.media_surface_start),
            media_surface_mid: color_of(scheme.media_surface_mid),
            media_surface_end: color_of(scheme.media_surface_end),
            warning: color_of(scheme.warning),
            piece_hover: color_of(scheme.piece_hover),
            piece_pressed: color_of(scheme.piece_pressed),
            row_hover: color_of(scheme.content_hover),
            row_pressed: color_of(scheme.pressed_wash),
            hairline_card: color_of(scheme.hairline_card),
            hairline_control: color_of(scheme.hairline_control),
            hairline_control_hover: color_of(scheme.hairline_control_hover),
            hairline_floating: color_of(scheme.hairline_floating),
            compositor_glass_tint: color_of(scheme.compositor_glass_tint),
            hairline_window: color_of(scheme.hairline_window),
            hairline_control_strong: color_of(scheme.hairline_control_strong),
            hairline_control_strong_hover: color_of(scheme.hairline_control_strong_hover),
            danger_hover: color_of(scheme.danger_hover),
            danger_pressed: color_of(scheme.danger_pressed),
            accent_hover: color_of(scheme.accent_hover),
            accent_pressed: color_of(scheme.accent_pressed),
            accent_disabled_fill: color_of(scheme.accent_disabled_fill),
            accent_disabled_ink: color_of(scheme.accent_disabled_ink),
            input_fill: color_of(scheme.input_fill),
            surface_hover: color_of(scheme.surface_hover),
            selected_wash: color_of(scheme.accent).with_alpha(recipe::BADGE_OPACITY),
            selected_bar: color_of(scheme.accent),
            slider_knob: Color(WHITE[0], WHITE[1], WHITE[2], 1.0),
            slider_fill_muted: Color(WHITE[0], WHITE[1], WHITE[2], MUTED_FILL_ALPHA),
            compositor_glass_fallback: color_of(scheme.compositor_glass_fallback),
            badge_accent_fill: color_of(scheme.badge_accent_fill),
            glyph_accent_blue: color_of(scheme.glyph_accent_blue),
            glyph_accent_violet: color_of(scheme.glyph_accent_violet),
            glyph_accent_cyan: color_of(scheme.glyph_accent_cyan),
            glyph_accent_green: color_of(scheme.glyph_accent_green),
            glyph_accent_amber: color_of(scheme.glyph_accent_amber),
            glyph_accent_coral: color_of(scheme.glyph_accent_coral),
            code_keyword: color_of(scheme.code_keyword),
            code_string: color_of(scheme.code_string),
            code_number: color_of(scheme.code_number),
            code_comment: color_of(scheme.code_comment),
            media_scrim_ink: color_of(scheme.media_scrim_ink),
            scrim: color_of(scheme.scrim),
            radius_lg: radii.plate,
            radius_md: radii.row,
            radius_sm: radii.sm,
            radius_xs: radii.xs,
            // The theme's button is not a capsule at the current roundness.
            radius_button: radii.button.unwrap_or(radius::BUTTON),
            row_height: metrics.window_row,
            top_bar: metrics.title_band,
            spacing: Spacing {
                xs: space.xs,
                sm: space.sm,
                md: space.md,
                lg: space.lg,
                xl: space.xl,
                xxl: space.xxl,
                xxxl: space.xxxl,
            },
            type_scale: type_base,
            weights: TextWeights {
                body: m.text_weight,
                title: m.text_weight,
                label: m.text_weight,
                bare: bare_weight(m.text_weight),
                label_tracking_em: 0.0,
            },
            control: ControlMetrics {
                capsule_height: control::CAPSULE_BUTTON_HEIGHT,
                button_padding: control::BUTTON_PADDING_HORIZONTAL,
                button_text: type_base.row_secondary,
                cancel_plate: false,
            },
            motion: MotionMs {
                fast: motion::FAST_MS,
                normal: motion::NORMAL_MS,
                slow: motion::SLOW_MS,
                exit: motion::EXIT_MS,
                ceiling: motion::CEILING_MS,
                swap_in: motion::SWAP_IN_MS,
                swap_out: motion::SWAP_OUT_MS,
                percent: 100,
            },
            scroll_edge: ScrollEdge {
                mode: EdgeMode::Fade,
                height: celestina_tokens::scroll_edge::HEIGHT,
                shade: celestina_tokens::scroll_edge::SHADE / 100.0,
                blur: celestina_tokens::scroll_edge::BLUR,
            },
            press_scale: motion::PRESS_SCALE,
            row_press_scale: motion::ROW_RECOIL_SCALE,
            overshoot: motion::OVERSHOOT,
            linear_track_height: control::LINEAR_TRACK_HEIGHT,
            checkbox_indicator_size: control::CHECKBOX_INDICATOR_SIZE,
            slider_handle_size: control::SLIDER_HANDLE_SIZE,
            disabled_opacity: opacity::DISABLED,
            muted_content_opacity: opacity::MUTED_CONTENT,
            shadow: Shadows {
                capsule: m.capsule_shadow,
                floating: m.shadow,
            },
            type_base,
            button_text_base: type_base.row_secondary,
        };
        theme.apply(scheme, m);
        theme
    }

    /// Lays `m`'s colours over the scheme's: text tones, the accent and what
    /// derives from it, danger, and the strength of the hover fills.
    fn apply(&mut self, scheme: &Scheme, m: &MaterialStyle) {
        let tone = |c: [u8; 3], alpha: f32| Color(c[0], c[1], c[2], alpha);
        self.text_hi = tone(m.text_hi, self.text_hi.3);
        self.text_lo = tone(m.text_lo, self.text_lo.3);
        self.text_faint = tone(m.text_faint, self.text_faint.3);
        let base = |c: Rgba| [c.r, c.g, c.b];
        let (accent, danger) = (m.accent, base(scheme.danger));
        self.accent = tone(accent, self.accent.3);
        // Ink on the accent: the scheme's dark one, or white where that fails.
        let mut ink = base(scheme.accent_ink);
        if ratio(ink, accent) < TEXT_RATIO && ratio(WHITE, accent) > ratio(ink, accent) {
            ink = WHITE;
        }
        self.accent_ink = tone(ink, self.accent_ink.3);
        let (hover, pressed) = states(accent, ink, STATE_RATIO);
        self.accent_hover = tone(hover, 1.0);
        self.accent_pressed = tone(pressed, 1.0);
        for c in [
            &mut self.accent_soft,
            &mut self.badge_accent_fill,
            &mut self.accent_disabled_fill,
            &mut self.accent_disabled_ink,
        ] {
            *c = swap_rgb(*c, base(scheme.accent), accent);
        }
        // The window's brightest ground: its fallback fill over white.
        let fallback = self.compositor_glass_fallback;
        let ground = mix(WHITE, [fallback.0, fallback.1, fallback.2], fallback.3);
        let lit = mix(accent, base(reference::ACCENT_LIFT), recipe::LINK_MIX);
        let focus = readable(lit, ground, GRAPHIC_RATIO);
        self.focus_ring = tone(focus, self.focus_ring.3);
        self.accent_link = tone(readable(lit, ground, TEXT_RATIO), self.accent_link.3);
        self.accent_soft_border = tone(focus, self.accent_soft_border.3);
        self.selected_wash = tone(accent, self.selected_wash.3);
        self.selected_bar = tone(accent, 1.0);
        let text = [self.text_hi.0, self.text_hi.1, self.text_hi.2];
        let knob = [text, WHITE]
            .into_iter()
            .find(|c| ratio(*c, accent) >= GRAPHIC_RATIO)
            .unwrap_or(base(scheme.accent_ink));
        self.slider_knob = tone(knob, 1.0);
        if m.danger != danger {
            let (hover, pressed) = states(m.danger, base(scheme.danger_ink), STATE_RATIO);
            self.danger_hover = tone(hover, self.danger_hover.3);
            self.danger_pressed = tone(pressed, self.danger_pressed.3);
        }
        self.danger = tone(m.danger, self.danger.3);
        for c in [
            &mut self.piece_hover,
            &mut self.piece_pressed,
            &mut self.row_hover,
            &mut self.row_pressed,
            &mut self.control_hover,
            &mut self.surface_hover,
        ] {
            *c = strength(*c, m.hover_strength);
        }
    }

    /// The dark scheme, the only one Celestina ships until `celestina-settings`
    /// carries a `scheme` key.
    pub fn dark() -> Theme {
        Theme::with_material(&MaterialStyle::default())
    }

    /// The dark scheme with `m` laid over it, at the default density and
    /// roundness.
    pub fn with_material(m: &MaterialStyle) -> Theme {
        Theme::from_scheme(&celestina_tokens::DARK, m)
    }

    /// The dark scheme with `m` laid over it, sized by `density` and
    /// `roundness`.
    pub fn with_look(m: &MaterialStyle, density: Density, roundness: Roundness) -> Theme {
        Theme::build(&celestina_tokens::DARK, m, Metrics::of(density, roundness))
    }

    /// The dark scheme for an application window: the window ladder, the
    /// three text weights with the label tracking, and the window's button
    /// anatomy. A text weight the user set in `m` moves the three weights by
    /// its distance from the default.
    pub fn for_window(m: &MaterialStyle) -> Theme {
        Theme::with_material(m).windowed()
    }

    /// This theme as [`Theme::for_window`] makes it, keeping its material and
    /// metrics.
    pub fn windowed(self) -> Theme {
        let mut theme = self;
        let m = theme.material;
        let base = TypeScale {
            mini: window::MINI,
            caption: window::CAPTION,
            row_secondary: window::ROW_SECONDARY,
            body: window::BODY,
            row_title: window::ROW_TITLE,
            title: window::TITLE,
            header_collapsed: window::HEADER_COLLAPSED,
            header_expanded: window::HEADER_EXPANDED,
            display: window::DISPLAY,
        };
        let shift = i32::from(m.text_weight) - i32::from(type_scale::WEIGHT_BODY);
        let moved = |w: u16| {
            u16::try_from((i32::from(w) + shift).clamp(MIN_WEIGHT.into(), MAX_WEIGHT.into()))
                .unwrap_or(w)
        };
        theme.type_base = base;
        theme.type_scale = base;
        theme.weights = TextWeights {
            body: moved(window::WEIGHT_BODY),
            title: moved(window::WEIGHT_TITLE),
            label: moved(window::WEIGHT_LABEL),
            bare: bare_weight(moved(window::WEIGHT_TITLE)),
            label_tracking_em: window::LABEL_TRACKING_EM,
        };
        theme.button_text_base = base.body;
        // A window's fields are as tall as its buttons; the shell keeps its own.
        theme.metrics.field = theme.metrics.button;
        theme.control = ControlMetrics {
            capsule_height: theme.metrics.button,
            button_padding: control::WINDOW_BUTTON_PADDING_HORIZONTAL,
            button_text: base.body,
            cancel_plate: true,
        };
        theme
    }

    /// The colour of `role`.
    pub fn color(&self, role: Role) -> Color {
        match role {
            Role::Canvas => self.canvas,
            Role::Card => self.card,
            Role::TextHi => self.text_hi,
            Role::TextLo => self.text_lo,
            Role::TextFaint => self.text_faint,
            Role::Accent => self.accent,
            Role::AccentInk => self.accent_ink,
            Role::Divider => self.divider,
            Role::DividerStrong => self.divider_strong,
            Role::ControlFill => self.control_fill,
            Role::ControlHover => self.control_hover,
            Role::ControlPressed => self.control_pressed,
            Role::FocusRing => self.focus_ring,
            Role::GlassTint => self.glass_tint,
            Role::GlassFallback => self.glass_fallback,
            Role::Danger => self.danger,
            Role::Scrim => self.scrim,
            Role::DangerInk => self.danger_ink,
            Role::DangerFill => self.danger_fill,
            Role::DangerBorder => self.danger_border,
            Role::DangerFillInk => self.danger_fill_ink,
            Role::AccentSoft => self.accent_soft,
            Role::AccentSoftBorder => self.accent_soft_border,
            Role::Success => self.success,
            Role::AccentLink => self.accent_link,
            Role::GlyphDevice => self.glyph_device,
            Role::MediaScrim => self.media_scrim,
            Role::MediaProgress => self.media_progress,
            Role::MediaProgressTrack => self.media_progress_track,
            Role::MediaArtworkStart => self.media_artwork_start,
            Role::MediaArtworkMid => self.media_artwork_mid,
            Role::MediaArtworkEnd => self.media_artwork_end,
            Role::MediaSurfaceStart => self.media_surface_start,
            Role::MediaSurfaceMid => self.media_surface_mid,
            Role::MediaSurfaceEnd => self.media_surface_end,
            Role::Warning => self.warning,
            Role::PieceHover => self.piece_hover,
            Role::PiecePressed => self.piece_pressed,
            Role::RowHover => self.row_hover,
            Role::RowPressed => self.row_pressed,
            Role::HairlineCard => self.hairline_card,
            Role::HairlineControl => self.hairline_control,
            Role::HairlineControlHover => self.hairline_control_hover,
            Role::HairlineFloating => self.hairline_floating,
            Role::CompositorGlassTint => self.compositor_glass_tint,
            Role::HairlineWindow => self.hairline_window,
            Role::HairlineControlStrong => self.hairline_control_strong,
            Role::HairlineControlStrongHover => self.hairline_control_strong_hover,
            Role::DangerHover => self.danger_hover,
            Role::DangerPressed => self.danger_pressed,
            Role::AccentHover => self.accent_hover,
            Role::AccentPressed => self.accent_pressed,
            Role::AccentDisabledFill => self.accent_disabled_fill,
            Role::AccentDisabledInk => self.accent_disabled_ink,
            Role::InputFill => self.input_fill,
            Role::SurfaceHover => self.surface_hover,
            Role::SelectedWash => self.selected_wash,
            Role::SelectedBar => self.selected_bar,
            Role::SliderKnob => self.slider_knob,
            Role::SliderFillMuted => self.slider_fill_muted,
            Role::CompositorGlassFallback => self.compositor_glass_fallback,
            Role::BadgeAccentFill => self.badge_accent_fill,
            Role::GlyphAccentBlue => self.glyph_accent_blue,
            Role::GlyphAccentViolet => self.glyph_accent_violet,
            Role::GlyphAccentCyan => self.glyph_accent_cyan,
            Role::GlyphAccentGreen => self.glyph_accent_green,
            Role::GlyphAccentAmber => self.glyph_accent_amber,
            Role::GlyphAccentCoral => self.glyph_accent_coral,
            Role::CodeKeyword => self.code_keyword,
            Role::CodeString => self.code_string,
            Role::CodeNumber => self.code_number,
            Role::CodeComment => self.code_comment,
            Role::MediaScrimInk => self.media_scrim_ink,
        }
    }

    /// This theme with every duration at `percent` of the ladder; with
    /// `swaps_at_once`, replaced content neither fades in nor out.
    #[must_use]
    pub fn with_motion(mut self, percent: u32, swaps_at_once: bool) -> Theme {
        let m = &mut self.motion;
        m.percent = percent;
        for step in [
            &mut m.fast,
            &mut m.normal,
            &mut m.slow,
            &mut m.exit,
            &mut m.ceiling,
            &mut m.swap_in,
            &mut m.swap_out,
        ] {
            *step = *step * percent / 100;
        }
        if swaps_at_once {
            m.swap_in = 0;
            m.swap_out = 0;
        }
        self
    }

    /// This theme with the person's press recoil and bounce, each in percent
    /// of the token value.
    #[must_use]
    pub fn with_feel(mut self, press: u32, bounce: u32) -> Theme {
        let factor = press as f32 / 100.0;
        for scale in [&mut self.press_scale, &mut self.row_press_scale] {
            *scale = 1.0 - (1.0 - *scale) * factor;
        }
        self.overshoot *= bounce as f32 / 100.0;
        self
    }

    /// This theme with the person's scroll edge.
    #[must_use]
    pub fn with_scroll_edge(mut self, mode: EdgeMode, height: f32, shade: f32) -> Theme {
        self.scroll_edge.mode = mode;
        self.scroll_edge.height = height;
        self.scroll_edge.shade = shade;
        self
    }

    /// This theme at host text scale `text_scale` (DESIGN.md §5.4): every
    /// type role is `round(base × text_scale)` and nothing else changes. A
    /// factor that is not a finite positive number keeps the base ladder.
    pub fn scaled(&self, text_scale: f64) -> Theme {
        let factor = if text_scale.is_finite() && text_scale > 0.0 {
            text_scale
        } else {
            1.0
        };
        let type_scale = self.type_base.scaled(factor);
        let button_text = (f64::from(self.button_text_base) * factor).round() as f32;
        Theme {
            type_scale,
            control: ControlMetrics {
                button_text,
                ..self.control
            },
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Color {
        match Color::hex(s) {
            Ok(c) => c,
            Err(err) => panic!("{s}: {err}"),
        }
    }

    #[test]
    fn the_shadows_are_the_directions() {
        let s = Theme::dark().shadow;
        let black = |c: Color, alpha: f32| {
            assert_eq!((c.0, c.1, c.2), (0, 0, 0));
            assert!((c.3 - alpha).abs() < 0.5 / 255.0, "{} vs {alpha}", c.3);
        };
        assert_eq!((s.capsule.offset_y, s.capsule.blur), (10.0, 28.0));
        black(s.capsule.color, 0.30);
        assert_eq!((s.floating.offset_y, s.floating.blur), (18.0, 50.0));
        black(s.floating.color, 0.35);
    }

    fn rgb(c: Color) -> [u8; 3] {
        [c.0, c.1, c.2]
    }

    fn accented(accent: [u8; 3]) -> Theme {
        Theme::with_material(&MaterialStyle {
            accent,
            ..MaterialStyle::default()
        })
    }

    /// Cuprita's swatches, the near-white one and black.
    fn swatches() -> [[u8; 3]; 7] {
        use material::colors::{
            SWATCH_AMBER, SWATCH_BLUE, SWATCH_GREEN, SWATCH_PINK, SWATCH_VIOLET, SWATCH_WHITE,
        };
        let [a, b, c, d, e, f] = [
            SWATCH_BLUE,
            SWATCH_VIOLET,
            SWATCH_GREEN,
            SWATCH_AMBER,
            SWATCH_PINK,
            SWATCH_WHITE,
        ]
        .map(|c| [c.r, c.g, c.b]);
        [a, b, c, d, e, f, [0, 0, 0]]
    }

    #[test]
    fn theme_reads_every_metric() {
        for d in Density::ALL {
            for r in Roundness::ALL {
                let m = Metrics::of(d, r);
                let t = Theme::with_look(&MaterialStyle::default(), d, r);
                assert_eq!(t.metrics, m);
                let s = t.spacing;
                assert_eq!(
                    [s.xs, s.sm, s.md, s.lg, s.xl, s.xxl, s.xxxl],
                    [
                        m.spacing.xs,
                        m.spacing.sm,
                        m.spacing.md,
                        m.spacing.lg,
                        m.spacing.xl,
                        m.spacing.xxl,
                        m.spacing.xxxl
                    ]
                );
                assert_eq!((t.row_height, t.top_bar), (m.window_row, m.title_band));
                assert_eq!(
                    [t.radius_lg, t.radius_md, t.radius_sm, t.radius_xs],
                    [m.radius.plate, m.radius.row, m.radius.sm, m.radius.xs]
                );
                assert_eq!(t.radius_button, m.radius.button.unwrap_or(radius::BUTTON));
                assert_eq!(t.clone().windowed().control.capsule_height, m.button);
                assert_eq!(t.clone().windowed().metrics.field, m.button);
            }
        }
    }

    #[test]
    fn hover_is_visible_for_every_swatch() {
        for accent in swatches() {
            let t = accented(accent);
            let ink = rgb(t.accent_ink);
            for fill in [t.accent_hover, t.accent_pressed] {
                assert!(ratio(rgb(fill), accent) >= STATE_RATIO, "{accent:?}");
                assert!(ratio(ink, rgb(fill)) >= TEXT_RATIO, "{accent:?}");
            }
            assert!(ratio(ink, accent) >= TEXT_RATIO, "{accent:?}");
        }
    }

    #[test]
    fn focus_follows_the_accent() {
        let base = Theme::dark();
        // The default accent keeps the scheme's own focus and link.
        assert_eq!(base.focus_ring, color_of(celestina_tokens::DARK.focus_ring));
        assert_eq!(
            base.accent_link,
            color_of(celestina_tokens::DARK.accent_link)
        );
        for accent in swatches() {
            let t = accented(accent);
            let ground = [37, 39, 46];
            assert!(ratio(rgb(t.focus_ring), ground) >= GRAPHIC_RATIO);
            assert!(ratio(rgb(t.accent_link), ground) >= TEXT_RATIO);
            assert_eq!(t.selected_wash.0, accent[0]);
        }
        assert_ne!(accented([255, 111, 174]).focus_ring, base.focus_ring);
    }

    #[test]
    fn knob_contrasts_with_the_fill() {
        for accent in swatches() {
            let t = accented(accent);
            assert!(
                ratio(rgb(t.slider_knob), accent) >= GRAPHIC_RATIO,
                "{accent:?}"
            );
        }
    }

    #[test]
    fn a_feel_scales_the_recoil_and_the_bounce() {
        let base = Theme::dark();
        let none = Theme::dark().with_feel(0, 0);
        assert_eq!((none.press_scale, none.row_press_scale), (1.0, 1.0));
        assert_eq!(none.overshoot, 0.0);
        let strong = Theme::dark().with_feel(200, 100);
        assert!((1.0 - strong.press_scale - 2.0 * (1.0 - base.press_scale)).abs() < 1e-6);
        assert_eq!(strong.overshoot, base.overshoot);
    }

    #[test]
    fn the_overshoot_is_the_tokens() {
        assert_eq!(Theme::dark().overshoot, 1.15);
    }

    #[test]
    fn dark_matches_design_md() {
        let t = Theme::dark();
        // Level 1: white at 6.7 % over the window, a translucent card.
        let card = Color(255, 255, 255, 17.0 / 255.0);
        assert_eq!(t.card, card);
        assert_eq!(t.color(Role::Card), card);
        // Level 3: graphite lifted at 0.80, over the blur.
        assert_eq!(t.glass_tint, hex("#1c1e25").with_alpha(0.80));
        assert_eq!(t.color(Role::GlassTint), hex("#1c1e25").with_alpha(0.80));
        assert_eq!(
            t.color(Role::GlassFallback),
            hex("#101115"),
            "opaque canvas"
        );
        assert_eq!(t.color(Role::Accent), hex("#3e91ff"));
        assert_eq!(t.color(Role::Canvas), hex("#101115"));
        assert_eq!(t.color(Role::AccentInk), hex("#050608"));
        assert_eq!(t.color(Role::TextHi), hex("#f7f8fc"));
        assert_eq!(t.color(Role::TextLo), hex("#f7f8fc"));
        assert_eq!(
            (t.radius_lg, t.radius_md, t.radius_sm, t.radius_button),
            (20.0, 12.0, 8.0, 10.0)
        );
        assert_eq!((t.row_height, t.top_bar), (40.0, 48.0));
        assert_eq!(
            (t.motion.fast, t.motion.normal, t.motion.slow, t.motion.exit),
            (70, 120, 220, 90)
        );
        assert_eq!(t.motion.ceiling, 320);
        assert_eq!(t.press_scale, 0.96);
        assert_eq!(t.row_press_scale, 0.985);
        assert_eq!(
            (
                t.linear_track_height,
                t.slider_handle_size,
                t.disabled_opacity,
                t.muted_content_opacity
            ),
            (4.0, 15.0, 0.5, 0.8)
        );
    }

    #[test]
    fn every_role_has_a_colour() {
        let t = Theme::dark();
        for role in Role::ALL {
            let c = t.color(role);
            assert!((0.0..=1.0).contains(&c.3), "{role:?} alpha {}", c.3);
        }
        assert_eq!(Role::ALL.len(), 73);
    }

    #[test]
    fn theme_from_tokens_matches_the_generated_dark_scheme() {
        use celestina_tokens::{motion, DARK};
        let t = Theme::from(&DARK);
        assert_eq!(t.color(Role::Accent), hex("#3e91ff"));
        assert_eq!(t.color(Role::Card), Color(255, 255, 255, 17.0 / 255.0));
        assert_eq!(t.glass_tint, hex("#1c1e25").with_alpha(0.80));
        assert_eq!(
            (t.motion.fast, t.motion.normal, t.motion.slow, t.motion.exit),
            (70, 120, 220, 90)
        );
        assert_eq!(t.motion.ceiling, 320);
        assert_eq!(
            (t.motion.fast, t.motion.ceiling),
            (motion::FAST_MS, motion::CEILING_MS)
        );
        let dim = |c: Rgba, alpha: f32| Rgba { a: alpha, ..c };
        let white = Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 1.0,
        };
        // Every role reads the matching field of the scheme, so a swapped
        // assignment fails here and not only in the spot checks above.
        for role in Role::ALL {
            let field = match role {
                Role::Canvas => DARK.canvas,
                Role::Card => DARK.card,
                Role::TextHi => DARK.text,
                // The shell is level 3: its quiet text is the floating tone.
                Role::TextLo => DARK.text_muted_floating,
                Role::TextFaint => DARK.text_muted_floating,
                Role::Accent => DARK.accent,
                Role::AccentInk => DARK.accent_ink,
                Role::Divider => DARK.divider,
                Role::DividerStrong => DARK.divider_strong,
                Role::ControlFill => DARK.control_fill,
                Role::ControlHover => DARK.control_hover,
                Role::ControlPressed => DARK.control_pressed,
                Role::FocusRing => DARK.focus_ring,
                Role::GlassTint => DARK.glass_tint,
                // `CelestinaTheme.glassFallback: canvas`, a relation.
                Role::GlassFallback => DARK.canvas,
                Role::Danger => DARK.danger,
                Role::Scrim => DARK.scrim,
                Role::DangerInk => DARK.danger_ink,
                Role::DangerFill => DARK.danger_fill,
                Role::DangerBorder => DARK.danger_border,
                Role::DangerFillInk => DARK.danger_fill_ink,
                Role::AccentSoft => DARK.accent_soft,
                Role::AccentSoftBorder => DARK.accent_soft_border,
                Role::Success => DARK.success,
                Role::AccentLink => DARK.accent_link,
                Role::GlyphDevice => DARK.glyph_device,
                Role::MediaScrim => DARK.media_scrim,
                Role::MediaProgress => DARK.media_progress,
                Role::MediaProgressTrack => DARK.media_progress_track,
                Role::MediaArtworkStart => DARK.media_artwork_start,
                Role::MediaArtworkMid => DARK.media_artwork_mid,
                Role::MediaArtworkEnd => DARK.media_artwork_end,
                Role::MediaSurfaceStart => DARK.media_surface_start,
                Role::MediaSurfaceMid => DARK.media_surface_mid,
                Role::MediaSurfaceEnd => DARK.media_surface_end,
                Role::Warning => DARK.warning,
                Role::PieceHover => DARK.piece_hover,
                Role::PiecePressed => DARK.piece_pressed,
                Role::RowHover => DARK.content_hover,
                Role::RowPressed => DARK.pressed_wash,
                Role::HairlineCard => DARK.hairline_card,
                Role::HairlineControl => DARK.hairline_control,
                Role::HairlineControlHover => DARK.hairline_control_hover,
                Role::HairlineFloating => DARK.hairline_floating,
                Role::CompositorGlassTint => DARK.compositor_glass_tint,
                Role::HairlineWindow => DARK.hairline_window,
                Role::HairlineControlStrong => DARK.hairline_control_strong,
                Role::HairlineControlStrongHover => DARK.hairline_control_strong_hover,
                Role::DangerHover => DARK.danger_hover,
                Role::DangerPressed => DARK.danger_pressed,
                // Derived from the accent: `hover_is_visible_for_every_swatch`.
                Role::AccentHover | Role::AccentPressed => continue,
                Role::AccentDisabledFill => DARK.accent_disabled_fill,
                Role::AccentDisabledInk => DARK.accent_disabled_ink,
                Role::InputFill => DARK.input_fill,
                Role::SurfaceHover => DARK.surface_hover,
                Role::SelectedWash => dim(DARK.accent, recipe::BADGE_OPACITY),
                Role::SelectedBar => DARK.accent,
                Role::SliderKnob => dim(white, 1.0),
                Role::SliderFillMuted => dim(white, MUTED_FILL_ALPHA),
                Role::CompositorGlassFallback => DARK.compositor_glass_fallback,
                Role::BadgeAccentFill => DARK.badge_accent_fill,
                Role::GlyphAccentBlue => DARK.glyph_accent_blue,
                Role::GlyphAccentViolet => DARK.glyph_accent_violet,
                Role::GlyphAccentCyan => DARK.glyph_accent_cyan,
                Role::GlyphAccentGreen => DARK.glyph_accent_green,
                Role::GlyphAccentAmber => DARK.glyph_accent_amber,
                Role::GlyphAccentCoral => DARK.glyph_accent_coral,
                Role::CodeKeyword => DARK.code_keyword,
                Role::CodeString => DARK.code_string,
                Role::CodeNumber => DARK.code_number,
                Role::CodeComment => DARK.code_comment,
                Role::MediaScrimInk => DARK.media_scrim_ink,
            };
            assert_eq!(
                t.color(role),
                Color(field.r, field.g, field.b, field.a),
                "{role:?}"
            );
        }
    }

    #[test]
    fn scaled_multiplies_only_the_type_ladder() {
        let base = Theme::dark();
        let large = base.scaled(1.3);
        let b = base.type_scale;
        let l = large.type_scale;
        let pairs = [
            (b.mini, l.mini),
            (b.caption, l.caption),
            (b.row_secondary, l.row_secondary),
            (b.body, l.body),
            (b.row_title, l.row_title),
            (b.title, l.title),
            (b.header_collapsed, l.header_collapsed),
            (b.header_expanded, l.header_expanded),
            (b.display, l.display),
        ];
        for (base_size, scaled) in pairs {
            assert_eq!(scaled, (base_size * 1.3).round(), "{base_size}");
        }
        assert_eq!(l.body, 17.0, "13 × 1.3 = 16.9 rounds to 17");
        assert_eq!(large.control.button_text, l.row_secondary);
        let mut rest = large.clone();
        rest.type_scale = base.type_scale;
        rest.control.button_text = base.control.button_text;
        assert_eq!(
            rest, base,
            "nothing but the type ladder and the label that follows it changed"
        );
    }

    #[test]
    fn scaled_never_compounds() {
        let base = Theme::dark();
        assert_eq!(base.scaled(1.3).scaled(1.3), base.scaled(1.3));
        assert_eq!(base.scaled(1.3).scaled(1.0), base);
    }

    #[test]
    fn scaled_ignores_a_nonsense_factor() {
        let base = Theme::dark();
        for f in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(base.scaled(f), base, "{f}");
        }
    }

    #[test]
    fn the_accent_soft_roles_are_the_tokens() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let c = |r: celestina_tokens::Rgba| Color(r.r, r.g, r.b, r.a);
        assert_eq!(t.color(Role::AccentSoft), c(DARK.accent_soft));
        assert_eq!(t.color(Role::AccentSoftBorder), c(DARK.accent_soft_border));
        assert_eq!(t.accent_soft, t.color(Role::AccentSoft));
        assert_eq!(t.accent_soft_border, t.color(Role::AccentSoftBorder));
        assert!(Role::ALL.contains(&Role::AccentSoft));
        assert!(Role::ALL.contains(&Role::AccentSoftBorder));
    }

    #[test]
    fn the_success_role_is_the_tokens() {
        let t = Theme::dark();
        assert_eq!(t.color(Role::Success), hex("#8ee0b4"));
        assert_eq!(t.success, t.color(Role::Success));
    }

    #[test]
    fn the_warning_role_is_the_tokens() {
        let t = Theme::dark();
        assert_eq!(t.color(Role::Warning), hex("#f7b27f"));
        assert_eq!(t.warning, t.color(Role::Warning));
        let warning = Role::ALL.iter().position(|r| *r == Role::Warning);
        assert_eq!(warning, Some(32), "the material roles follow it");
    }

    #[test]
    fn the_material_roles_are_appended_after_warning_and_are_the_tokens() {
        let t = Theme::dark();
        let white = |alpha: u8| Color(0xff, 0xff, 0xff, f32::from(alpha) / 255.0);
        // Pieces keep today's 10 % and 22 %; a press reads stronger than a
        // hover on pieces and rows alike.
        assert_eq!(t.color(Role::PieceHover), white(0x1a));
        assert_eq!(t.color(Role::PiecePressed), white(0x38));
        assert_eq!(t.color(Role::RowHover), white(0x11));
        assert_eq!(t.color(Role::RowPressed), white(0x1a));
        let material = [
            Role::PieceHover,
            Role::PiecePressed,
            Role::RowHover,
            Role::RowPressed,
            Role::HairlineCard,
            Role::HairlineControl,
            Role::HairlineControlHover,
            Role::HairlineFloating,
        ];
        assert_eq!(Role::ALL[33..41], material);
        // The shell's quiet text is the floating tone.
        assert_eq!(t.color(Role::TextLo), t.color(Role::TextFaint));
        assert_eq!(t.color(Role::TextLo), hex("#f7f8fc"));
    }

    #[test]
    fn the_checkbox_and_xs_radius_are_the_tokens() {
        let t = Theme::dark();
        assert_eq!((t.checkbox_indicator_size, t.radius_xs), (18.0, 3.0));
    }

    #[test]
    fn the_media_roles_are_appended_after_success_and_are_the_tokens() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let c = |r: celestina_tokens::Rgba| Color(r.r, r.g, r.b, r.a);
        let media = [
            (Role::AccentLink, t.accent_link, DARK.accent_link),
            (Role::GlyphDevice, t.glyph_device, DARK.glyph_device),
            (Role::MediaScrim, t.media_scrim, DARK.media_scrim),
            (Role::MediaProgress, t.media_progress, DARK.media_progress),
            (
                Role::MediaProgressTrack,
                t.media_progress_track,
                DARK.media_progress_track,
            ),
            (
                Role::MediaArtworkStart,
                t.media_artwork_start,
                DARK.media_artwork_start,
            ),
            (
                Role::MediaArtworkMid,
                t.media_artwork_mid,
                DARK.media_artwork_mid,
            ),
            (
                Role::MediaArtworkEnd,
                t.media_artwork_end,
                DARK.media_artwork_end,
            ),
        ];
        for (role, field, token) in media {
            assert_eq!(t.color(role), c(token), "{role:?}");
            assert_eq!(field, t.color(role), "{role:?}");
        }
        let success = Role::ALL.iter().position(|r| *r == Role::Success);
        let after: Vec<Role> = Role::ALL
            .iter()
            .skip(success.map_or(Role::ALL.len(), |i| i + 1))
            .copied()
            .collect();
        // The warning role was appended after the media roles.
        let mut expected: Vec<Role> = media.map(|(role, ..)| role).to_vec();
        expected.push(Role::Warning);
        assert_eq!(after[..expected.len()], expected);
    }

    #[test]
    fn the_window_roles_are_appended_after_the_material_roles_and_are_the_tokens() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let c = |r: celestina_tokens::Rgba| Color(r.r, r.g, r.b, r.a);
        let window = [
            (
                Role::CompositorGlassTint,
                t.compositor_glass_tint,
                DARK.compositor_glass_tint,
            ),
            (
                Role::HairlineWindow,
                t.hairline_window,
                DARK.hairline_window,
            ),
        ];
        for (role, field, token) in window {
            assert_eq!(t.color(role), c(token), "{role:?}");
            assert_eq!(field, t.color(role), "{role:?}");
        }
        // A near-solid tint over the blur, and a faint white hairline.
        assert_eq!(t.compositor_glass_tint, Color(16, 17, 21, 230.0 / 255.0));
        assert_eq!(t.hairline_window, Color(255, 255, 255, 17.0 / 255.0));
        assert_eq!(Role::ALL[41..43], window.map(|(role, ..)| role));
    }

    #[test]
    fn the_control_roles_of_an_app_window_are_appended_last_and_are_the_tokens() {
        use celestina_tokens::DARK;
        let white = Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 1.0,
        };
        let t = Theme::dark();
        let c = |r: celestina_tokens::Rgba| Color(r.r, r.g, r.b, r.a);
        let controls = [
            (
                Role::HairlineControlStrong,
                t.hairline_control_strong,
                DARK.hairline_control_strong,
            ),
            (
                Role::HairlineControlStrongHover,
                t.hairline_control_strong_hover,
                DARK.hairline_control_strong_hover,
            ),
            (Role::DangerHover, t.danger_hover, DARK.danger_hover),
            (Role::DangerPressed, t.danger_pressed, DARK.danger_pressed),
            (Role::AccentHover, t.accent_hover, DARK.accent_hover),
            (Role::AccentPressed, t.accent_pressed, DARK.accent_pressed),
            (
                Role::AccentDisabledFill,
                t.accent_disabled_fill,
                DARK.accent_disabled_fill,
            ),
            (
                Role::AccentDisabledInk,
                t.accent_disabled_ink,
                DARK.accent_disabled_ink,
            ),
            (Role::InputFill, t.input_fill, DARK.input_fill),
            (Role::SurfaceHover, t.surface_hover, DARK.surface_hover),
            (
                Role::SelectedWash,
                t.selected_wash,
                Rgba {
                    a: recipe::BADGE_OPACITY,
                    ..DARK.accent
                },
            ),
            (Role::SelectedBar, t.selected_bar, DARK.accent),
            (Role::SliderKnob, t.slider_knob, white),
            (
                Role::SliderFillMuted,
                t.slider_fill_muted,
                Rgba {
                    a: MUTED_FILL_ALPHA,
                    ..white
                },
            ),
            (
                Role::CompositorGlassFallback,
                t.compositor_glass_fallback,
                DARK.compositor_glass_fallback,
            ),
        ];
        for (role, field, token) in controls {
            // The accent states are derived, not the scheme's.
            if !matches!(role, Role::AccentHover | Role::AccentPressed) {
                assert_eq!(t.color(role), c(token), "{role:?}");
            }
            assert_eq!(field, t.color(role), "{role:?}");
        }
        assert_eq!(Role::ALL[43..58], controls.map(|(role, ..)| role));
        // The strong hairline reads 3:1 on a card; under the pointer it is
        // stronger still.
        assert!(t.hairline_control_strong.3 > t.hairline_control_hover.3);
        assert!(t.hairline_control_strong_hover.3 > t.hairline_control_strong.3);
    }

    #[test]
    fn the_menu_role_of_an_app_window_is_appended_last_and_is_the_token() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let token = DARK.badge_accent_fill;
        let colour = Color(token.r, token.g, token.b, token.a);
        assert_eq!(t.color(Role::BadgeAccentFill), colour);
        assert_eq!(t.badge_accent_fill, colour);
        assert_eq!(Role::ALL[58], Role::BadgeAccentFill);
    }

    #[test]
    fn glyph_accent_roles_resolve_to_the_scheme() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let accents = [
            (Role::GlyphAccentBlue, DARK.glyph_accent_blue),
            (Role::GlyphAccentViolet, DARK.glyph_accent_violet),
            (Role::GlyphAccentCyan, DARK.glyph_accent_cyan),
            (Role::GlyphAccentGreen, DARK.glyph_accent_green),
            (Role::GlyphAccentAmber, DARK.glyph_accent_amber),
            (Role::GlyphAccentCoral, DARK.glyph_accent_coral),
        ];
        for (role, token) in accents {
            let colour = Color(token.r, token.g, token.b, token.a);
            assert_eq!(t.color(role), colour, "{role:?}");
        }
        assert_eq!(Role::ALL[59..65], accents.map(|(role, _)| role));
    }

    #[test]
    fn the_media_surface_roles_are_appended_last_and_are_the_tokens() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let surface = [
            (Role::MediaSurfaceStart, DARK.media_surface_start),
            (Role::MediaSurfaceMid, DARK.media_surface_mid),
            (Role::MediaSurfaceEnd, DARK.media_surface_end),
        ];
        for (role, token) in surface {
            assert_eq!(
                t.color(role),
                Color(token.r, token.g, token.b, token.a),
                "{role:?}"
            );
        }
        assert_eq!(Role::ALL[65..68], surface.map(|(role, _)| role));
    }

    #[test]
    fn the_media_scrim_ink_is_the_token() {
        use celestina_tokens::DARK;
        let t = Theme::dark();
        let ink = DARK.media_scrim_ink;
        assert_eq!(
            t.color(Role::MediaScrimInk),
            Color(ink.r, ink.g, ink.b, ink.a)
        );
        assert_eq!(Role::ALL.last(), Some(&Role::MediaScrimInk));
    }

    #[test]
    fn the_strong_divider_is_the_tokens_hairline() {
        let t = Theme::dark();
        assert_eq!(
            t.color(Role::DividerStrong),
            Color(0xff, 0xff, 0xff, f32::from(0x24_u8) / 255.0)
        );
        assert_eq!(Role::ALL.len(), 73);
        let held = Role::ALL.iter().filter(|r| **r == Role::DividerStrong);
        assert_eq!(held.count(), 1);
    }

    #[test]
    fn the_default_material_is_the_tokens() {
        use celestina_tokens::material as m;
        let style = MaterialStyle::default();
        assert_eq!(Theme::dark().material, style);
        assert_eq!(style.rim.lit, Color(255, 255, 255, 0.42));
        assert_eq!((style.rim.lit_width, style.rim.inset_width), (1.5, 1.0));
        assert_eq!(style.rim.glow_depth, m::rim::GLOW_DEPTH);
        assert_eq!(style.rim.capsule_glow_depth, 12.0);
        assert_eq!(style.ink.soft.offset_y, 1.0);
        assert_eq!(style.ink.tight.offset_y, 0.0);
        assert_eq!(style.text_weight, 500);
        assert_eq!(style.plate_edge, Color(255, 255, 255, 0.13));
        let t = Theme::dark();
        assert_eq!((t.radius_lg, t.radius_md), (20.0, 12.0));
        assert_eq!((t.row_height, t.top_bar), (40.0, 48.0));
    }

    #[test]
    fn a_material_overrides_the_colours_and_the_shape() {
        let style = MaterialStyle {
            accent: [47, 191, 143],
            text_hi: [240, 240, 240],
            hover_strength: 2.0,
            ..MaterialStyle::default()
        };
        let t = Theme::with_material(&style);
        let base = Theme::dark();
        assert_eq!(t.accent, Color(47, 191, 143, 1.0));
        assert_eq!(t.accent_soft, Color(47, 191, 143, base.accent_soft.3));
        assert_eq!(t.badge_accent_fill.3, base.badge_accent_fill.3);
        assert_eq!(t.text_hi, Color(240, 240, 240, 1.0));
        assert_eq!(t.row_hover.3, base.row_hover.3 * 2.0);
        assert_eq!(t.surface_hover.3, base.surface_hover.3 * 2.0);
        let mut same = t.clone();
        same.material = base.material;
        same.accent = base.accent;
        assert_ne!(same, base, "the rest moved too");
    }

    #[test]
    fn a_hover_strength_never_passes_opaque() {
        let t = Theme::with_material(&MaterialStyle {
            hover_strength: 100.0,
            ..MaterialStyle::default()
        });
        assert_eq!(t.piece_pressed.3, 1.0);
    }

    fn ladder(t: &TypeScale) -> [f32; 9] {
        [
            t.mini,
            t.caption,
            t.row_secondary,
            t.body,
            t.row_title,
            t.title,
            t.header_collapsed,
            t.header_expanded,
            t.display,
        ]
    }

    #[test]
    fn shell_theme_is_unchanged() {
        let t = Theme::with_material(&MaterialStyle::default());
        assert_eq!(
            ladder(&t.type_scale),
            [10.0, 11.0, 12.0, 13.0, 15.0, 17.0, 20.0, 30.0, 34.0]
        );
        assert_eq!(
            t.weights,
            TextWeights {
                body: 500,
                title: 500,
                label: 500,
                bare: 700,
                label_tracking_em: 0.0
            }
        );
        assert_eq!(
            t.control,
            ControlMetrics {
                capsule_height: 32.0,
                button_padding: 14.0,
                button_text: 12.0,
                cancel_plate: false
            }
        );
    }

    #[test]
    fn the_bare_weight_follows_the_persons_text_weight() {
        for (own, shell, window) in [(400, 600, 700), (500, 700, 800), (850, 900, 900)] {
            let m = MaterialStyle {
                text_weight: own,
                ..MaterialStyle::default()
            };
            assert_eq!(Theme::with_material(&m).weights.bare, shell, "{own}");
            assert_eq!(Theme::for_window(&m).weights.bare, window, "{own}");
        }
    }

    #[test]
    fn window_theme_has_the_window_ladder() {
        let t = Theme::for_window(&MaterialStyle::default());
        assert_eq!(
            ladder(&t.type_scale),
            [11.0, 12.0, 13.0, 14.0, 16.0, 20.0, 22.0, 30.0, 34.0]
        );
        assert_eq!(
            t.weights,
            TextWeights {
                body: 500,
                title: 600,
                label: 650,
                bare: 800,
                label_tracking_em: 0.05
            }
        );
        assert_eq!(
            t.control,
            ControlMetrics {
                capsule_height: 36.0,
                button_padding: 18.0,
                button_text: 14.0,
                cancel_plate: true
            }
        );
    }

    #[test]
    fn window_ladder_follows_text_scale() {
        let t = Theme::for_window(&MaterialStyle::default()).scaled(1.3);
        assert_eq!((t.type_scale.body, t.type_scale.title), (18.0, 26.0));
        assert_eq!(t.control.button_text, 18.0);
        let again = t.scaled(1.0);
        assert_eq!(again.type_scale.body, 14.0, "scaled never compounds");
        assert_eq!(again.control.button_text, 14.0);
    }
}
