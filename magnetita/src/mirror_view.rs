//! The mirror as a window of this application: the daemon's `Mirror1`
//! streams the phone's picture into a FIFO, this object decodes it with the
//! suite's engine (libmpv, as Fluorita and Siderita do) into the shared
//! `MpvVideo` surface, and the window's pointer, wheel and keys go back to
//! the daemon as the wire's touches, swipes and keys. One worker thread
//! carries the D-Bus calls over one connection, merging a drag's moves, so
//! no touch waits on the GUI thread (`mirror_input`), and one watcher polls
//! the daemon's link state over its own connection so the window opens and
//! closes with the phone.

use core::pin::Pin;
use std::thread::JoinHandle;
use std::time::Duration;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use magnetita_client::lifecycle::{Guard, Owned};
use magnetita_client::mirror_input::{InputQueue, Outbound};
use magnetita_client::mirror_view::{engine_options, parse_link, watch_link, Link};
use magnetita_client::niri;

/// The start of the mirror window's title (the QML's), which the tile
/// lookup matches.
const MIRROR_TITLE: &str = "Espejo";

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
    }

    unsafe extern "C++" {
        // The shared render seam (`fluorita-qt`): the Qt Quick surface libmpv
        // draws into, the same one Fluorita's window and Siderita's preview use.
        include!("fluorita/mpvvideoitem.h");

        #[rust_name = "register_video_item"]
        fn register_fluorita_video_item(engine: Pin<&mut QQmlApplicationEngine>);
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        // streaming    — the daemon says the phone is streaming; the window shows
        // renderHandle — the engine instance the surface renders from (0: none)
        // pictureWidth/Height — the streamed picture, the pixels touches use
        // error        — why the picture cannot show, in the person's words
        #[qproperty(bool, streaming)]
        /// The mirror ended and every engine is gone: a mirror-only process
        /// may exit now, and not before, or libmpv aborts under a live render
        /// context.
        #[qproperty(bool, done)]
        #[qproperty(u64, render_handle)]
        #[qproperty(i32, picture_width)]
        #[qproperty(i32, picture_height)]
        /// The window's fixed size: the tile it lands in, fitted to the
        /// picture, computed before it shows and again when the picture
        /// turns; the window declares it as its minimum and maximum.
        #[qproperty(i32, initial_width)]
        #[qproperty(i32, initial_height)]
        #[qproperty(QString, error)]
        type MirrorView = super::MirrorViewRust;

        /// Starts watching the daemon; the window follows its link state.
        #[qinvokable]
        fn start(self: Pin<&mut MirrorView>);

        /// The surface's render context exists: the engine may load.
        #[qinvokable]
        fn surface_ready(self: Pin<&mut MirrorView>);

        /// The surface's render context is gone: the engine may go.
        #[qinvokable]
        fn surface_released(self: Pin<&mut MirrorView>);

        /// The person closed the window: stop the link mirror.
        #[qinvokable]
        fn close_requested(self: Pin<&mut MirrorView>);

        /// A finger on the picture: `phase` 0 down, 1 move, 2 up, `x`/`y` in
        /// picture pixels.
        #[qinvokable]
        fn touch(self: Pin<&mut MirrorView>, phase: i32, x: i32, y: i32);

        /// A wheel tick at a picture point: `direction` 1 down, -1 up.
        #[qinvokable]
        fn wheel(self: Pin<&mut MirrorView>, direction: i32, x: i32, y: i32);

        /// A key of the window, Qt's key code, pressed or released.
        #[qinvokable]
        fn key(self: Pin<&mut MirrorView>, qt_key: i32, pressed: bool);

        /// `Back`, `Home` or `Recents`.
        #[qinvokable]
        fn global(self: Pin<&mut MirrorView>, action: QString);

        /// The window is `width` by `height` and the picture's aspect says
        /// it should be `wanted` wide: asks the compositor for that width.
        #[qinvokable]
        fn fit(self: Pin<&mut MirrorView>, width: i32, height: i32, wanted: i32);
    }

    impl cxx_qt::Threading for MirrorView {}
}

#[derive(Default)]
pub struct MirrorViewRust {
    streaming: bool,
    done: bool,
    initial_width: i32,
    initial_height: i32,
    render_handle: u64,
    picture_width: i32,
    picture_height: i32,
    error: QString,
    /// The engine decoding the FIFO; alive from the daemon's `streaming` to
    /// the surface's release.
    engine: Option<fluorita_engine::instance::Instance>,
    /// The FIFO to load once the surface has its context.
    pending_video: Option<String>,
    /// The FIFO the engine is on, so a replaced one is noticed.
    current_video: Option<String>,
    /// A stream to open once the current engine has gone.
    reopen: Option<String>,
    /// A close waits for the surface to let the context go.
    closing: bool,
    input: Option<InputQueue>,
    input_worker: Option<JoinHandle<()>>,
    owned: Owned,
}

impl Drop for MirrorViewRust {
    fn drop(&mut self) {
        // An engine still here at exit has a render context the render thread
        // owns; destroying it now is the abort libmpv promises. A leak at
        // exit costs nothing.
        if let Some(engine) = self.engine.take() {
            std::mem::forget(engine);
        }
        self.owned.close();
        self.input.take();
        if let Some(worker) = self.input_worker.take() {
            let _ = worker.join();
        }
    }
}

impl qobject::MirrorView {
    pub fn start(mut self: Pin<&mut Self>) {
        if self.rust().input.is_some() {
            return;
        }
        // The input worker: one connection, off the GUI thread.
        match magnetita_client::mirror_input::spawn(magnetita_client::devices::MirrorBus::open) {
            Ok((queue, worker)) => {
                let state = self.as_mut().rust_mut().get_mut();
                state.input = Some(queue);
                state.input_worker = Some(worker);
            }
            Err(error) => eprintln!("magnetita: mirror input: {error}"),
        }
        // The watcher: the daemon's link state, on its own thread, applied on
        // the GUI thread while this object is alive.
        let qt = self.as_mut().qt_thread();
        self.rust().owned.spawn(move |guard: Guard| {
            watch_link(&guard, |now| {
                let _ = qt.queue(move |view: Pin<&mut qobject::MirrorView>| {
                    view.apply_link(now);
                });
            });
        });
    }

    /// The daemon's link state, `state|video|width height`, applied whole.
    fn apply_link(mut self: Pin<&mut Self>, link: String) {
        let Link {
            state,
            video,
            width,
            height,
        } = parse_link(&link);
        let state = state.as_str();
        match state {
            "streaming" if !video.is_empty() => {
                self.as_mut().set_picture_width(width);
                self.as_mut().set_picture_height(height);
                let replaced = self.rust().current_video.as_deref() != Some(video.as_str());
                if self.rust().engine.is_some() && replaced {
                    // The daemon started a new stream (a rotation, a second
                    // start): the same engine loads the new FIFO in place of
                    // the old, keeping its render context, so the picture
                    // changes without a black window in between.
                    eprintln!("magnetita: mirror: switching to {video}");
                    if let Some(engine) = self.rust().engine.as_ref() {
                        if let Err(error) = engine.command("loadfile", &[&video, "replace"]) {
                            eprintln!("magnetita: mirror switch: {error}");
                        }
                        // The old stream's end left the core paused.
                        let _ = engine.set("pause", "no");
                    }
                    self.as_mut().rust_mut().get_mut().current_video = Some(video);
                    self.as_mut().set_streaming(true);
                } else if self.rust().engine.is_none() && !self.rust().closing {
                    self.as_mut().open(video);
                    // Size the window to the tile it will land in before it
                    // shows, so it appears at its final size.
                    let qt = self.as_mut().qt_thread();
                    let pid = std::process::id();
                    self.rust().owned.spawn(move |guard: Guard| {
                        let size = niri::tile(pid, MIRROR_TITLE)
                            .map(|tile| niri::fitted_size(&tile, width, height));
                        eprintln!("magnetita: mirror window: tile fit {size:?}");
                        if !guard.open() {
                            return;
                        }
                        let _ = qt.queue(move |mut view: Pin<&mut qobject::MirrorView>| {
                            if let Some((w, h)) = size {
                                view.as_mut().set_initial_width(w);
                                view.as_mut().set_initial_height(h);
                            }
                            view.as_mut().set_streaming(true);
                        });
                    });
                } else {
                    self.as_mut().set_streaming(true);
                }
            }
            "failed" => {
                self.as_mut()
                    .set_error(QString::from("El m\u{f3}vil no pudo empezar el espejo"));
                self.as_mut().close();
            }
            _ => {
                self.as_mut().set_error(QString::default());
                self.as_mut().close();
            }
        }
    }

    /// The engine over the FIFO; the load waits for the surface's context.
    fn open(mut self: Pin<&mut Self>, video: String) {
        let codec = if video.ends_with(".h264") {
            "h264"
        } else {
            "hevc"
        };
        let options = engine_options(codec, std::path::Path::new(&video));
        let borrowed: Vec<(&str, &str)> = options
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        match fluorita_engine::instance::Instance::new(&borrowed) {
            Ok(engine) => {
                let handle = engine.render_handle().value();
                self.as_mut().watch_engine(&engine);
                let state = self.as_mut().rust_mut().get_mut();
                state.engine = Some(engine);
                state.pending_video = Some(video.clone());
                state.current_video = Some(video);
                self.as_mut().set_error(QString::default());
                self.as_mut().set_render_handle(handle);
            }
            Err(error) => {
                eprintln!("magnetita: mirror engine: {error}");
                self.as_mut()
                    .set_error(QString::from("No se pudo abrir el decodificador"));
            }
        }
    }

    pub fn surface_ready(mut self: Pin<&mut Self>) {
        let video = self.as_mut().rust_mut().get_mut().pending_video.take();
        if let (Some(video), Some(engine)) = (video, self.rust().engine.as_ref()) {
            eprintln!("magnetita: mirror: loading {video}");
            if let Err(error) = engine.command("loadfile", &[&video, "replace"]) {
                eprintln!("magnetita: mirror load: {error}");
            }
        }
    }

    pub fn surface_released(mut self: Pin<&mut Self>) {
        if !self.rust().closing {
            return;
        }
        let reopen = {
            let state = self.as_mut().rust_mut().get_mut();
            state.closing = false;
            state.engine = None;
            state.current_video = None;
            state.reopen.take()
        };
        if let Some(video) = reopen {
            self.as_mut().open(video);
        } else {
            self.as_mut().settle();
        }
    }

    /// The engine's own events, so the window can say why there is no
    /// picture: the stream ending, or failing to load.
    fn watch_engine(mut self: Pin<&mut Self>, engine: &fluorita_engine::instance::Instance) {
        let Ok(client) = engine.client() else {
            return;
        };
        let qt = self.as_mut().qt_thread();
        self.rust().owned.spawn(move |guard: Guard| {
            use libmpv2::events::Event;
            let mut last_report = std::time::Instant::now();
            while guard.open() {
                if last_report.elapsed() > Duration::from_secs(5) {
                    last_report = std::time::Instant::now();
                    let time = client.get_property::<f64>("time-pos").unwrap_or(-1.0);
                    let width = client.get_property::<i64>("video-params/w").unwrap_or(-1);
                    let configured = client.get_property::<bool>("vo-configured").unwrap_or(false);
                    let idle = client.get_property::<bool>("core-idle").unwrap_or(false);
                    let waiting = client.get_property::<bool>("paused-for-cache").unwrap_or(false);
                    let cache = client.get_property::<f64>("demuxer-cache-duration").unwrap_or(-1.0);
                    let dropped = client.get_property::<i64>("frame-drop-count").unwrap_or(-1);
                    let paused = client.get_property::<bool>("pause").unwrap_or(false);
                    let eof = client.get_property::<bool>("eof-reached").unwrap_or(false);
                    let format = client.get_property::<String>("video-format").unwrap_or_default();
                    let seeking = client.get_property::<bool>("seeking").unwrap_or(false);
                    let vf_fps = client.get_property::<f64>("estimated-vf-fps").unwrap_or(-1.0);
                    let fps = client.get_property::<f64>("container-fps").unwrap_or(-1.0);
                    eprintln!(
                        "magnetita: mirror: time={time:.2} width={width} vo={configured} idle={idle} cache-wait={waiting} cache={cache:.2} dropped={dropped} pause={paused} eof={eof} format={format} seeking={seeking} vf-fps={vf_fps:.1} fps={fps:.1}"
                    );
                }
                let message = match client.wait_event(0.25) {
                    Some(Ok(Event::FileLoaded)) => {
                        eprintln!("magnetita: mirror: stream loaded");
                        Some(String::new())
                    }
                    Some(Ok(Event::EndFile(reason))) => {
                        Some(format!("El v\u{ed}deo termin\u{f3}: {reason:?}"))
                    }
                    Some(Ok(Event::Shutdown)) | Some(Err(_)) => break,
                    _ => None,
                };
                if let Some(message) = message {
                    let _ = qt.queue(move |mut view: Pin<&mut qobject::MirrorView>| {
                        view.as_mut().set_error(QString::from(&message));
                    });
                }
            }
        });
    }

    /// Lets the surface go first, then the engine: the render API frees its
    /// context on the render thread before the instance may be destroyed.
    fn close(mut self: Pin<&mut Self>) {
        self.as_mut().set_streaming(false);
        if self.rust().engine.is_none() {
            self.as_mut().set_done(true);
            return;
        }
        self.as_mut().release_engine();
    }

    /// Lets the engine go in the order the render seam needs: the handle
    /// first, the instance once the surface says its context is gone.
    fn release_engine(mut self: Pin<&mut Self>) {
        if self.rust().engine.is_none() {
            return;
        }
        if *self.render_handle() != 0 {
            self.as_mut().rust_mut().get_mut().closing = true;
            self.as_mut().set_render_handle(0);
        } else {
            let state = self.as_mut().rust_mut().get_mut();
            state.engine = None;
            state.current_video = None;
            self.as_mut().settle();
        }
    }

    /// No engine remains: if the mirror is over too, the view is done.
    fn settle(mut self: Pin<&mut Self>) {
        if self.rust().engine.is_none() && !*self.streaming() && self.rust().reopen.is_none() {
            self.as_mut().set_done(true);
        }
    }

    pub fn close_requested(mut self: Pin<&mut Self>) {
        self.as_mut().send(Outbound::Stop);
        self.as_mut().close();
    }

    fn send(self: Pin<&mut Self>, op: Outbound) {
        if let Some(input) = &self.rust().input {
            if !input.push(op) {
                eprintln!("magnetita: mirror input: the queue is full; input dropped");
            }
        }
    }

    pub fn touch(mut self: Pin<&mut Self>, phase: i32, x: i32, y: i32) {
        let (width, height) = (*self.picture_width(), *self.picture_height());
        if width <= 0 || height <= 0 {
            return;
        }
        let action = match phase {
            0 => 0,
            1 => 1,
            _ => 2,
        };
        let px = x.clamp(0, width - 1) as u16;
        let py = y.clamp(0, height - 1) as u16;
        self.as_mut().send(Outbound::Touch {
            action,
            x: px,
            y: py,
        });
    }

    /// A wheel tick is a short swipe: a fifth of the picture, in six steps,
    /// the finger moving against the wheel as a hand would.
    pub fn wheel(mut self: Pin<&mut Self>, direction: i32, x: i32, y: i32) {
        let (width, height) = (*self.picture_width(), *self.picture_height());
        if width <= 0 || height <= 0 {
            return;
        }
        let px = x.clamp(0, width - 1) as u16;
        let travel = i64::from(height) / 5;
        let dir = i64::from(direction.signum());
        let at =
            |i: i64| (i64::from(y) - dir * travel * i / 6).clamp(0, i64::from(height) - 1) as u16;
        self.as_mut().send(Outbound::Touch {
            action: 0,
            x: px,
            y: at(0),
        });
        for i in 1..=6 {
            self.as_mut().send(Outbound::Touch {
                action: 1,
                x: px,
                y: at(i),
            });
        }
        self.as_mut().send(Outbound::Touch {
            action: 2,
            x: px,
            y: at(6),
        });
    }

    pub fn key(mut self: Pin<&mut Self>, qt_key: i32, pressed: bool) {
        if let Some(keycode) = magnetita_client::projection::android_keycode(qt_key) {
            self.as_mut().send(Outbound::Key { keycode, pressed });
        }
    }

    /// The window's size is its own to declare: fixed size hints the
    /// compositor honours when it maps the window and whenever they
    /// change. This computes them from the output the window is on and
    /// the tiles beside it, at the picture's aspect: a tall picture takes
    /// the tile's height, a wide one the output's width. Elsewhere than
    /// niri the hints stay at the picture's size.
    pub fn fit(mut self: Pin<&mut Self>, _width: i32, height: i32, wanted: i32) {
        if wanted < 100 || height < 100 {
            return;
        }
        let pid = std::process::id();
        let (picture_width, picture_height) = (*self.picture_width(), *self.picture_height());
        let qt = self.as_mut().qt_thread();
        self.rust().owned.spawn(move |guard: Guard| {
            let Some(tile) = niri::tile(pid, MIRROR_TITLE) else {
                return;
            };
            let (fit_width, fit_height) = niri::fitted_size(&tile, picture_width, picture_height);
            if !guard.open() {
                return;
            }
            let _ = qt.queue(move |mut view: Pin<&mut qobject::MirrorView>| {
                view.as_mut().set_initial_width(fit_width);
                view.as_mut().set_initial_height(fit_height);
            });
        });
    }

    pub fn global(mut self: Pin<&mut Self>, action: QString) {
        let action = action.to_string();
        if matches!(action.as_str(), "Back" | "Home" | "Recents") {
            self.as_mut().send(Outbound::Global(action));
        }
    }
}
