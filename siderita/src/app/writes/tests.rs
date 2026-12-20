// language-contract: allow-non-english
// The tests read the Spanish notices, job labels and error lines the person reads.

//! The file operations through the app: paste, conflicts, replace, undo, the
//! running jobs as pills and the card a pill opens into, and the
//! Spanish error lines; on temporary folders, a temporary Trash and inline
//! workers that run one round per pump.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, Key, SurfaceLook, UiEvent, View, ViewCx,
};
use celestina_paint::Theme;
use celestina_ui::Tree;
use siderita_ops::{NameError, OpError};

use crate::{
    actions::{dispatch, Action, ActionTarget, Request},
    app::Siderita,
    copy,
    dialogs::{confirm_key, conflict, second_key, Dialog},
    ops::Failure,
    window::{
        info::{self, JobRow},
        pills::{self, Pill},
        Window,
    },
};

/// A test's scratch folder (`src`, `dest`, and `xdg` holding its Trash),
/// removed on drop. The guard keeps the tests that write a Trash one at a
/// time, since `XDG_DATA_HOME` is the process's.
pub(in crate::app) struct Temp {
    pub(in crate::app) dir: PathBuf,
    _env: MutexGuard<'static, ()>,
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// A scratch folder whose `xdg/Trash` is the home Trash while it lives:
/// on the test folders' own file system, so the author's is never touched.
pub(in crate::app) fn scratch(label: &str) -> Temp {
    static ENV: Mutex<()> = Mutex::new(());
    let guard = ENV.lock().unwrap_or_else(PoisonError::into_inner);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "siderita-ops-{label}-{}-{nanos}",
        std::process::id()
    ));
    let temp = Temp { dir, _env: guard };
    for sub in ["src", "dest", "xdg"] {
        assert!(fs::create_dir_all(temp.dir.join(sub)).is_ok());
    }
    std::env::set_var("XDG_DATA_HOME", temp.dir.join("xdg"));
    temp
}

pub(in crate::app) fn write(path: &Path, text: &str) {
    assert!(fs::write(path, text).is_ok());
}

pub(in crate::app) fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// A window on `temp/dest`, read.
pub(in crate::app) fn started(temp: &Temp) -> (Siderita, Instant) {
    let now = Instant::now();
    let mut app = Siderita::detached(temp.dir.join("dest"));
    app.start(now);
    app.pump(now);
    let _ = app.take_effects();
    (app, now)
}

/// Copies or cuts `paths` and pastes them into the folder on screen.
fn paste(app: &mut Siderita, paths: Vec<PathBuf>, cut: bool) {
    let held = ActionTarget {
        acting: paths,
        ..ActionTarget::default()
    };
    let verb = if cut { Action::Cut } else { Action::Copy };
    let _ = dispatch(&verb, &held, app.clipboard_mut());
    let into = ActionTarget {
        folder: app.window().folder_on_screen(),
        ..ActionTarget::default()
    };
    let request = dispatch(&Action::Paste, &into, app.clipboard_mut());
    app.pending.push(request);
    app.perform();
}

/// Runs the worker rounds until nothing is left to run.
pub(in crate::app) fn settle(app: &mut Siderita, now: Instant) {
    for _ in 0..8 {
        app.pump(now);
    }
}

pub(in crate::app) fn notices(app: &mut Siderita) -> Vec<String> {
    app.take_effects()
        .notices
        .into_iter()
        .map(|n| n.text)
        .collect()
}

pub(in crate::app) fn build(size: (f32, f32), window: &Window) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        window.view(cx)
    })
}

pub(in crate::app) fn tree_at(size: (f32, f32), window: &Window) -> Tree {
    laid_out(build(size, window), size)
}

pub(in crate::app) fn words(size: (f32, f32), window: &Window) -> Vec<String> {
    let mut found = Vec::new();
    texts(&build(size, window), &mut found);
    found
}

pub(in crate::app) fn has(tree: &Tree, key: Key) -> bool {
    tree.node_by_key(key).is_some()
}

#[test]
fn cut_paste_moves_once() {
    let temp = scratch("cut");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![source.clone()], true);
    assert!(
        app.window().cut.contains(&source),
        "a cut entry is marked until it moves"
    );
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
    assert!(!source.exists(), "the source moved, not copied");
    assert!(!app.clipboard_mut().has_files(), "a consumed cut clears");
    assert!(app.window().cut.is_empty());
    let into = ActionTarget {
        folder: app.window().folder_on_screen(),
        ..ActionTarget::default()
    };
    assert_eq!(
        dispatch(&Action::Paste, &into, app.clipboard_mut()),
        Request::None,
        "a second paste has nothing to move"
    );
    assert!(app.window().jobs.is_empty());
    assert!(
        app.window()
            .listed()
            .iter()
            .any(|e| e.path.ends_with("a.txt")),
        "the folder on screen is read again"
    );
}

#[test]
fn apply_to_all_settles_every_conflict() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("all");
    for name in ["a.txt", "b.txt"] {
        write(&temp.dir.join("src").join(name), "new");
        write(&temp.dir.join("dest").join(name), "old");
    }
    let (mut app, now) = started(&temp);
    paste(
        &mut app,
        vec![temp.dir.join("src/a.txt"), temp.dir.join("src/b.txt")],
        false,
    );
    app.pump(now);
    let answer = match app.dialog_mut() {
        Some(Dialog::Conflict(d)) => {
            assert_eq!(d.remaining(), 2);
            d.press(conflict::all_key());
            d.press(second_key())
        }
        other => return Err(format!("a conflict is asked, not {other:?}").into()),
    };
    app.dialog_answered(answer);
    app.perform();
    settle(&mut app, now);
    assert!(app.dialog().is_none(), "one answer settled both");
    for name in ["a", "b"] {
        assert_eq!(read(&temp.dir.join(format!("dest/{name}.txt"))), "old");
        assert_eq!(
            read(&temp.dir.join(format!("dest/{name} (copia).txt"))),
            "new"
        );
    }
    Ok(())
}

#[test]
fn replace_sends_the_old_copy_to_the_trash() -> Result<(), Box<dyn std::error::Error>> {
    let temp = scratch("replace");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let name = format!("replace-{nanos}.txt");
    write(&temp.dir.join("src").join(&name), "new");
    write(&temp.dir.join("dest").join(&name), "old");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![temp.dir.join("src").join(&name)], false);
    app.pump(now);
    let answer = match app.dialog_mut() {
        Some(Dialog::Conflict(d)) => d.press(confirm_key()),
        other => return Err(format!("a conflict is asked, not {other:?}").into()),
    };
    app.dialog_answered(answer);
    app.perform();
    settle(&mut app, now);
    assert_eq!(read(&temp.dir.join("dest").join(&name)), "new");
    assert_eq!(
        read(&temp.dir.join("xdg").join("Trash/files").join(&name)),
        "old",
        "the old copy is in the Trash, not gone"
    );
    Ok(())
}

#[test]
fn undo_reverses_the_last_write() {
    let temp = scratch("undo");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    assert_eq!(app.undo_label(), None);
    paste(&mut app, vec![source.clone()], true);
    settle(&mut app, now);
    assert!(!source.exists());
    assert_eq!(app.undo_label(), Some(copy::UNDO_MOVE));
    let into = ActionTarget::default();
    let request = dispatch(&Action::Undo, &into, app.clipboard_mut());
    app.pending.push(request);
    app.perform();
    settle(&mut app, now);
    assert_eq!(read(&source), "x", "the move is reversed");
    assert!(!temp.dir.join("dest/a.txt").exists());
    assert_eq!(app.undo_label(), None, "one level: the record is spent");
}

#[test]
fn a_running_job_shows_as_a_pill() {
    let temp = scratch("panel");
    write(&temp.dir.join("src/a.txt"), "x");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![temp.dir.join("src/a.txt")], false);
    app.pump(now);
    assert_eq!(app.window().jobs.len(), 1, "planned, running, not done");
    let pill = pills::key(Pill::Job(app.window().jobs[0].id));
    let tree = tree_at((1120.0, 720.0), app.window());
    assert!(has(&tree, pill));
    settle(&mut app, now);
    assert!(app.window().jobs.is_empty());
    let tree = tree_at((1120.0, 720.0), app.window());
    assert!(!has(&tree, pill), "the pill leaves with its job");
    assert_eq!(read(&temp.dir.join("dest/a.txt")), "x");
}

#[test]
fn the_callout_pauses_and_cancels() {
    let temp = scratch("callout");
    write(&temp.dir.join("src/a.txt"), "x");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![temp.dir.join("src/a.txt")], false);
    app.pump(now);
    let id = app.window().jobs[0].id;
    app.handle(&UiEvent::Click(pills::key(Pill::Job(id))), now);
    assert_eq!(app.window().open_pill, Some(Pill::Job(id)));
    let tree = tree_at((1120.0, 720.0), app.window());
    assert!(has(&tree, info::callout_key()));
    assert!(
        words((1120.0, 720.0), app.window())
            .iter()
            .any(|t| t == "a.txt"),
        "the entry it reached"
    );

    app.handle(&UiEvent::Click(info::pause_key(id)), now);
    assert!(app.window().jobs[0].paused);
    assert!(app.job_paused(id));
    app.handle(&UiEvent::Click(info::pause_key(id)), now);
    assert!(!app.window().jobs[0].paused, "the same button resumes");

    app.handle(&UiEvent::Click(info::cancel_key(id)), now);
    let _ = app.take_effects();
    settle(&mut app, now);
    assert!(app.window().jobs.is_empty());
    assert!(
        app.window().open_pill.is_none(),
        "the card leaves with its job"
    );
    assert!(notices(&mut app).contains(&copy::CANCELLED.to_owned()));
    assert!(!temp.dir.join("dest/a.txt").exists(), "nothing was copied");
    assert!(temp.dir.join("src/a.txt").exists());
}

#[test]
fn the_arrows_walk_the_rows_of_the_open_card() {
    let temp = scratch("callout-arrows");
    write(&temp.dir.join("src/a.txt"), "x");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![temp.dir.join("src/a.txt")], false);
    app.pump(now);
    let id = app.window().jobs[0].id;
    let key = |k| UiEvent::Key(info::pause_key(id), k, celestina_ui::KeyMods::default());
    // Closed: the keys are not the card's.
    app.handle(&key(celestina_ui::ListKey::Down), now);
    assert_eq!(app.take_effects().focus, None);
    app.handle(&UiEvent::Click(pills::key(Pill::Job(id))), now);
    app.handle(&key(celestina_ui::ListKey::Down), now);
    assert_eq!(app.take_effects().focus, Some(info::cancel_key(id)));
    // The ends stop the walk.
    let cancel = UiEvent::Key(
        info::cancel_key(id),
        celestina_ui::ListKey::Down,
        celestina_ui::KeyMods::default(),
    );
    app.handle(&cancel, now);
    assert_eq!(app.take_effects().focus, Some(info::cancel_key(id)));
    app.handle(&key(celestina_ui::ListKey::Up), now);
    assert_eq!(app.take_effects().focus, Some(info::pause_key(id)));
}

fn row(id: u64) -> JobRow {
    JobRow {
        id,
        icon: "copy",
        verb: copy::JOB_COPY.to_owned(),
        name: "a.txt".to_owned(),
        detail: String::new(),
        share: Some(0.42),
        paused: false,
    }
}

#[test]
fn past_three_jobs_one_pill_counts_them_and_opens_them_all() {
    let mut window = Window::new();
    window.jobs = vec![row(1), row(2)];
    let tree = tree_at((760.0, 720.0), &window);
    assert!(has(&tree, pills::key(Pill::Job(1))) && has(&tree, pills::key(Pill::Job(2))));

    window.jobs = (1..=4).map(row).collect();
    let tree = tree_at((1120.0, 720.0), &window);
    assert!(has(&tree, pills::key(Pill::Count)));
    assert!(!has(&tree, pills::key(Pill::Job(1))));
    assert!(words((1120.0, 720.0), &window).iter().any(|t| t == "4"));

    let outcome = window.handle(&UiEvent::Click(pills::key(Pill::Count)));
    assert!(outcome.redraw && window.open_pill == Some(Pill::Count));
    let tree = tree_at((1120.0, 720.0), &window);
    assert!(has(&tree, info::callout_key()));
    // The same pill closes its card.
    window.handle(&UiEvent::Click(pills::key(Pill::Count)));
    assert_eq!(window.open_pill, None);
}

#[test]
fn domain_errors_read_in_spanish() {
    let cases = [
        (
            OpError::AlreadyExists {
                path: PathBuf::from("/d/x"),
            },
            "Ya existe «x» en el destino",
        ),
        (
            OpError::InvalidName(NameError::Separator),
            "Un nombre no puede llevar «/»",
        ),
        (
            OpError::InvalidName(NameError::Reserved),
            "«.» y «..» no valen como nombre",
        ),
        (
            OpError::SourceMissing {
                path: PathBuf::from("/d/x"),
            },
            "«x» ya no existe",
        ),
        (
            OpError::DestinationInsideSource {
                source: PathBuf::from("/d/a"),
                destination: PathBuf::from("/d/a/a"),
            },
            "No se puede copiar «a» dentro de sí misma",
        ),
        (
            OpError::MountPoint {
                path: PathBuf::from("/m/x"),
            },
            "En «x» hay un disco montado: no se puede enviar a la papelera",
        ),
        (OpError::Cancelled, "Operación cancelada"),
    ];
    for (error, spanish) in &cases {
        assert_eq!(copy::op_error(error), *spanish);
        let failure = Failure::op(Path::new("/d/x"), error);
        assert_eq!(failure.line, *spanish);
        assert!(
            failure.log.contains(&error.to_string()),
            "the English stays in the log"
        );
    }
    let io = OpError::Io {
        path: PathBuf::from("/d/x"),
        kind: std::io::ErrorKind::PermissionDenied,
        message: "Permission denied (os error 13)".to_owned(),
    };
    assert!(!copy::op_error(&io).contains("Permission"));

    // Through the app: a source gone before the paste runs.
    let temp = scratch("gone");
    let source = temp.dir.join("src/a.txt");
    write(&source, "x");
    let (mut app, now) = started(&temp);
    paste(&mut app, vec![source.clone()], false);
    app.pump(now);
    assert!(fs::remove_file(&source).is_ok());
    let _ = app.take_effects();
    settle(&mut app, now);
    let said = notices(&mut app);
    assert!(
        said.contains(&"«a.txt» ya no existe".to_owned()),
        "{said:?}"
    );
}

#[test]
fn three_bookmarks_added_at_once_all_persist() {
    let temp = scratch("marks");
    let config = temp.dir.join("config");
    assert!(fs::create_dir_all(&config).is_ok());
    let (mut app, _) = started(&temp);
    app.config = Some(config.clone());
    for name in ["one", "two", "three"] {
        let folder = temp.dir.join("src").join(name);
        assert!(fs::create_dir_all(&folder).is_ok());
        app.pending
            .push(Request::Marks(crate::actions::MarkOp::AddBookmark(folder)));
    }
    app.perform();
    let works = app.ops.runner.take_inline();
    assert_eq!(works.len(), 3);
    let threads: Vec<_> = works
        .into_iter()
        .map(|work| std::thread::spawn(move || work(&|_| {})))
        .collect();
    for thread in threads {
        assert!(thread.join().is_ok());
    }
    let list = crate::bookmarks::load_from(&crate::bookmarks::file_in(&config));
    assert_eq!(list.len(), 3, "no edit overwrote another");
}
