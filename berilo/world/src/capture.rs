//! A screenshot of the whole page over DevTools (design 2 row 12, threat model 6.8): how tall the view must be for the page, the bounds, and the answer.

use std::{fmt, sync::Arc};

use serde_json::Value;

/// The tallest picture taken, in pixels of the picture: under the 16 384 a
/// GPU frame may have a side (4.4), whatever the screen's scale.
pub const HEIGHT_MAX: u32 = 16_000;
/// The largest PNG taken.
pub const PNG_MAX: usize = 64 * 1024 * 1024;
/// [`PNG_MAX`] in base64.
pub const BASE64_MAX: usize = PNG_MAX.div_ceil(3) * 4;
/// A screenshot's answer: its base64 and the JSON around it. A longer one is
/// not read.
pub(crate) const ANSWER_MAX: usize = BASE64_MAX + 1024;

/// Why there is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureError {
    /// DevTools refused, the renderer went, or the page has no size.
    Failed,
    /// Over [`PNG_MAX`].
    TooLarge,
    /// The view was resized, hidden or sent elsewhere.
    Interrupted,
    /// Another one is under way; this one never started.
    Busy,
}

/// The picture, still as DevTools answered it: nothing here decodes it.
#[derive(Clone, PartialEq, Eq)]
pub struct Captured {
    answer: Arc<Vec<u8>>,
    /// The picture's height, and the whole page's, in the picture's pixels.
    pub height: u32,
    pub full: u32,
}

impl Captured {
    /// A picture of this size with no bytes, for the window's tests.
    pub fn fake(height: u32, full: u32) -> Self {
        Self::new(&[], height, full)
    }

    pub(crate) fn new(answer: &[u8], height: u32, full: u32) -> Self {
        Self {
            answer: Arc::new(answer.to_vec()),
            height,
            full,
        }
    }

    /// The PNG as base64, at most [`BASE64_MAX`]; `None` when the answer
    /// holds none or a longer one. Reads the whole answer: off the UI thread.
    pub fn base64(&self) -> Option<&str> {
        const KEY: &[u8] = b"\"data\":\"";
        let start = self.answer.windows(KEY.len()).position(|at| at == KEY)? + KEY.len();
        let rest = self.answer.get(start..)?;
        let end = rest.iter().position(|&byte| byte == b'"')?;
        let data = rest.get(..end).filter(|data| data.len() <= BASE64_MAX)?;
        std::str::from_utf8(data).ok()
    }
}

impl fmt::Debug for Captured {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Captured({} of {} px)", self.height, self.full)
    }
}

/// What the first look at the page says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// How tall the view must be for the shot, in its own logical pixels:
    /// never less than it is, never more than [`HEIGHT_MAX`] of the picture.
    pub height: u32,
    /// Where the page is scrolled to, in CSS pixels: a view as tall as the
    /// page loses it.
    pub scroll: (f64, f64),
}

/// The page's height in the view's logical pixels, from a
/// `Page.getLayoutMetrics` result: CSS pixels times the page's zoom.
fn height(metrics: &Value) -> Option<f64> {
    let css = metrics["cssContentSize"]["height"]
        .as_f64()
        .filter(|length| length.is_finite() && *length >= 1.0)?;
    let zoom = metrics["cssVisualViewport"]["zoom"].as_f64();
    let zoom = zoom.filter(|zoom| zoom.is_finite() && *zoom > 0.0);
    Some(css * zoom.unwrap_or(1.0))
}

/// For a view `view` logical pixels tall drawn at `scale`.
pub(crate) fn measure(metrics: &Value, view: u32, scale: f32) -> Option<Measured> {
    let page = height(metrics)?;
    // A float to integer cast saturates.
    let most = (f64::from(HEIGHT_MAX) / f64::from(scale.max(0.1))).floor() as u32;
    let offset = |side: &str| {
        let at = metrics["cssVisualViewport"][side].as_f64();
        at.filter(|at| at.is_finite()).map_or(0.0, |at| at.max(0.0))
    };
    Some(Measured {
        height: (page.ceil() as u32).min(most).max(view),
        scroll: (offset("pageX"), offset("pageY")),
    })
}

/// The picture's height and the whole page's, in the picture's pixels, with
/// the view `view` logical pixels tall.
pub(crate) fn sizes(metrics: &Value, view: u32, scale: f32) -> Option<(u32, u32)> {
    let pixels = |logical: f64| (logical * f64::from(scale)).round() as u32;
    let taken = pixels(f64::from(view));
    let full = pixels(height(metrics)?).max(1);
    Some((taken.min(full), full))
}
