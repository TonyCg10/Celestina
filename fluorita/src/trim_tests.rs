// language-contract: allow-non-english (tests cite the trim's copy)
//! The video trim's tests: its track, handles, clocks, playback of the span,
//! saving and closing, over the model and its views; no ffmpeg runs.

use std::{path::PathBuf, time::Duration, time::Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::{PixmapId, Theme};
use celestina_ui::{Key, KeyMods, ListKey, Tree, View};
use fluorita_core::trim::{SourceFacts, MIN_SPAN};
use fluorita_core::PlaybackRequest;
use fluorita_core::SaveChoice;
use fluorita_engine::frame::Rgba;

use crate::{
    edit::tools::Control,
    trim::{
        track::{Geometry, STILLS},
        Ask, Handle, Trim,
    },
    trim_copy as words,
};

const WINDOW: (f32, f32) = (1280.0, 800.0);

fn surface_view(build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: WINDOW,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

fn trim_of(name: &str, length: u64) -> Trim {
    let mut trim = Trim::new(1, PathBuf::from(format!("/films/{name}")));
    trim.set_length(secs(length));
    trim
}

fn stills(count: usize) -> Vec<Rgba> {
    (0..count)
        .map(|_| Rgba {
            width: 2,
            height: 2,
            pixels: vec![0; 16],
        })
        .collect()
}

fn shown(trim: &mut Trim) {
    let mut next = 0;
    trim.upload(|_, size| {
        next += 1;
        Some(celestina_app::controls::ImageHandle {
            id: PixmapId(next),
            size,
        })
    });
}

fn view_of(trim: &Trim) -> View {
    surface_view(|cx| trim.view(cx, None))
}

fn view_text(trim: &Trim) -> String {
    format!("{:?}", view_of(trim))
}

fn has(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|child| has(child, key))
}

#[test]
fn trim_track_shows_twelve_stills() {
    let mut trim = trim_of("a.mp4", 60);
    trim.stills_ready(Ok(stills(STILLS)));
    shown(&mut trim);
    let view = view_of(&trim);
    for index in 0..STILLS {
        assert!(
            has(&view, Key::indexed("fluorita-trim-still", index as u64)),
            "still {index} is on the track"
        );
    }
    assert!(!has(
        &view,
        Key::indexed("fluorita-trim-still", STILLS as u64)
    ));
}

#[test]
fn outside_span_is_dimmed() -> Result<(), Box<dyn std::error::Error>> {
    let geometry = Geometry::new(1000.0, secs(100));
    let (left, right) = geometry.dims(secs(25), secs(75));
    let left = left.ok_or("the part before the start is dimmed")?;
    let right = right.ok_or("the part after the end is dimmed")?;
    assert!((left.x - geometry.x_of(Duration::ZERO)).abs() < 0.01);
    assert!((left.x + left.w - geometry.x_of(secs(25))).abs() < 0.01);
    assert!((right.x - geometry.x_of(secs(75))).abs() < 0.01);
    assert!((right.x + right.w - geometry.x_of(secs(100))).abs() < 0.01);
    assert_eq!(geometry.dims(Duration::ZERO, secs(100)), (None, None));
    assert!((crate::trim::track::DIM - 0.45).abs() < f32::EPSILON);
    let mut trim = trim_of("a.mp4", 100);
    trim.move_handle(Handle::Start, secs(25));
    let view = view_of(&trim);
    assert!(has(&view, Key::named("fluorita-trim-dim-before")));
    assert!(!has(&view, Key::named("fluorita-trim-dim-after")));
    Ok(())
}

#[test]
fn handles_move_by_frame_and_shift_second() {
    let mut trim = trim_of("a.mp4", 60);
    let frame = SourceFacts::parse("codec_type=video|avg_frame_rate=25/1\n");
    trim.described(frame);
    let step = Duration::from_millis(40);
    trim.key(Handle::End, ListKey::Left, KeyMods::default());
    assert_eq!(trim.end(), secs(60) - step);
    trim.key(Handle::End, ListKey::Down, KeyMods::default());
    assert_eq!(trim.end(), secs(60) - step * 2);
    trim.key(Handle::Start, ListKey::Right, KeyMods::default());
    assert_eq!(trim.start(), step);
    let shift = KeyMods {
        shift: true,
        ctrl: false,
    };
    trim.key(Handle::Start, ListKey::Right, shift);
    assert_eq!(trim.start(), step + secs(1));
    trim.key(Handle::Start, ListKey::Home, KeyMods::default());
    assert_eq!(trim.start(), Duration::ZERO);
    trim.key(Handle::End, ListKey::End, KeyMods::default());
    assert_eq!(trim.end(), secs(60));
    // The handles never cross: the span keeps at least one frame.
    trim.move_handle(Handle::Start, secs(120));
    assert_eq!(trim.start(), secs(60) - step);
    trim.move_handle(Handle::End, Duration::ZERO);
    assert_eq!(trim.end(), trim.start() + step);
    assert!(trim.span().is_ok());
    assert!(MIN_SPAN > Duration::ZERO);
}

#[test]
fn clocks_use_m_ss_comma_mmm() {
    assert_eq!(words::clock(Duration::from_millis(5250)), "0:05,250");
    assert_eq!(words::clock(Duration::from_millis(72_500)), "1:12,500");
    assert_eq!(words::clock(Duration::ZERO), "0:00,000");
    assert_eq!(words::clock(secs(3600)), "60:00,000");
    assert_eq!(
        words::kept(Duration::from_millis(12_500)),
        "Se conserva 0:12,500 · Vídeo nuevo"
    );
    let mut trim = trim_of("a.mp4", 60);
    trim.move_handle(Handle::Start, Duration::from_millis(5250));
    let text = view_text(&trim);
    assert!(text.contains("0:05,250"), "{text}");
    assert!(text.contains("Inicio") && text.contains("Final"));
}

#[test]
fn play_span_stops_at_end() {
    let mut trim = trim_of("a.mp4", 60);
    trim.move_handle(Handle::Start, secs(10));
    trim.move_handle(Handle::End, secs(20));
    // Outside the span, play starts from the start.
    let asks = trim.toggle_play(Some(secs(40)));
    assert_eq!(
        asks,
        vec![
            Ask::Transport(PlaybackRequest::Seek(secs(10))),
            Ask::Transport(PlaybackRequest::Play),
        ]
    );
    assert!(trim.is_playing());
    // Inside it, the playhead follows and nothing is asked.
    assert!(trim.position(secs(15)).is_empty());
    // At the end it pauses and rewinds.
    let asks = trim.position(secs(20));
    assert_eq!(
        asks,
        vec![
            Ask::Transport(PlaybackRequest::Pause),
            Ask::Transport(PlaybackRequest::Seek(secs(10))),
        ]
    );
    assert!(!trim.is_playing());
    // A second press inside the span plays from where it is.
    let asks = trim.toggle_play(Some(secs(12)));
    assert_eq!(asks, vec![Ask::Transport(PlaybackRequest::Play)]);
    let asks = trim.toggle_play(Some(secs(13)));
    assert_eq!(asks, vec![Ask::Transport(PlaybackRequest::Pause)]);
}

#[test]
fn saving_shows_progress_and_cancel() {
    let mut trim = trim_of("a.mp4", 60);
    trim.move_handle(Handle::End, secs(30));
    let asks = trim.press(Control::SaveBoth);
    assert_eq!(asks, vec![Ask::Save(SaveChoice::Copy)]);
    assert!(trim.is_saving());
    trim.progress(0.5);
    let text = view_text(&trim);
    assert!(text.contains("Recortando…"), "{text}");
    let view = view_of(&trim);
    assert!(has(&view, Key::named("fluorita-trim-progress")));
    assert!(has(&view, crate::trim::cancel_key()));
    // The handles are locked while it runs.
    trim.move_handle(Handle::End, secs(10));
    assert_eq!(trim.end(), secs(30));
    assert!(!trim.cancellation().is_cancelled());
    trim.cancel();
    assert!(trim.cancellation().is_cancelled());
    let asks = trim.finished(Err(
        "Recorte cancelado; el original sigue como estaba".to_owned()
    ));
    assert!(!trim.is_saving());
    assert!(asks
        .iter()
        .any(|ask| matches!(ask, Ask::Notice(text, true) if text.contains("cancelado"))));
}

#[test]
fn container_notice_appears_when_qt_did() {
    let mkv = trim_of("a.mkv", 60);
    assert!(mkv.container_notice().contains("MP4"));
    let mp4 = trim_of("a.mp4", 60);
    assert_eq!(mp4.container_notice(), "");
    let mut described = trim_of("a.mp4", 60);
    described.described(SourceFacts::parse(
        "codec_type=video|avg_frame_rate=25/1\ncodec_type=audio\ncodec_type=audio\ncodec_type=subtitle\n",
    ));
    assert!(described
        .container_notice()
        .contains("Se quitan 2 pistas: solo se guardan el vídeo y un audio"));
    assert!(view_text(&described).contains("Se quitan 2 pistas"));
    assert_eq!(
        words::notice(true, 1),
        "Se guardará como MP4 · Se quita 1 pista: solo se guardan el vídeo y un audio"
    );
}

#[test]
fn trim_close_with_changes_asks() {
    let mut trim = trim_of("a.mp4", 60);
    // Untouched, it closes at once.
    assert_eq!(trim.close_requested(), vec![Ask::Close]);
    trim.move_handle(Handle::End, secs(30));
    assert!(trim.is_edited());
    assert!(trim.close_requested().is_empty());
    assert!(trim.is_leaving());
    let modal = surface_view(|cx| {
        trim.modal(cx)
            .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("none")))
    });
    let text = format!("{modal:?}");
    use celestina_app_pieces::copy as dialog_words;
    assert!(text.contains(dialog_words::UNSAVED_TITLE));
    assert!(text.contains(&dialog_words::unsaved_body("a.mp4")));
    assert!(text.contains(dialog_words::DISCARD) && text.contains(dialog_words::CANCEL));
    assert!(text.contains("Guardar solo la editada") && text.contains("Guardar ambas"));
    // Escape keeps trimming; Discard closes.
    assert!(!trim.escape().contains(&Ask::Close));
    assert!(!trim.is_leaving());
    // So does the question's own cancel.
    trim.close_requested();
    assert_eq!(trim.press(Control::Stay), vec![Ask::FocusRoom]);
    assert!(!trim.is_leaving());
    trim.close_requested();
    assert_eq!(trim.press(Control::Discard), vec![Ask::Close]);
    // The question's save runs the save.
    let mut again = trim_of("a.mp4", 60);
    again.move_handle(Handle::End, secs(30));
    again.close_requested();
    assert_eq!(
        again.press(Control::SaveEdited),
        vec![Ask::Save(SaveChoice::Replace)]
    );
}

#[derive(Default)]
struct Windows {
    opened: Vec<celestina_app_kit::window::SecondWindowSpec>,
    closed: Vec<celestina_app_kit::window::WindowId>,
    notices: Vec<(String, bool)>,
}

impl crate::edit::desk::Desk for Windows {
    fn open(
        &mut self,
        spec: celestina_app_kit::window::SecondWindowSpec,
    ) -> celestina_app_kit::window::WindowId {
        self.opened.push(spec);
        celestina_app_kit::window::WindowId(self.opened.len() as u64)
    }
    fn raise(&mut self, _id: celestina_app_kit::window::WindowId) {}
    fn close(&mut self, id: celestina_app_kit::window::WindowId) {
        self.closed.push(id);
    }
    fn focus(&mut self, _key: Key) {}
    fn notice(&mut self, text: String, error: bool) {
        self.notices.push((text, error));
    }
    fn start_drag(&mut self, _key: Key, _bytes: Vec<u8>) -> bool {
        false
    }
}

fn pointer(phase: celestina_ui::PointerPhase, x: f32) -> celestina_ui::PointerEvent {
    celestina_ui::PointerEvent {
        phase,
        pos: (x, 10.0),
        button: Some(celestina_ui::PointerButton::Left),
        mods: KeyMods::default(),
        clicks: 1,
    }
}

#[test]
fn a_handle_drag_follows_the_pointer_and_seeks() {
    use crate::trim::Target;
    use celestina_ui::PointerPhase::{Drag, Press, Release};
    let mut trim = trim_of("a.mp4", 100);
    view_of(&trim);
    let geometry = Geometry::new(1248.0, secs(100));
    let grab = 5.0;
    trim.pointer(Target::Handle(Handle::End), &pointer(Press, grab));
    // The pointer moves to where 50 s is on the track, holding the handle at
    // `grab` px from its edge.
    let end = geometry.end_handle(secs(100));
    let to = geometry.x_of(secs(50)) - end.x + grab;
    let asks = trim.pointer(Target::Handle(Handle::End), &pointer(Drag, to));
    assert!(
        (trim.end().as_secs_f64() - 50.0).abs() < 0.1,
        "{:?}",
        trim.end()
    );
    assert!(matches!(
        asks.as_slice(),
        [Ask::Transport(PlaybackRequest::Seek(_))]
    ));
    trim.pointer(Target::Handle(Handle::End), &pointer(Release, to));
    // A press on the bare track seeks there.
    let asks = trim.pointer(Target::Track, &pointer(Press, geometry.x_of(secs(10))));
    assert!(matches!(
        asks.as_slice(),
        [Ask::Transport(PlaybackRequest::Seek(at))] if at.as_secs() == 10
    ));
}

#[test]
fn a_film_opens_a_window_with_its_workers_and_closes_with_it() {
    use crate::trim::host::{Trims, Work};
    let mut trims = Trims::default();
    let mut desk = Windows::default();
    let film = PathBuf::from("/films/a.mkv");
    assert_eq!(trims.in_window(&film, &mut desk), Some(true));
    assert_eq!(trims.in_window(&film, &mut desk), Some(false));
    assert_eq!(desk.opened.len(), 1);
    assert!(desk.opened[0].title.contains("a.mkv"));
    let work = trims.take_work();
    assert!(work.iter().any(|w| matches!(w, Work::Describe { .. })));
    assert!(work.iter().any(|w| matches!(w, Work::Stills { .. })));
    assert_eq!(trims.in_window(&PathBuf::from("/x/b.png"), &mut desk), None);
    trims.apply(1, vec![Ask::Close], &mut desk);
    assert!(trims.is_empty());
    assert_eq!(desk.closed.len(), 1);
}

#[test]
fn the_trim_verb_of_a_film_fills_the_stage() {
    let film = PathBuf::from("/films/a.mp4");
    let mut app = crate::app::Fluorita::default();
    app.ask_verb(crate::stage::Verb::Edit(film.clone()));
    assert_eq!(app.trims().main().map(Trim::path), Some(film.as_path()));
    assert_eq!(app.take_stage_verb(), None);
    let view = surface_view(|cx| celestina_app::App::view(&app, cx));
    assert!(has(&view, crate::trim::track_key()));
}

type Opened = std::sync::Arc<std::sync::Mutex<Vec<(u64, PathBuf)>>>;

/// A player slot whose sessions are detached: it only records what opens.
fn fake_player(log: &Opened) -> crate::trim::host::Player {
    let log = std::sync::Arc::clone(log);
    let counter = std::sync::atomic::AtomicU64::new(0);
    crate::player::Slot::new(move |plan| {
        let id = counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut log) = log.lock() {
            log.push((id, plan.path.clone()));
        }
        let (commands, _inbox) = std::sync::mpsc::channel();
        Ok(crate::player::Session::detached(commands))
    })
}

#[test]
fn trim_window_has_its_own_player() {
    use crate::trim::host::Trims;
    let log: Opened = Opened::default();
    let made = std::sync::Arc::clone(&log);
    let mut trims = Trims::with_player(Box::new(move |_id| fake_player(&made)));
    let mut desk = Windows::default();
    let (a, b) = (PathBuf::from("/films/a.mp4"), PathBuf::from("/films/b.mkv"));
    // The main stage's trim has no player of its own: the app's slot plays it.
    assert_eq!(trims.in_main(&a), Some(true));
    assert!(log.lock().map(|l| l.is_empty()).unwrap_or(false));
    // Each window opens its film in a player of its own.
    assert_eq!(trims.in_window(&b, &mut desk), Some(true));
    let opened = log.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(opened, vec![(0, b.clone())]);
    assert!(trims.has_player(Some(celestina_app_kit::window::WindowId(1))));
    assert!(!trims.has_player(None));
    // Closing the window drops the trim and its player.
    trims.window_closed(celestina_app_kit::window::WindowId(1));
    assert!(!trims.has_player(Some(celestina_app_kit::window::WindowId(1))));
    assert!(trims
        .get(Some(celestina_app_kit::window::WindowId(1)))
        .is_none());
}

#[test]
fn edit_flag_on_a_film_opens_the_trim() {
    let film = PathBuf::from("/films/a.mp4");
    let mut app = crate::app::Fluorita::new(Vec::new(), Some(film.clone()));
    assert!(app.starts_hidden());
    let mut desk = Windows::default();
    app.edit_files(std::slice::from_ref(&film), &mut desk);
    assert_eq!(desk.opened.len(), 1);
    let window = celestina_app_kit::window::WindowId(1);
    assert_eq!(
        app.trims().get(Some(window)).map(Trim::path),
        Some(film.as_path())
    );
    assert!(app.trims().has_player(Some(window)));
    assert!(app.trims().main().is_none());
    // The key the activation hands over for a regular film is accepted.
    let scratch = crate::test_support::Scratch::new("edit-film");
    let real = scratch.write("c.mp4", b"x");
    let key = celestina_core::pathkey::encode(&real);
    assert_eq!(crate::activation::edit_target(&key).ok(), Some(real));
}
