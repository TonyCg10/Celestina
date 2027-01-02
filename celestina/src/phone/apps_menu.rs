//! The phone's `"Una app"` menu (PHONE-BAR-1): the sheet that hangs from the
//! phone capsule's app button, with Magnetita's two ways to mirror one app.
//! The choose-on-the-PC row is off while the phone's adb does not answer, and a
//! line under the rows says why. The body does not act: a choice comes out
//! as [`Outcome::Close`] and the Island hands it to the app.

use std::time::Instant;

use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Interaction, Key, Plate, Tree, UiEvent, View};
use celestina_wayland::InputEvent;

use super::PhoneAction;
use crate::{
    copy,
    island::view::{centred, text_style},
    pieces::Face,
    popup_input::menu_events,
    sheet::subtitle::{subtitle, SUBTITLE_H},
};

/// The menu's width, logical px.
pub const MENU_W: f32 = crate::widths::MENU_LIST;
/// A row's height: a label over its detail.
const ROW_H: f32 = 48.0;
/// The note's height under the rows, when adb does not answer.
const NOTE_H: f32 = 40.0;

/// The choose-on-the-PC row.
#[must_use]
pub fn pc_key() -> Key {
    Key::named("phone-apps-pc")
}

/// The choose-on-the-phone row.
#[must_use]
pub fn phone_key() -> Key {
    Key::named("phone-apps-phone")
}

/// The line that says why the PC row is off.
#[must_use]
pub fn note_key() -> Key {
    Key::named("phone-apps-note")
}

/// What the sheet's subtitle shows: the app button's glyph and name.
#[must_use]
pub fn face() -> Face {
    Face {
        icon: "app-window",
        text: Some(copy::PHONE_MIRROR_APP.to_owned()),
    }
}

/// The menu's size: the subtitle, two rows, the note without adb and the
/// body's padding (`xs` on top, `sm` below and at the sides).
#[must_use]
pub fn size(theme: &Theme, adb_ready: bool) -> (f32, f32) {
    let note = if adb_ready { 0.0 } else { NOTE_H };
    (
        MENU_W,
        theme.spacing.xs + SUBTITLE_H + 2.0 * ROW_H + note + theme.spacing.sm,
    )
}

fn row(theme: &Theme, key: Key, label: &str, detail: &str, enabled: bool) -> View {
    let (ink, faint) = if enabled {
        (Role::TextHi, Role::TextLo)
    } else {
        (Role::TextFaint, Role::TextFaint)
    };
    let mut row = view::col(key)
        .height(ROW_H)
        .padding_xy(theme.spacing.md, 0.0)
        .radius(theme.radius_button)
        .child(view::text(
            Key::indexed("phone-apps-label", key_index(key)),
            label,
            text_style(theme.type_scale.body, Weight::Regular, false, ink),
        ))
        .child(view::text(
            Key::indexed("phone-apps-detail", key_index(key)),
            detail,
            text_style(theme.type_scale.caption, Weight::Regular, false, faint),
        ));
    row.style.justify_content = taffy::JustifyContent::CENTER;
    if enabled {
        row = row.interactive().plate(Plate::Row).focusable();
    }
    row
}

fn key_index(key: Key) -> u64 {
    u64::from(key == phone_key())
}

/// The menu.
#[must_use]
pub fn view(theme: &Theme, adb_ready: bool) -> View {
    let (w, h) = size(theme, adb_ready);
    let mut card = view::col(Key::named("phone-apps-menu"))
        .size(w, h)
        .padding_sides(theme.spacing.xs, theme.spacing.sm, theme.spacing.sm)
        .child(subtitle(theme, &face(), copy::PHONE_MIRROR_APP, None))
        .child(row(
            theme,
            pc_key(),
            copy::PHONE_PICK_ON_PC,
            copy::PHONE_PICK_ON_PC_DETAIL,
            adb_ready,
        ))
        .child(row(
            theme,
            phone_key(),
            copy::PHONE_PICK_ON_PHONE,
            copy::PHONE_PICK_ON_PHONE_DETAIL,
            true,
        ));
    if !adb_ready {
        card = card.child(
            centred(view::row(note_key()))
                .height(NOTE_H)
                .padding_xy(theme.spacing.md, 0.0)
                .child(
                    view::text(
                        Key::named("phone-apps-note-text"),
                        copy::PHONE_NO_ADB,
                        text_style(
                            theme.type_scale.caption,
                            Weight::Regular,
                            false,
                            Role::TextLo,
                        ),
                    )
                    .grow(),
                ),
        );
    }
    card
}

/// What the menu does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stays open; `changed` when its look did.
    Keep { changed: bool },
    /// Closes, with the chosen action if one was chosen.
    Close(Option<PhoneAction>),
}

/// The menu without its painter.
pub struct AppsCore {
    theme: Theme,
    adb_ready: bool,
    tree: Tree,
    input: Interaction,
}

impl std::fmt::Debug for AppsCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppsCore")
            .field("adb_ready", &self.adb_ready)
            .finish_non_exhaustive()
    }
}

impl AppsCore {
    /// The menu in `theme`, its PC row on when `adb_ready`.
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool, adb_ready: bool, now: Instant) -> AppsCore {
        let mut tree = Tree::new(reduced, theme);
        tree.apply(view(theme, adb_ready), now);
        AppsCore {
            theme: theme.clone(),
            adb_ready,
            tree,
            input: Interaction::new(),
        }
    }

    /// The size the menu has now, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        size(&self.theme, self.adb_ready)
    }

    /// Rebuilds the view when the theme changed; whether it did.
    pub fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        self.tree.apply(view(theme, self.adb_ready), now);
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
                    if *key == pc_key() && self.adb_ready {
                        return Outcome::Close(Some(PhoneAction::PickOnPc));
                    }
                    if *key == phone_key() {
                        return Outcome::Close(Some(PhoneAction::MirrorFromPhone));
                    }
                }
                _ => {}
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
            tracing::warn!(%fault, "phone apps body: layout fault");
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

    /// The tree, for the sheet to paint its tiles one by one.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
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
    use celestina_paint::TextStyle;
    use celestina_ui::BTN_LEFT;

    use super::*;

    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn core(adb_ready: bool) -> (AppsCore, Instant) {
        let now = Instant::now();
        let mut core = AppsCore::new(&Theme::dark(), true, adb_ready, now);
        core.tree.layout_measured(core.size(), fake_measure);
        (core, now)
    }

    fn click(core: &mut AppsCore, key: Key, now: Instant) -> Outcome {
        let r = core.node_rect(key).expect("the row");
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (button, serial) = (BTN_LEFT, 1);
        core.input(
            &InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            },
            now,
        );
        core.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            },
            now,
        )
    }

    #[test]
    fn each_row_closes_the_menu_with_its_action() {
        let (mut c, now) = core(true);
        assert_eq!(
            click(&mut c, pc_key(), now),
            Outcome::Close(Some(PhoneAction::PickOnPc))
        );
        let (mut c, now) = core(true);
        assert_eq!(
            click(&mut c, phone_key(), now),
            Outcome::Close(Some(PhoneAction::MirrorFromPhone))
        );
        assert!(c.node_rect(note_key()).is_none(), "no note with adb");
    }

    #[test]
    fn without_adb_the_pc_row_is_off_and_the_note_says_why() {
        let (mut c, now) = core(false);
        assert!(c.node_rect(note_key()).is_some());
        assert!(matches!(click(&mut c, pc_key(), now), Outcome::Keep { .. }));
        assert_eq!(
            click(&mut c, phone_key(), now),
            Outcome::Close(Some(PhoneAction::MirrorFromPhone))
        );
        let theme = Theme::dark();
        assert_eq!(size(&theme, false).1 - size(&theme, true).1, NOTE_H);
    }
}
