//! The host's surfaces driven without a compositor: a window that starts
//! hidden, shown and hidden again, and the layers an app opens, built from
//! `App::layer_view`, fed the pointer and closed; the runtime's surface
//! calls are recorded.

use std::{cell::RefCell, rc::Rc, time::Instant};

use celestina_paint::Rect;
use celestina_settings::Appearance;
use celestina_ui::{view, Key, UiEvent, View, BTN_LEFT};
use celestina_wayland::{
    Anchoring, DropAction, InputEvent, KeyboardInteractivity, Layer, LayerSpec as ShellLayerSpec,
    Margin, OutputId, PopupId, PopupShell, RuntimeError, SurfaceId, WindowSpec,
};

use super::{Host, Surfaces};
use crate::app::{App, AppCx, Effects, LayerId, LayerOutput, LayerSpec, TickCx, ViewCx, WindowId};
use crate::controls::testing::{measure, window_options};

const LAYER_SIZE: (f32, f32) = (240.0, 135.0);
const DRAGGED: &[u8] = b"file:///tmp/a.mp4\r\n";

fn badge() -> Key {
    Key::named("badge")
}

/// An app that shows a badge on each of its layers and logs its events.
#[derive(Default)]
struct Probe {
    events: Rc<RefCell<Vec<UiEvent>>>,
    /// Each time the keyboard came to or left the main surface.
    activated: Vec<bool>,
    /// What each drag that ended did, in order.
    finished: Rc<RefCell<Vec<Option<DropAction>>>>,
    /// The layer the next tick closes.
    close_on_tick: Option<LayerId>,
    /// The layers that went without the app closing them.
    gone: Vec<LayerId>,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root")).size(cx.size.0, cx.size.1)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::DragStart(key) = ev {
            assert!(cx.start_drag(key, "text/uri-list", DRAGGED.to_vec()));
        }
        self.events.borrow_mut().push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn drag_finished(&mut self, action: Option<DropAction>, _cx: &mut AppCx<'_>) {
        self.finished.borrow_mut().push(action);
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn window_activated(&mut self, _window: Option<WindowId>, on: bool, _cx: &mut AppCx<'_>) {
        self.activated.push(on);
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if let Some(id) = self.close_on_tick.take() {
            cx.close_layer(id);
        }
    }

    fn layer_gone(&mut self, id: LayerId, _cx: &mut AppCx<'_>) {
        self.gone.push(id);
    }

    fn layer_view(&self, _id: LayerId, cx: &ViewCx<'_>) -> Option<View> {
        Some(
            view::col(Key::named("layer-root"))
                .size(cx.size.0, cx.size.1)
                .child(view::row(badge()).size(100.0, 40.0).interactive()),
        )
    }
}

/// The runtime's surface calls and the window's effects, recorded.
#[derive(Default)]
struct Runtime {
    windows: usize,
    layers: Vec<(ShellLayerSpec, Margin)>,
    destroyed: Vec<SurfaceId>,
    redrawn: Vec<SurfaceId>,
    quits: usize,
    next: u32,
    drags: Vec<(u32, String, Vec<u8>)>,
}

impl Surfaces for Runtime {
    fn create_window(&mut self, _spec: WindowSpec) -> Result<SurfaceId, RuntimeError> {
        self.windows += 1;
        self.next += 1;
        Ok(SurfaceId(self.next))
    }
    fn create_layer(
        &mut self,
        spec: ShellLayerSpec,
        margin: Margin,
    ) -> Result<SurfaceId, RuntimeError> {
        self.layers.push((spec, margin));
        self.next += 1;
        Ok(SurfaceId(self.next))
    }
    fn output_of(&mut self, _id: SurfaceId) -> Option<String> {
        Some("DP-1".to_owned())
    }
    fn destroy(&mut self, id: SurfaceId) {
        self.destroyed.push(id);
    }
    fn redraw_surface(&mut self, id: SurfaceId) {
        self.redrawn.push(id);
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
    fn start_drag(
        &mut self,
        serial: u32,
        mime: &str,
        payload: Vec<u8>,
        _icon: Option<celestina_wayland::DragIcon>,
        _actions: celestina_wayland::DragActions,
    ) {
        self.drags.push((serial, mime.to_owned(), payload));
    }
}

fn host(start_hidden: bool) -> (Host<Probe>, Rc<RefCell<Vec<UiEvent>>>) {
    let options = window_options((400, 300), Vec::new(), start_hidden);
    let probe = Probe::default();
    let events = Rc::clone(&probe.events);
    let host = Host::new(probe, &options, Appearance::default(), None, Rc::default());
    (host, events)
}

/// Runs `ask` as a handler would, then applies what it asked.
fn ask(host: &mut Host<Probe>, rt: &mut Runtime, ask: impl FnOnce(&mut AppCx<'_>)) {
    let mut fx = Runtime::default();
    ask(&mut AppCx::new(
        &mut fx,
        &mut host.asks,
        &mut host.layer.tree,
        None,
    ));
    host.apply_surfaces(rt, Instant::now());
}

fn bottom_right() -> LayerSpec {
    LayerSpec {
        output: LayerOutput::Focused,
        anchors: Anchoring::BottomRight,
        margins: Margin {
            top: 0,
            right: 24,
            bottom: 24,
            left: 0,
        },
        size: (240, 135),
        blur: true,
    }
}

#[test]
fn a_hidden_start_creates_no_toplevel() {
    let (mut host, _) = host(true);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    assert_eq!(rt.windows, 0);
    assert_eq!(host.window(), None);
}

#[test]
fn a_start_shown_creates_the_window() {
    let (mut host, _) = host(false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    assert_eq!(rt.windows, 1);
    assert!(host.window().is_some());
}

#[test]
fn show_window_creates_it_once() {
    let (mut host, _) = host(true);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    ask(&mut host, &mut rt, |cx| {
        cx.show_window();
        cx.show_window();
    });
    ask(&mut host, &mut rt, |cx| cx.show_window());
    assert_eq!(rt.windows, 1);
    // Hidden and shown again: a new toplevel.
    ask(&mut host, &mut rt, |cx| {
        cx.hide_window();
        cx.show_window();
    });
    assert_eq!(rt.windows, 2);
    assert_eq!(rt.destroyed.len(), 1);
}

#[test]
fn a_layer_is_built_from_layer_view() {
    let (mut host, _) = host(true);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    let [(spec, margin)] = rt.layers.as_slice() else {
        panic!("one layer expected, got {}", rt.layers.len());
    };
    assert_eq!(spec.output, None);
    assert_eq!(spec.namespace, "org.celestina.Test");
    assert_eq!(spec.anchor, Anchoring::BottomRight);
    assert_eq!(spec.size, (240, 135));
    assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    assert_eq!(margin.right, 24);
    assert_eq!(margin.bottom, 24);
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    let tree = host.layer_tree(surface).expect("the layer has a tree");
    let node = tree.node_by_key(badge()).expect("the badge is built");
    assert_eq!(tree.rect(node).w, 100.0);
}

#[test]
fn a_named_layer_goes_on_its_output_and_an_unknown_one_where_the_compositor_says() {
    let (mut host, _) = host(true);
    host.outputs.push((OutputId(7), "DP-1".to_owned(), 60_000));
    let mut rt = Runtime::default();
    for name in ["DP-1", "HDMI-A-9"] {
        ask(&mut host, &mut rt, |cx| {
            cx.open_layer(LayerSpec {
                output: LayerOutput::Named(name.to_owned()),
                ..bottom_right()
            });
        });
    }
    let outputs: Vec<_> = rt.layers.iter().map(|(spec, _)| spec.output).collect();
    assert_eq!(outputs, vec![Some(OutputId(7)), None]);
}

#[test]
fn an_overlay_goes_over_everything_on_its_windows_output() {
    let (mut host, _) = host(false);
    host.outputs.push((OutputId(7), "DP-1".to_owned(), 60_000));
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let mut layer = None;
    ask(&mut host, &mut rt, |cx| {
        layer = Some(cx.open_overlay(None, bottom_right()));
        cx.open_overlay(Some(WindowId(9)), bottom_right());
    });
    let specs: Vec<_> = rt
        .layers
        .iter()
        .map(|(spec, _)| (spec.layer, spec.output, spec.keyboard))
        .collect();
    let none = KeyboardInteractivity::None;
    assert_eq!(
        specs,
        vec![
            (Layer::Overlay, Some(OutputId(7)), none),
            (Layer::Overlay, None, none)
        ]
    );
    let layer = layer.expect("a layer id");
    ask(&mut host, &mut rt, |cx| cx.redraw_layer(layer));
    assert_eq!(rt.redrawn, vec![host.layers()[0]], "no other surface");
}

#[test]
fn a_click_on_a_layer_node_reaches_event() {
    let (mut host, events) = host(true);
    let mut rt = Runtime::default();
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    let mut fx = Runtime::default();
    for ev in [
        InputEvent::PointerMotion { x: 50.0, y: 20.0 },
        InputEvent::PointerPress {
            x: 50.0,
            y: 20.0,
            button: BTN_LEFT,
            serial: 1,
        },
        InputEvent::PointerRelease {
            x: 50.0,
            y: 20.0,
            button: BTN_LEFT,
            serial: 2,
        },
    ] {
        host.handle_layer_input(surface, ev, &mut fx, Instant::now());
    }
    assert!(events.borrow().contains(&UiEvent::Click(badge())));
    // The window's tree saw none of it.
    assert!(host.layer.tree.highlight().hovered.is_none());
}

#[test]
fn a_tick_closes_a_layer_whose_clock_ran_out() {
    let (mut host, _) = host(false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let mut layer = None;
    ask(&mut host, &mut rt, |cx| {
        layer = Some(cx.open_layer(bottom_right()))
    });
    assert_eq!(host.layers().len(), 1);
    host.app.close_on_tick = layer;
    host.tick(Instant::now());
    host.apply_surfaces(&mut rt, Instant::now());
    assert!(host.layers().is_empty());
    assert_eq!(rt.destroyed.len(), 1);
}

#[test]
fn closing_the_last_surface_does_not_quit() {
    let (mut host, _) = host(false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let mut layer = None;
    ask(&mut host, &mut rt, |cx| {
        layer = Some(cx.open_layer(bottom_right()))
    });
    let layer = layer.expect("a layer id");
    ask(&mut host, &mut rt, |cx| cx.hide_window());
    ask(&mut host, &mut rt, |cx| cx.close_layer(layer));
    // Closing it again is harmless.
    ask(&mut host, &mut rt, |cx| cx.close_layer(layer));
    assert_eq!(rt.destroyed.len(), 2);
    assert_eq!(rt.quits, 0);
    assert_eq!(host.window(), None);
    assert!(host.layers().is_empty());
}

#[test]
fn a_redraw_asked_from_one_surface_redraws_the_others() {
    let (mut host, _) = host(false);
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    host.wake(true);
    host.apply_surfaces(&mut rt, Instant::now());
    let mut redrawn = rt.redrawn.clone();
    redrawn.sort_by_key(|id| id.0);
    assert_eq!(redrawn, vec![SurfaceId(1), SurfaceId(2)]);
}

#[test]
fn a_press_dragged_off_a_layer_node_starts_a_drag_and_its_end_names_it() {
    let (mut host, events) = host(true);
    let mut rt = Runtime::default();
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    let mut fx = Runtime::default();
    for ev in [
        InputEvent::PointerMotion { x: 50.0, y: 20.0 },
        InputEvent::PointerPress {
            x: 50.0,
            y: 20.0,
            button: BTN_LEFT,
            serial: 9,
        },
        InputEvent::PointerMotion { x: 52.0, y: 21.0 },
    ] {
        host.handle_layer_input(surface, ev, &mut fx, Instant::now());
    }
    assert!(fx.drags.is_empty(), "under the threshold");
    for ev in [
        InputEvent::PointerMotion { x: 80.0, y: 20.0 },
        InputEvent::PointerLeave,
        InputEvent::DragEnded {
            dropped: true,
            action: None,
        },
    ] {
        host.handle_layer_input(surface, ev, &mut fx, Instant::now());
    }
    assert_eq!(
        fx.drags,
        vec![(9, "text/uri-list".to_owned(), DRAGGED.to_vec())]
    );
    let events = events.borrow();
    assert!(events.contains(&UiEvent::DragStart(badge())));
    assert!(events.contains(&UiEvent::DragEnded {
        key: badge(),
        dropped: true
    }));
    assert!(!events.contains(&UiEvent::Click(badge())));
}

/// Presses the badge of the layer on `surface` and drags it past the
/// threshold, so a drag is in flight.
fn drag_badge(host: &mut Host<Probe>, surface: SurfaceId, fx: &mut Runtime) {
    for ev in [
        InputEvent::PointerMotion { x: 50.0, y: 20.0 },
        InputEvent::PointerPress {
            x: 50.0,
            y: 20.0,
            button: BTN_LEFT,
            serial: 9,
        },
        InputEvent::PointerMotion { x: 80.0, y: 20.0 },
    ] {
        host.handle_layer_input(surface, ev, fx, Instant::now());
    }
    assert_eq!(fx.drags.len(), 1, "a drag is in flight");
}

#[test]
fn a_layer_the_compositor_closes_is_forgotten_and_its_drag_ends() {
    let (mut host, events) = host(true);
    let mut rt = Runtime::default();
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    let mut fx = Runtime::default();
    drag_badge(&mut host, surface, &mut fx);
    host.handle_layer_input(surface, InputEvent::LayerClosed, &mut fx, Instant::now());
    assert!(host.layers().is_empty(), "no dead surface is kept");
    assert_eq!(host.app.gone.len(), 1, "the app is told");
    assert!(events.borrow().contains(&UiEvent::DragEnded {
        key: badge(),
        dropped: false
    }));
}

#[test]
fn closing_a_layer_mid_drag_ends_the_drag_without_a_drop() {
    let (mut host, events) = host(true);
    let mut rt = Runtime::default();
    let mut layer = None;
    ask(&mut host, &mut rt, |cx| {
        layer = Some(cx.open_layer(bottom_right()))
    });
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    drag_badge(&mut host, surface, &mut rt);
    let layer = layer.expect("a layer id");
    ask(&mut host, &mut rt, |cx| cx.close_layer(layer));
    assert!(rt.destroyed.contains(&surface));
    assert!(events.borrow().contains(&UiEvent::DragEnded {
        key: badge(),
        dropped: false
    }));
}

#[test]
fn the_app_hears_what_a_finished_drag_did() {
    let finished = Rc::new(RefCell::new(Vec::new()));
    let (mut host, _) = host(true);
    host.app.finished = Rc::clone(&finished);
    let mut rt = Runtime::default();
    ask(&mut host, &mut rt, |cx| {
        cx.open_layer(bottom_right());
    });
    let surface = host.layers()[0];
    host.lay_out_layer_measured(surface, LAYER_SIZE, Instant::now(), measure);
    let mut fx = Runtime::default();
    drag_badge(&mut host, surface, &mut fx);
    let end = InputEvent::DragEnded {
        dropped: true,
        action: Some(DropAction::Move),
    };
    host.handle_layer_input(surface, end, &mut fx, Instant::now());
    assert_eq!(*finished.borrow(), vec![Some(DropAction::Move)]);
}

#[test]
fn a_layer_host_maps_its_layer_instead_of_a_window() {
    let (mut host, _) = host(true);
    let overlay = ShellLayerSpec {
        output: None,
        namespace: "test-overlay",
        layer: celestina_wayland::Layer::Overlay,
        anchor: Anchoring::Fill,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
    };
    host.main_layer = Some(overlay.clone());
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    ask(&mut host, &mut rt, |cx| cx.show_window());
    assert_eq!((rt.windows, rt.layers.len()), (0, 1));
    assert_eq!(rt.layers[0].0, overlay);
    assert!(host.window().is_some() && host.activated);
    // Hidden, the loop goes on; shown again, a new layer surface.
    ask(&mut host, &mut rt, |cx| {
        cx.hide_window();
        cx.show_window();
    });
    assert_eq!((rt.windows, rt.layers.len(), rt.destroyed.len()), (0, 2, 1));
}

#[test]
fn the_main_layer_goes_on_the_output_the_app_names() {
    let (mut host, _) = host(true);
    host.main_layer = Some(ShellLayerSpec {
        output: None,
        namespace: "test-overlay",
        layer: celestina_wayland::Layer::Overlay,
        anchor: Anchoring::Fill,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
    });
    host.outputs = vec![
        (OutputId(1), "DP-1".to_owned(), 60_000),
        (OutputId(2), "DP-2".to_owned(), 60_000),
    ];
    let mut rt = Runtime::default();
    host.start(&mut rt, Instant::now());
    let named = |name: &str| LayerOutput::Named(name.to_owned());
    ask(&mut host, &mut rt, |cx| {
        cx.set_main_output(named("DP-2"));
        cx.show_window();
    });
    assert_eq!(rt.layers[0].0.output, Some(OutputId(2)));
    // The same output again keeps the surface.
    ask(&mut host, &mut rt, |cx| cx.set_main_output(named("DP-2")));
    assert_eq!((rt.layers.len(), rt.destroyed.len()), (1, 0));
    // Another one while mapped: a new surface there.
    ask(&mut host, &mut rt, |cx| cx.set_main_output(named("DP-1")));
    assert_eq!((rt.layers.len(), rt.destroyed.len()), (2, 1));
    assert_eq!(rt.layers[1].0.output, Some(OutputId(1)));
    // Back to the compositor's choice, asked while hidden.
    ask(&mut host, &mut rt, |cx| {
        cx.hide_window();
        cx.set_main_output(LayerOutput::Focused);
        cx.show_window();
    });
    assert_eq!(rt.layers[2].0.output, None);
    assert_eq!(rt.windows, 0);
}

#[test]
fn a_main_layer_hears_the_keyboard_leave_and_come_back() {
    let (mut host, _) = host(false);
    host.main_layer = Some(ShellLayerSpec {
        output: None,
        namespace: "test-overlay",
        layer: Layer::Overlay,
        anchor: Anchoring::Fill,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
    });
    let mut rt = Runtime::default();
    let now = Instant::now();
    host.start(&mut rt, now);
    let mut fx = Runtime::default();
    for ev in [
        InputEvent::FocusLost,
        InputEvent::FocusEnter { serial: 1, at: now },
    ] {
        host.input_event(ev, &mut fx, now);
    }
    assert_eq!(host.app.activated, [false, true]);
}
