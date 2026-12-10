//! A throwaway client of the window role, for the nest only (app base, unit
//! W1, Task 3): it opens one `xdg_toplevel` window, paints a translucent fill
//! and one line of text with the toolkit's painter, asks for a blur behind the
//! whole window and logs what the compositor tells it (window states, the
//! logical size and scale when they change). It stops on a close request and
//! on Escape.
//!
//! ```text
//! cargo run -p celestina-wayland --example window -- [--exit-after SECONDS] [--debug]
//! ```
//!
//! `--debug` logs at debug level, which shows the `xdg-decoration` answer. It
//! must run against the nest's Wayland socket, never the live session. It is
//! not shipped. Exit status: 0 on a clean stop, 1 when the window cannot be
//! created or the runtime fails.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use celestina_paint::{
    default_font_dirs, IconThemes, Painter, Rect, Role, TextStyle, TextSystem, Theme, Weight,
};
use celestina_wayland::{
    Config, FrameCx, InputEvent, OutputEvent, RuntimeCtl, Shell, SurfaceCtl, WindowSpec,
};

/// `XKB_KEY_Escape`.
const KEY_ESCAPE: u32 = 0xff1b;

/// The one line the window shows.
const LINE: &str = "Window example";

enum Message {
    /// Sent from `setup`, which has no `RuntimeCtl`: create the window.
    Start,
}

struct App {
    theme: Theme,
    fonts: Option<TextSystem>,
    painter: Option<Painter>,
    /// The size and scale of the last frame, to log only a change.
    last: Option<((f32, f32), f64)>,
    /// Set when the window could not be created.
    failed: Rc<Cell<bool>>,
}

impl App {
    fn ensure_painter(&mut self, cx: &FrameCx<'_>) -> bool {
        if self.painter.is_some() {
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
                self.painter = Some(painter);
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
        let Some(painter) = self.painter.as_mut() else {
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
        let Message::Start = msg;
        let spec = WindowSpec {
            app_id: "org.celestina.WindowExample",
            title: "Window example".to_owned(),
            size: (880, 640),
            min_size: Some((560, 420)),
            max_size: None,
        };
        match ctl.create_window(spec) {
            Ok(id) => tracing::info!(?id, "window created"),
            Err(error) => {
                tracing::error!(%error, "cannot create the window");
                self.failed.set(true);
                ctl.stop();
            }
        }
    }
}

/// `--exit-after SECONDS` and `--debug`; `Err` is the text to print.
fn parse(args: impl Iterator<Item = String>) -> Result<(Option<Duration>, bool), String> {
    let mut exit_after = None;
    let mut debug = false;
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--debug" => debug = true,
            "--exit-after" => {
                let seconds = args
                    .next()
                    .and_then(|value| value.parse::<f64>().ok())
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .ok_or("--exit-after takes a number of seconds")?;
                exit_after = Some(Duration::from_secs_f64(seconds));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok((exit_after, debug))
}

fn main() -> ExitCode {
    let (exit_after, debug) = match parse(std::env::args().skip(1)) {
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
        painter: None,
        last: None,
        failed: Rc::clone(&failed),
    };
    let config = Config {
        exit_after,
        ..Config::default()
    };
    let ran = celestina_wayland::run(config, app, |sender, _| {
        // A loop that is gone has nobody to start.
        let _ = sender.send(Message::Start);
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
