//! The half of `selenita --pick-output`, the ScreenCast portal's output
//! chooser, that needs no window: the one-shot request of a focused
//! recording (SEL-4-A).
//!
//! xdg-desktop-portal-wlr runs its `chooser_cmd` through `/bin/sh -c` and
//! reads one line from its standard output, `Monitor: <name>`; with no line it
//! takes the share as declined. A recording started with `--record-focused`
//! leaves a request (`selenita_core::pick`) in
//! `$XDG_RUNTIME_DIR/selenita/pick-output`, and a fresh one is consumed here
//! and answers with no window. Without one (a plain recording, another
//! program, a stale or broken request, no runtime folder) the binary opens
//! its chooser window and the person picks.
//!
//! Diagnostics go to standard error (the portal's journal): standard output
//! carries only the answer. [`answer_request`] blocks.

use std::time::SystemTime;

use selenita_core::pick::{self, PickRequest, Taken};

/// The fresh request in the runtime folder, consumed; `None` (and anything
/// stale or broken removed) otherwise.
pub fn answer_request() -> Option<PickRequest> {
    let runtime = match celestina_core::xdg::runtime_dir() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("selenita: no runtime folder for a pick request: {error}");
            return None;
        }
    };
    match pick::take_request(&pick::request_file(&runtime), SystemTime::now()) {
        Ok(Taken::Fresh(request)) => Some(request),
        Ok(Taken::Absent) => None,
        Ok(Taken::Stale(request)) => {
            eprintln!(
                "selenita: a stale pick request for {} was dropped",
                request.output()
            );
            None
        }
        Ok(Taken::Invalid(error)) => {
            eprintln!("selenita: a broken pick request was dropped: {error}");
            None
        }
        Err(error) => {
            eprintln!("selenita: {error}");
            None
        }
    }
}
