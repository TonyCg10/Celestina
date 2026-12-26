//! `barita`: the suite's security centre. Never run it against the real session from a development
//! session: use `BARITA_FAKE=1` in a nested niri.

use std::process::ExitCode;

use barita::{
    activation,
    app::{window_options, Barita, Message},
    args::Args,
    clock::Zone,
    source::{source_of, Env, Wake, Workers, VARIABLE},
};
use celestina_app::{activation::Handoff, mode::Mode, run};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "barita: {problem}\nusage: barita [--page NAME | --app KEY | --pkg BASE | --area quarantine] [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    // Claim the name before any window exists: a second launch raises the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let target = args.target();
    let owner = activation::claim(&raise, target.as_ref());

    let mode = Mode::from_env(VARIABLE);
    if mode == Mode::Fake {
        eprintln!("barita: {VARIABLE}=1, the preview's data");
    }
    let wake = Wake::new();
    let workers = Workers::new();
    let env = Env {
        source: source_of(mode, &wake),
        workers: workers.clone(),
        zone: Zone::local(),
    };
    let mut app = Barita::new(env)
        .logging_sections(args.common.log_sections)
        .reading_desktop_entries(mode == Mode::Real);
    if let Some(target) = target {
        app.open(target);
    }
    let options = window_options(args.common.exit_after, args.common.metrics);
    let outcome = run(app, options, |sender| {
        raise.connect_sender(sender.clone());
        workers.connect(sender.clone());
        wake.connect(sender);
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
            eprintln!("barita: {error}");
            ExitCode::FAILURE
        }
    }
}
