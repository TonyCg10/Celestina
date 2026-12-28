//! The capture menu (CEL-I-032): the actions of the compositor's tools mode
//! (a capture of a region, the window or the screen, a recording with
//! Selenita, a colour, a text, the ruler) as rows of a menu that hangs from
//! the Capture piece. Each row runs the very command its key runs
//! ([`CaptureAction::argv`]); nothing here captures by itself.
//!
//! The body does not act: a choice comes out as [`Outcome::Close`], and the
//! Island hands it on only once the menu is off the screen, so a capture
//! never shows its own menu.
//!
//! Whether Selenita records is not known here: the Island passes it in from
//! the `State` Selenita publishes, which the recording capsule's watcher reads.

mod runner;
mod view;

use std::time::Instant;

use celestina_paint::Theme;
use celestina_ui::{Interaction, Key, Tree, UiEvent};
use celestina_wayland::InputEvent;

pub use runner::{run, Detached, Runner};
pub use view::{divider_key, list_size, menu_key, view};

use crate::{copy, popup_input::menu_events};

/// The menu's width, logical px.
pub const MENU_W: f32 = crate::widths::MENU_SHORT;

/// What a row asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureAction {
    Region,
    Window,
    Screen,
    /// Starts a recording, or stops the one under way.
    Record,
    /// Starts a recording of the focused monitor without asking which.
    RecordFocused,
    /// Starts a recording of an area the person drags.
    RecordRegion,
    /// Starts a recording of a window the person clicks.
    RecordWindow,
    PickColor,
    /// Copies the text of a region.
    Ocr,
    Ruler,
}

impl CaptureAction {
    /// Every action, in the menu's order.
    pub const ALL: [CaptureAction; 10] = [
        CaptureAction::Region,
        CaptureAction::Window,
        CaptureAction::Screen,
        CaptureAction::RecordRegion,
        CaptureAction::RecordWindow,
        CaptureAction::RecordFocused,
        CaptureAction::Record,
        CaptureAction::PickColor,
        CaptureAction::Ocr,
        CaptureAction::Ruler,
    ];

    /// The menu's groups of rows, top to bottom, with a divider between two.
    /// While recording, the record group is the stop row alone.
    #[must_use]
    pub fn groups(recording: bool) -> [&'static [CaptureAction]; 3] {
        [
            &[
                CaptureAction::Region,
                CaptureAction::Window,
                CaptureAction::Screen,
            ],
            if recording {
                &[CaptureAction::Record]
            } else {
                &[
                    CaptureAction::RecordRegion,
                    CaptureAction::RecordWindow,
                    CaptureAction::RecordFocused,
                    CaptureAction::Record,
                ]
            },
            &[
                CaptureAction::PickColor,
                CaptureAction::Ocr,
                CaptureAction::Ruler,
            ],
        ]
    }

    /// The command line, as the compositor's tools mode binds it.
    #[must_use]
    pub fn argv(self) -> &'static [&'static str] {
        match self {
            CaptureAction::Region => &["selenita", "--screenshot", "region"],
            CaptureAction::Window => &["selenita", "--screenshot", "window"],
            CaptureAction::Screen => &["selenita", "--screenshot", "screen"],
            CaptureAction::Record => &["selenita", "--record"],
            CaptureAction::RecordRegion => &["selenita", "--record-region"],
            CaptureAction::RecordWindow => &["selenita", "--record-window"],
            CaptureAction::RecordFocused => &["selenita", "--record-focused"],
            CaptureAction::PickColor => &[
                "sh",
                "-c",
                "niri msg pick-color | grep -o '#[0-9a-fA-F]\\{6\\}' | wl-copy",
            ],
            CaptureAction::Ocr => &[
                "sh",
                "-c",
                "grim -g \"$(slurp)\" - | tesseract - - -l spa | wl-copy",
            ],
            CaptureAction::Ruler => &["melibea-ruler"],
        }
    }

    /// The row's icon; the record row is a stop while `recording`.
    #[must_use]
    pub fn icon(self, recording: bool) -> &'static str {
        match self {
            CaptureAction::Region => "crop",
            CaptureAction::Window => "app-window",
            CaptureAction::Screen => "monitor",
            CaptureAction::Record if recording => STOP_ICON,
            CaptureAction::Record => "film",
            CaptureAction::RecordFocused => "video",
            CaptureAction::RecordRegion => "crop",
            CaptureAction::RecordWindow => "app-window",
            CaptureAction::PickColor => "pipette",
            CaptureAction::Ocr => "type",
            CaptureAction::Ruler => "ruler",
        }
    }

    /// The row's label; the record row says stop while `recording`.
    #[must_use]
    pub fn label(self, recording: bool) -> &'static str {
        match self {
            CaptureAction::Region => copy::CAPTURE_REGION,
            CaptureAction::Window => copy::CAPTURE_WINDOW,
            CaptureAction::Screen => copy::CAPTURE_SCREEN,
            CaptureAction::Record if recording => copy::CAPTURE_STOP,
            CaptureAction::Record => copy::CAPTURE_RECORD,
            CaptureAction::RecordFocused => copy::CAPTURE_RECORD_SCREEN,
            CaptureAction::RecordRegion => copy::CAPTURE_RECORD_REGION,
            CaptureAction::RecordWindow => copy::CAPTURE_RECORD_WINDOW,
            CaptureAction::PickColor => copy::CAPTURE_COLOR,
            CaptureAction::Ocr => copy::CAPTURE_TEXT,
            CaptureAction::Ruler => copy::CAPTURE_RULER,
        }
    }

    /// The key of the tools mode that does the same, shown at the row's end.
    #[must_use]
    pub fn hint(self, recording: bool) -> &'static str {
        match self {
            CaptureAction::Region => "G",
            CaptureAction::Window => "W",
            CaptureAction::Screen => "S",
            // Any record key stops: the stop row names none.
            CaptureAction::Record if recording => "",
            CaptureAction::Record => "V",
            CaptureAction::RecordFocused => "R",
            CaptureAction::RecordRegion => "A",
            CaptureAction::RecordWindow => "N",
            CaptureAction::PickColor => "C",
            CaptureAction::Ocr => "O",
            CaptureAction::Ruler => "M",
        }
    }

    /// The row's node key.
    #[must_use]
    pub fn key(self) -> Key {
        Key::named(match self {
            CaptureAction::Region => "capture-region",
            CaptureAction::Window => "capture-window",
            CaptureAction::Screen => "capture-screen",
            CaptureAction::Record => "capture-record",
            CaptureAction::RecordRegion => "capture-record-region",
            CaptureAction::RecordWindow => "capture-record-window",
            CaptureAction::RecordFocused => "capture-record-focused",
            CaptureAction::PickColor => "capture-colour",
            CaptureAction::Ocr => "capture-text",
            CaptureAction::Ruler => "capture-ruler",
        })
    }

    fn of_key(key: Key) -> Option<CaptureAction> {
        CaptureAction::ALL.into_iter().find(|a| a.key() == key)
    }
}

/// The icon of a recording under way: the stop row's.
pub const STOP_ICON: &str = "circle-stop";

/// What the menu does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stays open; `changed` when its look did (a frame is due).
    Keep { changed: bool },
    /// Closes, with the chosen action if one was chosen.
    Close(Option<CaptureAction>),
}

/// The menu without its painter.
pub struct CaptureCore {
    theme: Theme,
    recording: bool,
    tree: Tree,
    input: Interaction,
}

impl std::fmt::Debug for CaptureCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CaptureCore")
            .field("recording", &self.recording)
            .finish_non_exhaustive()
    }
}

impl CaptureCore {
    /// The menu in `theme`; `recording` when a recording is under way.
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool, recording: bool, now: Instant) -> CaptureCore {
        let mut tree = Tree::new(reduced, theme);
        tree.apply(view(theme, recording), now);
        CaptureCore {
            theme: theme.clone(),
            recording,
            tree,
            input: Interaction::new(),
        }
    }

    /// The size the menu has now, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        list_size(&self.theme, self.recording)
    }

    /// Rebuilds the view when the theme changed; whether it did.
    pub fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        self.tree.apply(view(theme, self.recording), now);
        true
    }

    /// Handles one event.
    pub fn input(&mut self, ev: &InputEvent, now: Instant) -> Outcome {
        let before = self.tree.highlight();
        let events = menu_events(&mut self.input, &mut self.tree, ev, now);
        let changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)));
        for event in &events {
            match event {
                UiEvent::Escape => return Outcome::Close(None),
                UiEvent::Click(key) | UiEvent::Activate(key) => {
                    if let Some(action) = CaptureAction::of_key(*key) {
                        return Outcome::Close(Some(action));
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        Outcome::Keep {
            changed: changed || self.tree.highlight() != before,
        }
    }

    /// Lays the body out in its own size with `lay`.
    pub fn layout_in(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size();
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "capture body: layout fault");
        }
    }

    /// Paints the body at its own coordinates.
    pub fn paint(&mut self, painter: &mut celestina_paint::Painter, now: Instant) {
        self.tree.paint(painter, now);
    }

    /// The menu's tree (the sheet reads its subtitle's place from it).
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Whether the body's own animations (hover, focus) still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now)
    }

    /// The rect of the body's node `key` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn node_rect(&self, key: Key) -> Option<celestina_paint::Rect> {
        self.tree.node_by_key(key).map(|id| self.tree.rect(id))
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::{Rect, TextStyle};
    use celestina_ui::BTN_LEFT;
    use celestina_wayland::Modifiers;

    use super::*;

    const DOWN: u32 = 0xff54;
    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;

    /// 7 px per char, 16 px a line.
    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn core(recording: bool) -> CaptureCore {
        let mut core = CaptureCore::new(&Theme::dark(), false, recording, Instant::now());
        core.tree.layout_measured(core.size(), fake_measure);
        core
    }

    fn rect_of(core: &CaptureCore, key: Key) -> Rect {
        core.node_rect(key)
            .unwrap_or_else(|| panic!("no node for {key:?}"))
    }

    fn press(core: &mut CaptureCore, keysym: u32) -> Outcome {
        let ev = InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        };
        let out = core.input(&ev, Instant::now());
        let size = core.size();
        core.tree.layout_measured(size, fake_measure);
        out
    }

    fn click(core: &mut CaptureCore, key: Key) -> Outcome {
        let r = rect_of(core, key);
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let now = Instant::now();
        core.input(
            &InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial: 2,
            },
            now,
        );
        core.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                serial: 3,
            },
            now,
        )
    }

    #[test]
    fn the_list_is_240_by_470_with_the_rows_in_the_preview_order() {
        let theme = Theme::dark();
        let core = core(false);
        assert_eq!(core.size(), (240.0, 470.0));
        let card = rect_of(&core, menu_key());
        assert_eq!((card.w, card.h), (240.0, 470.0));
        let subtitle = rect_of(&core, crate::sheet::subtitle::row_key());
        let mut y = subtitle.y + subtitle.h;
        for (n, group) in CaptureAction::groups(false).into_iter().enumerate() {
            if n > 0 {
                let divider = rect_of(&core, divider_key(n));
                assert_eq!((divider.y, divider.h), (y, 1.0 + 2.0 * theme.spacing.xs));
                y += divider.h;
            }
            for action in group {
                let row = rect_of(&core, action.key());
                assert_eq!((row.y, row.h), (y, theme.row_height), "{action:?}");
                y += row.h;
            }
        }
        assert_eq!(y + theme.spacing.sm, 470.0, "the card ends under the ruler");
        let all: Vec<CaptureAction> = CaptureAction::groups(false)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        assert_eq!(all, CaptureAction::ALL);
    }

    #[test]
    fn every_label_and_its_key_letter_fit_the_row() {
        let theme = Theme::dark();
        for recording in [false, true] {
            let core = core(recording);
            for action in CaptureAction::groups(recording).into_iter().flatten() {
                let row = rect_of(&core, action.key());
                let label = rect_of(&core, view::label_key(*action));
                if action.hint(recording).is_empty() {
                    assert!(core.node_rect(view::hint_key(*action)).is_none());
                    continue;
                }
                let hint = rect_of(&core, view::hint_key(*action));
                let text_w = 7.0 * action.label(recording).chars().count() as f32;
                assert!(label.w >= text_w, "{action:?}: {} < {text_w}", label.w);
                assert!(label.x + label.w <= hint.x, "{action:?}");
                assert_eq!(hint.x + hint.w, row.x + row.w - theme.spacing.md);
            }
        }
    }

    #[test]
    fn while_recording_the_record_group_is_the_stop_row_alone() {
        let core = core(true);
        assert_eq!(core.size(), (240.0, 350.0));
        assert!(core.node_rect(CaptureAction::RecordFocused.key()).is_none());
        assert_eq!(CaptureAction::Record.label(true), copy::CAPTURE_STOP);
        assert_eq!(CaptureAction::Record.icon(true), "circle-stop");
        assert_eq!(CaptureAction::Record.label(false), copy::CAPTURE_RECORD);
        assert_eq!(CaptureAction::Record.icon(false), "film");
        assert_eq!(
            CaptureAction::Record.argv(),
            ["selenita", "--record"],
            "the same command starts and stops"
        );
    }

    #[test]
    fn the_record_group_offers_each_target_with_its_key() {
        use CaptureAction::{Record, RecordFocused, RecordRegion, RecordWindow};
        let group = CaptureAction::groups(false)[1];
        assert_eq!(group, [RecordRegion, RecordWindow, RecordFocused, Record]);
        let hints: Vec<_> = group.iter().map(|action| action.hint(false)).collect();
        assert_eq!(hints, ["A", "N", "R", "V"]);
        assert_eq!(Record.hint(true), "");
    }

    #[test]
    fn a_click_or_enter_on_a_row_closes_with_its_action() {
        for action in CaptureAction::ALL {
            let mut c = core(false);
            assert_eq!(click(&mut c, action.key()), Outcome::Close(Some(action)));
        }
        let mut c = core(false);
        assert!(matches!(press(&mut c, DOWN), Outcome::Keep { .. }));
        press(&mut c, DOWN);
        assert_eq!(
            press(&mut c, RETURN),
            Outcome::Close(Some(CaptureAction::Window))
        );
    }

    #[test]
    fn escape_closes_with_no_action() {
        let mut c = core(false);
        assert_eq!(press(&mut c, ESCAPE), Outcome::Close(None));
    }
}
