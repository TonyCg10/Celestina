use selenita_core::runner::{self, RunError};
use selenita_core::tools::{
    grim_argv, niri_window_argv, resolve, slurp_argv, slurp_colour, wl_copy_argv,
};
use selenita_core::{Geometry, Target};
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

fn words(argv: &[OsString]) -> Vec<String> {
    argv.iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect()
}

const GEOMETRY: Geometry = Geometry {
    x: 10,
    y: -20,
    w: 300,
    h: 400,
};

#[test]
fn grim_takes_an_output_a_window_or_a_region() {
    let out = Path::new("/tmp/out.png");
    let all = Target::Screen {
        output: String::new(),
    };
    assert_eq!(
        words(&grim_argv(&all, out, None)),
        ["grim", "-t", "png", "/tmp/out.png"]
    );
    assert_eq!(
        words(&grim_argv(&all, out, Some("DP-1"))),
        ["grim", "-t", "png", "-o", "DP-1", "/tmp/out.png"]
    );
    let one = Target::Screen {
        output: "HDMI-A-1".to_owned(),
    };
    assert_eq!(
        words(&grim_argv(&one, out, None)),
        ["grim", "-t", "png", "-o", "HDMI-A-1", "/tmp/out.png"]
    );
    let region = Target::Region { geometry: GEOMETRY };
    assert_eq!(
        words(&grim_argv(&region, out, None)),
        ["grim", "-t", "png", "-g", "10,-20 300x400", "/tmp/out.png"]
    );
    let window = Target::Window {
        id: 7,
        geometry: GEOMETRY,
        app_id: "x".to_owned(),
        title: "y".to_owned(),
    };
    assert_eq!(
        words(&grim_argv(&window, out, None))[3..5],
        ["-g", "10,-20 300x400"]
    );
}

#[test]
fn slurp_wl_copy_and_niri_argv() {
    assert_eq!(
        words(&slurp_argv("#3e91ffff", "#00000040")),
        [
            "slurp",
            "-c",
            "#3e91ffff",
            "-b",
            "#00000040",
            "-f",
            "%x,%y %wx%h"
        ]
    );
    assert_eq!(words(&wl_copy_argv()), ["wl-copy", "--type", "image/png"]);
    assert_eq!(
        words(&niri_window_argv(Path::new("/tmp/w.png"), Some(45)))[..6],
        ["niri", "msg", "action", "screenshot-window", "--id", "45"]
    );
    assert_eq!(
        words(&niri_window_argv(Path::new("/tmp/w.png"), None)),
        [
            "niri",
            "msg",
            "action",
            "screenshot-window",
            "--write-to-disk",
            "true",
            "--show-pointer",
            "false",
            "--path",
            "/tmp/w.png"
        ]
    );
}

#[test]
fn qt_colours_become_slurps() {
    assert_eq!(slurp_colour("#3e91ff").as_deref(), Some("#3e91ffff"));
    assert_eq!(slurp_colour("#663E91FF").as_deref(), Some("#3e91ff66"));
    assert_eq!(slurp_colour("blue"), None);
    assert_eq!(slurp_colour("#12345"), None);
    assert_eq!(slurp_colour("#zzzzzz"), None);
}

#[test]
fn a_stub_folder_replaces_the_program_only() {
    let argv = resolve(wl_copy_argv(), Some(Path::new("/stubs")));
    assert_eq!(words(&argv), ["/stubs/wl-copy", "--type", "image/png"]);
    assert_eq!(words(&resolve(wl_copy_argv(), None))[0], "wl-copy");
}

fn sh(script: &str) -> Vec<OsString> {
    vec!["sh".into(), "-c".into(), script.into()]
}

#[test]
fn the_runner_returns_output_and_feeds_input() {
    let output = runner::run(
        &sh("cat; echo done"),
        Some(b"png bytes "),
        Duration::from_secs(5),
    )
    .expect("runs");
    assert_eq!(output.stdout, b"png bytes done\n");
}

#[test]
fn the_runner_kills_a_child_at_the_deadline() {
    let started = Instant::now();
    let result = runner::run(&sh("sleep 5"), None, Duration::from_millis(200));
    assert_eq!(result, Err(RunError::Deadline("sh".to_owned())));
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_runner_types_failures_and_missing_programs() {
    assert_eq!(
        runner::run(
            &sh("echo warning >&2; echo selection cancelled >&2; exit 1"),
            None,
            Duration::from_secs(5)
        ),
        Err(RunError::Failed {
            program: "sh".to_owned(),
            code: Some(1),
            stderr: "selection cancelled".to_owned()
        })
    );
    assert_eq!(
        runner::run(&["/nonexistent/grim".into()], None, Duration::from_secs(1)),
        Err(RunError::Missing("/nonexistent/grim".to_owned()))
    );
    assert_eq!(
        runner::run(&[], None, Duration::from_secs(1)),
        Err(RunError::NoProgram)
    );
}

#[test]
fn a_quiet_child_leaves_no_pipe_to_a_forked_server() {
    // The child forks a sleeper that would hold an inherited pipe for 5 s.
    let started = Instant::now();
    runner::run_quiet(
        &sh("(sleep 5 &) ; cat >/dev/null"),
        Some(b"png"),
        Duration::from_secs(3),
    )
    .expect("runs");
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_running_child_stops_on_sigint_and_is_killed_at_the_deadline() {
    use selenita_core::runner::{start, Exit};
    use std::time::{Duration, Instant};
    // `sleep` dies of SIGINT at once. The runner starts it with SIGINT at its
    // default, even from a test process that a CI runner started with SIGINT
    // ignored. Not through `sh`: dash, the CI's `sh`, waits for its foreground
    // `sleep` before acting on a SIGINT that only it received.
    let argv: Vec<OsString> = ["sleep", "30"].into_iter().map(OsString::from).collect();
    let mut running = start(&argv, None).expect("started");
    assert_eq!(running.name(), "sleep");
    assert!(running.poll().is_none());
    running.interrupt().expect("interrupted");
    let (exited, exit) = running.wait_until(Duration::from_secs(5));
    assert!(exited, "SIGINT never stopped it: {exit:?}");
    // 130 from `sh`, or a signal death.
    assert!(matches!(exit.code, Some(130) | None), "{exit:?}");

    let argv: Vec<OsString> = ["sh", "-c", "trap '' INT; sleep 30"]
        .into_iter()
        .map(OsString::from)
        .collect();
    let mut stubborn = start(&argv, None).expect("started");
    std::thread::sleep(Duration::from_millis(100));
    stubborn.interrupt().expect("interrupted");
    let began = Instant::now();
    let (exited, exit) = stubborn.wait_until(Duration::from_millis(300));
    assert!(!exited, "the deadline kills it");
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(
        exit,
        Exit {
            code: None,
            stderr: String::new()
        }
    );
    assert!(start(&[OsString::from("/nonexistent/launcher")], None).is_err());
}

/// The window's loop blocks SIGINT and SIGTERM in its thread (its signalfd
/// reads them), and every thread made after it, the recording worker's
/// among them, inherits that mask. A child must not: `gst-launch-1.0 -e`
/// with SIGINT blocked never reaches its EOS, and the stop ran into its
/// deadline and lost the recording (found on 2026-12-15 in a nest with the
/// real portal). The child starts with an empty mask and SIGINT at its
/// default, whatever the thread that starts it blocks or ignores.
#[test]
fn a_child_started_from_a_thread_that_blocks_sigint_still_stops_on_it() {
    use nix::sys::signal::{pthread_sigmask, SigSet, SigmaskHow, Signal};
    use selenita_core::runner::start;
    std::thread::spawn(|| {
        let mut blocked = SigSet::empty();
        blocked.add(Signal::SIGINT);
        blocked.add(Signal::SIGTERM);
        pthread_sigmask(SigmaskHow::SIG_BLOCK, Some(&blocked), None).expect("blocked");
        let argv: Vec<OsString> = [
            "sh",
            "-c",
            "grep SigBlk /proc/self/status >&2; exec sleep 30",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let mut running = start(&argv, None).expect("started");
        std::thread::sleep(Duration::from_millis(200));
        running.interrupt().expect("interrupted");
        let (exited, exit) = running.wait_until(Duration::from_secs(3));
        assert!(exited, "SIGINT never reached the child: {exit:?}");
        assert!(matches!(exit.code, Some(130) | None), "{exit:?}");
        assert_eq!(exit.stderr, "SigBlk:\t0000000000000000");
    })
    .join()
    .expect("the test thread");
}
