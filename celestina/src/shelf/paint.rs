//! Painting one output's shelf: the notches, then every thumbnail of the
//! column with its shadow, its picture or box, its hover veil and its mark.
//!
//! The painter has no perspective: a picture and its shadow are drawn in
//! vertical strips ([`Painter::picture_tilted`]), a turned box and the veil
//! are fills of the projected outline ([`tilted_round_rect`]), and an icon or
//! an initial is squeezed by the affine map that agrees with the projection
//! at its centre.

use celestina_paint::{
    Color, IconKey, Painter, PixmapId, Rect, Role, ShapePath, TextStyle, Tilt, Weight,
};
use celestina_shell::{melibea::Window, thumbnail::BAKE_BORDER};

use super::{
    layout::{Face, Key},
    pictures::Pictures,
    scale::{notches, NOTCH},
    shadow::{Shadows, OFFSET, REACH},
    state::{window_mark, Mark, Picture, Thumb, NO_INITIAL, SIZE_HOVER},
    Marks,
};

/// The hover veil at full strength: #ffffff14.
pub const VEIL: Color = Color(255, 255, 255, 0.078);

/// The eye's distance in front of the middle of a thumbnail's left edge.
const EYE: f32 = 520.0;
/// The widest turn [`Tilt::project`] uses, in degrees.
const MAX_TURN: f32 = 80.0;
/// The side of a full-size thumbnail's badge, and the size it is rasterised at.
const BADGE: f32 = 30.0;
/// The least size factor a badge shrinks by.
const BADGE_MIN: f32 = 0.6;
/// How far outside the bottom-left corner the badge reaches, on both axes.
const BADGE_OUT: f32 = 9.0;
/// The side of the icon of a full-size box, and the size it is rasterised at.
const BOX_ICON: f32 = 28.0;
/// Chords per rounded corner of a projected outline.
const CHORDS: usize = 8;
/// A step of a projected outline under this length is left out: the
/// renderer's fringe spikes at a zero-length segment.
const MIN_STEP: f32 = 0.01;

/// The outline of `rect` rounded by `radius` as `tilt` projects it about the
/// middle of its left edge: what a turned box and the hover veil fill. The
/// radius grows with the tilt's size, as a baked picture's corners do. Empty
/// for a rectangle or a tilt that cannot be drawn.
///
/// The projection takes lines to lines, so only the corners are cut in
/// chords.
#[must_use]
pub fn tilted_round_rect(rect: Rect, radius: f32, tilt: Tilt) -> ShapePath {
    let mut path = ShapePath::new();
    let k = tilt.scale;
    let numbers = [
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        radius,
        k,
        tilt.eye,
        tilt.degrees,
    ];
    let finite = numbers.iter().all(|v| v.is_finite());
    if !finite || k <= 0.0 || tilt.eye <= 0.0 {
        return path;
    }
    // Flat and at the tilt's size, in px from the middle of the left edge.
    let flat = ShapePath::rounded(
        Rect {
            x: 0.0,
            y: -rect.h * k / 2.0,
            w: rect.w * k,
            h: rect.h * k,
        },
        radius * k,
    );
    let (ox, oy) = (rect.x, rect.y + rect.h / 2.0);
    for outline in flat.flatten(CHORDS) {
        let mut last: Option<(f32, f32)> = None;
        for (u, v) in outline {
            let (x, s) = tilt.project(u);
            let to = (ox + x, oy + v * s);
            match last {
                None => path.move_to(to.0, to.1),
                Some(at) if (to.0 - at.0).hypot(to.1 - at.1) < MIN_STEP => continue,
                Some(_) => path.line_to(to.0, to.1),
            }
            last = Some(to);
        }
        path.close();
    }
    path
}

/// Whether a thumbnail's body is drawn in a layer: one that fades (it is
/// drawn back as one thing at its opacity) or one that is blurred. A
/// thumbnail at rest at full size is drawn directly.
fn in_layer(alpha: f32, blur: f32) -> bool {
    alpha < 1.0 || blur > 0.0
}

/// The side of a thumbnail's badge at size factor `factor`.
fn badge_side(factor: f32) -> f32 {
    (BADGE * factor.max(BADGE_MIN)).round()
}

/// What a thumbnail's layer must hold: the flat box at the hover size (a
/// turn only narrows it), the shadow's reach on every side and its offset
/// below, the badge outside the bottom-left corner, and the blur's reach.
fn around(thumb: &Thumb) -> Rect {
    let rect = thumb.rect;
    let grow = thumb.size.max(SIZE_HOVER);
    let (w, h) = (rect.w * grow, rect.h * grow);
    let top = rect.y + rect.h / 2.0 - h / 2.0;
    let reach = REACH as f32 + 3.0 * thumb.blur.max(0.0);
    let badge = BADGE_OUT * grow;
    Rect {
        x: rect.x - badge - reach,
        y: top - reach,
        w: w + badge + 2.0 * reach,
        h: h + 2.0 * reach + OFFSET + badge,
    }
}

/// The colours and sizes every part of a frame is painted with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ink {
    /// A box and the gap.
    pub fill: Color,
    /// The notches, at rest and with the pointer near.
    pub notch: Color,
    pub notch_near: Color,
    /// An initial.
    pub text: Color,
    /// An initial's size.
    pub body: f32,
    /// A full-size thumbnail's corner radius.
    pub radius: f32,
    /// The output scale.
    pub dpr: f32,
}

/// What a frame paints with: the theme's colours and the output scale,
/// Melibea's windows (for the marks) and what the shelves keep of the windows
/// that left them, the pictures and the shadows.
pub(super) struct Look<'a> {
    pub ink: Ink,
    pub windows: &'a [Window],
    pub marks: &'a Marks,
    pub pictures: &'a Pictures,
    pub shadows: &'a mut Shadows,
}

/// What one thumbnail draws. Its picture and its shadow are resolved before
/// the body; icons and initials are loaded while it draws.
#[derive(Clone, Debug, PartialEq)]
enum Art {
    Picture {
        id: PixmapId,
        /// The baked border, in logical px of the flat box.
        pad: f32,
        shadow: Option<PixmapId>,
        /// The badge's theme icon; a window without one has no badge.
        badge: Option<String>,
    },
    /// A turned box: a window with no picture to draw.
    Box(Mark),
    /// The flat place of a window on its way in.
    Gap(Mark),
}

impl Look<'_> {
    /// What the thumbnail of a listed window shows: its mark in Melibea's
    /// list, or the one it had when it left it (it is fading out).
    fn window(&self, window: u64) -> Option<Mark> {
        self.windows
            .iter()
            .find(|w| w.id == window)
            .map(window_mark)
            .or_else(|| self.marks.left(window).cloned())
    }

    /// What a picture's badge is made of: for a gap, the gap's own mark.
    fn marked(&self, key: Key) -> Option<Mark> {
        match key {
            Key::Gap(window) => Some(self.gap(window)),
            Key::Window(window) => self.window(window),
        }
    }

    /// A box's mark: never nothing.
    fn boxed(&self, window: u64) -> Mark {
        self.window(window)
            .unwrap_or_else(|| Mark::Initial(NO_INITIAL.to_owned()))
    }

    /// The gap's mark: the icon niri's model had for the window on its way
    /// in, else what its box would show.
    fn gap(&self, window: u64) -> Mark {
        match self.marks.gap_icon(window) {
            Some(name) => Mark::Icon(name.to_owned()),
            None => self.boxed(window),
        }
    }

    /// What `thumb` draws. A picture whose texture is not there is a box.
    fn art(&mut self, thumb: &Thumb, painter: &mut Painter) -> Art {
        let (Key::Window(window) | Key::Gap(window)) = thumb.key;
        match thumb.face {
            Face::Gap => Art::Gap(self.gap(window)),
            Face::Box => Art::Box(self.boxed(window)),
            Face::Picture => match self.pictures.get(window) {
                Some((id, (width, _))) if width > 0 => Art::Picture {
                    id,
                    pad: BAKE_BORDER as f32 * thumb.rect.w / width as f32,
                    shadow: self.shadow(thumb, painter),
                    badge: match self.marked(thumb.key) {
                        Some(Mark::Icon(name)) => Some(name),
                        _ => None,
                    },
                },
                // A gap whose picture cannot be drawn stays a gap.
                _ => match thumb.key {
                    Key::Gap(_) => Art::Gap(self.gap(window)),
                    Key::Window(_) => Art::Box(self.boxed(window)),
                },
            },
        }
    }

    /// The shadow of the size `thumb` is going to, never of a size on its
    /// way: each new size is a blur on the CPU.
    fn shadow(&mut self, thumb: &Thumb, painter: &mut Painter) -> Option<PixmapId> {
        let side =
            |length: f32| (length.is_finite() && length >= 1.0).then(|| length.round() as u32);
        let size = (side(thumb.settled.0)?, side(thumb.settled.1)?);
        let radius = (self.ink.radius * thumb.factor).round().max(0.0) as u32;
        self.shadows.get(size, radius, painter)
    }
}

/// Paints `picture`: the notches, then the
/// thumbnails from top to bottom.
pub(super) fn paint(painter: &mut Painter, picture: &Picture, look: &mut Look<'_>) {
    let ink = look.ink;
    if picture.scale_alpha > 0.0 {
        let (count, centre) = picture.notches;
        let near = picture.scale_size > 1.0;
        let colour = if near { ink.notch_near } else { ink.notch };
        painter.push_state();
        painter.opacity(picture.scale_alpha);
        for r in notches(count, centre, NOTCH * picture.scale_size) {
            // Past the edge by its width, so only the inner end is round.
            let hung = Rect {
                x: -r.w,
                w: 2.0 * r.w,
                ..r
            };
            painter.fill_rounded(hung, NOTCH / 2.0, colour);
        }
        painter.pop_state();
    }
    for thumb in &picture.thumbs {
        let alpha = (picture.fade * thumb.alpha).min(1.0);
        if alpha.is_nan() || alpha <= 0.0 {
            continue;
        }
        let art = look.art(thumb, painter);
        painter.push_state();
        painter.translate(-picture.slide, 0.0);
        painter.opacity(alpha);
        if in_layer(alpha, thumb.blur) {
            painter.layer(around(thumb), thumb.blur, &mut |layer| {
                body(layer, thumb, &art, ink);
            });
        } else {
            body(painter, thumb, &art, ink);
        }
        painter.pop_state();
    }
}

/// One thumbnail: the shadow (a picture's only), the face, the veil, the
/// mark. Nothing here nests a layer: the shadow is a texture, not a blur.
fn body(painter: &mut Painter, thumb: &Thumb, art: &Art, ink: Ink) {
    let rect = thumb.rect;
    let radius = ink.radius * thumb.factor;
    let tilt = Tilt {
        degrees: thumb.turn,
        eye: EYE,
        scale: thumb.size,
    };
    match art {
        Art::Picture {
            id,
            pad,
            shadow,
            badge,
        } => {
            if let Some(shadow) = *shadow {
                let under = Rect {
                    y: rect.y + OFFSET,
                    ..rect
                };
                painter.picture_tilted(shadow, under, REACH as f32, tilt);
            }
            painter.picture_tilted(*id, rect, *pad, tilt);
            if thumb.veil > 0.0 {
                let veil = Color(VEIL.0, VEIL.1, VEIL.2, VEIL.3 * thumb.veil.min(1.0));
                painter.fill_path(&tilted_round_rect(rect, radius, tilt), veil);
            }
            if let Some(name) = badge {
                self::badge(painter, name, thumb, tilt);
            }
        }
        Art::Box(sign) => {
            painter.fill_path(&tilted_round_rect(rect, radius, tilt), ink.fill);
            mark(painter, sign, thumb, tilt, ink);
        }
        Art::Gap(sign) => {
            painter.fill_rounded(rect, radius, ink.fill);
            mark(painter, sign, thumb, Tilt::FLAT, ink);
        }
    }
}

/// The factors (across, down) of the affine map that stands for `tilt` near
/// the point `u` px from the left edge of the flat box: the size, the turn's
/// cosine across, and the projection's own factor at that point. It agrees
/// with the projection at `u` and is under 1 % off 9 px from it. `None` when
/// nothing can be drawn.
fn squeeze(tilt: Tilt, u: f32) -> Option<(f32, f32)> {
    let k = tilt.scale;
    let cos = tilt.degrees.clamp(0.0, MAX_TURN).to_radians().cos();
    let s = tilt.project(u * k).1;
    let (across, down) = (k * cos * s, k * s);
    let drawable = |f: f32| f.is_finite() && f > 0.0;
    (drawable(across) && drawable(down)).then_some((across, down))
}

/// Scales what follows by `factors` about the middle of the left edge of
/// `rect`; that point in the scaled coordinates. A scale about the origin and
/// a divided anchor, not a translation, which the painter rounds to device px:
/// the mark stays on its picture between two px.
fn squeezed(painter: &mut Painter, rect: Rect, factors: (f32, f32)) -> (f32, f32) {
    painter.scale(factors.0, factors.1);
    (rect.x / factors.0, (rect.y + rect.h / 2.0) / factors.1)
}

/// A picture's badge: the application's icon on the bottom-left corner,
/// [`BADGE_OUT`] px outside it on both axes.
fn badge(painter: &mut Painter, name: &str, thumb: &Thumb, tilt: Tilt) {
    let side = badge_side(thumb.factor);
    let Some(factors) = squeeze(tilt, side / 2.0 - BADGE_OUT) else {
        return;
    };
    painter.push_state();
    let (x, y) = squeezed(painter, thumb.rect, factors);
    let square = Rect {
        x: x - BADGE_OUT,
        y: y + thumb.rect.h / 2.0 + BADGE_OUT - side,
        w: side,
        h: side,
    };
    icon(painter, name, square, BADGE);
    painter.pop_state();
}

/// The mark in the centre of a box or of the gap: the icon, or the initial in
/// semibold body text, shrunk with the thumbnail.
fn mark(painter: &mut Painter, sign: &Mark, thumb: &Thumb, tilt: Tilt, ink: Ink) {
    let rect = thumb.rect;
    let Some(factors) = squeeze(tilt, rect.w / 2.0) else {
        return;
    };
    painter.push_state();
    painter.opacity(thumb.icon_alpha);
    let (x, y) = squeezed(painter, rect, factors);
    let x = x + rect.w / 2.0;
    match sign {
        Mark::Icon(name) => {
            let side = BOX_ICON * thumb.factor;
            let square = Rect {
                x: x - side / 2.0,
                y: y - side / 2.0,
                w: side,
                h: side,
            };
            icon(painter, name, square, BOX_ICON);
        }
        Mark::Initial(initial) => {
            let style = TextStyle {
                size: ink.body,
                weight: Weight::Semibold,
                tabular: false,
                role: Role::TextHi,
            };
            let run = painter.text().layout(initial, &style, None, ink.dpr);
            let (w, h) = run.size();
            if thumb.factor < 1.0 {
                painter.scale_about(x, y, thumb.factor);
            }
            painter.glyphs(&run, x - w / 2.0, y - h / 2.0, ink.text);
        }
    }
    painter.pop_state();
}

/// The theme icon `name` in `rect`, rasterised at `raster` logical px (not
/// smaller than `rect`) and scaled down to it: an icon whose size animates
/// is not rasterised again on every frame, and it is sharp at `raster`.
fn icon(painter: &mut Painter, name: &str, rect: Rect, raster: f32) {
    let factor = rect.w / raster;
    if !(factor.is_finite() && factor > 0.0) {
        return;
    }
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let square = Rect {
        x: x - raster / 2.0,
        y: y - raster / 2.0,
        w: raster,
        h: raster,
    };
    painter.push_state();
    painter.scale_about(x, y, factor);
    painter.icon(&IconKey::Theme(name.to_owned()), square, None);
    painter.pop_state();
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELF: Tilt = Tilt {
        degrees: 22.0,
        eye: 520.0,
        scale: 1.0,
    };

    const BOX: Rect = Rect {
        x: 20.0,
        y: 400.0,
        w: 160.0,
        h: 108.0,
    };

    fn thumb(alpha: f32, blur: f32) -> Thumb {
        Thumb {
            key: Key::Window(1),
            face: Face::Picture,
            rect: BOX,
            settled: (BOX.w, BOX.h),
            turn: 22.0,
            size: 1.0,
            factor: 1.0,
            alpha,
            blur,
            veil: 0.0,
            icon_alpha: 1.0,
        }
    }

    #[test]
    fn a_flat_tilted_round_rect_is_the_round_rect() {
        let path = tilted_round_rect(BOX, 8.0, Tilt::FLAT);
        assert!(path.contains(100.0, 454.0), "the centre");
        assert!(path.contains(179.5, 454.0) && path.contains(100.0, 507.5));
        assert!(!path.contains(20.2, 400.2), "the corner's very vertex");
        assert!(!path.contains(179.8, 507.8), "the far corner's vertex");
        assert!(path.contains(23.0, 403.0), "inside the rounding");
        assert!(!path.contains(181.0, 454.0) && !path.contains(100.0, 399.0));
    }

    #[test]
    fn a_turned_round_rect_ends_at_the_projected_far_edge() {
        let path = tilted_round_rect(BOX, 8.0, SHELF);
        assert!(path.contains(150.0, 454.0));
        assert!(!path.contains(156.0, 454.0), "past the far edge");
        assert!(!path.contains(150.0, 403.0), "above the far edge");
        assert!(path.contains(21.0, 454.0), "the near edge stays");
        // The far edge is shorter than the near one, about the same middle.
        assert!(path.contains(150.0, 409.0) && path.contains(150.0, 499.0));
        assert!(!path.contains(150.0, 505.0));
    }

    #[test]
    fn a_hover_size_grows_the_outline_about_the_middle_of_the_left_edge() {
        let grown = Tilt {
            degrees: 0.0,
            eye: 520.0,
            scale: 1.5,
        };
        let path = tilted_round_rect(BOX, 8.0, grown);
        assert!(path.contains(255.0, 454.0) && !path.contains(261.0, 454.0));
        assert!(path.contains(100.0, 375.0) && !path.contains(100.0, 372.0));
        assert!(!path.contains(19.0, 454.0), "the left edge does not move");
    }

    #[test]
    fn hostile_outlines_are_empty() {
        for rect in [
            Rect { w: 0.0, ..BOX },
            Rect { h: f32::NAN, ..BOX },
            Rect {
                x: f32::INFINITY,
                ..BOX
            },
        ] {
            assert!(tilted_round_rect(rect, 8.0, SHELF).is_empty(), "{rect:?}");
        }
        for scale in [0.0, -1.0, f32::NAN] {
            let tilt = Tilt { scale, ..SHELF };
            assert!(tilted_round_rect(BOX, 8.0, tilt).is_empty(), "{scale}");
        }
        let blind = Tilt { eye: 0.0, ..SHELF };
        assert!(tilted_round_rect(BOX, 8.0, blind).is_empty());
    }

    #[test]
    fn the_layer_rule() {
        assert!(!in_layer(1.0, 0.0), "at rest at full size: drawn directly");
        assert!(in_layer(0.5, 0.0), "a fade is one layer");
        assert!(in_layer(1.0, 1.5), "a blur is one layer");
        assert!(in_layer(0.25, 4.0));
        assert!(!in_layer(1.0, f32::NAN));
    }

    #[test]
    fn the_layer_holds_the_shadow_the_hover_and_the_badge() {
        let around = around(&thumb(0.5, 0.0));
        // The box at the hover size, about the middle of its left edge.
        let (top, bottom) = (454.0 - 54.0 * 1.06, 454.0 + 54.0 * 1.06);
        assert!(around.x <= 20.0 - 33.0 - 9.0 * 1.06);
        assert!(around.x + around.w >= 20.0 + 160.0 * 1.06 + 33.0);
        assert!(around.y <= top - 33.0);
        assert!(around.y + around.h >= bottom + 8.0 + 33.0);
        // A blur reaches three sigmas, 12 px, further on every side.
        let far = super::around(&thumb(0.25, 4.0));
        let further = |a: f32, b: f32| a - b >= 11.99;
        assert!(further(around.x, far.x) && further(around.y, far.y));
        assert!(further(far.x + far.w, around.x + around.w));
        assert!(further(far.y + far.h, around.y + around.h));
    }

    #[test]
    fn the_squeeze_agrees_with_the_projection_at_its_point() {
        // The centre of the box, 80 px from the left edge.
        let (across, down) = squeeze(SHELF, 80.0).expect("factors");
        let (x, s) = SHELF.project(80.0);
        assert!((80.0 * across - x).abs() < 1e-3 && (down - s).abs() < 1e-6);
        // 9 px further the map is under 1 % off the projection.
        let (x, s) = SHELF.project(89.0);
        assert!((89.0 * across - x).abs() < 0.01 * x);
        assert!((down - s).abs() < 0.01 * s);
        // Flat and at the hover size: the size alone.
        let hover = Tilt {
            degrees: 0.0,
            eye: 520.0,
            scale: 1.06,
        };
        assert_eq!(squeeze(hover, 80.0), Some((1.06, 1.06)));
        for scale in [0.0, -1.0, f32::NAN] {
            assert_eq!(squeeze(Tilt { scale, ..SHELF }, 80.0), None, "{scale}");
        }
    }

    #[test]
    fn a_mark_is_never_nothing() {
        let windows = [
            Window {
                id: 1,
                app_id: None,
                title: Some("kitty".to_owned()),
                icon_name: Some("kitty".to_owned()),
            },
            Window {
                id: 2,
                app_id: None,
                title: Some("bash".to_owned()),
                icon_name: None,
            },
        ];
        let mut marks = Marks::default();
        marks.gap_seen(7, Some("foot"));
        marks.gap_seen(8, None);
        let (pictures, mut shadows) = (Pictures::default(), Shadows::default());
        let look = Look {
            ink: Ink {
                fill: Color(255, 255, 255, 0.1),
                notch: Color(255, 255, 255, 0.16),
                notch_near: Color(255, 255, 255, 0.22),
                text: Color(255, 255, 255, 1.0),
                body: 14.0,
                radius: 8.0,
                dpr: 1.0,
            },
            windows: &windows,
            marks: &marks,
            pictures: &pictures,
            shadows: &mut shadows,
        };
        let (icon, initial) = (
            |name: &str| Mark::Icon(name.to_owned()),
            |text: &str| Mark::Initial(text.to_owned()),
        );
        assert_eq!(look.window(1), Some(icon("kitty")));
        assert_eq!(look.window(2), Some(initial("B")));
        assert_eq!(look.window(3), None);
        // A box shows its icon, else its initial, else "?".
        assert_eq!(look.boxed(1), icon("kitty"));
        assert_eq!(look.boxed(2), initial("B"));
        assert_eq!(look.boxed(3), initial("?"));
        // The gap: the model's icon, else what the window's box would show.
        assert_eq!(look.gap(7), icon("foot"));
        assert_eq!(look.gap(8), initial("?"));
        assert_eq!(look.gap(2), initial("B"));
    }

    #[test]
    fn debug_prints_the_kind_of_a_mark_and_no_initial() {
        let initial = Mark::Initial("Z".to_owned());
        assert_eq!(format!("{initial:?}"), "Initial(..)");
        let icon = Mark::Icon("kitty".to_owned());
        assert_eq!(format!("{icon:?}"), "Icon(..)");
        for art in [Art::Box(initial.clone()), Art::Gap(initial)] {
            let text = format!("{art:?}");
            assert!(!text.contains('Z'), "{text}");
        }
    }

    #[test]
    fn the_veil_is_the_previews() {
        assert_eq!(VEIL, Color(255, 255, 255, 0.078));
        assert_eq!((VEIL.3 * 255.0).round(), 20.0, "#ffffff14");
    }

    #[test]
    fn a_badge_shrinks_with_its_thumbnail_but_not_under_18_px() {
        assert_eq!(badge_side(1.0), 30.0);
        assert_eq!(badge_side(0.7), 21.0);
        assert_eq!(badge_side(0.45), 18.0);
        assert_eq!(badge_side(f32::NAN), 18.0);
    }
}
