//! The floating panels of a window, without a compositor: the popups the host asks for as the node
//! comes, moves and goes, and the window's own input reaching what a popup shows.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_app_contract::Effects;
use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_settings::Appearance;
use celestina_ui::{view, FieldId, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    CloseReason, CursorShape, InputEvent, Modifiers, Placement, PopupId, PopupShell,
};

use super::Host;
use crate::app::{App, AppCx, ViewCx};
use crate::controls::testing::{measure, window_options};
use crate::menu::{MenuItem, MenuItemKind};

const SIZE: (f32, f32) = (400.0, 300.0);
const FIELD: FieldId = FieldId(4);
/// Where the popup stands in the window.
const PANEL: Rect = Rect {
    x: 200.0,
    y: 20.0,
    w: 180.0,
    h: 200.0,
};

fn key(name: &'static str) -> Key {
    Key::named(name)
}

/// What the app shows and what it saw.
#[derive(Default)]
struct State {
    panel: Option<Rect>,
    dialog: bool,
    clicks: Vec<Key>,
}

struct Probe(Rc<RefCell<State>>);

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let row = view::row(key("row")).size(100.0, 40.0).interactive();
        let menu = view::row(key("menu"))
            .size(100.0, 40.0)
            .interactive()
            .label("More");
        let style = TextStyle {
            size: cx.theme.type_scale.body,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let panel = self.0.borrow().panel.map(|at| {
            view::col(key("panel"))
                .haze(20.0)
                .own_surface()
                .absolute(at.x, at.y)
                .size(at.w, at.h)
                .child(row)
                .child(menu)
                .child(view::field(key("field"), FIELD, "", style))
        });
        view::col(key("root"))
            .size(cx.size.0, cx.size.1)
            .child(view::row(key("page")).size(100.0, 40.0).interactive())
            .children(panel)
    }

    fn modal(&self, _cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.0.borrow().dialog;
        shown.then(|| view::col(key("dialog")).size(80.0, 40.0).fill(Role::Card))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::Click(at) = ev {
            self.0.borrow_mut().clicks.push(at);
            if at == key("menu") {
                let item = MenuItem {
                    label: "One".to_owned(),
                    kind: MenuItemKind::Action,
                    enabled: true,
                    ..MenuItem::default()
                };
                cx.open_menu(at, vec![item]);
            }
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op {
    Panel(PopupId, Rect),
    MovePanel(PopupId, Rect),
    Menu(PopupId),
    Label(PopupId),
    Close(PopupId),
}

/// The popup requests, in order.
#[derive(Default)]
struct Recorder {
    ops: Vec<Op>,
    refuses: bool,
    next: u32,
}

impl Recorder {
    fn id(&mut self) -> PopupId {
        self.next += 1;
        PopupId(self.next)
    }
    fn take(&mut self) -> Vec<Op> {
        std::mem::take(&mut self.ops)
    }
}

impl Effects for Recorder {
    fn redraw(&mut self) {}
    fn quit(&mut self) {}
    fn set_title(&mut self, _title: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, _text: String) -> bool {
        false
    }
    fn paste(&mut self) {}
    fn set_text_input(&mut self, _enabled: bool) {}
    fn set_text_input_rect(&mut self, _rect: Rect) {}
    fn set_cursor(&mut self, _shape: CursorShape) {}
    fn open_popup(
        &mut self,
        _placement: Placement,
        _size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        let id = self.id();
        self.ops.push(Op::Menu(id));
        Some(id)
    }
    fn close_popup(&mut self, id: PopupId) {
        self.ops.push(Op::Close(id));
    }
    fn open_passive_popup(
        &mut self,
        _placement: Placement,
        _size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        let id = self.id();
        self.ops.push(Op::Label(id));
        Some(id)
    }
    fn open_panel(&mut self, rect: Rect) -> Option<PopupId> {
        if self.refuses {
            return None;
        }
        let id = self.id();
        self.ops.push(Op::Panel(id, rect));
        Some(id)
    }
    fn move_panel(&mut self, id: PopupId, rect: Rect) {
        self.ops.push(Op::MovePanel(id, rect));
    }
}

struct Bench {
    host: Host<Probe>,
    state: Rc<RefCell<State>>,
    fx: Recorder,
    now: Instant,
}

impl Bench {
    fn new() -> Bench {
        let state = Rc::new(RefCell::new(State {
            panel: Some(PANEL),
            ..State::default()
        }));
        let host = Host::new(
            Probe(Rc::clone(&state)),
            &window_options((400, 300), Vec::new(), false),
            Appearance::default(),
            None,
            Rc::new(Cell::new(None)),
        );
        let mut bench = Bench {
            host,
            state,
            fx: Recorder::default(),
            now: Instant::now(),
        };
        bench.frame();
        bench
    }

    fn frame(&mut self) {
        self.host
            .lay_out_measured(SIZE, self.now, &mut self.fx, measure);
    }

    /// A frame after every animation has ended.
    fn settle(&mut self) {
        self.now += Duration::from_secs(3);
        self.frame();
    }

    fn input(&mut self, ev: InputEvent) {
        self.host.handle_input(ev, &mut self.fx, self.now);
    }

    fn click(&mut self, (x, y): (f32, f32), of: impl Fn(InputEvent) -> InputEvent) {
        let (button, serial) = (BTN_LEFT, 1);
        for ev in [
            InputEvent::PointerMotion { x, y },
            InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            },
            InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            },
        ] {
            self.input(of(ev));
        }
    }

    fn apart(&self) -> bool {
        let tree = self.host.tree();
        tree.node_by_key(key("panel"))
            .is_some_and(|id| tree.is_apart(id))
    }
}

#[test]
fn a_panel_opens_over_its_node_and_follows_it() {
    let mut bench = Bench::new();
    assert_eq!(bench.fx.take(), vec![Op::Panel(PopupId(1), PANEL)]);
    assert!(bench.apart(), "the window leaves it to the popup");
    bench.frame();
    assert_eq!(bench.fx.take(), vec![], "still: nothing to ask");
    let taller = Rect { h: 240.0, ..PANEL };
    bench.state.borrow_mut().panel = Some(taller);
    bench.settle();
    bench.settle();
    assert_eq!(
        bench.fx.take().last(),
        Some(&Op::MovePanel(PopupId(1), taller))
    );
}

#[test]
fn the_popup_closes_with_its_node() {
    let mut bench = Bench::new();
    bench.settle();
    bench.fx.take();
    bench.state.borrow_mut().panel = None;
    bench.frame();
    assert_eq!(bench.fx.take(), vec![], "it fades out on its popup");
    bench.settle();
    assert_eq!(bench.fx.take(), vec![Op::Close(PopupId(1))]);
    assert!(bench.host.panels.popups().is_empty());
}

#[test]
fn a_click_on_the_popup_hits_the_same_node() {
    let mut bench = Bench::new();
    // As the runtime sends it: the popup's own point, moved by its origin.
    bench.click((20.0, 20.0), |ev| ev.moved((PANEL.x, PANEL.y)));
    assert_eq!(bench.state.borrow().clicks, vec![key("row")]);
    // The pointer crosses to the window: the hover goes with it.
    bench.input(InputEvent::PointerLeave);
    assert_eq!(bench.host.tree().highlight().hovered, None);
    bench.click((20.0, 20.0), |ev| ev);
    assert_eq!(bench.state.borrow().clicks, vec![key("row"), key("page")]);
}

#[test]
fn keys_stay_with_the_window() {
    let mut bench = Bench::new();
    let field = bench.host.tree().node_by_key(key("field"));
    let rect = field.map(|id| bench.host.tree().rect(id));
    let Some(rect) = rect else {
        unreachable!("the field is shown");
    };
    bench.click((rect.x + 2.0, rect.y + 2.0), |ev| ev);
    bench.input(InputEvent::Key {
        keysym: 0x61,
        code: 0,
        serial: 1,
        utf8: Some("a".to_owned()),
        modifiers: Modifiers::default(),
        pressed: true,
    });
    let text = bench.host.tree().field(FIELD).map(|f| f.text().to_owned());
    assert_eq!(text.as_deref(), Some("a"));
}

#[test]
fn a_label_and_a_menu_open_beside_the_panel() {
    let mut bench = Bench::new();
    bench.settle();
    bench.fx.take();
    let over = InputEvent::PointerMotion {
        x: PANEL.x + 20.0,
        y: PANEL.y + 60.0,
    };
    bench.input(over);
    bench.settle();
    assert_eq!(bench.fx.take(), vec![Op::Label(PopupId(2))]);
    bench.click((PANEL.x + 20.0, PANEL.y + 60.0), |ev| ev);
    let ops = bench.fx.take();
    assert!(ops.contains(&Op::Menu(PopupId(3))), "{ops:?}");
    assert!(!ops.contains(&Op::Close(PopupId(1))), "{ops:?}");
    assert_eq!(bench.host.panels.popups(), vec![Some(PopupId(1))]);
}

#[test]
fn a_dialog_takes_the_panel_into_the_window() {
    let mut bench = Bench::new();
    bench.settle();
    bench.fx.take();
    bench.state.borrow_mut().dialog = true;
    bench.frame();
    assert_eq!(bench.fx.take(), vec![Op::Close(PopupId(1))]);
    let beneath = bench.host.beneath();
    assert!(beneath.is_some_and(|tree| {
        tree.node_by_key(key("panel"))
            .is_some_and(|id| !tree.is_apart(id))
    }));
    bench.state.borrow_mut().dialog = false;
    bench.frame();
    assert_eq!(bench.fx.take(), vec![], "not while the dialog fades");
    bench.settle();
    assert_eq!(bench.fx.take(), vec![Op::Panel(PopupId(2), PANEL)]);
    assert!(
        !bench.apart(),
        "painted in place until the popup has a frame"
    );
}

#[test]
fn a_panel_with_no_popup_is_painted_in_the_window() {
    let mut bench = Bench::new();
    bench.input(InputEvent::PopupClosed {
        id: PopupId(1),
        reason: CloseReason::Dismissed,
    });
    bench.frame();
    assert!(!bench.apart());
    assert_eq!(bench.host.panels.popups(), vec![None]);
    let mut refused = Bench::new();
    refused.state.borrow_mut().panel = None;
    refused.settle();
    refused.settle();
    refused.fx.refuses = true;
    refused.state.borrow_mut().panel = Some(PANEL);
    refused.frame();
    assert!(!refused.apart());
}
