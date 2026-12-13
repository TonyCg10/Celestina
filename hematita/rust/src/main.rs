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
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "hematita-rust: {problem}\nusage: hematita-rust [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    // Claim the name before any window exists: a second launch hands over to
    // the first and exits 0 here.
    let raise = Raise::new();
    let owner = activation::claim(&raise);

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
        raise.connect(sender.clone());
        workers.connect(sender.clone());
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
