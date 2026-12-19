//! The folder model's tests: scans, held-back navigation, read errors, the
//! loading notice, shared watches, typed paths and per-folder views, on
//! temporary folders only (never the person's home).

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    ffi::OsStr,
    fs,
    io::ErrorKind,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{Notice, NoticeKind, UiEvent};
use siderita_core::scan_directory;

use crate::folder::{Folder, Landing, LOADING_NOTICE_AFTER};
use crate::{
    app::Siderita,
    bookmarks::Bookmark,
    copy, marks,
    navigation::{self, resolve_location, Go},
    pendingnav::PendingNav,
    watch::{Backend, Watches},
    window::{
        bar,
        capsule::{self, MenuPick},
        tabs, views, Location,
    },
};

/// A temporary folder, removed when the test ends.
struct Temp(PathBuf);

impl Temp {
    fn new(label: &str) -> Result<Temp, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!(
            "siderita-rust-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path)?;
        Ok(Temp(path))
    }

    fn dir(&self, name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let path = self.0.join(name);
        fs::create_dir_all(&path)?;
        Ok(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A backend that records what it was asked.
#[derive(Clone, Default)]
struct Fake(Rc<RefCell<Vec<String>>>);

impl Backend for Fake {
    fn watch(&mut self, folder: &Path) -> bool {
        self.0
            .borrow_mut()
            .push(format!("watch {}", folder.display()));
        true
    }

    fn unwatch(&mut self, folder: &Path) {
        self.0
            .borrow_mut()
            .push(format!("unwatch {}", folder.display()));
    }
}

/// A window on `home` with its first tab read.
fn started(home: &Path, now: Instant) -> Siderita {
    let mut app = Siderita::detached(home.to_path_buf());
    app.start(now);
    app.pump(now);
    let _ = app.take_effects();
    app
}

fn shown(app: &Siderita) -> Location {
    app.window().location.clone()
}

fn listed_paths(app: &Siderita) -> Vec<PathBuf> {
    app.window()
        .entries
        .iter()
        .map(|e| e.path.clone())
        .collect()
}

fn notices(app: &mut Siderita) -> Vec<Notice> {
    app.take_effects().notices
}

fn mode_index(mode: views::ViewMode) -> usize {
    (0..16)
        .find(|i| capsule::pick(*i) == Some(MenuPick::Mode(mode)))
        .unwrap_or_default()
}

#[test]
fn a_superseded_scan_is_dropped() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("superseded")?;
    let a = temp.dir("a")?;
    let b = temp.dir("b")?;
    fs::write(a.join("only-in-a"), b"")?;
    let now = Instant::now();

    let mut folder = Folder::default();
    let first = folder
        .go(PendingNav::To(a.clone()), now)
        .ok_or("scan of a")?;
    let first_answer = scan_directory(&first);
    let second = folder
        .go(PendingNav::To(b.clone()), now)
        .ok_or("scan of b")?;
    // The answer of the superseded scan changes nothing.
    assert_eq!(folder.land(first_answer), Landing::Dropped);
    assert_eq!(folder.location(), None);
    assert_eq!(folder.pending(), Some(b.as_path()));
    // Read after it was superseded, it was cancelled: dropped as well.
    assert_eq!(folder.land(scan_directory(&first)), Landing::Dropped);
    assert_eq!(
        folder.land(scan_directory(&second)),
        Landing::Shown { noticed: false }
    );
    assert_eq!(folder.location(), Some(b.as_path()));

    // Through the window: both answers arrive, only the second shows.
    let mut app = Siderita::detached(temp.0.clone());
    let tab = app.window().active_tab_id();
    app.go(tab, Go::To(a.clone()), now);
    app.go(tab, Go::To(b.clone()), now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(b));
    assert!(app.window().entries.is_empty());
    Ok(())
}

#[test]
fn navigation_moves_only_after_a_scan() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("deferred")?;
    let child = temp.dir("child")?;
    let now = Instant::now();
    let mut app = Siderita::detached(temp.0.clone());
    app.start(now);
    // Nothing moved before the scan landed.
    assert_eq!(shown(&app), Location::Home);
    let tab = app.window().active_tab_id();
    assert_eq!(
        app.window().tab(tab).and_then(|t| t.folder.location()),
        None
    );
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    assert_eq!(listed_paths(&app), vec![child.clone()]);

    app.go(tab, Go::To(child.clone()), now);
    let folder = app.window().tab(tab).map(|t| &t.folder);
    assert_eq!(folder.and_then(Folder::location), Some(temp.0.as_path()));
    assert_eq!(folder.and_then(Folder::pending), Some(child.as_path()));
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(child.clone()));

    // Back and forward wait for their scans too.
    app.shortcut_pressed(navigation::BACK, now);
    assert_eq!(shown(&app), Location::Folder(child.clone()));
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    app.shortcut_pressed(navigation::FORWARD, now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(child.clone()));
    app.shortcut_pressed(navigation::UP, now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    Ok(())
}

#[test]
fn read_error_stays_with_one_notice() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("read-error")?;
    fs::write(temp.0.join("notas.md"), b"x")?;
    let now = Instant::now();
    let mut app = started(&temp.0, now);
    let tab = app.window().active_tab_id();

    app.go(tab, Go::To(temp.0.join("planos-viejos")), now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    assert_eq!(
        notices(&mut app),
        vec![Notice {
            icon: "circle-alert",
            text: copy::read_error(ErrorKind::NotFound, "planos-viejos"),
            kind: NoticeKind::Error,
        }]
    );
    let folder = app.window().tab(tab).map(|t| &t.folder);
    assert_eq!(folder.and_then(Folder::location), Some(temp.0.as_path()));
    assert_eq!(folder.and_then(Folder::pending), None);
    assert_eq!(folder.map(Folder::can_go_back), Some(false));

    app.go(tab, Go::To(temp.0.join("notas.md")), now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    let said = notices(&mut app);
    assert_eq!(said.len(), 1);
    assert_eq!(
        said[0].text,
        copy::read_error(ErrorKind::NotADirectory, "notas.md")
    );
    // The texts are keyed on the kind, never on the English message.
    let kinds = [
        ErrorKind::PermissionDenied,
        ErrorKind::NotFound,
        ErrorKind::NotADirectory,
        ErrorKind::Other,
    ];
    let texts: BTreeSet<String> = kinds.iter().map(|k| copy::read_error(*k, "x")).collect();
    assert_eq!(texts.len(), kinds.len());
    Ok(())
}

#[test]
fn loading_notice_waits_500_ms() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("loading")?;
    let now = Instant::now();
    let mut folder = Folder::default();
    let request = folder
        .go(PendingNav::To(temp.0.clone()), now)
        .ok_or("scan")?;
    assert!(!folder.loading_due(now + LOADING_NOTICE_AFTER - Duration::from_millis(1)));
    assert!(folder.loading_due(now + LOADING_NOTICE_AFTER));
    // Once per read.
    assert!(!folder.loading_due(now + Duration::from_secs(5)));
    assert_eq!(
        folder.land(scan_directory(&request)),
        Landing::Shown { noticed: true }
    );
    assert!(!folder.loading_due(now + Duration::from_secs(9)));
    // A watcher's rescan never shows it.
    let later = now + Duration::from_secs(10);
    let quiet = folder.refresh_quiet(later).ok_or("quiet rescan")?;
    assert!(!folder.loading_due(later + Duration::from_secs(1)));
    assert_eq!(
        folder.land(scan_directory(&quiet)),
        Landing::Shown { noticed: false }
    );

    // Through the window: the notice, then what it turns into.
    let mut app = Siderita::detached(temp.0.clone());
    app.start(now);
    let tab = app.window().active_tab_id();
    app.reading(tab, now + Duration::from_millis(499));
    assert!(notices(&mut app).is_empty());
    app.reading(tab, now + LOADING_NOTICE_AFTER);
    app.pump(now + LOADING_NOTICE_AFTER);
    let texts: Vec<String> = notices(&mut app).into_iter().map(|n| n.text).collect();
    assert_eq!(texts, vec![copy::READING_FOLDER, copy::FOLDER_READ]);
    Ok(())
}

#[test]
fn watch_is_shared_by_tabs() -> Result<(), Box<dyn std::error::Error>> {
    let log = Fake::default();
    let mut watches = Watches::default();
    watches.set_backend(Box::new(log.clone()));
    let (a, b) = (Path::new("/a"), Path::new("/b"));
    assert!(watches.follow(1, a));
    assert!(watches.follow(2, a));
    assert_eq!(watches.listeners(a), vec![1, 2]);
    assert!(watches.follow(1, b));
    assert_eq!(watches.listeners(a), vec![2]);
    watches.release(2);
    assert!(watches.listeners(a).is_empty());
    assert_eq!(*log.0.borrow(), vec!["watch /a", "watch /b", "unwatch /a"]);

    // Two tabs on one folder: one watch, and a change wakes both.
    let temp = Temp::new("watch")?;
    let now = Instant::now();
    let log = Fake::default();
    let mut app = Siderita::detached(temp.0.clone());
    app.watches_mut().set_backend(Box::new(log.clone()));
    app.start(now);
    app.pump(now);
    app.handle(&UiEvent::Click(tabs::new_key()), now);
    app.pump(now);
    let ids: Vec<u64> = app.window().tabs.iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), 2);
    assert_eq!(*log.0.borrow(), vec![format!("watch {}", temp.0.display())]);
    let fresh = temp.0.join("fresh");
    fs::write(&fresh, b"")?;
    app.changed(Some(temp.0.clone()), now);
    app.pump(now);
    for id in ids {
        let names: Vec<PathBuf> = app
            .window()
            .tab(id)
            .and_then(|t| t.folder.snapshot())
            .map(|s| s.entries().iter().map(|e| e.path().to_path_buf()).collect())
            .unwrap_or_default();
        assert_eq!(names, vec![fresh.clone()], "tab {id}");
    }
    assert_eq!(listed_paths(&app), vec![fresh]);
    // A closed tab leaves; the last one out ends the watch.
    app.handle(&UiEvent::Click(tabs::close_key(1)), now);
    assert_eq!(log.0.borrow().len(), 1);
    app.handle(&UiEvent::Click(tabs::new_key()), now);
    app.handle(&UiEvent::Click(tabs::close_key(0)), now);
    app.handle(&UiEvent::Click(tabs::close_key(0)), now);
    assert_eq!(log.0.borrow().len(), 2, "{:?}", log.0.borrow());
    Ok(())
}

#[test]
fn typed_paths_resolve() -> Result<(), Box<dyn std::error::Error>> {
    let home = Path::new("/home/u");
    let here = Some(Path::new("/base"));
    let cases = [
        ("~", "/home/u"),
        ("~/docs", "/home/u/docs"),
        ("file:///tmp/a%20folder", "/tmp/a folder"),
        ("/tmp/x", "/tmp/x"),
        ("hija", "/base/hija"),
        // A relative name that merely starts with "file" is not a URI.
        ("filename.txt", "/base/filename.txt"),
    ];
    for (typed, path) in cases {
        assert_eq!(
            resolve_location(typed, here, home),
            Some(PathBuf::from(path)),
            "{typed}"
        );
    }
    assert_eq!(
        resolve_location("docs", None, home),
        Some(PathBuf::from("/home/u/docs"))
    );
    assert_eq!(resolve_location("", here, home), None);

    // Through the window: Ctrl+L opens the field, Enter goes there.
    let temp = Temp::new("typed")?;
    let sub = temp.dir("sub")?;
    let now = Instant::now();
    let mut app = started(&temp.0, now);
    app.shortcut_pressed(navigation::EDIT_PATH, now);
    assert!(app.window().editing_path);
    assert!(app.take_effects().focus_path);
    app.typed("sub", now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(sub));
    assert!(!app.window().editing_path);
    app.typed("", now);
    let said = notices(&mut app);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].text, copy::TYPE_A_PATH);
    Ok(())
}

#[test]
fn view_options_are_per_folder() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("views")?;
    let a = temp.dir("a")?;
    let b = temp.dir("b")?;
    let now = Instant::now();
    let mut app = started(&a, now);
    let tab = app.window().active_tab_id();
    app.picked(mode_index(views::ViewMode::Details), now);
    assert_eq!(app.window().mode, views::ViewMode::Details);

    app.go(tab, Go::To(b.clone()), now);
    app.pump(now);
    // A folder never arranged follows the last arrangement chosen.
    assert_eq!(app.window().mode, views::ViewMode::Details);
    app.picked(mode_index(views::ViewMode::Grid), now);
    app.handle(
        &UiEvent::Click(views::header_key(views::SortField::Size)),
        now,
    );
    let b_sort = app.window().sort;

    app.shortcut_pressed(navigation::BACK, now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(a));
    assert_eq!(app.window().mode, views::ViewMode::Details);
    assert_eq!(app.window().sort, views::Sort::default());

    app.shortcut_pressed(navigation::FORWARD, now);
    app.pump(now);
    assert_eq!(app.window().mode, views::ViewMode::Grid);
    assert_eq!(app.window().sort, b_sort);
    Ok(())
}

#[test]
fn non_utf8_name_survives_every_action() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("latin1")?;
    // Latin-1 bytes: not UTF-8, so only the byte path names them.
    let odd = temp.0.join(OsStr::from_bytes(b"caf\xe9"));
    fs::create_dir_all(&odd)?;
    let inner = odd.join(OsStr::from_bytes(b"r\xe9sum\xe9.txt"));
    fs::write(&inner, b"")?;
    let now = Instant::now();
    let log = Fake::default();
    let mut app = Siderita::detached(temp.0.clone());
    app.watches_mut().set_backend(Box::new(log.clone()));
    app.start(now);
    app.pump(now);
    assert_eq!(listed_paths(&app), vec![odd.clone()]);

    // Click selects it by its bytes; Enter opens it.
    app.handle(&UiEvent::Click(views::entry_key(&odd)), now);
    assert_eq!(app.window().selected, BTreeSet::from([odd.clone()]));
    app.handle(&UiEvent::Activate(views::list_key()), now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(odd.clone()));
    assert_eq!(listed_paths(&app), vec![inner]);
    assert!(app.window().title().contains('\u{fffd}'));
    let tab = app.window().active_tab_id();
    assert_eq!(app.watches_mut().listeners(&odd), vec![tab]);

    // The parent's crumb, then back and forward.
    let crumbs = bar::crumbs(&app.window().location).len();
    app.handle(&UiEvent::Click(bar::crumb_key(crumbs - 2)), now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));
    app.shortcut_pressed(navigation::BACK, now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(odd.clone()));
    app.shortcut_pressed(navigation::FORWARD, now);
    app.pump(now);
    assert_eq!(shown(&app), Location::Folder(temp.0.clone()));

    // A bookmark and a star on it keep the bytes too.
    let key = crate::pathkey::encode(&odd);
    let side = marks::side_data(
        &temp.0,
        &HashMap::new(),
        &[Bookmark {
            name: "odd".to_owned(),
            path: key.clone(),
        }],
        &BTreeSet::from([key]),
    );
    assert_eq!(side.bookmarks[0].target, Location::Folder(odd.clone()));
    assert_eq!(side.favorites[0].target, Location::Folder(odd));
    Ok(())
}

#[test]
fn notify_reports_a_new_file_in_a_watched_folder() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("notify")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let Some(mut backend) = crate::watch::Notify::new(move |folder| tx.send(folder).is_ok()) else {
        // No inotify on this machine: nothing to check.
        return Ok(());
    };
    assert!(backend.watch(&temp.0));
    fs::write(temp.0.join("new"), b"")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut seen = false;
    while Instant::now() < deadline && !seen {
        if let Ok(folder) = rx.recv_timeout(Duration::from_millis(200)) {
            seen = folder.as_deref() == Some(temp.0.as_path());
        }
    }
    assert!(seen);
    Ok(())
}

#[test]
fn a_burst_posts_only_the_watched_folder() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("notify-burst")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let Some(mut backend) = crate::watch::Notify::new(move |folder| tx.send(folder).is_ok()) else {
        return Ok(());
    };
    assert!(backend.watch(&temp.0));
    for n in 0..300 {
        fs::write(temp.0.join(format!("f{n}")), b"")?;
    }
    let mut posts = Vec::new();
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if let Ok(folder) = rx.recv_timeout(Duration::from_millis(100)) {
            posts.push(folder);
        }
    }
    assert!(!posts.is_empty());
    assert!(posts.len() <= 3, "{} posts for one burst", posts.len());
    assert!(posts.iter().all(|f| f.as_deref() == Some(temp.0.as_path())));
    Ok(())
}
