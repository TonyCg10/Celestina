//! The capsule at the video's lower left when a sponsored part was skipped: how long, and "Deshacer". State and view.

use std::time::{Duration, Instant};

use berilo_engine::{bridge::FieldRect, seam::ViewId};
use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};

use crate::{
    kit::{glyph, line},
    timed::{pill, Slot, END, HEIGHT, ICON, PADDING},
};

pub const SHOWN_FOR: Duration = Duration::from_secs(5);
/// The approved preview's measures.
const FROM_LEFT: f32 = 14.0;
const FROM_BOTTOM: f32 = 26.0;
/// Room the words and the button need.
const BAND: f32 = 340.0;

pub fn k_undo() -> Key {
    Key::named("sponsor-capsule-undo")
}

struct Skipped {
    seconds: u32,
    video: FieldRect,
}

#[derive(Default)]
pub struct Capsule {
    slot: Slot<Skipped>,
    /// The page area's size, as last laid out.
    area: (f32, f32),
}

/// The band's left edge, top and width: at the video's lower left, and whole
/// inside a page of `area` px.
fn place(video: FieldRect, area: (f32, f32)) -> (f32, f32, f32) {
    let width = BAND.min(area.0);
    let left = (video.x() * area.0 + FROM_LEFT).clamp(0.0, (area.0 - width).max(0.0));
    let bottom = (video.y() + video.h()) * area.1;
    let top = (bottom - FROM_BOTTOM - HEIGHT).clamp(0.0, (area.1 - HEIGHT).max(0.0));
    (left, top, width)
}

impl Capsule {
    pub fn set_area(&mut self, area: (f32, f32)) {
        self.area = area;
    }

    /// Shows it over `view`'s video; the window starts a timer of
    /// [`SHOWN_FOR`].
    pub fn show(&mut self, view: ViewId, seconds: u32, video: FieldRect, now: Instant) {
        self.slot
            .show(view, Skipped { seconds, video }, now + SHOWN_FOR);
    }

    /// The view it is of.
    pub fn of(&self) -> Option<ViewId> {
        self.slot.of()
    }

    /// True once, when its time is over: the window draws it go.
    pub fn ripen(&mut self, now: Instant) -> bool {
        self.slot.ripen(now)
    }

    pub fn close(&mut self) {
        self.slot.close();
    }

    /// The page it was of is another one now, or gone.
    pub fn forget(&mut self, view: ViewId) {
        self.slot.forget(view);
    }

    /// The capsule over the page of `front`, as an absolute child of the page
    /// area. It fades out and answers no click then.
    pub fn view(&self, front: Option<ViewId>, now: Instant, cx: &ViewCx<'_>) -> Option<View> {
        let fade = Key::named("sponsor-capsule-fade");
        let (skipped, up, at) = self.slot.drawn(front, now, fade, cx)?;
        if self.area.0 <= 0.0 {
            return None;
        }
        let (left, top, width) = place(skipped.video, self.area);
        let undo = button(k_undo(), berilo_copy::UNDO, ButtonKind::Normal, up, cx);
        let room = (width - 160.0).max(0.0); // style: allow the button, icon and padding beside the words
        let icon = glyph(
            Key::named("sponsor-capsule-icon"),
            "media-skip-forward",
            ICON,
            Role::TextHi,
        )
        .margin(0.0, 0.0, 0.0, PADDING);
        let words = line(
            Key::named("sponsor-capsule-words"),
            &berilo_copy::sponsor_skipped(skipped.seconds),
            room,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        );
        let capsule = pill(
            Key::named("sponsor-capsule"),
            Key::named("sponsor-capsule-catcher"),
            at,
            [icon, words, undo.margin(0.0, END, 0.0, 0.0)],
            cx,
        );
        Some(
            view::row(Key::named("sponsor-capsule-band"))
                .absolute(left, top)
                .width(width)
                .height(HEIGHT)
                .child(capsule),
        )
    }
}

#[cfg(test)]
mod tests {
    use celestina_app::{
        controls::testing::fit::{check_fit, FitFault},
        ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    fn whole() -> FieldRect {
        match FieldRect::clamped(0.0, 0.0, 1.0, 1.0) {
            Some(rect) => rect,
            None => unreachable!("a sane rectangle"),
        }
    }

    #[test]
    fn it_fits_a_small_page() {
        let build = |theme: &Theme, size: (f32, f32)| {
            let mut capsule = Capsule::default();
            capsule.set_area(size);
            capsule.show(ViewId(1), 38, whole(), Instant::now());
            let look = SurfaceLook {
                theme,
                size,
                text_scale: 1.0,
                reduced_motion: true,
            };
            let tree = Tree::new(true, theme);
            ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
                view::raw_area(Key::named("page"))
                    .size(size.0, size.1)
                    .clip()
                    .children(capsule.view(Some(ViewId(1)), Instant::now(), cx))
            })
        };
        let mut faults = check_fit(&build, (480.0, 360.0));
        // It sits in a corner, by design.
        faults.retain(|f| {
            !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. }))
        });
        assert_eq!(faults, vec![]);
    }

    #[test]
    fn it_stays_in_the_page_and_goes_after_five_seconds() {
        let low = FieldRect::clamped(0.5, 0.0, 0.5, 0.5).map(|r| place(r, (1000.0, 600.0)));
        assert_eq!(low, Some((514.0, 234.0, 340.0)));
        let mut capsule = Capsule::default();
        let now = Instant::now();
        capsule.show(ViewId(1), 38, whole(), now);
        assert!(!capsule.ripen(now + Duration::from_millis(4900)));
        assert!(capsule.ripen(now + SHOWN_FOR));
        capsule.forget(ViewId(1));
        assert_eq!(capsule.of(), None);
    }
}
