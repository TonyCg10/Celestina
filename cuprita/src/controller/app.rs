//! The window-wide state: the appearance and the smoke switch. Each section
//! has its own controller beside this one.
//!
//! `celestina_settings` owns the suite's look (the appearance file
//! `~/.config/celestina/appearance.toml` and the wallpaper palette), its
//! watcher, its follower thread and the `CELESTINA_REDUCED_MOTION` override;
//! this controller only carries the values to the window, which hands
//! `appearanceReducedMotion`, `appearanceTextScale` and
//! `appearanceWallpaperTone` to `CelestinaAppearance`. The appearance is read
//! once when the singleton is made, before the window's first frame; the
//! follower then delivers the tone and queues each change to Qt. The singleton
//! lives as long as the engine, so its follower thread lives until the process
//! exits.

use std::pin::Pin;
use std::sync::{Mutex, PoisonError};

use celestina_settings::look::{follow_look, Look};
use celestina_settings::{Appearance, Follower};
use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::QString;

/// The window's controller, for the fake appearance store's preview.
static CONTROLLER: Mutex<Option<CxxQtThread<qobject::CupritaController>>> = Mutex::new(None);

/// Hands the window an appearance that did not come through the file: the
/// fake store's writes under `CUPRITA_FAKE=1`, which never reach a file the
/// follower watches.
pub fn preview(value: Appearance) {
    if let Some(qt) = CONTROLLER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        let _ = qt.queue(move |controller: Pin<&mut qobject::CupritaController>| {
            controller.apply_appearance(value);
        });
    }
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(
            bool,
            appearance_reduced_motion,
            cxx_name = "appearanceReducedMotion",
            READ,
            NOTIFY
        )]
        #[qproperty(
            f64,
            appearance_text_scale,
            cxx_name = "appearanceTextScale",
            READ,
            NOTIFY
        )]
        // `#rrggbb`, or empty for no tone.
        #[qproperty(
            QString,
            appearance_wallpaper_tone,
            cxx_name = "appearanceWallpaperTone",
            READ,
            NOTIFY
        )]
        #[qproperty(bool, smoke_report, cxx_name = "smokeReport")]
        type CupritaController = super::CupritaControllerRust;
    }

    impl cxx_qt::Threading for CupritaController {}
    impl cxx_qt::Initialize for CupritaController {}
}

/// `smokeReport` is `CUPRITA_SMOKE_REPORT` set: `scripts/smoke.sh` asks the
/// window to print its list models' row counts once the pages are up, so the
/// smoke checks the controller-to-model wiring over the fakes; the same switch
/// prints the theme's text scale and `fontBody` whenever they change.
pub struct CupritaControllerRust {
    appearance_reduced_motion: bool,
    appearance_text_scale: f64,
    appearance_wallpaper_tone: QString,
    smoke_report: bool,
    /// Held for the singleton's life; dropping it stops the follower.
    follower: Option<Follower>,
}

impl Default for CupritaControllerRust {
    fn default() -> Self {
        // A bounded read of a two-line file, so the theme is right before the
        // QML that reads it loads.
        let initial = celestina_settings::load();
        Self {
            appearance_reduced_motion: initial.reduced_motion,
            appearance_text_scale: initial.text_scale.factor(),
            appearance_wallpaper_tone: QString::default(),
            smoke_report: std::env::var_os("CUPRITA_SMOKE_REPORT").is_some(),
            follower: None,
        }
    }
}

impl cxx_qt::Initialize for qobject::CupritaController {
    fn initialize(mut self: Pin<&mut Self>) {
        let qt = self.qt_thread();
        let follower = follow_look(move |look: Look| {
            let _ = qt.queue(
                move |mut controller: Pin<&mut qobject::CupritaController>| {
                    controller.as_mut().apply_appearance(look.appearance);
                    controller.apply_wallpaper_tone(&QString::from(look.tone_hex().as_str()));
                },
            );
        });
        self.as_mut().rust_mut().follower = Some(follower);
        *CONTROLLER.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.qt_thread());
    }
}

impl qobject::CupritaController {
    fn apply_appearance(mut self: Pin<&mut Self>, value: Appearance) {
        if self.rust().appearance_reduced_motion != value.reduced_motion {
            self.as_mut().rust_mut().appearance_reduced_motion = value.reduced_motion;
            self.as_mut().appearance_reduced_motion_changed();
        }
        let scale = value.text_scale.factor();
        if self.rust().appearance_text_scale != scale {
            self.as_mut().rust_mut().appearance_text_scale = scale;
            self.as_mut().appearance_text_scale_changed();
        }
    }

    fn apply_wallpaper_tone(mut self: Pin<&mut Self>, tone: &QString) {
        if self.rust().appearance_wallpaper_tone != *tone {
            self.as_mut().rust_mut().appearance_wallpaper_tone = tone.clone();
            self.as_mut().appearance_wallpaper_tone_changed();
        }
    }
}
