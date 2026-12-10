//! Tests of the updates worker's process runner (CEL-I-043) against stub
//! `checkupdates`, `paru` and `nice` scripts in a scratch directory that is
//! the first entry of the search path the runner gives its child. The test
//! process's own environment is never changed, and the real tools are never
//! run: every program a test runs has a stub in front of it.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use celestina::providers::updates::{
    Program, Run, Runner, SystemRunner, Timing, OUTPUT_CAP, STDERR_CAP, TERM_GRACE,
};

/// Held for writing while a stub is written and for reading while a runner
/// starts a child. The tests run in parallel threads: a child forked while
/// another thread still has a stub open for writing keeps a copy of that
/// file until its own `exec`, and starting that stub in the meantime fails
/// with `ETXTBSY` ("Text file busy"), so the run came back with no exit.
static STUBS: RwLock<()> = RwLock::new(());

/// A fresh directory under the system temp dir, named for the test.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("celestina-updates-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create the scratch directory");
    dir
}

fn stub(dir: &Path, name: &str, body: &str) {
    let _writing = STUBS.write().unwrap_or_else(PoisonError::into_inner);
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).expect("write a stub");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod a stub");
}

/// The stubs first, then the system's directories for `sh`, `sleep` and the
/// like.
fn runner(dir: &Path, bound: Duration) -> SystemRunner {
    let timing = Timing {
        run_bound: bound,
        ..Timing::default()
    };
    let path = format!("{}:/usr/bin:/bin", dir.display());
    SystemRunner::with_search_path(path, &timing)
}

/// `runner.run`, with no stub open for writing while it starts its child.
fn run(runner: &mut SystemRunner, program: Program, shutdown: &AtomicBool) -> Run {
    let _starting = STUBS.read().unwrap_or_else(PoisonError::into_inner);
    runner.run(program, shutdown)
}

fn gone(pid: &str) -> bool {
    match fs::read_to_string(format!("/proc/{}/stat", pid.trim())) {
        Err(_) => true,
        // A zombie waiting for init is dead too.
        Ok(stat) => stat
            .rsplit_once(')')
            .is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')),
    }
}

fn eventually_gone(pid: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        if gone(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_run_past_its_bound_is_killed() {
    let dir = scratch("bound");
    let pids = dir.join("pids");
    stub(
        &dir,
        "checkupdates",
        &format!(
            "echo $$ > '{p}'\nsleep 30 &\necho $! >> '{p}'\nwait\n",
            p = pids.display()
        ),
    );
    let mut runner = runner(&dir, Duration::from_millis(300));
    let started = Instant::now();
    let run = run(&mut runner, Program::Checkupdates, &AtomicBool::new(false));
    let took = started.elapsed();
    assert_eq!(run.exit, None);
    assert!(!run.missing);
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(took < Duration::from_secs(5), "{took:?}");
    let pids = fs::read_to_string(&pids).expect("the stub wrote its pids");
    let pids: Vec<&str> = pids.lines().collect();
    assert_eq!(pids.len(), 2, "the script and its sleep");
    for pid in pids {
        assert!(eventually_gone(pid), "pid {pid} still runs");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_shutdown_kills_a_running_child() {
    let dir = scratch("shutdown");
    stub(&dir, "checkupdates", "sleep 30\n");
    let mut runner = runner(&dir, Duration::from_secs(60));
    let shutdown = std::sync::Arc::new(AtomicBool::new(false));
    let raise = {
        let shutdown = std::sync::Arc::clone(&shutdown);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(200));
            shutdown.store(true, std::sync::atomic::Ordering::Release);
        })
    };
    let started = Instant::now();
    let run = run(&mut runner, Program::Checkupdates, &shutdown);
    assert_eq!(run.exit, None);
    assert!(started.elapsed() < Duration::from_secs(5));
    let _ = raise.join();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_runner_never_runs_anything_but_the_two_programs() {
    let dir = scratch("argv");
    let log = dir.join("log");
    let log = log.display();
    // `nice` records its argv and runs the rest, as the real one does.
    stub(
        &dir,
        "nice",
        &format!("printf 'nice %s\\n' \"$*\" >> '{log}'\nshift 2\nexec \"$@\"\n"),
    );
    let record = |name: &str, exit: i32, out: &str| {
        format!(
            "printf '{name} %s|LC_ALL=%s|in=%s|err=%s\\n' \"$*\" \"$LC_ALL\" \
             \"$(readlink /proc/$$/fd/0)\" \"$(readlink /proc/$$/fd/2 | cut -d: -f1)\" >> '{log}'\n\
             printf '{out}'\nexit {exit}\n"
        )
    };
    stub(
        &dir,
        "checkupdates",
        &record("checkupdates", 0, "a 1 -> 2\\n"),
    );
    stub(&dir, "paru", &record("paru", 1, ""));
    let mut runner = runner(&dir, Duration::from_secs(10));
    let flag = AtomicBool::new(false);

    let repo = run(&mut runner, Program::Checkupdates, &flag);
    assert_eq!((repo.exit, repo.stdout.as_str()), (Some(0), "a 1 -> 2\n"));
    let aur = run(&mut runner, Program::ParuQua, &flag);
    assert_eq!((aur.exit, aur.stdout.as_str()), (Some(1), ""));

    let logged = fs::read_to_string(dir.join("log")).expect("the stubs logged");
    assert_eq!(
        logged.lines().collect::<Vec<_>>(),
        vec![
            "nice -n 19 checkupdates",
            "checkupdates |LC_ALL=C|in=/dev/null|err=pipe",
            "nice -n 19 paru -Qua",
            "paru -Qua|LC_ALL=C|in=/dev/null|err=pipe",
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn output_is_capped() {
    let dir = scratch("cap");
    // 10 MiB on stdout, then a long sleep it never reaches.
    stub(
        &dir,
        "checkupdates",
        "head -c 10485760 /dev/zero | tr '\\0' 'a'\nsleep 30\n",
    );
    let mut runner = runner(&dir, Duration::from_secs(20));
    let started = Instant::now();
    let run = run(&mut runner, Program::Checkupdates, &AtomicBool::new(false));
    assert!(run.stdout.len() <= OUTPUT_CAP, "{}", run.stdout.len());
    assert_eq!(run.exit, None, "an oversized answer is cut short");
    assert!(started.elapsed() < Duration::from_secs(10));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_program_not_on_the_search_path_is_missing() {
    let dir = scratch("missing");
    // Only the empty scratch directory: the real tools cannot be found.
    let mut runner = SystemRunner::with_search_path(dir.as_os_str(), &Timing::default());
    let flag = AtomicBool::new(false);
    for program in [Program::Checkupdates, Program::ParuQua] {
        let run = run(&mut runner, program, &flag);
        assert!(run.missing, "{program:?}");
        assert_eq!(run.exit, None);
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn stderr_is_read_and_bounded() {
    let dir = scratch("stderr");
    // An error line, then 200 KiB more on stderr: the child never blocks and
    // only the first STDERR_CAP bytes are kept.
    stub(
        &dir,
        "paru",
        "echo 'error: could not resolve host' >&2\n\
         head -c 204800 /dev/zero | tr '\\0' 'e' >&2\nexit 1\n",
    );
    let mut runner = runner(&dir, Duration::from_secs(20));
    let started = Instant::now();
    let run = run(&mut runner, Program::ParuQua, &AtomicBool::new(false));
    assert_eq!(run.exit, Some(1));
    assert_eq!(run.stdout, "");
    assert!(run.stderr.starts_with("error: could not resolve host"));
    assert_eq!(run.stderr.len(), STDERR_CAP);
    assert!(started.elapsed() < Duration::from_secs(10));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cut_run_gets_sigterm_first() {
    let dir = scratch("term");
    let marker = dir.join("terminated");
    stub(
        &dir,
        "checkupdates",
        &format!(
            "trap \"echo term > '{m}'; exit 0\" TERM\nsleep 30 &\nwait\nwait\n",
            m = marker.display()
        ),
    );
    let mut runner = runner(&dir, Duration::from_millis(500));
    let started = Instant::now();
    let run = run(&mut runner, Program::Checkupdates, &AtomicBool::new(false));
    assert_eq!(run.exit, None);
    assert!(marker.exists(), "the trap saw SIGTERM");
    assert!(started.elapsed() < TERM_GRACE, "it left on its own");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_child_that_ignores_sigterm_is_killed_after_the_grace() {
    let dir = scratch("stubborn");
    let pids = dir.join("pids");
    stub(
        &dir,
        "checkupdates",
        &format!(
            "trap '' TERM\necho $$ > '{p}'\nwhile :; do sleep 1; done\n",
            p = pids.display()
        ),
    );
    let mut runner = runner(&dir, Duration::from_millis(300));
    let started = Instant::now();
    let run = run(&mut runner, Program::Checkupdates, &AtomicBool::new(false));
    let took = started.elapsed();
    assert_eq!(run.exit, None);
    assert!(took >= TERM_GRACE, "{took:?}");
    assert!(took < TERM_GRACE + Duration::from_secs(4), "{took:?}");
    let pid = fs::read_to_string(&pids).expect("the stub wrote its pid");
    assert!(eventually_gone(&pid), "pid {pid} still runs");
    let _ = fs::remove_dir_all(&dir);
}
