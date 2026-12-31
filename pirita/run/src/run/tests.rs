//! Watcher tests over a fake `/proc` and cgroup tree, recorded close calls,
//! and a ledger in a temporary folder.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use melibea_client::{Request, SuspendedWindow};
use pirita_core::ids::ProgramId;

use pirita_io::watch::close::{self, Host};
use pirita_io::watch::guide::{self, Lock};
use pirita_io::watch::liveness::{scan, Liveness};
use pirita_io::watch::pause::{PauseState, Tracker};
use pirita_io::watch::session::{totals, Ledger, Session, MAX_LINE};

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("pirita-run-{label}-{}-{n}", std::process::id()));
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

const TOKEN: &str = "abc123";

fn process(
    proc_root: &Path,
    pid: u32,
    comm: &str,
    token: Option<&str>,
    cgroup: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = proc_root.join(pid.to_string());
    fs::create_dir_all(&dir)?;
    let mut environ = b"HOME=/home/u\0PATH=/usr/bin\0".to_vec();
    if let Some(token) = token {
        environ.extend_from_slice(format!("PIRITA_RUN={token}\0").as_bytes());
    }
    fs::write(dir.join("environ"), environ)?;
    fs::write(dir.join("comm"), format!("{comm}\n"))?;
    fs::write(dir.join("cgroup"), format!("0::{cgroup}\n"))?;
    Ok(())
}

const APP_SCOPE: &str = "/user.slice/user-1000.slice/user@1000.service/app.slice/app-pirita.scope";
const GAME_SCOPE: &str =
    "/user.slice/user-1000.slice/user@1000.service/app.slice/app-melibea-game-42.scope";

#[test]
fn launcher_exit_keeps_session() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("launcher")?;
    let proc_root = root.0.join("proc");
    process(&proc_root, 100, "Launcher.exe", Some(TOKEN), APP_SCOPE)?;
    process(&proc_root, 200, "Game.exe", Some(TOKEN), APP_SCOPE)?;
    process(&proc_root, 300, "wineserver", Some(TOKEN), APP_SCOPE)?;
    process(&proc_root, 400, "firefox", None, APP_SCOPE)?;
    process(&proc_root, 500, "Other.exe", Some("other"), APP_SCOPE)?;
    let mut liveness = Liveness::default();
    let first = scan(&proc_root, &root.0, TOKEN);
    let mut alive = first.alive.clone();
    alive.sort_unstable();
    assert_eq!(alive, [100, 200, 300]);
    assert!(!liveness.feed(&first));
    fs::remove_dir_all(proc_root.join("100"))?;
    for _ in 0..3 {
        let later = scan(&proc_root, &root.0, TOKEN);
        assert!(!later.only_wineserver);
        assert!(!liveness.feed(&later));
    }
    Ok(())
}

#[test]
fn wineserver_alone_ends_session_after_two_scans() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("wineserver")?;
    let proc_root = root.0.join("proc");
    process(&proc_root, 300, "wineserver", Some(TOKEN), APP_SCOPE)?;
    let mut liveness = Liveness::default();
    let only = scan(&proc_root, &root.0, TOKEN);
    assert!(only.only_wineserver);
    assert!(!liveness.feed(&only));
    assert!(liveness.feed(&only));
    // Nothing at all also ends it.
    let mut fresh = Liveness::default();
    std::fs::create_dir(root.0.join("nothing"))?;
    let empty = scan(&root.0.join("nothing"), &root.0, TOKEN);
    assert!(empty.alive.is_empty() && empty.only_wineserver);
    assert!(!fresh.feed(&empty));
    assert!(fresh.feed(&empty));
    // An unreadable /proc says nothing: it never ends the session.
    let mut blind = Liveness::default();
    let unknown = scan(&root.0.join("missing"), &root.0, TOKEN);
    assert!(unknown.unknown);
    assert!(!blind.feed(&unknown) && !blind.feed(&unknown));
    Ok(())
}

#[test]
fn frozen_scope_is_read_from_cgroup_events() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("frozen")?;
    let proc_root = root.0.join("proc");
    let cgroup_root = root.0.join("cgroup");
    process(&proc_root, 200, "Game.exe", Some(TOKEN), GAME_SCOPE)?;
    let events = cgroup_root.join(GAME_SCOPE.trim_start_matches('/'));
    fs::create_dir_all(&events)?;
    fs::write(events.join("cgroup.events"), "populated 1\nfrozen 0\n")?;
    assert!(!scan(&proc_root, &cgroup_root, TOKEN).frozen);
    fs::write(events.join("cgroup.events"), "populated 1\nfrozen 1\n")?;
    assert!(scan(&proc_root, &cgroup_root, TOKEN).frozen);
    // A frozen cgroup that is not a Melibea game scope does not count.
    let other = Scratch::new("frozen-other")?;
    let other_proc = other.0.join("proc");
    process(&other_proc, 200, "Game.exe", Some(TOKEN), APP_SCOPE)?;
    let other_events = other.0.join(APP_SCOPE.trim_start_matches('/'));
    fs::create_dir_all(&other_events)?;
    fs::write(other_events.join("cgroup.events"), "frozen 1\n")?;
    assert!(!scan(&other_proc, &other.0, TOKEN).frozen);
    Ok(())
}

fn window(id: u64) -> SuspendedWindow {
    SuspendedWindow {
        id,
        app_id: "steam_app_0".into(),
        title: "Game".into(),
    }
}

#[test]
fn frozen_time_not_counted() {
    let t0 = Instant::now();
    let mut tracker = Tracker::new();
    tracker.on_scan(false, t0);
    tracker.on_scan(true, t0 + Duration::from_secs(60));
    assert_eq!(
        tracker.paused(t0 + Duration::from_secs(60 + 3600)),
        Duration::from_secs(3600)
    );
    tracker.on_scan(false, t0 + Duration::from_secs(60 + 7200));
    tracker.on_scan(false, t0 + Duration::from_secs(60 + 7300));
    let paused = tracker.paused(t0 + Duration::from_secs(9000));
    assert_eq!(paused, Duration::from_secs(7200));
    let session = Session {
        program: ProgramId("g".into()),
        start: 1000,
        end: 1000 + 9000,
        paused_secs: paused.as_secs(),
    };
    assert_eq!(session.played(), 1800);
}

#[test]
fn pause_attributes_new_list_entry() {
    let t0 = Instant::now();
    // Freeze seen first, the list change after.
    let mut tracker = Tracker::new();
    tracker.on_suspended(1, &[window(7)], t0);
    tracker.on_scan(true, t0 + Duration::from_secs(60));
    assert_eq!(tracker.state(), PauseState::Paused { window_id: None });
    tracker.on_suspended(2, &[window(7), window(9)], t0 + Duration::from_secs(61));
    assert_eq!(tracker.state(), PauseState::Paused { window_id: Some(9) });
    // An older revision changes nothing.
    tracker.on_suspended(1, &[window(3)], t0 + Duration::from_secs(62));
    assert_eq!(tracker.state(), PauseState::Paused { window_id: Some(9) });
    tracker.on_scan(false, t0 + Duration::from_secs(70));
    tracker.on_suspended(3, &[window(7)], t0 + Duration::from_secs(70));
    assert_eq!(tracker.state(), PauseState::Running);

    // The list change first, the freeze in the next scan.
    let mut other = Tracker::new();
    other.on_suspended(5, &[window(11)], t0);
    other.on_scan(true, t0 + Duration::from_secs(2));
    assert_eq!(
        other.state(),
        PauseState::Paused {
            window_id: Some(11)
        }
    );
}

#[test]
fn pause_without_attribution_still_counts() {
    let t0 = Instant::now();
    let mut tracker = Tracker::new();
    tracker.on_scan(true, t0);
    // A first list with two games says which froze of neither.
    let other = SuspendedWindow {
        app_id: "other".into(),
        ..window(2)
    };
    tracker.on_suspended(1, &[window(1), other], t0 + Duration::from_secs(1));
    assert_eq!(tracker.state(), PauseState::Paused { window_id: None });
    tracker.on_scan(false, t0 + Duration::from_secs(30));
    assert_eq!(
        tracker.paused(t0 + Duration::from_secs(40)),
        Duration::from_secs(30)
    );
}

#[derive(Default)]
struct Recorded {
    calls: RefCell<Vec<String>>,
    alive: RefCell<Vec<u32>>,
    stubborn: Vec<u32>,
}

impl Host for &Recorded {
    fn resume(&mut self, window_id: Option<u64>) {
        self.calls
            .borrow_mut()
            .push(format!("resume {window_id:?}"));
    }
    fn alive(&mut self) -> Vec<u32> {
        self.alive.borrow().clone()
    }
    fn terminate(&mut self, pid: u32) {
        self.calls.borrow_mut().push(format!("term {pid}"));
        if !self.stubborn.contains(&pid) {
            self.alive.borrow_mut().retain(|alive| *alive != pid);
        }
    }
    fn kill(&mut self, pid: u32) {
        self.calls.borrow_mut().push(format!("kill {pid}"));
        self.alive.borrow_mut().retain(|alive| *alive != pid);
    }
    fn kill_wineserver(&mut self) {
        self.calls.borrow_mut().push("wineserver -k".into());
    }
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration.min(Duration::from_millis(1)));
    }
}

#[test]
fn close_resumes_before_kill() {
    let host = Recorded {
        alive: RefCell::new(vec![200, 201]),
        stubborn: vec![201],
        ..Recorded::default()
    };
    close::close(
        &mut &host,
        PauseState::Paused { window_id: Some(9) },
        false,
        Duration::from_millis(20),
    );
    assert_eq!(
        *host.calls.borrow(),
        [
            "resume Some(9)",
            "term 200",
            "term 201",
            "kill 201",
            "wineserver -k"
        ]
    );
}

#[test]
fn close_spares_shared_wineserver() {
    let host = Recorded {
        alive: RefCell::new(vec![200]),
        ..Recorded::default()
    };
    close::close(
        &mut &host,
        PauseState::Paused { window_id: None },
        true,
        Duration::from_millis(20),
    );
    assert_eq!(*host.calls.borrow(), ["resume None", "term 200"]);
    // A running game is never sent a resume: without an id it would reach
    // the focused window.
    host.calls.borrow_mut().clear();
    close::close(
        &mut &host,
        PauseState::Running,
        true,
        Duration::from_millis(20),
    );
    assert!(!host
        .calls
        .borrow()
        .iter()
        .any(|call| call.starts_with("resume")));
}

#[test]
fn guide_lock_single_owner() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = Scratch::new("guide")?;
    let first = Lock::try_acquire(&runtime.0)?;
    assert!(first.is_some());
    assert!(Lock::try_acquire(&runtime.0)?.is_none());
    drop(first);
    assert!(Lock::try_acquire(&runtime.0)?.is_some());
    Ok(())
}

#[test]
fn guide_resumes_last_paused() {
    assert_eq!(
        guide::on_press(Some(9)),
        Request::Resume { window_id: Some(9) }
    );
    assert_eq!(
        guide::on_press(None),
        Request::ToggleSuspend { window_id: None }
    );
}

#[test]
fn ledger_skips_corrupt_line() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("ledger")?;
    let path = dir.0.join("state/sessions.tsv");
    let session = |program: &str, start, end, paused_secs| Session {
        program: ProgramId(program.into()),
        start,
        end,
        paused_secs,
    };
    Ledger::append(&path, &session("a", 100, 400, 100))?;
    let mut text = fs::read_to_string(&path)?;
    text.push_str("garbage line\nb\t5\t1\t0\n\u{0}\u{1}\n");
    fs::write(&path, text)?;
    Ledger::append(&path, &session("a", 1000, 1600, 0))?;
    Ledger::append(&path, &session("c", 50, 60, 0))?;
    let sums = totals(&path, 900)?;
    let a = sums[&ProgramId("a".into())];
    assert_eq!((a.total, a.today, a.last), (800, 600, 1600));
    assert!(!sums.contains_key(&ProgramId("b".into())));
    assert_eq!(sums[&ProgramId("c".into())].today, 0);
    assert!(totals(&dir.0.join("missing.tsv"), 0)?.is_empty());
    Ok(())
}

#[test]
fn ledger_line_bounded() -> Result<(), Box<dyn std::error::Error>> {
    let dir = Scratch::new("bounded")?;
    let path = dir.0.join("sessions.tsv");
    let long = Session {
        program: ProgramId("x".repeat(MAX_LINE)),
        start: 1,
        end: 2,
        paused_secs: 0,
    };
    assert!(Ledger::append(&path, &long).is_err());
    let tab = Session {
        program: ProgramId("a\tb".into()),
        ..long
    };
    assert!(Ledger::append(&path, &tab).is_err());
    assert!(!path.exists());
    Ok(())
}

#[test]
fn live_marks_are_read_only_from_live_watchers() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{read_all, Ask, LiveState, Marker};
    let root = Scratch::new("live")?;
    let runtime = root.0.join("runtime");
    let proc_root = root.0.join("proc");
    let me = std::process::id();
    fs::create_dir_all(proc_root.join(me.to_string()))?;
    fs::write(
        proc_root.join(me.to_string()).join("cmdline"),
        b"/usr/bin/pirita\0--run\0game-1\0",
    )?;
    let mut marker = Marker::new(Some(&runtime), &ProgramId("game-1".into()));
    marker.set(LiveState::Paused { window_id: Some(7) });
    let live_dir = super::state::live_dir(&runtime);
    fs::write(live_dir.join("crashed"), "running 999999\n")?;
    fs::write(live_dir.join("bad name"), format!("running {me}\n"))?;
    let found = read_all(&runtime, &proc_root);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[&ProgramId("game-1".into())],
        LiveState::Paused { window_id: Some(7) }
    );
    // A window's close request reaches the watcher once.
    super::state::request(&runtime, &ProgramId("game-1".into()), Ask::Close)?;
    assert!(!marker.take(Ask::Resume));
    assert!(marker.take(Ask::Close));
    assert!(!marker.take(Ask::Close));
    assert_eq!(read_all(&runtime, &proc_root).len(), 1);
    drop(marker);
    assert!(read_all(&runtime, &proc_root).is_empty());
    // An id that cannot be a file name is never written.
    let mut odd = Marker::new(Some(&runtime), &ProgramId("../x".into()));
    odd.set(LiveState::Running);
    assert!(!root.0.join("runtime/pirita/x").exists());
    Ok(())
}

#[test]
fn a_game_with_a_live_watcher_is_not_started_twice() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{LiveState, Marker};
    let root = Scratch::new("twice")?;
    let runtime = root.0.join("runtime");
    let proc_root = root.0.join("proc");
    let me = std::process::id();
    fs::create_dir_all(proc_root.join(me.to_string()))?;
    fs::write(
        proc_root.join(me.to_string()).join("cmdline"),
        b"/usr/bin/pirita\0--run\0game-1\0",
    )?;
    let id = ProgramId("game-1".into());
    assert!(!super::is_live(&runtime, &proc_root, &id));
    let mut marker = Marker::new(Some(&runtime), &id);
    marker.set(LiveState::Running);
    assert!(super::is_live(&runtime, &proc_root, &id));
    assert!(!super::is_live(
        &runtime,
        &proc_root,
        &ProgramId("other".into())
    ));
    Ok(())
}

#[test]
fn close_kills_wineserver_inside_the_sandbox() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;

    use pirita_io::paths::Dirs;
    use pirita_io::sandbox::{sandbox, Host as SandboxHost, Place, Run};

    let scratch = Scratch::new("close-sandbox")?;
    let home = scratch.0.join("home/u");
    let prefix = home.join(".local/share/pirita/botellas/juegos/prefix");
    let runner = home.join(".local/share/pirita/runners/wine-10");
    let runtime = scratch.0.join("run");
    for dir in [&prefix, &runner, &runtime] {
        fs::create_dir_all(dir)?;
    }
    let record = scratch.0.join("bwrap.args");
    let bwrap = scratch.0.join("bwrap");
    fs::write(
        &bwrap,
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do echo \"$a\"; done > '{}'\n",
            record.display()
        ),
    )?;
    fs::set_permissions(&bwrap, fs::Permissions::from_mode(0o755))?;
    let dirs = Dirs::under(&home.join(".local/share"), &home.join(".local/state"));
    let host = SandboxHost {
        home: home.clone(),
        uid: 1000,
        runtime_dir: runtime,
        data: dirs.data(),
        config_home: None,
        env: Vec::new(),
        bwrap: Some(bwrap),
        dbus_proxy: None,
    };
    let place = Place {
        runner: Some(&runner),
        prefix: &prefix,
        exe: None,
        cwd: &prefix,
    };
    let sandbox = sandbox(
        &host,
        &dirs,
        &pirita_core::BaseSettings::default(),
        place,
        Run::Tool,
    )?;
    let wineserver = PathBuf::from("/r/bin/wineserver");
    let env = vec![("WINEPREFIX".to_owned(), prefix.display().to_string())];
    let mut system = close::SystemHost {
        client: None,
        token: TOKEN,
        wineserver: Some(&wineserver),
        env: &env,
        sandbox: &sandbox,
    };
    system.kill_wineserver();
    let args: Vec<String> = fs::read_to_string(&record)?
        .lines()
        .map(str::to_owned)
        .collect();
    let dash = args.iter().position(|a| a == "--").ok_or("no --")?;
    assert_eq!(args[dash + 1..], ["/r/bin/wineserver", "-k"]);
    assert!(args.iter().any(|a| a == "--die-with-parent"));
    let prefix = prefix.canonicalize()?.display().to_string();
    assert!(args.windows(3).any(|x| x == ["--bind", &prefix, &prefix]));
    Ok(())
}

#[test]
fn a_failed_start_is_left_for_every_reader() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{read_all, read_failures, write_failure, Failure, LiveState, Marker};
    let root = Scratch::new("failed")?;
    let runtime = root.0.join("runtime");
    let proc_root = root.0.join("proc");
    let (a, b, c) = (
        ProgramId("a".into()),
        ProgramId("b".into()),
        ProgramId("c".into()),
    );
    write_failure(&runtime, &a, Failure::NoBwrap);
    write_failure(&runtime, &b, Failure::Start);
    write_failure(&runtime, &c, Failure::Bus);
    let d = ProgramId("d".into());
    write_failure(&runtime, &d, Failure::Ended(3));
    // A failure is no live watcher: the program may start again.
    assert!(read_all(&runtime, &proc_root).is_empty());
    assert!(!super::is_live(&runtime, &proc_root, &a));
    let found = read_failures(&runtime);
    assert_eq!(found.get(&a), Some(&Failure::NoBwrap));
    assert_eq!(found.get(&b), Some(&Failure::Start));
    assert_eq!(found.get(&c), Some(&Failure::Bus));
    // Every reader finds it: the window and the layer both look.
    assert_eq!(read_failures(&runtime), found);
    // A stale failure is replaced by the next start's live state.
    write_failure(&runtime, &a, Failure::Start);
    let mut marker = Marker::new(Some(&runtime), &a);
    marker.set(LiveState::Running);
    assert!(!read_failures(&runtime).contains_key(&a));
    assert!(super::state::live_dir(&runtime).join("a").exists());
    // An id that cannot be a file name is never written.
    write_failure(&runtime, &ProgramId("../x".into()), Failure::Start);
    assert!(!root.0.join("runtime/pirita/x").exists());
    Ok(())
}

#[test]
fn run_errors_name_their_failure() {
    use super::state::Failure;
    use super::RunError;
    use pirita_io::sandbox::SandboxError;
    assert_eq!(
        RunError::Sandbox(SandboxError::MissingBwrap).failure(),
        Some(Failure::NoBwrap)
    );
    assert_eq!(
        RunError::Sandbox(SandboxError::Start("bwrap: x".into())).failure(),
        Some(Failure::Start)
    );
    assert_eq!(
        RunError::Bus(SandboxError::Start("no socket".into())).failure(),
        Some(Failure::Bus)
    );
    assert_eq!(
        RunError::NoRunner("w".into()).failure(),
        Some(Failure::NoRunner)
    );
    assert_eq!(
        RunError::NotExecutable("/g/run.sh".into()).failure(),
        Some(Failure::NotExecutable)
    );
    assert_eq!(
        Failure::from_words(Failure::NotExecutable.words().split(' ')),
        Some(Failure::NotExecutable)
    );
}

#[test]
fn a_failure_never_replaces_a_live_watcher() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{read_all, read_failures, write_failure_in, Failure, LiveState, Marker};
    let root = Scratch::new("failed-live")?;
    let runtime = root.0.join("runtime");
    let proc_root = root.0.join("proc");
    let me = std::process::id();
    fs::create_dir_all(proc_root.join(me.to_string()))?;
    fs::write(
        proc_root.join(me.to_string()).join("cmdline"),
        b"/usr/bin/pirita\0--run\0game-1\0",
    )?;
    let id = ProgramId("game-1".into());
    let mut marker = Marker::new(Some(&runtime), &id);
    marker.set(LiveState::Running);
    // A second start of the same game fails: the first keeps its state.
    write_failure_in(&runtime, &proc_root, &id, Failure::Start);
    assert_eq!(
        read_all(&runtime, &proc_root).get(&id),
        Some(&LiveState::Running)
    );
    // Reading failures leaves a live state where it was.
    assert!(read_failures(&runtime).is_empty());
    assert_eq!(
        read_all(&runtime, &proc_root).get(&id),
        Some(&LiveState::Running)
    );
    drop(marker);
    write_failure_in(&runtime, &proc_root, &id, Failure::Bus);
    assert_eq!(read_failures(&runtime).get(&id), Some(&Failure::Bus));
    // A retry forgets it, and only it.
    super::state::clear_failure(&runtime, &id);
    assert!(read_failures(&runtime).is_empty());
    assert_eq!(fs::read_dir(super::state::live_dir(&runtime))?.count(), 0);
    Ok(())
}

#[test]
fn an_unisolated_spawn_failure_is_no_sandbox_failure() {
    use super::{state::Failure, RunError};
    use pirita_io::sandbox::SandboxError;
    assert_eq!(
        RunError::Spawn(SandboxError::Empty).failure(),
        Some(Failure::Launch)
    );
}

/// A niri that lists no window `lists` times, then one of pid 42.
fn niri_with_a_late_window(path: &Path, lists: usize) -> std::io::Result<()> {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::os::unix::net::UnixListener::bind(path)?;
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().flatten().enumerate() {
            let mut request = String::new();
            if BufReader::new(&stream).read_line(&mut request).is_err() {
                continue;
            }
            let windows = if n < lists {
                "[]"
            } else {
                r#"[{"id":9,"pid":42,"app_id":"game"}]"#
            };
            let _ = writeln!(&stream, r#"{{"Ok":{{"Windows":{windows}}}}}"#);
        }
    });
    Ok(())
}

#[test]
fn a_game_is_starting_until_it_has_a_window() -> Result<(), Box<dyn std::error::Error>> {
    use super::Opening;
    use pirita_io::watch::output::FirstWindow;
    let root = Scratch::new("opening")?;
    let socket = root.0.join("niri");
    // Before the launch, one look with nothing, then the window.
    niri_with_a_late_window(&socket, 2)?;
    let start = Instant::now();
    let mut opening = Opening::new(FirstWindow::over(Some(&socket), &root.0), start);
    let step = Duration::from_millis(500);
    // No process of the game yet: nothing to look for.
    assert_eq!(opening.over(&[], start), None);
    assert_eq!(opening.over(&[42], start + step), None);
    assert!(opening.waiting());
    assert_eq!(opening.over(&[42], start + 2 * step), Some(Some(9)));
    assert!(!opening.waiting());
    // A game that never shows one counts as running after a minute.
    let mut silent = Opening::new(FirstWindow::over(Some(&socket), &root.0), start);
    assert_eq!(silent.over(&[7], start + step), None);
    assert_eq!(
        silent.over(&[7], start + Duration::from_secs(60)),
        Some(None)
    );
    Ok(())
}

#[test]
fn a_game_that_ends_starting_says_so() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{read_all, read_failures, Failure, LiveState, Marker};
    let root = Scratch::new("ended")?;
    let runtime = root.0.join("runtime");
    let proc_root = root.0.join("proc");
    let id = ProgramId("a".into());
    let mut marker = Marker::new(Some(&runtime), &id);
    marker.set(LiveState::Starting);
    let own = proc_root.join(std::process::id().to_string());
    fs::create_dir_all(&own)?;
    fs::write(own.join("cmdline"), "pirita\0--run\0a\0")?;
    assert_eq!(
        read_all(&runtime, &proc_root).get(&id),
        Some(&LiveState::Starting)
    );
    // The reason takes the marker's place, survives it, and is there for
    // every reader.
    marker.fail(Failure::Ended(3));
    drop(marker);
    for _ in 0..2 {
        assert_eq!(read_failures(&runtime).get(&id), Some(&Failure::Ended(3)));
    }
    Ok(())
}

#[test]
fn a_native_session_ends_when_its_process_exits() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("native-exit")?;
    let proc_root = root.0.join("proc");
    process(&proc_root, 200, "factorio", Some(TOKEN), APP_SCOPE)?;
    let mut liveness = Liveness::default();
    assert!(!liveness.feed(&scan(&proc_root, &root.0, TOKEN)));
    fs::remove_dir_all(proc_root.join("200"))?;
    assert!(!liveness.feed(&scan(&proc_root, &root.0, TOKEN)));
    assert!(liveness.feed(&scan(&proc_root, &root.0, TOKEN)));
    Ok(())
}

#[test]
fn closing_without_a_wineserver_runs_nothing_more() {
    let sandbox = pirita_io::sandbox::Sandbox::off();
    let mut host = close::SystemHost {
        client: None,
        token: TOKEN,
        wineserver: None,
        env: &[],
        sandbox: &sandbox,
    };
    close::Host::kill_wineserver(&mut host);
}

#[test]
fn a_native_file_without_permission_fails_before_starting() -> Result<(), Box<dyn std::error::Error>>
{
    let root = Scratch::new("noexec")?;
    let exe = root.0.join("run.sh");
    fs::write(&exe, "echo")?;
    let program = pirita_core::Program {
        id: ProgramId("n".into()),
        name: "Run".into(),
        exe: exe.clone(),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: pirita_core::Home::Loose,
        settings: pirita_core::ProgramSettings::default(),
        broken: false,
        native: true,
        hidden_in: Default::default(),
    };
    let dirs = pirita_io::paths::Dirs::under(&root.0.join("data"), &root.0.join("state"));
    let mut marked = None;
    let error = super::native::watch(
        super::native::Job {
            dirs: &dirs,
            home_dir: root.0.clone(),
            program: &program,
            base: &pirita_core::BaseSettings::default(),
            scripts: super::scripts::Scripts::new(
                &dirs,
                &root.0,
                &program,
                &pirita_core::BaseSettings::default(),
            ),
        },
        &mut marked,
    );
    assert!(matches!(error, Err(super::RunError::NotExecutable(path)) if path == exe));
    Ok(())
}

fn scripted(exe: PathBuf) -> pirita_core::Program {
    pirita_core::Program {
        id: ProgramId("n".into()),
        name: "Run".into(),
        exe,
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: pirita_core::Home::Loose,
        settings: pirita_core::ProgramSettings::default(),
        broken: false,
        native: true,
        hidden_in: Default::default(),
    }
}

#[test]
fn the_after_script_runs_and_reports_its_code() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("after")?;
    let script = root.0.join("after.sh");
    fs::write(&script, "echo \"$PIRITA_PROGRAM\" > ran\nexit 4\n")?;
    let effective = pirita_core::BaseSettings {
        post_script: Some(script),
        ..pirita_core::BaseSettings::default()
    };
    let dirs = pirita_io::paths::Dirs::under(&root.0.join("data"), &root.0.join("state"));
    let program = scripted(root.0.join("game/run"));
    let scripts = super::scripts::Scripts::new(&dirs, &root.0, &program, &effective);
    assert!(!root.0.join("ran").exists());
    assert_eq!(scripts.after(), Some(pirita_core::ScriptFault::Exit(4)));
    assert_eq!(fs::read_to_string(root.0.join("ran"))?, "Run\n");
    Ok(())
}

#[test]
fn a_script_in_the_prefix_at_the_start_never_runs() -> Result<(), Box<dyn std::error::Error>> {
    let root = Scratch::new("refused")?;
    let dirs = pirita_io::paths::Dirs::under(&root.0.join("data"), &root.0.join("state"));
    let inside = dirs.data().join("sueltos/n/prefix/x.sh");
    fs::create_dir_all(inside.parent().ok_or("no parent")?)?;
    fs::write(&inside, "touch ran\n")?;
    let effective = pirita_core::BaseSettings {
        pre_script: Some(inside.clone()),
        post_script: Some(inside.clone()),
        ..pirita_core::BaseSettings::default()
    };
    let program = scripted(root.0.join("game/run"));
    let scripts = super::scripts::Scripts::new(&dirs, &root.0, &program, &effective);
    let refused = pirita_core::ScriptFault::Writable;
    assert_eq!(
        scripts.before(&mut || false),
        pirita_io::script::Outcome::Failed(refused)
    );
    assert_eq!(scripts.after(), Some(refused));
    assert!(!inside.with_file_name("ran").exists());
    Ok(())
}

#[test]
fn skipping_the_before_script_lasts_one_start() -> Result<(), Box<dyn std::error::Error>> {
    use super::state::{set_skip_before_script, take_skip_before_script};
    let root = Scratch::new("skip")?;
    let id = ProgramId("n".into());
    set_skip_before_script(&root.0, &id, true)?;
    assert!(take_skip_before_script(&root.0, &id));
    assert!(!take_skip_before_script(&root.0, &id));
    set_skip_before_script(&root.0, &id, true)?;
    set_skip_before_script(&root.0, &id, false)?;
    assert!(!take_skip_before_script(&root.0, &id));
    set_skip_before_script(&root.0, &id, false)?;
    Ok(())
}

#[test]
fn a_script_failure_survives_the_state_file() {
    use pirita_core::{ScriptFault, ScriptMoment};
    for moment in [ScriptMoment::Before, ScriptMoment::After] {
        for fault in [
            ScriptFault::Exit(-1),
            ScriptFault::Signal,
            ScriptFault::Spawn,
            ScriptFault::TimedOut,
            ScriptFault::Writable,
        ] {
            let failure = super::state::Failure::Script(moment, fault);
            assert_eq!(
                super::state::Failure::from_words(failure.words().split(' ')),
                Some(failure)
            );
        }
    }
}
