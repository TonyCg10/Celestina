//! The host's second windows driven without a compositor: built from
//! `App::window_view`, fed raw input, closed by the compositor, and kept
//! with the main window hidden; the runtime's surface calls are recorded.

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::Rect;
use celestina_settings::Appearance;
use celestina_ui::{view, FieldId, Key, PointerSpec, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    InputEvent, LayerSpec as ShellLayerSpec, Margin, Modifiers, PopupId, PopupShell, RuntimeError,
    SurfaceId, WindowSpec,
};

use super::{Host, Surfaces};
use crate::app::{
    App, AppCx, Effects, PointerPhase, RawInput, SecondWindowSpec, ViewCx, WindowId, WindowInput,
    WindowOptions,
};
use crate::controls::testing::{measure, window_options};
use crate::menu::{MenuItem, MenuItemKind};
use crate::notice::{Notice, NoticeKind};

const MIRROR_SIZE: (f32, f32) = (360.0, 780.0);

fn picture() -> Key {
    Key::named("picture")
}

/// What the probe app saw of its second windows.
#[derive(Default)]
struct Log {
    events: Vec<UiEvent>,
    input: Vec<(WindowId, RawInput)>,
    closed: Vec<WindowId>,
}

/// An app that shows a picture node in each second window, and quits when
/// one closes while `quit_on_close` is set.
#[derive(Default)]
struct Probe {
    log: Rc<RefCell<Log>>,
    quit_on_close: bool,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root"))
            .size(cx.size.0, cx.size.1)
            .child(
                view::row(Key::named("button"))
                    .size(100.0, 40.0)
                    .interactive(),
            )
    }

    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().events.push(ev);
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn window_view(&self, _id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        Some(
            view::col(Key::named("mirror-root"))
                .size(cx.size.0, cx.size.1)
                .child(view::row(picture()).size(cx.size.0, cx.size.1)),
        )
    }

    fn window_input(&mut self, id: WindowId, ev: RawInput, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().input.push((id, ev));
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().closed.push(id);
        if self.quit_on_close {
            cx.quit();
        }
    }
}

/// The runtime's surface calls and the effects, recorded.
#[derive(Default)]
struct Runtime {
    windows: Vec<WindowSpec>,
    destroyed: Vec<SurfaceId>,
    redrawn: Vec<SurfaceId>,
    fullscreens: Vec<(SurfaceId, bool)>,
    titles: Vec<(SurfaceId, String)>,
    raised: Vec<SurfaceId>,
    parents: Vec<(SurfaceId, String)>,
    text_input: Vec<bool>,
    popups: u32,
    aimed: Vec<Option<SurfaceId>>,
    quits: usize,
    next: u32,
}

impl Surfaces for Runtime {
    fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError> {
        self.windows.push(spec);
        self.next += 1;
        Ok(SurfaceId(self.next))
    }
    fn create_layer(&mut self, _: ShellLayerSpec, _: Margin) -> Result<SurfaceId, RuntimeError> {
        self.next += 1;
        Ok(SurfaceId(self.next))
    }
    fn destroy(&mut self, id: SurfaceId) {
        self.destroyed.push(id);
    }
    fn redraw_surface(&mut self, id: SurfaceId) {
        self.redrawn.push(id);
    }
    fn aim(&mut self, id: Option<SurfaceId>) -> Option<SurfaceId> {
        self.aimed.push(id);
        None
    }
    fn set_surface_title(&mut self, id: SurfaceId, title: &str) {
        self.titles.push((id, title.to_owned()));
    }
    fn set_surface_fullscreen(&mut self, id: SurfaceId, on: bool) {
        self.fullscreens.push((id, on));
    }
    fn raise_surface(&mut self, id: SurfaceId) {
        self.raised.push(id);
    }
    fn set_surface_parent(&mut self, id: SurfaceId, handle: &str) {
        self.parents.push((id, handle.to_owned()));
    }
}

impl Effects for Runtime {
    fn redraw(&mut self) {}
    fn quit(&mut self) {
        self.quits += 1;
    }
    fn set_title(&mut self, _title: &str) {}
    fn activate(&mut self) {}
    fn copy(&mut self, _text: String) -> bool {
        false
    }
    fn paste(&mut self) {}
    fn set_text_input(&mut self, enabled: bool) {
        self.text_input.push(enabled);
    }
    fn set_text_input_rect(&mut self, _rect: Rect) {}
    fn set_cursor(&mut self, _shape: celestina_wayland::CursorShape) {}
    fn open_popup(
        &mut self,
        _placement: celestina_wayland::Placement,
        _size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        self.popups += 1;
        Some(PopupId(self.popups))
    }
    fn close_popup(&mut self, _id: PopupId) {}
}

fn options(start_hidden: bool) -> WindowOptions {
    window_options((400, 300), Vec::new(), start_hidden)
}

fn host(start_hidden: bool, quit_on_close: bool) -> (Host<Probe>, Rc<RefCell<Log>>) {
    let options = options(start_hidden);
    let probe = Probe {
        quit_on_close,
        ..Probe::default()
    };
    let log = Rc::clone(&probe.log);
    let host = Host::new(probe, &options, Appearance::default(), None, Rc::default());
    (host, log)
}

/// Runs `ask` as a handler would, then applies what it asked.
fn ask<T>(host: &mut Host<Probe>, rt: &mut Runtime, ask: impl FnOnce(&mut AppCx<'_>) -> T) -> T {
    let mut fx = Runtime::default();
    let out = ask(&mut AppCx::new(
        &mut fx,
        &mut host.asks,
        &mut host.layer.tree,
        None,
    ));
    host.apply_surfaces(rt, Instant::now());
    out
}

fn mirror() -> SecondWindowSpec {
    SecondWindowSpec {
        title: "Espejo · Pixel".to_owned(),
        size: (360, 780),
        min_size: Some((180, 240)),
        ..SecondWindowSpec::default()
    }
}

/// Opens the mirror window and lays it out; its id and surface.
fn opened(host: &mut Host<Probe>, rt: &mut Runtime) -> (WindowId, SurfaceId) {
    let id = ask(host, rt, |cx| cx.open_window(mirror()));
    let surface = host.second_windows()[0];
    host.lay_out_window_measured(surface, MIRROR_SIZE, Instant::now(), rt, measure);
    (id, surface)
}

#[test]
fn a_second_window_gets_its_own_view() {
    let (mut host, _) = host(false, false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    assert_eq!(rt.windows.len(), 2);
    assert_eq!(rt.windows[1].app_id, "org.celestina.Test");
    assert_eq!(rt.windows[1].title, "Espejo · Pixel");
    assert_eq!(rt.windows[1].min_size, Some((180, 240)));
    let tree = host.window_tree(surface).expect("the window has a tree");
    let node = tree.node_by_key(picture()).expect("the picture is built");
    assert_eq!(tree.rect(node).w, MIRROR_SIZE.0);
    assert!(host.layer.tree.node_by_key(picture()).is_none());
    ask(&mut host, &mut rt, |cx| {
        cx.set_window_title(id, "Espejo · Otro")
    });
    assert_eq!(rt.titles, vec![(surface, "Espejo · Otro".to_owned())]);
}

#[test]
fn a_second_windows_video_redraws_only_that_window() {
    let (mut host, _) = host(false, false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    rt.redrawn.clear();
    host.redraw_second_window(id, &mut rt);
    assert_eq!(rt.redrawn, vec![surface]);
}

#[test]
fn raw_input_reaches_the_app_unmapped() {
    let (mut host, log) = host(false, false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    let at = host.second_window_at(surface).expect("the window is open");
    let mut fx = Runtime::default();
    for ev in [
        InputEvent::PointerMotion { x: 10.0, y: 20.0 },
        InputEvent::PointerPress {
            x: 10.0,
            y: 20.0,
            button: BTN_LEFT,
            serial: 1,
        },
        InputEvent::PointerRelease {
            x: 12.0,
            y: 22.0,
            button: BTN_LEFT,
            serial: 2,
        },
        InputEvent::Axis {
            x: 5.0,
            y: 6.0,
            horizontal: 0.0,
            vertical: 15.0,
            notches: 1.0,
        },
        InputEvent::Key {
            keysym: 0xffbe,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 3,
        },
        InputEvent::KeyRepeat {
            keysym: 0xffbe,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 4,
        },
        InputEvent::PointerLeave,
    ] {
        host.handle_window_input(at, ev, &mut fx, Instant::now());
    }
    let got: Vec<RawInput> = log.borrow().input.iter().map(|(_, ev)| *ev).collect();
    assert!(log.borrow().input.iter().all(|(window, _)| *window == id));
    assert_eq!(
        got,
        vec![
            RawInput::Pointer {
                x: 10.0,
                y: 20.0,
                phase: PointerPhase::Motion
            },
            RawInput::Button {
                button: BTN_LEFT,
                pressed: true,
                x: 10.0,
                y: 20.0
            },
            RawInput::Button {
                button: BTN_LEFT,
                pressed: false,
                x: 12.0,
                y: 22.0
            },
            RawInput::Wheel {
                dx: 0.0,
                dy: 15.0,
                x: 5.0,
                y: 6.0
            },
            RawInput::Key {
                keysym: 0xffbe,
                pressed: true
            },
            RawInput::Pointer {
                x: 0.0,
                y: 0.0,
                phase: PointerPhase::Leave
            },
        ]
    );
    // No control, focus or click of the main window saw any of it.
    assert!(log.borrow().events.is_empty());
}

#[test]
fn closing_the_second_window_reports_it() {
    let (mut host, log) = host(false, false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    let at = host.second_window_at(surface).expect("the window is open");
    let mut fx = Runtime::default();
    host.handle_window_input(at, InputEvent::CloseRequested, &mut fx, Instant::now());
    host.apply_surfaces(&mut rt, Instant::now());
    assert_eq!(log.borrow().closed, vec![id]);
    assert_eq!(rt.destroyed, vec![surface]);
    assert!(host.second_windows().is_empty());
    // Closed by the app itself: no report.
    let (other, _) = opened(&mut host, &mut rt);
    ask(&mut host, &mut rt, |cx| cx.close_window(other));
    assert_eq!(log.borrow().closed, vec![id]);
    assert!(host.second_windows().is_empty());
}

#[test]
fn a_hidden_main_with_a_second_window_keeps_running() {
    let (mut host, log) = host(true, true);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    assert_eq!(host.window(), None);
    assert_eq!(rt.windows.len(), 1, "only the second window exists");
    assert_eq!(rt.quits, 0);
    let at = host.second_window_at(surface).expect("the window is open");
    let mut fx = Runtime::default();
    host.handle_window_input(at, InputEvent::CloseRequested, &mut fx, Instant::now());
    assert_eq!(log.borrow().closed, vec![id]);
    assert_eq!(fx.quits, 1, "the app quits with its last window");
}

const FIELD: FieldId = FieldId(1);
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_ESCAPE: u32 = 0xff1b;

fn button() -> Key {
    Key::named("button")
}

/// What the desk app saw: each event with the window it came from (`None`
/// for the main window).
#[derive(Default)]
struct DeskLog {
    shortcuts: Vec<(Option<WindowId>, u16)>,
    grabbed: Vec<Option<WindowId>>,
    events: Vec<(Option<WindowId>, UiEvent)>,
    raw: Vec<WindowId>,
    dismissed: Vec<Option<WindowId>>,
    closed: Vec<WindowId>,
    /// The second window that shows a dialog.
    dialog: Option<WindowId>,
    refuse_close: bool,
    activated: Vec<(Option<WindowId>, bool)>,
    expanded: Vec<(Option<WindowId>, bool)>,
    refresh: Vec<Option<u32>>,
    areas: Vec<Option<WindowId>>,
}

impl DeskLog {
    fn saw(&self, window: Option<WindowId>, ev: UiEvent) -> bool {
        self.events.contains(&(window, ev))
    }
}

/// An app whose windows all show a button and a text field; a click on a
/// second window's button opens a menu and a notice there.
#[derive(Default)]
struct Desk {
    keys: Vec<crate::Shortcut>,
    grabs: bool,
    log: Rc<RefCell<DeskLog>>,
}

fn desk_view(root: &'static str, size: (f32, f32)) -> View {
    let style = celestina_paint::TextStyle {
        size: 14.0,
        weight: celestina_paint::Weight::Regular,
        tabular: false,
        role: celestina_paint::Role::TextHi,
    };
    view::col(Key::named(root))
        .size(size.0, size.1)
        .child(
            view::row(button())
                .size(100.0, 40.0)
                .interactive()
                .focusable(),
        )
        .child(view::field(Key::named("field"), FIELD, "", style).width(200.0))
        .child(view::pointer_area(Key::named("area"), PointerSpec::default()).size(100.0, 40.0))
        .child(view::raw_area(Key::named("page")).size(100.0, 40.0))
}

impl App for Desk {
    type Message = ();
    fn shortcuts(&self) -> Option<&[crate::Shortcut]> {
        (!self.keys.is_empty()).then_some(&self.keys)
    }
    fn grab_key(&mut self, _keysym: u32, _held: Modifiers, cx: &mut AppCx<'_>) -> bool {
        if self.grabs {
            self.log.borrow_mut().grabbed.push(cx.window());
        }
        self.grabs
    }
    fn view(&self, cx: &ViewCx<'_>) -> View {
        desk_view("main", cx.size)
    }
    fn event(&mut self, ev: UiEvent, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().events.push((None, ev));
    }
    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}
    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().shortcuts.push((cx.window(), id));
    }
    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        assert_eq!(cx.window(), Some(id));
        Some(desk_view("second", cx.size))
    }
    fn window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        assert_eq!(cx.window(), Some(id));
        if ev == UiEvent::Click(button()) {
            let item = MenuItem {
                label: "Uno".to_owned(),
                kind: MenuItemKind::Action,
                enabled: true,
                ..MenuItem::default()
            };
            cx.open_menu(button(), vec![item]);
            cx.show_notice(Notice {
                icon: "info",
                text: "Hecho".to_owned(),
                kind: NoticeKind::Info,
            });
        }
        self.log.borrow_mut().events.push((Some(id), ev));
    }
    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let shown = cx.window().is_some() && cx.window() == self.log.borrow().dialog;
        shown.then(|| view::row(Key::named("ok")).size(80.0, 30.0).focusable())
    }
    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().dismissed.push(cx.window());
    }
    fn area_input(&mut self, _key: Key, _ev: crate::AreaInput, cx: &mut AppCx<'_>) {
        self.log.borrow_mut().areas.push(cx.window());
    }
    fn window_input(&mut self, id: WindowId, _ev: RawInput, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().raw.push(id);
    }
    fn window_close_requested(&mut self, _id: WindowId, _cx: &mut AppCx<'_>) -> bool {
        !self.log.borrow().refuse_close
    }
    fn window_closed(&mut self, id: WindowId, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().closed.push(id);
    }
    fn screen_refresh(&mut self, hz: Option<u32>) {
        self.log.borrow_mut().refresh.push(hz);
    }
    fn window_expanded(&mut self, window: Option<WindowId>, expanded: bool) {
        self.log.borrow_mut().expanded.push((window, expanded));
    }
    fn window_activated(&mut self, window: Option<WindowId>, activated: bool, _cx: &mut AppCx<'_>) {
        self.log.borrow_mut().activated.push((window, activated));
    }
}

fn desk() -> (Host<Desk>, Rc<RefCell<DeskLog>>, Runtime) {
    let options = options(false);
    let app = Desk::default();
    let log = Rc::clone(&app.log);
    let mut host = Host::new(app, &options, Appearance::default(), None, Rc::default());
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    host.lay_out_measured((400.0, 300.0), Instant::now(), &mut rt, measure);
    (host, log, rt)
}

/// Opens a second window taking `input` and lays it out; its id and surface.
fn open(host: &mut Host<Desk>, rt: &mut Runtime, input: WindowInput) -> (WindowId, SurfaceId) {
    let spec = SecondWindowSpec { input, ..mirror() };
    let mut fx = Runtime::default();
    let id = AppCx::new(&mut fx, &mut host.asks, &mut host.layer.tree, None).open_window(spec);
    host.apply_surfaces(rt, Instant::now());
    let surface = *host.second_windows().last().expect("the window opened");
    lay_out_second(host, surface, rt);
    (id, surface)
}

fn lay_out_second(host: &mut Host<Desk>, surface: SurfaceId, fx: &mut Runtime) {
    host.lay_out_window_measured(surface, MIRROR_SIZE, Instant::now(), fx, measure);
}

fn feed(host: &mut Host<Desk>, surface: SurfaceId, fx: &mut Runtime, ev: InputEvent) {
    let at = host.second_window_at(surface).expect("the window is open");
    host.handle_window_input(at, ev, fx, Instant::now());
}

fn key(keysym: u32) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 1,
    }
}

fn click(host: &mut Host<Desk>, surface: SurfaceId, fx: &mut Runtime, (x, y): (f32, f32)) {
    let (button, serial) = (BTN_LEFT, 1);
    feed(
        host,
        surface,
        fx,
        InputEvent::PointerPress {
            x,
            y,
            button,
            serial,
        },
    );
    feed(
        host,
        surface,
        fx,
        InputEvent::PointerRelease {
            x,
            y,
            button,
            serial,
        },
    );
}

fn focused(tree: &celestina_ui::Tree) -> Option<Key> {
    tree.highlight().focused.map(|id| tree.key_of(id))
}

fn field_at(host: &Host<Desk>, surface: SurfaceId) -> (f32, f32) {
    let tree = host.window_tree(surface).expect("the window has a tree");
    let rect = tree
        .node_by_key(Key::named("field"))
        .map(|id| tree.rect(id));
    let rect = rect.expect("the field is laid out");
    (rect.x + 5.0, rect.y + rect.h / 2.0)
}

#[test]
fn a_pointer_area_in_a_controls_window_hears_its_pointer() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let tree = host.window_tree(surface).expect("the window has a tree");
    let rect = tree.node_by_key(Key::named("area")).map(|n| tree.rect(n));
    let rect = rect.expect("the area is laid out");
    click(
        &mut host,
        surface,
        &mut Runtime::default(),
        (rect.x + 5.0, rect.y + 5.0),
    );
    let phases: Vec<_> = (log.borrow().events.iter())
        .filter_map(|(w, ev)| match ev {
            UiEvent::Pointer(_, p) if *w == Some(id) => Some(p.phase),
            _ => None,
        })
        .collect();
    use celestina_ui::PointerPhase::{Enter, Press, Release};
    assert_eq!(phases, [Enter, Press, Release]);
}

#[test]
fn a_raw_area_in_a_controls_window_hears_its_input() -> Result<(), &'static str> {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let tree = host.window_tree(surface).ok_or("no tree")?;
    let rect = (tree.node_by_key(Key::named("page")).map(|n| tree.rect(n))).ok_or("no page")?;
    click(&mut host, surface, &mut rt, (rect.x + 5.0, rect.y + 5.0));
    let areas = &log.borrow().areas;
    assert!(!areas.is_empty() && areas.iter().all(|w| *w == Some(id)));
    Ok(())
}

#[test]
fn raw_windows_still_get_raw_input() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::default());
    let mut fx = Runtime::default();
    click(&mut host, surface, &mut fx, (10.0, 10.0));
    feed(&mut host, surface, &mut fx, key(XKB_KEY_TAB));
    assert_eq!(log.borrow().raw, vec![id; 3]);
    assert!(log.borrow().events.is_empty());
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(focused(tree), None);
}

#[test]
fn controls_window_routes_clicks_to_its_buttons() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    click(&mut host, surface, &mut fx, (10.0, 10.0));
    assert!(log.borrow().raw.is_empty());
    assert!(log.borrow().saw(Some(id), UiEvent::Click(button())));
    assert!(log
        .borrow()
        .events
        .iter()
        .all(|(window, _)| *window == Some(id)));
    assert_eq!(fx.popups, 1, "the menu hangs from the second window");
    assert!(host.menu().is_none(), "the main window has no menu");
    lay_out_second(&mut host, surface, &mut fx);
    assert!(
        host.notice().is_none(),
        "the notice is not on the main window"
    );
    let at = host.second_window_at(surface).expect("the window is open");
    assert!(host.windows[at].pane.notice.is_some());
}

#[test]
fn focus_and_keys_stay_in_their_window() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    feed(&mut host, surface, &mut fx, key(XKB_KEY_TAB));
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(focused(tree), Some(button()));
    assert_eq!(
        focused(&host.layer.tree),
        None,
        "the main window keeps no focus"
    );
    feed(&mut host, surface, &mut fx, key(XKB_KEY_RETURN));
    assert!(log.borrow().saw(Some(id), UiEvent::Activate(button())));
}

#[test]
fn activation_reaches_the_app_per_window() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let state = celestina_wayland::WindowState {
        activated: true,
        maximized: false,
        fullscreen: false,
        tiled: false,
    };
    feed(&mut host, surface, &mut rt, InputEvent::WindowState(state));
    feed(&mut host, surface, &mut rt, InputEvent::WindowState(state));
    host.handle_input(InputEvent::WindowState(state), &mut rt, Instant::now());
    assert_eq!(log.borrow().activated, vec![(Some(id), true), (None, true)]);
}

#[test]
fn the_app_hears_the_refresh_of_the_fastest_screen() {
    let (mut host, log, _rt) = desk();
    host.output_known(celestina_wayland::OutputId(1), "DP-1".to_owned(), 59_951);
    host.output_known(celestina_wayland::OutputId(2), "DP-2".to_owned(), 0);
    host.output_known(celestina_wayland::OutputId(2), "DP-2".to_owned(), 143_998);
    assert_eq!(log.borrow().refresh, vec![Some(60), Some(60), Some(144)]);
}

#[test]
fn a_maximised_or_fullscreen_window_is_reported_as_expanded() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let state = |maximized, fullscreen| {
        InputEvent::WindowState(celestina_wayland::WindowState {
            activated: false,
            maximized,
            fullscreen,
            tiled: false,
        })
    };
    feed(&mut host, surface, &mut rt, state(true, false));
    feed(&mut host, surface, &mut rt, state(false, true));
    feed(&mut host, surface, &mut rt, state(false, false));
    let id = Some(id);
    assert_eq!(
        log.borrow().expanded,
        vec![(id, true), (id, true), (id, false)]
    );
}

#[test]
fn a_field_in_a_second_window_takes_text_and_preedit() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    let at = field_at(&host, surface);
    click(&mut host, surface, &mut fx, at);
    assert_eq!(
        fx.text_input,
        vec![true],
        "the input method is on in that window"
    );
    assert!(!host.text_input, "and not in the main window");
    let preedit = InputEvent::Preedit {
        text: "ho".to_owned(),
        cursor: 2,
    };
    feed(&mut host, surface, &mut fx, preedit);
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(tree.field(FIELD).and_then(|f| f.preedit()), Some("ho"));
    feed(
        &mut host,
        surface,
        &mut fx,
        InputEvent::CommitText("hola".to_owned()),
    );
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(tree.field(FIELD).map(|f| f.text()), Some("hola"));
    assert_eq!(host.layer.tree.field(FIELD).map(|f| f.text()), Some(""));
    assert!(log.borrow().saw(Some(id), UiEvent::FieldChanged(FIELD)));
}

#[test]
fn a_modal_in_a_second_window_scrims_only_it() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    log.borrow_mut().dialog = Some(id);
    let mut fx = Runtime::default();
    lay_out_second(&mut host, surface, &mut fx);
    host.lay_out_measured((400.0, 300.0), Instant::now(), &mut fx, measure);
    assert!(host.modal.is_none(), "the main window shows no dialog");
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(focused(tree), Some(Key::named("ok")));
    feed(&mut host, surface, &mut fx, key(XKB_KEY_ESCAPE));
    assert_eq!(log.borrow().dismissed, vec![Some(id)]);
}

#[test]
fn a_menu_asked_from_a_message_opens_in_its_own_window() {
    let (mut host, _, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    lay_out_second(&mut host, surface, &mut fx);
    let mut cx = AppCx::new(&mut fx, &mut host.asks, &mut host.layer.tree, None);
    let items = vec![crate::menu::MenuItem::section("a")];
    cx.open_menu_in(Some(id), button(), items);
    host.apply_surfaces(&mut rt, Instant::now());
    assert_eq!(rt.popups, 1);
    assert_eq!(rt.aimed, vec![Some(surface), None]);
    assert!(host.menu.is_none(), "the main window opened none");
    let mut cx = AppCx::new(&mut fx, &mut host.asks, &mut host.layer.tree, None);
    let notice = Notice {
        icon: "check",
        text: "a".to_owned(),
        kind: NoticeKind::Info,
    };
    cx.show_notice_in(Some(id), notice, None);
    host.apply_surfaces(&mut rt, Instant::now());
    lay_out_second(&mut host, surface, &mut fx);
    assert!(host.notice().is_none(), "nor shows the other's notice");
    assert!(host.windows.iter().any(|w| w.pane.notice.is_some()));
}

#[test]
fn close_request_can_be_refused() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    log.borrow_mut().refuse_close = true;
    let mut fx = Runtime::default();
    feed(&mut host, surface, &mut fx, InputEvent::CloseRequested);
    host.apply_surfaces(&mut rt, Instant::now());
    assert!(rt.destroyed.is_empty());
    assert!(log.borrow().closed.is_empty());
    log.borrow_mut().refuse_close = false;
    feed(&mut host, surface, &mut fx, InputEvent::CloseRequested);
    host.apply_surfaces(&mut rt, Instant::now());
    assert_eq!(rt.destroyed, vec![surface]);
    assert_eq!(log.borrow().closed, vec![id]);
}

#[test]
fn raise_and_retitle_reach_the_surface() {
    let (mut host, _, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    let mut cx = AppCx::new(&mut fx, &mut host.asks, &mut host.layer.tree, None);
    cx.raise_window(id);
    cx.set_window_title(id, "Documento");
    cx.set_window_fullscreen(id, true);
    host.apply_surfaces(&mut rt, Instant::now());
    assert_eq!(rt.fullscreens, vec![(surface, true)]);
    assert_eq!(rt.raised, vec![surface]);
    assert_eq!(rt.titles, vec![(surface, "Documento".to_owned())]);
}

#[test]
fn two_controls_windows_keep_separate_focus() {
    let (mut host, _, mut rt) = desk();
    let (_, first) = open(&mut host, &mut rt, WindowInput::Controls);
    let (_, second) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    feed(&mut host, first, &mut fx, key(XKB_KEY_TAB));
    feed(&mut host, second, &mut fx, key(XKB_KEY_TAB));
    feed(&mut host, second, &mut fx, key(XKB_KEY_TAB));
    let tree = |surface| host.window_tree(surface).expect("the window has a tree");
    assert_eq!(focused(tree(first)), Some(button()));
    assert_eq!(focused(tree(second)), Some(Key::named("field")));
}

#[test]
fn a_second_window_takes_its_parent() {
    let (mut host, _) = host(false, false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let (id, surface) = opened(&mut host, &mut rt);
    ask(&mut host, &mut rt, |cx| {
        cx.set_window_parent(id, "wayland:abc")
    });
    assert_eq!(rt.parents, vec![(surface, "abc".to_owned())]);
}

#[test]
fn a_changed_table_and_a_grabbed_key_reach_every_window() {
    let (mut host, log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    host.app.keys = vec![crate::Shortcut {
        id: 9,
        keysym: XKB_KEY_RETURN,
        ctrl: false,
        shift: false,
        alt: false,
    }];
    host.handle_input(key(XKB_KEY_RETURN), &mut rt, Instant::now());
    feed(&mut host, surface, &mut rt, key(XKB_KEY_RETURN));
    assert_eq!(log.borrow().shortcuts, vec![(None, 9), (Some(id), 9)]);
    host.app.grabs = true;
    feed(&mut host, surface, &mut rt, key(XKB_KEY_RETURN));
    assert_eq!(log.borrow().grabbed, vec![Some(id)]);
    assert_eq!(
        log.borrow().shortcuts.len(),
        2,
        "a grabbed key fires nothing"
    );
}

#[test]
fn a_second_windows_focus_moves_only_from_what_its_handler_named() {
    let (mut host, _log, mut rt) = desk();
    let (id, surface) = open(&mut host, &mut rt, WindowInput::Controls);
    let mut fx = Runtime::default();
    let ask = |host: &mut Host<Desk>, from: Vec<Key>| {
        let mut fx = Runtime::default();
        AppCx::new(&mut fx, &mut host.asks, &mut host.layer.tree, None).refocus_window(
            id,
            from,
            button(),
        );
        host.apply_surfaces(&mut fx, Instant::now());
    };
    ask(&mut host, Vec::new());
    let tree = host.window_tree(surface).expect("the window has a tree");
    assert_eq!(focused(tree), Some(button()), "nothing had it");
    assert_eq!(focused(&host.layer.tree), None, "the main window's stays");
    feed(&mut host, surface, &mut fx, key(XKB_KEY_TAB));
    let before = host.window_tree(surface).and_then(focused);
    ask(&mut host, vec![Key::named("elsewhere")]);
    assert_eq!(host.window_tree(surface).and_then(focused), before);
}
