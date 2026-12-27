//! The real runs of a step: pkexec and the helper, paru under an AUR session, Flatpak, and the
//! user's own deletions. Everything here blocks, so it only runs on a worker.

use std::path::{Path, PathBuf};

use malaquita_core::{
    cleanup::{remove_user_rows, RealFs},
    flatpak::{parse_progress, remove_refs_argv, FlatpakEvent, Installation, Op},
    run::{
        flatpak as flatpak_run,
        helper::{run_helper, HelperPaths},
        paru::{AurConfig, AurSession, ParuEnd, PendingReviews},
        RunEvent,
    },
};
use malaquita_proto::{Event, Outcome, Stage};

use super::run::{Control, Decision};
use crate::jobs::Step;

const FLATPAK: &str = "/usr/bin/flatpak";

/// Where the AUR reviews Calisto has pending are written, as the user's own state.
const PENDING_DIR: [&str; 3] = ["calisto", "aur", "pending"];

/// Calisto's pending reviews, read from the files it writes: `(pkgbase, written at)`.
/// Empty when Calisto never wrote any. The review itself and the approval are Calisto's.
#[derive(Clone, Debug, Default)]
pub struct CalistoPending {
    dir: Option<PathBuf>,
}

impl CalistoPending {
    /// Reads `$XDG_STATE_HOME/calisto/aur/pending`.
    pub fn system() -> CalistoPending {
        CalistoPending {
            dir: celestina_core::xdg::state_home()
                .map(|state| PENDING_DIR.iter().fold(state, |p, d| p.join(d))),
        }
    }

    /// Reads `dir`; for tests.
    pub fn at(dir: PathBuf) -> CalistoPending {
        CalistoPending { dir: Some(dir) }
    }
}

impl PendingReviews for CalistoPending {
    fn pending(&self) -> Vec<(String, String)> {
        let Some(dir) = &self.dir else {
            return Vec::new();
        };
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut found: Vec<(String, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    return None;
                }
                let base = path.file_stem()?.to_str()?.to_owned();
                let at = entry
                    .metadata()
                    .ok()?
                    .modified()
                    .ok()?
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_nanos();
                Some((base, at.to_string()))
            })
            .collect();
        found.sort();
        found
    }
}

/// The programs and directories the real runs use.
pub struct Runner {
    pub helper: HelperPaths,
    pub paru: Option<PathBuf>,
    pub paru_sudo: PathBuf,
    pub runtime_dir: Option<PathBuf>,
    pub flatpak: PathBuf,
    pub reviews: Box<dyn PendingReviews + Send + Sync>,
}

impl Runner {
    pub fn system() -> Runner {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        Runner {
            helper: HelperPaths::default(),
            paru: crate::exec::which("paru"),
            paru_sudo: home.join(".local/libexec/malaquita/paru-sudo"),
            runtime_dir: celestina_core::xdg::runtime_dir().ok(),
            flatpak: PathBuf::from(FLATPAK),
            reviews: Box::new(CalistoPending::system()),
        }
    }

    /// Runs one step to its end and says how it went; events go to `sink`, never a `Result`.
    pub fn run(&self, step: &Step, control: &Control, sink: &mut dyn FnMut(RunEvent)) -> Outcome {
        match step {
            // The window runs these against Calisto itself (`panel::run::run_job`).
            Step::Appimage(_) | Step::Withdraw(_) | Step::Rewithdraw(_) | Step::Trash { .. } => {
                Outcome::Refused
            }
            Step::Helper(request) => self.helper(request, control, sink),
            Step::Aur { mode, shown } => self.aur(mode, shown, control, sink),
            Step::Flatpak { args } => self.flatpak(args, control, sink),
            Step::FlatpakRemove(refs) => {
                let mut installations: Vec<&Installation> = Vec::new();
                for (installation, _) in refs {
                    if !installations.contains(&installation) {
                        installations.push(installation);
                    }
                }
                for installation in installations {
                    let wanted: Vec<_> = refs
                        .iter()
                        .filter(|(i, _)| i == installation)
                        .map(|(_, r)| r.clone())
                        .collect();
                    let argv = remove_refs_argv(installation, &wanted);
                    let outcome = self.flatpak(&argv[1..], control, sink);
                    if outcome != Outcome::Done {
                        return outcome;
                    }
                }
                Outcome::Done
            }
            Step::CleanUser(rows) => {
                let report = remove_user_rows(&RealFs, rows);
                sink(RunEvent::Event(Event::Log {
                    line: format!("freed {} bytes", report.freed),
                }));
                for (path, why) in &report.failed {
                    sink(RunEvent::Event(Event::Log {
                        line: format!("{}: {why}", path.display()),
                    }));
                }
                match report.failed.first() {
                    None => Outcome::Done,
                    Some((path, why)) => Outcome::Failed {
                        message: format!("could not remove {}: {why}", path.display()),
                    },
                }
            }
        }
    }

    fn helper(
        &self,
        request: &malaquita_proto::Request,
        control: &Control,
        sink: &mut dyn FnMut(RunEvent),
    ) -> Outcome {
        let Some(answers) = control.open_answers() else {
            return Outcome::Cancelled;
        };
        let events = match run_helper(&self.helper, request, answers) {
            Ok(events) => events,
            Err(error) => {
                control.close_answers();
                return Outcome::Failed {
                    message: error.to_string(),
                };
            }
        };
        let mut outcome = Outcome::Failed {
            message: "the helper gave no result".to_owned(),
        };
        for event in events {
            match event {
                Event::Result { outcome: result } => outcome = result,
                other => sink(RunEvent::Event(other)),
            }
        }
        control.close_answers();
        outcome
    }

    fn aur(
        &self,
        mode: &malaquita_core::run::paru::ParuMode,
        shown: &[malaquita_proto::Name],
        control: &Control,
        sink: &mut dyn FnMut(RunEvent),
    ) -> Outcome {
        let (Some(paru), Some(runtime_dir)) = (self.paru.clone(), self.runtime_dir.clone()) else {
            return Outcome::Failed {
                message: "paru or the runtime directory is missing".to_owned(),
            };
        };
        let Some(answers) = control.open_answers() else {
            return Outcome::Cancelled;
        };
        let config = AurConfig {
            helper: self.helper.clone(),
            paru,
            paru_sudo: self.paru_sudo.clone(),
            runtime_dir,
            proc_root: PathBuf::from("/proc"),
        };
        let mut session = match AurSession::start(config, shown, answers) {
            Ok(session) => session,
            Err(outcome) => {
                control.close_answers();
                return outcome;
            }
        };
        // The window's cancel kills paru through the session's own flag.
        let session_flag = session.cancel_flag();
        let mirror = control.flag();
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let watcher = {
            let finished = std::sync::Arc::clone(&finished);
            std::thread::Builder::new()
                .name("malaquita-cancel".to_owned())
                .spawn(move || {
                    use std::sync::atomic::Ordering::Relaxed;
                    while !finished.load(Relaxed) {
                        if mirror.load(Relaxed) {
                            session_flag.store(true, Relaxed);
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                })
        };
        let outcome = loop {
            match session.run_paru(mode, &*self.reviews, sink) {
                ParuEnd::Done => break Outcome::Done,
                ParuEnd::Cancelled => break Outcome::Cancelled,
                ParuEnd::Failed { status } => {
                    break Outcome::Failed {
                        message: format!("paru ended with status {status:?}"),
                    };
                }
                ParuEnd::ReviewStop { pkgbase } => {
                    sink(RunEvent::ReviewStop { pkgbase });
                    match control.wait_decision_ticking(|| session.keep_alive()) {
                        Decision::Resume => {}
                        Decision::Cancel => break Outcome::Cancelled,
                    }
                }
            }
        };
        finished.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Ok(watcher) = watcher {
            let _ = watcher.join();
        }
        session.close();
        control.close_answers();
        outcome
    }

    fn flatpak(
        &self,
        args: &[String],
        control: &Control,
        sink: &mut dyn FnMut(RunEvent),
    ) -> Outcome {
        let cancel = control.flag();
        let mut last_error: Option<String> = None;
        let mut emit = |line: String| {
            let event = match parse_progress(&line) {
                Some(FlatpakEvent::Progress {
                    op, done, total, ..
                }) => Event::Progress {
                    stage: if op == Op::Uninstall {
                        Stage::Remove
                    } else {
                        Stage::Install
                    },
                    package: String::new(),
                    done,
                    total,
                    bytes: 0,
                },
                Some(FlatpakEvent::Error(message)) => {
                    last_error = Some(message.clone());
                    Event::Log { line: message }
                }
                Some(FlatpakEvent::Complete) | None => Event::Log { line },
                Some(FlatpakEvent::Log(text)) => Event::Log { line: text },
            };
            sink(RunEvent::Event(event));
        };
        let status = flatpak_run::run(Path::new(&self.flatpak), args, &cancel, &mut emit);
        match status {
            Ok(Some(0)) => Outcome::Done,
            _ if control.is_cancelled() => Outcome::Cancelled,
            Ok(code) => Outcome::Failed {
                message: last_error
                    .unwrap_or_else(|| format!("flatpak ended with status {code:?}")),
            },
            Err(error) => Outcome::Failed {
                message: error.to_string(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calisto_pending_lists_its_json_files_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("mal-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("xdg-ninja.json"), "{}").expect("write");
        std::fs::write(dir.join("notes.txt"), "x").expect("write");
        let pending = CalistoPending::at(dir.clone()).pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, "xdg-ninja");
        assert!(CalistoPending::at(dir.join("absent")).pending().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
