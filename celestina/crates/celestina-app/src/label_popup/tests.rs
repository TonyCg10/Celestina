//! The label's tests: the window host driven with synthetic input on a fake
//! clock, laid out with a fixed-advance measure, its popups recorded
//! without a compositor.

use std::{cell::RefCell, rc::Rc, time::Duration, time::Instant};

use celestina_paint::{Rect, TextStyle, Theme};
use celestina_settings::Appearance;
use celestina_ui::{view, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    CursorShape, InputEvent, Modifiers, Placement, PopupId, PopupShell, WindowState,
};

use super::*;
use crate::app::{App, AppCx, Effects, ViewCx, WindowOptions};
use crate::host::Host;
use crate::menu::{MenuItem, MenuItemKind};

const SIZE: (f32, f32) = (600.0, 300.0);
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_LOWER_A: u32 = 0x61;
const MS: Duration = Duration::from_millis(1);

/// The toolbar's controls: three labelled 40 px squares 8 px apart from
/// x 0, the third switched off (hover-only); then an unlabelled one.
fn tool(index: usize) -> Key {
    Key::indexed("tool", index as u64)
}

fn plain() -> Key {
    Key::named("plain")
}

/// The centre of tool `index`.
fn at(index: usize) -> (f32, f32) {
    (20.0 + 48.0 * index as f32, 20.0)
}

/// Between tools 0 and 1, on no control.
const GAP_POINT: (f32, f32) = (44.0, 20.0);

#[derive(Default)]
struct Log {
    events: Vec<UiEvent>,
}

struct Toolbar {
    log: Rc<RefCell<Log>>,
}

impl App for Toolbar {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let named = ["Alpha", "Beta", "Gamma · off"];
        let tools = named.iter().enumerate().map(|(index, name)| {
            let node = view::row(tool(index)).size(40.0, 40.0).label(*name);
            if index == 2 {
                node.hover_only()
            } else {
                node.interactive().focusable()
            }
        });
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(view::row(Key::named("bar")).gap(8.0).children(tools))
            .child(
                view::row(plain())
                    .size(40.0, 40.0)
                    .interactive()
                    .focusable(),
            )
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let opens = ev == UiEvent::Activate(tool(1));
        self.log.borrow_mut().events.push(ev);
        if opens {
            cx.open_menu(
                tool(1),
                vec![MenuItem {
                    label: "Item".to_owned(),
                    kind: MenuItemKind::Action,
                    enabled: true,
                    ..MenuItem::default()
                }],
            );
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

/// What the window did with its popups.
#[derive(Debug, PartialEq)]
enum Op {
    Open(PopupId),
    OpenPassive(PopupId, Placement, (f32, f32)),
    Move(PopupId, Placement),
    Close(PopupId),
    Redraw(PopupId),
}

#[derive(Default)]
struct Recorder {
    ops: Vec<Op>,
    next: u32,
}

impl Recorder {
    fn passive_opens(&self) -> usize {
        self.ops
            .iter()
            .filter(|op| matches!(op, Op::OpenPassive(..)))
            .count()
    }

    fn moves(&self) -> usize {
        self.ops
            .iter()
            .filter(|op| matches!(op, Op::Move(..)))
            .count()
    }

    fn closes(&self) -> usize {
        self.ops
            .iter()
            .filter(|op| matches!(op, Op::Close(..)))
            .count()
    }

    fn id(&mut self) -> PopupId {
        self.next += 1;
        PopupId(self.next)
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
        self.ops.push(Op::Open(id));
        Some(id)
    }
    fn close_popup(&mut self, id: PopupId) {
        self.ops.push(Op::Close(id));
    }
    fn open_passive_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        let id = self.id();
        self.ops.push(Op::OpenPassive(id, placement, size));
        Some(id)
    }
    fn move_popup(&mut self, id: PopupId, placement: Placement, _size: (f32, f32)) {
        self.ops.push(Op::Move(id, placement));
    }
    fn redraw_popup(&mut self, id: PopupId) {
        self.ops.push(Op::Redraw(id));
    }
}

/// 7 px per char, 16 px tall.
fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn options() -> WindowOptions {
    WindowOptions {
        app_id: "org.celestina.Test",
        title: "Test".to_owned(),
        size: (600, 300),
        min_size: None,
        max_size: None,
        shortcuts: Vec::new(),
        exit_after: None,
        metrics: false,
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    }
}

struct Bench {
    host: Host<Toolbar>,
    fx: Recorder,
    t0: Instant,
}

impl Bench {
    fn new(appearance: Appearance) -> Bench {
        let log = Rc::new(RefCell::new(Log::default()));
        let toolbar = Toolbar { log };
        let host = Host::new(toolbar, &options(), appearance, None, Rc::default());
        let mut bench = Bench {
            host,
            fx: Recorder::default(),
            t0: Instant::now(),
        };
        bench.host.handle_input(
            InputEvent::WindowState(WindowState {
                activated: true,
                maximized: false,
                fullscreen: false,
                tiled: false,
            }),
            &mut bench.fx,
            bench.t0,
        );
        bench.frame(0);
        bench
    }

    fn at(&self, ms: u64) -> Instant {
        self.t0 + MS * ms as u32
    }

    /// A frame at `ms`.
    fn frame(&mut self, ms: u64) {
        let now = self.at(ms);
        self.host.lay_out_measured(SIZE, now, &mut self.fx, measure);
    }

    fn input(&mut self, ev: InputEvent, ms: u64) {
        let now = self.at(ms);
        self.host.handle_input(ev, &mut self.fx, now);
    }

    fn point(&mut self, (x, y): (f32, f32), ms: u64) {
        self.input(InputEvent::PointerMotion { x, y }, ms);
    }

    fn key(&mut self, keysym: u32, ms: u64) {
        self.input(
            InputEvent::Key {
                keysym,
                code: 0,
                utf8: None,
                modifiers: Modifiers::default(),
                pressed: true,
                serial: 1,
            },
            ms,
        );
    }

    /// The label's popup and the control it shows.
    fn shown(&self) -> Option<Key> {
        self.host.labels().clock.shown()
    }

    /// Rests on tool 0 from 0 ms and draws a frame at 500 ms: its label
    /// shows.
    fn rested_on_tool_0(appearance: Appearance) -> Bench {
        let mut bench = Bench::new(appearance);
        bench.point(at(0), 0);
        bench.frame(500);
        assert_eq!(bench.shown(), Some(tool(0)));
        bench
    }
}

#[test]
fn the_label_waits_500_ms_of_rest() {
    let mut bench = Bench::new(Appearance::default());
    bench.point(at(0), 0);
    bench.frame(499);
    assert_eq!(bench.shown(), None);
    assert_eq!(bench.fx.passive_opens(), 0);
    // The frame asked for when its time comes.
    assert_eq!(bench.host.labels().clock.wait(bench.at(499)), Some(MS));
    bench.frame(500);
    assert_eq!(bench.shown(), Some(tool(0)));
    let Some(Op::OpenPassive(_, placement, size)) = bench.fx.ops.last() else {
        panic!("no label opened: {:?}", bench.fx.ops);
    };
    // Centred under the control, 6 px below it: the gap is in the anchor.
    assert_eq!(
        placement.anchor,
        Rect {
            x: 0.0,
            y: -6.0,
            w: 40.0,
            h: 52.0
        }
    );
    assert_eq!(placement.anchor_edge, AnchorEdge::Bottom);
    assert_eq!(placement.gravity, Gravity::Bottom);
    assert_eq!(placement.offset, (0, 0));
    // "Alpha": 35 px of text and 10 px each side, 26 px tall.
    assert_eq!(*size, (55.0, 26.0));
}

#[test]
fn a_sweep_within_300_ms_shows_the_next_at_once() {
    let mut bench = Bench::rested_on_tool_0(Appearance::default());
    // Off the control: the label goes at once.
    bench.point(GAP_POINT, 600);
    bench.frame(600);
    assert_eq!(bench.shown(), None);
    // On the next within the grace: at once.
    bench.point(at(1), 700);
    bench.frame(700);
    assert_eq!(bench.shown(), Some(tool(1)));
    // After the grace, a new control waits again.
    bench.point(GAP_POINT, 800);
    bench.frame(1200);
    bench.point(at(0), 1200);
    bench.frame(1200);
    assert_eq!(bench.shown(), None);
    bench.frame(1700);
    assert_eq!(bench.shown(), Some(tool(0)));
}

#[test]
fn a_keyboard_focus_move_shows_the_label_at_once() {
    let mut bench = Bench::new(Appearance::default());
    bench.key(XKB_KEY_TAB, 10);
    bench.frame(10);
    assert_eq!(bench.shown(), Some(tool(0)));
    bench.key(XKB_KEY_TAB, 20);
    bench.frame(20);
    assert_eq!(bench.shown(), Some(tool(1)));
    // The switched-off tool is skipped; the plain control has no label.
    bench.key(XKB_KEY_TAB, 30);
    bench.frame(30);
    assert_eq!(bench.shown(), None);
    // Any other key hides the label.
    bench.key(XKB_KEY_TAB, 40);
    bench.frame(40);
    assert_eq!(bench.shown(), Some(tool(0)));
    bench.key(XKB_KEY_LOWER_A, 50);
    bench.frame(50);
    assert_eq!(bench.shown(), None);
}

#[test]
fn a_press_hides_the_label() {
    let mut bench = Bench::rested_on_tool_0(Appearance::default());
    let (x, y) = at(0);
    bench.input(
        InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        },
        600,
    );
    assert_eq!(bench.shown(), None);
    assert!(matches!(bench.fx.ops.last(), Some(Op::Close(_))));
    // Resting on, it does not come back.
    bench.frame(2000);
    assert_eq!(bench.shown(), None);
}

#[test]
fn scrolling_hides_the_label() {
    let mut bench = Bench::rested_on_tool_0(Appearance::default());
    let (x, y) = at(0);
    bench.input(
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical: 1.0,
            notches: 0.0,
        },
        600,
    );
    assert_eq!(bench.shown(), None);
    assert!(matches!(bench.fx.ops.last(), Some(Op::Close(_))));
}

#[test]
fn an_open_menu_hides_and_blocks_the_label() {
    let mut bench = Bench::new(Appearance::default());
    bench.key(XKB_KEY_TAB, 10);
    bench.key(XKB_KEY_TAB, 20);
    bench.frame(20);
    assert_eq!(bench.shown(), Some(tool(1)));
    // Enter opens tool 1's menu: the label goes.
    bench.key(XKB_KEY_RETURN, 30);
    assert!(bench.fx.ops.iter().any(|op| matches!(op, Op::Open(_))));
    bench.frame(30);
    assert_eq!(bench.shown(), None);
    // While the menu is open no label shows.
    let opens = bench.fx.passive_opens();
    bench.point(at(0), 40);
    bench.frame(1000);
    assert_eq!(bench.fx.passive_opens(), opens);
    assert_eq!(bench.shown(), None);
}

#[test]
fn a_sweep_reuses_one_label_surface() {
    let mut bench = Bench::rested_on_tool_0(Appearance::default());
    // Along the toolbar, through the gaps between its tools, to the
    // switched-off one.
    bench.point(GAP_POINT, 550);
    bench.frame(550);
    bench.point(at(1), 600);
    bench.frame(600);
    bench.point((92.0, 20.0), 650);
    bench.frame(650);
    bench.point(at(2), 700);
    bench.frame(700);
    assert_eq!(bench.shown(), Some(tool(2)));
    assert_eq!(bench.fx.passive_opens(), 1, "{:?}", bench.fx.ops);
    assert_eq!(bench.fx.moves(), 2);
    assert_eq!(bench.fx.closes(), 0);
    let (_, core) = bench.host.labels().popup().expect("the label is open");
    let look = core.borrow().look().cloned().expect("it shows a label");
    assert_eq!(look.name, "Gamma");
    assert_eq!(look.rest.as_deref(), Some("· off"));
    // Leaving the toolbar: the surface waits out the grace, then goes.
    bench.point((300.0, 200.0), 750);
    bench.frame(750);
    assert_eq!(bench.fx.closes(), 0);
    assert!(core.borrow().look().is_none(), "it draws nothing meanwhile");
    bench.frame(1050);
    assert_eq!(bench.fx.closes(), 1);
    assert_eq!(bench.fx.passive_opens(), 1);
}

#[test]
fn the_label_has_an_empty_input_region() {
    let bench = Bench::rested_on_tool_0(Appearance::default());
    // Opened without a grab, so the keys stay with the window.
    assert!(!bench.fx.ops.iter().any(|op| matches!(op, Op::Open(_))));
    let (_, core) = bench.host.labels().popup().expect("the label is open");
    assert!(core.borrow().input_region().is_empty());
}

#[test]
fn reduced_motion_shows_the_label_whole() {
    let theme = Theme::dark();
    let reduced = Appearance {
        reduced_motion: true,
        ..Appearance::default()
    };
    let bench = Bench::rested_on_tool_0(reduced);
    let (_, core) = bench.host.labels().popup().expect("the label is open");
    assert_eq!(core.borrow().appeared(bench.at(500), &theme), 1.0);
    let bench = Bench::rested_on_tool_0(Appearance::default());
    let (_, core) = bench.host.labels().popup().expect("the label is open");
    let core = core.borrow();
    assert_eq!(core.appeared(bench.at(500), &theme), 0.0);
    assert!(core.appeared(bench.at(550), &theme) < 1.0);
    assert_eq!(core.appeared(bench.at(600), &theme), 1.0);
}

#[test]
fn a_long_name_is_elided_at_320() {
    let theme = Theme::dark();
    let long = "x".repeat(60);
    let look = LabelLook::fit(&long, &theme, measure);
    assert!(look.size.0 <= LABEL_MAX_WIDTH, "{look:?}");
    assert!(look.name.ends_with(celestina_ui::ELLIPSIS));
    assert_eq!(look.rest, None);
    // A long reason is cut first; the name stays whole.
    let text = format!("Name{SEPARATOR}{long}");
    let look = LabelLook::fit(&text, &theme, measure);
    assert!(look.size.0 <= LABEL_MAX_WIDTH, "{look:?}");
    assert_eq!(look.name, "Name");
    assert!(look
        .rest
        .as_deref()
        .is_some_and(|rest| rest.starts_with("· ") && rest.ends_with(celestina_ui::ELLIPSIS)));
}

#[test]
fn losing_the_focus_hides_the_label() {
    let mut bench = Bench::rested_on_tool_0(Appearance::default());
    bench.input(
        InputEvent::WindowState(WindowState {
            activated: false,
            maximized: false,
            fullscreen: false,
            tiled: false,
        }),
        600,
    );
    assert_eq!(bench.shown(), None);
    assert!(matches!(bench.fx.ops.last(), Some(Op::Close(_))));
}

#[test]
fn the_label_keeps_its_gap_below_and_flipped_above() {
    use celestina_wayland::popup::{positioner_geometry, resolve};
    use celestina_wayland::PixelRect;
    // A 32 px control at y 700 of an output 740 tall: no room below.
    let control = Rect {
        x: 100.0,
        y: 700.0,
        w: 32.0,
        h: 32.0,
    };
    let p = placement(control, false);
    let g = positioner_geometry(p.anchor, (80.0, LABEL_HEIGHT));
    let tall = PixelRect {
        x: 0,
        y: 0,
        w: 1000,
        h: 2000,
    };
    let below = resolve(&p, g, tall);
    assert_eq!(below.y, 732 + LABEL_GAP as i32);
    let short = PixelRect { h: 740, ..tall };
    let above = resolve(&p, g, short);
    assert_eq!(above.y + above.h, 700 - LABEL_GAP as i32);
}

#[test]
fn a_beside_label_sits_right_of_the_control_and_centred() {
    use celestina_wayland::popup::{positioner_geometry, resolve};
    use celestina_wayland::PixelRect;
    let control = Rect {
        x: 10.0,
        y: 100.0,
        w: 44.0,
        h: 36.0,
    };
    let p = placement(control, true);
    assert_eq!(p.anchor_edge, AnchorEdge::Right);
    assert_eq!(p.gravity, Gravity::Right);
    let g = positioner_geometry(p.anchor, (80.0, LABEL_HEIGHT));
    let out = PixelRect {
        x: 0,
        y: 0,
        w: 1000,
        h: 1000,
    };
    let at = resolve(&p, g, out);
    assert_eq!(at.x, 54 + LABEL_GAP as i32);
    assert_eq!(at.y + at.h / 2, 118);
}

#[test]
fn shift_alone_or_the_pointer_on_the_same_control_keeps_the_label() {
    const XKB_KEY_SHIFT_L: u32 = 0xffe1;
    let mut bench = Bench::new(Appearance::default());
    bench.key(XKB_KEY_TAB, 10);
    bench.frame(10);
    assert_eq!(bench.shown(), Some(tool(0)));
    // Shift pressed before a Shift+Tab leaves the label.
    bench.key(XKB_KEY_SHIFT_L, 20);
    bench.frame(20);
    assert_eq!(bench.shown(), Some(tool(0)));
    // The pointer reaching the control whose label shows reopens nothing.
    let opens = bench.fx.passive_opens();
    let moves = bench.fx.moves();
    bench.point(at(0), 30);
    bench.frame(30);
    assert_eq!(bench.shown(), Some(tool(0)));
    assert_eq!((bench.fx.passive_opens(), bench.fx.moves()), (opens, moves));
}
