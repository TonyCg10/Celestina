//! The Apariencia section: the page's handlers and the worker's engine run in
//! the test's thread (`Bench::pump` is the worker's turn); the scans run on
//! their own threads, as in the window, and `Bench::settle` waits for them.
//!
//! Every test that reads or writes the environment (`XDG_CONFIG_HOME`,
//! `CELESTINA_REDUCED_MOTION`, `NIRI_SOCKET`) takes a [`Session`], which holds
//! one lock for them all and gives each its own configuration directory.

use celestina_app::nav::Section as _;
use std::{
    collections::HashSet,
    fs,
    io::{Read as _, Write as _},
    os::unix::{fs::symlink, net::UnixListener},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{channel, Receiver},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

use crate::appearance::{
    brightness_key, brightness_level, content_change_key, corner_at, corner_level,
    corner_radius_key, corners_fullscreen_key, edge_height_key, edge_key, height_at, height_level,
    shade_at, shade_key, shade_level, speed_key,
};
use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{Decoded, Loader},
    ControlSurface, FieldId, Notice, NoticeKind, SurfaceLook, TickCx,
};
use celestina_paint::{PixmapId, Theme};
use celestina_settings::{
    load_material, load_stored, render_niri_material,
    shell_file::{Mode as Fit, WallpaperSettings},
    Density, Roundness, TextScale,
};
use celestina_settings::{
    AnimationSpeed, ContentChange, CornerRadius, ScreenCorners, ScrollEdgeMode,
};
use celestina_ui::{Interaction, Key, Tree, UiEvent, View, ViewKind};
use celestina_wayland::{InputEvent, Modifiers};

use super::{
    density_key, fit_key, folder_key, grid_retry_key, motion_key, output_key, outputs, retry_key,
    roundness_key, scale_key, segment_key, tile_key,
    wallpaper::{
        self, validate_folder, FolderError, Grid, Listing, Pictures, Shown, Slot, DECODERS,
        LISTING_DEADLINE, MAX_TILES,
    },
    worker::{backing, serve, Backing, Change, Command, Disk, Engine, Memory, Read as Reading},
    Failure, Link, Msg, Page, Reaction, State, FIRST_READ_DEADLINE, FOLDER_FIELD,
};
use crate::{
    app::{Cuprita, Message},
    copy,
    fake::{self, Mode},
    material::worker::{Backing as _, Disk as MaterialDisk},
    section::{Fields, Section, SectionMessage, SectionView},
    tests::nav,
    worker::Workers,
};
use celestina_app::controls::testing::{measure, rect_of, texts};

// ---------------------------------------------------------------- the world

static ENV: Mutex<()> = Mutex::new(());

/// A directory of its own, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> TempDir {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "cuprita-appearance-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        assert!(fs::create_dir_all(&path).is_ok());
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The environment of one test: its own configuration directory, no forced
/// motion, no niri.
struct Session {
    _lock: MutexGuard<'static, ()>,
    root: TempDir,
}

impl Session {
    fn new() -> Session {
        let lock = ENV.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = TempDir::new();
        std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        std::env::remove_var("NIRI_SOCKET");
        std::env::remove_var(fake::TILE_DELAY_VARIABLE);
        Session { _lock: lock, root }
    }

    /// The environment forces reduced motion.
    fn forcing(self) -> Session {
        std::env::set_var("CELESTINA_REDUCED_MOTION", "1");
        self
    }

    fn config(&self) -> PathBuf {
        self.root.path().join("config").join("celestina")
    }

    fn appearance_file(&self) -> PathBuf {
        self.config().join("appearance.toml")
    }

    fn shell_file(&self) -> PathBuf {
        self.config().join("shell.json")
    }

    fn write(&self, file: &Path, text: &[u8]) {
        assert!(fs::create_dir_all(self.config()).is_ok());
        assert!(fs::write(file, text).is_ok());
    }

    fn stored_appearance(&self) -> Option<String> {
        fs::read_to_string(self.appearance_file()).ok()
    }

    fn stored_shell(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&fs::read(self.shell_file()).ok()?).ok()
    }

    /// A scratch folder beside the configuration.
    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.root.path().join(name);
        assert!(fs::create_dir_all(&folder).is_ok());
        folder
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        std::env::remove_var("NIRI_SOCKET");
        std::env::remove_var("XDG_CONFIG_HOME");
        std::env::remove_var(fake::TILE_DELAY_VARIABLE);
    }
}

/// The window's painter, as far as the grid asks of it.
#[derive(Default)]
struct Painter {
    next: u32,
    live: HashSet<u32>,
    uploads: usize,
    /// Refuses every upload.
    full: bool,
}

impl Pictures for Painter {
    fn upload(&mut self, _rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        if self.full {
            return None;
        }
        self.next += 1;
        self.uploads += 1;
        self.live.insert(self.next);
        Some(ImageHandle {
            id: PixmapId(self.next),
            size,
        })
    }

    fn release(&mut self, picture: ImageHandle) {
        self.live.remove(&picture.id.0);
    }
}

/// The window's text fields, as far as the page asks of them.
#[derive(Default)]
struct Typing {
    /// `None` while no frame has shown the field.
    text: Option<String>,
    sets: usize,
}

impl Typing {
    fn shown() -> Typing {
        Typing {
            text: Some(String::new()),
            sets: 0,
        }
    }

    fn type_in(&mut self, text: &str) {
        self.text = Some(text.to_owned());
    }
}

impl Fields for Typing {
    fn text(&self, id: FieldId) -> Option<String> {
        (id == FOLDER_FIELD).then(|| self.text.clone()).flatten()
    }

    fn set_text(&mut self, id: FieldId, text: &str) -> bool {
        if id != FOLDER_FIELD || self.text.is_none() {
            return false;
        }
        self.text = Some(text.to_owned());
        self.sets += 1;
        true
    }
}

/// A page, its worker's engine and what the scans post.
struct Bench {
    _session: Session,
    page: Page,
    engine: Engine,
    commands: Receiver<Command>,
    posts: Receiver<Message>,
    painter: Painter,
    typing: Typing,
    notices: Vec<Notice>,
}

impl Bench {
    fn new(session: Session, backing: Box<dyn Backing>) -> Bench {
        let workers = Workers::new();
        let (tx, posts) = channel();
        workers.connect_with(move || {
            let tx = tx.clone();
            Box::new(move |message| {
                let _ = tx.send(message);
            })
        });
        let (sender, commands) = channel();
        Bench {
            _session: session,
            page: Page::linked(Link::new(sender), 1, workers.clone()),
            engine: Engine::new(backing, 1),
            commands,
            posts,
            painter: Painter::default(),
            typing: Typing::shown(),
            notices: Vec::new(),
        }
    }

    /// The scripted settings, in memory.
    fn fake() -> Bench {
        Bench::new(Session::new(), Box::new(Memory::scripted(false)))
    }

    /// The real files under the session's own directory.
    fn disk(session: Session) -> Bench {
        Bench::new(session, Box::new(Disk::default()))
    }

    fn deliver(&mut self, msg: SectionMessage) {
        if let Some(notice) = self.page.message(msg) {
            self.notices.push(notice);
        }
        self.page.fields(&mut self.typing);
    }

    /// The worker's turn: what the page sent runs and the answers come back.
    fn pump(&mut self) {
        let batch: Vec<Command> = self.commands.try_iter().collect();
        if batch.is_empty() {
            return;
        }
        for msg in self.engine.run(batch) {
            self.deliver(SectionMessage::Appearance(msg));
        }
    }

    /// The first read, as `shown` asks for it.
    fn load(mut self) -> Bench {
        self.page.send(Command::Refresh);
        self.pump();
        self
    }

    /// Runs the worker and takes the scans' answers until the grid has
    /// settled (every tile decoded or failed) or three seconds are gone.
    fn settle(&mut self) {
        let end = Instant::now() + Duration::from_secs(3);
        loop {
            self.pump();
            while let Ok(Message::Section(msg)) = self.posts.try_recv() {
                self.deliver(msg);
            }
            self.page.grid.images(&mut self.painter);
            let done = match self.page.grid.view() {
                Shown::Ready { entries, .. } => entries
                    .iter()
                    .all(|e| matches!(e.slot, Slot::Ready(_) | Slot::Failed)),
                Shown::Failed(_) | Shown::Idle => true,
                Shown::Listing => false,
            };
            if done || Instant::now() > end {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn click(&mut self, key: Key) {
        self.page.handle(&UiEvent::Click(key));
        self.pump();
    }

    /// Types `text` in the folder's field: the window tells the page.
    fn type_in(&mut self, text: &str) {
        self.typing.type_in(text);
        self.page.handle(&UiEvent::FieldChanged(FOLDER_FIELD));
        self.page.fields(&mut self.typing);
    }

    /// Types `text` in the folder's field and presses Enter.
    fn enter_folder(&mut self, text: &str) -> Reaction {
        self.type_in(text);
        let reaction = self.page.handle(&UiEvent::Activate(folder_key()));
        self.pump();
        reaction
    }

    fn names(&self) -> Vec<String> {
        match self.page.grid.view() {
            Shown::Ready { entries, .. } => entries.iter().map(|e| e.name.clone()).collect(),
            _ => Vec::new(),
        }
    }

    fn slot(&self, name: &str) -> Option<Slot> {
        match self.page.grid.view() {
            Shown::Ready { entries, .. } => entries
                .iter()
                .find(|e| e.name == name)
                .map(|e| e.slot.clone()),
            _ => None,
        }
    }

    fn wallpaper(&self) -> Option<WallpaperSettings> {
        self.page.state().wallpaper()?.ok()
    }
}

/// The page in a window's own tree, frame after frame: a field lives as long
/// as its node, and a text for one no frame has shown waits for the frame that
/// does, as the window's (`AppCx::set_field_text`) does.
struct Frames {
    surface: ControlSurface,
    theme: Theme,
    tree: Tree,
    seed: Option<String>,
}

impl Frames {
    fn new() -> Frames {
        let theme = Theme::dark();
        Frames {
            surface: ControlSurface::new(),
            tree: Tree::new(true, &theme),
            theme,
            seed: None,
        }
    }

    /// The frames of `page` at `size`, or of another section with `None`,
    /// until what they replaced has faded out.
    fn frame(&mut self, page: Option<&Page>, size: (f32, f32)) {
        let now = Instant::now();
        self.frame_at(page, size, now);
        self.frame_at(page, size, now + Duration::from_secs(5));
    }

    fn frame_at(&mut self, page: Option<&Page>, size: (f32, f32), now: Instant) {
        let look = SurfaceLook {
            theme: &self.theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let view = self.surface.build(&look, &self.tree, now, |cx| match page {
            Some(page) => page.view(cx),
            None => celestina_ui::view::col(Key::named("another-section")),
        });
        self.tree.apply(view, now);
        if let Some(field) = self.tree.field_mut(FOLDER_FIELD) {
            if let Some(seed) = self.seed.take() {
                field.set_text(&seed);
            }
        }
    }

    /// The worker's answers to what the page asked for, each in a handler of
    /// this window.
    fn answer(&mut self, bench: &mut Bench) {
        let batch: Vec<Command> = bench.commands.try_iter().collect();
        for msg in bench.engine.run(batch) {
            bench.page.message(SectionMessage::Appearance(msg));
            bench.page.fields(self);
        }
    }

    /// The person replaces what the field holds with `text`.
    fn type_in(&mut self, page: &mut Page, text: &str) {
        assert!(self
            .tree
            .field_mut(FOLDER_FIELD)
            .map(|field| field.set_text(text))
            .is_some());
        page.handle(&UiEvent::FieldChanged(FOLDER_FIELD));
        page.fields(self);
    }

    fn shown(&self) -> Option<String> {
        self.text(FOLDER_FIELD)
    }
}

impl Fields for Frames {
    fn text(&self, id: FieldId) -> Option<String> {
        self.tree.field(id).map(|field| field.text().to_owned())
    }

    fn set_text(&mut self, id: FieldId, text: &str) -> bool {
        let Some(field) = self.tree.field_mut(id) else {
            self.seed = Some(text.to_owned());
            return false;
        };
        field.set_text(text);
        true
    }
}

/// The page laid out in a 720 by 1600 window with the surface that carries
/// its controls' keys.
fn laid_out(page: &Page) -> (Tree, ControlSurface) {
    laid_out_at(page, (720.0, 1600.0))
}

/// The page laid out in a window of `size`.
fn laid_out_at(page: &Page, size: (f32, f32)) -> (Tree, ControlSurface) {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let mut tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    tree.apply(view, Instant::now());
    tree.layout_measured(size, measure);
    (tree, surface)
}

fn shown_texts(page: &Page) -> Vec<String> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 1600.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    out
}

fn says(page: &Page, wanted: &str) -> bool {
    shown_texts(page)
        .iter()
        .any(|text| text.eq_ignore_ascii_case(wanted))
}

fn key_event(keysym: u32) -> InputEvent {
    InputEvent::Key {
        keysym,
        code: 0,
        utf8: None,
        modifiers: Modifiers::default(),
        pressed: true,
        serial: 0,
    }
}

const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;

/// A decoded tile of `size` (the stand-in decoders' answer).
fn tile(size: (u32, u32)) -> Option<Decoded> {
    Some(Decoded {
        rgba: vec![0; 4],
        size,
    })
}

/// A grid whose tiles `decode` makes, as the loader's workers would.
fn grid_with(
    decode: impl Fn(&Path, (u32, u32)) -> Option<Decoded> + Send + Sync + 'static,
) -> Grid {
    Grid::with_loader(Loader::with_decode(DECODERS, decode))
}

/// Takes the loader's answers, as the frames would, until every tile asked
/// for is in (or three seconds are gone).
fn settle_grid(grid: &mut Grid, painter: &mut Painter) {
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        grid.images(painter);
        if !grid.decoding() || Instant::now() > end {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

/// `grid` takes the listing of `scan` that names `list`.
fn list_into(grid: &mut Grid, scan: u64, list: &[&str]) {
    grid.apply(Msg::Listed {
        scan,
        result: Ok(names_of(list)),
    });
}

fn names_of(list: &[&str]) -> Listing {
    Listing {
        names: list.iter().map(|name| (*name).to_owned()).collect(),
        truncated: false,
    }
}

/// `count` empty files named like pictures, in a folder of the session.
fn picture_files(folder: &Path, count: usize) {
    for index in 0..count {
        assert!(fs::write(folder.join(format!("p{index:02}.png")), b"x").is_ok());
    }
}

fn fixture(name: &str) -> PathBuf {
    fake::wallpaper_folder().join(name)
}

// ------------------------------------------------------------ the controls

#[test]
fn a_text_size_change_saves_appearance_toml_as_stored() {
    // The environment forces reduced motion: the file must not take it.
    let session = Session::new().forcing();
    session.write(
        &session.appearance_file(),
        b"reduced_motion = false\ntext_scale = \"normal\"\n",
    );
    let mut bench = Bench::disk(session).load();
    assert!(bench.page.state().forced());
    bench.click(segment_key(&scale_key(), 2));
    let stored = bench.page.state().appearance();
    assert_eq!(stored.map(|a| a.text_scale), Some(TextScale::Large));
    let file = bench._session.stored_appearance().unwrap_or_default();
    assert!(file.contains("text_scale = \"large\""), "{file}");
    assert!(file.contains("reduced_motion = false"), "{file}");
}

#[test]
fn the_four_text_sizes_are_the_segments_in_order() {
    let mut bench = Bench::disk(Session::new()).load();
    for (index, scale) in super::SCALES.into_iter().enumerate() {
        bench.click(segment_key(&scale_key(), index));
        assert_eq!(
            bench.page.state().appearance().map(|a| a.text_scale),
            Some(scale)
        );
        assert_eq!(load_stored().text_scale, scale);
    }
}

#[test]
fn left_and_right_walk_the_text_sizes() {
    let mut bench = Bench::disk(Session::new()).load();
    let (mut tree, surface) = laid_out(&bench.page);
    assert!(Interaction::new().focus_key(&mut tree, segment_key(&scale_key(), 1)));
    let right = surface.key(&key_event(XKB_KEY_RIGHT), &mut tree);
    assert!(
        right.as_ref().is_some_and(|events| !events.is_empty()),
        "{right:?}"
    );
    for ev in right.unwrap_or_default() {
        bench.page.handle(&ev);
    }
    bench.pump();
    // From Normal, one to the right.
    assert_eq!(
        bench.page.state().appearance().map(|a| a.text_scale),
        Some(TextScale::Large)
    );
    let (mut tree, surface) = laid_out(&bench.page);
    assert!(Interaction::new().focus_key(&mut tree, segment_key(&scale_key(), 2)));
    let left = surface.key(&key_event(XKB_KEY_LEFT), &mut tree);
    for ev in left.unwrap_or_default() {
        bench.page.handle(&ev);
    }
    bench.pump();
    assert_eq!(
        bench.page.state().appearance().map(|a| a.text_scale),
        Some(TextScale::Normal)
    );
}

#[test]
fn the_switch_is_disabled_when_the_environment_forces_motion() {
    let session = Session::new().forcing();
    let mut bench = Bench::disk(session).load();
    assert!(bench.page.state().forced());
    assert!(says(&bench.page, copy::MOTION_FORCED));
    bench.click(motion_key());
    // Nothing was sent and nothing was written.
    assert!(bench.commands.try_recv().is_err());
    assert!(bench._session.stored_appearance().is_none());
    assert_eq!(
        bench.page.state().appearance().map(|a| a.reduced_motion),
        Some(false)
    );
}

#[test]
fn the_switch_saves_reduced_motion_when_nothing_forces_it() {
    let mut bench = Bench::disk(Session::new()).load();
    assert!(!says(&bench.page, copy::MOTION_FORCED));
    bench.click(motion_key());
    let file = bench._session.stored_appearance().unwrap_or_default();
    assert!(file.contains("reduced_motion = true"), "{file}");
}

#[test]
fn the_fit_choice_stages_mode() {
    let session = Session::new();
    // What the shell keeps in the file besides the wallpaper stays.
    session.write(
        &session.shell_file(),
        br#"{"do_not_disturb":true,"unknown_key":{"a":1}}"#,
    );
    let mut bench = Bench::disk(session).load();
    for (index, fit) in super::FITS.into_iter().enumerate() {
        bench.click(segment_key(&fit_key(), index));
        assert_eq!(bench.wallpaper().map(|w| w.mode), Some(fit));
    }
    let stored = bench._session.stored_shell();
    let stored = stored.unwrap_or_default();
    assert_eq!(stored["wallpaper"]["mode"], "center", "{stored}");
    assert_eq!(stored["do_not_disturb"], true, "{stored}");
}

// -------------------------------------------------------------- the folder

#[test]
fn a_valid_folder_lists_thumbnails_loading_then_ready() {
    // `b.png` decodes once the gate opens.
    let gate = Arc::new(AtomicBool::new(false));
    let held = Arc::clone(&gate);
    let mut grid = grid_with(move |path, _| {
        if path.ends_with("b.png") {
            let end = Instant::now() + Duration::from_secs(3);
            while !held.load(Ordering::Relaxed) && Instant::now() < end {
                thread::sleep(Duration::from_millis(1));
            }
        }
        tile((256, 144))
    });
    let mut painter = Painter::default();
    let begin = grid.begin(PathBuf::from("/pictures"), 1);
    assert_eq!(grid.view(), &Shown::Listing);
    list_into(&mut grid, begin.scan, &["a.png", "b.png"]);
    // Listed, nothing taken: every tile is loading.
    assert_eq!(grid.thumb_of("a.png"), Some(ThumbState::Loading));
    assert_eq!(grid.thumb_of("b.png"), Some(ThumbState::Loading));
    assert!(grid.decoding());
    // `a.png` is decoded and uploaded at a frame; `b.png` is still loading.
    let end = Instant::now() + Duration::from_secs(3);
    while !matches!(grid.thumb_of("a.png"), Some(ThumbState::Ready(_))) && Instant::now() < end {
        grid.images(&mut painter);
        thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(grid.thumb_of("a.png"), Some(ThumbState::Ready(_))));
    assert_eq!(grid.thumb_of("b.png"), Some(ThumbState::Loading));
    assert!(grid.decoding());
    gate.store(true, Ordering::Relaxed);
    settle_grid(&mut grid, &mut painter);
    assert!(matches!(grid.thumb_of("b.png"), Some(ThumbState::Ready(_))));
    assert!(!grid.decoding());
}

#[test]
fn the_fixture_folder_shows_twelve_pictures_and_the_unreadable_one() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let names = bench.names();
    assert_eq!(names.len(), 13, "{names:?}");
    assert!(matches!(bench.slot("picture-01.png"), Some(Slot::Ready(_))));
    assert_eq!(bench.slot("broken.png"), Some(Slot::Failed));
    let ready = names
        .iter()
        .filter(|name| matches!(bench.slot(name), Some(Slot::Ready(_))))
        .count();
    assert_eq!(ready, 12);
    // The unreadable tile does not stop the others, and the page says nothing.
    assert!(bench.notices.is_empty());
    // The folder is in the field.
    assert_eq!(
        bench.typing.text.as_deref(),
        fake::wallpaper_folder().to_str()
    );
}

#[test]
fn an_empty_folder_shows_the_empty_state() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let empty = fixture("../wallpapers-empty");
    let reaction = bench.enter_folder(&empty.to_string_lossy());
    assert_eq!(reaction, Reaction::Yes);
    bench.settle();
    assert!(
        matches!(bench.page.grid.view(), Shown::Ready { entries, .. } if entries.is_empty()),
        "{:?}",
        bench.page.grid.view()
    );
    assert!(says(&bench.page, copy::EMPTY_FOLDER));
    // The pictures of the old folder were freed.
    bench.page.grid.images(&mut bench.painter);
    assert!(bench.painter.live.is_empty());
}

#[test]
fn an_unreadable_image_shows_the_failed_state_and_does_not_stop_the_rest() {
    let session = Session::new();
    let folder = session.folder("pictures");
    picture_files(&folder, 6);
    let mut grid = grid_with(|path, _| {
        if path.ends_with("p02.png") {
            None
        } else {
            tile((2, 2))
        }
    });
    let mut painter = Painter::default();
    grid.begin(folder.clone(), 1);
    grid.apply(Msg::Listed {
        scan: 1,
        result: wallpaper::list(&folder),
    });
    settle_grid(&mut grid, &mut painter);
    assert_eq!(grid.thumb_of("p02.png"), Some(ThumbState::Failed));
    let good = (0..6)
        .filter(|index| {
            matches!(
                grid.thumb_of(&format!("p{index:02}.png")),
                Some(ThumbState::Ready(_))
            )
        })
        .count();
    assert_eq!(good, 5);
    assert!(!grid.decoding());
}

#[test]
fn an_upload_the_window_refuses_is_an_unreadable_tile() {
    let mut grid = grid_with(|_, _| tile((2, 2)));
    let begin = grid.begin(PathBuf::from("/p"), 1);
    list_into(&mut grid, begin.scan, &["a.png"]);
    let mut painter = Painter {
        full: true,
        ..Painter::default()
    };
    settle_grid(&mut grid, &mut painter);
    assert_eq!(grid.thumb_of("a.png"), Some(ThumbState::Failed));
}

#[test]
fn a_relative_or_oversized_folder_is_refused_with_a_notice() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let before = bench.page.state().folder();
    for typed in [
        "relative/pictures",
        "~/Pictures",
        "../up",
        "",
        "   ",
        "/with\nnewline",
        "/with\0nul",
    ] {
        let reaction = bench.enter_folder(typed);
        assert!(
            matches!(
                &reaction,
                Reaction::Notice(Notice {
                    kind: NoticeKind::Error,
                    ..
                })
            ),
            "{typed:?}: {reaction:?}"
        );
    }
    let huge = format!("/{}", "a".repeat(5000));
    let reaction = bench.enter_folder(&huge);
    assert!(matches!(reaction, Reaction::Notice(_)), "{reaction:?}");
    // Nothing was sent: the stored folder is the one it was, and what was
    // typed stays in the field.
    assert!(bench.commands.try_recv().is_err());
    assert_eq!(bench.page.state().folder(), before);
    assert_eq!(bench.typing.text.as_deref(), Some(huge.as_str()));
}

#[test]
fn validate_folder_names_what_is_wrong() {
    assert_eq!(validate_folder(""), Err(FolderError::Empty));
    assert_eq!(validate_folder("  \t"), Err(FolderError::Empty));
    assert_eq!(validate_folder("a/b"), Err(FolderError::NotAbsolute));
    assert_eq!(validate_folder("~/a"), Err(FolderError::NotAbsolute));
    assert_eq!(validate_folder("/a\u{7}b"), Err(FolderError::BadCharacter));
    assert_eq!(
        validate_folder(&format!("/{}", "a".repeat(4096))),
        Err(FolderError::TooLong)
    );
    assert_eq!(
        validate_folder("  /home/me/Pictures \n"),
        Ok(PathBuf::from("/home/me/Pictures"))
    );
}

#[test]
fn a_folder_that_cannot_be_listed_is_refused_by_the_worker_and_the_field_keeps_the_text() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let stored = bench.page.state().folder();
    let missing = "/nonexistent-cuprita-folder/x";
    assert_eq!(bench.enter_folder(missing), Reaction::Yes);
    bench.settle();
    // One notice, the old folder is back and the typed text is still there.
    assert_eq!(bench.notices.len(), 1, "{:?}", bench.notices);
    assert_eq!(
        bench.notices[0].text,
        copy::appearance_failure(&Failure::FolderUnreadable)
    );
    assert_eq!(bench.page.state().folder(), stored);
    assert_eq!(bench.typing.text.as_deref(), Some(missing));
    // The grid shows the old folder again.
    assert!(!bench.names().is_empty());
}

#[test]
fn an_unclear_typed_state_is_kept_when_a_read_comes_back() {
    let mut bench = Bench::fake().load();
    bench.settle();
    bench.type_in("/half/typed");
    let sets = bench.typing.sets;
    // The section is shown again: a refresh reads the same folder.
    bench.page.shown();
    bench.pump();
    bench.settle();
    assert_eq!(bench.typing.text.as_deref(), Some("/half/typed"));
    assert_eq!(bench.typing.sets, sets);
}

const WINDOW: (f32, f32) = (1600.0, 900.0);

/// The page read and shown in a window, its worker's answer arriving after a
/// frame said it was reading (`slow`) or before any.
fn opened(slow: bool) -> (Bench, Frames) {
    let mut bench = Bench::fake();
    let mut frames = Frames::new();
    bench.page.send(Command::Refresh);
    if slow {
        frames.frame(Some(&bench.page), WINDOW);
    }
    frames.answer(&mut bench);
    frames.frame(Some(&bench.page), WINDOW);
    (bench, frames)
}

fn stored_folder() -> Option<String> {
    fake::wallpaper_folder().to_str().map(str::to_owned)
}

#[test]
fn the_field_shows_the_stored_folder_whenever_the_first_read_comes() {
    for slow in [false, true] {
        let (_bench, frames) = opened(slow);
        assert_eq!(frames.shown(), stored_folder(), "slow: {slow}");
    }
}

#[test]
fn the_field_shows_the_stored_folder_when_the_section_is_shown_again() {
    let (mut bench, mut frames) = opened(true);
    frames.frame(None, WINDOW);
    assert_eq!(frames.shown(), None);
    // The click that comes back reaches every page before the frame.
    bench.page.fields(&mut frames);
    frames.frame(Some(&bench.page), WINDOW);
    assert_eq!(frames.shown(), stored_folder());
}

#[test]
fn a_field_a_resize_replaced_gets_its_text_back() {
    let (mut bench, mut frames) = opened(true);
    frames.type_in(&mut bench.page, "/half/typed");
    // One column of cards instead of two: the field's node is a new one.
    frames.frame(Some(&bench.page), (480.0, 900.0));
    assert_eq!(frames.shown().as_deref(), Some(""));
    // The frame after a resize, with no event.
    let mut tick = TickCx::new(Instant::now(), true, &mut frames.tree, None);
    assert!(bench.page.fields(&mut tick));
    assert_eq!(frames.shown().as_deref(), Some("/half/typed"));
}

#[test]
fn a_field_emptied_on_purpose_stays_empty() {
    let (mut bench, mut frames) = opened(true);
    frames.type_in(&mut bench.page, "");
    // A refresh reads the same folder again.
    bench.page.send(Command::Refresh);
    frames.answer(&mut bench);
    frames.frame(Some(&bench.page), WINDOW);
    assert_eq!(frames.shown().as_deref(), Some(""));
    // The section is left and shown again.
    frames.frame(None, WINDOW);
    bench.page.fields(&mut frames);
    frames.frame(Some(&bench.page), WINDOW);
    assert_eq!(frames.shown().as_deref(), Some(""));
}

#[test]
fn the_field_waits_for_a_frame_to_show_it() {
    let mut bench = Bench::fake();
    bench.typing = Typing::default();
    let mut bench = bench.load();
    assert_eq!(bench.typing.text, None);
    bench.typing = Typing::shown();
    bench.page.fields(&mut bench.typing);
    assert_eq!(
        bench.typing.text.as_deref(),
        fake::wallpaper_folder().to_str()
    );
}

// ------------------------------------------------------------- the outputs

#[test]
fn choosing_an_image_for_an_output_stages_only_that_output() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let names = bench.names();
    let before = bench.wallpaper().unwrap_or_default();
    assert_eq!(
        bench.page.current_output().as_deref(),
        Some(fake::OUTPUTS[0])
    );
    // The board picks the second output; the grid then chooses for it.
    bench.click(output_key(1));
    assert_eq!(
        bench.page.current_output().as_deref(),
        Some(fake::OUTPUTS[1])
    );
    bench.click(tile_key(2));
    let after = bench.wallpaper().unwrap_or_default();
    assert_eq!(
        after.outputs.get(fake::OUTPUTS[1]),
        names.get(2),
        "{after:?}"
    );
    assert_eq!(
        after.outputs.get(fake::OUTPUTS[0]),
        before.outputs.get(fake::OUTPUTS[0])
    );
    assert_eq!(after.outputs.len(), 2);
    assert_eq!(
        bench.page.picture_of(fake::OUTPUTS[1]),
        names.get(2).cloned()
    );
    // The unreadable picture has no tile to choose.
    let broken = names.iter().position(|n| n == "broken.png");
    assert!(broken.is_some());
    bench.click(tile_key(broken.unwrap_or_default()));
    assert_eq!(
        bench.page.picture_of(fake::OUTPUTS[1]),
        names.get(2).cloned()
    );
}

#[test]
fn a_picture_that_cannot_be_decoded_has_no_tile() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let names = bench.names();
    let broken = names
        .iter()
        .position(|n| n == "broken.png")
        .unwrap_or(usize::MAX);
    let (tree, _) = laid_out(&bench.page);
    assert!(tree.node_by_key(tile_key(broken)).is_none());
    let shown = (0..names.len())
        .filter(|index| tree.node_by_key(tile_key(*index)).is_some())
        .count();
    assert_eq!(shown, 12);
}

#[test]
fn a_folder_of_only_unreadable_pictures_shows_the_empty_state() {
    let mut bench = Bench::fake();
    bench.page.grid = grid_with(|_, _| None);
    let mut bench = bench.load();
    bench.settle();
    assert!(says(&bench.page, copy::EMPTY_FOLDER));
    assert!(!bench.names().is_empty());
    let (tree, _) = laid_out(&bench.page);
    assert!(tree.node_by_key(tile_key(0)).is_none());
}

#[test]
fn the_choice_of_an_image_is_written_to_shell_json_for_that_output_only() {
    let session = Session::new();
    let folder = session.folder("pictures");
    for name in ["picture-01.png", "picture-02.png", "picture-03.png"] {
        assert!(fs::copy(fixture(name), folder.join(name)).is_ok());
    }
    session.write(
        &session.shell_file(),
        format!(r#"{{"wallpaper":{{"folder":{folder:?},"outputs":{{"DP-1":"picture-01.png"}}}}}}"#)
            .as_bytes(),
    );
    let mut bench = Bench::disk(session).load();
    bench.settle();
    // Outside niri the outputs are those the file already has a choice for.
    assert_eq!(bench.page.state().outputs(), vec!["DP-1".to_owned()]);
    assert!(bench
        .page
        .state()
        .read
        .as_ref()
        .is_some_and(|r| r.outputs.is_err()));
    bench.click(tile_key(1));
    let stored = bench._session.stored_shell().unwrap_or_default();
    assert_eq!(
        stored["wallpaper"]["outputs"]["DP-1"], "picture-02.png",
        "{stored}"
    );
}

/// The darkening drawn over the board's picture of output `index`, if any.
fn board_shade(page: &Page, index: usize) -> Option<f32> {
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (720.0, 1600.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = surface.build(&look, &tree, Instant::now(), |cx| page.view(cx));
    let tile = find(&view, output_key(index))?;
    match &find(tile, Key::named("shade"))?.kind {
        ViewKind::Draw { parts, .. } => parts.first().map(|part| part.ink.alpha),
        _ => None,
    }
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

#[test]
fn the_brightness_slider_dims_the_output_picked_on_the_board() {
    let mut bench = Bench::fake().load();
    bench.settle();
    assert!(says(&bench.page, copy::WALLPAPER_BRIGHTNESS));
    assert!(says(&bench.page, "100 %"));
    let fit = rect_of(&laid_out(&bench.page).0, fit_key());
    let slider = rect_of(&laid_out(&bench.page).0, brightness_key());
    assert!(slider.y > fit.y, "below the fit");
    assert_eq!(board_shade(&bench.page, 0), None);

    let level = brightness_level(70);
    bench
        .page
        .handle(&UiEvent::SliderChanged(brightness_key(), level));
    bench.pump();
    let wallpaper = bench.wallpaper().unwrap_or_default();
    assert_eq!(wallpaper.brightness_of(fake::OUTPUTS[0]), 70);
    assert_eq!(wallpaper.brightness_of(fake::OUTPUTS[1]), 100);
    assert!(says(&bench.page, "70 %"));
    let shade = board_shade(&bench.page, 0).unwrap_or_default();
    assert!((shade - 0.30).abs() < 1e-6, "{shade}");

    bench.click(output_key(1));
    assert!(says(&bench.page, "100 %"), "the other output's own value");
    bench
        .page
        .handle(&UiEvent::SliderChanged(brightness_key(), 0));
    bench.pump();
    let wallpaper = bench.wallpaper().unwrap_or_default();
    assert_eq!(wallpaper.brightness_of(fake::OUTPUTS[1]), 10);
    assert_eq!(wallpaper.brightness_of(fake::OUTPUTS[0]), 70);
}

#[test]
fn the_brightness_is_written_to_shell_json() {
    let session = Session::new();
    session.write(
        &session.shell_file(),
        br#"{"wallpaper":{"outputs":{"DP-1":"a.png"}}}"#,
    );
    let mut bench = Bench::disk(session).load();
    bench.page.handle(&UiEvent::SliderChanged(
        brightness_key(),
        brightness_level(55),
    ));
    bench.pump();
    let stored = bench._session.stored_shell().unwrap_or_default();
    assert_eq!(stored["wallpaper"]["brightness"]["DP-1"], 55, "{stored}");
    assert!(bench.notices.is_empty());
}

#[test]
fn outside_niri_without_a_choice_the_board_has_no_outputs() {
    let bench = Bench::disk(Session::new()).load();
    assert!(bench.page.state().outputs().is_empty());
    assert_eq!(bench.page.current_output(), None);
    assert!(says(&bench.page, copy::NO_OUTPUTS));
}

#[test]
fn outputs_parse_lists_the_enabled_ones_left_to_right() {
    let reply = r#"{"Ok":{"Outputs":{
        "HDMI-A-1":{"name":"HDMI-A-1","logical":{"x":2560,"y":0,"width":1920,"height":1080,"scale":1.0}},
        "DP-1":{"name":"DP-1","logical":{"x":0,"y":0,"width":2560,"height":1440,"scale":1.0}},
        "eDP-1":{"name":"eDP-1","logical":null}}}}"#
        .replace('\n', "");
    assert_eq!(
        outputs::parse(&reply),
        Some(vec!["DP-1".to_owned(), "HDMI-A-1".to_owned()])
    );
}

#[test]
fn outputs_parse_refuses_what_is_not_the_answer() {
    for line in [
        "",
        "not json",
        r#"{"Err":"no"}"#,
        r#"{"Ok":{"Version":"1"}}"#,
        r#"{"Ok":{"Outputs":[]}}"#,
        "[]",
        "null",
    ] {
        assert_eq!(outputs::parse(line), None, "{line}");
    }
    // A name the shell's file cannot hold is left out, and so is a duplicate.
    let reply = r#"{"Ok":{"Outputs":{
        "a/b":{"name":"a/b","logical":{"x":0,"y":0}},
        ".hid":{"logical":{"x":1,"y":0}},
        "X":{"name":"X","logical":{"x":2,"y":0}},
        "Y":{"name":"X","logical":{"x":3,"y":0}}}}}"#
        .replace('\n', "");
    assert_eq!(outputs::parse(&reply), Some(vec!["X".to_owned()]));
}

#[test]
fn outputs_parse_keeps_at_most_sixteen() {
    let many: Vec<String> = (0..40)
        .map(|n| format!(r#""O{n:02}":{{"name":"O{n:02}","logical":{{"x":{n},"y":0}}}}"#))
        .collect();
    let line = format!(r#"{{"Ok":{{"Outputs":{{{}}}}}}}"#, many.join(","));
    let names = outputs::parse(&line).unwrap_or_default();
    assert_eq!(names.len(), celestina_settings::shell_file::MAX_OUTPUTS);
    assert_eq!(names.first().map(String::as_str), Some("O00"));
}

/// A stand-in for niri's socket: answers each connection with `reply`.
fn niri_says(session: &Session, reply: Vec<u8>) -> thread::JoinHandle<()> {
    let path = session.root.path().join("niri.sock");
    let listener = UnixListener::bind(&path);
    assert!(listener.is_ok());
    std::env::set_var("NIRI_SOCKET", &path);
    thread::spawn(move || {
        let Ok(listener) = listener else { return };
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0_u8; 32];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(&reply);
        }
    })
}

#[test]
fn outputs_read_asks_niri_for_them() {
    let session = Session::new();
    let server = niri_says(
        &session,
        b"{\"Ok\":{\"Outputs\":{\"DP-1\":{\"name\":\"DP-1\",\"logical\":{\"x\":0,\"y\":0}}}}}\n"
            .to_vec(),
    );
    assert_eq!(outputs::read(), Ok(vec!["DP-1".to_owned()]));
    assert!(server.join().is_ok());
}

#[test]
fn outputs_read_does_not_follow_a_reply_without_end_or_over_its_bound() {
    let session = Session::new();
    let big = vec![b'x'; usize::try_from(outputs::MAX_REPLY_BYTES).unwrap_or(0) + 4096];
    let server = niri_says(&session, big);
    assert_eq!(outputs::read(), Err(Failure::OutputsUnavailable));
    assert!(server.join().is_ok());
}

#[test]
fn outputs_read_without_niri_is_unavailable() {
    let _session = Session::new();
    assert_eq!(outputs::read(), Err(Failure::OutputsUnavailable));
    std::env::set_var("NIRI_SOCKET", "/nonexistent/niri.sock");
    assert_eq!(outputs::read(), Err(Failure::OutputsUnavailable));
}

/// A stand-in for a niri that accepts and never answers; counts the
/// connections it was offered until it is dropped.
struct Silent {
    listener: UnixListener,
    held: Vec<std::os::unix::net::UnixStream>,
}

impl Silent {
    fn new(session: &Session) -> Silent {
        let path = session.root.path().join("silent.sock");
        let listener = UnixListener::bind(&path);
        assert!(listener.is_ok());
        let Ok(listener) = listener else {
            unreachable!("asserted above")
        };
        assert!(listener.set_nonblocking(true).is_ok());
        std::env::set_var("NIRI_SOCKET", &path);
        Silent {
            listener,
            held: Vec::new(),
        }
    }

    /// The connections made since, read and kept open (so nobody gets EOF).
    fn connections(&mut self) -> usize {
        let mut seen = 0;
        while let Ok((stream, _)) = self.listener.accept() {
            self.held.push(stream);
            seen += 1;
        }
        seen
    }
}

#[test]
fn a_niri_that_never_answers_is_given_up_within_the_total_time() {
    let session = Session::new();
    let mut silent = Silent::new(&session);
    let started = Instant::now();
    let path = session.root.path().join("silent.sock");
    let result = outputs::read_from(&path, Duration::from_millis(300));
    assert_eq!(result, Err(Failure::OutputsUnavailable));
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(silent.connections(), 1);
}

#[test]
fn a_failed_niri_is_not_asked_again_by_every_batch() {
    let session = Session::new();
    let mut silent = Silent::new(&session);
    let mut disk = Disk::with_niri_total(Duration::from_millis(200));
    let started = Instant::now();
    for _ in 0..5 {
        assert_eq!(disk.read().outputs, Err(Failure::OutputsUnavailable));
    }
    // One wait, one connection; the other four reads came from the memory.
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(silent.connections(), 1);
}

// -------------------------------------------------------------- the files

#[test]
fn fake_mode_never_writes_a_file() {
    // The backing the fake mode really gets, not a stand-in: were it the
    // disk's, the changes below would create the files.
    let mut bench = Bench::new(Session::new(), backing(Mode::Fake)).load();
    bench.settle();
    bench.click(segment_key(&scale_key(), 3));
    bench.click(motion_key());
    bench.click(segment_key(&fit_key(), 2));
    bench.click(tile_key(4));
    bench.enter_folder(&fixture("../wallpapers-empty").to_string_lossy());
    assert_eq!(
        bench.page.state().appearance().map(|a| a.text_scale),
        Some(TextScale::Larger)
    );
    assert!(bench.notices.is_empty(), "{:?}", bench.notices);
    // Nothing exists under the session's configuration, which the real
    // backing would have created to write.
    assert!(!bench._session.root.path().join("config").exists());
}

#[test]
fn a_malformed_file_is_read_as_defaults_and_never_overwritten() {
    // Text the reader does not accept, and bytes that are not text: both
    // are shown as the defaults, and a change is refused with a notice,
    // because a save would write defaults over values the file may hold.
    for (what, bytes) in [
        (
            "malformed",
            b"reduced_motion = true\ntext_scale = = \"large\n".to_vec(),
        ),
        (
            "repeated key",
            b"reduced_motion = true\nreduced_motion = false\n".to_vec(),
        ),
        ("not text", b"reduced_motion = true\n\xff\xfe".to_vec()),
    ] {
        let session = Session::new();
        session.write(&session.appearance_file(), &bytes);
        let mut bench = Bench::disk(session).load();
        assert_eq!(
            bench.page.state().appearance().map(|a| a.text_scale),
            Some(TextScale::Normal),
            "{what}"
        );
        bench.click(segment_key(&scale_key(), 3));
        bench.click(motion_key());
        let kept = fs::read(bench._session.appearance_file()).unwrap_or_default();
        assert_eq!(kept, bytes, "{what}");
        // One notice for the two refusals, and it says why.
        assert_eq!(bench.notices.len(), 1, "{what}: {:?}", bench.notices);
        assert_eq!(
            bench.notices[0].text,
            copy::appearance_failure(&Failure::AppearanceUnreadable)
        );
        // What the page shows is what the file holds: the edits are gone.
        assert_eq!(
            bench.page.state().appearance().map(|a| a.text_scale),
            Some(TextScale::Normal),
            "{what}"
        );
    }
}

#[test]
fn a_failure_is_said_again_only_after_a_change_that_worked() {
    let session = Session::new();
    let damaged = b"text_scale = = \"large\n";
    session.write(&session.appearance_file(), damaged);
    let mut bench = Bench::disk(session).load();
    // Three refused clicks, each answered on its own: one notice.
    for _ in 0..3 {
        bench.click(motion_key());
    }
    assert_eq!(bench.notices.len(), 1, "{:?}", bench.notices);
    // A read that changes nothing does not re-arm it.
    bench.page.shown();
    bench.pump();
    bench.click(motion_key());
    assert_eq!(bench.notices.len(), 1, "{:?}", bench.notices);
    // The file is mended and a change works; breaking it again is said again.
    bench._session.write(
        &bench._session.appearance_file(),
        b"reduced_motion = false\n",
    );
    bench.click(segment_key(&scale_key(), 2));
    assert_eq!(load_stored().text_scale, TextScale::Large);
    bench
        ._session
        .write(&bench._session.appearance_file(), damaged);
    bench.click(motion_key());
    assert_eq!(bench.notices.len(), 2, "{:?}", bench.notices);
}

#[test]
fn shell_json_that_cannot_be_read_is_never_touched() {
    for (what, bytes) in [
        ("garbage", b"{ this is not json".to_vec()),
        ("truncated", br#"{"wallpaper":{"folder":"#.to_vec()),
        (
            "too large",
            vec![b' '; celestina_settings::shell_file::MAX_FILE_BYTES + 1],
        ),
    ] {
        let session = Session::new();
        session.write(&session.shell_file(), &bytes);
        let mut bench = Bench::disk(session).load();
        assert!(
            matches!(
                bench.page.state().wallpaper(),
                Some(Err(Failure::ShellUnreadable))
            ),
            "{what}"
        );
        assert!(
            says(&bench.page, copy::READING_APPEARANCE) || !shown_texts(&bench.page).is_empty()
        );
        bench.click(segment_key(&fit_key(), 1));
        bench.click(tile_key(0));
        assert_eq!(bench.notices.len(), 1, "{what}: {:?}", bench.notices);
        let kept = fs::read(bench._session.shell_file()).unwrap_or_default();
        assert_eq!(kept, bytes, "{what}");
    }
}

#[test]
fn shell_json_that_is_a_directory_or_missing_or_has_unknown_keys() {
    // A directory where the file should be.
    let session = Session::new();
    assert!(fs::create_dir_all(session.shell_file()).is_ok());
    let mut disk = Disk::default();
    let read = disk.read();
    assert_eq!(read.wallpaper.err(), Some(Failure::ShellUnreadable));
    assert_eq!(
        disk.apply(&Change::Mode(Fit::Fit)),
        Err(Failure::ShellUnreadable)
    );
    drop(session);
    // Missing: the defaults, and a change creates the file.
    let session = Session::new();
    let mut disk = Disk::default();
    assert_eq!(
        disk.read().wallpaper.ok(),
        Some(WallpaperSettings::default())
    );
    assert_eq!(disk.apply(&Change::Mode(Fit::Fit)), Ok(()));
    assert_eq!(
        session
            .stored_shell()
            .map(|v| v["wallpaper"]["mode"].clone()),
        Some(serde_json::Value::from("fit"))
    );
    drop(session);
    // Unknown keys and values of the wrong type are the defaults.
    let session = Session::new();
    session.write(
        &session.shell_file(),
        br#"{"future":[1,2],"wallpaper":{"mode":"sideways","folder":7,"extra":true}}"#,
    );
    let mut disk = Disk::default();
    assert_eq!(
        disk.read().wallpaper.ok(),
        Some(WallpaperSettings::default())
    );
}

#[test]
fn a_change_the_files_refuse_is_one_notice_and_the_read_tells_the_truth() {
    let session = Session::new();
    session.write(&session.shell_file(), b"not json");
    let mut bench = Bench::disk(session).load();
    for _ in 0..3 {
        bench
            .page
            .handle(&UiEvent::Click(segment_key(&fit_key(), 1)));
    }
    bench.pump();
    // Three refusals of one batch say it once.
    assert_eq!(bench.notices.len(), 1, "{:?}", bench.notices);
    assert_eq!(
        bench.notices[0].text,
        copy::appearance_failure(&Failure::ShellUnreadable)
    );
    // The edits are gone from what is shown.
    assert!(matches!(
        bench.page.state().wallpaper(),
        Some(Err(Failure::ShellUnreadable))
    ));
}

// ----------------------------------------------------------------- scans

/// A grid that has taken the listing of `folder` and decoded every tile with
/// `decode`, and the painter that took them.
fn settled(
    folder: &Path,
    decode: impl Fn(&Path, (u32, u32)) -> Option<Decoded> + Send + Sync + 'static,
) -> (Grid, Painter) {
    let mut grid = grid_with(decode);
    let mut painter = Painter::default();
    grid.begin(folder.to_owned(), 1);
    grid.apply(Msg::Listed {
        scan: 1,
        result: wallpaper::list(folder),
    });
    settle_grid(&mut grid, &mut painter);
    (grid, painter)
}

#[test]
fn the_decoders_are_bounded() {
    let session = Session::new();
    let folder = session.folder("many");
    picture_files(&folder, 24);
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (now_active, now_peak) = (Arc::clone(&active), Arc::clone(&peak));
    let (grid, painter) = settled(&folder, move |_, _| {
        let now = now_active.fetch_add(1, Ordering::SeqCst) + 1;
        now_peak.fetch_max(now, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(15));
        now_active.fetch_sub(1, Ordering::SeqCst);
        tile((2, 2))
    });
    assert_eq!(painter.uploads, 24);
    assert!(!grid.decoding());
    let peak = peak.load(Ordering::SeqCst);
    assert!((2..=DECODERS).contains(&peak), "{peak}");
    assert_eq!(DECODERS, 4);
}

#[test]
fn a_scan_that_is_cancelled_stops_decoding() {
    let session = Session::new();
    let folder = session.folder("cancel");
    picture_files(&folder, 40);
    let started = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&started);
    let mut grid = grid_with(move |_, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(5));
        tile((2, 2))
    });
    let mut painter = Painter::default();
    grid.begin(folder.clone(), 1);
    grid.apply(Msg::Listed {
        scan: 1,
        result: wallpaper::list(&folder),
    });
    while started.load(Ordering::SeqCst) == 0 {
        thread::sleep(Duration::from_millis(1));
    }
    // Another folder: what the first asked for is dropped.
    grid.begin(session.folder("other"), 2);
    let at_cancel = started.load(Ordering::SeqCst);
    thread::sleep(Duration::from_millis(150));
    grid.images(&mut painter);
    let after = started.load(Ordering::SeqCst);
    // Only the decodes under way when it was cancelled finish.
    assert!(after <= at_cancel + DECODERS, "{at_cancel} then {after}");
    assert!(after < 40, "{after}");
    assert_eq!(painter.uploads, 0);
}

#[test]
fn a_scan_skips_what_the_grid_already_has() {
    let session = Session::new();
    let folder = session.folder("skip");
    picture_files(&folder, 4);
    let decoded = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
    let seen = Arc::clone(&decoded);
    let (mut grid, mut painter) = settled(&folder, move |path, _| {
        seen.lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(path.to_owned());
        tile((2, 2))
    });
    assert_eq!(painter.uploads, 4);
    // The same folder, listed again: nothing is decoded twice.
    grid.begin(folder.clone(), 2);
    grid.apply(Msg::Listed {
        scan: 2,
        result: wallpaper::list(&folder),
    });
    settle_grid(&mut grid, &mut painter);
    let decoded = decoded
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    assert_eq!(decoded.len(), 4, "{decoded:?}");
    assert_eq!(painter.uploads, 4);
}

#[test]
fn a_folder_of_awkward_files_lists_only_regular_pictures_and_decodes_the_rest_safely() {
    let session = Session::new();
    let folder = session.folder("awkward");
    // A real picture, a truncated one, a text file called .png, a huge sparse
    // file, a symlink loop, a dangling link, a directory called .png, and a
    // file that is no picture by its name.
    let good = fs::read(fixture("picture-01.png")).unwrap_or_default();
    assert!(!good.is_empty());
    assert!(fs::write(folder.join("good.png"), &good).is_ok());
    assert!(fs::write(folder.join("truncated.png"), &good[..good.len() / 3]).is_ok());
    assert!(fs::write(folder.join("text.png"), b"hello, not a picture").is_ok());
    let huge = fs::File::create(folder.join("huge.png"));
    assert!(huge.is_ok_and(|f| f.set_len(300 * 1024 * 1024).is_ok()));
    assert!(symlink(folder.join("loop.png"), folder.join("loop.png")).is_ok());
    assert!(symlink(folder.join("gone.png"), folder.join("dangling.png")).is_ok());
    assert!(fs::create_dir(folder.join("dir.png")).is_ok());
    assert!(fs::write(folder.join("notes.txt"), b"x").is_ok());
    assert!(fs::write(folder.join(".hidden.png"), &good).is_ok());
    let listing = wallpaper::list(&folder);
    assert_eq!(
        listing.map(|l| l.names),
        Ok(vec![
            "good.png".to_owned(),
            "huge.png".to_owned(),
            "text.png".to_owned(),
            "truncated.png".to_owned()
        ])
    );
    // The real decoder: the good one is a tile, the others fail, the grid
    // settles.
    let (posted, inbox) = channel();
    wallpaper::scan(&folder, 7, |msg| {
        let _ = posted.send(msg);
    });
    let mut grid = Grid::default();
    let mut painter = Painter::default();
    grid.begin(folder.clone(), 7);
    for msg in inbox.try_iter() {
        grid.apply(msg);
    }
    settle_grid(&mut grid, &mut painter);
    let outcome: Vec<bool> = ["good.png", "huge.png", "text.png", "truncated.png"]
        .iter()
        .map(|name| matches!(grid.thumb_of(name), Some(ThumbState::Ready(_))))
        .collect();
    assert_eq!(outcome, vec![true, false, false, false]);
    assert_eq!(grid.thumb_of("huge.png"), Some(ThumbState::Failed));
}

#[test]
fn an_empty_folder_and_a_missing_one() {
    let session = Session::new();
    let empty = session.folder("empty");
    assert_eq!(wallpaper::list(&empty).map(|l| l.names), Ok(Vec::new()));
    assert_eq!(
        wallpaper::list(&empty.join("missing")),
        Err(Failure::FolderUnreadable)
    );
    // A file where a folder should be.
    let file = empty.join("file");
    assert!(fs::write(&file, b"x").is_ok());
    assert_eq!(wallpaper::list(&file), Err(Failure::FolderUnreadable));
}

#[test]
fn a_folder_of_thousands_offers_the_first_in_name_order_and_says_so() {
    let session = Session::new();
    let folder = session.folder("big");
    picture_files(&folder, MAX_TILES + 5);
    let listing = wallpaper::list(&folder);
    assert!(listing.as_ref().is_ok_and(|l| l.truncated));
    let names = listing.map(|l| l.names).unwrap_or_default();
    assert_eq!(names.len(), MAX_TILES);
    assert_eq!(names.first().map(String::as_str), Some("p00.png"));
}

#[test]
fn the_pictures_stay_on_a_new_listing_of_the_same_folder_and_go_with_another() {
    // `z.png` decodes once the gate opens.
    let gate = Arc::new(AtomicBool::new(false));
    let held = Arc::clone(&gate);
    let requested = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&requested);
    let mut grid = grid_with(move |path, _| {
        counted.fetch_add(1, Ordering::SeqCst);
        if path.ends_with("z.png") {
            let end = Instant::now() + Duration::from_secs(3);
            while !held.load(Ordering::Relaxed) && Instant::now() < end {
                thread::sleep(Duration::from_millis(1));
            }
        }
        tile((2, 2))
    });
    let mut painter = Painter::default();
    grid.begin(PathBuf::from("/a"), 1);
    list_into(&mut grid, 1, &["x.png", "y.png"]);
    settle_grid(&mut grid, &mut painter);
    assert_eq!((painter.uploads, painter.live.len()), (2, 2));
    // The same folder again: the grid keeps its textures, the listing asks
    // for the new picture only, and no upload repeats.
    grid.begin(PathBuf::from("/a"), 2);
    list_into(&mut grid, 2, &["x.png", "y.png", "z.png"]);
    grid.images(&mut painter);
    assert_eq!((painter.uploads, painter.live.len()), (2, 2));
    assert_eq!(grid.thumb_of("z.png"), Some(ThumbState::Loading));
    // A stale listing of the first scan counts for nothing.
    list_into(&mut grid, 1, &["q.png"]);
    assert_eq!(grid.thumb_of("q.png"), None);
    assert_eq!(grid.thumb_of("z.png"), Some(ThumbState::Loading));
    gate.store(true, Ordering::Relaxed);
    settle_grid(&mut grid, &mut painter);
    assert!(matches!(grid.thumb_of("z.png"), Some(ThumbState::Ready(_))));
    assert_eq!(requested.load(Ordering::SeqCst), 3);
    // Another folder frees every texture at the next frame.
    grid.begin(PathBuf::from("/b"), 3);
    assert_eq!(grid.releases_waiting(), 3);
    grid.images(&mut painter);
    assert!(painter.live.is_empty());
    assert_eq!(grid.view(), &Shown::Listing);
}

#[test]
fn a_listing_that_drops_a_picture_frees_its_texture() {
    let mut grid = grid_with(|_, _| tile((2, 2)));
    let mut painter = Painter::default();
    grid.begin(PathBuf::from("/a"), 1);
    list_into(&mut grid, 1, &["x.png", "y.png"]);
    settle_grid(&mut grid, &mut painter);
    grid.begin(PathBuf::from("/a"), 2);
    list_into(&mut grid, 2, &["y.png"]);
    grid.images(&mut painter);
    assert_eq!(painter.live.len(), 1);
    grid.clear();
    grid.images(&mut painter);
    assert!(painter.live.is_empty());
    assert_eq!(grid.view(), &Shown::Idle);
}

#[test]
fn a_scan_that_dies_ends_the_grid_in_an_error_and_its_tiles_in_failed() {
    let mut grid = Grid::default();
    grid.begin(PathBuf::from("/a"), 1);
    grid.apply(Msg::ScanLost { scan: 1 });
    assert_eq!(grid.view(), &Shown::Failed(Failure::Worker));
    grid.begin(PathBuf::from("/a"), 2);
    list_into(&mut grid, 2, &["x.png"]);
    grid.apply(Msg::ScanLost { scan: 2 });
    assert_eq!(grid.thumb_of("x.png"), Some(ThumbState::Failed));
    // A scan that panics posts it from its own thread.
    let (posted, inbox) = channel();
    let post = move |msg| {
        if matches!(msg, Msg::Listed { .. }) {
            std::panic::resume_unwind(Box::new("a post that fails"));
        }
        let _ = posted.send(msg);
    };
    let session = Session::new();
    let folder = session.folder("dies");
    picture_files(&folder, 1);
    let outcome = thread::scope(|scope| {
        scope
            .spawn(|| {
                wallpaper::scan(&folder, 9, post);
            })
            .join()
    });
    assert!(outcome.is_err());
    assert!(inbox
        .try_iter()
        .any(|m| matches!(m, Msg::ScanLost { scan: 9 })));
}

#[test]
fn a_listing_that_never_comes_ends_in_an_error_with_retry() {
    // The scan's answers are never taken: the listing never comes.
    let mut bench = Bench::fake().load();
    assert_eq!(bench.page.grid.view(), &Shown::Listing);
    let t0 = Instant::now();
    assert!(bench.page.tick(t0));
    assert!(!bench.page.tick(t0 + LISTING_DEADLINE));
    // The posts of the real scan are not taken: the grid has given up.
    assert_eq!(
        bench.page.grid.view(),
        &Shown::Failed(Failure::FolderUnreadable)
    );
    let (tree, _) = laid_out(&bench.page);
    assert!(rect_of(&tree, grid_retry_key()).w > 0.0);
    bench.click(grid_retry_key());
    bench.settle();
    assert!(matches!(bench.page.grid.view(), Shown::Ready { .. }));
}

// ----------------------------------------------------------- the worker

#[test]
fn the_first_read_that_never_comes_ends_in_an_error_with_retry() {
    let mut bench = Bench::fake();
    let t0 = Instant::now();
    assert!(bench.page.tick(t0));
    assert!(bench.page.state().loading());
    assert!(bench
        .page
        .tick(t0 + FIRST_READ_DEADLINE - Duration::from_secs(1)));
    assert!(!bench.page.tick(t0 + FIRST_READ_DEADLINE));
    assert_eq!(bench.page.state().error(), Some(&Failure::Worker));
    assert!(bench.page.status().is_some());
    let (tree, _) = laid_out(&bench.page);
    let retry = rect_of(&tree, retry_key());
    assert!(retry.w > 0.0);
    // Retry starts a new worker (the stuck one is stopped), whose answer the
    // page takes.
    bench.page.handle(&UiEvent::Click(retry_key()));
    assert!(bench.page.state().loading());
    let end = Instant::now() + Duration::from_secs(3);
    while bench.page.state().loading() && Instant::now() < end {
        while let Ok(Message::Section(msg)) = bench.posts.try_recv() {
            bench.deliver(msg);
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(bench.page.state().error().is_none());
    assert!(!bench.page.state().loading());
    assert!(bench.page.status().is_none());
    // The stuck worker's late answer (its epoch is older) counts for nothing.
    let stale = Msg::Lost { epoch: 1 };
    bench.deliver(SectionMessage::Appearance(stale));
    assert!(bench.page.state().error().is_none());
}

/// A backing whose read panics.
struct Dying;

impl Backing for Dying {
    fn read(&mut self) -> Reading {
        std::panic::resume_unwind(Box::new("a backing that fails"))
    }

    fn apply(&mut self, _: &Change) -> Result<(), Failure> {
        Ok(())
    }
}

#[test]
fn a_worker_thread_that_dies_turns_the_page_to_its_error() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    let thread = thread::spawn(move || {
        let mut engine = Engine::new(Box::new(Dying), 1);
        serve(&mut engine, &inbox, |msg| {
            let _ = posted.send(msg);
        });
    });
    assert!(commands.send(Command::Refresh).is_ok());
    let lost = out.recv_timeout(Duration::from_secs(3));
    assert!(thread.join().is_err());
    let mut page = Page::linked(Link::new(commands), 1, Workers::new());
    assert!(matches!(lost, Ok(Msg::Lost { epoch: 1 })), "{lost:?}");
    if let Ok(msg) = lost {
        page.message(SectionMessage::Appearance(msg));
    }
    assert_eq!(page.state().error(), Some(&Failure::Worker));
    let (tree, _) = laid_out(&page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
}

#[test]
fn a_page_whose_worker_cannot_start_shows_the_error_and_not_a_hang() {
    // No loop to post to.
    let mut page = Page::new(Mode::Fake, Workers::new());
    page.shown();
    assert_eq!(page.state().error(), Some(&Failure::Worker));
    let (tree, _) = laid_out(&page);
    assert!(rect_of(&tree, retry_key()).w > 0.0);
    // Every worker place taken.
    let workers = Workers::new();
    let (_unused, _inbox) = channel::<Message>();
    workers.connect_with(|| Box::new(|_| {}));
    let (release, held) = channel::<()>();
    let held = Arc::new(Mutex::new(held));
    for _ in 0..crate::worker::MAX_RUNNING {
        let held = Arc::clone(&held);
        assert!(workers
            .serve(move |_| {
                let _ = held.lock().map(|rx| rx.recv());
            })
            .is_ok());
    }
    let mut page = Page::new(Mode::Fake, workers);
    page.shown();
    assert_eq!(page.state().error(), Some(&Failure::Busy));
    drop(release);
}

#[test]
fn a_failure_of_another_worker_says_nothing_and_a_burst_says_it_once() {
    let mut state = State::new();
    state.epoch = 3;
    let refused = |epoch| Msg::Failed {
        epoch,
        failure: Failure::ShellWrite,
    };
    assert!(state.apply(refused(2)).is_none());
    assert_eq!(state.apply(refused(3)), Some(Failure::ShellWrite));
    assert!(state.apply(refused(3)).is_none());
    assert!(state.apply(refused(3)).is_none());
    // A good read re-arms the notice.
    let read = Msg::Loaded {
        epoch: 3,
        applied: 0,
        done: true,
        read: Box::new(Memory::scripted(false).read()),
    };
    assert!(state.apply(read).is_none());
    assert_eq!(state.apply(refused(3)), Some(Failure::ShellWrite));
}

#[test]
fn an_edit_stays_on_screen_until_an_answer_includes_it() {
    let mut bench = Bench::fake().load();
    bench
        .page
        .handle(&UiEvent::Click(segment_key(&scale_key(), 3)));
    // Not answered yet: shown as chosen.
    assert_eq!(
        bench.page.state().appearance().map(|a| a.text_scale),
        Some(TextScale::Larger)
    );
    bench.pump();
    assert_eq!(
        bench.page.state().appearance().map(|a| a.text_scale),
        Some(TextScale::Larger)
    );
    assert!(bench.page.state().pending.is_empty());
}

#[test]
fn a_page_that_is_dropped_stops_its_worker() {
    let (commands, inbox) = channel();
    let page = Page::linked(Link::new(commands), 1, Workers::new());
    drop(page);
    assert_eq!(inbox.try_recv(), Ok(Command::Stop));
}

#[test]
fn a_stop_ends_the_worker_before_it_answers() {
    let (commands, inbox) = channel();
    let (posted, out) = channel();
    assert!(commands.send(Command::Refresh).is_ok());
    assert!(commands.send(Command::Stop).is_ok());
    let mut engine = Engine::new(Box::new(Memory::scripted(false)), 1);
    serve(&mut engine, &inbox, |msg| {
        let _ = posted.send(msg);
    });
    assert!(out.try_recv().is_err());
}

// ------------------------------------------------------------ the window

#[test]
fn the_shortcut_and_a_click_on_the_nav_item_start_the_worker() {
    for click in [false, true] {
        let session = Session::new();
        let workers = Workers::new();
        let (posts, inbox) = channel();
        workers.connect_with(move || {
            let posts = posts.clone();
            Box::new(move |message| {
                let _ = posts.send(message);
            })
        });
        let mut app = Cuprita::with_workers(Mode::Fake, workers.clone());
        assert_eq!(workers.running(), 0);
        if click {
            assert_eq!(
                app.on_event(UiEvent::Click(nav::item_key(Section::Appearance))),
                Reaction::Yes
            );
        } else {
            assert!(app.on_shortcut(Section::Appearance.shortcut_id()));
        }
        assert!(workers.running() >= 1, "click: {click}");
        // The answer reaches the page and the field is filled once a frame
        // shows it.
        let end = Instant::now() + Duration::from_secs(3);
        let mut typing = Typing::shown();
        while typing.text.as_deref() != fake::wallpaper_folder().to_str() && Instant::now() < end {
            if let Ok(Message::Section(msg)) = inbox.recv_timeout(Duration::from_millis(50)) {
                assert!(app.on_section_message(msg).is_none());
            }
            app.on_fields(&mut typing);
        }
        assert_eq!(
            typing.text.as_deref(),
            fake::wallpaper_folder().to_str(),
            "click: {click}"
        );
        assert_eq!(app.page_status(), None);
        drop(app);
        drop(session);
    }
}

// --------------------------------------------------------------- layout

#[test]
fn the_tiles_have_room_around_them_for_the_focus_ring() {
    let mut bench = Bench::fake().load();
    bench.settle();
    let (tree, _) = laid_out(&bench.page);
    let grid = rect_of(&tree, Key::named("cuprita-appearance-grid"));
    // Tile 0 is the unreadable picture and has no node.
    let first = rect_of(&tree, tile_key(1));
    let second = rect_of(&tree, tile_key(2));
    let below = rect_of(&tree, tile_key(5));
    assert!(first.w > 0.0 && first.h > 0.0);
    // The ring is drawn outside the tile (3 px at most): the grid's own
    // padding and its gaps leave room for it on every side.
    assert!(first.x - grid.x >= 3.0, "{first:?} in {grid:?}");
    assert!(
        second.x - (first.x + first.w) >= 3.0,
        "{first:?} {second:?}"
    );
    assert!(below.y - (first.y + first.h) >= 3.0, "{first:?} {below:?}");
    assert!(
        second.x + second.w + 3.0 <= grid.x + grid.w,
        "{second:?} in {grid:?}"
    );
}

#[test]
fn wallpapers_span_the_content() {
    use celestina_app_kit::grid::GridLayout;
    let mut bench = Bench::fake().load();
    bench.settle();
    let window = (2560.0, 1440.0);
    let (tree, _) = laid_out_at(&bench.page, window);
    let band = rect_of(
        &tree,
        Key::named("cuprita-appearance-wallpapers-band-content"),
    );
    assert_eq!(
        band.w,
        crate::cards::content_width(&Theme::dark(), window.0)
    );
    assert!(band.w > 760.0, "{band:?}");
    let layout = GridLayout {
        min_cell: 176.0,
        max_cell: 260.0,
        gap: 8.0,
        aspect: 16.0 / 9.0,
    };
    let first = rect_of(&tree, tile_key(1));
    assert_eq!(first.w, layout.cell_size(band.w - 16.0).0);
}

#[test]
fn every_state_of_the_page_builds_and_lays_out() {
    // Loading.
    let bench = Bench::fake();
    let (tree, _) = laid_out(&bench.page);
    assert!(tree
        .node_by_key(Key::named("cuprita-appearance-loading-text"))
        .is_some());
    // Loaded, listing, ready.
    let mut bench = bench.load();
    let (tree, _) = laid_out(&bench.page);
    assert!(tree
        .node_by_key(Key::named("cuprita-appearance-grid"))
        .is_some());
    bench.settle();
    let (tree, _) = laid_out(&bench.page);
    assert!(rect_of(&tree, scale_key()).w > 0.0);
    assert!(rect_of(&tree, fit_key()).w > 0.0);
    assert!(rect_of(&tree, motion_key()).w > 0.0);
    assert!(rect_of(&tree, output_key(0)).w > 0.0);
    assert!(rect_of(&tree, output_key(1)).w > 0.0);
    // The page says what it is for.
    for wanted in [
        copy::WALLPAPER,
        copy::TEXT_AND_MOTION,
        copy::FIT,
        copy::TEXT_SIZE,
    ] {
        assert!(says(&bench.page, wanted), "{wanted}");
    }
}

#[test]
fn the_state_shows_a_read_only_the_scripted_outputs() {
    // The scripted session: two outputs, the first with a picture.
    let bench = Bench::fake().load();
    assert_eq!(
        bench.page.state().outputs(),
        fake::OUTPUTS
            .iter()
            .map(|n| (*n).to_owned())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        bench.page.picture_of(fake::OUTPUTS[0]).as_deref(),
        Some("picture-01.png")
    );
    assert_eq!(bench.page.picture_of(fake::OUTPUTS[1]), None);
    let _ = Fit::Fill;
}

#[test]
fn density_segment_saves_and_previews() {
    let mut bench = Bench::disk(Session::new()).load();
    let compact = segment_key(&density_key(), 0);
    bench.page.handle(&UiEvent::Click(compact));
    let shown = |page: &Page| page.state().appearance().map(|a| a.density);
    assert_eq!(
        shown(&bench.page),
        Some(Density::Compact),
        "before the save"
    );
    bench.pump();
    assert_eq!(load_stored().density, Density::Compact);
    assert_eq!(shown(&bench.page), Some(Density::Compact));
    assert!(bench.notices.is_empty());
}

/// niri's material file under the session, its directory made.
fn compositor_file(session: &Session) -> PathBuf {
    let niri = session.root.path().join("config").join("niri");
    assert!(fs::create_dir_all(&niri).is_ok());
    niri.join("celestina-material.kdl")
}

#[test]
fn roundness_writes_the_compositor_file() {
    let session = Session::new();
    let file = compositor_file(&session);
    let mut bench = Bench::disk(session).load();
    bench.click(segment_key(&roundness_key(), 0));
    assert_eq!(load_stored().roundness, Roundness::Straight);
    assert_eq!(
        fs::read_to_string(file).ok(),
        Some(render_niri_material(
            &load_material(),
            Roundness::Straight,
            ScreenCorners::default()
        ))
    );
    assert!(bench.notices.is_empty());
}

#[test]
fn material_save_keeps_the_roundness() {
    let session = Session::new();
    let file = compositor_file(&session);
    let mut bench = Bench::disk(session).load();
    bench.click(segment_key(&roundness_key(), 1));
    let mut material = load_material();
    material.colors.accent = [1, 2, 3];
    assert!(MaterialDisk.write(&material).is_ok());
    assert_eq!(load_stored().roundness, Roundness::Soft);
    assert_eq!(
        fs::read_to_string(file).ok(),
        Some(render_niri_material(
            &load_material(),
            Roundness::Soft,
            ScreenCorners::default()
        ))
    );
}

#[test]
fn the_screen_card_says_straight_and_its_switch_waits_for_a_curve() {
    let mut bench = Bench::fake().load();
    bench.settle();
    for wanted in [
        copy::SCREEN,
        copy::CORNER_CURVE,
        copy::CORNERS_STRAIGHT,
        copy::CORNERS_FULLSCREEN,
        copy::CORNERS_FULLSCREEN_DETAIL,
    ] {
        assert!(says(&bench.page, wanted), "{wanted}");
    }
    let tree = laid_out(&bench.page).0;
    assert!(rect_of(&tree, corner_radius_key()).y < rect_of(&tree, fit_key()).y);
    let shown = |page: &Page| page.state().appearance().map(|a| a.corners);
    bench.click(corners_fullscreen_key());
    assert_eq!(
        shown(&bench.page),
        Some(ScreenCorners::default()),
        "disabled"
    );

    bench
        .page
        .handle(&UiEvent::SliderChanged(corner_radius_key(), 12));
    bench.pump();
    assert!(says(&bench.page, "24 px"));
    bench.click(corners_fullscreen_key());
    assert_eq!(shown(&bench.page).map(|c| c.over_fullscreen), Some(true));
}

#[test]
fn the_corners_write_the_compositor_file_and_straight_takes_the_block_away() {
    let session = Session::new();
    let file = compositor_file(&session);
    let mut bench = Bench::disk(session).load();
    bench.page.handle(&UiEvent::SliderChanged(
        corner_radius_key(),
        corner_level(CornerRadius::new(24)),
    ));
    bench.pump();
    bench.click(corners_fullscreen_key());
    let text = fs::read_to_string(&file).unwrap_or_default();
    assert!(
        text.ends_with("screen-corners {\n    radius 24\n    over-fullscreen\n}\n"),
        "{text}"
    );
    assert_eq!(load_stored().corners.radius, corner_at(12));

    bench
        .page
        .handle(&UiEvent::SliderChanged(corner_radius_key(), 0));
    bench.pump();
    let text = fs::read_to_string(&file).unwrap_or_default();
    assert!(!text.contains("screen-corners"), "{text}");
    assert!(bench.notices.is_empty());
}

#[test]
fn a_corner_that_cannot_reach_niris_file_is_said() {
    // No niri directory under the session.
    let mut bench = Bench::disk(Session::new()).load();
    bench
        .page
        .handle(&UiEvent::SliderChanged(corner_radius_key(), 4));
    bench.pump();
    assert_eq!(
        bench.notices.first().map(|n| n.text.as_str()),
        Some(copy::appearance_failure(&Failure::Compositor))
    );
}

#[test]
fn the_motion_and_scroll_choices_are_saved() {
    let mut bench = Bench::disk(Session::new()).load();
    bench.click(segment_key(&speed_key(), 3));
    bench.settle();
    bench.click(segment_key(&content_change_key(), 1));
    bench.settle();
    bench.click(segment_key(&edge_key(), 2));
    bench.settle();
    bench
        .page
        .handle(&UiEvent::SliderChanged(edge_height_key(), 1));
    bench.settle();
    bench.page.handle(&UiEvent::SliderChanged(shade_key(), 2));
    bench.settle();
    let stored = load_stored();
    assert_eq!(stored.animation_speed, AnimationSpeed::Slow);
    assert_eq!(stored.content_change, ContentChange::Instant);
    assert_eq!(stored.scroll_edge, ScrollEdgeMode::Shade);
    assert_eq!(stored.scroll_edge_height, height_at(1));
    assert_eq!(stored.scroll_shade, shade_at(2));
    assert_eq!(height_level(stored.scroll_edge_height), 1);
    assert_eq!(shade_level(stored.scroll_shade), 2);
}
