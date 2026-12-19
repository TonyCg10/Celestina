//! The mirror window of `--mirror`: the phone's screen, streamed by the
//! daemon into a FIFO, played with libmpv in a second window; the window's
//! input goes back to the phone. No main window: the process ends with it.

pub mod input;
pub mod link;

use std::{
    cell::Cell,
    fs::{File, OpenOptions, TryLockError},
    path::Path,
    sync::Arc,
    thread::JoinHandle,
    time::Duration,
};

use celestina_app::{
    controls::{spinner, ImageHandle},
    worker::{Delivery, Posts},
    App, AppCx, Key, RawInput, SecondWindowSpec, Sender, UiEvent, VideoCx, View, ViewCx, WindowId,
    WindowOptions,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::view;
use celestina_video::{Player, VideoEvent};
use magnetita_client::{
    lifecycle::Owned,
    mirror_input::{InputQueue, Outbound},
    mirror_view::{engine_options, parse_link},
    niri,
    projection::mirror_label,
};
use taffy::{AlignItems, JustifyContent};

use crate::copy::mirror as copy;
use input::Mapping;
use link::MirrorLink;

/// The window's size when niri gives no tile, logical px. Token candidate:
/// no token names a window size.
const FALLBACK_SIZE: (u32, u32) = (460, 998);
/// The phone picture assumed before the daemon names one (9:19.5).
const ASSUMED_PICTURE: (i32, i32) = (900, 1950);
/// How long the window waits for the daemon's first word before opening at
/// the assumed picture.
const FIRST_LINK_WAIT: Duration = Duration::from_millis(600);

/// What the workers send the loop.
#[derive(Debug)]
pub enum MirrorMessage {
    /// The daemon's link line changed.
    Link(String),
    /// The phone's name.
    Name(String),
    /// The first wait is over: open at the assumed picture if nothing
    /// came.
    Waited,
    /// The size for a window showing a picture of `picture` px.
    Fitted {
        size: (u32, u32),
        picture: (i32, i32),
    },
}

/// What the picture area shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// No stream yet.
    Connecting,
    /// The daemon streams `video` (a FIFO) at `picture` px.
    Streaming { video: String, picture: (i32, i32) },
    /// A line saying why there is no picture.
    Failed(String),
}

/// What a link line asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkOutcome {
    /// Nothing to show.
    Same,
    /// The picture area changed.
    Changed,
    /// The picture changed shape: this window closes and one at the new
    /// fit opens.
    Reopen(WindowId),
    /// The stream is over: the window closes, and with no main window the
    /// process ends.
    Ended,
}

/// What closing the window did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    /// The stop went to the daemon.
    pub stopped: bool,
    /// The process ends: nothing else is left to show.
    pub quit: bool,
}

/// The phone's screen in a second window: alone over a hidden main window
/// (`--mirror`), or hosted by the application's main window.
pub struct Mirror {
    jobs: Jobs,
    input: Option<InputQueue>,
    input_worker: Option<JoinHandle<()>>,
    name: Option<String>,
    stage: Stage,
    /// A stream was seen: its end closes the window.
    streamed: bool,
    window: Option<WindowId>,
    /// Held while this process shows the mirror: the daemon's FIFO takes one
    /// reader.
    claim: Option<File>,
    /// The person closed the window: none opens again until the stream ends.
    dismissed: bool,
    /// A main window is on screen: the mirror's end does not end the
    /// process, and the next stream opens a window again.
    main_open: bool,
    /// The picture the open window, or the one being fitted, is sized for.
    sized_for: Option<(i32, i32)>,
    mapping: Mapping,
    /// The window's logical size, as its last view saw it.
    window_size: Cell<(f32, f32)>,
    player: Option<Player>,
    /// The FIFO the player was told to load.
    loaded: Option<String>,
    image: Option<ImageHandle>,
    /// The phone takes no touches: its accessibility service is off.
    input_off: bool,
}

/// How the process opens: the main window hidden, nothing dropped on it.
pub fn mirror_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    let mut options = crate::app::window_options(true, exit_after, metrics);
    options.shortcuts = Vec::new();
    options.drop_mime = None;
    options
}

impl Mirror {
    /// The mirror over `link`, its input worker started.
    pub fn new(link: Arc<dyn MirrorLink>) -> Mirror {
        let (input, input_worker) = match link.input() {
            Ok((queue, worker)) => (Some(queue), Some(worker)),
            Err(error) => {
                eprintln!("magnetita: mirror input: {error}");
                (None, None)
            }
        };
        Mirror {
            jobs: Jobs {
                posts: Posts::new(),
                link,
                owned: Arc::default(),
            },
            input,
            input_worker,
            name: None,
            stage: Stage::Connecting,
            streamed: false,
            window: None,
            claim: None,
            dismissed: false,
            main_open: false,
            sized_for: None,
            mapping: Mapping::default(),
            window_size: Cell::new((0.0, 0.0)),
            player: None,
            loaded: None,
            image: None,
            input_off: false,
        }
    }

    /// The mirror of an application whose main window is open. The daemon
    /// launches no `--mirror` while a `magnetita` process runs, so that
    /// window must show the stream itself.
    pub fn hosted(link: Arc<dyn MirrorLink>) -> Mirror {
        let mut mirror = Mirror::new(link);
        mirror.main_open = true;
        mirror
    }

    /// The main window is closing: true when an open mirror keeps the
    /// process, which then ends with it.
    pub fn outlive_main(&mut self) -> bool {
        if self.window.is_none() {
            return false;
        }
        self.main_open = false;
        true
    }

    /// Whether the end of the stream ends the process.
    pub fn quits_when_over(&self) -> bool {
        !self.main_open
    }

    /// Takes the lock that says this process shows the mirror; true when
    /// it is held, or when the link names no lock.
    pub fn claim(&mut self) -> bool {
        let Some(path) = self.jobs.link.lock_path() else {
            return true;
        };
        if self.claim.is_some() {
            return true;
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path);
        match file.map(|file| file.try_lock().map(|()| file)) {
            Ok(Ok(file)) => {
                self.claim = Some(file);
                true
            }
            Ok(Err(TryLockError::WouldBlock)) => false,
            // A lock that cannot be taken at all must not hide the mirror.
            Ok(Err(TryLockError::Error(error))) | Err(error) => {
                eprintln!("magnetita: mirror lock: {}: {error}", path.display());
                true
            }
        }
    }

    /// The workers' side, for the setup of `run`.
    pub fn jobs(&self) -> Jobs {
        self.jobs.clone()
    }

    fn spawn(&self, job: Job) {
        self.jobs.spawn(job);
    }

    /// What the picture area shows.
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// The open window, if any.
    pub fn window(&self) -> Option<WindowId> {
        self.window
    }

    /// The window's title.
    pub fn title(&self) -> String {
        copy::title(self.name.as_deref())
    }

    /// Applies the daemon's link line.
    pub fn apply_link(&mut self, line: &str) -> LinkOutcome {
        let link = parse_link(line);
        match link.state.as_str() {
            "streaming" if !link.video.is_empty() => {
                let picture = (link.width, link.height);
                self.streamed = true;
                self.input_off = link.input_off;
                self.mapping.picture = picture;
                if self.player.is_none() {
                    self.loaded = None;
                }
                // A window sized for no picture (a line without the size)
                // is fitted again once the size arrives.
                let resized = picture.0 > 0
                    && picture.1 > 0
                    && self.sized_for.is_some_and(|sized| {
                        sized.0 <= 0 || sized.1 <= 0 || aspect_differs(sized, picture)
                    });
                self.stage = Stage::Streaming {
                    video: link.video,
                    picture,
                };
                if self.dismissed || (self.sized_for.is_some() && !resized) {
                    return LinkOutcome::Changed;
                }
                self.sized_for = Some(picture);
                self.spawn(Job::Fit(picture));
                if self.name.is_none() {
                    self.spawn(Job::Name);
                }
                match self.window.take() {
                    Some(id) => {
                        self.drop_player();
                        LinkOutcome::Reopen(id)
                    }
                    None => LinkOutcome::Changed,
                }
            }
            "failed" => {
                self.input_off = false;
                self.stage = Stage::Failed(if link.reason.is_empty() {
                    mirror_label("failed", "")
                } else {
                    copy::failed(&link.reason)
                });
                self.drop_player();
                LinkOutcome::Changed
            }
            // The daemon stopped streaming: the mirror ends.
            _ if self.streamed => {
                self.input_off = false;
                self.drop_player();
                self.claim = None;
                self.dismissed = false;
                if self.main_open {
                    self.name = None;
                    self.streamed = false;
                    self.sized_for = None;
                    self.stage = Stage::Connecting;
                }
                LinkOutcome::Ended
            }
            _ => LinkOutcome::Same,
        }
    }

    /// Lets the player go; it is freed at the next frame, with GL current.
    fn drop_player(&mut self) {
        self.player = None;
        self.loaded = None;
        self.image = None;
    }

    /// The compositor closed the window: the daemon stops the mirror, and
    /// with no main window the process ends.
    pub fn closed(&mut self, id: WindowId) -> Closed {
        if self.window != Some(id) {
            return Closed {
                stopped: false,
                quit: false,
            };
        }
        self.window = None;
        self.drop_player();
        self.claim = None;
        self.dismissed = true;
        let stopped = self.send(Outbound::Stop);
        Closed {
            stopped,
            quit: !self.main_open,
        }
    }

    /// Queues `op` for the phone; false when it was dropped.
    fn send(&self, op: Outbound) -> bool {
        let Some(input) = &self.input else {
            return false;
        };
        let queued = input.push(op);
        if !queued {
            eprintln!("magnetita: mirror input: the queue is full; input dropped");
        }
        queued
    }

    /// Turns window input into the phone's and queues it; what was sent.
    pub fn input(&mut self, ev: RawInput) -> Vec<Outbound> {
        self.mapping.window = self.window_size.get();
        let ops = self.mapping.ops(ev);
        for op in &ops {
            self.send(op.clone());
        }
        ops
    }

    /// The input queue's end, for the tests.
    pub fn connect_input(&mut self, queue: InputQueue, worker: Option<JoinHandle<()>>) {
        self.input = Some(queue);
        self.input_worker = worker;
    }

    /// Records the open window `id`, for the tests.
    pub fn opened(&mut self, id: WindowId) {
        self.window = Some(id);
    }

    /// The line over the picture while the phone takes no touches.
    pub fn input_line(&self) -> Option<&'static str> {
        (self.input_off && !matches!(self.stage, Stage::Failed(_))).then_some(copy::INPUT_OFF)
    }

    fn status_line(&self) -> Option<String> {
        match &self.stage {
            Stage::Failed(line) => Some(line.clone()),
            _ if self.image.is_some() => None,
            Stage::Connecting | Stage::Streaming { .. } => {
                Some(copy::connecting(self.name.as_deref()))
            }
        }
    }

    /// Starts the player on the stream, or points it at a new FIFO.
    fn play(&mut self, cx: &VideoCx<'_>) {
        let Stage::Streaming { video, .. } = &self.stage else {
            return;
        };
        if self.loaded.as_deref() == Some(video.as_str()) {
            return;
        }
        let path = Path::new(video);
        if self.player.is_none() {
            let codec = if video.ends_with(".h264") {
                "h264"
            } else {
                "hevc"
            };
            match Player::new(&engine_options(codec, path), cx) {
                Ok(player) => self.player = Some(player),
                Err(error) => {
                    eprintln!("magnetita: mirror engine: {error}");
                    self.stage = Stage::Failed(copy::NO_DECODER.to_owned());
                    return;
                }
            }
        }
        if let Some(player) = &self.player {
            match player.load(path).and_then(|()| player.set_paused(false)) {
                Ok(()) => self.loaded = Some(video.clone()),
                Err(error) => eprintln!("magnetita: mirror load: {error}"),
            }
        }
    }
}

/// The mirror's threads: the link, the phone's name, the waits and the fits.
#[derive(Clone)]
pub struct Jobs {
    posts: Posts<MirrorMessage>,
    link: Arc<dyn MirrorLink>,
    owned: Arc<Owned>,
}

impl Jobs {
    /// Called once by the setup of `run`: the link watcher, the phone's
    /// name and the first wait.
    pub fn start(&self, sender: Sender<MirrorMessage>) {
        self.posts.connect(sender);
        for job in [Job::Watch, Job::Name, Job::Wait] {
            self.spawn(job);
        }
    }

    /// The same for a mirror hosted by the main window, over that window's
    /// messages: no wait, since no window opens before a stream.
    pub fn start_hosted(&self, factory: impl Fn() -> Delivery<MirrorMessage> + 'static) {
        self.posts.connect_with(factory);
        self.spawn(Job::Watch);
    }

    fn spawn(&self, job: Job) {
        let Some(post) = self.posts.delivery() else {
            return;
        };
        let link = Arc::clone(&self.link);
        self.owned.spawn(move |guard| match job {
            Job::Watch => link.watch(&guard, &mut |line| {
                // A loop that is gone has nobody to tell.
                let _ = post(MirrorMessage::Link(line));
            }),
            Job::Name => {
                if let Some(name) = link.phone_name() {
                    let _ = post(MirrorMessage::Name(name));
                }
            }
            Job::Wait => {
                std::thread::sleep(FIRST_LINK_WAIT);
                let _ = post(MirrorMessage::Waited);
            }
            Job::Fit(picture) => {
                let pid = std::process::id();
                let size = niri::tile(pid, crate::copy::mirror::TITLE)
                    .map(|tile| niri::fitted_size(&tile, picture.0, picture.1))
                    .and_then(|(w, h)| Some((u32::try_from(w).ok()?, u32::try_from(h).ok()?)))
                    .unwrap_or(FALLBACK_SIZE);
                let _ = post(MirrorMessage::Fitted { size, picture });
            }
        });
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        self.jobs.owned.close();
        self.input.take();
        if let Some(worker) = self.input_worker.take() {
            let _ = worker.join();
        }
    }
}

/// The work a mirror thread does.
#[derive(Clone, Copy, Debug)]
enum Job {
    Watch,
    Name,
    Wait,
    Fit((i32, i32)),
}

/// Whether two picture sizes have different shapes (a rotation).
fn aspect_differs(a: (i32, i32), b: (i32, i32)) -> bool {
    i64::from(a.0) * i64::from(b.1) != i64::from(b.0) * i64::from(a.1)
}

/// The key of the picture.
pub fn picture_key() -> Key {
    Key::named("magnetita-mirror-picture")
}

/// The key of the status line over the picture.
pub fn status_key() -> Key {
    Key::named("magnetita-mirror-status")
}

impl App for Mirror {
    type Message = MirrorMessage;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::col(Key::named("magnetita-mirror-main")).size(cx.size.0, cx.size.1)
    }

    fn event(&mut self, _ev: UiEvent, _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn message(&mut self, msg: MirrorMessage, cx: &mut AppCx<'_>) {
        match msg {
            MirrorMessage::Link(line) => match self.apply_link(&line) {
                LinkOutcome::Same => {}
                LinkOutcome::Changed => cx.redraw(),
                LinkOutcome::Reopen(id) => cx.close_window(id),
                LinkOutcome::Ended => {
                    if let Some(id) = self.window.take() {
                        cx.close_window(id);
                    }
                    if self.quits_when_over() {
                        cx.quit();
                    }
                }
            },
            MirrorMessage::Name(name) => {
                self.name = Some(name);
                if let Some(id) = self.window {
                    cx.set_window_title(id, &self.title());
                }
                cx.redraw();
            }
            MirrorMessage::Waited => {
                if self.sized_for.is_none() {
                    self.sized_for = Some(ASSUMED_PICTURE);
                    self.spawn(Job::Fit(ASSUMED_PICTURE));
                }
            }
            MirrorMessage::Fitted { size, picture } => {
                if self.window.is_none() && self.sized_for == Some(picture) {
                    if !self.claim() {
                        eprintln!("magnetita: mirror: another process shows it");
                        if self.quits_when_over() {
                            cx.quit();
                        }
                        return;
                    }
                    self.window = Some(cx.open_window(SecondWindowSpec {
                        title: self.title(),
                        size,
                        min_size: Some(size),
                        ..SecondWindowSpec::default()
                    }));
                }
            }
        }
    }

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if self.window.is_none() || cx.window() != self.window {
            return;
        }
        self.play(cx);
        let size = cx.buffer();
        let Some(player) = &mut self.player else {
            return;
        };
        // A stream that ended or failed frees its player. `loaded` stays,
        // so nothing reloads until the daemon's next streaming line (which
        // clears it), even into the same FIFO.
        let mut gone = false;
        for event in player.events() {
            match event {
                VideoEvent::Started => eprintln!("magnetita: mirror: stream loaded"),
                VideoEvent::Ended => gone = true,
                VideoEvent::Failed(error) => {
                    eprintln!("magnetita: mirror: {error}");
                    self.stage = Stage::Failed(mirror_label("failed", ""));
                    gone = true;
                }
            }
        }
        if gone {
            self.player = None;
            self.image = None;
            return;
        }
        if let Some(image) = player.frame(cx, size) {
            self.image = Some(image);
        }
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        if self.window != Some(id) {
            return None;
        }
        self.window_size.set(cx.size);
        let (w, h) = cx.size;
        let picture = self.image.map(|image| {
            view::image(picture_key(), image.id, 1.0)
                .size(w, h)
                .absolute(0.0, 0.0)
                .label(copy::PICTURE.to_owned())
        });
        let status = self.status_line().map(|line| {
            let style = TextStyle {
                size: cx.theme.type_scale.row_title,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextHi,
            };
            let connecting = !matches!(self.stage, Stage::Failed(_));
            let mut column = view::col(Key::named("magnetita-mirror-state"))
                .size(w, h)
                .absolute(0.0, 0.0)
                .gap(spacing::SM);
            column.style.align_items = AlignItems::CENTER;
            column.style.justify_content = JustifyContent::CENTER;
            let column = if connecting {
                column.child(spinner(Key::named("magnetita-mirror-spinner"), cx))
            } else {
                column
            };
            column.child(view::text(status_key(), &line, style))
        });
        let input = self.input_line().map(|line| {
            let mut bar = view::row(Key::named("magnetita-mirror-input-off"))
                .width(w)
                .padding(spacing::SM)
                .fill(Role::MediaScrim)
                .absolute(0.0, 0.0);
            bar.style.inset.top = taffy::LengthPercentageAuto::auto();
            bar.style.inset.bottom = taffy::LengthPercentageAuto::length(0.0);
            bar.style.justify_content = JustifyContent::CENTER;
            bar.child(
                view::text(
                    Key::named("magnetita-mirror-input-off-text"),
                    line,
                    TextStyle {
                        size: cx.theme.type_scale.row_secondary,
                        weight: Weight::Regular,
                        tabular: false,
                        role: Role::TextHi,
                    },
                )
                .max_width((w - 2.0 * spacing::SM).max(0.0)),
            )
        });
        Some(
            view::col(Key::named("magnetita-mirror-root"))
                .size(w, h)
                .children(picture)
                .children(status)
                .children(input),
        )
    }

    fn window_input(&mut self, id: WindowId, ev: RawInput, _cx: &mut AppCx<'_>) {
        if self.window == Some(id) {
            self.input(ev);
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        if self.closed(id).quit {
            cx.quit();
        }
    }
}

#[cfg(test)]
mod tests;
