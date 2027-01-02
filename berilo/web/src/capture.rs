//! The full-page capture's capsule with its cancel button at the top of the page, and the cards that say it was cut or that Selenita did not open (design 2 row 12). State and views.

use std::path::PathBuf;

use berilo_engine::{seam::ViewId, world::Captured};
use celestina_app::{
    controls::{button, ButtonKind},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};

use crate::kit::{centred, glyph, line, liquid_card, text_style};
use berilo_copy as copy;

/// The capsule's distance from the top, its height, paddings and widest.
const TOP: f32 = 20.0;
const HEIGHT: f32 = 40.0;
const PADDING: f32 = 16.0;
const END: f32 = 8.0;
const GAP: f32 = 10.0;
const ICON: f32 = 16.0;
const WIDTH: f32 = 340.0;

pub fn k_cancel() -> Key {
    Key::named("capture-cancel")
}

pub fn k_discard() -> Key {
    Key::named("capture-discard")
}

pub fn k_open_part() -> Key {
    Key::named("capture-open-part")
}

pub fn k_open_folder() -> Key {
    Key::named("capture-open-folder")
}

pub fn k_close() -> Key {
    Key::named("capture-close")
}

/// What the capture has to say once it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    /// The picture holds part of the page; nothing is written yet. `capped`:
    /// the page was over the tallest picture.
    Cut { shot: Captured, capped: bool },
    /// The file is in `folder`, but Selenita did not start.
    NoSelenita { folder: PathBuf },
}

/// A press on the capsule or a card that the window acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Click {
    Cancel,
    Discard,
    OpenPart(Captured),
    OpenFolder(PathBuf),
}

/// One window's capture.
#[derive(Default)]
pub struct Capture {
    /// The view being captured.
    pub running: Option<ViewId>,
    pub card: Option<Card>,
    /// The page area's width, as last laid out.
    width: f32,
}

impl Capture {
    pub fn set_area(&mut self, width: f32) {
        self.width = width;
    }

    /// A press on `key`: what the window has to do, and whether it was one of
    /// these.
    pub fn click(&mut self, key: Key) -> (bool, Option<Click>) {
        if self.running.is_some() && key == k_cancel() {
            return (true, Some(Click::Cancel));
        }
        let click = match &self.card {
            Some(Card::Cut { .. }) if key == k_discard() => Click::Discard,
            Some(Card::Cut { shot, .. }) if key == k_open_part() => Click::OpenPart(shot.clone()),
            Some(Card::NoSelenita { folder }) if key == k_open_folder() => {
                Click::OpenFolder(folder.clone())
            }
            Some(Card::NoSelenita { .. }) if key == k_close() => {
                self.card = None;
                return (true, None);
            }
            _ => return (false, None),
        };
        (true, Some(click))
    }

    /// The capsule over the page of `front`, as an absolute child of the page
    /// area. Esc cancels too.
    pub fn view(&self, front: Option<ViewId>, cx: &ViewCx<'_>) -> Option<View> {
        self.running.filter(|view| Some(*view) == front)?;
        if self.width <= 0.0 {
            return None;
        }
        let width = (WIDTH * cx.text_scale).min(self.width);
        let cancel = button(
            k_cancel(),
            copy::CAPTURE_CANCEL,
            ButtonKind::Normal,
            true,
            cx,
        );
        let room = (width - 150.0).max(0.0); // style: allow the button, icon and paddings beside the words
        let catcher = Key::named("capture-capsule-catcher");
        let key = Key::named("capture-capsule");
        let mut capsule = centred(liquid_card(view::row(key), catcher, cx))
            .haze(HEIGHT / 2.0)
            .height(HEIGHT)
            .gap(GAP)
            .child(
                glyph(
                    Key::named("capture-capsule-icon"),
                    "loader-circle",
                    ICON,
                    Role::TextHi,
                )
                .margin(0.0, 0.0, 0.0, PADDING),
            )
            .child(line(
                Key::named("capture-capsule-words"),
                copy::CAPTURING,
                room,
                cx.theme.type_scale.row_secondary,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(cancel.margin(0.0, END, 0.0, 0.0));
        // Or its pointer catcher would cover the whole band.
        capsule.style.position = taffy::Position::Relative;
        let mut band = view::row(Key::named("capture-capsule-band"))
            .absolute(0.0, TOP)
            .width(self.width)
            .height(HEIGHT)
            .child(capsule);
        band.style.justify_content = taffy::JustifyContent::CENTER;
        Some(band)
    }

    /// The card, as the window's dialog: the keyboard stays in it and Esc
    /// closes it.
    pub fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let act = |key, label, kind| button(key, label, kind, true, cx);
        let (title, words, acts) = match self.card.as_ref()? {
            Card::Cut { shot, capped } => (
                if *capped {
                    copy::CAPTURE_LONG
                } else {
                    copy::CAPTURE_GREW
                },
                copy::capture_cut(shot.height, shot.full),
                vec![
                    act(k_discard(), copy::CAPTURE_DISCARD, ButtonKind::Cancel),
                    act(k_open_part(), copy::CAPTURE_OPEN_PART, ButtonKind::Main),
                ],
            ),
            Card::NoSelenita { folder } => (
                copy::CAPTURE_NO_SELENITA,
                copy::capture_kept_in(&folder.display().to_string()),
                vec![
                    act(k_close(), copy::CAPTURE_CLOSE, ButtonKind::Cancel),
                    act(k_open_folder(), copy::CAPTURE_OPEN_FOLDER, ButtonKind::Main),
                ],
            ),
        };
        let room = DialogSize::Wide.width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg;
        let scale = cx.theme.type_scale;
        let mut row = view::row(Key::named("capture-acts")).gap(cx.theme.spacing.sm);
        row.style.flex_wrap = taffy::FlexWrap::Wrap;
        let body = view::col(Key::named("capture-card"))
            .gap(cx.theme.spacing.md)
            .child(line(
                Key::named("capture-title"),
                title,
                room,
                scale.body,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(view::text(
                Key::named("capture-words"),
                &words,
                text_style(scale.caption, Weight::Regular, Role::TextLo),
            ))
            .child(acts.into_iter().fold(row, View::child));
        Some(sized(DialogSize::Wide, body))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{
        controls::testing::fit::{check_fit, FitFault},
        ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::Tree;

    use super::*;

    const VIEW: ViewId = ViewId(1);

    /// The cards are dialogs: `berilo-ui` checks them in their card.
    #[test]
    fn the_capsule_fits_a_small_window() {
        let build = |theme: &Theme, size: (f32, f32)| {
            let mut capture = Capture {
                running: Some(VIEW),
                ..Capture::default()
            };
            capture.set_area(size.0);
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
                    .children(capture.view(Some(VIEW), cx))
            })
        };
        let mut faults = check_fit(&build, (480.0, 360.0));
        // It sits at the top, by design.
        faults.retain(|f| {
            !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. }))
        });
        assert_eq!(faults, vec![]);
    }

    #[test]
    fn a_press_counts_only_for_what_is_shown() {
        let mut capture = Capture::default();
        assert_eq!(capture.click(k_cancel()), (false, None));
        assert_eq!(capture.click(k_open_part()), (false, None));
        capture.running = Some(VIEW);
        assert_eq!(capture.click(k_cancel()), (true, Some(Click::Cancel)));
        capture.card = Some(Card::NoSelenita {
            folder: "/p".into(),
        });
        assert_eq!(capture.click(k_discard()), (false, None));
        assert_eq!(
            capture.click(k_open_folder()),
            (true, Some(Click::OpenFolder("/p".into())))
        );
        assert_eq!(capture.click(k_close()), (true, None));
        assert_eq!(capture.card, None);
    }
}
