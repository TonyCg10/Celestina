//! The control centre's state machine, the pause publisher and the helpers
//! that read `/proc`, without a compositor.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use melibea_client::SuspendedWindow;
use pirita_core::ids::ProgramId;

use super::actions::{others_using_prefix, run_id_of, CloseCtx};
use super::{
    Bridge, Card, Command, Confirm, Effect, Facts, Input, Model, Msg, Phase, Press, Publisher, Side,
};
use crate::run::state::{Ask, LiveState, Marker};
use celestina_app::{ControlSurface, SurfaceLook};
use celestina_paint::{IconKey, Theme};
use celestina_ui::{Key, Tree, View, ViewKind};
use pirita_io::pad::{Dir, PadEvent, PadKind};
use pirita_io::paths::Dirs;
use pirita_io::watch::guide;
use pirita_io::watch::pause::{PauseState, Tracker};
use pirita_io::watch::session::Totals;

fn shown(window_id: Option<u64>) -> Model {
    let mut model = Model::new(Facts {
        name: "Victoria 3".into(),
        detail: "Juegos · Proton-CachyOS".into(),
        today: 3900,
        total: 41 * 3600,
    });
    assert_eq!(model.message(Msg::Paused { window_id }), Effect::Show);
    model
}

#[test]
fn centre_focus_starts_on_resume() {
    let mut model = shown(Some(7));
    assert_eq!(model.focus, Card::Resume);
    assert_eq!(
        model.handle(Input::Move(Side::Right)),
        Effect::Focus(Card::Close.key())
    );
    assert_eq!(
        model.handle(Input::Move(Side::Right)),
        Effect::Focus(Card::Console.key())
    );
    assert_eq!(model.handle(Input::Move(Side::Right)), Effect::None);
    // A later pause starts on "Seguir" again.
    assert_eq!(model.message(Msg::Resumed), Effect::None);
    assert_eq!(model.message(Msg::Hide), Effect::Hide);
    assert_eq!(
        model.message(Msg::Paused { window_id: Some(8) }),
        Effect::Show
    );
    assert_eq!(model.focus, Card::Resume);
    assert_eq!(model.handle(Input::Move(Side::Left)), Effect::None);
}

#[test]
fn escape_resumes() {
    let mut model = shown(Some(7));
    assert_eq!(
        model.handle(Input::Back),
        Effect::Run(Command::Resume { window_id: Some(7) })
    );
    let mut model = shown(None);
    assert_eq!(
        model.handle(Input::Back),
        Effect::Run(Command::Resume { window_id: None })
    );
    // The gamepad's B is the same key.
    assert_eq!(
        model.message(Msg::Pad(PadKind::Generic, PadEvent::Back)),
        Effect::Run(Command::Resume { window_id: None })
    );
    // Accept on the focused "Seguir" too.
    assert_eq!(
        model.message(Msg::Pad(PadKind::Generic, PadEvent::Accept)),
        Effect::Run(Command::Resume { window_id: None })
    );
}

#[test]
fn close_asks_first() {
    let mut model = shown(Some(7));
    assert_eq!(
        model.handle(Input::Press(Press::Card(Card::Close))),
        Effect::None
    );
    assert_eq!(model.confirm(), Some(Confirm::Cancel));
    // Accept on the dialog's first button only closes the dialog.
    assert_eq!(
        model.handle(Input::Accept),
        Effect::Focus(Card::Close.key())
    );
    assert_eq!(model.confirm(), None);
    // Escape closes the dialog without resuming the game.
    model.handle(Input::Press(Press::Card(Card::Close)));
    assert_eq!(model.handle(Input::Back), Effect::Focus(Card::Close.key()));
    assert_eq!(model.confirm(), None);
    // Choosing the danger button closes the game, once.
    model.handle(Input::Press(Press::Card(Card::Close)));
    assert_eq!(
        model.message(Msg::Pad(PadKind::Generic, PadEvent::Nav(Dir::Right))),
        Effect::Focus(Confirm::Close.key())
    );
    assert_eq!(
        model.message(Msg::Pad(PadKind::Generic, PadEvent::Accept)),
        Effect::Run(Command::Close { window_id: Some(7) })
    );
    assert_eq!(
        model.handle(Input::Press(Press::Card(Card::Close))),
        Effect::None
    );
    assert_eq!(model.confirm(), None);
}

#[test]
fn console_runs_from_its_card() {
    let mut model = shown(None);
    assert_eq!(
        model.handle(Input::Press(Press::Card(Card::Console))),
        Effect::Run(Command::Console)
    );
}

#[test]
fn resume_hides_on_list_change() {
    let start = Instant::now();
    let mut tracker = Tracker::new();
    let mut publisher = Publisher::default();
    let mut model = Model::new(Facts::default());

    tracker.on_suspended(1, &[window(7)], start);
    tracker.on_scan(true, start);
    let messages = publisher.update(tracker.state(), start);
    assert_eq!(messages, vec![Msg::Paused { window_id: Some(7) }]);
    assert_eq!(model.message(messages[0].clone()), Effect::Show);
    // The same state again says nothing.
    assert!(publisher.update(tracker.state(), start).is_empty());

    // The game resumes by a bind: the list empties and the cgroup thaws.
    let later = start + std::time::Duration::from_secs(30);
    tracker.on_suspended(2, &[], later);
    tracker.on_scan(false, later);
    let messages = publisher.update(tracker.state(), later);
    assert_eq!(messages, vec![Msg::Resumed]);
    assert_eq!(model.message(messages[0].clone()), Effect::None);
    assert_eq!(model.phase(), Phase::Leaving);
    // The strip is still mapped until its exit has run.
    assert!(publisher.update(tracker.state(), later).is_empty());
    let done = publisher.update(tracker.state(), later + super::HIDE_AFTER);
    assert_eq!(done, vec![Msg::Hide]);
    assert_eq!(model.message(done[0].clone()), Effect::Hide);
    assert_eq!(model.phase(), Phase::Hidden);
}

#[test]
fn pausing_again_cancels_the_hide() {
    let start = Instant::now();
    let mut publisher = Publisher::default();
    let mut model = Model::new(Facts::default());
    for msg in publisher.update(PauseState::Paused { window_id: Some(1) }, start) {
        model.message(msg);
    }
    for msg in publisher.update(PauseState::Running, start) {
        model.message(msg);
    }
    let again = publisher.update(PauseState::Paused { window_id: Some(1) }, start);
    assert_eq!(again, vec![Msg::Paused { window_id: Some(1) }]);
    assert_eq!(model.message(again[0].clone()), Effect::Show);
    // No Hide is owed for the pause that was left.
    assert!(publisher
        .update(
            PauseState::Paused { window_id: Some(1) },
            start + super::HIDE_AFTER
        )
        .is_empty());
    assert_eq!(model.message(Msg::Hide), Effect::None);
    assert_eq!(model.phase(), Phase::Shown);
}

#[test]
fn session_end_quits() {
    let mut model = shown(None);
    assert_eq!(model.message(Msg::Ended), Effect::Quit);
}

#[test]
fn hidden_centre_ignores_input() {
    let mut model = Model::new(Facts::default());
    assert_eq!(model.handle(Input::Back), Effect::None);
    assert_eq!(
        model.message(Msg::Pad(PadKind::Generic, PadEvent::Accept)),
        Effect::None
    );
}

#[test]
fn entrance_starts_on_the_second_frame() {
    let mut model = shown(None);
    assert!(model.tick());
    assert!(!model.entered);
    assert!(model.tick());
    assert!(model.entered);
    assert!(!model.tick());
}

#[test]
fn run_id_reads_only_pirita_run_lines() {
    assert_eq!(
        run_id_of(b"/usr/bin/pirita\0--run\0victoria-3\0"),
        Some("victoria-3".to_owned())
    );
    assert_eq!(
        run_id_of(b"pirita\0--exit-after\x005\x00--run\0a\0"),
        Some("a".to_owned())
    );
    assert_eq!(run_id_of(b"pirita\0--consola\0"), None);
    assert_eq!(run_id_of(b"pirita\0--run\0"), None);
    assert_eq!(run_id_of(b"/usr/bin/other\0--run\0x\0"), None);
    assert_eq!(run_id_of(b""), None);
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pirita-centre-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn window(id: u64) -> SuspendedWindow {
    SuspendedWindow {
        id,
        app_id: "steam_app_0".into(),
        title: "Game".into(),
    }
}

fn manifest(
    dirs: &Dirs,
    folder: &str,
    program: &str,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let home = dirs.bottles.join(folder);
    fs::create_dir_all(&home)?;
    let bottle = pirita_core::Bottle::new(folder);
    let mut file = pirita_core::BottleFile::new(bottle);
    file.programs.push(pirita_core::Program {
        id: ProgramId(program.to_owned()),
        name: program.to_owned(),
        exe: PathBuf::from("/games/a.exe"),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: pirita_core::Home::Bottle(file.bottle.slug.clone()),
        settings: Default::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    });
    pirita_core::store::save(&home.join("pirita.toml"), &file)?;
    Ok(home)
}

fn process(
    proc_root: &std::path::Path,
    pid: u32,
    cmdline: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = proc_root.join(pid.to_string());
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("cmdline"), cmdline)?;
    Ok(())
}

#[test]
fn others_share_a_bottle_only() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("others")?;
    let dirs = Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"));
    let mine = manifest(&dirs, "juegos", "a")?;
    manifest(&dirs, "juegos", "b")?;
    manifest(&dirs, "aparte", "c")?;
    let proc_root = scratch.0.join("proc");
    fs::create_dir_all(&proc_root)?;
    let ctx = CloseCtx {
        wineserver: Some(PathBuf::from("/nonexistent/wineserver")),
        env: Vec::new(),
        dirs,
        home_dir: mine,
        program: ProgramId("a".into()),
        sandbox: pirita_io::sandbox::Sandbox::off(),
    };
    process(&proc_root, 100, b"pirita\0--run\0a\0")?;
    process(&proc_root, 101, b"pirita\0--run\0c\0")?;
    process(&proc_root, 102, b"bash\0-c\0pirita --run b\0")?;
    // Only this watcher and a program of another bottle: nobody else.
    assert!(!others_using_prefix(&proc_root, &ctx, 100));
    process(&proc_root, 103, b"/usr/bin/pirita\0--run\0b\0")?;
    assert!(others_using_prefix(&proc_root, &ctx, 100));
    // An unreadable /proc keeps the shared server alive.
    assert!(others_using_prefix(&scratch.0.join("missing"), &ctx, 100));
    Ok(())
}

fn strip_at(model: &Model, theme: &Theme, size: (f32, f32)) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
        super::strip_view(model, cx)
    })
}

fn bar_parts(view: &View, icons: &mut Vec<String>, texts: &mut Vec<String>) {
    match &view.kind {
        ViewKind::Icon {
            key: IconKey::Semantic(name),
            ..
        } => icons.push((*name).to_owned()),
        ViewKind::Text { text, .. } => texts.push(text.clone()),
        _ => {}
    }
    for child in &view.children {
        bar_parts(child, icons, texts);
    }
}

/// The hint bar, or the whole view when it is missing, which every assertion then fails.
fn hint_bar(view: &View) -> &View {
    fn find(view: &View) -> Option<&View> {
        if view.key == Key::named("pirita-centre-hints") {
            return Some(view);
        }
        view.children.iter().find_map(find)
    }
    find(view).unwrap_or(view)
}

#[test]
fn centre_hints_use_the_glyphs() {
    let theme = Theme::dark();
    let mut model = shown(Some(7));
    let (mut icons, mut texts) = (Vec::new(), Vec::new());
    bar_parts(
        hint_bar(&strip_at(&model, &theme, (1920.0, 1080.0))),
        &mut icons,
        &mut texts,
    );
    assert!(icons.is_empty(), "keys first: {icons:?}");
    model.message(Msg::Pad(PadKind::Sony, PadEvent::Nav(Dir::Right)));
    let (mut icons, mut texts) = (Vec::new(), Vec::new());
    bar_parts(
        hint_bar(&strip_at(&model, &theme, (1920.0, 1080.0))),
        &mut icons,
        &mut texts,
    );
    icons.retain(|name| !name.ends_with("-mark"));
    assert_eq!(icons, ["pad-dpad-lr", "pad-cross", "pad-circle"]);
    assert_eq!(
        &texts[..3],
        [
            crate::copy::CENTRE_HINT_MOVE,
            crate::copy::CENTRE_HINT_PICK,
            crate::copy::CENTRE_HINT_RESUME
        ]
    );
    assert!(model.keys_used());
    let (mut icons, mut texts) = (Vec::new(), Vec::new());
    bar_parts(
        hint_bar(&strip_at(&model, &theme, (1920.0, 1080.0))),
        &mut icons,
        &mut texts,
    );
    assert!(icons.is_empty(), "keys again: {icons:?}");
}

/// The centre covers an output, never a small window: the fit check runs from 1280×720 up, square corners.
#[test]
fn centre_fits() {
    use celestina_app::controls::testing::fit::{check_fit_at, FIT_SIZES};
    let keys = shown(Some(7));
    let mut pad = shown(Some(7));
    pad.message(Msg::Pad(PadKind::Sony, PadEvent::Nav(Dir::Right)));
    for (name, model) in [("keys", &keys), ("pad", &pad)] {
        for size in FIT_SIZES.into_iter().filter(|s| s.0 >= 1280.0) {
            let build = |theme: &Theme, size| strip_at(model, theme, size);
            assert_eq!(
                check_fit_at(&build, size, 0.0),
                vec![],
                "centre {name} {size:?}"
            );
        }
    }
}

#[test]
fn the_centre_reads_the_look() {
    use celestina_tokens::{Density, Roundness};
    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|child| find(child, key))
    }
    let model = shown(Some(7));
    // The strip's corner and the gap between its cards.
    let strip = |density, roundness| {
        let theme = Theme::with_look(&Default::default(), density, roundness);
        let view = strip_at(&model, &theme, (1920.0, 1080.0));
        let node = find(&view, Key::named("pirita-centre-strip"));
        node.map(|node| match node.kind {
            ViewKind::Box { radius, .. } => (radius, node.style.padding.left),
            _ => (0.0, node.style.padding.left),
        })
    };
    let normal = strip(Density::Normal, Roundness::Current);
    let tight = strip(Density::Compact, Roundness::Straight);
    assert_eq!(normal.map(|found| found.0), Some(super::STRIP_RADIUS));
    assert!(tight.map(|found| found.0) < normal.map(|found| found.0));
    assert_ne!(tight.map(|found| found.1), normal.map(|found| found.1));
}

#[test]
fn the_focused_card_wears_the_selection() {
    let view = strip_at(&shown(Some(7)), &Theme::dark(), (1920.0, 1080.0));
    fn marks(view: &View) -> usize {
        let own = matches!(
            view.kind,
            ViewKind::Box {
                stroke: Some(celestina_paint::Role::SelectedBar),
                ..
            }
        );
        usize::from(own) + view.children.iter().map(marks).sum::<usize>()
    }
    assert_eq!(marks(&view), 1);
}

/// A watcher's bridge over `scratch`, the messages it posts and how often it
/// opened the console.
struct Watcher {
    bridge: Bridge,
    posted: Rc<RefCell<Vec<Msg>>>,
    opened: Rc<Cell<u32>>,
    started: Rc<RefCell<Vec<String>>>,
    failed: Rc<RefCell<Option<Arc<AtomicBool>>>>,
}

impl Watcher {
    fn new(scratch: &Scratch, id: &str) -> Self {
        let posted = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&posted);
        let id = ProgramId(id.into());
        let ctx = CloseCtx {
            wineserver: Some(PathBuf::from("/nonexistent/wineserver")),
            env: Vec::new(),
            dirs: Dirs::under(&scratch.0.join("data"), &scratch.0.join("state")),
            home_dir: scratch.0.clone(),
            program: id.clone(),
            sandbox: pirita_io::sandbox::Sandbox::off(),
        };
        let mut bridge = Bridge::new(
            Box::new(move |msg| {
                log.borrow_mut().push(msg);
                true
            }),
            mpsc::channel().1,
            ctx,
            Totals::default(),
            0,
            Marker::new(Some(&scratch.0), &id),
        );
        let opened = Rc::new(Cell::new(0));
        let failed = Rc::new(RefCell::new(None));
        let (count, flag) = (Rc::clone(&opened), Rc::clone(&failed));
        bridge.runtime = Some(scratch.0.clone());
        let started = Rc::new(RefCell::new(Vec::new()));
        let names = Rc::clone(&started);
        bridge.open_over = Box::new(move |id, given| {
            names.borrow_mut().push(id.0.clone());
            count.set(count.get() + 1);
            *flag.borrow_mut() = Some(given);
            Ok(())
        });
        Self {
            bridge,
            posted,
            opened,
            started,
            failed,
        }
    }

    fn publish(&mut self, state: PauseState) -> Vec<Msg> {
        self.bridge.publish(state, Duration::ZERO, Instant::now());
        self.posted
            .borrow_mut()
            .drain(..)
            .filter(|msg| !matches!(msg, Msg::Totals { .. } | Msg::Output(_)))
            .collect()
    }
}

const FROZEN: PauseState = PauseState::Paused { window_id: None };
const STRIP: Msg = Msg::Paused { window_id: None };

#[test]
fn a_guide_pause_starts_the_layer_for_that_game() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("guided")?;
    let mut game = Watcher::new(&scratch, "a");
    game.publish(PauseState::Running);
    guide::mark_console(&scratch.0)?;
    assert_eq!(game.publish(FROZEN), Vec::new());
    assert_eq!(game.opened.get(), 1);
    assert_eq!(*game.started.borrow(), ["a"]);
    // The window id learnt later shows no strip either.
    assert_eq!(
        game.publish(PauseState::Paused { window_id: Some(4) }),
        Vec::new()
    );
    // The next pause, by the bind, shows it.
    game.publish(PauseState::Running);
    assert_eq!(game.publish(FROZEN), vec![STRIP]);
    assert_eq!(game.opened.get(), 1);
    Ok(())
}

#[test]
fn a_bind_pause_shows_the_strip() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("bind")?;
    let mut game = Watcher::new(&scratch, "a");
    assert_eq!(game.publish(FROZEN), vec![STRIP]);
    assert_eq!(game.opened.get(), 0);
    Ok(())
}

#[test]
fn only_the_watcher_that_sees_the_freeze_takes_the_guide_pause(
) -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("two")?;
    let mut first = Watcher::new(&scratch, "a");
    let mut second = Watcher::new(&scratch, "b");
    // Marked by the lock's holder, frozen in the other watcher's game.
    first.publish(PauseState::Running);
    guide::mark_console(&scratch.0)?;
    first.publish(PauseState::Running);
    assert_eq!(second.publish(FROZEN), Vec::new());
    assert_eq!((first.opened.get(), second.opened.get()), (0, 1));
    assert_eq!(first.publish(FROZEN), vec![STRIP]);
    Ok(())
}

#[test]
fn a_console_that_does_not_open_leaves_the_strip() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("noconsole")?;
    let mut game = Watcher::new(&scratch, "a");
    guide::mark_console(&scratch.0)?;
    assert_eq!(game.publish(FROZEN), Vec::new());
    if let Some(flag) = game.failed.borrow().as_ref() {
        flag.store(true, Ordering::SeqCst);
    }
    assert_eq!(game.publish(FROZEN), vec![STRIP]);

    let mut unspawned = Watcher::new(&scratch, "b");
    unspawned.bridge.open_over = Box::new(|_, _| Err(std::io::ErrorKind::NotFound.into()));
    guide::mark_console(&scratch.0)?;
    assert_eq!(unspawned.publish(FROZEN), vec![STRIP]);
    Ok(())
}

#[test]
fn the_end_of_the_console_tells_a_failure_apart() -> Result<(), Box<dyn std::error::Error>> {
    for (program, failed) in [("false", true), ("true", false)] {
        let flag = Arc::new(AtomicBool::new(false));
        super::actions::open_console(Path::new(program), Arc::clone(&flag))?;
        // The reaping thread holds the other handle until it has said.
        let until = Instant::now() + Duration::from_secs(5);
        while Arc::strong_count(&flag) > 1 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(flag.load(Ordering::SeqCst), failed, "{program}");
    }
    Ok(())
}

#[test]
fn guide_resumes_the_game_paused_last_of_all_watchers() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("last")?;
    let proc_root = scratch.0.join("proc");
    fs::create_dir_all(&proc_root)?;
    process(&proc_root, std::process::id(), b"pirita\0--run\0a\0")?;
    let mut older = Marker::new(Some(&scratch.0), &ProgramId("a".into()));
    let mut newer = Marker::new(Some(&scratch.0), &ProgramId("b".into()));
    let mut playing = Marker::new(Some(&scratch.0), &ProgramId("c".into()));
    older.set(LiveState::Paused { window_id: Some(1) });
    std::thread::sleep(Duration::from_millis(30));
    newer.set(LiveState::Paused { window_id: Some(2) });
    std::thread::sleep(Duration::from_millis(30));
    playing.set(LiveState::Running);
    super::bridge::resume_last(&scratch.0, &proc_root);
    assert!(newer.take(Ask::Resume));
    assert!(!older.take(Ask::Resume));
    assert!(!playing.take(Ask::Resume));
    Ok(())
}

#[test]
fn an_output_learnt_late_moves_the_shown_strip() {
    let mut model = shown(None);
    let named = Msg::Output(Some("DP-2".into()));
    assert_eq!(model.message(named.clone()), Effect::Move);
    assert_eq!(model.message(named), Effect::None);
    assert_eq!(model.message(Msg::Output(None)), Effect::None);
    let mut hidden = Model::new(Facts::default());
    assert_eq!(
        hidden.message(Msg::Output(Some("DP-2".into()))),
        Effect::None
    );
}

#[test]
fn the_strip_is_put_away_while_its_game_is_off_screen() {
    let mut model = Model::new(Facts::default());
    let paused = Msg::Paused { window_id: Some(7) };
    assert_eq!(model.message(paused.clone()), Effect::Show);
    assert_eq!(model.message(Msg::Away(true)), Effect::Hide);
    assert_eq!(model.handle(Input::Accept), Effect::None, "unseen, unheard");
    assert_eq!(model.message(Msg::Away(false)), Effect::Show);
    assert_eq!(model.phase(), Phase::Shown);
    assert_eq!(model.message(Msg::Away(true)), Effect::Hide);
    assert_eq!(model.message(Msg::Resumed), Effect::None);
    assert_eq!(
        model.message(Msg::Away(false)),
        Effect::None,
        "already leaving"
    );
}
