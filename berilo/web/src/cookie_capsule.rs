//! The capsule over the page when a site stored that the person accepts its cookies: words and a button that opens the shield. State and view.

use std::time::{Duration, Instant};

use berilo_engine::seam::ViewId;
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

pub const SHOWN_FOR: Duration = Duration::from_secs(6);
/// The approved preview's distance from the top.
const FROM_TOP: f32 = 16.0;

pub fn k_see() -> Key {
    Key::named("cookie-capsule-see")
}

#[derive(Default)]
pub struct Capsule {
    slot: Slot<()>,
    /// The page area's width, as last laid out.
    page: f32,
}

impl Capsule {
    pub fn set_page(&mut self, page: f32) {
        self.page = page;
    }

    /// Shows it over `view`'s page; the window starts a timer of
    /// [`SHOWN_FOR`].
    pub fn show(&mut self, view: ViewId, now: Instant) {
        self.slot.show(view, (), now + SHOWN_FOR);
    }

    /// True once, when its time is over: the window draws it go.
    pub fn ripen(&mut self, now: Instant) -> bool {
        self.slot.ripen(now)
    }

    pub fn close(&mut self) {
        self.slot.close();
    }

    /// The page it was of is another document now, or gone.
    pub fn forget(&mut self, view: ViewId) {
        self.slot.forget(view);
    }

    /// The capsule at the top of the page area, over the page of `front`. It
    /// fades out and answers no click then.
    pub fn view(&self, front: Option<ViewId>, now: Instant, cx: &ViewCx<'_>) -> Option<View> {
        let fade = Key::named("cookie-capsule-fade");
        let (_, up, at) = self.slot.drawn(front, now, fade, cx)?;
        if self.page <= 0.0 {
            return None;
        }
        let see = button(
            k_see(),
            berilo_copy::COOKIES_SEE,
            ButtonKind::Normal,
            up,
            cx,
        );
        let room = (self.page - 160.0).max(0.0); // style: allow the button, icon and padding beside the words
        let icon = glyph(
            Key::named("cookie-capsule-icon"),
            "circle-alert",
            ICON,
            Role::Warning,
        )
        .margin(0.0, 0.0, 0.0, PADDING);
        let words = line(
            Key::named("cookie-capsule-words"),
            berilo_copy::COOKIES_CAPSULE,
            room,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        );
        let capsule = pill(
            Key::named("cookie-capsule"),
            Key::named("cookie-capsule-catcher"),
            at,
            [icon, words, see.margin(0.0, END, 0.0, 0.0)],
            cx,
        );
        let mut band = view::row(Key::named("cookie-capsule-band"))
            .absolute(0.0, FROM_TOP)
            .width(self.page)
            .height(HEIGHT)
            .child(capsule);
        band.style.justify_content = taffy::JustifyContent::CENTER;
        Some(band)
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

    #[test]
    fn it_fits_a_small_page() {
        let build = |theme: &Theme, size: (f32, f32)| {
            let mut capsule = Capsule::default();
            capsule.set_page(size.0);
            capsule.show(ViewId(1), Instant::now());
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
        // It is centred, by design.
        faults.retain(|f| {
            !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. }))
        });
        assert_eq!(faults, vec![]);
    }

    #[test]
    fn it_goes_once_after_six_seconds_or_with_its_page() {
        let mut capsule = Capsule::default();
        let now = Instant::now();
        capsule.show(ViewId(1), now);
        assert!(!capsule.ripen(now + Duration::from_millis(5900)));
        assert!(capsule.ripen(now + SHOWN_FOR));
        assert!(!capsule.ripen(now + SHOWN_FOR));
        capsule.show(ViewId(1), now);
        capsule.forget(ViewId(2));
        assert!(capsule.slot.of().is_some());
        capsule.forget(ViewId(1));
        assert!(!capsule.ripen(now + SHOWN_FOR));
    }
}
