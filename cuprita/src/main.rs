//! `cuprita`: the suite's settings and personalization window, written in
//! Rust on `celestina-app` (plan CUP-4). Never run it against the real
//! session from a development session: use a nested niri.

use std::process::ExitCode;

use celestina_app::{run, WindowOptions};
use cuprita::{
    activation::{self, Raise},
    app::{shortcuts, Cuprita},
    args::Args,
    copy,
    fake::Mode,
};

/// The size the window opens at and the smallest it takes.
const OPEN_SIZE: (u32, u32) = (880, 640);
const MIN_SIZE: (u32, u32) = (560, 420);

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "cuprita: {problem}\nusage: cuprita [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    // Claim the name before any window exists: a second launch hands over to
    // the first and exits 0 here.
    let raise = Raise::new();
    let owner = activation::claim(&raise);

    if Mode::from_env() == Mode::Fake {
        eprintln!("cuprita: CUPRITA_FAKE=1, scripted backends");
    }
    let app = Cuprita::new().logging_sections(args.log_sections);
    let workers = app.workers();
    let options = WindowOptions {
        app_id: activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        shortcuts: shortcuts(),
        exit_after: args.exit_after,
        metrics: args.metrics,
        // Cuprita draws only the suite's own icons.
        icon_themes: celestina_paint::IconThemes::SuiteOnly,
    };
    let outcome = run(app, options, |sender| {
        raise.connect(sender.clone());
        workers.connect(sender);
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
            eprintln!("cuprita: {error}");
            ExitCode::FAILURE
        }
    }
}
