//! A video picture rendered on a client handle of a core someone else owns
//! (`Player::attach`), as Fluorita's player does over its engine session.

use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

use celestina_app::{run, App, AppCx, Key, UiEvent, VideoCx, View, ViewCx, WindowOptions};
use celestina_paint::IconThemes;
use celestina_ui::view;
use celestina_video::Player;
use libmpv2::Mpv;

/// The engine's own 64×64, 2 s fixture, made from `lavfi` sources.
fn clip() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../celestina-rs/crates/fluorita-engine/tests/fixtures/clip.mp4")
}

/// Stands for the engine: it owns the core and hands the window a client.
struct Probe {
    core: Option<Mpv>,
    player: Option<Player>,
    framed: Arc<AtomicBool>,
}

impl App for Probe {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("root")).size(cx.size.0, cx.size.1)
    }

    fn event(&mut self, _ev: UiEvent, _cx: &mut AppCx<'_>) {}

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if self.player.is_none() {
            let Some(core) = &self.core else { return };
            let Ok(client) = core.create_client(None) else {
                return;
            };
            let Ok(player) = Player::attach(client, cx) else {
                return;
            };
            let Some(path) = clip().to_str().map(str::to_owned) else {
                return;
            };
            if core.command("loadfile", &[&path]).is_err() {
                return;
            }
            self.player = Some(player);
        }
        let size = cx.buffer();
        if let Some(player) = &mut self.player {
            if player.frame(cx, size).is_some() {
                self.framed.store(true, Ordering::Release);
                // The engine closes first; the player's client keeps the core
                // until the player goes.
                if let Some(core) = self.core.take() {
                    let _ = core.command("stop", &[]);
                }
            }
        }
    }
}

#[test]
#[ignore = "needs a Wayland compositor and GL: celestina-wayland's Egl opens only a \
            Wayland platform display, there is no headless EGL harness; run by hand in a \
            nest with `cargo test -p celestina-video --test client_render -- --ignored`"]
fn a_client_handle_renders_one_frame() {
    let core = Mpv::with_initializer(|init| {
        init.set_property("config", "no".to_owned())?;
        init.set_property("vo", "libmpv".to_owned())?;
        init.set_property("ao", "null".to_owned())?;
        init.set_property("video-timing-offset", "0".to_owned())
    })
    .expect("libmpv starts");
    let framed = Arc::new(AtomicBool::new(false));
    let probe = Probe {
        core: Some(core),
        player: None,
        framed: Arc::clone(&framed),
    };
    let options = WindowOptions {
        app_id: "org.celestina.VideoClientProbe",
        title: "Video client probe".to_owned(),
        size: (320, 240),
        min_size: None,
        max_size: None,
        shortcuts: Vec::new(),
        exit_after: Some(Duration::from_secs(5)),
        metrics: false,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    };
    run(probe, options, |_| {}).expect("the window runs");
    assert!(
        framed.load(Ordering::Acquire),
        "a frame rendered on the client"
    );
}
