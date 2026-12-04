//! `celestina-greeter`: the login screen greetd starts (CEL-I-020). See the
//! library for the design; this file hardens the process, reads what the
//! start needs, starts the workers and runs the Wayland app.
//!
//! It takes no argument. It reads two environment variables of its own:
//! `GREETD_SOCK`, which greetd sets, and `CELESTINA_REDUCED_MOTION`. There is
//! no option to name a socket, a user, a session, a file or a log level.
//!
//! Exit status: 0 once greetd has started the session, and when a signal or
//! the compositor stops the loop; 1 when the process cannot be hardened, the
//! fonts are missing, a worker or the Wayland runtime cannot start, or the
//! screen cannot be drawn. greetd starts the greeter again either way.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Instant;

use celestina_greetd::machine::Config;
use celestina_greeter::app::login::Login;
use celestina_greeter::app::wake::Outbox;
use celestina_greeter::app::{self, App, Ending, Start};
use celestina_greeter::system::Paths;
use celestina_greeter::{backdrop, greetd, harden, system};
use celestina_paint::{default_font_dirs, TextSystem};

fn main() -> ExitCode {
    // First, before anything is read; the subscriber does not exist yet.
    if let Err(error) = harden::apply() {
        eprintln!("celestina-greeter: {error}");
        return ExitCode::FAILURE;
    }
    // A fixed `info` filter to stderr, which greetd sends to the journal: no
    // environment filter, so `RUST_LOG` changes nothing.
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    let paths = Paths::default();
    let loaded = system::load(&paths);
    let socket = greetd::socket_from_environment();
    let reduced_motion = app::reduced_motion_from_environment();
    tracing::info!(
        accounts = loaded.accounts.len(),
        sessions = loaded.sessions.len(),
        remembered = loaded.remembered.is_some(),
        backdrop = loaded.backdrop.is_some(),
        socket = socket.is_some(),
        reduced_motion,
        "the start was read"
    );
    // The fonts before any worker: without them nothing can be drawn.
    let fonts = match TextSystem::new(&default_font_dirs()) {
        Ok(fonts) => fonts,
        Err(error) => {
            tracing::error!(
                error = %app::chain(&error),
                "the fonts are missing; the screen cannot be drawn"
            );
            return ExitCode::FAILURE;
        }
    };
    let blocks = loaded
        .backdrop
        .as_deref()
        .map(backdrop::decode_backdrop)
        .unwrap_or_default();

    let outbox = Outbox::new();
    let socket_available = socket.is_some();
    let workers = match app::start_workers(socket, &outbox) {
        Ok(workers) => workers,
        Err(error) => {
            tracing::error!(%error, "the timer cannot start");
            return ExitCode::FAILURE;
        }
    };
    let config = Config {
        accounts: loaded.accounts,
        sessions: loaded.sessions,
        remembered: loaded.remembered,
        socket_available,
        can: workers.can,
    };
    let ending = Rc::new(Cell::new(Ending::default()));
    // Held until the loop has ended: dropping it stops the clock's worker.
    let _clock = workers.clock;
    let app = App::new(Start {
        login: Login::new(
            config,
            Instant::now(),
            app::reveal::handover(reduced_motion),
        ),
        paths,
        blocks,
        fonts,
        reduced_motion,
        greetd: workers.greetd,
        power: workers.power,
        timer: workers.timer,
        outbox: outbox.clone(),
        ending: Rc::clone(&ending),
    });

    let ran = celestina_wayland::run(celestina_wayland::Config::default(), app, |sender, _| {
        // From here on the workers' messages reach the loop; what they
        // posted before it existed goes first.
        outbox.open(move |message| {
            // A loop that is gone has nobody to tell.
            let _ = sender.send(message);
        });
    });
    match (ran, ending.get()) {
        (Err(error), _) => {
            tracing::error!(error = %app::chain(&error), "the Wayland runtime failed");
            ExitCode::FAILURE
        }
        (Ok(_), Ending::CannotDraw) => ExitCode::FAILURE,
        (Ok(_), Ending::LoggedIn) => {
            tracing::info!("greetd started the session");
            ExitCode::SUCCESS
        }
        (Ok(_), Ending::Stopped) => ExitCode::SUCCESS,
    }
}
