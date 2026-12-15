//! The Audio section against the scripted backend of `cuprita-core`: the
//! page's handlers and the worker's engine run in the test's thread, one
//! `pump` standing for the worker's turn.

use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{ControlSurface, MenuItem, SurfaceLook};
use celestina_paint::{Rect, TextStyle, Theme};
use celestina_ui::{Interaction, Key, Tree, UiEvent, View, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};
use cuprita_core::{
    audio::Audio,
    error::AudioError,
    fake::FakeAudio,
    model::{AudioSnapshot, EndpointKind},
    volume::VOLUME_MAX,
};

use super::{
    profile_key, retry_key, select_key,
    worker::{serve, Change, Command, Connection, Connector, Engine, Watcher},
    Link, Msg, Page, Reaction, Slot, State, FIRST_READ_DEADLINE,
};
use crate::{
    app::{scrolls_page, Cuprita, Message},
    copy,
    fake::Mode,
    section::{Section, SectionView},
    tests::nav,
    worker::{Gate, Workers, MAX_RUNNING},
};

/// How the scripted backend numbers its objects (`cuprita_core::fake::ids`).
fn first_sink(snapshot: &AudioSnapshot) -> u32 {
    snapshot
        .endpoints
        .iter()
        .find(|e| e.kind == EndpointKind::Sink && e.default)
        .map_or(0, |e| e.id)
}

/// What a `Counting` backend was asked.
#[derive(Default)]
struct Calls {
    set_default: AtomicUsize,
    set_volume: AtomicUsize,
}

/// The scripted backend that counts and can be taken down, as PipeWire is
/// when it stops.
struct Probe {
    inner: FakeAudio,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
}

impl Probe {
    fn gone(&self) -> Result<(), AudioError> {
        if self.down.load(Ordering::SeqCst) {
            Err(AudioError::Unavailable)
        } else {
            Ok(())
        }
    }
}

impl Audio for Probe {
    fn snapshot(&mut self) -> Result<AudioSnapshot, AudioError> {
        self.gone()?;
        self.inner.snapshot()
    }
    fn set_default(&mut self, id: u32) -> Result<(), AudioError> {
        self.gone()?;
        self.calls.set_default.fetch_add(1, Ordering::SeqCst);
        self.inner.set_default(id)
    }
    fn set_volume(&mut self, id: u32, volume: f32) -> Result<(), AudioError> {
        self.gone()?;
        self.calls.set_volume.fetch_add(1, Ordering::SeqCst);
        self.inner.set_volume(id, volume)
    }
    fn set_muted(&mut self, id: u32, muted: bool) -> Result<(), AudioError> {
        self.gone()?;
        self.inner.set_muted(id, muted)
    }
    fn set_profile(&mut self, card_id: u32, profile: &str) -> Result<(), AudioError> {
        self.gone()?;
        self.inner.set_profile(card_id, profile)
    }
}

/// A watcher the tests can count: alive until dropped.
struct Guard(Arc<AtomicUsize>);

impl Guard {
    fn new(live: &Arc<AtomicUsize>) -> Guard {
        live.fetch_add(1, Ordering::SeqCst);
        Guard(Arc::clone(live))
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A page, its worker's engine and the channel between them.
struct Bench {
    page: Page,
    engine: Engine,
    inbox: Receiver<Command>,
    calls: Arc<Calls>,
    down: Arc<AtomicBool>,
    connects: Arc<AtomicUsize>,
    /// Watchers alive now.
    watching: Arc<AtomicUsize>,
    /// While set, the watcher cannot start.
    watch_fails: Arc<AtomicBool>,
}

impl Bench {
    /// `fails_to_connect`: the connector refuses while `down` is set, as when
    /// PipeWire is not running at all.
    fn new(fails_to_connect: bool) -> Bench {
        let (commands, inbox) = channel();
        let calls = Arc::new(Calls::default());
        let down = Arc::new(AtomicBool::new(false));
        let connects = Arc::new(AtomicUsize::new(0));
        let watching = Arc::new(AtomicUsize::new(0));
        let watch_fails = Arc::new(AtomicBool::new(false));
        let connect: Connector = {
            let (calls, down, connects) =
                (Arc::clone(&calls), Arc::clone(&down), Arc::clone(&connects));
            let (watching, watch_fails) = (Arc::clone(&watching), Arc::clone(&watch_fails));
            Box::new(move |_wake| {
                connects.fetch_add(1, Ordering::SeqCst);
                if fails_to_connect && down.load(Ordering::SeqCst) {
                    return Err(AudioError::Unavailable);
                }
                Ok(Connection {
                    backend: Box::new(Probe {
                        inner: FakeAudio::scripted(),
                        calls: Arc::clone(&calls),
                        down: Arc::clone(&down),
                    }),
                    watcher: if watch_fails.load(Ordering::SeqCst) {
                        Watcher::Failed(AudioError::Unavailable)
                    } else {
                        Watcher::Running(Box::new(Guard::new(&watching)))
                    },
                })
            })
        };
        let engine = Engine::new(connect, commands.clone(), 1);
        Bench {
            page: Page::linked(Link::new(commands.clone()), 1),
            engine,
            inbox,
            calls,
            down,
            connects,
            watching,
            watch_fails,
        }
    }

    /// The worker's turn: runs what the page sent and gives the answers back.
    /// The failures of changes, which the window shows in notices, come out.
    fn pump(&mut self) -> Vec<AudioError> {
        let batch: Vec<Command> = self.inbox.try_iter().collect();
        if batch.is_empty() {
            return Vec::new();
        }
        let mut failures = Vec::new();
        for msg in self.engine.run(batch) {
            if let Some(error) = self.page.state.apply(msg) {
                failures.push(error);
            }
        }
        failures
    }

    /// The first read, as `shown` asks for it.
    fn load(mut self) -> Bench {
        self.page.send(Command::Refresh);
        self.pump();
        self
    }

    fn slider(&mut self, slot: Slot, level: u8) {
        self.page.handle(&UiEvent::SliderChanged(slot.key(), level));
    }
}

fn measure(text: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
    (7.0 * text.chars().count() as f32, 16.0)
}

/// The page laid out in a 720 by 900 window, with the surface that carries
/// its sliders' keys.
fn laid_out(page: &Page) -> (Tree, ControlSurface) {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let mut tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 900.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    tree.apply(view, Instant::now());
    tree.layout_measured((720.0, 900.0), measure);
    (tree, surface)
}

fn texts(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Text { text, .. } = &view.kind {
        out.push(text.clone());
    }
    for child in &view.children {
        texts(child, out);
    }
}

fn shown_texts(page: &Page) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 900.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    out
}

/// The rectangle of the node keyed `key`; a missing node fails the test.
fn rect_of(tree: &Tree, key: Key) -> Rect {
    let id = tree.node_by_key(key);
    assert!(id.is_some(), "no node keyed {key:?}");
    tree.rect(id.unwrap_or_default())
}

fn key_event(keysym: u32, shift: bool) -> InputEvent {
    InputEvent::Key {
        keysym,
        utf8: None,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        pressed: true,
        serial: 0,
    }
}

const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;
const XKB_KEY_PAGE_UP: u32 = 0xff55;
const XKB_KEY_PAGE_DOWN: u32 = 0xff56;

#[test]
fn loads_two_endpoints_and_two_streams() {
    let bench = Bench::new(false).load();
    let state = bench.page.state();
    assert_eq!(state.endpoints(EndpointKind::Sink).len(), 2);
    assert_eq!(state.endpoints(EndpointKind::Source).len(), 1);
    assert_eq!(state.streams().len(), 2);
    assert!(!state.loading());
    let texts = shown_texts(&bench.page);
    for wanted in [
        copy::OUTPUT,
        copy::INPUT,
        copy::APPLICATIONS,
        copy::PROFILE,
        copy::DEFAULT_DEVICE,
        copy::CARD_PROFILE,
        "Speakers",
        "Music",
        "Browser",
    ] {
        assert!(
            texts
                .iter()
                .any(|t| t.to_uppercase() == wanted.to_uppercase()),
            "{wanted}: {texts:?}"
        );
    }
}

#[test]
fn the_page_says_it_is_reading_until_the_first_answer() {
    let bench = Bench::new(false);
    assert!(bench.page.state().loading());
    let texts = shown_texts(&bench.page);
    assert!(texts.iter().any(|t| t == copy::READING_AUDIO), "{texts:?}");
}

#[test]
fn slider_change_sets_the_volume_through_the_worker() {
    let mut bench = Bench::new(false).load();
    bench.slider(Slot::Sink, 30);
    // The page shows its own edit before the worker answers.
    let shown = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(shown, Some(0.3));
    assert_eq!(bench.calls.set_volume.load(Ordering::SeqCst), 0);
    assert!(bench.pump().is_empty());
    assert_eq!(bench.calls.set_volume.load(Ordering::SeqCst), 1);
    let read = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(read, Some(0.3));
    assert!(bench.page.state.pending.is_empty());
}

#[test]
fn a_burst_of_volumes_reaches_the_backend_as_the_last_one() {
    let mut bench = Bench::new(false).load();
    for level in [31, 35, 40, 44, 50] {
        bench.slider(Slot::Sink, level);
    }
    bench.pump();
    assert_eq!(bench.calls.set_volume.load(Ordering::SeqCst), 1);
    let read = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(read, Some(0.5));
}

#[test]
fn volume_is_capped_as_the_domain_caps_it() {
    let mut bench = Bench::new(false).load();
    // A level past the slider's range, as a forged event could name.
    bench.slider(Slot::Sink, 255);
    let shown = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(shown, Some(VOLUME_MAX));
    bench.pump();
    let read = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(read, Some(VOLUME_MAX));
    // The worker clamps too, whatever reaches it.
    let sink = first_sink(&FakeAudio::scripted().state);
    let mut engine = Engine::new(
        Box::new(|_| {
            Ok(Connection {
                backend: Box::new(FakeAudio::scripted()),
                watcher: Watcher::Absent,
            })
        }),
        channel().0,
        1,
    );
    let out = engine.run(vec![Command::Change {
        seq: 1,
        change: Change::Volume(sink, 9.0),
    }]);
    let volume = out.into_iter().find_map(|m| match m {
        Msg::Loaded { result: Ok(s), .. } => {
            s.endpoints.iter().find(|e| e.id == sink).map(|e| e.volume)
        }
        _ => None,
    });
    assert_eq!(volume, Some(VOLUME_MAX));
}

#[test]
fn an_unanswered_edit_survives_an_older_read() {
    let mut bench = Bench::new(false).load();
    let before = bench.engine.run(vec![Command::Refresh]);
    bench.slider(Slot::Sink, 30);
    // A read that started before the edit arrives after it.
    for msg in before {
        bench.page.state.apply(msg);
    }
    let shown = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(shown, Some(0.3));
    bench.pump();
    assert!(bench.page.state.pending.is_empty());
}

#[test]
fn an_answer_of_another_worker_is_dropped() {
    let mut bench = Bench::new(false).load();
    let stale = Msg::Loaded {
        epoch: 99,
        applied: 0,
        result: Err(AudioError::Unavailable),
        watch: None,
    };
    assert!(bench.page.state.apply(stale).is_none());
    assert!(bench.page.state().error().is_none());
    assert!(!bench.page.state().loading());
}

#[test]
fn mute_toggle_flips_the_stream() {
    let mut bench = Bench::new(false).load();
    let stream = bench.page.state().streams()[0].id;
    let mute = Slot::Stream(stream).mute_key();
    assert_eq!(bench.page.handle(&UiEvent::Click(mute)), Reaction::Yes);
    assert!(bench.page.state().streams()[0].muted);
    bench.pump();
    assert!(bench.page.state().streams()[0].muted);
    // The second one comes from the keyboard.
    bench.page.handle(&UiEvent::Activate(mute));
    bench.pump();
    assert!(!bench.page.state().streams()[0].muted);
    // The other stream was not touched.
    assert!(!bench.page.state().streams()[1].muted);
}

#[test]
fn backend_error_shows_the_error_card_and_a_retry_recovers() {
    let mut bench = Bench::new(false).load();
    bench.down.store(true, Ordering::SeqCst);
    // The watcher, or a shown section, asks for a read: PipeWire does not answer.
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().error(), Some(&AudioError::Unavailable));
    let (tree, _) = laid_out(&bench.page);
    assert!(tree.node_by_key(retry_key()).is_some(), "no retry button");
    let texts = shown_texts(&bench.page);
    assert!(
        texts
            .iter()
            .any(|t| *t == copy::audio_failure(&AudioError::Unavailable).0),
        "{texts:?}"
    );
    assert_eq!(
        bench.page.status().as_deref(),
        Some(copy::AUDIO_UNAVAILABLE_STATUS)
    );
    // PipeWire comes back and the person presses the button.
    bench.down.store(false, Ordering::SeqCst);
    assert_eq!(
        bench.page.handle(&UiEvent::Click(retry_key())),
        Reaction::Yes
    );
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert_eq!(bench.page.state().streams().len(), 2);
}

#[test]
fn a_backend_that_never_connected_connects_on_retry() {
    let mut bench = Bench::new(true);
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().error(), Some(&AudioError::Unavailable));
    bench.down.store(false, Ordering::SeqCst);
    bench.page.handle(&UiEvent::Click(retry_key()));
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert_eq!(bench.connects.load(Ordering::SeqCst), 2);
}

#[test]
fn a_worker_that_is_gone_turns_the_page_to_its_error() {
    let mut bench = Bench::new(false).load();
    // The worker's end of the channel is gone.
    let (dead, gone) = channel();
    drop(gone);
    bench.page.link = Some(Link::new(dead));
    bench.slider(Slot::Sink, 10);
    assert_eq!(bench.page.state().error(), Some(&AudioError::Unavailable));
    // The retry cannot reach it either; with no loop there is no new worker,
    // and the page says so instead of waiting for ever.
    bench.page.handle(&UiEvent::Click(retry_key()));
    assert!(bench.page.state().error().is_some());
}

#[test]
fn a_refused_change_comes_back_for_a_notice() {
    let mut bench = Bench::new(false).load();
    bench.page.change(None, None, None, Change::Default(4242));
    let failures = bench.pump();
    assert_eq!(failures, vec![AudioError::NotFound("4242".to_owned())]);
    // The read after it is the truth: nothing changed.
    assert_eq!(bench.page.state().endpoints(EndpointKind::Sink).len(), 2);
}

#[test]
fn selecting_a_default_sink_calls_the_backend_once() {
    let mut bench = Bench::new(false).load();
    let anchor = select_key(EndpointKind::Sink);
    let (opened, items) = menu_of(bench.page.handle(&UiEvent::Click(anchor)));
    assert_eq!(opened, anchor);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].label, "Speakers");
    bench.page.picked(anchor, 1);
    // A second pick of the same menu does nothing: it was closed.
    bench.page.picked(anchor, 1);
    bench.pump();
    assert_eq!(bench.calls.set_default.load(Ordering::SeqCst), 1);
    let default = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.description);
    assert_eq!(default.as_deref(), Some("HDMI"));
    // The input's default did not move.
    let source = bench
        .page
        .state()
        .default_of(EndpointKind::Source)
        .map(|e| e.description);
    assert_eq!(source.as_deref(), Some("Microphone"));
}

/// The menu a handler asked for; anything else is no menu, and the asserts
/// after it fail on the empty list.
fn menu_of(handled: Reaction) -> (Key, Vec<MenuItem>) {
    match handled {
        Reaction::Menu(anchor, items) => (anchor, items),
        _ => (Key::named("no-menu"), Vec::new()),
    }
}

#[test]
fn the_profile_select_offers_the_cards_profiles() {
    let mut bench = Bench::new(false).load();
    let groups = bench.page.state().profile_groups();
    assert_eq!(groups.len(), 1);
    let card = groups[0].0;
    let (_, items) = menu_of(bench.page.handle(&UiEvent::Click(profile_key(card))));
    assert_eq!(items.len(), 2);
    bench.page.picked(profile_key(card), 1);
    bench.pump();
    let active = bench.page.state().profile_groups()[0]
        .1
        .iter()
        .find(|p| p.active)
        .map(|p| p.description.clone());
    assert_eq!(active.as_deref(), Some("HDMI Stereo"));
}

#[test]
fn the_top_bar_names_the_default_output() {
    let mut bench = Bench::new(false);
    assert_eq!(bench.page.status(), None);
    bench = bench.load();
    assert_eq!(bench.page.status().as_deref(), Some("Speakers"));
}

#[test]
fn left_right_move_the_slider_by_1_percent() {
    let mut bench = Bench::new(false).load();
    let (mut tree, surface) = laid_out(&bench.page);
    let key = Slot::Sink.key();
    assert!(Interaction::new().focus_key(&mut tree, key));
    // The scripted output sits at 60 %.
    let right = surface.key(&key_event(XKB_KEY_RIGHT, false), &mut tree);
    assert_eq!(right, Some(vec![UiEvent::SliderChanged(key, 61)]));
    for ev in right.unwrap_or_default() {
        bench.page.handle(&ev);
    }
    let left = surface.key(&key_event(XKB_KEY_LEFT, false), &mut tree);
    assert_eq!(left, Some(vec![UiEvent::SliderChanged(key, 60)]));
    let page_up = surface.key(&key_event(XKB_KEY_PAGE_UP, false), &mut tree);
    // A tenth of the 150 % range.
    assert_eq!(page_up, Some(vec![UiEvent::SliderChanged(key, 75)]));
    for ev in page_up.unwrap_or_default() {
        bench.page.handle(&ev);
    }
    bench.pump();
    let read = bench
        .page
        .state()
        .default_of(EndpointKind::Sink)
        .map(|e| e.volume);
    assert_eq!(read, Some(0.75));
}

#[test]
fn shift_with_the_arrows_is_left_to_the_toolkit() {
    // The plan asks for 5 % under Shift; the surface's slider keys take no
    // modifier, so Shift+Right moves nothing. A toolkit change, not Cuprita's.
    let bench = Bench::new(false).load();
    let (mut tree, surface) = laid_out(&bench.page);
    assert!(Interaction::new().focus_key(&mut tree, Slot::Sink.key()));
    assert_eq!(
        surface.key(&key_event(XKB_KEY_RIGHT, true), &mut tree),
        None
    );
}

#[test]
fn tab_walks_the_streams_and_their_rows_stay_inside_the_page() {
    let bench = Bench::new(false).load();
    let (tree, _) = laid_out(&bench.page);
    let streams = bench.page.state().streams();
    let area = rect_of(&tree, Key::named("cuprita-audio"));
    for stream in streams {
        let row = rect_of(
            &tree,
            Key::indexed("cuprita-audio-stream", u64::from(stream.id)),
        );
        assert!(row.w > 0.0 && row.h > 0.0, "{row:?}");
        // The focus ring is drawn 2 px outside the row (`border::FOCUS`): the
        // page's own padding must leave that room on both sides.
        assert!(
            row.x - 2.0 >= area.x && row.x + row.w + 2.0 <= area.x + area.w,
            "{row:?} in {area:?}"
        );
    }
}

#[test]
fn a_wheel_over_the_list_does_not_scroll_the_page() {
    let mut app = Cuprita::with_mode(Mode::Fake);
    app.scroll_state().set_extent(2000.0, 500.0);
    assert!(!scrolls_page(nav::item_key(Section::Audio)));
    assert!(!app.handle(UiEvent::Scroll(nav::item_key(Section::Audio), 0.0, 40.0)));
    // Over the page, or any control in it, it does.
    assert!(app.handle(UiEvent::Scroll(Slot::Sink.key(), 0.0, 40.0)));
}

#[test]
fn the_gate_bounds_the_running_workers_and_a_panic_frees_its_place() {
    let gate = Gate::new(2);
    let first = gate.enter();
    let second = gate.enter();
    assert!(first.is_some() && second.is_some());
    assert!(gate.enter().is_none());
    assert_eq!(gate.running(), 2);
    drop(first);
    assert_eq!(gate.running(), 1);
    // A worker that unwinds drops its permit on the way.
    let permit = gate.enter();
    let thread = std::thread::spawn(move || {
        let _held = permit;
        std::panic::resume_unwind(Box::new("a worker that fails"));
    });
    assert!(thread.join().is_err());
    assert_eq!(gate.running(), 1);
    drop(second);
    assert_eq!(gate.running(), 0);
}

#[test]
fn page_up_and_down_move_the_slider_by_15_percent() {
    // A tenth of the 150 % range, from the scripted 60 %.
    for (key, expected) in [(XKB_KEY_PAGE_UP, 75), (XKB_KEY_PAGE_DOWN, 45)] {
        let bench = Bench::new(false).load();
        let (mut tree, surface) = laid_out(&bench.page);
        assert!(Interaction::new().focus_key(&mut tree, Slot::Sink.key()));
        let events = surface.key(&key_event(key, false), &mut tree);
        assert_eq!(
            events,
            Some(vec![UiEvent::SliderChanged(Slot::Sink.key(), expected)])
        );
    }
}

/// The window over the scripted backend, with the worker's real thread and
/// every message it posts collected.
fn wired(workers: &Workers) -> (Cuprita, Receiver<Message>) {
    let (posts, inbox) = channel();
    workers.connect_with(move || {
        let posts = posts.clone();
        Box::new(move |message| {
            let _ = posts.send(message);
        })
    });
    (Cuprita::with_workers(Mode::Fake, workers.clone()), inbox)
}

/// Waits for the next message of a worker and gives it to the window, as the
/// loop does.
fn deliver(app: &mut Cuprita, inbox: &Receiver<Message>) -> Option<celestina_app::Notice> {
    let message = inbox.recv_timeout(Duration::from_secs(3));
    assert!(message.is_ok(), "the worker said nothing: {message:?}");
    match message {
        Ok(Message::Section(msg)) => app.on_section_message(msg),
        _ => None,
    }
}

#[test]
fn selecting_audio_starts_its_worker_and_the_answer_reaches_the_page() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    // Nothing runs before the section is selected, and its page says nothing.
    assert_eq!(workers.running(), 0);
    assert_eq!(app.page_status(), None);
    assert!(app.on_shortcut(Section::Audio.shortcut_id()));
    assert_eq!(workers.running(), 1);
    assert!(deliver(&mut app, &inbox).is_none());
    // The page took the first read: the top bar names the default output.
    assert!(app.page_status().is_some());
}

#[test]
fn a_menu_pick_reaches_the_page_and_changes_the_default() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    assert!(app.on_shortcut(Section::Audio.shortcut_id()));
    deliver(&mut app, &inbox);
    let before = app.page_status();
    let menu = app.on_event(UiEvent::Click(select_key(EndpointKind::Sink)));
    let Reaction::Menu(anchor, items) = menu else {
        assert!(matches!(menu, Reaction::Menu(..)), "{menu:?}");
        return;
    };
    assert_eq!(anchor, select_key(EndpointKind::Sink));
    assert!(items.len() >= 2);
    // The scripted sinks: the first is the default; pick the other.
    app.on_menu_picked(anchor, 1);
    deliver(&mut app, &inbox);
    assert_ne!(app.page_status(), before);
}

#[test]
fn the_window_routes_a_slider_of_the_page_to_the_worker() {
    let workers = Workers::new();
    let (mut app, inbox) = wired(&workers);
    assert!(app.on_shortcut(Section::Audio.shortcut_id()));
    deliver(&mut app, &inbox);
    let moved = app.on_event(UiEvent::SliderChanged(Slot::Sink.key(), 30));
    assert_eq!(moved, Reaction::Yes);
    // The change comes back as a read that includes it, with no notice.
    assert!(deliver(&mut app, &inbox).is_none());
}

#[test]
fn a_loop_that_does_not_run_is_not_a_busy_backend() {
    let mut page = Page::new(Mode::Fake, Workers::new());
    page.shown();
    assert_eq!(page.state().error(), Some(&AudioError::service_failed()));
}

#[test]
fn a_full_gate_is_busy() {
    let workers = Workers::new();
    let (_app, _inbox) = wired(&workers);
    let (release, held) = channel::<()>();
    let held = Arc::new(Mutex::new(held));
    for _ in 0..MAX_RUNNING {
        let held = Arc::clone(&held);
        let started = workers.serve(move |_| {
            let _ = held.lock().map(|rx| rx.recv());
        });
        assert!(started.is_ok());
    }
    let mut page = Page::new(Mode::Fake, workers);
    page.shown();
    assert_eq!(page.state().error(), Some(&AudioError::Busy));
    drop(release);
}

#[test]
fn the_first_read_that_never_comes_ends_in_an_error_with_retry() {
    let mut bench = Bench::new(false);
    let t0 = Instant::now();
    assert!(bench.page.tick(t0));
    assert!(bench.page.state().loading());
    assert!(bench
        .page
        .tick(t0 + FIRST_READ_DEADLINE - Duration::from_secs(1)));
    assert!(!bench.page.tick(t0 + FIRST_READ_DEADLINE));
    assert_eq!(bench.page.state().error(), Some(&AudioError::Unavailable));
    let (tree, _) = laid_out(&bench.page);
    let retry = rect_of(&tree, retry_key());
    assert!(retry.w > 0.0);
    // Retry reads again and the page recovers.
    bench.page.handle(&UiEvent::Click(retry_key()));
    assert!(bench.page.state().loading());
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert!(!bench.page.state().loading());
}

#[test]
fn a_worker_thread_that_dies_turns_the_page_to_its_error() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let wake = commands.clone();
    let thread = thread::spawn(move || {
        let connect: Connector = Box::new(|_| {
            // The backend's thread dies.
            std::panic::resume_unwind(Box::new("a backend that fails"))
        });
        let mut engine = Engine::new(connect, wake, 1);
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let lost = out.recv_timeout(Duration::from_secs(3));
    assert!(thread.join().is_err());
    let mut page = Page::linked(Link::new(commands), 1);
    assert!(matches!(lost, Ok(Msg::Lost { epoch: 1 })), "{lost:?}");
    if let Ok(msg) = lost {
        page.state.apply(msg);
    }
    assert_eq!(page.state().error(), Some(&AudioError::Unavailable));
    let (tree, _) = laid_out(&page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
}

#[test]
fn a_failed_read_rebuilds_the_connection_and_its_watcher() {
    let mut bench = Bench::new(false).load();
    assert_eq!(bench.connects.load(Ordering::SeqCst), 1);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
    bench.down.store(true, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_some());
    assert!(bench.engine.degraded());
    bench.down.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert!(bench.page.state().error().is_none());
    assert!(!bench.engine.degraded());
    // A new connection, and the old watcher is gone, not piled up.
    assert_eq!(bench.connects.load(Ordering::SeqCst), 2);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
}

#[test]
fn a_watcher_that_cannot_start_is_reported_and_tried_again() {
    let bench = Bench::new(false);
    bench.watch_fails.store(true, Ordering::SeqCst);
    let mut bench = bench.load();
    // The page reads, and knows nothing watches.
    assert!(bench.page.state().error().is_none());
    assert!(!bench.page.state().loading());
    assert_eq!(
        bench.page.state().watch_error(),
        Some(&AudioError::Unavailable)
    );
    assert!(bench.engine.degraded());
    assert_eq!(bench.watching.load(Ordering::SeqCst), 0);
    bench.watch_fails.store(false, Ordering::SeqCst);
    bench.page.send(Command::Refresh);
    bench.pump();
    assert_eq!(bench.page.state().watch_error(), None);
    assert!(!bench.engine.degraded());
    assert_eq!(bench.connects.load(Ordering::SeqCst), 2);
    assert_eq!(bench.watching.load(Ordering::SeqCst), 1);
}

#[test]
fn a_degraded_worker_tries_again_by_itself() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let wake = commands.clone();
    let tries = Arc::new(AtomicUsize::new(0));
    let thread = thread::spawn(move || {
        let connect: Connector = Box::new(move |_| {
            if tries.fetch_add(1, Ordering::SeqCst) < 2 {
                return Err(AudioError::Unavailable);
            }
            Ok(Connection {
                backend: Box::new(FakeAudio::scripted()),
                watcher: Watcher::Absent,
            })
        });
        let mut engine = Engine::new(connect, wake, 1).retrying_every(Duration::from_millis(10));
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let mut recovered = false;
    for _ in 0..10 {
        match out.recv_timeout(Duration::from_secs(3)) {
            Ok(Msg::Loaded { result: Ok(_), .. }) => {
                recovered = true;
                break;
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    assert!(commands.send(Command::Stop).is_ok());
    assert!(thread.join().is_ok());
    assert!(recovered);
}

#[test]
fn a_failure_of_another_worker_says_nothing_and_a_burst_says_it_once() {
    let mut state = State::new();
    let epoch = state.restart();
    let refused = |epoch| Msg::Failed {
        epoch,
        error: AudioError::Unavailable,
    };
    assert!(state.apply(refused(epoch + 1)).is_none());
    assert_eq!(state.apply(refused(epoch)), Some(AudioError::Unavailable));
    assert!(state.apply(refused(epoch)).is_none());
    assert!(state.apply(refused(epoch)).is_none());
    // A good read re-arms the notice.
    let read = Msg::Loaded {
        epoch,
        applied: 0,
        result: FakeAudio::scripted().snapshot(),
        watch: None,
    };
    assert!(state.apply(read).is_none());
    assert_eq!(state.apply(refused(epoch)), Some(AudioError::Unavailable));
}
