use celestina_paint::{Rect, Role};
use celestina_tokens::{control, size, spacing};
use celestina_ui::{view, Key, View, ViewKind};
use celestina_wayland::{
    popup::{positioner_geometry, unconstrained},
    AnchorEdge, CloseReason, Gravity, InputEvent, Modifiers,
};

use celestina_app_kit::menu::{check_key, item_key, label_key};

use super::{MenuItem, MenuItemKind};
use crate::controls::testing::{Bench, SIZE, XKB_KEY_RETURN, XKB_KEY_SPACE};
use crate::{App, AppCx, UiEvent, ViewCx};

const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
const XKB_KEY_ESCAPE: u32 = 0xff1b;
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;

/// Where the anchor sits in the bench window.
const ANCHOR: Rect = Rect {
    x: 300.0,
    y: 100.0,
    w: 120.0,
    h: 32.0,
};

fn anchor() -> Key {
    Key::named("anchor")
}

fn item(label: &str, kind: MenuItemKind, enabled: bool) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        kind,
        enabled,
        ..MenuItem::default()
    }
}

/// A window with one button that opens a menu of `items`, and what the app
/// was told.
struct Picker {
    items: Vec<MenuItem>,
    picks: Vec<(Key, usize)>,
    close_requests: usize,
}

impl App for Picker {
    type Message = ();

    fn view(&self, _cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root")).size(SIZE.0, SIZE.1).child(
            view::row(anchor())
                .size(ANCHOR.w, ANCHOR.h)
                .absolute(ANCHOR.x, ANCHOR.y)
                .interactive()
                .focusable(),
        )
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            if key == anchor() {
                cx.open_menu(anchor(), self.items.clone());
            }
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn close_requested(&mut self, _cx: &mut AppCx<'_>) {
        self.close_requests += 1;
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, _cx: &mut AppCx<'_>) {
        self.picks.push((anchor, index));
    }
}

fn bench(items: Vec<MenuItem>) -> Bench<Picker> {
    Bench::new(Picker {
        items,
        picks: Vec::new(),
        close_requests: 0,
    })
}

/// Three choices, the first current and the last disabled.
fn outputs() -> Vec<MenuItem> {
    vec![
        item("Speakers", MenuItemKind::Choice { current: true }, true),
        item("Headphones", MenuItemKind::Choice { current: false }, true),
        item("HDMI", MenuItemKind::Choice { current: false }, false),
    ]
}

/// Opens the menu from the keyboard: Tab to the anchor, Enter.
fn open_by_keyboard(bench: &mut Bench<Picker>) {
    if bench.focused() != Some(anchor()) {
        bench.tab();
    }
    bench.key(XKB_KEY_RETURN);
    assert!(bench.menu_open(), "the menu opened");
}

/// Opens the menu with a click on the anchor.
fn open_by_pointer(bench: &mut Bench<Picker>) {
    bench.click(anchor());
    assert!(bench.menu_open(), "the menu opened");
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn label_role(view: &View, row: Key) -> Option<Role> {
    match &find(view, label_key(row))?.kind {
        ViewKind::Text { style, .. } => Some(style.role),
        _ => None,
    }
}

#[test]
fn arrow_keys_skip_disabled_items_and_stop_at_the_ends() {
    let mut bench = bench(vec![
        item("Rename", MenuItemKind::Action, true),
        item("Share", MenuItemKind::Action, false),
        item("Pin", MenuItemKind::Action, true),
        item("Archive", MenuItemKind::Action, false),
    ]);
    open_by_keyboard(&mut bench);
    // Opened from the keyboard: the first enabled item starts focused.
    assert_eq!(bench.menu_focused(), Some(item_key(0)));
    bench.menu_key(XKB_KEY_DOWN);
    assert_eq!(
        bench.menu_focused(),
        Some(item_key(2)),
        "skips the disabled"
    );
    bench.menu_key(XKB_KEY_DOWN);
    assert_eq!(bench.menu_focused(), Some(item_key(2)), "stops at the end");
    bench.menu_key(XKB_KEY_UP);
    assert_eq!(bench.menu_focused(), Some(item_key(0)));
    bench.menu_input(InputEvent::KeyRepeat {
        keysym: XKB_KEY_UP,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        serial: 1,
    });
    assert_eq!(bench.menu_focused(), Some(item_key(0)), "no wrap");
    assert!(bench.menu_open());
    assert!(bench.app().picks.is_empty());

    // Opened with the pointer nothing is focused; Down takes the first
    // enabled item and Up from nothing the last.
    let mut bench = self::bench(vec![
        item("Share", MenuItemKind::Action, false),
        item("Rename", MenuItemKind::Action, true),
        item("Pin", MenuItemKind::Action, true),
        item("Archive", MenuItemKind::Action, false),
    ]);
    open_by_pointer(&mut bench);
    assert_eq!(bench.menu_focused(), None);
    bench.menu_key(XKB_KEY_DOWN);
    assert_eq!(bench.menu_focused(), Some(item_key(1)));
    bench.menu_key(XKB_KEY_UP);
    assert_eq!(bench.menu_focused(), Some(item_key(1)), "stops at the top");
}

#[test]
fn enter_picks_and_closes() {
    let mut bench = bench(outputs());
    open_by_keyboard(&mut bench);
    // The current choice starts focused.
    assert_eq!(bench.menu_focused(), Some(item_key(0)));
    bench.menu_key(XKB_KEY_DOWN);
    bench.menu_key(XKB_KEY_RETURN);
    assert!(!bench.menu_open());
    assert_eq!(bench.app().picks, vec![(anchor(), 1)]);
    assert_eq!(bench.focused(), Some(anchor()), "the focus is back");

    // Space chooses too; a repeated Enter chooses nothing.
    open_by_keyboard(&mut bench);
    bench.menu_input(InputEvent::KeyRepeat {
        keysym: XKB_KEY_RETURN,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        serial: 1,
    });
    assert!(bench.menu_open());
    bench.menu_key(XKB_KEY_SPACE);
    assert!(!bench.menu_open());
    assert_eq!(bench.app().picks, vec![(anchor(), 1), (anchor(), 0)]);

    // A click on an enabled row chooses it; one on a disabled row does not.
    open_by_pointer(&mut bench);
    let row = |n: usize| {
        let (_, core) = bench.menu().expect("a menu is open");
        let core = core.borrow();
        let tree = core.tree();
        let node = tree.node_by_key(item_key(n)).expect("the row is shown");
        tree.rect(node)
    };
    let (disabled, enabled) = (row(2), row(1));
    for rect in [disabled, enabled] {
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        bench.menu_input(InputEvent::PointerMotion { x, y });
        bench.menu_input(InputEvent::PointerPress {
            x,
            y,
            button: celestina_ui::BTN_LEFT,
            serial: 3,
        });
        bench.menu_input(InputEvent::PointerRelease {
            x,
            y,
            button: celestina_ui::BTN_LEFT,
            serial: 4,
        });
    }
    assert!(!bench.menu_open());
    assert_eq!(
        bench.app().picks,
        vec![(anchor(), 1), (anchor(), 0), (anchor(), 1)]
    );
}

#[test]
fn escape_closes_without_a_pick() {
    let mut bench = bench(outputs());
    open_by_pointer(&mut bench);
    bench.menu_key(XKB_KEY_DOWN);
    bench.menu_key(XKB_KEY_ESCAPE);
    assert!(!bench.menu_open());
    assert!(bench.app().picks.is_empty());
    assert_eq!(bench.focused(), Some(anchor()));
    // Other keys are the menu's and do nothing.
    open_by_pointer(&mut bench);
    bench.menu_key(u32::from('a'));
    assert!(bench.menu_open());
}

#[test]
fn the_current_choice_is_marked() {
    let mut bench = bench(vec![
        item("Speakers", MenuItemKind::Choice { current: true }, true),
        item("Headphones", MenuItemKind::Choice { current: false }, true),
        item("Forget", MenuItemKind::Destructive, true),
        item("HDMI", MenuItemKind::Choice { current: false }, false),
    ]);
    open_by_pointer(&mut bench);
    let (_, core) = bench.menu().expect("a menu is open");
    let core = core.borrow();
    let view = core.view_at(std::time::Instant::now());
    // A check marks the current choice, not its colour alone.
    let check = find(&view, check_key(item_key(0))).expect("the current choice has a check");
    assert!(matches!(check.kind, ViewKind::Icon { .. }));
    for n in 1..4 {
        assert!(find(&view, check_key(item_key(n))).is_none(), "row {n}");
    }
    assert!(core.tree().node_by_key(check_key(item_key(0))).is_some());
    assert_eq!(label_role(&view, item_key(0)), Some(Role::AccentLink));
    assert_eq!(label_role(&view, item_key(1)), Some(Role::TextHi));
    assert_eq!(
        label_role(&view, item_key(2)),
        Some(Role::Danger),
        "without a glyph to carry it, the label stays red"
    );
    assert_eq!(label_role(&view, item_key(3)), Some(Role::TextFaint));
    let disabled = find(&view, item_key(3)).expect("the disabled row");
    assert!(!disabled.interactive && !disabled.focusable);
    assert!(disabled.opacity < 1.0);
}

#[test]
fn the_menu_hangs_under_its_anchor_right_aligned() {
    let mut bench = bench(outputs());
    open_by_pointer(&mut bench);
    let anchor_rect = bench.rect(anchor());
    assert_eq!(anchor_rect, ANCHOR);
    let (placement, popup_size) = bench.fx.popups[0];
    assert_eq!(placement.anchor, ANCHOR);
    assert_eq!(placement.anchor_edge, AnchorEdge::BottomRight);
    assert_eq!(placement.gravity, Gravity::BottomLeft);
    assert_eq!(placement.offset, (0, spacing::XS as i32));
    // The popup is the menu, with no room for a shadow.
    let height = 3.0 * size::CONTROL_HEIGHT + 2.0 * control::MENU_PADDING;
    assert_eq!(popup_size, (control::MENU_WIDTH, height));
    let at = unconstrained(
        &placement,
        positioner_geometry(placement.anchor, popup_size),
    );
    assert_eq!(at.x + at.w, (ANCHOR.x + ANCHOR.w) as i32, "right edges");
    assert_eq!(at.y, (ANCHOR.y + ANCHOR.h + spacing::XS) as i32, "below");

    let (_, core) = bench.menu().expect("a menu is open");
    let core = core.borrow();
    let tree = core.tree();
    let card = tree.rect(
        tree.node_by_key(celestina_app_kit::menu::menu_key())
            .expect("the card"),
    );
    assert_eq!(card, Rect::whole(popup_size));
    for n in 0..3 {
        let row = tree.rect(tree.node_by_key(item_key(n)).expect("a row"));
        assert_eq!(
            row,
            Rect {
                x: control::MENU_PADDING,
                y: control::MENU_PADDING + n as f32 * size::CONTROL_HEIGHT,
                w: control::MENU_WIDTH - 2.0 * control::MENU_PADDING,
                h: size::CONTROL_HEIGHT,
            },
            "row {n}"
        );
    }
}

#[test]
fn a_menu_closed_by_the_compositor_returns_focus_to_its_anchor() {
    let mut bench = bench(outputs());
    open_by_keyboard(&mut bench);
    let (id, _) = bench.menu().expect("a menu is open");
    // The popup's grab takes the keyboard from the window.
    bench.input(InputEvent::FocusLost);
    assert_eq!(bench.focused(), None);
    bench.menu_key(XKB_KEY_DOWN);
    bench.popup_closed(id, CloseReason::Dismissed);
    assert!(!bench.menu_open());
    assert_eq!(bench.focused(), Some(anchor()));
    assert!(bench.app().picks.is_empty());
}

#[test]
fn a_window_close_with_a_menu_open_delivers_no_pick() {
    let mut bench = bench(outputs());
    open_by_keyboard(&mut bench);
    let (id, core) = bench.menu().expect("a menu is open");
    // An item was chosen, but the close request comes before the popup's
    // end reaches the window.
    assert_eq!(
        core.borrow_mut().input(
            &InputEvent::Key {
                keysym: XKB_KEY_RETURN,
                code: 0,
                utf8: None,
                modifiers: Modifiers::default(),
                pressed: true,
                serial: 1,
            },
            std::time::Instant::now()
        ),
        super::MenuOutcome::Close
    );
    bench.input(InputEvent::CloseRequested);
    assert_eq!(bench.app().close_requests, 1);
    assert_eq!(bench.fx.closed, vec![id]);
    bench.popup_closed(id, CloseReason::Shell);
    assert!(bench.app().picks.is_empty());

    // The window closes it while nothing is chosen.
    open_by_keyboard(&mut bench);
    let (id, _) = bench.menu().expect("a menu is open");
    bench.input(InputEvent::CloseRequested);
    bench.popup_closed(id, CloseReason::Parent);
    assert_eq!(bench.app().close_requests, 2, "once per request");
    assert!(bench.app().picks.is_empty());
    assert!(!bench.menu_open());
}

#[test]
fn a_press_in_the_window_closes_the_menu_with_no_pick_and_reaches_nothing() {
    let mut bench = bench(outputs());
    open_by_pointer(&mut bench);
    let (id, _) = bench.menu().expect("a menu is open");
    // The grab of the popup does not close it for a press in the same
    // client's window, so the host does; the press does not click the anchor
    // again.
    bench.click(anchor());
    bench.popup_closed(id, CloseReason::Dismissed);
    assert!(!bench.menu_open(), "the menu closed and stayed closed");
    assert!(bench.app().picks.is_empty());
    assert_eq!(bench.focused(), Some(anchor()));
}

#[test]
fn arrow_keys_enter_and_leave_a_submenu() {
    let leaf = |label: &str, enabled| MenuItem {
        label: label.to_owned(),
        enabled,
        ..MenuItem::default()
    };
    let parent = MenuItem {
        label: "Color".to_owned(),
        submenu: vec![leaf("Rojo", true), leaf("Gris", false), leaf("Azul", true)],
        ..MenuItem::default()
    };
    let mut bench = bench(vec![parent, leaf("Plain", true)]);
    open_by_keyboard(&mut bench);
    let entered = |bench: &Bench<Picker>| bench.menu().expect("open").1.borrow().entered();
    assert_eq!(entered(&bench), None);
    bench.menu_key(XKB_KEY_RIGHT);
    assert_eq!(entered(&bench), Some((0, Some(0))));
    bench.menu_key(XKB_KEY_DOWN);
    assert_eq!(entered(&bench), Some((0, Some(2))), "skips the disabled");
    assert_eq!(
        bench.menu_focused(),
        Some(item_key(0)),
        "the row keeps focus"
    );
    bench.menu_key(XKB_KEY_LEFT);
    assert_eq!(entered(&bench), None);
    // Enter on the row enters instead of picking; a plain row has no submenu.
    bench.menu_key(XKB_KEY_RETURN);
    assert!(bench.menu_open() && entered(&bench).is_some());
    bench.menu_key(XKB_KEY_LEFT);
    bench.menu_key(XKB_KEY_DOWN);
    bench.menu_key(XKB_KEY_RIGHT);
    assert_eq!(entered(&bench), None);
    assert!(bench.app().picks.is_empty());
}

#[test]
fn old_item_lists_still_open() {
    let mut bench = bench(outputs());
    open_by_pointer(&mut bench);
    let (_, core) = bench.menu().expect("a menu is open");
    assert_eq!(
        core.borrow().size(),
        (
            control::MENU_WIDTH,
            3.0 * size::CONTROL_HEIGHT + 2.0 * control::MENU_PADDING
        )
    );
}

fn with_submenu() -> Vec<MenuItem> {
    let leaf = |label: &str| MenuItem {
        label: label.to_owned(),
        ..MenuItem::default()
    };
    vec![
        leaf("Abrir"),
        MenuItem {
            label: "Color".to_owned(),
            submenu: vec![leaf("Rojo"), leaf("Azul")],
            ..MenuItem::default()
        },
        leaf("Borrar"),
    ]
}

fn laid_out(items: Vec<MenuItem>) -> super::MenuCore {
    let now = std::time::Instant::now();
    let theme = celestina_paint::Theme::dark();
    let mut core = super::MenuCore::new(anchor(), items, &theme, 1.0, true, true);
    core.lay_out_measured(now, |s, _, _| (7.0 * s.chars().count() as f32, 16.0));
    core
}

#[test]
fn submenu_opens_beside_its_item() {
    let mut core = laid_out(with_submenu());
    assert!(core.sub_request().is_none(), "nothing is entered");
    core.input(&key_down(XKB_KEY_DOWN), std::time::Instant::now());
    core.input(&key_down(XKB_KEY_RIGHT), std::time::Instant::now());
    let (row, items, at) = core.sub_request().expect("the submenu opens");
    let rect = core
        .tree()
        .rect(core.tree().node_by_key(item_key(1)).expect("row"));
    assert_eq!((row, items.len()), (1, 2));
    assert_eq!(
        (at.anchor_edge, at.gravity),
        (AnchorEdge::TopRight, Gravity::BottomRight)
    );
    assert_eq!(at.anchor.y, rect.y - control::MENU_PADDING);
    assert_eq!(at.anchor.w, core.size().0);
    assert!(core.sub_request().is_none(), "once");
    // The popup going away without a choice gives the keys back.
    assert!(!core.sub_closed());
    assert_eq!(core.entered(), None);
}

#[test]
fn submenu_pick_reports_the_child() {
    let mut core = laid_out(with_submenu());
    let now = std::time::Instant::now();
    core.input(&key_down(XKB_KEY_DOWN), now);
    core.input(&key_down(XKB_KEY_RIGHT), now);
    core.input(&key_down(XKB_KEY_DOWN), now);
    // Items count depth first: Abrir 0, Color 1, Rojo 2, Azul 3, Borrar 4.
    assert_eq!(
        core.input(&key_down(XKB_KEY_RETURN), now),
        super::MenuOutcome::Close
    );
    assert_eq!(core.take_pick(), Some(3));
    // A click in the submenu's popup reaches the menu as the child's index.
    let mut core = laid_out(with_submenu());
    core.input(&key_down(XKB_KEY_DOWN), now);
    core.input(&key_down(XKB_KEY_RIGHT), now);
    core.pick_child(0);
    assert!(core.sub_closed(), "the menu closes with the child chosen");
    assert_eq!(core.take_pick(), Some(2));
    // A row after the submenu keeps counting its children.
    let mut core = laid_out(with_submenu());
    core.input(&key_down(XKB_KEY_DOWN), now);
    core.input(&key_down(XKB_KEY_DOWN), now);
    core.input(&key_down(XKB_KEY_RETURN), now);
    assert_eq!(core.take_pick(), Some(4));
}

fn key_down(keysym: u32) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 1,
    }
}

#[test]
fn a_closing_menu_fades_and_blurs_out_over_72_ms() {
    let now = std::time::Instant::now();
    let ms = |n| now + std::time::Duration::from_millis(n);
    let theme = celestina_paint::Theme::dark();
    let mut core = super::MenuCore::new(anchor(), outputs(), &theme, 1.0, false, false);
    assert_eq!(core.exit_at(now), None);
    assert!(core.leave(now));
    assert!(core.leave(ms(30)), "the first start holds");
    assert_eq!(core.exit_at(now), Some((1.0, 0.0)));
    assert_eq!(core.exit_at(ms(36)), Some((0.5, 4.0)));
    assert_eq!(core.exit_at(ms(72)), Some((0.0, 8.0)));
    // Under reduced motion it closes at once.
    let mut reduced = laid_out(outputs());
    assert!(!reduced.leave(now));
    assert_eq!(reduced.exit_at(now), None);
}
