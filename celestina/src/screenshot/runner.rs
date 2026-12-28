//! Running a capture action: the command line of each one behind [`Runner`],
//! which the tests replace, and [`Detached`], the runner the shell uses.

use std::io;

use super::CaptureAction;
use crate::launcher;

/// Starts a command line; `argv[0]` is the program.
pub trait Runner {
    /// # Errors
    ///
    /// The command could not be started.
    fn run(&mut self, argv: &[&str]) -> io::Result<()>;
}

/// Starts the command in a session of its own, its streams on `/dev/null`,
/// the way the launcher starts an application: the shell never waits for it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Detached;

impl Runner for Detached {
    fn run(&mut self, argv: &[&str]) -> io::Result<()> {
        launcher::spawn::spawn_command(argv).map_err(io::Error::other)
    }
}

/// Runs `action` with `runner`. A runner that fails is logged and nothing
/// else happens. [`Detached`] fails only when it cannot detach: a missing
/// tool is not seen here, its command ends on its own and the shell goes on.
pub fn run(action: CaptureAction, runner: &mut impl Runner) {
    let argv = action.argv();
    match runner.run(argv) {
        Ok(()) => tracing::info!(?action, "capture: asked"),
        Err(err) => tracing::warn!(?action, %err, "capture: the command did not start"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records what it was asked to run, and fails when told to.
    #[derive(Default)]
    struct Tally {
        ran: Vec<Vec<String>>,
        fail: bool,
    }

    impl Runner for Tally {
        fn run(&mut self, argv: &[&str]) -> io::Result<()> {
            self.ran
                .push(argv.iter().map(|s| (*s).to_owned()).collect());
            if self.fail {
                return Err(io::Error::new(io::ErrorKind::NotFound, "no such program"));
            }
            Ok(())
        }
    }

    #[test]
    fn every_action_runs_the_command_of_its_key_binding() {
        let expected: [(CaptureAction, &[&str]); 10] = [
            (
                CaptureAction::Region,
                &["selenita", "--screenshot", "region"],
            ),
            (
                CaptureAction::Window,
                &["selenita", "--screenshot", "window"],
            ),
            (
                CaptureAction::Screen,
                &["selenita", "--screenshot", "screen"],
            ),
            (
                CaptureAction::RecordRegion,
                &["selenita", "--record-region"],
            ),
            (
                CaptureAction::RecordWindow,
                &["selenita", "--record-window"],
            ),
            (
                CaptureAction::RecordFocused,
                &["selenita", "--record-focused"],
            ),
            (CaptureAction::Record, &["selenita", "--record"]),
            (
                CaptureAction::PickColor,
                &[
                    "sh",
                    "-c",
                    "niri msg pick-color | grep -o '#[0-9a-fA-F]\\{6\\}' | wl-copy",
                ],
            ),
            (
                CaptureAction::Ocr,
                &[
                    "sh",
                    "-c",
                    "grim -g \"$(slurp)\" - | tesseract - - -l spa | wl-copy",
                ],
            ),
            (CaptureAction::Ruler, &["melibea-ruler"]),
        ];
        assert_eq!(
            expected.map(|(action, _)| action),
            CaptureAction::ALL,
            "every action is checked"
        );
        for (action, argv) in expected {
            let mut tally = Tally::default();
            run(action, &mut tally);
            assert_eq!(tally.ran, [argv.to_vec()], "{action:?}");
        }
    }

    #[test]
    fn a_command_that_does_not_start_is_not_fatal() {
        let mut tally = Tally {
            fail: true,
            ..Tally::default()
        };
        run(CaptureAction::Ocr, &mut tally);
        run(CaptureAction::Ruler, &mut tally);
        assert_eq!(tally.ran.len(), 2, "the next action still runs");
    }
}
