//! What every popup of rows shares: the one painter of the process (popups
//! paint outside the surface runtime) and the events of a key or pointer
//! input inside a popup menu (arrows move the focus, Escape, pointer).

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::Painter;
use celestina_ui::{Interaction, Tree, UiEvent};
use celestina_wayland::InputEvent;

/// The one painter of the process, shared by the app (the Islands) and the
/// open popups: a popup's frame gets no painter from the runtime. Frames run
/// one at a time on the loop, so a borrow never meets another.
pub type SharedPainter = Rc<RefCell<Painter>>;

const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;

/// The UI events of `ev` in a popup menu of rows: Up and Down are Shift+Tab
/// and Tab through the rows, other keys and focus loss go to the keyboard,
/// the popup's own close and focus entry are nothing, and the rest is the
/// pointer's.
pub(crate) fn menu_events(
    input: &mut Interaction,
    tree: &mut Tree,
    ev: &InputEvent,
    now: Instant,
) -> Vec<UiEvent> {
    match ev {
        // A repeat is a press: a held Up or Down keeps moving the focus.
        InputEvent::Key {
            keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
            utf8,
            modifiers,
            serial,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
            utf8,
            modifiers,
            serial,
            ..
        } => {
            let tab = InputEvent::Key {
                keysym: XKB_KEY_TAB,
                code: 0,
                utf8: utf8.clone(),
                modifiers: celestina_wayland::Modifiers {
                    shift: *keysym == XKB_KEY_UP,
                    ..*modifiers
                },
                pressed: !matches!(ev, InputEvent::Key { pressed: false, .. }),
                serial: *serial,
            };
            input.key(tree, &tab)
        }
        InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } | InputEvent::FocusLost => {
            input.key(tree, ev)
        }
        InputEvent::PopupClosed { .. } | InputEvent::FocusEnter { .. } => Vec::new(),
        _ => input.pointer(tree, ev, now),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_paint::Theme;
    use celestina_ui::{view, Interaction, Key, Tree};
    use celestina_wayland::{InputEvent, Modifiers};

    use super::*;

    fn menu(now: Instant) -> Tree {
        let theme = Theme::dark();
        let mut tree = Tree::new(true, &theme);
        let row = |name| view::row(Key::named(name)).interactive().focusable();
        tree.apply(
            view::col(Key::named("menu"))
                .child(row("first"))
                .child(row("second")),
            now,
        );
        tree
    }

    fn focused(tree: &Tree) -> Option<Key> {
        tree.highlight().focused.map(|id| tree.key_of(id))
    }

    #[test]
    fn arrows_and_their_repeats_move_the_focus() {
        let now = Instant::now();
        let mut tree = menu(now);
        let mut input = Interaction::new();
        let down = InputEvent::Key {
            keysym: XKB_KEY_DOWN,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        };
        menu_events(&mut input, &mut tree, &down, now);
        assert_eq!(focused(&tree), Some(Key::named("first")));
        let repeat = InputEvent::KeyRepeat {
            keysym: XKB_KEY_DOWN,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 1,
        };
        menu_events(&mut input, &mut tree, &repeat, now);
        assert_eq!(focused(&tree), Some(Key::named("second")));
    }
}
