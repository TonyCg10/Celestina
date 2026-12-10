//! A throwaway client of the window role, for the nest only (app base, unit
//! W1, Task 3): it opens one `xdg_toplevel` window, paints a translucent fill
//! and one line of text with the toolkit's painter, asks for a blur behind the
//! whole window and logs what the compositor tells it (window states, the
//! logical size and scale when they change). It stops on a close request and
//! on Escape. Unit W2 adds: `m` opens a small popup on the window (Escape
//! closes it, and the window logs `PopupClosed` with its reason), Ctrl+C
//! offers [`COPIED`] to the clipboard and logs whether the offer was taken,
//! and `--activate-after SECONDS` asks for the window's activation once,
//! from a timer, the way a D-Bus `Activate()` would (with no input of its
//! own).
//!
//! ```text
//! cargo run -p celestina-wayland --example window -- [--exit-after SECONDS]
//!     [--activate-after SECONDS] [--debug]
//! ```
//!
//! `--debug` logs at debug level, which shows the `xdg-decoration` answer. It
//! must run against the nest's Wayland socket, never the live session. It is
//! not shipped. Exit status: 0 on a clean stop, 1 when the window cannot be
//! created or the runtime fails.
#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use calloop::timer::{TimeoutAction, Timer};
use celestina_paint::{
    default_font_dirs, IconThemes, Painter, Rect, Role, TextStyle, TextSystem, Theme, Weight,
};
use celestina_wayland::{
    AnchorEdge, Config, FrameCx, Gravity, InputEvent, OutputEvent, Placement, PopupAction,
    PopupShell, RuntimeCtl, Shell, SurfaceCtl, SurfaceId, WindowSpec,
};

/// `XKB_KEY_Escape`.
const KEY_ESCAPE: u32 = 0xff1b;
/// `XKB_KEY_m`: opens the popup.
const KEY_M: u32 = 0x006d;
/// `XKB_KEY_c`: with Ctrl, copies [`COPIED`].
const KEY_C: u32 = 0x0063;

/// What Ctrl+C offers to the clipboard.
const COPIED: &str = "celestina window example";

/// The painter the window and its popup share (one GL context).
type SharedPainter = Rc<RefCell<Option<Painter>>>;

/// The one line the window shows.
const LINE: &str = "Window example";

enum Message {
    /// Sent from `setup`, which has no `RuntimeCtl`: create the window.
    Start,
    /// Sent by the `--activate-after` timer: ask for the window's activation.
    Activate,
}

/// The popup `m` opens: a theme fill, closed by Escape.
struct ExamplePopup {
    theme: Theme,
    painter: SharedPainter,
}

impl PopupShell for ExamplePopup {
    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        let whole = Rect::whole(cx.size);
        cx.ctl.set_input_region(&[whole]);
        let Ok(mut slot) = self.painter.try_borrow_mut() else {
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let dpr = cx.scale as f32;
        painter.begin(cx.size, dpr, false);
        painter.fill_rounded(
            whole,
            self.theme.radius_md,
            self.theme.color(Role::GlassFallback),
        );
        painter.end();
    }

    fn input(&mut self, ev: InputEvent, _ctl: &mut SurfaceCtl<'_>) -> PopupAction {
        match ev {
            InputEvent::Key {
                keysym: KEY_ESCAPE,
                pressed: true,
                ..
            } => PopupAction::Close,
            _ => PopupAction::Keep,
        }
    }

    fn dismissed(&mut self) {
        tracing::info!("popup dismissed by the compositor");
    }
}

struct App {
    theme: Theme,
    fonts: Option<TextSystem>,
    painter: SharedPainter,
    /// The window, once created.
    window: Option<SurfaceId>,
    /// The size and scale of the last frame, to log only a change.
    last: Option<((f32, f32), f64)>,
    /// Set when the window could not be created.
    failed: Rc<Cell<bool>>,
}

impl App {
    fn ensure_painter(&mut self, cx: &FrameCx<'_>) -> bool {
        if self.painter.borrow().is_some() {
            return true;
        }
        let Some(fonts) = self.fonts.take() else {
            return false;
        };
        match Painter::with_icon_themes(
            cx.proc_address,
            self.theme.clone(),
            fonts,
            IconThemes::SuiteOnly,
        ) {
            Ok(painter) => {
                *self.painter.borrow_mut() = Some(painter);
                true
            }
            Err(error) => {
                tracing::error!(%error, "cannot create the painter; stopping");
                self.failed.set(true);
                cx.stop();
                false
            }
        }
    }
}

impl Shell for App {
    type Message = Message;

    fn output(&mut self, _ev: OutputEvent, _ctl: &mut RuntimeCtl<'_>) {}

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if !self.ensure_painter(cx) {
            return;
        }
        let (size, scale) = (cx.size, cx.scale);
        if self.last != Some((size, scale)) {
            self.last = Some((size, scale));
            tracing::info!(
                width = size.0,
                height = size.1,
                scale,
                blur_available = cx.blur_available,
                "frame size"
            );
        }
        let whole = Rect::whole(size);
        if cx.blur_available {
            cx.ctl.set_blur_region(&[whole]);
        }
        let Ok(mut slot) = self.painter.try_borrow_mut() else {
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        // Translucent when the compositor blurs behind it, opaque otherwise:
        // the glass roles are the theme's nearest "window" fill.
        let fill = if cx.blur_available {
            Role::GlassTint
        } else {
            Role::GlassFallback
        };
        let style = TextStyle {
            size: self.theme.type_scale.title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let dpr = scale as f32;
        let run = painter.text().layout(LINE, &style, None, dpr);
        let ink = self.theme.color(Role::TextHi);
        painter.begin(size, dpr, cx.blur_available);
        painter.fill_rounded(whole, 0.0, self.theme.color(fill));
        painter.glyphs(&run, self.theme.spacing.xl, self.theme.spacing.xl, ink);
        painter.end();
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        match ev {
            InputEvent::CloseRequested => {
                tracing::info!("close requested");
                ctl.stop();
            }
            InputEvent::WindowState(state) => tracing::info!(?state, "window state"),
            InputEvent::PopupClosed { id, reason } => {
                tracing::info!(?id, ?reason, "popup closed");
            }
            InputEvent::Key {
                keysym: KEY_C,
                pressed: true,
                modifiers,
                ..
            } if modifiers.ctrl => {
                let offered = ctl.set_clipboard_text(COPIED.to_owned());
                tracing::info!(offered, "copy requested");
            }
            InputEvent::Key {
                keysym: KEY_M,
                pressed: true,
                ..
            } => {
                let placement = Placement {
                    anchor: Rect {
                        x: self.theme.spacing.xl,
                        y: self.theme.spacing.xl,
                        w: 1.0,
                        h: 1.0,
                    },
                    anchor_edge: AnchorEdge::BottomRight,
                    gravity: Gravity::BottomRight,
                    offset: (0, 0),
                };
                let popup = ExamplePopup {
                    theme: self.theme.clone(),
                    painter: Rc::clone(&self.painter),
                };
                let id = ctl.open_popup(placement, (240.0, 160.0), Box::new(popup));
                tracing::info!(?id, "popup opened");
            }
            InputEvent::Key {
                keysym: KEY_ESCAPE,
                pressed: true,
                ..
            } => {
                tracing::info!("escape");
                ctl.stop();
            }
            _ => {}
        }
    }

    fn message(&mut self, msg: Message, ctl: &mut RuntimeCtl<'_>) {
        if let Message::Activate = msg {
            match self.window.and_then(|id| ctl.surface(id)) {
                Some(mut window) => {
                    tracing::info!("activation requested");
                    window.request_activation();
                }
                None => tracing::warn!("activation: no window yet"),
            }
            return;
        }
        let spec = WindowSpec {
            app_id: "org.celestina.WindowExample",
            title: "Window example".to_owned(),
            size: (880, 640),
            min_size: Some((560, 420)),
            max_size: None,
        };
        match ctl.create_window(spec) {
            Ok(id) => {
                tracing::info!(?id, "window created");
                self.window = Some(id);
            }
            Err(error) => {
                tracing::error!(%error, "cannot create the window");
                self.failed.set(true);
                ctl.stop();
            }
        }
    }
}

/// What the command line asks for.
struct Args {
    exit_after: Option<Duration>,
    activate_after: Option<Duration>,
    debug: bool,
}

/// A number of seconds for `flag`; `Err` is the text to print.
fn seconds(flag: &str, value: Option<String>) -> Result<Duration, String> {
    value
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(Duration::from_secs_f64)
        .ok_or(format!("{flag} takes a number of seconds"))
}

/// `--exit-after SECONDS`, `--activate-after SECONDS` and `--debug`; `Err`
/// is the text to print.
fn parse(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        exit_after: None,
        activate_after: None,
        debug: false,
    };
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--debug" => parsed.debug = true,
            "--exit-after" => parsed.exit_after = Some(seconds(&arg, args.next())?),
            "--activate-after" => parsed.activate_after = Some(seconds(&arg, args.next())?),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(parsed)
}

fn main() -> ExitCode {
    let Args {
        exit_after,
        activate_after,
        debug,
    } = match parse(std::env::args().skip(1)) {
        Ok(parsed) => parsed,
        Err(text) => {
            eprintln!("window example: {text}");
            return ExitCode::FAILURE;
        }
    };
    let level = if debug {
        tracing::Level::DEBUG
    } else {
        tracing::Level::INFO
    };
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .finish();
    // A subscriber already set only means the logs go there.
    let _ = tracing::subscriber::set_global_default(subscriber);

    let fonts = match TextSystem::new(&default_font_dirs()) {
        Ok(fonts) => fonts,
        Err(error) => {
            tracing::error!(%error, "the fonts are missing");
            return ExitCode::FAILURE;
        }
    };
    let failed = Rc::new(Cell::new(false));
    let app = App {
        theme: Theme::dark(),
        fonts: Some(fonts),
        painter: Rc::new(RefCell::new(None)),
        window: None,
        last: None,
        failed: Rc::clone(&failed),
    };
    let config = Config {
        exit_after,
        ..Config::default()
    };
    let ran = celestina_wayland::run(config, app, |sender, handle| {
        // A loop that is gone has nobody to start.
        let _ = sender.send(Message::Start);
        if let Some(after) = activate_after {
            let timer = handle.insert_source(Timer::from_duration(after), move |_, _, _| {
                tracing::info!("--activate-after elapsed");
                let _ = sender.send(Message::Activate);
                TimeoutAction::Drop
            });
            if let Err(error) = timer {
                tracing::error!(%error, "cannot insert the activation timer");
            }
        }
    });
    match ran {
        Ok(report) if !failed.get() => {
            tracing::info!(frames = report.frames, "stopped");
            ExitCode::SUCCESS
        }
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            tracing::error!(%error, "the Wayland runtime failed");
            ExitCode::FAILURE
        }
    }
}
