//! What the shell's look value (`CELESTINA_LOOK`) does to the prompt: its
//! sizes, radii and text factor ([`Plan`]) and its accent ([`Accent`]).
//!
//! Only the painter reads this; nothing here can fail, and the default look is
//! the prompt as it was before the value existed, pixel for pixel.
#![forbid(unsafe_code)]

use celestina_tokens::{radius, type_scale, LockLook, Metrics, Rgba, DARK};

use crate::paint::Fonts;
use crate::reveal::RISE_PX;

/// Logical width of the panel (field and status capsules), at every look.
pub const PANEL_W: f32 = 360.0;
/// The clock's size: twice the display step, large text by the WCAG measure.
const CLOCK_SIZE: f32 = type_scale::DISPLAY * 2.0;
/// The room under the date, over the banner and under the banner.
const DATE_GAP: f32 = 10.0;
const BANNER_GAP_ABOVE: f32 = 6.0;
const BANNER_GAP_BELOW: f32 = 9.0;
/// Between two lines of the status capsule.
pub const LINE_GAP: f32 = 6.0;
/// The least room kept for the status capsule: the longest status at the
/// default look.
const STATUS_ROOM: f32 = 224.0;
/// The output scales the longest status is measured at: line heights round to
/// a device pixel, so the logical height differs a little between them.
const MEASURED_SCALES: [f32; 5] = [1.0, 1.25, 1.5, 1.75, 2.0];

/// The painter's line height rule, in logical pixels.
fn line_height(size: f32) -> f32 {
    (size * 1.3).round()
}

/// Where the prompt's parts sit and how large they are, logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The factor on every type size.
    text: f32,
    /// Margin around the panel inside the prompt rectangle.
    pub pad: f32,
    /// Between the field and the status capsule.
    pub gap: f32,
    pub status_pad: f32,
    pub clock_line: f32,
    pub banner_top: f32,
    pub field_top: f32,
    pub field_height: f32,
    pub field_radius: f32,
    pub status_radius: f32,
    status_room: f32,
    /// `None` at the style's own accent, which the lock has never drawn.
    pub accent: Option<Accent>,
}

impl Plan {
    /// The plan of `look` with room for a status of the default look's length;
    /// [`Plan::with_room_for`] makes room for a longer one.
    #[must_use]
    pub fn new(look: &LockLook) -> Self {
        let metrics = Metrics::of(look.density, look.roundness);
        let line = |size: f32| line_height(size * look.text);
        let clock_line = line(CLOCK_SIZE);
        let banner_top = clock_line + line(type_scale::TITLE) + DATE_GAP + BANNER_GAP_ABOVE;
        Self {
            text: look.text,
            pad: metrics.spacing.lg,
            gap: metrics.spacing.md,
            status_pad: metrics.spacing.md,
            clock_line,
            banner_top,
            field_top: banner_top + line(type_scale::BODY) + BANNER_GAP_BELOW,
            field_height: metrics.large_row,
            field_radius: metrics.radius.button.unwrap_or(radius::PILL),
            status_radius: metrics.radius.lg,
            status_room: STATUS_ROOM,
            accent: Accent::of(look.accent),
        }
    }

    /// The same plan with room for the status capsule of `lines` (text and
    /// token size) as `fonts` sets them.
    #[must_use]
    pub fn with_room_for(mut self, fonts: &mut Fonts, lines: &[(String, f32)]) -> Self {
        for scale in MEASURED_SCALES {
            let (_, height) = self.status_heights(fonts, lines, scale);
            self.status_room = self.status_room.max(height / scale);
        }
        self
    }

    /// The height of each status line and of the whole capsule, in the pixels
    /// of an output of `scale`.
    pub fn status_heights(
        &self,
        fonts: &mut Fonts,
        lines: &[(String, f32)],
        scale: f32,
    ) -> (Vec<f32>, f32) {
        let width = self.status_width() * scale;
        let heights: Vec<f32> = lines
            .iter()
            .map(|(text, size)| {
                fonts
                    .measure(text, self.type_size(*size) * scale, Some(width))
                    .height
            })
            .collect();
        let gaps = LINE_GAP * lines.len().saturating_sub(1) as f32;
        let whole = heights.iter().sum::<f32>() + (gaps + 2.0 * self.status_pad) * scale;
        (heights, whole)
    }

    /// A type token at this look.
    #[must_use]
    pub fn type_size(&self, token: f32) -> f32 {
        token * self.text
    }

    #[must_use]
    pub fn clock_size(&self) -> f32 {
        self.type_size(CLOCK_SIZE)
    }

    /// The width a status line wraps at.
    #[must_use]
    pub fn status_width(&self) -> f32 {
        PANEL_W - 2.0 * self.status_pad
    }

    #[must_use]
    pub fn status_top(&self) -> f32 {
        self.field_top + self.field_height + self.gap
    }

    /// The prompt rectangle: the panel and its margin, and the whole column
    /// with the distance the arrival lowers it by.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        (
            PANEL_W + 2.0 * self.pad,
            self.status_top() + self.status_room + RISE_PX,
        )
    }
}

/// The colours of an accent the person chose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    /// The fill of an "on" mark (Caps Lock).
    pub fill: Rgba,
    /// The ink on [`Accent::fill`], at least 4.5:1.
    pub ink: Rgba,
    /// The focused field's outline, at least 3:1 over the field.
    pub ring: Rgba,
}

impl Accent {
    fn of(rgb: [u8; 3]) -> Option<Self> {
        let fill = opaque(rgb);
        if fill == DARK.accent {
            return None;
        }
        // Black or white reaches 4.5:1 over any colour.
        let ink = [DARK.accent_ink, opaque([255; 3])]
            .into_iter()
            .find(|ink| ratio(*ink, fill) >= 4.5)
            .unwrap_or(opaque([0; 3]));
        let ring = (0..=10u8)
            .map(|tenths| lighter(rgb, tenths))
            .find(|ring| ratio(*ring, DARK.elevated) >= 3.0)
            .unwrap_or(DARK.text);
        Some(Self { fill, ink, ring })
    }
}

const fn opaque([r, g, b]: [u8; 3]) -> Rgba {
    // style: allow the person's accent converted, data
    Rgba { r, g, b, a: 1.0 }
}

/// `rgb` mixed `tenths` of the way to white.
fn lighter(rgb: [u8; 3], tenths: u8) -> Rgba {
    opaque(rgb.map(|c| c + ((u16::from(255 - c) * u16::from(tenths.min(10))) / 10) as u8))
}

/// The WCAG ratio of two opaque colours. `celestina-paint` owns the theme's
/// contrast rules, but it is not in this process's closure (`closure.allow`).
fn ratio(a: Rgba, b: Rgba) -> f32 {
    let luminance = |c: Rgba| {
        let linear = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_accent_has_a_readable_ink_and_a_visible_ring() {
        assert_eq!(Accent::of(LockLook::DEFAULT.accent), None);
        let steps = || (0..=255u8).step_by(15);
        for r in steps() {
            for g in steps() {
                for b in steps() {
                    let Some(accent) = Accent::of([r, g, b]) else {
                        continue;
                    };
                    assert_eq!(accent.fill, opaque([r, g, b]));
                    let ink = ratio(accent.ink, accent.fill);
                    assert!(ink >= 4.5, "ink {ink:.2} on {r},{g},{b}");
                    let ring = ratio(accent.ring, DARK.elevated);
                    assert!(ring >= 3.0, "ring {ring:.2} for {r},{g},{b}");
                }
            }
        }
        // The author's white: dark ink, the accent itself as the ring.
        let white = Accent::of([0xf7, 0xf8, 0xfc]).expect("not the default");
        assert_eq!(white.ink, DARK.accent_ink);
        assert_eq!(white.ring, white.fill);
    }
}
