//! `hematita-rust`: the Rust build of Hematita, run beside the Qt build until
//! the switch unit (plan `2026-12-13-hematita-rust-plan.md`). Never run it
//! against the real session from a development session: use a nested niri.

use std::process::ExitCode;

use celestina_app::{run, WindowOptions};
use hematita_rust::{
    activation::{self, Raise},
    app::{shortcuts, Hematita, Message},
    args::Args,
    copy,
    fake::{self, Mode},
    worker,
};

/// The size the window opens at, and the smallest it takes. Token
/// candidates: no token names a window size.
const OPEN_SIZE: (u32, u32) = (1000, 680);
const MIN_SIZE: (u32, u32) = (640, 420);

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "hematita-rust: {problem}\nusage: hematita-rust [--exit-after SECONDS] [--metrics] [--log-sections] [FOLDER]"
            );
            return ExitCode::from(2);
        }
    };
    // The folder as an absolute path, so a running window it is handed to
    // reads the same folder whatever its own working directory.
    let folder = args
        .folder
        .as_ref()
        .map(|folder| std::path::absolute(folder).unwrap_or_else(|_| folder.clone()));
    // Claim the name before any window exists: a second launch hands over to
    // the first (with its folder) and exits 0 here.
    let raise = Raise::new();
    let owner = activation::claim(&raise, folder.as_slice());

    let mode = Mode::from_env();
    if mode == Mode::Fake {
        eprintln!("hematita-rust: {}=1, scripted machine", fake::VARIABLE);
    }
    let app = Hematita::new(mode).logging_sections(args.log_sections);
    let workers = app.workers();
    let options = WindowOptions {
        app_id: activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        shortcuts: shortcuts(),
        exit_after: args.exit_after,
        metrics: args.metrics,
    };
    let outcome = run(app, options, |sender| {
        let raising = sender.clone();
        raise.connect(move |message| {
            // A loop that is gone has nobody to raise.
            let _ = raising.send(message);
        });
        workers.connect(sender.clone());
        // The folder argument opens Almacenamiento once the loop runs, so
        // its first read has somewhere to answer.
        if let Some(folder) = folder {
            let _ = sender.send(Message::Open(folder));
        }
        let snapshots = sender;
        if let Err(error) = worker::subscribe(mode, move |snapshot| {
            // A loop that is gone has nobody to show it to.
            snapshots.send(Message::Snapshot(snapshot)).is_ok()
        }) {
            // The window still opens: its pages say nothing came.
            eprintln!("hematita-rust: the sampler did not start: {error}");
        }
        // Requests that arrived before the loop ran are delivered now.
        if let Some(owner) = &owner {
            owner.attach();
        }
    });
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("hematita-rust: {error}");
            ExitCode::FAILURE
        }
    }
}
