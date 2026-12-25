use celestina_paint::{Rect, Theme};
use celestina_settings::Appearance;
use celestina_tokens::{control, spacing};
use celestina_ui::{view, FieldId, Key, View};
use celestina_wayland::{CloseReason, InputEvent, Modifiers};

use super::{card_key, sized, DialogSize, Fade};
use crate::controls::testing::{Bench, SIZE, XKB_KEY_RETURN};
use crate::menu::{MenuItem, MenuItemKind};
use crate::{App, AppCx, UiEvent, ViewCx};

const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_DOWN: u32 = 0xff54;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
/// The dialog's text field.
const NAME: FieldId = FieldId(9);

/// The button that opens the dialog, top left.
const OPENER: Rect = Rect {
    x: 20.0,
    y: 20.0,
    w: 100.0,
    h: 32.0,
};

/// A button of the window bottom right, outside the dialog's card.
const BELOW: Rect = Rect {
    x: 500.0,
    y: 340.0,
    w: 80.0,
    h: 32.0,
};

fn opener() -> Key {
    Key::named("opener")
}

fn below() -> Key {
    Key::named("below")
}

fn name() -> Key {
    Key::named("dialog-name")
}

fn cancel() -> Key {
    Key::named("dialog-cancel")
}

fn main_button() -> Key {
    Key::named("dialog-main")
}

fn button(key: Key, rect: Rect) -> View {
    view::row(key)
        .size(rect.w, rect.h)
        .absolute(rect.x, rect.y)
        .interactive()
        .focusable()
}

/// A window with an opener and another button, and a dialog of a text field,
/// Cancel and Main while `open`; what the app was told.
#[derive(Default)]
struct Asker {
    open: bool,
    events: Vec<UiEvent>,
    dismissed: usize,
    picks: Vec<usize>,
}

impl App for Asker {
    type Message = ();

    fn view(&self, _cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root"))
            .size(SIZE.0, SIZE.1)
            .child(button(opener(), OPENER))
            .child(button(below(), BELOW))
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.open.then(|| {
            let style = celestina_paint::TextStyle {
                size: cx.theme.type_scale.body,
                weight: celestina_paint::Weight::Regular,
                tabular: false,
                role: celestina_paint::Role::TextHi,
            };
            view::col(Key::named("dialog"))
                .gap(spacing::MD)
                .child(view::field(name(), NAME, "Name", style).height(control::FIELD_HEIGHT))
                .child(
                    view::row(Key::named("dialog-buttons"))
                        .gap(spacing::SM)
                        .child(
                            view::row(cancel())
                                .size(80.0, 32.0)
                                .interactive()
                                .focusable(),
                        )
                        .child(
                            view::row(main_button())
                                .size(80.0, 32.0)
                                .interactive()
                                .focusable(),
                        ),
                )
        })
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if key == opener() => self.open = true,
            UiEvent::Click(key) if key == below() => cx.open_menu(
                key,
                vec![MenuItem {
                    label: "Rename".to_owned(),
                    kind: MenuItemKind::Action,
                    enabled: true,
                    ..MenuItem::default()
                }],
            ),
            UiEvent::Click(key) | UiEvent::Activate(key)
                if key == cancel() || key == main_button() =>
            {
                self.open = false;
            }
            _ => {}
        }
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn menu_picked(&mut self, _anchor: Key, index: usize, _cx: &mut AppCx<'_>) {
        self.picks.push(index);
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.dismissed += 1;
        self.open = false;
        cx.redraw();
    }
}

/// Opens the dialog from the keyboard: Tab to the opener, Enter.
fn open_by_keyboard(bench: &mut Bench<Asker>) {
    bench.tab();
    assert_eq!(bench.focused(), Some(opener()));
    bench.key(XKB_KEY_RETURN);
    assert!(bench.modal_open(), "the dialog opened");
}

fn centre(rect: Rect) -> (f32, f32) {
    (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
}

#[test]
fn wide_content_stays_in_its_card() {
    let theme = Theme::dark();
    let size = (900.0, 600.0);
    let content = view::col(Key::named("wide")).size(500.0, 40.0);
    let tree = crate::controls::testing::laid_out(super::modal_root(content, size, &theme), size);
    let card = crate::controls::testing::rect_of(&tree, card_key());
    let wide = crate::controls::testing::rect_of(&tree, Key::named("wide"));
    assert!(
        wide.x + wide.w <= card.x + card.w - theme.spacing.lg + 0.5,
        "content {wide:?} passes the card {card:?}"
    );
}

#[test]
fn tab_cycles_inside_the_modal_only() {
    let mut bench = Bench::new(Asker::default());
    open_by_keyboard(&mut bench);
    // The dialog's first focusable node takes the focus as it opens.
    assert_eq!(bench.focused(), Some(name()));
    let mut seen = Vec::new();
    for _ in 0..6 {
        bench.tab();
        seen.push(bench.focused());
    }
    let forward = [Some(cancel()), Some(main_button()), Some(name())];
    assert_eq!(seen, [forward, forward].concat(), "Tab wraps in the dialog");
    bench.key(XKB_KEY_ISO_LEFT_TAB);
    assert_eq!(bench.focused(), Some(main_button()), "Shift+Tab too");
    // The window's own tree holds no focus while the dialog is open.
    let beneath = bench.beneath().expect("the window's tree");
    assert_eq!(beneath.highlight().focused, None);
}

#[test]
fn focus_returns_to_the_opener_when_the_modal_closes() {
    let mut bench = Bench::new(Asker::default());
    open_by_keyboard(&mut bench);
    bench.tab();
    assert_eq!(bench.focused(), Some(cancel()));
    bench.key(XKB_KEY_RETURN);
    assert!(!bench.modal_open());
    assert_eq!(bench.focused(), Some(opener()));
    // Escape, and Main, close it to the same place.
    bench.key(XKB_KEY_RETURN);
    bench.key(XKB_KEY_ESCAPE);
    assert!(!bench.modal_open());
    assert_eq!(bench.focused(), Some(opener()));
    bench.key(XKB_KEY_RETURN);
    bench.tab();
    bench.tab();
    bench.key(XKB_KEY_RETURN);
    assert_eq!(bench.focused(), Some(opener()));
}

#[test]
fn a_click_outside_the_card_reaches_nothing_below() {
    let mut bench = Bench::new(Asker::default());
    bench.click(opener());
    assert!(bench.modal_open());
    let before = bench.app().events.len();
    let card = bench.rect(card_key());
    let (x, y) = centre(BELOW);
    assert!(
        x > card.x + card.w || y > card.y + card.h,
        "outside the card"
    );
    // On the card's own padding, over nothing of the dialog.
    bench.press_at(card.x + 2.0, card.y + 2.0);
    bench.release_at(card.x + 2.0, card.y + 2.0);
    assert!(bench.modal_open());
    let beneath = bench.beneath().expect("the window's tree");
    assert_eq!(beneath.highlight().hovered, None);
    assert_eq!(beneath.highlight().pressed, None);
    // Outside, over a button of the window: the dialog goes, the button is
    // not told.
    bench.press_at(x, y);
    bench.release_at(x, y);
    assert!(!bench.modal_open());
    assert_eq!(bench.app().dismissed, 1);
    assert_eq!(&bench.app().events[before..], &[], "no event at all");
    // Inside the card the dialog takes the pointer.
    bench.click(opener());
    bench.click(cancel());
    assert!(!bench.modal_open());
    assert_eq!(bench.app().events.last(), Some(&UiEvent::Click(cancel())));
}

#[test]
fn escape_asks_the_app_to_dismiss() {
    let mut bench = Bench::new(Asker::default());
    open_by_keyboard(&mut bench);
    let before = bench.app().events.len();
    bench.key(XKB_KEY_ESCAPE);
    assert_eq!(bench.app().dismissed, 1);
    assert!(
        !bench.app().events[before..].contains(&UiEvent::Escape),
        "Escape is the dialog's, not an event"
    );
    assert!(!bench.modal_open());
    // With no dialog, Escape is an event again.
    bench.key(XKB_KEY_ESCAPE);
    assert_eq!(bench.app().dismissed, 1);
    assert_eq!(bench.app().events.last(), Some(&UiEvent::Escape));
}

#[test]
fn the_modal_appears_without_a_fade_under_reduced_motion() {
    let mut bench = Bench::reduced(Asker::default());
    open_by_keyboard(&mut bench);
    assert_eq!(bench.modal_fade(), Some(Fade::IN));
    assert!(!bench.is_animating());

    // With motion it fades in: nothing of it shows on its first frame.
    let mut bench = Bench::new(Asker::default());
    open_by_keyboard(&mut bench);
    let fade = bench.modal_fade().expect("a dialog");
    assert_eq!(fade.layer, 0.0);
    assert!(fade.blur > 0.0, "the card sharpens, it does not grow");
    assert!(bench.is_animating());
    bench.advance(1000);
    assert_eq!(bench.modal_fade(), Some(Fade::IN));
}

#[test]
fn the_modal_fades_out_over_content_that_takes_the_input_at_once() {
    let mut bench = Bench::new(Asker::default());
    bench.click(opener());
    bench.advance(1000);
    bench.click(cancel());
    assert!(!bench.modal_open(), "the content takes the input at once");
    let fade = bench.modal_fade().expect("the dialog fades out");
    assert_eq!(fade, Fade::IN);
    bench.advance(36);
    let fade = bench.modal_fade().expect("still fading");
    assert!(fade.layer < 1.0 && fade.blur > 0.0);
    assert!(bench.is_animating());
    bench.advance(40);
    assert_eq!(bench.modal_fade(), None);

    // Under reduced motion it goes at once.
    let mut bench = Bench::reduced(Asker::default());
    bench.click(opener());
    bench.click(cancel());
    assert_eq!(bench.modal_fade(), None);
}

#[test]
fn a_still_modal_asks_for_no_frame() {
    let mut bench = Bench::new(Asker::default());
    open_by_keyboard(&mut bench);
    assert!(bench.frame_due(), "the entrance moves");
    // Past the entrance and every glide nothing is due.
    bench.advance(1000);
    bench.advance(1000);
    assert!(!bench.frame_due());
    assert!(!bench.frame_due());
    assert!(bench.modal_open());
}

#[test]
fn the_dialog_has_the_token_width_and_never_exceeds_the_window() {
    let theme = Theme::dark();
    assert_eq!(
        DialogSize::Base.width(SIZE.0, &theme),
        control::DIALOG_WIDTH
    );

    let mut bench = Bench::new(Asker::default());
    bench.click(opener());
    let card = bench.rect(card_key());
    assert_eq!(card.w, control::DIALOG_WIDTH);
    assert_eq!(card.x, (SIZE.0 - card.w) / 2.0, "centred across");
    assert!((card.y - (SIZE.1 - card.h) / 2.0).abs() < 0.5, "and down");

    let narrow = (300.0, 400.0);
    let mut bench = Bench::sized(Asker::default(), Appearance::default(), narrow);
    bench.click(opener());
    let card = bench.rect(card_key());
    assert!(card.w <= narrow.0);
    assert_eq!(card.w, narrow.0 - 2.0 * spacing::LG);
    assert_eq!(card.x, spacing::LG);
}

#[test]
fn a_menu_open_as_the_modal_opens_closes_without_a_pick() {
    let mut bench = Bench::new(Asker::default());
    bench.click(below());
    let (id, core) = bench.menu().expect("a menu is open");
    // An item is chosen, but the dialog opens before the popup's end
    // reaches the window.
    let now = std::time::Instant::now();
    for keysym in [XKB_KEY_DOWN, XKB_KEY_RETURN] {
        let key = InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        };
        core.borrow_mut().input(&key, now);
    }
    drop(core);
    bench.app_mut().open = true;
    bench.frame();
    assert!(bench.modal_open());
    // The menu leaves fading; its popup closes itself once it has.
    let (_, core) = bench.menu().expect("the menu leaves");
    assert!(core.borrow().exit_at(now).is_some(), "the menu leaves");
    assert!(bench.fx.closed.is_empty());
    bench.popup_closed(id, CloseReason::Shell);
    assert!(!bench.menu_open());
    assert!(bench.app().picks.is_empty(), "no choice");
    // Its anchor gets the focus once the dialog closes.
    bench.key(XKB_KEY_ESCAPE);
    assert!(!bench.modal_open());
    assert_eq!(bench.focused(), Some(below()));
}

#[test]
fn a_wide_dialog_sizes_the_card() {
    let mut bench = Bench::new(Asker::default());
    bench.click(opener());
    assert_eq!(bench.rect(card_key()).w, control::DIALOG_WIDTH);
    let wide = sized(
        DialogSize::Wide,
        view::col(Key::named("body")).size(10.0, 10.0),
    );
    let theme = Theme::dark();
    let root = super::modal_root(wide, SIZE, &theme);
    assert_eq!(root.children[0].style.size.width.into_raw().value(), 440.0);
    assert_eq!(root.children[0].children[0].key, Key::named("body"));
}

#[test]
fn the_card_is_the_liquid_with_no_fill_of_its_own() {
    let theme = Theme::dark();
    let root = super::modal_root(view::col(Key::named("body")), SIZE, &theme);
    assert!(matches!(
        root.children[0].kind,
        celestina_ui::ViewKind::Box { fill: None, stroke: None, haze: true, radius, .. }
            if radius == theme.radius_lg
    ));
}
