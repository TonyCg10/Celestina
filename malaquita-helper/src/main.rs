//! `malaquita-helper <operation> [names…]`, started by pkexec: wires stdin,
//! stdout, the system configuration and libalpm, then runs one request.

#![forbid(unsafe_code)]

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use malaquita_helper::backend::AlpmTransactions;
use malaquita_helper::config::{self, Settings};
use malaquita_helper::console::{self, Console};
use malaquita_helper::{cleanup, copy, exit_code, files, protected, run, Invocation};
use malaquita_proto::QUESTION_DEADLINE_SECS;
use rustix::fs::Mode;

fn main() -> ExitCode {
    // pacman's umask: files root creates are never group or world writable,
    // whatever the caller's umask was.
    rustix::process::umask(Mode::from_raw_mode(0o022));
    let euid_is_root = rustix::process::geteuid().is_root();
    let argv: Option<Vec<String>> = std::env::args_os()
        .skip(1)
        .map(|word| word.into_string().ok())
        .collect();
    let invocation = Invocation {
        argv,
        pkexec_uid: std::env::var("PKEXEC_UID").ok(),
        euid_is_root,
        staging: PathBuf::from(files::STAGING_BASE),
        release: protected::running_release(),
    };
    let console = Rc::new(Console::new(
        Box::new(io::stdout()),
        console::spawn_reader(io::stdin()),
        Duration::from_secs(QUESTION_DEADLINE_SECS),
    ));
    if euid_is_root {
        // No path the caller chose stays relative to its working directory.
        let _ = std::env::set_current_dir("/");
        // Out of the caller's session: a closed terminal or window sends no
        // SIGHUP into a running commit.
        if rustix::process::setsid().is_err() {
            console.log(copy::SETSID_FAILED);
        }
    }
    let open = |console: &Rc<Console>| {
        let config = config::load().map_err(|error| error.to_string())?;
        let settings = Settings::from_config(&config);
        let trans = AlpmTransactions::open(&config, console).map_err(|error| error.to_string())?;
        Ok((trans, settings))
    };
    let outcome = run(&invocation, &console, open, &mut cleanup::run_fixed);
    ExitCode::from(exit_code(&outcome))
}
