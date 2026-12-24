//! Running a binding's action: keys and buttons on the virtual device, niri
//! actions, commands and apps. The two driver-side actions go back to the
//! device thread that asked.

pub(crate) mod app;
pub(crate) mod command;
pub(crate) mod input;
pub(crate) mod niri;

#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;

use turmalina_core::Action;

use crate::log::log;
use command::Runner;
use input::Keys;
use niri::Niri;

/// Actions only the device's own driver can carry out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Local {
    PointerSpeedCycle,
    WheelModeToggle,
}

pub(crate) struct Actor {
    pub(crate) keys: Box<dyn Keys>,
    pub(crate) niri: Box<dyn Niri>,
    pub(crate) runner: Runner,
    /// Where `OpenApp` looks for desktop files.
    pub(crate) app_dirs: Vec<PathBuf>,
}

impl Actor {
    /// Runs `action`; a failure is logged, never sent back to the device.
    pub(crate) fn run(&self, action: &Action) -> Option<Local> {
        let result = match action {
            Action::Default | Action::Nothing | Action::Gestures(_) => Ok(()),
            Action::MouseButton(b) => {
                self.click(&[b.code()]);
                Ok(())
            }
            Action::Media(m) => {
                self.click(&[m.code()]);
                Ok(())
            }
            Action::Keys(chord) => {
                let codes: Vec<u16> = chord.keys().iter().map(|k| k.code()).collect();
                self.click(&codes);
                Ok(())
            }
            Action::Niri(a) => self.niri.run(*a),
            Action::OpenApp(id) => app::open(&self.runner, &self.app_dirs, id),
            Action::Command(argv) => self.runner.command(argv.args()),
            Action::PointerSpeedCycle => return Some(Local::PointerSpeedCycle),
            Action::WheelModeToggle => return Some(Local::WheelModeToggle),
            Action::DoublePress(_) => return self.run(&action.single()),
        };
        if let Err(e) = result {
            log("action", &e);
        }
        None
    }

    pub(crate) fn hscroll(&self, hi_res: i32) {
        self.keys.hscroll(hi_res);
    }

    /// The keys or button a binding holds down while its control is held,
    /// as input-remapper does: a chord with Super lets Super+drag work.
    pub(crate) fn held_codes(action: &Action) -> Option<Vec<u16>> {
        match action {
            Action::Keys(chord) => Some(chord.keys().iter().map(|k| k.code()).collect()),
            Action::MouseButton(b) => Some(vec![b.code()]),
            _ => None,
        }
    }

    pub(crate) fn press(&self, codes: &[u16]) {
        for code in codes {
            self.keys.key(*code, true);
        }
    }

    pub(crate) fn release(&self, codes: &[u16]) {
        for code in codes.iter().rev() {
            self.keys.key(*code, false);
        }
    }

    /// Presses in order, releases in reverse.
    fn click(&self, codes: &[u16]) {
        for code in codes {
            self.keys.key(*code, true);
        }
        for code in codes.iter().rev() {
            self.keys.key(*code, false);
        }
    }
}
