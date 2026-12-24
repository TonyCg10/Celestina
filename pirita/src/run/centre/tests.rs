//! The control centre's state machine, the pause publisher and the helpers
//! that read `/proc`, without a compositor.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use melibea_client::SuspendedWindow;
use pirita_core::ids::ProgramId;

use super::actions::{others_using_prefix, run_id_of, CloseCtx};
use super::{
    Card, Command, Confirm, Effect, Facts, Input, Model, Msg, Phase, Press, Publisher, Side,
};
use crate::pad::{Dir, PadEvent};
use crate::run::pause::{PauseState, Tracker};
use pirita_io::paths::Dirs;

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
        model.message(Msg::Pad(PadEvent::Back)),
        Effect::Run(Command::Resume { window_id: None })
    );
    // Accept on the focused "Seguir" too.
    assert_eq!(
        model.message(Msg::Pad(PadEvent::Accept)),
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
        model.message(Msg::Pad(PadEvent::Nav(Dir::Right))),
        Effect::Focus(Confirm::Close.key())
    );
    assert_eq!(
        model.message(Msg::Pad(PadEvent::Accept)),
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
    assert_eq!(model.message(Msg::Pad(PadEvent::Accept)), Effect::None);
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
        icon: None,
        secondary: Vec::new(),
        home: pirita_core::Home::Bottle(file.bottle.slug.clone()),
        settings: Default::default(),
        broken: false,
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
        wineserver: PathBuf::from("/nonexistent/wineserver"),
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
