//! The media stage of the quick look and its one player slot, on stand-in
//! sessions: no engine and no libmpv start here.

use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{
        testing::{laid_out, rect_of, texts},
        ImageHandle,
    },
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_paint::{PixmapId, Theme};
use celestina_ui::{Key, Tree, View, ViewKind};
use fluorita_core::{MediaKind, PlaybackRequest, PlaybackState, Stream, StreamKind};
use fluorita_engine::{SessionCommand, SessionSnapshot};

use super::{
    frame_target, stage_key, transport_key, Accepted, Ask, Media, PlayerEvent, Session, Shown,
    Slot, DECODE_PX,
};

const BODY: (f32, f32) = (600.0, 400.0);

fn built(media: &Media, shown: &Shown) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (1120.0, 720.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        media.view(BODY, shown, cx)
    })
}

fn picture_key(view: &View) -> Option<Key> {
    if matches!(view.kind, ViewKind::Picture { .. }) {
        return Some(view.key);
    }
    view.children.iter().find_map(picture_key)
}

fn handle(size: (u32, u32)) -> ImageHandle {
    ImageHandle {
        id: PixmapId(7),
        size,
    }
}

fn snapshot(state: PlaybackState, error: Option<&str>) -> SessionSnapshot {
    SessionSnapshot {
        state,
        position: Some(Duration::from_secs(3)),
        duration: Some(Duration::from_secs(60)),
        volume: Some(1.0),
        pending: false,
        error: error.map(str::to_owned),
        streams: Vec::new(),
        audio: None,
        subtitle: None,
        speed: 1.0,
    }
}

#[test]
fn images_fit_the_stage() -> Result<(), Box<dyn std::error::Error>> {
    let media = Media::new(MediaKind::Image);
    let shown = Shown {
        picture: Some(handle((4000, 2000))),
        video: None,
    };
    let view = built(&media, &shown);
    let key = picture_key(&view).ok_or("the picture is drawn")?;
    let tree = laid_out(view, BODY);

    assert!(media.zoom.is_fit());
    let fitted = rect_of(&tree, key);
    assert!((fitted.w - 600.0).abs() < 0.5 && (fitted.h - 300.0).abs() < 0.5);
    assert!(tree.node_by_key(stage_key()).is_some());
    assert!(media.transport().is_none(), "a still has no transport");
    assert!(tree.node_by_key(transport_key()).is_none());
    Ok(())
}

#[test]
fn audio_shows_cover_and_transport() {
    let mut media = Media::new(MediaKind::Audio);
    media.apply(&snapshot(PlaybackState::Playing, None));
    let shown = Shown {
        picture: Some(handle((256, 256))),
        video: None,
    };
    let view = built(&media, &shown);
    let mut words = Vec::new();
    texts(&view, &mut words);
    let tree = laid_out(view, BODY);

    let cover = rect_of(&tree, Key::named("sid-ql-cover"));
    assert!(cover.w <= 220.0 && (cover.w - cover.h).abs() < 0.5);
    assert!(tree.node_by_key(transport_key()).is_some());
    assert!(
        words.iter().any(|t| t == "0:03"),
        "the time is shown: {words:?}"
    );
}

#[test]
fn a_playback_error_shows_no_transport() {
    let mut media = Media::new(MediaKind::Video);
    media.apply(&snapshot(PlaybackState::Failed, Some("the engine refused")));
    let view = built(&media, &Shown::default());
    let mut words = Vec::new();
    texts(&view, &mut words);
    let tree = laid_out(view, BODY);

    assert!(media.transport().is_none());
    assert!(tree.node_by_key(transport_key()).is_none());
    assert!(words.iter().any(|t| t == "the engine refused"), "{words:?}");

    let mut refused = Media::new(MediaKind::Audio);
    refused.failed(crate::copy::QL_NOT_STARTED.to_owned());
    assert!(refused.transport().is_none());
}

/// A surface that says when it is dropped.
struct Surface(Arc<AtomicBool>);

impl Drop for Surface {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A slot whose sessions are threads that wait for `Stop`, counting the
/// ones running and logging each open.
fn fake(running: &Arc<AtomicUsize>, opened: &Arc<Mutex<Vec<String>>>) -> Slot<(), Surface> {
    let running = Arc::clone(running);
    let opened = Arc::clone(opened);
    Slot::new(move |generation, path: &Path, _| {
        running.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut log) = opened.lock() {
            log.push(format!("{generation} {}", path.display()));
        }
        let (commands, inbox) = mpsc::channel();
        let counter = Arc::clone(&running);
        let thread = std::thread::spawn(move || {
            while let Ok(command) = inbox.recv() {
                if matches!(command, SessionCommand::Stop) {
                    break;
                }
            }
            counter.fetch_sub(1, Ordering::SeqCst);
        });
        Ok(Session::new(commands, Some(thread)))
    })
}

fn settles(running: &AtomicUsize, wanted: usize) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if running.load(Ordering::SeqCst) == wanted {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn attach(slot: &mut Slot<(), Surface>, dropped: &Arc<AtomicBool>) {
    let generation = slot.generation();
    assert_eq!(
        slot.on_event(PlayerEvent::Client {
            generation,
            client: ()
        }),
        Some(Accepted::Client)
    );
    assert!(slot.needs_frame());
    assert_eq!(slot.video_step(|()| Ok(Surface(Arc::clone(dropped)))), None);
}

#[test]
fn one_player_across_steps() {
    let running = Arc::new(AtomicUsize::new(0));
    let opened = Arc::new(Mutex::new(Vec::new()));
    let dropped = Arc::new(AtomicBool::new(false));
    let mut slot = fake(&running, &opened);

    assert_eq!(slot.open(Path::new("/m/a.mkv"), MediaKind::Video), None);
    attach(&mut slot, &dropped);
    assert!(slot.surface_mut().is_some());

    // Stepping on: the picture goes at once, the next session waits for the
    // window's next video step, and the old one never runs beside it.
    assert_eq!(slot.open(Path::new("/m/b.mkv"), MediaKind::Video), None);
    assert!(dropped.load(Ordering::SeqCst));
    assert!(slot.surface_mut().is_none());
    assert_eq!(slot.path(), Some(Path::new("/m/b.mkv")));
    assert_eq!(opened.lock().map(|log| log.len()).unwrap_or(0), 1);
    assert!(slot.needs_frame());

    assert_eq!(slot.video_step(|()| Err("unused".to_owned())), None);
    assert_eq!(opened.lock().map(|log| log.len()).unwrap_or(0), 2);
    assert!(settles(&running, 1), "the first session stopped");

    // A word of the first session is ignored; one of the second is taken.
    assert_eq!(
        slot.on_event(PlayerEvent::Client {
            generation: 1,
            client: ()
        }),
        None
    );
    assert!(slot
        .on_event(PlayerEvent::Snapshot {
            generation: 2,
            snapshot: snapshot(PlaybackState::Playing, None)
        })
        .is_some());

    // A track opens at once: there is no picture to wait for.
    assert_eq!(slot.open(Path::new("/m/c.flac"), MediaKind::Audio), None);
    assert_eq!(slot.generation(), 3);
    assert!(settles(&running, 1), "one session at a time");
    assert_eq!(
        opened.lock().map(|log| log.clone()).unwrap_or_default(),
        ["1 /m/a.mkv", "2 /m/b.mkv", "3 /m/c.flac"]
    );
}

#[test]
fn closing_releases_the_player() {
    let running = Arc::new(AtomicUsize::new(0));
    let opened = Arc::new(Mutex::new(Vec::new()));
    let dropped = Arc::new(AtomicBool::new(false));
    let mut slot = fake(&running, &opened);
    assert_eq!(slot.open(Path::new("/m/a.mkv"), MediaKind::Video), None);
    attach(&mut slot, &dropped);

    slot.close();
    assert!(dropped.load(Ordering::SeqCst), "the picture goes at once");
    assert_eq!(slot.path(), None);
    assert_eq!(running.load(Ordering::SeqCst), 1, "its session waits");
    assert!(slot.needs_frame());

    assert_eq!(slot.video_step(|()| Err("unused".to_owned())), None);
    assert!(settles(&running, 0), "the session stopped");
    assert!(!slot.needs_frame());

    // The window going joins what still runs.
    assert_eq!(slot.open(Path::new("/m/b.mkv"), MediaKind::Audio), None);
    drop(slot);
    assert_eq!(running.load(Ordering::SeqCst), 0);
}

fn stream(id: i64, kind: StreamKind, title: &str, language: &str) -> Stream {
    Stream {
        id,
        kind,
        title: title.to_owned(),
        language: language.to_owned(),
    }
}

#[test]
fn streams_button_lists_the_tracks() {
    let mut media = Media::new(MediaKind::Video);
    assert!(media.streams_menu().is_empty(), "nothing to choose yet");

    let mut report = snapshot(PlaybackState::Playing, None);
    report.streams = vec![
        stream(1, StreamKind::Audio, "Main", "es"),
        stream(2, StreamKind::Audio, "", ""),
        stream(3, StreamKind::Subtitle, "", "en"),
    ];
    report.audio = Some(1);
    report.subtitle = None;
    media.apply(&report);

    // The button asks for the menu; the menu lists both kinds.
    let click =
        celestina_ui::UiEvent::Click(celestina_media::transport::streams_key(transport_key()));
    assert_eq!(media.transport_ask(&click, 600.0), Some(Ask::Streams));
    let items = media.streams_menu();
    let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
    assert_eq!(
        labels.len(),
        6,
        "two titles, two tracks, no-subtitles row, one subtitle"
    );
    assert!(labels.contains(&"Main · es") && labels.contains(&"en"));
    assert_eq!(media.stream_pick(0), None, "a title picks nothing");
    let pick = labels
        .iter()
        .position(|l| *l == "en")
        .and_then(|i| media.stream_pick(i));
    assert_eq!(
        pick,
        Some(PlaybackRequest::SelectStream {
            kind: StreamKind::Subtitle,
            id: Some(3)
        })
    );

    // One track and no subtitles: nothing to choose.
    let mut plain = Media::new(MediaKind::Audio);
    let mut report = snapshot(PlaybackState::Playing, None);
    report.streams = vec![stream(1, StreamKind::Audio, "", "")];
    plain.apply(&report);
    assert!(plain.streams_menu().is_empty());
}

#[test]
fn the_first_frame_takes_the_video_size() {
    // Before any view laid the stage out, the film's probed size is used.
    assert_eq!(
        frame_target((0.0, 0.0), 2.0, Some((1920, 1080)), (2240, 1440)),
        (1920, 1080)
    );
    assert_eq!(
        frame_target((0.0, 0.0), 2.0, None, (2240, 1440)),
        (2240, 1440)
    );
    assert_eq!(
        frame_target((600.0, 400.0), 2.0, Some((1920, 1080)), (2240, 1440)),
        (1200, 800)
    );
}

#[test]
fn a_still_is_decoded_no_larger_than_the_window_uploads() {
    // `ImageCx::upload` takes sides up to 2048 px; past that the sheet stays empty.
    let (w, h) = DECODE_PX;
    assert!(w <= 2048 && h <= 2048, "{w}×{h}");
}
