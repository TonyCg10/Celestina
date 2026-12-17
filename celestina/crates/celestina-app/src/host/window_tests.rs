//! The host's second windows driven without a compositor: built from
//! `App::window_view`, fed raw input, closed by the compositor, and kept
//! with the main window hidden; the runtime's surface calls are recorded.

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::{Rect, TextStyle};
use celestina_settings::Appearance;
use celestina_ui::{view, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    InputEvent, LayerSpec as ShellLayerSpec, Margin, Modifiers, PopupId, PopupShell, RuntimeError,
    SurfaceId, WindowSpec,
};

use super::{Host, Surfaces};
use crate::app::{
    App, AppCx, Effects, PointerPhase, RawInput, SecondWindowSpec, Shortcut, ViewCx, WindowId,
    WindowOptions,
};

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
    titles: Vec<(SurfaceId, String)>,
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
    fn set_surface_title(&mut self, id: SurfaceId, title: &str) {
        self.titles.push((id, title.to_owned()));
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
    fn set_text_input(&mut self, _enabled: bool) {}
    fn set_text_input_rect(&mut self, _rect: Rect) {}
    fn set_cursor(&mut self, _shape: celestina_wayland::CursorShape) {}
    fn open_popup(
        &mut self,
        _placement: celestina_wayland::Placement,
        _size: (f32, f32),
        _shell: Box<dyn PopupShell>,
    ) -> Option<PopupId> {
        None
    }
    fn close_popup(&mut self, _id: PopupId) {}
}

/// 7 px per char, 16 px tall.
fn measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * s.chars().count() as f32, 16.0)
}

fn host(start_hidden: bool, quit_on_close: bool) -> (Host<Probe>, Rc<RefCell<Log>>) {
    let options = WindowOptions {
        app_id: "org.celestina.Test",
        title: "Test".to_owned(),
        size: (400, 300),
        min_size: None,
        max_size: None,
        shortcuts: Vec::<Shortcut>::new(),
        exit_after: None,
        metrics: false,
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
        start_hidden,
        drop_mime: None,
    };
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
    }
}

/// Opens the mirror window and lays it out; its id and surface.
fn opened(host: &mut Host<Probe>, rt: &mut Runtime) -> (WindowId, SurfaceId) {
    let id = ask(host, rt, |cx| cx.open_window(mirror()));
    let surface = host.second_windows()[0];
    host.lay_out_window_measured(surface, MIRROR_SIZE, Instant::now(), measure);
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
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 3,
        },
        InputEvent::KeyRepeat {
            keysym: 0xffbe,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 4,
        },
        InputEvent::PointerLeave,
    ] {
        host.handle_window_input(at, ev, &mut fx);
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
    host.handle_window_input(at, InputEvent::CloseRequested, &mut fx);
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
    host.handle_window_input(at, InputEvent::CloseRequested, &mut fx);
    assert_eq!(log.borrow().closed, vec![id]);
    assert_eq!(fx.quits, 1, "the app quits with its last window");
}
