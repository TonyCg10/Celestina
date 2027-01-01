// language-contract: allow-non-english (tests cite the window copy)
//! Viewer and player tests: stage rules, the player slot over fake sessions,
//! glance clock, stream menu, ambient light. No user file, no real session.

use std::{
    cell::RefCell,
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use celestina_app::{controls::ImageHandle, worker::Delivery, Rect, UiEvent};
use celestina_paint::PixmapId;
use celestina_ui::ListKey;
use celestina_ui::{PointerButton, PointerEvent, PointerPhase};
use fluorita_core::{
    Continuation, EngineReport, MediaKind, PlaybackRequest, PlaybackState, ReportKind, Stream,
    StreamKind,
};
use fluorita_engine::{
    backend::{ArtworkJob, EngineSession, FrameStats, RenderHandle, VideoOutput},
    AudioOutput, EngineError, EngineResult, MediaEngine, ProbeBudget, ProbeReport, SessionCommand,
    SessionRequest, SessionSnapshot,
};

use crate::{
    app::Fluorita,
    copy, glance,
    glance::Glance,
    player::{self, Plan, PlayerEvent, Purpose, Session, Slot},
    stage::{self, Ask, Entry, Light, Look, Opening, Stage, TrackLine},
    streams::{self, Offer},
};

const VIEW: (f32, f32) = (960.0, 592.0);

fn entry(path: &str, kind: MediaKind) -> Entry {
    Entry {
        path: PathBuf::from(path),
        name: path.rsplit('/').next().unwrap_or(path).to_owned(),
        kind,
        available: true,
        track: None,
    }
}

fn cell() -> Rect {
    Rect {
        x: 200.0,
        y: 120.0,
        w: 170.0,
        h: 170.0,
    }
}

/// After the grow and the backdrop's fade in.
const SETTLED: Duration = Duration::from_millis(240);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Opens the stage with the poster of its first item already uploaded, so
/// the reveal begins at `now`.
fn open(items: Vec<Entry>, index: usize, now: Instant) -> (Stage, Vec<Ask>) {
    let (mut stage, asks) = Stage::open(
        Opening {
            items,
            index,
            cell: Some(cell()),
            view: VIEW,
            scale: 1.0,
        },
        now,
        false,
        ladder(),
    );
    let poster = Light {
        rgba: vec![0; 16],
        size: (2, 2),
    };
    stage.previewed(index, poster.clone(), poster);
    stage.upload(|_, size| {
        Some(ImageHandle {
            id: PixmapId(1),
            size,
        })
    });
    (stage, asks)
}

fn snapshot(state: PlaybackState, position: u64, pending: bool) -> SessionSnapshot {
    SessionSnapshot {
        state,
        position: Some(Duration::from_secs(position)),
        duration: Some(Duration::from_secs(120)),
        volume: Some(0.5),
        pending,
        error: None,
        streams: Vec::new(),
        audio: None,
        subtitle: None,
        speed: 1.0,
    }
}

#[test]
fn opening_grows_from_the_cell_and_then_the_backdrop_fades_in() {
    let now = Instant::now();
    let (stage, asks) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);

    assert_eq!(stage.revealed(now).grow, 0.0);
    assert_eq!(stage.revealed(now + ms(120)).grow, 1.0);
    assert_eq!(stage.revealed(now + ms(120)).backdrop, 0.0);
    assert_eq!(stage.revealed(now + SETTLED).backdrop, 1.0);
    assert!(
        stage.wake_in(now + ms(50)).is_some(),
        "frames while it moves"
    );
    assert!(
        asks.iter().any(|ask| matches!(ask, Ask::Decode { .. })),
        "{asks:?}"
    );
    assert!(
        asks.iter()
            .any(|ask| matches!(ask, Ask::Preview { item: 0, .. })),
        "{asks:?}"
    );

    let (mut reduced, _) = Stage::open(
        Opening {
            items: vec![entry("/m/a.jpg", MediaKind::Image)],
            index: 0,
            cell: Some(cell()),
            view: VIEW,
            scale: 1.0,
        },
        now,
        true,
        ladder(),
    );
    reduced.tick(now + ms(250));
    assert_eq!(
        reduced.revealed(now + ms(250)).grow,
        1.0,
        "reduced motion: no grow"
    );
    assert_eq!(reduced.revealed(now + ms(320)).backdrop, 1.0);
}

#[test]
fn the_reveal_waits_for_the_first_picture_but_not_for_ever() {
    let now = Instant::now();
    let opening = || Opening {
        items: vec![entry("/m/a.jpg", MediaKind::Image)],
        index: 0,
        cell: Some(cell()),
        view: VIEW,
        scale: 1.0,
    };
    let (mut stage, _) = Stage::open(opening(), now, false, ladder());
    assert_eq!(
        stage.revealed(now + ms(100)).grow,
        0.0,
        "nothing yet to grow"
    );
    assert!(stage.wake_in(now + ms(100)).is_some());
    stage.tick(now + ms(100));
    let poster = Light {
        rgba: vec![0; 16],
        size: (2, 2),
    };
    assert!(stage.previewed(0, poster.clone(), poster));
    stage.upload(|_, size| {
        Some(ImageHandle {
            id: PixmapId(1),
            size,
        })
    });
    // It began when the poster could show, at the last frame's time.
    assert_eq!(stage.revealed(now + ms(100)).grow, 0.0);
    assert!(stage.revealed(now + ms(220)).grow > 0.0);

    let (mut slow, _) = Stage::open(opening(), now, false, ladder());
    slow.tick(now + ms(250));
    assert!(
        slow.revealed(now + ms(370)).grow > 0.0,
        "no poster: it opens anyway"
    );
}

#[test]
fn escape_takes_the_backdrop_away_and_shrinks_back_to_the_cell() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    let settled = now + SETTLED;
    assert!(stage.tick(settled).is_empty());

    stage.escape(settled);

    assert!(stage.closing());
    assert_eq!(stage.revealed(settled).grow, 1.0);
    assert_eq!(stage.revealed(settled + ms(90)).backdrop, 0.0);
    assert_eq!(
        stage.revealed(settled + ms(90)).grow,
        1.0,
        "the shrink waits"
    );
    assert_eq!(stage.revealed(settled + ms(210)).grow, 0.0);
    assert!(stage.tick(settled + ms(209)).is_empty());
    assert_eq!(stage.tick(settled + ms(210)), vec![Ask::Closed]);
}

#[test]
fn escape_with_the_cell_out_of_sight_fades_the_picture_where_it_stands() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    let settled = now + SETTLED;
    let area = Rect {
        x: 0.0,
        y: 0.0,
        w: VIEW.0,
        h: 100.0,
    };
    // The cell sits (170 px tall) below the 100 px the grid shows.
    stage.set_cell(Some(cell()), area);

    stage.escape(settled);

    assert_eq!(stage.revealed(settled + ms(90)).picture, 1.0);
    let mid = stage.revealed(settled + ms(135));
    assert!(mid.picture > 0.0 && mid.picture < 1.0 && mid.grow == 1.0);
    assert_eq!(stage.tick(settled + ms(180)), vec![Ask::Closed]);
}

#[test]
fn the_previews_of_the_item_and_its_neighbours_are_asked_once() {
    let now = Instant::now();
    let items = (0..4)
        .map(|i| entry(&format!("/m/{i}.jpg"), MediaKind::Image))
        .collect();
    let (mut stage, asks) = open(items, 1, now);
    let previews = |asks: &[Ask]| -> Vec<usize> {
        asks.iter()
            .filter_map(|ask| match ask {
                Ask::Preview { item, .. } => Some(*item),
                _ => None,
            })
            .collect()
    };
    assert_eq!(previews(&asks)[0], 1, "the item first");
    let mut opened = previews(&asks);
    opened.sort_unstable();
    assert_eq!(opened, [0, 1, 2]);
    let asks = stage.key(ListKey::Right, now + SETTLED);
    assert_eq!(previews(&asks), [3], "the others were asked");
    let poster = Light {
        rgba: vec![0; 16],
        size: (2, 2),
    };
    assert!(stage.previewed(3, poster.clone(), poster.clone()));
    assert!(!stage.previewed(9, poster.clone(), poster));
}

#[test]
fn stepping_slides_one_item_and_holds_the_one_left_until_it_is_gone() {
    let now = Instant::now();
    let items = (0..3)
        .map(|i| entry(&format!("/m/{i}.jpg"), MediaKind::Image))
        .collect();
    let (mut stage, _) = open(items, 0, now);
    let at = now + SETTLED;
    stage.key(ListKey::Right, at);
    assert_eq!(stage.index(), 1);
    assert_eq!(stage.position(at), 0.0);
    let mid = stage.position(at + ms(100));
    assert!(mid > 0.0 && mid < 1.0, "{mid}");
    assert_eq!(stage.position(at + ms(240)), 1.0);
    assert!(stage.wake_in(at + ms(100)).is_some());
    // The first tick after it landed lets the old picture go.
    stage.tick(at + ms(250));
    assert!(stage
        .wake_in(at + ms(251))
        .is_none_or(|d| d > Duration::ZERO));
    // A close in the middle of a slide is refused to move on.
    stage.escape(at + ms(300));
    assert!(stage.key(ListKey::Right, at + ms(310)).is_empty());
    assert_eq!(stage.index(), 1);
}

#[test]
fn arrows_step_stills_and_seek_films() {
    let now = Instant::now();
    let items = vec![
        entry("/m/a.jpg", MediaKind::Image),
        entry("/m/b.png", MediaKind::Image),
        entry("/m/c.mkv", MediaKind::Video),
    ];
    let (mut stage, _) = open(items, 0, now);
    let grown = now + SETTLED;

    assert!(stage.key(ListKey::Left, grown).is_empty(), "no wrap");
    let asks = stage.key(ListKey::Right, grown);
    assert_eq!(stage.index(), 1);
    assert!(
        asks.iter()
            .any(|ask| matches!(ask, Ask::Decode { path, .. } if path == Path::new("/m/b.png"))),
        "{asks:?}"
    );
    assert_eq!(
        stage.revealed(grown).grow,
        1.0,
        "stepping does not grow again"
    );

    let asks = stage.key(ListKey::Right, grown);
    assert_eq!(stage.index(), 2);
    assert!(asks.contains(&Ask::Play {
        path: PathBuf::from("/m/c.mkv"),
        kind: MediaKind::Video,
    }));
    stage.apply(&snapshot(PlaybackState::Playing, 20, false));

    assert_eq!(
        stage.key(ListKey::Left, grown),
        vec![Ask::Transport(PlaybackRequest::Seek(Duration::from_secs(
            15
        )))]
    );
    stage.apply(&snapshot(PlaybackState::Playing, 15, false));
    stage.apply(&snapshot(PlaybackState::Playing, 20, false));
    assert_eq!(
        stage.key(ListKey::Right, grown),
        vec![Ask::Transport(PlaybackRequest::Seek(Duration::from_secs(
            25
        )))]
    );
    assert_eq!(stage.index(), 2, "a film's arrows seek, never step");
    assert_eq!(
        stage.key(ListKey::Up, grown),
        vec![Ask::Transport(PlaybackRequest::SetVolume(0.55))]
    );
}

#[test]
fn four_and_six_step_from_a_film_and_the_strip_stays_full() {
    let now = Instant::now();
    let items = vec![
        entry("/m/a.mkv", MediaKind::Video),
        entry("/m/b.mkv", MediaKind::Video),
    ];
    let (mut stage, _) = open(items, 0, now);
    let grown = now + SETTLED;
    stage.turn(1, grown);
    assert_eq!(stage.index(), 1);
    stage.turn(-1, grown);
    assert_eq!(stage.index(), 0);

    let photos = (0..30)
        .map(|n| entry(&format!("/m/{n}.png"), MediaKind::Image))
        .collect();
    let (mut stage, _) = open(photos, 0, now);
    for _ in 0..3 {
        assert_eq!(
            stage.wanted().len(),
            2 * stage::STRIP_REACH + 2,
            "full strip and the item"
        );
        stage.turn(1, grown);
    }
}

fn film_at(position: u64) -> (Stage, Instant) {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/c.mkv", MediaKind::Video)], 0, now);
    stage.apply(&snapshot(PlaybackState::Playing, position, false));
    (stage, now + SETTLED)
}

fn seek_to(asks: &[Ask]) -> Option<Duration> {
    asks.iter().find_map(|ask| match ask {
        Ask::Transport(PlaybackRequest::Seek(at)) => Some(*at),
        _ => None,
    })
}

#[test]
fn arrows_in_a_row_seek_from_the_pending_target() {
    let (mut stage, grown) = film_at(20);
    assert_eq!(
        seek_to(&stage.key(ListKey::Right, grown)),
        Some(Duration::from_secs(25))
    );
    assert_eq!(
        seek_to(&stage.key(ListKey::Right, grown)),
        Some(Duration::from_secs(30))
    );
    assert_eq!(
        seek_to(&stage.key(ListKey::Left, grown)),
        Some(Duration::from_secs(25))
    );
}

#[test]
fn pending_seek_survives_a_stale_snapshot() {
    let (mut stage, grown) = film_at(20);
    stage.key(ListKey::Right, grown);
    // A report emitted before the engine read the seek: old position, not
    // pending.
    stage.apply(&snapshot(PlaybackState::Playing, 20, false));
    assert_eq!(
        seek_to(&stage.key(ListKey::Right, grown)),
        Some(Duration::from_secs(30)),
        "the target is still 25"
    );
    // The confirmation at the target ends it.
    stage.apply(&snapshot(PlaybackState::Playing, 30, false));
    assert_eq!(
        seek_to(&stage.key(ListKey::Right, grown)),
        Some(Duration::from_secs(35))
    );
}

#[test]
fn pending_seek_clears_when_the_engine_lands_elsewhere() {
    let (mut stage, grown) = film_at(20);
    stage.key(ListKey::Right, grown);
    // The engine takes the seek, then lands 10 s past the target.
    stage.apply(&snapshot(PlaybackState::Paused, 20, true));
    stage.apply(&snapshot(PlaybackState::Paused, 40, false));
    assert_eq!(
        seek_to(&stage.key(ListKey::Right, grown)),
        Some(Duration::from_secs(45)),
        "the next step counts from where it landed"
    );
}

#[test]
fn chrome_hides_after_idle_except_paused() {
    let now = Instant::now();
    let (mut still, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    still.poke(now);
    assert!(still.chrome_visible(now + stage::IDLE - Duration::from_millis(1)));
    assert!(!still.chrome_visible(now + stage::IDLE));
    still.poke(now + stage::IDLE);
    assert!(
        still.chrome_visible(now + stage::IDLE),
        "motion brings it back"
    );

    let (mut film, _) = open(vec![entry("/m/c.mkv", MediaKind::Video)], 0, now);
    film.apply(&snapshot(PlaybackState::Paused, 3, false));
    film.poke(now);
    assert!(film.chrome_visible(now + stage::IDLE * 4), "paused: pinned");
    film.apply(&snapshot(PlaybackState::Playing, 3, false));
    assert!(!film.chrome_visible(now + stage::IDLE * 4));
}

#[test]
fn zoom_resharpens_after_250ms() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    let first = stage.decode_ticket();
    let picture = celestina_image::Decoded {
        rgba: vec![0; 4],
        width: 1,
        height: 1,
        source_px: (4000, 3000),
    };
    assert!(stage.decoded(first, Ok(picture)));

    // Fifteen notches of 1.15 are past 8: the level stops there.
    stage.zoom_wheel(15.0, (480.0, 296.0));
    let changed = stage.zoom_changed_at().unwrap_or(now);

    assert!(
        stage
            .tick(changed + Duration::from_millis(249))
            .iter()
            .all(|ask| !matches!(ask, Ask::Decode { .. })),
        "not before the zoom settles"
    );
    let asks = stage.tick(changed + Duration::from_millis(250));
    let decode = asks.iter().find_map(|ask| match ask {
        Ask::Decode { max_px, .. } => Some(*max_px),
        _ => None,
    });
    assert_eq!(decode, Some((960 * 4, 592 * 4)), "decode factor caps at 4");
    assert!(
        stage
            .tick(changed + Duration::from_millis(600))
            .iter()
            .all(|ask| !matches!(ask, Ask::Decode { .. })),
        "asked once"
    );
}

#[test]
fn a_sharper_decode_never_asks_past_the_decoder_area() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    let first = stage.decode_ticket();
    let picture = celestina_image::Decoded {
        rgba: vec![0; 4],
        width: 1,
        height: 1,
        source_px: (6000, 4000),
    };
    assert!(stage.decoded(first, Ok(picture)));
    // A 2560 x 1440 window at factor 4 is 10240 x 5760: over an 8K buffer.
    stage.resize((2560.0, 1440.0), 1.0);
    stage.zoom_wheel(15.0, (1280.0, 720.0));
    let changed = stage.zoom_changed_at().unwrap_or(now);
    let asks = stage.tick(changed + Duration::from_millis(250));
    let decode = asks.iter().find_map(|ask| match ask {
        Ask::Decode { max_px, .. } => Some(*max_px),
        _ => None,
    });
    let Some((width, height)) = decode else {
        unreachable!("a sharper decode is asked");
    };
    assert!(
        u64::from(width) * u64::from(height) <= celestina_image::MAX_TARGET_PIXELS,
        "{width}x{height}"
    );
    assert!(width <= celestina_image::MAX_TARGET_DIMENSION);
    let ratio = f64::from(width) / f64::from(height);
    assert!(
        (ratio - 2560.0 / 1440.0).abs() < 0.01,
        "aspect kept: {ratio}"
    );
}

#[test]
fn glance_starts_after_700ms_and_is_silent() {
    let now = Instant::now();
    let mut glance = Glance::default();
    glance.hover(Some(PathBuf::from("/m/c.mkv")), now);

    assert_eq!(
        glance.tick(now + glance::DELAY - Duration::from_millis(1)),
        None
    );
    assert_eq!(
        glance.tick(now + glance::DELAY),
        Some(PathBuf::from("/m/c.mkv"))
    );
    assert_eq!(glance.tick(now + glance::DELAY * 2), None, "started once");

    let shaped = glance::shape(SessionRequest::new(
        PathBuf::from("/m/c.mkv"),
        celestina_core::Generation::default(),
    ));
    assert_eq!(shaped.audio_output, AudioOutput::Silent);
    assert!(shaped.looping);
    assert!(!shaped.hardware_decoding);
}

#[test]
fn scrolling_stops_the_glance() {
    let now = Instant::now();
    let mut app = Fluorita::default();
    app.glance_mut().hover(Some(PathBuf::from("/m/c.mkv")), now);

    app.react(
        &UiEvent::Scroll(crate::gallery::grid_key(), 0.0, 40.0),
        false,
    );

    assert_eq!(app.glance_mut().tick(now + glance::DELAY), None);
}

/// A surface that writes its drop into the shared log.
struct Surface {
    client: u32,
    log: Rc<RefCell<Vec<String>>>,
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.log.borrow_mut().push(format!("drop {}", self.client));
    }
}

type Inboxes = Rc<RefCell<Vec<Receiver<SessionCommand>>>>;

fn fake_slot(log: &Rc<RefCell<Vec<String>>>) -> (Slot<u32, Surface>, Inboxes) {
    let inboxes: Inboxes = Rc::default();
    let (spawn_log, spawn_inboxes) = (Rc::clone(log), Rc::clone(&inboxes));
    let slot = Slot::new(move |plan: &Plan| -> io::Result<Session> {
        spawn_log
            .borrow_mut()
            .push(format!("spawn {}", plan.generation));
        let (commands, inbox) = mpsc::channel();
        spawn_inboxes.borrow_mut().push(inbox);
        Ok(Session::detached(commands))
    });
    (slot, inboxes)
}

fn sent(inboxes: &Inboxes, index: usize) -> Vec<SessionCommand> {
    inboxes
        .borrow()
        .get(index)
        .map(|inbox| inbox.try_iter().collect())
        .unwrap_or_default()
}

#[test]
fn one_player_per_window() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let (mut slot, inboxes) = fake_slot(&log);

    slot.open(Purpose::Stage, Path::new("/m/c.mkv"), MediaKind::Video);
    let first = slot.generation();
    slot.on_event(PlayerEvent::Client {
        generation: first,
        client: 1,
    });
    let attach_log = Rc::clone(&log);
    slot.video_step(|client| {
        Ok(Surface {
            client,
            log: Rc::clone(&attach_log),
        })
    });
    assert_eq!(sent(&inboxes, 0), vec![SessionCommand::Start]);

    // The glance asks for the slot: the stage's picture goes first, its
    // session stops on the next video step, and only then the glance starts.
    slot.open(Purpose::Glance, Path::new("/m/d.mkv"), MediaKind::Video);
    assert_eq!(*log.borrow(), vec!["spawn 1", "drop 1"]);
    assert!(sent(&inboxes, 0).is_empty(), "the stop waits for the frame");
    assert!(slot.needs_frame());

    slot.video_step(|_| Err(String::new()));
    assert_eq!(sent(&inboxes, 0), vec![SessionCommand::Stop]);
    assert_eq!(*log.borrow(), vec!["spawn 1", "drop 1", "spawn 2"]);
    assert_eq!(slot.purpose(), Some(Purpose::Glance));

    // What the first session says now belongs to nobody.
    assert!(slot
        .on_event(PlayerEvent::Failed {
            generation: first,
            message: "late".to_owned(),
        })
        .is_none());
}

/// The engine of the slot's real session thread: a session that reports
/// `Paused` once it starts and `Playing` once asked to play.
struct Engine;

struct FakeSession {
    generation: celestina_core::Generation,
    reports: Arc<Mutex<Vec<ReportKind>>>,
}

impl MediaEngine for Engine {
    fn probe(
        &self,
        _path: &Path,
        _budget: ProbeBudget,
        _cancellation: &celestina_core::CancellationToken,
    ) -> EngineResult<ProbeReport> {
        Err(EngineError::Cancelled)
    }

    fn publish_artwork(&self, _request: &ArtworkJob) -> EngineResult<PathBuf> {
        Err(EngineError::Cancelled)
    }

    fn open_session(&self, request: SessionRequest) -> EngineResult<Box<dyn EngineSession>> {
        assert_eq!(request.video_output, VideoOutput::None, "sound only");
        Ok(Box::new(FakeSession {
            generation: request.generation,
            reports: Arc::new(Mutex::new(vec![ReportKind::State(PlaybackState::Paused)])),
        }))
    }
}

impl EngineSession for FakeSession {
    fn generation(&self) -> celestina_core::Generation {
        self.generation
    }

    fn request(&mut self, request: PlaybackRequest) -> EngineResult<()> {
        if request == PlaybackRequest::Play {
            if let Ok(mut reports) = self.reports.lock() {
                reports.push(ReportKind::State(PlaybackState::Playing));
            }
        }
        Ok(())
    }

    fn poll(&mut self, timeout: Duration) -> Option<EngineReport> {
        let next = self
            .reports
            .lock()
            .ok()
            .and_then(|mut reports| (!reports.is_empty()).then(|| reports.remove(0)));
        if next.is_none() {
            std::thread::sleep(timeout.min(Duration::from_millis(2)));
        }
        next.map(|kind| EngineReport {
            generation: self.generation,
            kind,
        })
    }

    fn start(&mut self) -> EngineResult<()> {
        Ok(())
    }

    fn frame_stats(&self) -> FrameStats {
        FrameStats::default()
    }

    fn render_handle(&self) -> Option<RenderHandle> {
        None
    }

    fn close(&mut self) {}
}

/// The next event the session thread posts, within a bound.
fn next_event(
    events: &Receiver<PlayerEvent<fluorita_engine::Client>>,
) -> Option<PlayerEvent<fluorita_engine::Client>> {
    events.recv_timeout(Duration::from_secs(5)).ok()
}

#[test]
fn play_shows_only_after_engine_confirms() {
    let now = Instant::now();
    let track = Entry {
        track: Some(TrackLine {
            title: "Uno".to_owned(),
            artist: "Ana".to_owned(),
            album: "Disco".to_owned(),
        }),
        ..entry("/m/uno.flac", MediaKind::Audio)
    };
    let (mut stage, _) = open(vec![track], 0, now);
    let (deliver, events) = mpsc::channel();
    let mut slot: Slot<fluorita_engine::Client, Surface> =
        Slot::with_engine(Arc::new(Engine), Arc::default(), move || {
            let sender = deliver.clone();
            let post: Delivery<PlayerEvent<fluorita_engine::Client>> =
                Box::new(move |event| sender.send(event).is_ok());
            Some(post)
        });
    slot.open(Purpose::Stage, Path::new("/m/uno.flac"), MediaKind::Audio);

    let paused = next_event(&events).and_then(|event| slot.on_event(event));
    if let Some(player::Accepted::Snapshot(snapshot)) = &paused {
        stage.apply(snapshot);
    }
    assert!(paused.is_some());
    assert!(!stage.transport().map(|t| t.playing).unwrap_or(true));

    let asks = stage.play_pause();
    assert_eq!(asks, vec![Ask::Transport(PlaybackRequest::Play)]);
    for ask in asks {
        if let Ask::Transport(request) = ask {
            slot.send(request);
        }
    }
    assert!(
        !stage.transport().map(|t| t.playing).unwrap_or(true),
        "asked, not confirmed"
    );

    let playing = next_event(&events).and_then(|event| slot.on_event(event));
    if let Some(player::Accepted::Snapshot(snapshot)) = &playing {
        stage.apply(snapshot);
    }
    assert!(stage.transport().map(|t| t.playing).unwrap_or(false));
    slot.close();
}

#[test]
fn stream_menu_lists_sections_and_speeds() {
    let streams = [
        Stream::new(1, StreamKind::Audio, "", "spa"),
        Stream::new(2, StreamKind::Audio, "Comentarios", "eng"),
        Stream::new(3, StreamKind::Subtitle, "", ""),
    ];
    let sections = streams::sections(&Offer {
        streams: &streams,
        audio: Some(1),
        subtitle: None,
        timed: true,
        continuation: Continuation::Stop,
        speed: 1.0,
    });
    let titles: Vec<&str> = sections.iter().map(|section| section.title).collect();
    assert_eq!(titles, ["Audio", "Subtítulos", "Al terminar", "Velocidad"]);
    let labels = |index: usize| -> Vec<String> {
        sections[index]
            .rows
            .iter()
            .map(|row| row.label.clone())
            .collect()
    };
    assert_eq!(labels(0), ["spa", "Comentarios · eng"]);
    assert_eq!(labels(1), ["Sin subtítulos", "Pista 1"]);
    assert_eq!(labels(2), ["Detenerse", "Seguir con la carpeta", "Repetir"]);
    assert_eq!(
        labels(3),
        ["0,5×", "0,75×", "Normal", "1,25×", "1,5×", "2×"]
    );
    assert!(sections[1].rows[0].current, "no subtitles is the current");
    assert!(sections[3].rows[2].current);

    // One audio stream is no choice.
    let single = streams::sections(&Offer {
        streams: &streams[..1],
        audio: Some(1),
        subtitle: None,
        timed: true,
        continuation: Continuation::Folder,
        speed: 1.5,
    });
    assert_eq!(single[0].title, "Al terminar");
}

#[test]
fn speeds_use_a_decimal_comma() {
    assert_eq!(streams::speed_label(0.5), "0,5×");
    assert_eq!(streams::speed_label(0.75), "0,75×");
    assert_eq!(streams::speed_label(1.0), copy::SPEED_NORMAL);
    assert_eq!(streams::speed_label(1.25), "1,25×");
    assert_eq!(streams::speed_label(2.0), "2×");
}

#[test]
fn track_opens_with_its_cover() {
    let now = Instant::now();
    let track = Entry {
        track: Some(TrackLine {
            title: "Uno".to_owned(),
            artist: "Ana".to_owned(),
            album: "Disco".to_owned(),
        }),
        ..entry("/m/uno.flac", MediaKind::Audio)
    };
    let (stage, asks) = open(vec![track], 0, now);

    assert_eq!(
        stage.look(),
        Look::Track {
            cover: 240.0,
            title: "Uno".to_owned(),
            line: "Ana · Disco".to_owned(),
        }
    );
    assert!(asks.contains(&Ask::Play {
        path: PathBuf::from("/m/uno.flac"),
        kind: MediaKind::Audio,
    }));
    assert!(asks.iter().any(|ask| matches!(ask, Ask::Preview { .. })));
    assert!(!asks.iter().any(|ask| matches!(ask, Ask::Decode { .. })));

    let mut stage = stage;
    stage.apply(&snapshot(PlaybackState::Playing, 0, false));
    assert_eq!(stage.transport().map(|t| t.frame_button), Some(false));

    let (narrow, _) = Stage::open(
        Opening {
            items: vec![Entry {
                track: None,
                ..entry("/m/dos.flac", MediaKind::Audio)
            }],
            index: 0,
            cell: None,
            view: (420.0, 320.0),
            scale: 1.0,
        },
        now,
        false,
        ladder(),
    );
    assert!(
        matches!(narrow.look(), Look::Track { cover, .. } if (cover - 168.0).abs() < 0.01),
        "at most 40 % of the width"
    );
}

#[test]
fn mpris_uses_the_players_bus_name() {
    assert_eq!(player::MPRIS_NAME, "org.mpris.MediaPlayer2.fluorita");
}

#[test]
fn playback_error_hides_the_transport() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/c.mkv", MediaKind::Video)], 0, now);
    stage.apply(&snapshot(PlaybackState::Playing, 3, false));
    assert!(stage.transport().is_some());

    stage.apply(&SessionSnapshot {
        error: Some("roto".to_owned()),
        ..snapshot(PlaybackState::Failed, 3, false)
    });

    assert!(stage.transport().is_none());
    assert_eq!(stage.error(), Some("roto"));

    let (mut refused, _) = open(vec![entry("/m/c.mkv", MediaKind::Video)], 0, now);
    refused.failed("no arranca".to_owned());
    assert!(refused.transport().is_none());
    assert_eq!(refused.error(), Some("no arranca"));
}

#[test]
fn the_ambient_light_is_a_quarter_blurred_and_dimmed() {
    // Left half white, right half pure red, 64 px square.
    let side = 64u32;
    let mut rgba = Vec::new();
    for _y in 0..side {
        for x in 0..side {
            let px = if x < side / 2 {
                [255, 255, 255, 255]
            } else {
                [255, 0, 0, 255]
            };
            rgba.extend_from_slice(&px);
        }
    }
    let light = stage::ambient_light(&rgba, (side, side), (256, 128));
    assert_eq!(light.size, (64, 32), "a quarter of the view");
    assert_eq!(light.rgba.len(), 64 * 32 * 4);
    let at = |x: usize, y: usize| {
        let i = (y * 64 + x) * 4;
        [light.rgba[i], light.rgba[i + 1], light.rgba[i + 2]]
    };
    // Dimmed: even the white side is at most 70 %.
    assert!(at(2, 16)[0] <= 180, "{:?}", at(2, 16));
    // Desaturated: the red side keeps some green.
    assert!(at(61, 16)[1] > 0, "{:?}", at(61, 16));
    // Blurred: no hard edge in the middle.
    let (left, right) = (at(30, 16), at(33, 16));
    assert!(left[1].abs_diff(right[1]) < 60, "{left:?} {right:?}");
}

#[test]
fn m_mutes_only_from_the_stage() {
    let now = Instant::now();
    let (mut film, _) = open(vec![entry("/m/c.mkv", MediaKind::Video)], 0, now);
    film.apply(&snapshot(PlaybackState::Playing, 3, false));
    assert_eq!(
        film.letter('m', now),
        vec![Ask::Transport(PlaybackRequest::SetVolume(0.0))]
    );
    assert!(film.letter('x', now).is_empty());

    let (mut still, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    assert!(still.letter('m', now).is_empty(), "no transport, no mute");

    // No window shortcut takes a bare M: the search field keeps its letter
    // (the UI hands letters to a focused pointer area only).
    let options = crate::app::window_options(None, false);
    assert!(!options
        .shortcuts
        .iter()
        .any(|s| !s.ctrl && !s.alt && matches!(s.keysym, 0x4d | 0x6d)));
}

#[test]
fn pacing_toggles_and_shows_its_line() {
    use crate::{pacing::Pacing, test_support::Scratch};
    use fluorita_core::Verdict;

    let now = Instant::now();
    let mut pacing = Pacing::default();
    let flag = pacing.flag();
    assert!(pacing.shown().is_none());

    pacing.toggle(now);
    assert!(flag.load(std::sync::atomic::Ordering::Relaxed));
    let shown = pacing.shown();
    assert_eq!(shown.map(|s| s.line), Some("Midiendo…".to_owned()));

    for at in [0u64, 30, 60] {
        pacing.record(
            FrameStats {
                dropped: Some(0),
                delayed: Some(0),
                display_fps: Some(60.0),
                vsync_jitter: Some(0.001),
            },
            now + Duration::from_secs(at),
        );
    }
    let shown = pacing.shown();
    assert!(
        shown
            .as_ref()
            .is_some_and(|s| s.line.starts_with("Estable · 0 perdidos/min")),
        "{:?}",
        shown.map(|s| s.line)
    );
    assert_eq!(pacing.shown().map(|s| s.verdict), Some(Verdict::Smooth));

    let scratch = Scratch::new("pacing");
    pacing.write_report(Some(scratch.path()), Some(Path::new("/m/c.mkv")), 7);
    let report = scratch.path().join("pacing-7.txt");
    assert!(std::fs::read_to_string(&report).is_ok_and(|text| text.contains("verdict\tsmooth")));
    assert_eq!(
        pacing.shown().and_then(|s| s.report),
        Some(report.to_string_lossy().into_owned())
    );
    pacing.write_report(None, None, 8);
    assert_eq!(
        pacing.shown().and_then(|s| s.report),
        Some(copy::NO_REPORT_DIRECTORY.to_owned())
    );

    pacing.toggle(now);
    assert!(!flag.load(std::sync::atomic::Ordering::Relaxed));
    assert!(pacing.shown().is_none(), "off: the overlay goes");
}

fn zoomed_at(
    stage: &Stage,
    surface: &celestina_app::ControlSurface,
    reduced: bool,
    at: Instant,
) -> celestina_app_kit::media::ZoomState {
    let theme = celestina_paint::Theme::dark();
    let tree = celestina_ui::Tree::new(true, &theme);
    let look = celestina_app::SurfaceLook {
        theme: &theme,
        size: VIEW,
        text_scale: 1.0,
        reduced_motion: reduced,
    };
    let mut shown = None;
    surface.build(&look, &tree, at, |cx| {
        shown = Some(stage.shown_zoom(stage.current(), cx));
        celestina_ui::view::col(celestina_ui::Key::named("zoom-probe"))
    });
    shown.unwrap_or_default()
}

#[test]
fn a_new_zoom_level_glides_and_reduced_motion_zooms_at_once() {
    let now = Instant::now();
    let (mut stage, _) = open(vec![entry("/m/a.jpg", MediaKind::Image)], 0, now);
    let picture = celestina_image::Decoded {
        rgba: vec![0; 4],
        width: 1,
        height: 1,
        source_px: (4000, 3000),
    };
    let ticket = stage.decode_ticket();
    assert!(stage.decoded(ticket, Ok(picture)));
    let surface = celestina_app::ControlSurface::new();
    assert_eq!(zoomed_at(&stage, &surface, false, now).level, 1.0);

    stage.zoom_wheel(5.0, (700.0, 200.0));
    let target = zoomed_at(&stage, &surface, false, now);
    assert_eq!(
        target.level, 1.0,
        "the glide starts from where the zoom was"
    );
    let half = zoomed_at(&stage, &surface, false, now + Duration::from_millis(90));
    assert!(
        half.level > 1.0 && half.level < stage.zoom_level(),
        "{}",
        half.level
    );
    let done = zoomed_at(&stage, &surface, false, now + Duration::from_millis(400));
    assert_eq!(done.level, stage.zoom_level());

    let other = celestina_app::ControlSurface::new();
    zoomed_at(&stage, &other, true, now);
    stage.zoom_wheel(5.0, (300.0, 300.0));
    let reduced = zoomed_at(&stage, &other, true, now + Duration::from_millis(1));
    assert_eq!(
        reduced.level,
        stage.zoom_level(),
        "reduced motion zooms at once"
    );
}

/// The default theme's ladder.
fn ladder() -> celestina_ui::MotionMs {
    celestina_paint::Theme::dark().motion
}

#[test]
fn a_double_click_turns_a_film_full_screen_and_escape_leaves_it() {
    let now = Instant::now();
    let press = |clicks| {
        UiEvent::Pointer(
            stage::stage_key(),
            PointerEvent {
                phase: PointerPhase::Press,
                pos: (10.0, 10.0),
                button: Some(PointerButton::Left),
                mods: Default::default(),
                clicks,
            },
        )
    };
    let (film, _) = open(vec![entry("/m/a.mp4", MediaKind::Video)], 0, now);
    assert_eq!(film.fullscreen_ask(&press(1), false), None);
    assert_eq!(film.fullscreen_ask(&press(2), false), Some(true));
    assert_eq!(film.fullscreen_ask(&press(2), true), Some(false));
    assert_eq!(film.fullscreen_ask(&UiEvent::Escape, true), Some(false));
    assert_eq!(film.fullscreen_ask(&UiEvent::Escape, false), None);
    let (photo, _) = open(vec![entry("/m/a.png", MediaKind::Image)], 0, now);
    assert_eq!(photo.fullscreen_ask(&press(2), false), None);
}

#[test]
fn a_narrow_stage_keeps_the_current_frame_in_its_strip() {
    let now = Instant::now();
    let photos = || {
        (0..30)
            .map(|n| entry(&format!("/m/{n}.png"), MediaKind::Image))
            .collect::<Vec<_>>()
    };
    for index in [0, 15, 29] {
        let (mut stage, _) = open(photos(), index, now);
        stage.resize((420.0, 700.0), 1.0);
        // The strip's frames and, once more, the current one's poster.
        let wanted: Vec<u64> = stage.wanted().into_iter().map(|w| w.0).collect();
        assert_eq!(wanted.len(), 5, "{index}: {wanted:?}");
        assert!(
            wanted[..4].contains(&photos()[index].thumb_key()),
            "{index}"
        );
    }
}
