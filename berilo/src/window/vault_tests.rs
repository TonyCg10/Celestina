//! The vault menu in the window's own order: typing, the redraw of whichever window holds it, and the text a worker's answer puts in its fields.

use std::time::Instant;

use berilo_core::{Profile, ProfileId, SidebarMode, Space, SpaceId, Tab, TabId};
use berilo_engine::ViewId;
use berilo_vault_io::{
    control::Done,
    items::Field,
    menu::{FormField, MenuClick, Page, Screen, Slot},
};
use celestina_app::{App, Key, TickCx, UiEvent};
use celestina_ui::Interaction;
use celestina_wayland::InputEvent as Window;

use super::{bench::*, Message};
use crate::{
    screenshare::capture::Event,
    ui::{
        safety::Panel,
        vault::{field_id, k_vault_key, NOTES, SEARCH},
    },
};

#[test]
fn typing_in_a_plain_field_reaches_the_model_and_stays() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.main.draw(&b.browser);
    b.type_field(SEARCH, "g");
    assert_eq!(b.main.field(SEARCH), "g");
    match &b.shown_in(None).page {
        Page::List(list) => assert_eq!(list.search.as_str(), "g"),
        other => unreachable!("not the list: {other:?}"),
    }

    b.click(MenuClick::New, None);
    b.main.draw(&b.browser);
    let name = field_id(FormField::Field(Field::Name));
    b.type_field(name, "Banco");
    assert_eq!(b.main.field(name), "Banco");
    match b.main.tree.editor_mut(NOTES) {
        Some(editor) => editor.set_text("one\ntwo"),
        None => unreachable!("no notes"),
    }
    b.browser
        .window_event_here(UiEvent::EditorChanged(NOTES), &mut b.main.cx());
    assert_eq!(b.main.notes(), "one\ntwo");
    match &b.shown_in(None).page {
        Page::Form(form) => {
            let value = |field| {
                let found = form
                    .fields
                    .iter()
                    .find(|f| f.field == FormField::Field(field));
                found.map(|f| f.value.as_str())
            };
            assert_eq!(value(Field::Name), Some("Banco"));
            assert_eq!(value(Field::Notes), Some("one\ntwo"));
        }
        other => unreachable!("not the form: {other:?}"),
    }
}

/// The menu's window draws again whichever window was handled last.
#[test]
fn a_lock_and_a_timer_redraw_the_window_that_holds_the_menu() {
    let mut b = Bench::new();
    let (win, woken) = b.second();
    let window = win.asks.window;
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "password"]);
    b.click(
        MenuClick::Reveal(Slot::Field(Field::Password)),
        win.as_mut(),
    );
    woken.set(0);
    b.value(Field::Password, "s3cr3t");
    assert_eq!(b.password_in(window).as_deref(), Some("s3cr3t"));
    assert!(woken.get() > 0, "a worker's answer");

    // The person works in the main window when the value's time is up.
    b.browser.enter(None);
    b.browser.vault.set_sharing(true);
    woken.set(0);
    b.say(Message::Wake);
    assert_eq!(b.password_in(window), None);
    assert!(woken.get() > 0, "a timer");
    assert_eq!(b.browser.live_window(), None, "the handled window stays");

    woken.set(0);
    b.say(Message::Vault(Done::Locked(true)));
    assert_eq!(b.shown_in(window).screen, Screen::Locked);
    assert!(woken.get() > 0, "a lock");
}

/// A share that starts in one window hides what the menu shows in another.
#[test]
fn a_share_hides_a_shown_value_in_every_window() {
    let mut b = Bench::new();
    let (win, woken) = b.second();
    let window = win.asks.window;
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "password"]);
    b.click(
        MenuClick::Reveal(Slot::Field(Field::Password)),
        win.as_mut(),
    );
    b.value(Field::Password, "s3cr3t");
    b.browser.enter(None);
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    woken.set(0);
    b.say(Message::Share(view, Event::Started(true)));
    assert!(b.browser.screen_is_shared());
    assert_eq!(b.password_in(window), None);
    assert!(woken.get() > 0);
}

/// Notes being edited leave the editor for a share and come back after it.
#[test]
fn a_share_empties_the_notes_editor_and_not_the_edit() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.click(MenuClick::New, None);
    b.main.draw(&b.browser);
    let notes = FormField::Field(Field::Notes);
    b.click(MenuClick::Input(notes, "door 4821".into()), None);
    assert_eq!(b.main.notes(), "door 4821");
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    b.say(Message::Share(view, Event::Started(true)));
    assert_eq!(b.main.notes(), "", "wiped before the next frame");
    b.browser
        .window_event_here(UiEvent::EditorChanged(NOTES), &mut b.main.cx());
    b.main.draw(&b.browser);
    assert!(b.main.tree.editor(NOTES).is_none());
    b.say(Message::Share(view, Event::Ended));
    b.main.draw(&b.browser);
    b.say(Message::Wake);
    assert_eq!(b.main.notes(), "door 4821");
}

/// Without an answer from the vault, the window asks for itself when the
/// agent's own lock is due.
#[test]
fn a_wake_is_armed_for_the_agents_own_lock() {
    let mut b = Bench::new();
    b.open_menu(None);
    let due = b.browser.vault.idle_deadline();
    assert!(due.is_some());
    assert_eq!(b.browser.vault_idle, due);
    b.say(Message::Wake);
    assert_eq!(b.browser.vault_idle, due, "one at a time");
    b.click(MenuClick::Lock, None);
    assert_eq!(b.shown_in(None).screen, Screen::Locked);
    assert_eq!(b.browser.vault.idle_deadline(), None);
}

/// A share is also noticed by the frame itself.
#[test]
fn the_first_frame_of_a_share_shows_no_value() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.open_item(&mut None, &["name", "username", "password"]);
    b.click(MenuClick::Reveal(Slot::Field(Field::Password)), None);
    b.value(Field::Password, "s3cr3t");
    assert_eq!(b.password_in(None).as_deref(), Some("s3cr3t"));
    let view = b.browser.active_view().unwrap_or(ViewId(0));
    b.share(view);
    b.browser.guard.share_started(view, true);
    let mut cx = TickCx::new(Instant::now(), true, &mut b.main.tree, None);
    App::tick(&mut b.browser, &mut cx);
    assert!(cx.wants_redraw());
    assert_eq!(b.password_in(None), None);
}

/// A second window's fields are not reachable from a message: its next frame
/// fills them.
#[test]
fn a_loaded_value_reaches_the_fields_of_a_second_window() {
    let mut b = Bench::new();
    let (win, _) = b.second();
    let mut win = Some(win);
    b.open_item(&mut win, &["name", "username", "notes"]);
    b.click(MenuClick::Edit, win.as_mut());
    b.value(Field::Notes, "one\ntwo");
    let Some(mut win) = win else { return };
    win.draw(&b.browser);
    b.browser.enter(None);
    let view = win.frame(&b.browser);
    let mut cx =
        TickCx::new(Instant::now(), true, &mut win.tree, Some(&view)).in_window(win.asks.window);
    App::tick(&mut b.browser, &mut cx);
    assert_eq!(win.field(field_id(FormField::Field(Field::Name))), "Banco");
    assert_eq!(win.notes(), "one\ntwo");
}

/// The key is pressed with the pointer, as a person does, on a page with no
/// login form, on a blank tab and on the settings, in both frames that draw it.
#[test]
fn the_key_opens_the_menu_wherever_the_window_is() {
    for mode in [SidebarMode::Full, SidebarMode::Rail] {
        for case in ["page", "blank", "settings"] {
            let mut bench = if case == "blank" {
                let mut profile = Profile::new(ProfileId("personal".into()), "P");
                let mut blank = Space::new(SpaceId(1), "S");
                blank.tabs.push(Tab::new(TabId(1), ""));
                profile.spaces.push(blank);
                Bench::with(profile)
            } else {
                Bench::new()
            };
            bench.browser.ui.set_mode(mode);
            bench.browser.ui.settings.open = case == "settings";
            bench.main.draw(&bench.browser);
            let tree = &mut bench.main.tree;
            let Some(node) = tree.node_by_key(k_vault_key()) else {
                unreachable!("{mode:?} {case}: no key");
            };
            let rect = tree.rect(node);
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let mut pointer = Interaction::new();
            let events: Vec<UiEvent> = [
                Window::PointerMotion { x, y },
                Window::PointerPress {
                    x,
                    y,
                    button: BTN_LEFT,
                    serial: 1,
                },
                Window::PointerRelease {
                    x,
                    y,
                    button: BTN_LEFT,
                    serial: 2,
                },
            ]
            .iter()
            .flat_map(|input| pointer.pointer(tree, input, Instant::now()))
            .collect();
            for event in events {
                bench.browser.window_event_here(event, &mut bench.main.cx());
            }
            assert_eq!(
                bench.browser.ui.panel(),
                Some(Panel::Vault),
                "{mode:?} {case}"
            );
        }
    }
}

/// The wheel over the card is the menu's and never the interface's; over
/// anything else it goes on.
#[test]
fn the_wheel_over_the_menu_is_the_menus() {
    let mut b = Bench::new();
    b.open_menu(None);
    b.main.draw(&b.browser);
    let over = |b: &mut Bench, key: &str| {
        let ev = UiEvent::Scroll(Key::named(key), 0.0, 40.0);
        b.browser.vault_event(&ev, &mut b.main.cx())
    };
    assert!(over(&mut b, "vm-catcher"));
    assert!(!over(&mut b, "tab-list"));
}
