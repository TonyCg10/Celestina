//! `siderita-rust`: the file manager written in Rust (plan
//! `2026-12-18-siderita-rust-plan.md`). Never run it against the real session
//! from a development session: use a nested niri.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, run};
use siderita_rust::{
    activation,
    app::{window_options, Message, Siderita},
    args::Args,
    services,
};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "siderita-rust: {problem}\nusage: siderita-rust [--exit-after SECONDS] [--metrics] [--portal-bus ADDRESS] [PATH|URI]..."
            );
            return ExitCode::from(2);
        }
    };
    // Absolute paths, so a running window they are handed to reads the same
    // folders whatever its own working directory.
    let paths: Vec<_> = args
        .paths
        .iter()
        .map(|path| std::path::absolute(path).unwrap_or_else(|_| path.clone()))
        .collect();
    // Claim the name before any window exists: a second launch hands its
    // paths over to the first and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let owner = activation::claim(&raise, &paths);
    // Nothing is served unless `--portal-bus` names a bus; the services start
    // once the loop can hear them, and live as long as it does.
    let mut services = None;
    let app = Siderita::new(paths);
    let posts = app.posts();
    let writes = app.write_shutdown();
    let options = window_options(args.common.exit_after, args.common.metrics);
    let outcome = run(app, options, |sender| {
        posts.connect(sender.clone());
        if let Some(post) = posts.delivery() {
            services = services::start(args.portal_bus.as_deref(), post);
        }
        // The first folders are read once the loop can hear their scans.
        let _ = sender.send(Message::Start);
        raise.connect_sender(sender);
        // Requests that arrived before the loop ran are delivered now.
        if let Some(owner) = &owner {
            owner.attach();
        }
    });
    drop(services);
    // The window is gone but a write may still run: each is cancelled and
    // given time to roll its partial destination back.
    writes.wait(std::time::Duration::from_secs(10));
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("siderita-rust: {error}");
            ExitCode::FAILURE
        }
    }
}
