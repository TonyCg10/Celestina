//! Harness cases of the house video keys: which keys the package takes from a page and which the page keeps.

use std::time::Duration;

use berilo_engine::{
    bridge::{BridgeMessage, VideoCue, VideoMessage},
    Engine, EngineEvent, InputEvent, Mods, ViewId,
};
use berilo_packages::Packages;

use super::{click_at, serve, title, Harness};

const WAIT: Duration = Duration::from_secs(5);
const SETTINGS: &str = r#"{"on":true,"back":"z","forward":"x","slower":"s","faster":"d","normal":"r","back_seconds":5,"forward_seconds":5}"#;
const D: (u32, u32, &str) = (0x64, 40, "d");

/// Its title says the video's speed, the field's text and the keys the page
/// heard.
const REPORT: &str = "let heard = 0; addEventListener('keydown', () => heard++);\
    document.title = 'ready';\
    setInterval(() => { const v = document.querySelector('video'), i = document.querySelector('input');\
      document.title = `s:${v ? v.playbackRate : '-'}:${i.value}:${heard}`; }, 50);";
const FIELD: (f32, f32) = (60.0, 20.0);
const EMPTY: (f32, f32) = (390.0, 20.0);
const VIDEO: &str =
    "<video style='position:absolute;left:20px;top:60px;width:300px;height:150px'></video>";

fn page(video: &str) -> &'static str {
    let html = format!(
        "<body style='margin:0'><input style='position:absolute;left:20px;top:5px;width:160px;height:30px'>\
         {video}<script>{REPORT}</script></body>"
    );
    Box::leak(html.into_boxed_str())
}

/// The page with the house package in its main frame and the factory's keys.
fn open(h: &mut Harness, video: &str) -> Result<ViewId, String> {
    let url = format!("http://localhost:{}/", serve(page(video))?);
    let view = h.view("trabajo", &url)?;
    let mut frame = None;
    h.spin(WAIT, |_, events| {
        frame = events.iter().find_map(|e| match e {
            EngineEvent::FrameReady { view: v, frame } if *v == view && frame.main => {
                Some(frame.id.clone())
            }
            _ => None,
        });
        frame.is_some()
    });
    let frame = frame.ok_or("no frame")?;
    for (package, code) in Packages::house().0.for_frame(&url).scripts {
        if package == "video" {
            h.engine
                .run_script(view, &frame, "berilo-paquete://video", &code);
        }
    }
    title(h, view, "s:", WAIT).ok_or("page not ready")?;
    h.engine
        .bridge_send(view, Some(&frame), "video-settings", SETTINGS);
    Ok(view)
}

fn press(h: &mut Harness, view: ViewId, (keysym, native, text): (u32, u32, &str)) {
    for pressed in [true, false] {
        h.engine.send(
            view,
            InputEvent::Key {
                keysym,
                native,
                text: pressed.then(|| text.to_owned()),
                mods: Mods::default(),
                pressed,
                repeat: false,
            },
        );
    }
}

fn says(h: &mut Harness, view: ViewId, want: &str) -> Result<(), String> {
    title(h, view, want, WAIT)
        .map(|_| ())
        .ok_or_else(|| format!("the page never said {want}"))
}

/// In a field the key types and the speed stays; elsewhere the video takes it
/// and the page never hears it.
pub fn typing_keeps_its_letters(h: &mut Harness) -> Result<(), String> {
    let view = open(h, VIDEO)?;
    click_at(h, view, FIELD.0, FIELD.1);
    press(h, view, D);
    says(h, view, "s:1:d:1")?;
    click_at(h, view, EMPTY.0, EMPTY.1);
    press(h, view, D);
    let mut cue = false;
    h.spin(WAIT, |_, events| {
        cue |= events.iter().any(|e| {
            matches!(
                e,
                EngineEvent::Bridge { view: v, message: BridgeMessage::Video(VideoMessage::Cue { cue: VideoCue::Rate(5), .. }), .. }
                    if *v == view
            )
        });
        cue
    });
    if !cue {
        return Err("no cue for the faster key".into());
    }
    says(h, view, "s:1.25:d:1")
}

pub fn no_video_keeps_the_key(h: &mut Harness) -> Result<(), String> {
    let view = open(h, "")?;
    click_at(h, view, EMPTY.0, EMPTY.1);
    press(h, view, D);
    says(h, view, "s:-::1")
}
