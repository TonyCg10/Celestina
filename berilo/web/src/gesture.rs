//! The trail of a mouse gesture over the page and the name of what it would do, beside the pointer (preview 8A): state and view. It follows the hand and has no motion of its own, so reduced motion changes nothing.

use berilo_engine::seam::ViewId;
use berilo_gesture::{Gesture, Gestures, Stroke};
use celestina_app::ViewCx;
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

/// The approved preview's measures.
const LINE: f32 = 3.0;
const SHADOW: f32 = 5.0;
const HEIGHT: f32 = 40.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 10.0;
const ICON: f32 = 16.0;
/// From the pointer to the capsule's near corner.
const OFFSET: f32 = 10.0;
/// Room the widest name needs, on whichever side of the pointer it goes.
const BAND: f32 = 220.0;

/// What one window holds of its held right press.
#[derive(Default)]
pub struct Trail {
    pub held: Gestures,
    /// The view the press is on.
    of: Option<ViewId>,
    /// The page area's size, as last laid out.
    area: (f32, f32),
}

/// The capsule's band: its left edge and top, and whether it lies left of the
/// pointer at `(x, y)`, its capsule at the band's end.
fn place((x, y): (f32, f32), area: (f32, f32)) -> (f32, f32, bool) {
    let flipped = x + OFFSET + BAND > area.0;
    let left = if flipped {
        x - OFFSET - BAND
    } else {
        x + OFFSET
    };
    let top = if y + OFFSET + HEIGHT > area.1 {
        y - OFFSET - HEIGHT
    } else {
        y + OFFSET
    };
    (
        left.clamp(0.0, (area.0 - BAND).max(0.0)),
        top.clamp(0.0, (area.1 - HEIGHT).max(0.0)),
        flipped,
    )
}

fn words(gesture: Option<Gesture>) -> (&'static str, &'static str) {
    match gesture {
        Some(Gesture::Back) => ("chevron-left", berilo_copy::BACK),
        Some(Gesture::Forward) => ("chevron-right", berilo_copy::FORWARD),
        Some(Gesture::Reload) => ("view-refresh", berilo_copy::RELOAD),
        Some(Gesture::NewTab) => ("plus", berilo_copy::NEW_TAB_GESTURE),
        Some(Gesture::CloseTab) => ("x", berilo_copy::CLOSE_TAB),
        Some(Gesture::NextPage) => ("chevron-right", berilo_copy::NEXT_PAGE),
        Some(Gesture::PrevPage) => ("chevron-left", berilo_copy::PREV_PAGE),
        Some(Gesture::LoadMore) => ("chevron-down", berilo_copy::LOAD_MORE),
        None => ("info", berilo_copy::NO_GESTURE),
    }
}

/// The path as one line, `down` px lower.
fn path(stroke: &Stroke, down: f32) -> ShapePath {
    let mut path = ShapePath::new();
    for (at, (x, y)) in stroke.trail().iter().enumerate() {
        if at == 0 {
            path.move_to(*x, y + down);
        } else {
            path.line_to(*x, y + down);
        }
    }
    path
}

impl Trail {
    pub fn set_area(&mut self, area: (f32, f32)) {
        self.area = area;
    }

    /// The held press is on `view`.
    pub fn on(&mut self, view: ViewId) {
        self.of = Some(view);
    }

    /// The view the press is on.
    pub fn of(&self) -> Option<ViewId> {
        self.of
    }

    /// The trail and the name over the page of `front`, as absolute children of
    /// the page area; nothing until the press is a gesture.
    pub fn view(&self, front: Option<ViewId>, cx: &ViewCx<'_>) -> Vec<View> {
        let Some(stroke) = self.held.drawing().filter(|_| self.of == front) else {
            return Vec::new();
        };
        let line = |down, width, role| DrawPart {
            shape: DrawShape::Line {
                path: path(stroke, down),
                width,
            },
            ink: Ink::of(role),
        };
        let trail = view::draw(
            Key::named("gesture-trail"),
            vec![
                line(1.0, SHADOW, Role::Scrim),
                line(0.0, LINE, Role::Accent),
            ],
        )
        .absolute(0.0, 0.0)
        .size(self.area.0, self.area.1);
        let (icon, name) = words(stroke.gesture());
        let mut capsule = view::row(Key::named("gesture-name"))
            .height(HEIGHT)
            .haze(HEIGHT / 2.0)
            .stroke(Role::HairlineCard)
            .radius(HEIGHT / 2.0)
            .padding_xy(PADDING, 0.0)
            .gap(GAP)
            .child(view::icon(Key::named("gesture-icon"), icon, ICON).tint(Role::TextHi))
            .child(view::text(
                Key::named("gesture-text"),
                name,
                TextStyle {
                    size: cx.theme.type_scale.row_secondary,
                    weight: Weight::Semibold,
                    tabular: false,
                    role: Role::TextHi,
                },
            ));
        capsule.style.align_items = taffy::AlignItems::CENTER;
        let at = stroke.trail().last().copied().unwrap_or(stroke.origin());
        let (left, top, flipped) = place(at, self.area);
        let mut band = view::row(Key::named("gesture-band"))
            .absolute(left, top)
            .width(BAND)
            .height(HEIGHT)
            .child(capsule);
        if flipped {
            band.style.justify_content = taffy::JustifyContent::FLEX_END;
        }
        vec![trail, band]
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use berilo_gesture::BTN_RIGHT;
    use celestina_app::{
        controls::testing::{
            fit::{check_fit, FitFault},
            laid_out, rect_of,
        },
        ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    const SMALLEST: (f32, f32) = (480.0, 360.0);

    /// A page of `size` with a press drawn to `to` over it.
    fn drawn(to: (f32, f32), theme: &Theme, size: (f32, f32)) -> View {
        let mut trail = Trail::default();
        trail.set_area(size);
        trail.on(ViewId(1));
        trail.held.press(BTN_RIGHT, 20.0, 20.0, true);
        trail.held.motion(to.0, to.1);
        let look = SurfaceLook {
            theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let tree = Tree::new(false, theme);
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
            view::raw_area(Key::named("page"))
                .size(size.0, size.1)
                .clip()
                .children(trail.view(Some(ViewId(1)), cx))
        })
    }

    #[test]
    fn the_trail_and_its_name_fit_a_page() {
        let theme = Theme::dark().windowed();
        // Down and to the right of the smallest page, so the name flips.
        for to in [(200.0, 20.0), (470.0, 350.0)] {
            let tree = laid_out(drawn(to, &theme, SMALLEST), SMALLEST);
            let name = rect_of(&tree, Key::named("gesture-name"));
            assert!(name.x >= 0.0 && name.x + name.w <= SMALLEST.0, "{name:?}");
            assert!(name.y >= 0.0 && name.y + name.h <= SMALLEST.1, "{name:?}");
            let build = |theme: &Theme, size| drawn(to, theme, size);
            let mut faults = check_fit(&build, SMALLEST);
            // The trail and the name are where the hand is, by design.
            faults.retain(|f| {
                !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. }))
            });
            assert_eq!(faults, vec![], "{to:?}");
        }
    }

    #[test]
    fn the_name_stays_in_the_page_beside_the_pointer() {
        let area = (1000.0, 500.0);
        assert_eq!(place((100.0, 100.0), area), (110.0, 110.0, false));
        assert_eq!(place((900.0, 480.0), area), (670.0, 430.0, true));
        assert_eq!(place((-40.0, -40.0), area), (0.0, 0.0, false));
        assert_eq!(place((1400.0, 900.0), area), (780.0, 460.0, true));
    }
}
