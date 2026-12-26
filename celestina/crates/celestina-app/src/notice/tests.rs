use std::time::Duration;

use celestina_paint::{Rect, Role, Theme};
use celestina_tokens::{icon, motion::NOTICE_DURATION_MS, size};
use celestina_ui::{view, Key, UiEvent, View, ViewKind};

use super::{
    action_key, capsule_key, icon_key, notice_root, text_key, Look, Notice, NoticeAction,
    NoticeKind, BLUR,
};
use crate::controls::testing::{Bench, SIZE};
use crate::{App, AppCx, ViewCx};

/// The button that shows an informative notice, top left.
const SHOW_INFO: Rect = Rect {
    x: 20.0,
    y: 20.0,
    w: 100.0,
    h: 32.0,
};

/// The button that shows an error, beside it.
const SHOW_ERROR: Rect = Rect {
    x: 140.0,
    y: 20.0,
    w: 100.0,
    h: 32.0,
};

/// The button that shows a notice with an action, beside them.
const SHOW_ACTION: Rect = Rect {
    x: 260.0,
    y: 20.0,
    w: 100.0,
    h: 32.0,
};

/// A bar along the window's lower edge: the notice lies over it.
const UNDER: Rect = Rect {
    x: 100.0,
    y: 330.0,
    w: 400.0,
    h: 70.0,
};

fn show_info() -> Key {
    Key::named("show-info")
}

fn show_action() -> Key {
    Key::named("show-action")
}

fn undo() -> NoticeAction {
    NoticeAction {
        label: "Undo".to_owned(),
        id: 7,
    }
}

fn show_error() -> Key {
    Key::named("show-error")
}

fn under() -> Key {
    Key::named("under")
}

fn button(key: Key, rect: Rect) -> View {
    view::row(key)
        .size(rect.w, rect.h)
        .absolute(rect.x, rect.y)
        .interactive()
        .focusable()
}

fn info() -> Notice {
    Notice {
        icon: "info",
        text: "Saved".to_owned(),
        kind: NoticeKind::Info,
    }
}

fn error() -> Notice {
    Notice {
        icon: "circle-alert",
        text: "Failed".to_owned(),
        kind: NoticeKind::Error,
    }
}

/// A window with two buttons that show a notice and a bar under where the
/// notice sits; what the app was told.
#[derive(Default)]
struct Toaster {
    events: Vec<UiEvent>,
}

impl App for Toaster {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(button(show_info(), SHOW_INFO))
            .child(button(show_error(), SHOW_ERROR))
            .child(button(under(), UNDER))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match ev {
            UiEvent::Click(key) if key == show_info() => cx.show_notice(info()),
            UiEvent::Click(key) if key == show_error() => cx.show_notice(error()),
            _ => {}
        }
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

fn stay() -> u64 {
    u64::from(NOTICE_DURATION_MS)
}

fn exit() -> u64 {
    u64::from(Theme::dark().motion.exit)
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

#[test]
fn a_notice_goes_by_itself_after_its_time() {
    let mut bench = Bench::new(Toaster::default());
    assert_eq!(bench.notice(), None);
    bench.click(show_info());
    assert_eq!(bench.notice(), Some(&info()));
    // Past its rise it rests, and a resting notice asks for no frame: the
    // host's one request is the time it has left.
    bench.advance(500);
    assert_eq!(bench.notice_look(), Some(Look::REST));
    assert!(!bench.is_animating());
    assert!(!bench.frame_due());
    assert_eq!(bench.notice_wait(), Some(ms(stay() - 500)));
    bench.advance(stay() - 501);
    assert_eq!(bench.notice(), Some(&info()), "one millisecond to go");
    assert_eq!(bench.notice_wait(), Some(ms(1)));
    // Its time is up: it fades out over the exit step, then it is gone.
    bench.advance(1);
    assert!(bench.is_animating());
    assert_eq!(bench.notice_wait(), None);
    bench.advance(exit() / 2);
    let half = bench.notice_look().expect("still fading").opacity;
    assert!(half > 0.0 && half < 1.0, "{half}");
    bench.advance(exit());
    assert_eq!(bench.notice(), None);
    assert_eq!(bench.notice_look(), None);
    assert_eq!(bench.notice_wait(), None);
    assert!(!bench.is_animating());
    assert!(!bench.frame_due(), "nothing more once it has gone");
}

#[test]
fn a_notice_under_reduced_motion_goes_when_its_time_is_up() {
    let mut bench = Bench::reduced(Toaster::default());
    bench.click(show_info());
    bench.advance(stay() - 1);
    assert_eq!(bench.notice(), Some(&info()));
    assert_eq!(bench.notice_wait(), Some(ms(1)));
    bench.advance(1);
    assert_eq!(bench.notice(), None, "no fade: it is gone at once");
    assert!(!bench.frame_due());
}

#[test]
fn a_new_notice_replaces_the_one_showing() {
    let mut bench = Bench::new(Toaster::default());
    bench.click(show_info());
    bench.advance(3000);
    assert_eq!(bench.notice(), Some(&info()));
    bench.click(show_error());
    assert_eq!(bench.notice(), Some(&error()));
    // The new one starts its own time and its own rise.
    assert_eq!(bench.notice_look().map(|look| look.opacity), Some(0.0));
    let tree = bench.notice_tree().expect("the notice's tree");
    assert!(tree.node_by_key(text_key()).is_some());
    bench.advance(3000);
    assert_eq!(bench.notice(), Some(&error()), "past the first one's time");
    assert_eq!(bench.notice_wait(), Some(ms(stay() - 3000)));
    bench.advance(stay() - 3000 + exit());
    assert_eq!(bench.notice(), None);
}

/// Whether any node of `view` takes the pointer or the focus.
fn takes_input(view: &View) -> bool {
    view.interactive || view.focusable || view.children.iter().any(takes_input)
}

#[test]
fn a_notice_takes_no_focus_and_no_click() {
    let theme = Theme::dark();
    for notice in [info(), error()] {
        assert!(!takes_input(&notice_root(
            &notice, SIZE, &theme, None, None
        )));
    }

    let mut bench = Bench::new(Toaster::default());
    bench.click(show_info());
    bench.advance(500);
    let tree = bench.notice_tree().expect("the notice's tree");
    let node = tree.node_by_key(capsule_key()).expect("the capsule");
    let capsule = tree.rect(node);
    // The notice lies over the bar.
    assert!(capsule.y > UNDER.y && capsule.y + capsule.h <= UNDER.y + UNDER.h);

    // Tab walks the app's own nodes and never reaches the notice.
    let mut seen = Vec::new();
    for _ in 0..6 {
        bench.tab();
        seen.push(bench.focused());
    }
    let own = [Some(show_info()), Some(show_error()), Some(under())];
    assert_eq!(seen, [own, own].concat());
    let tree = bench.notice_tree().expect("the notice's tree");
    assert_eq!(tree.highlight().focused, None);

    // A click on the capsule reaches what lies under it.
    let before = bench.app().events.len();
    let (x, y) = (capsule.x + capsule.w / 2.0, capsule.y + capsule.h / 2.0);
    bench.press_at(x, y);
    bench.release_at(x, y);
    assert!(
        bench.app().events[before..].contains(&UiEvent::Click(under())),
        "the bar under the notice was clicked"
    );
    let tree = bench.notice_tree().expect("the notice's tree");
    assert_eq!(tree.highlight().hovered, None);
    assert_eq!(tree.highlight().pressed, None);
}

#[test]
fn a_notice_appears_without_motion_under_reduced_motion() {
    let mut bench = Bench::reduced(Toaster::default());
    bench.click(show_info());
    assert_eq!(bench.notice_look(), Some(Look::REST));
    assert!(!bench.is_animating());

    // With motion it fades in sharpening where it stands over the app
    // swap's 240 ms and its ramps.
    let mut bench = Bench::new(Toaster::default());
    bench.click(show_info());
    assert_eq!(
        bench.notice_look(),
        Some(Look {
            opacity: 0.0,
            blur: BLUR
        })
    );
    assert!(bench.is_animating());
    bench.advance(48);
    assert_eq!(bench.notice_look().map(|look| look.opacity), Some(0.0));
    bench.advance(72);
    let look = bench.notice_look().expect("showing");
    assert!((look.opacity - 0.6).abs() < 1e-3, "{look:?}");
    assert!((look.blur - 4.0).abs() < 1e-3, "{look:?}");
    bench.advance(120);
    assert_eq!(bench.notice_look(), Some(Look::REST));
    assert!(!bench.is_animating());
}

#[test]
fn the_notice_floats_centred_over_the_lower_edge() {
    let mut bench = Bench::new(Toaster::default());
    bench.click(show_info());
    let tree = bench.notice_tree().expect("the notice's tree");
    let capsule = tree.rect(tree.node_by_key(capsule_key()).expect("the capsule"));
    assert_eq!(capsule.h, size::CONTROL_HEIGHT);
    assert_eq!(capsule.y + capsule.h, SIZE.1 - size::WINDOW_MARGIN);
    assert!(
        (capsule.x + capsule.w / 2.0 - SIZE.0 / 2.0).abs() <= 1.0,
        "{capsule:?}"
    );
    let glyph = tree.rect(tree.node_by_key(icon_key()).expect("the icon"));
    assert_eq!(glyph.w, icon::SM);
}

#[test]
fn the_capsule_is_the_liquid() {
    let root = notice_root(&info(), SIZE, &Theme::dark(), None, None);
    assert!(matches!(
        root.children[0].kind,
        ViewKind::Box {
            fill: None,
            stroke: None,
            haze: true,
            ..
        }
    ));
}

#[test]
fn an_error_is_told_by_its_icon_and_not_by_colour_alone() {
    let theme = Theme::dark();
    let tint = |notice: &Notice| {
        let root = notice_root(notice, SIZE, &theme, None, None);
        match &root.children[0].children[0].kind {
            ViewKind::Icon { key, tint, .. } => (format!("{key:?}"), *tint),
            other => panic!("not an icon: {other:?}"),
        }
    };
    let (info_glyph, info_tint) = tint(&info());
    let (error_glyph, error_tint) = tint(&error());
    assert_ne!(info_glyph, error_glyph, "each kind has a glyph of its own");
    assert_eq!(error_tint, Some(Role::Danger));
    assert_ne!(info_tint, error_tint);
}

#[test]
fn a_long_notice_is_cut_to_the_window() {
    let narrow = (240.0, 300.0);
    let long = Notice {
        icon: "info",
        text: "A message much longer than a window this narrow can show".to_owned(),
        kind: NoticeKind::Info,
    };
    let theme = Theme::dark();
    let root = notice_root(&long, narrow, &theme, Some(theme.type_scale.body), None);
    let ViewKind::Text { text, .. } = &root.children[0].children[1].kind else {
        panic!("the capsule's second child is its text");
    };
    assert!(text.ends_with('\u{2026}'), "{text}");
    assert!(text.chars().count() < long.text.chars().count());
}

/// A notice whose text a layout measured is cut by the measured width of
/// its glyphs, not by a guess: a text that fits stays whole, a wider one is
/// cut where the measure says.
#[test]
fn a_notice_is_cut_by_what_its_layout_measured() {
    use super::NoticeLayer;
    use crate::controls::testing::CHAR;
    let theme = Theme::dark();
    let text = "x".repeat(60);
    let shown = |window: (f32, f32)| {
        let notice = Notice {
            icon: "info",
            text: text.clone(),
            kind: NoticeKind::Info,
        };
        let mut layer = NoticeLayer::new(notice, std::time::Instant::now(), true, &theme);
        let now = std::time::Instant::now();
        layer.apply(window, &theme, None, now);
        layer
            .tree
            .layout_measured(window, |s, _, _| (CHAR * s.chars().count() as f32, 16.0));
        assert!(layer.calibrate(), "the first layout calibrates");
        layer.apply(window, &theme, None, now);
        assert!(!layer.calibrate(), "once");
        let root = notice_root(layer.notice(), window, &theme, layer.per_glyph(), None);
        let ViewKind::Text { text, .. } = &root.children[0].children[1].kind else {
            panic!("the capsule's second child is its text");
        };
        text.clone()
    };
    // 60 glyphs of 7 px are 420 px: they fit a 600 px window whole, and the
    // old guess (13 px a glyph) would have cut them.
    assert_eq!(shown((600.0, 300.0)), text);
    let cut = shown((300.0, 300.0));
    assert!(
        cut.ends_with('\u{2026}') && cut.chars().count() < 60,
        "{cut}"
    );
}

#[test]
fn a_notice_with_an_area_sits_at_its_lower_right_corner() {
    let theme = Theme::dark();
    let area = Rect {
        x: 100.0,
        y: 50.0,
        w: 300.0,
        h: 250.0,
    };
    let mut tree = celestina_ui::Tree::new(true, &theme);
    tree.apply(
        notice_root(&info(), SIZE, &theme, None, Some(area)),
        std::time::Instant::now(),
    );
    tree.layout_measured(SIZE, |text, _, _| (text.chars().count() as f32 * 7.0, 17.0));
    let capsule = tree.rect(tree.node_by_key(capsule_key()).expect("the capsule"));
    assert!(
        (capsule.x + capsule.w - (area.x + area.w)).abs() < 0.5,
        "{capsule:?}"
    );
    assert!(
        (capsule.y + capsule.h - (area.y + area.h)).abs() < 0.5,
        "{capsule:?}"
    );
}

/// [`Toaster`] with a third button that shows a notice with an action.
#[derive(Default)]
struct Actor {
    events: Vec<UiEvent>,
    closes: bool,
}

impl App for Actor {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(button(show_info(), SHOW_INFO))
            .child(button(show_error(), SHOW_ERROR))
            .child(button(show_action(), SHOW_ACTION))
            .child(button(under(), UNDER))
    }

    fn notice_closes_on_click(&self) -> bool {
        self.closes
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match ev {
            UiEvent::Click(key) if key == show_info() => cx.show_notice(info()),
            UiEvent::Click(key) if key == show_error() => cx.show_notice(error()),
            UiEvent::Click(key) if key == show_action() => {
                cx.show_notice_with_action(info(), undo());
            }
            _ => {}
        }
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

/// Presses and releases the left button over the middle of the notice's
/// action button.
fn click_action(bench: &mut Bench<Actor>) {
    let tree = bench.notice_tree().expect("the notice's tree");
    let node = tree.node_by_key(action_key()).expect("the action button");
    let rect = tree.rect(node);
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    bench.press_at(x, y);
    bench.release_at(x, y);
}

fn fired(bench: &Bench<Actor>) -> usize {
    bench
        .app()
        .events
        .iter()
        .filter(|event| **event == UiEvent::NoticeAction(7))
        .count()
}

#[test]
fn a_notice_with_an_action_ends_in_a_button() {
    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    let tree = bench.notice_tree().expect("the notice's tree");
    let capsule = tree.rect(tree.node_by_key(capsule_key()).expect("the capsule"));
    let button = tree.rect(tree.node_by_key(action_key()).expect("the button"));
    let text = tree.rect(tree.node_by_key(text_key()).expect("the text"));
    assert!(button.x >= text.x + text.w, "after the message");
    assert!((button.h - 26.0).abs() < 1e-3, "{button:?}");
    assert!(button.x + button.w <= capsule.x + capsule.w);
    // Without an action the capsule is as it was.
    let theme = Theme::dark();
    let plain = notice_root(&info(), SIZE, &theme, None, None);
    assert!(!plain.children.iter().any(|child| child.key == action_key()));
}

#[test]
fn a_click_on_the_action_tells_the_app_once_and_closes_the_notice() {
    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    click_action(&mut bench);
    assert_eq!(fired(&bench), 1);
    assert_eq!(bench.notice(), None, "the notice closes after the action");
    // The click did not reach what lies under the notice.
    assert!(!bench
        .app()
        .events
        .iter()
        .any(|event| matches!(event, UiEvent::Click(key) if *key == under())));
}

#[test]
fn a_click_on_the_capsule_closes_the_notice_only_where_the_app_says_so() {
    for closes in [false, true] {
        let mut bench = Bench::new(Actor {
            closes,
            ..Actor::default()
        });
        bench.click(show_action());
        bench.advance(500);
        let tree = bench.notice_tree().expect("the notice's tree");
        let rect = tree.rect(tree.node_by_key(icon_key()).expect("the icon"));
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        bench.press_at(x, y);
        assert!(bench.notice().is_some(), "the press alone closes nothing");
        bench.release_at(x, y);
        assert_eq!(bench.notice().is_none(), closes);
        assert_eq!(fired(&bench), 0);
    }
}

#[test]
fn tab_reaches_the_action_and_enter_or_space_fire_it() {
    for fire in [0xff0d, 0x20] {
        let mut bench = Bench::new(Actor::default());
        bench.click(show_info());
        bench.advance(500);
        bench.click(show_action());
        bench.advance(500);
        bench.tab();
        let tree = bench.notice_tree().expect("the notice's tree");
        let node = tree.node_by_key(action_key()).expect("the button");
        assert_eq!(tree.highlight().focused, Some(node), "Tab reached it");
        assert!(tree.highlight().ring_shown, "its focus is seen");
        bench.key(fire);
        assert_eq!(fired(&bench), 1);
        assert_eq!(bench.notice(), None);
    }
}

#[test]
fn leaving_the_action_gives_the_focus_back_where_it_was() {
    for leave in [0xff1b, 0xff09] {
        let mut bench = Bench::new(Actor::default());
        // A node of the content has the focus as the notice shows.
        bench.tab();
        let before = bench.focused();
        assert!(before.is_some());
        bench.click(show_action());
        bench.advance(500);
        assert_eq!(bench.focused(), before);
        bench.tab();
        assert_eq!(bench.focused(), None, "the notice has the focus");
        bench.key(leave);
        assert_eq!(fired(&bench), 0);
        let tree = bench.notice_tree().expect("the notice stays");
        assert_ne!(
            tree.highlight().focused,
            tree.node_by_key(action_key()),
            "the button let go"
        );
        assert_eq!(bench.focused(), before);
        // The next Tab goes on through the content, not back to the notice.
        bench.tab();
        assert_ne!(bench.focused(), before);
        assert!(bench.focused().is_some());
    }
}

#[test]
fn the_pointer_over_the_action_holds_the_time_of_the_notice() {
    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    let tree = bench.notice_tree().expect("the notice's tree");
    let rect = tree.rect(tree.node_by_key(action_key()).expect("the button"));
    bench.move_to(rect.x + 2.0, rect.y + 2.0);
    bench.advance(stay() * 2);
    assert!(bench.notice().is_some(), "held by the pointer");
    assert_eq!(bench.notice_wait(), None, "no timer while it is held");
    bench.move_to(2.0, 2.0);
    // The time it had left when the pointer came is what it still has.
    assert_eq!(bench.notice_wait(), Some(ms(stay() - 500)));
    bench.advance(stay() - 500 + exit());
    assert_eq!(bench.notice(), None);
}

#[test]
fn a_new_notice_takes_the_focus_off_the_old_action() {
    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    bench.tab();
    bench.click(show_error());
    assert_eq!(bench.notice(), Some(&error()));
    assert!(bench
        .notice_tree()
        .is_some_and(|tree| tree.node_by_key(action_key()).is_none()));
}

#[test]
fn a_press_elsewhere_or_the_window_losing_the_keyboard_frees_the_button() {
    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    bench.tab();
    bench.click(under());
    let tree = bench.notice_tree().expect("the notice stays");
    assert_ne!(tree.highlight().focused, tree.node_by_key(action_key()));
    // Keys now reach the content, not the notice.
    bench.key(0x20);
    assert_eq!(fired(&bench), 0);

    let mut bench = Bench::new(Actor::default());
    bench.click(show_action());
    bench.advance(500);
    bench.tab();
    bench.input(celestina_wayland::InputEvent::FocusLost);
    let tree = bench.notice_tree().expect("the notice stays");
    assert_ne!(tree.highlight().focused, tree.node_by_key(action_key()));
    assert!(bench.notice_wait().is_some(), "its time runs again");
}
