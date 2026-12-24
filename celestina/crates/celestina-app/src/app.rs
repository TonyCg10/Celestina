//! `run`: opens the window of an app over the host. The contract itself
//! (`App`, `ViewCx`, `AppCx`, ...) lives in `celestina-app-contract`.
#![forbid(unsafe_code)]

use std::{cell::Cell, rc::Rc};

use celestina_paint::{default_font_dirs, TextSystem};
use celestina_wayland::Config;

pub use celestina_app_contract::*;

use crate::{appearance, error::AppError, host::Host};

/// Runs one window until the app quits. `setup` starts the app's workers.
/// Returns the runtime's metrics summary when `options.metrics` asked for it.
///
/// # Errors
///
/// [`AppError::Runtime`] when the runtime cannot start or the window cannot
/// be created, [`AppError::Paint`] when the painter cannot be made and
/// [`AppError::Text`] when the fonts are missing.
pub fn run<A: App>(
    app: A,
    options: WindowOptions,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<Option<String>, AppError> {
    run_host(app, options, None, setup)
}

/// [`run`] with the layer surface `layer` as the main surface, shown and
/// hidden as the window is; no popups, title or fullscreen on it.
///
/// # Errors
///
/// As [`run`].
pub fn run_on_layer<A: App>(
    app: A,
    options: WindowOptions,
    layer: celestina_wayland::LayerSpec,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<Option<String>, AppError> {
    run_host(app, options, Some(layer), setup)
}

fn run_host<A: App>(
    app: A,
    options: WindowOptions,
    layer: Option<celestina_wayland::LayerSpec>,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<Option<String>, AppError> {
    let fonts = TextSystem::new(&default_font_dirs())?;
    let failure = Rc::new(Cell::new(None));
    // The window's first frame already shows the file's values; the
    // follower's first delivery is the same reading.
    let mut host = Host::new(
        app,
        &options,
        celestina_settings::load(),
        Some(fonts),
        Rc::clone(&failure),
    )
    .with_material(celestina_settings::load_material());
    host.main_layer = layer;
    let config = Config {
        exit_after: options.exit_after,
        metrics: options.metrics,
        ..Config::default()
    };
    let mut follower = None;
    let report = celestina_wayland::run(config, host, |sender, _| {
        // A loop that is gone has nobody to start.
        let _ = sender.send(HostMessage::Start(sender.clone()));
        follower = Some(appearance::follow(sender.clone()));
        setup(Sender::new(sender));
    })?;
    drop(follower);
    match failure.take() {
        Some(error) => Err(error),
        None => Ok(report.metrics),
    }
}
