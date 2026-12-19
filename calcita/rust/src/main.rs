//! `calcita-rust`: the PDF reader written in Rust (plan
//! `2026-12-18-calcita-rust-plan.md`). Never run it against the real session
//! from a development session: use a nested niri.

use std::process::ExitCode;

use calcita_rust::{
    activation,
    app::{window_options, Calcita, Message},
    args::Args,
};
use celestina_app::{activation::Handoff, run};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "calcita-rust: {problem}\nusage: calcita-rust [--exit-after SECONDS] [--metrics] [FILE|URI…]"
            );
            return ExitCode::from(2);
        }
    };
    // Absolute paths, so a running window they are handed to reads the same
    // files whatever its own working directory.
    let paths: Vec<_> = args
        .paths
        .iter()
        .map(|path| std::path::absolute(path).unwrap_or_else(|_| path.clone()))
        .collect();
    // Claim the name before any window exists: a second launch hands its
    // paths over to the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let owner = activation::claim(&raise, &paths);
    // A store that cannot be read lists no recents; the window still opens.
    let recents = calcita_core::recent::RecentStore::load().unwrap_or_default();
    let options = window_options(args.common.exit_after, args.common.metrics);
    let app = Calcita::with_recents(paths, recents);
    let posts = app.posts();
    let outcome = run(app, options, |sender| {
        posts.connect(sender.clone());
        // The command line's documents open once the loop runs.
        let _ = sender.send(Message::Start);
        raise.connect_sender(sender);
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
            eprintln!("calcita-rust: {error}");
            ExitCode::FAILURE
        }
    }
}
