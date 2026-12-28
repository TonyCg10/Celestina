//! `malaquita`: the suite's software store and update centre. Never run it against the real
//! session from a development session: use `MALAQUITA_FAKE=1` in a nested niri.

use std::process::ExitCode;

use celestina_app::{activation::Handoff, mode::Mode, run};
use malaquita::{
    activation,
    app::{window_options, Malaquita, Message},
    appimage::{calisto_of, Wake},
    args::Args,
    source::{source_of, Env, VARIABLE},
    worker::Workers,
};

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args_os().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!(
                "malaquita: {problem}\nusage: malaquita [--page explorar|instalados|actualizaciones|mantenimiento|historial] [--search TEXT] [--install PATH] [--exit-after SECONDS] [--metrics] [--log-sections]"
            );
            return ExitCode::from(2);
        }
    };
    let open = args.open();
    // Claim the name before any window exists: a second launch hands over to the first (with
    // its page and search) and exits 0 here.
    let raise: Handoff<Message> = Handoff::new();
    let owner = activation::claim(&raise, &open);

    let mode = Mode::from_env(VARIABLE);
    if mode == Mode::Fake {
        eprintln!("malaquita: {VARIABLE}=1, scripted machine");
    }
    let workers = Workers::new();
    let wake = Wake::default();
    let env = Env {
        source: source_of(mode),
        workers: workers.clone(),
        calisto: calisto_of(mode, &wake),
    };
    let app = Malaquita::new(env)
        .logging_sections(args.common.log_sections)
        .publishing_live();
    let options = window_options(args.common.exit_after, args.common.metrics);
    let outcome = run(app, options, |sender| {
        raise.connect_sender(sender.clone());
        workers.connect(sender.clone());
        wake.connect(sender.clone());
        // The catalog is read once the loop runs, so its answer has somewhere to go.
        let _ = sender.send(Message::Start);
        if open != malaquita::args::Open::default() {
            let _ = sender.send(Message::Open(open));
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
            eprintln!("malaquita: {error}");
            ExitCode::FAILURE
        }
    }
}
