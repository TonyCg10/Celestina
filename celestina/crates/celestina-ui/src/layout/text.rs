//! How a text node takes its width: the leaf measure of each [`TextFit`]
//! (wrap, elide) and, once the rects are known, the cut it shows.
#![forbid(unsafe_code)]

use celestina_paint::TextStyle;
use taffy::AvailableSpace;

use super::CUT_SLACK;
use crate::{
    ellipsis::{fit_end, fit_middle, longest_middle, longest_start},
    tree::Slot,
    view::{TextFit, ViewKind},
};

/// Sizes kept per text: taffy asks a handful of widths per layout, and a
/// resize must not grow the list for ever.
const SIZES_KEPT: usize = 8;

/// What was measured and cut of one text in one style at one device ratio;
/// cleared when any of them, or the fit, changes.
#[derive(Default)]
pub struct TextCache {
    /// The size at each wrap width asked, the oldest first.
    sizes: Vec<(Option<f32>, (f32, f32))>,
    longest_word: Option<f32>,
    line_height: Option<f32>,
    /// The unrounded content width of the node: wrapping at the rounded one
    /// could break a line the measure did not.
    pub room: f32,
    /// The width `shown` was made for, and the wrap width of a `Wrap` text.
    fitted_at: Option<f32>,
    /// The cut text; `None` while the whole text shows.
    shown: Option<String>,
}

impl TextCache {
    /// The natural width once measured unbounded: bounded measures are narrower.
    pub fn widest(&self) -> Option<f32> {
        self.sizes.iter().map(|s| s.1 .0).reduce(f32::max)
    }

    /// Forgets what was measured and cut. The room stays: a leaving node is
    /// not laid out again.
    pub fn clear(&mut self) {
        *self = TextCache {
            room: self.room,
            ..TextCache::default()
        };
    }

    /// What is painted of `text`, and the width it wraps at.
    pub fn painted<'a>(
        &'a self,
        text: &'a str,
        fit: TextFit,
        max_width: Option<f32>,
    ) -> (&'a str, Option<f32>) {
        let wrap = match fit {
            TextFit::Natural => max_width,
            TextFit::Wrap { .. } | TextFit::WrapMiddle { .. } => self.fitted_at.or(max_width),
            TextFit::End | TextFit::Middle => None,
        };
        (self.shown.as_deref().unwrap_or(text), wrap)
    }

    fn size(
        &mut self,
        text: &str,
        style: &TextStyle,
        width: Option<f32>,
        measure: &mut impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
    ) -> (f32, f32) {
        if let Some((_, size)) = self.sizes.iter().find(|(w, _)| *w == width) {
            return *size;
        }
        let size = measure(text, style, width);
        if self.sizes.len() == SIZES_KEPT {
            self.sizes.remove(0);
        }
        self.sizes.push((width, size));
        size
    }

    /// The height of `lines` lines (at least one).
    fn height_of(
        &mut self,
        lines: u16,
        style: &TextStyle,
        measure: &mut impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
    ) -> f32 {
        let line = *self
            .line_height
            .get_or_insert_with(|| measure("x", style, None).1);
        line * f32::from(lines.max(1))
    }
}

/// The leaf size of the text of `slot` given `available` width (the known
/// content width when taffy has one); `None` when the node is no text.
pub fn measure_text(
    slot: &mut Slot,
    available: AvailableSpace,
    measure: &mut impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
) -> Option<(f32, f32)> {
    let ViewKind::Text {
        text,
        style,
        max_width,
        fit,
    } = &slot.kind
    else {
        return None;
    };
    let cache = &mut slot.text;
    let cap = max_width.filter(|w| w.is_finite());
    let capped = |w: f32| cap.map_or(w, |cap| w.min(cap));
    Some(match fit {
        TextFit::Natural => cache.size(text, style, cap, measure),
        // A file name is often one long word: its box may take any width.
        TextFit::WrapMiddle { .. } if matches!(available, AvailableSpace::MinContent) => {
            (0.0, cache.size(text, style, None, measure).1)
        }
        TextFit::Wrap { .. } | TextFit::WrapMiddle { .. } => {
            let max_lines = match *fit {
                TextFit::WrapMiddle { max_lines } => Some(max_lines),
                TextFit::Wrap { max_lines } => max_lines,
                _ => None,
            };
            let width = match available {
                AvailableSpace::Definite(w) if w.is_finite() => Some(capped(w.max(0.0))),
                AvailableSpace::MinContent => {
                    let word = *cache
                        .longest_word
                        .get_or_insert_with(|| longest_word(text, style, measure));
                    Some(capped(word))
                }
                _ => cap,
            };
            let (w, h) = cache.size(text, style, width, measure);
            match max_lines {
                Some(n) => (w, h.min(cache.height_of(n, style, measure))),
                None => (w, h),
            }
        }
        TextFit::End | TextFit::Middle => {
            let (w, h) = cache.size(text, style, None, measure);
            let w = match available {
                AvailableSpace::Definite(room) => w.min(room.max(0.0)),
                AvailableSpace::MinContent => 0.0,
                AvailableSpace::MaxContent => w,
            };
            (capped(w), h)
        }
    })
}

/// The width of the widest piece of `text` no wrap may break.
fn longest_word(
    text: &str,
    style: &TextStyle,
    measure: &mut impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
) -> f32 {
    // No-break spaces hold their words together.
    text.split(|c: char| c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{202f}'))
        .filter(|word| !word.is_empty())
        .map(|word| measure(word, style, None).0)
        .fold(0.0, f32::max)
}

/// Cuts the text of a laid-out `slot` to its box with an ellipsis, or shows
/// it whole again; the shaped run is dropped only when what is painted
/// changes.
pub fn fit_text(
    slot: &mut Slot,
    measure: &mut impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
) {
    let ViewKind::Text {
        text,
        style,
        max_width,
        fit,
    } = &slot.kind
    else {
        return;
    };
    let cache = &mut slot.text;
    let room = max_width
        .filter(|w| w.is_finite())
        .map_or(cache.room, |cap| cache.room.min(cap));
    let width = match fit {
        // It wraps at its own width, whatever its box.
        TextFit::Natural if max_width.is_some() => return,
        TextFit::Natural => slot.rect.w,
        _ => room,
    };
    if cache.fitted_at == Some(width) {
        return;
    }
    let shown = match fit {
        TextFit::Wrap { max_lines: None } => None,
        TextFit::Wrap { max_lines: Some(n) } => {
            // Half a pixel forgives the sum of the lines' rounding.
            let most = cache.height_of(*n, style, measure) + 0.5;
            (cache.size(text, style, Some(width), measure).1 > most)
                .then(|| longest_start(text, |s| measure(s, style, Some(width)).1 <= most))
        }
        TextFit::WrapMiddle { max_lines } => {
            let most = cache.height_of(*max_lines, style, measure) + 0.5;
            (cache.size(text, style, Some(width), measure).1 > most)
                .then(|| longest_middle(text, |s| measure(s, style, Some(width)).1 <= most))
        }
        TextFit::Natural if width <= 0.0 => None,
        // Squeezed to nothing, it shows nothing rather than run over its
        // siblings.
        TextFit::End | TextFit::Middle if width <= 0.0 => Some(String::new()),
        TextFit::Natural | TextFit::End | TextFit::Middle => {
            let wide = cache.size(text, style, None, measure).0 > width + CUT_SLACK;
            let width_of = |s: &str| measure(s, style, None).0;
            wide.then(|| match fit {
                TextFit::Middle => fit_middle(text, width, width_of),
                _ => fit_end(text, width, width_of),
            })
        }
    };
    let wraps = matches!(fit, TextFit::Wrap { .. } | TextFit::WrapMiddle { .. });
    if shown != cache.shown || wraps {
        slot.run = None;
    }
    cache.shown = shown;
    cache.fitted_at = Some(width);
}
