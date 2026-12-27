//! An app hosted on one full-screen overlay layer surface instead of a window
//! ([`run_overlay`]): a pause screen drawn over a game, keyboard exclusive.
//!
//! The overlay is the host's main surface, so the [`App`] contract is the
//! window's: view, input, focus, dialog, notice and layers. It starts hidden;
//! `AppCx::show_window` maps it and `AppCx::hide_window` unmaps it while the
//! loop and the app's workers go on. `AppCx::set_main_output` names the
//! output it shows on. Menus and icon labels are not supported
//! on it (popups need an `xdg_surface` parent); title and fullscreen do
//! nothing.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_app::{run_on_layer, App, AppError, Sender, Shortcut, WindowOptions};
use celestina_paint::IconThemes;
use celestina_wayland::{Anchoring, KeyboardInteractivity, Layer, LayerSpec};

/// How an overlay host runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlaySpec {
    /// The layer-shell namespace the compositor matches its rules with.
    pub namespace: &'static str,
    pub shortcuts: Vec<Shortcut>,
    /// Stops the loop after this long; for examples and smoke runs.
    pub exit_after: Option<Duration>,
    /// Counts frame times as `celestina_app::run` does.
    pub metrics: bool,
}

impl OverlaySpec {
    /// The overlay layer over every window, anchored to all four edges of the
    /// output the compositor chooses (the focused one under niri) unless the
    /// app names one, keyboard exclusive, and `-1` so no other surface's exclusive zone moves it.
    pub fn layer_spec(&self) -> LayerSpec {
        LayerSpec {
            output: None,
            namespace: self.namespace,
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        }
    }

    /// The host's options: started hidden, so nothing shows until the app
    /// asks.
    pub fn window_options(&self) -> WindowOptions {
        WindowOptions {
            app_id: self.namespace,
            title: String::new(),
            size: (0, 0),
            min_size: None,
            max_size: None,
            shortcuts: self.shortcuts.clone(),
            exit_after: self.exit_after,
            metrics: self.metrics,
            icon_themes: IconThemes::SuiteOnly,
            start_hidden: true,
            drop_mime: None,
        }
    }
}

/// Runs `app` on an overlay layer surface until it quits; `setup` starts its
/// workers. Returns the metrics summary when `spec.metrics` asked for it.
///
/// # Errors
///
/// As `celestina_app::run`: the runtime, the painter or the fonts.
pub fn run_overlay<A: App>(
    app: A,
    spec: OverlaySpec,
    setup: impl FnOnce(Sender<A::Message>),
) -> Result<Option<String>, AppError> {
    run_on_layer(app, spec.window_options(), spec.layer_spec(), setup)
}
