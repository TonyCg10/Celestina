//! `siderita`: the suite's file manager, its portal file chooser and its
//! `FileManager1` service.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, run};
use siderita::{
    activation,
    app::{window_options, Message, Siderita},
    args::{Args, Mode},
    services,
};

fn main() -> ExitCode {
    // A child asked to draw a PDF or SVG does that and exits, before anything
    // else exists.
    celestina_fileart::worker::run_if_asked();
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "siderita: {problem}\nusage: siderita [--exit-after SECONDS] [--metrics] [--portal | --file-manager] [PATH|URI]..."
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
    // paths over to the first and exits 0 here. A process the bus started
    // for a service never claims it, or a launch would hand its folders to a
    // window nobody sees.
    let raise: Handoff<Message> = Handoff::new();
    let owner = (args.mode == Mode::Window)
        .then(|| activation::claim(&raise, &paths))
        .flatten();
    // The services start once the loop can hear them, and live as long as it
    // does.
    let mut services = None;
    let mut app = Siderita::new(paths);
    let hidden = args.mode != Mode::Window;
    if hidden {
        app = app.hidden_until_shown();
    }
    let posts = app.posts();
    let writes = app.write_shutdown();
    let options = window_options(args.common.exit_after, args.common.metrics, hidden);
    let outcome = run(app, options, |sender| {
        posts.connect(sender.clone());
        // The first folders are read once the loop can hear their scans, and
        // before a service can post a request that depends on them.
        let _ = sender.send(Message::Start);
        if let Some(post) = posts.delivery() {
            services = services::start(args.mode, post);
        }
        // Started for a name another process holds: nothing to serve and no
        // window to show, so leave instead of parking until logout.
        if hidden && services.is_none() {
            let _ = sender.send(Message::Quit);
        }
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
            eprintln!("siderita: {error}");
            ExitCode::FAILURE
        }
    }
}
