//! What a window or a glass layer has under its tree: the liquid's rim over the compositor's blur, or
//! the opaque fallback and its hairline without it.

use celestina_app_kit::border;
use celestina_paint::{Color, Painter, Rect, Theme};

/// The window's background, under the tree. Over the compositor's blur it is
/// the rim alone, on the window's rounded outline (the compositor clips and
/// refracts there); without it, the opaque fallback fill and the window's
/// hairline inset half its width at the window radius less that half, so its
/// outer edge follows the corner niri clips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Backdrop {
    /// The opaque fallback fill; none over the blur.
    pub fill: Option<Color>,
    /// The hairline's colour, fallback only.
    pub edge: Option<Color>,
    /// The rectangle the hairline is centred on.
    pub edge_rect: Rect,
    /// The hairline's width.
    pub width: f32,
    /// The hairline's corner radius.
    pub radius: f32,
    /// The fill's corner radius: 0 for a window (niri clips its corners),
    /// the plate's for a layer.
    pub fill_radius: f32,
    /// The rim's rect and radius, over the blur only.
    pub rim: Option<(Rect, f32)>,
}

impl Backdrop {
    /// The backdrop of a window of logical `size`: the rim follows
    /// `blur_available`, nothing else does.
    pub fn of(theme: &Theme, blur_available: bool, size: (f32, f32)) -> Backdrop {
        let round = theme.material.radius_window;
        Backdrop::over(
            Rect::whole(size),
            blur_available,
            round,
            0.0,
            theme.compositor_glass_fallback,
            theme.hairline_window,
        )
    }

    /// The plate of a glass layer of logical `size` ([`crate::LayerSpec::blur`]):
    /// the liquid with its rim at the floating radius (the opaque fallback
    /// inside the floating hairline without the blur), as a menu is drawn.
    pub fn glass(theme: &Theme, blur_available: bool, size: (f32, f32)) -> Backdrop {
        let round = theme.radius_lg;
        Backdrop::over(
            Rect::whole(size),
            blur_available,
            round,
            round,
            theme.compositor_glass_fallback,
            theme.hairline_floating,
        )
    }

    fn over(
        whole: Rect,
        blur_available: bool,
        round: f32,
        fill_radius: f32,
        fallback: Color,
        edge: Color,
    ) -> Backdrop {
        let width = border::HAIRLINE;
        let inset = width / 2.0;
        Backdrop {
            fill: (!blur_available).then_some(fallback),
            edge: (!blur_available).then_some(edge),
            edge_rect: Rect {
                x: whole.x + inset,
                y: whole.y + inset,
                w: (whole.w - width).max(0.0),
                h: (whole.h - width).max(0.0),
            },
            width,
            radius: round - inset,
            fill_radius,
            rim: blur_available.then_some((whole, round)),
        }
    }

    /// Draws it on a surface of logical `size`, before the tree.
    pub fn paint(&self, painter: &mut Painter, size: (f32, f32)) {
        if let Some(fill) = self.fill {
            painter.fill_rounded(Rect::whole(size), self.fill_radius, fill);
        }
        if let Some(edge) = self.edge {
            painter.stroke_rounded(self.edge_rect, self.radius, self.width, edge);
        }
        if let Some((rect, radius)) = self.rim {
            painter.rim(rect, radius);
        }
    }
}
