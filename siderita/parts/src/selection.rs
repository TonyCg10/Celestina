//! Rubber band selection maths: the drag threshold, what a band crosses,
//! Ctrl adding, and the autoscroll past the viewport's edge. Host-free.

use std::{collections::BTreeSet, path::PathBuf};

use celestina_app::Rect;

/// How far the pointer travels before a press becomes a band (px).
pub const THRESHOLD: f32 = 4.0;
/// The strip inside each edge of the viewport where the band scrolls it, and
/// the step per tick at its inner edge (px; the Qt build's 30 and 18).
pub const STRIP: f32 = 30.0;
pub const STEP: f32 = 18.0;
/// The most the step grows to with the pointer far past the edge.
pub const AUTOSCROLL_MAX: f32 = 2.0 * STEP;

/// An entry's place in the scrolled content (not in the viewport).
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub path: PathBuf,
    pub rect: Rect,
}

/// A press on the card's body that may become a band. Points are in content
/// coordinates, so the band keeps its anchor while the list scrolls.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    anchor: (f32, f32),
    point: (f32, f32),
    live: bool,
    /// Ctrl was held at the press: the band adds to the selection.
    pub additive: bool,
    /// The selection at the press, kept when `additive`.
    base: BTreeSet<PathBuf>,
}

impl Band {
    pub fn press(at: (f32, f32), additive: bool, base: BTreeSet<PathBuf>) -> Band {
        Band {
            anchor: at,
            point: at,
            live: false,
            additive,
            base,
        }
    }

    /// Moves the free corner; the band goes live once the pointer is
    /// `THRESHOLD` away from the anchor in either axis.
    pub fn drag(&mut self, to: (f32, f32)) {
        self.point = to;
        if (to.0 - self.anchor.0).abs() >= THRESHOLD || (to.1 - self.anchor.1).abs() >= THRESHOLD {
            self.live = true;
        }
    }

    /// The selection at the press.
    pub fn base(&self) -> &BTreeSet<PathBuf> {
        &self.base
    }

    pub fn live(&self) -> bool {
        self.live
    }

    /// The band's rectangle in content coordinates.
    pub fn rect(&self) -> Rect {
        let (x0, x1) = ordered(self.anchor.0, self.point.0);
        let (y0, y1) = ordered(self.anchor.1, self.point.1);
        Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    /// The selection the band stands for over `items`: what it crosses,
    /// with the selection of the press when Ctrl was held. Nothing until live.
    pub fn selection(&self, items: &[Placed]) -> BTreeSet<PathBuf> {
        let mut picked: BTreeSet<PathBuf> = if self.additive {
            self.base.clone()
        } else {
            BTreeSet::new()
        };
        if self.live {
            let band = self.rect();
            picked.extend(
                items
                    .iter()
                    .filter(|item| crosses(band, item.rect))
                    .map(|item| item.path.clone()),
            );
        }
        picked
    }
}

fn ordered(a: f32, b: f32) -> (f32, f32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn crosses(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// How far to scroll this tick for a pointer at `y` over a viewport from
/// `top` to `bottom` (viewport coordinates): negative in the top strip or
/// above it, positive in the bottom one or below, zero between. The step is
/// 0 at the strip's inner edge, `STEP` at the viewport's edge and grows past
/// it to [`AUTOSCROLL_MAX`].
pub fn autoscroll(y: f32, top: f32, bottom: f32) -> f32 {
    let depth = if y < top + STRIP {
        -(top + STRIP - y)
    } else if y > bottom - STRIP {
        y - (bottom - STRIP)
    } else {
        return 0.0;
    };
    (depth / STRIP * STEP).clamp(-AUTOSCROLL_MAX, AUTOSCROLL_MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(name: &str, x: f32, y: f32) -> Placed {
        Placed {
            path: PathBuf::from(name),
            rect: Rect {
                x,
                y,
                w: 100.0,
                h: 50.0,
            },
        }
    }

    fn items() -> Vec<Placed> {
        vec![
            cell("/a", 0.0, 0.0),
            cell("/b", 0.0, 50.0),
            cell("/c", 0.0, 100.0),
        ]
    }

    #[test]
    fn band_selects_what_it_crosses() {
        let mut band = Band::press((10.0, 40.0), false, BTreeSet::new());
        band.drag((12.0, 42.0));
        assert!(!band.live(), "under the threshold nothing is selected");
        assert!(band.selection(&items()).is_empty());
        band.drag((20.0, 60.0));
        let picked = band.selection(&items());
        assert_eq!(
            picked,
            BTreeSet::from([PathBuf::from("/a"), PathBuf::from("/b")])
        );
        // Dragging back up shrinks it; the band may also run upward.
        band.drag((20.0, 30.0));
        assert_eq!(
            band.selection(&items()),
            BTreeSet::from([PathBuf::from("/a")])
        );
        assert_eq!(band.rect().y, 30.0);
        assert_eq!(band.rect().h, 10.0);
    }

    #[test]
    fn ctrl_band_adds() {
        let base = BTreeSet::from([PathBuf::from("/c")]);
        let mut plain = Band::press((10.0, 5.0), false, base.clone());
        let mut ctrl = Band::press((10.0, 5.0), true, base);
        plain.drag((20.0, 20.0));
        ctrl.drag((20.0, 20.0));
        assert_eq!(
            plain.selection(&items()),
            BTreeSet::from([PathBuf::from("/a")])
        );
        assert_eq!(
            ctrl.selection(&items()),
            BTreeSet::from([PathBuf::from("/a"), PathBuf::from("/c")])
        );
        // A ctrl click that never became a band keeps what was there.
        let still = Band::press((10.0, 5.0), true, BTreeSet::from([PathBuf::from("/c")]));
        assert_eq!(
            still.selection(&items()),
            BTreeSet::from([PathBuf::from("/c")])
        );
    }

    #[test]
    fn band_autoscrolls_past_the_edge() {
        assert_eq!(autoscroll(100.0, 0.0, 400.0), 0.0);
        assert_eq!(autoscroll(370.0, 0.0, 400.0), 0.0, "the strip's inner edge");
        assert!(autoscroll(385.0, 0.0, 400.0) > 0.0, "inside the strip");
        assert_eq!(autoscroll(400.0, 0.0, 400.0), STEP);
        assert!(autoscroll(420.0, 0.0, 400.0) > STEP, "past the edge");
        assert!(autoscroll(-10.0, 0.0, 400.0) < -STEP);
        assert!(autoscroll(15.0, 0.0, 400.0) < 0.0);
        assert_eq!(autoscroll(5000.0, 0.0, 400.0), AUTOSCROLL_MAX);
        assert_eq!(autoscroll(-5000.0, 0.0, 400.0), -AUTOSCROLL_MAX);
    }
}
