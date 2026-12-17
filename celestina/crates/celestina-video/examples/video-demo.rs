//! A development window for the video picture: `video-demo FILE` plays FILE
//! looped over the whole window with a capsule button over the picture that
//! pauses and resumes it. English only; not a product.

use std::path::PathBuf;

use celestina_app::{
    controls::{button, ButtonKind, ImageHandle},
    run, App, AppCx, Key, UiEvent, VideoCx, View, ViewCx, WindowOptions,
};
use celestina_paint::IconThemes;
use celestina_ui::view;
use celestina_video::{Player, VideoEvent};

struct Demo {
    file: PathBuf,
    player: Option<Player>,
    image: Option<ImageHandle>,
    paused: bool,
    failed: bool,
}

fn toggle_key() -> Key {
    Key::named("toggle")
}

impl App for Demo {
    type Message = ();

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let (w, h) = cx.size;
        let picture = self.image.map(|image| {
            view::image(Key::named("picture"), image.id, 1.0)
                .size(w, h)
                .absolute(0.0, 0.0)
        });
        let label = if self.paused { "Play" } else { "Pause" };
        view::col(Key::named("root"))
            .size(w, h)
            .children(picture)
            .child(button(toggle_key(), label, ButtonKind::Normal, true, cx).absolute(24.0, 24.0))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if matches!(ev, UiEvent::Click(key) | UiEvent::Activate(key) if key == toggle_key()) {
            self.paused = !self.paused;
            if let Some(player) = &self.player {
                if let Err(error) = player.set_paused(self.paused) {
                    eprintln!("video-demo: {error}");
                }
            }
            cx.redraw();
        }
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if self.player.is_none() && !self.failed {
            let options = [("loop-file", "inf".to_owned()), ("ao", "null".to_owned())];
            match Player::new(&options, cx).and_then(|player| {
                player.load(&self.file)?;
                Ok(player)
            }) {
                Ok(player) => self.player = Some(player),
                Err(error) => {
                    eprintln!("video-demo: {error}");
                    self.failed = true;
                }
            }
        }
        let size = cx.buffer();
        if let Some(player) = &mut self.player {
            for event in player.events() {
                eprintln!("video-demo: {event:?}");
                if matches!(event, VideoEvent::Failed(_)) {
                    self.failed = true;
                }
            }
            self.image = player.frame(cx, size);
        }
    }
}

fn main() {
    let Some(file) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: video-demo FILE");
        std::process::exit(2);
    };
    let options = WindowOptions {
        app_id: "org.celestina.VideoDemo",
        title: "Video demo".to_owned(),
        size: (960, 540),
        min_size: None,
        max_size: None,
        shortcuts: Vec::new(),
        exit_after: None,
        metrics: false,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    };
    let demo = Demo {
        file,
        player: None,
        image: None,
        paused: false,
        failed: false,
    };
    if let Err(error) = run(demo, options, |_| {}) {
        eprintln!("video-demo: {error}");
        std::process::exit(1);
    }
}
