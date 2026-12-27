//! "Traer de Bottles": the dialog that picks the Bottles bottle an environment
//! came from and copies its newer saves, and the workers behind it.

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button, check_capsule_mark, tall_row, ButtonKind, RowState},
    scroll_area, AppCx, ScrollState, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::Role;
use celestina_ui::{view, Key, View};
use pirita_core::{import::shared, ProgramId};
use pirita_io::bottles_sync::{self, Source, SyncReport};
use pirita_io::runners::utc_stamp;

use super::{first_start::find_bottles, ui, Message, Pirita};
use crate::copy;

const PREFIX: &str = "pirita-bring";
const PROC: &str = "/proc";
/// Bottles the list shows without scrolling.
const VISIBLE_ROWS: usize = 5;

/// A Bottles bottle that can be picked, and the programs it shares.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub source: Source,
    pub shared: usize,
}

#[derive(Clone, Debug)]
pub enum Step {
    Looking,
    Choose {
        candidates: Vec<Candidate>,
        /// `None` until the person picks, when no bottle shares a program.
        selected: Option<usize>,
        /// Why the last try did not start.
        warning: Option<String>,
    },
    Working,
    Done {
        from: String,
        report: SyncReport,
        backup: PathBuf,
    },
    /// The folder with what there was, when anything may have been written.
    Failed(Option<PathBuf>),
}

#[derive(Clone, Debug)]
pub struct State {
    pub dir: PathBuf,
    pub name: String,
    pub step: Step,
    pub scroll: ScrollState,
}

#[derive(Debug)]
pub enum Msg {
    Found(PathBuf, Vec<Candidate>),
    Running(PathBuf, Vec<Candidate>, usize, String),
    Done(
        PathBuf,
        String,
        Result<(SyncReport, PathBuf), Option<PathBuf>>,
    ),
}

pub fn pick_key(index: usize) -> Key {
    Key::indexed("pirita-bring-pick", index as u64)
}
pub fn cancel_key() -> Key {
    Key::named("pirita-bring-cancel")
}
pub fn confirm_key() -> Key {
    Key::named("pirita-bring-confirm")
}
pub fn list_key() -> Key {
    Key::named("pirita-bring-list")
}

/// The bottles to offer: those that share a program; all of them when none does.
pub fn candidates(ids: &[ProgramId], sources: Vec<Source>) -> Vec<Candidate> {
    let all: Vec<Candidate> = sources
        .into_iter()
        .map(|source| Candidate {
            shared: shared(ids, &source.programs),
            source,
        })
        .collect();
    if all.iter().any(|c| c.shared > 0) {
        all.into_iter().filter(|c| c.shared > 0).collect()
    } else {
        all
    }
}

pub fn modal(cx: &ViewCx<'_>, state: &State) -> View {
    let title = copy::bring_title(&state.name);
    let close = |words| button(cancel_key(), words, ButtonKind::Cancel, true, cx);
    let line = |index, words: &str, role| ui::line(PREFIX, index, words, role, cx);
    let (title, body, actions) = match &state.step {
        Step::Looking => (
            title,
            vec![line(0, copy::LOOKING_FOR_BOTTLES, Role::TextLo)],
            vec![close(copy::CANCEL)],
        ),
        Step::Working => (title, vec![line(0, copy::BRINGING, Role::TextLo)], vec![]),
        Step::Failed(backup) => {
            let words = backup.as_ref().map_or_else(
                || copy::BRING_FAILED.to_owned(),
                |path| copy::bring_stopped(&path.display().to_string()),
            );
            (
                title,
                vec![line(0, &words, Role::Warning)],
                vec![close(copy::CLOSE)],
            )
        }
        Step::Done {
            from,
            report,
            backup,
        } => (
            copy::brought_from(from),
            vec![
                line(
                    0,
                    &copy::brought(report.copied, report.kept_newer),
                    Role::TextHi,
                ),
                line(
                    1,
                    &copy::backup_at(&backup.display().to_string()),
                    Role::TextLo,
                ),
            ],
            vec![close(copy::CLOSE)],
        ),
        Step::Choose {
            candidates,
            selected,
            warning,
        } => {
            let mut body = Vec::new();
            match candidates.as_slice() {
                [] => body.push(line(0, copy::NO_BOTTLES_FOUND, Role::TextHi)),
                [only] if only.shared > 0 => {
                    body.push(line(0, copy::BRING_WHAT, Role::TextHi));
                    let words = copy::bring_from(&only.source.name, only.shared);
                    body.push(line(1, &words, Role::TextLo));
                }
                _ => {
                    body.push(line(0, copy::BRING_WHAT, Role::TextHi));
                    body.push(choices(cx, state, candidates, *selected));
                }
            }
            if let Some(words) = warning {
                body.push(line(2, words, Role::Warning));
            }
            let ready = selected.is_some();
            let actions = vec![
                close(copy::CANCEL),
                button(confirm_key(), copy::BRING, ButtonKind::Main, ready, cx),
            ];
            (title, body, actions)
        }
    };
    ui::dialog(PREFIX, &title, body, actions, cx)
}

fn choices(
    cx: &ViewCx<'_>,
    state: &State,
    candidates: &[Candidate],
    selected: Option<usize>,
) -> View {
    let rows: Vec<View> = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            let detail = copy::in_common(candidate.shared);
            let mark = check_capsule_mark(
                pick_key(index),
                Key::indexed("pirita-bring-mark", index as u64),
                Some(index) == selected,
                true,
                cx,
            );
            tall_row(
                pick_key(index),
                vec![
                    ui::title_over_detail(
                        "pirita-bring-item",
                        index as u64,
                        &candidate.source.name,
                        &detail,
                        cx,
                    ),
                    mark,
                ],
                RowState::Control,
                cx,
            )
        })
        .collect();
    let row = ui::tall_row_height(cx);
    scroll_area(
        list_key(),
        &state.scroll,
        ui::list_height(rows.len(), VISIBLE_ROWS, row, 5, cx),
        view::col(Key::named("pirita-bring-rows")).children(rows),
    )
}

impl Pirita {
    /// Opens the dialog and looks for Bottles' bottles on a worker.
    pub(super) fn open_bring(&mut self, dir: &Path, cx: &mut AppCx<'_>) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        if self.running_in(entry).is_some() || self.busy_in(dir) {
            Self::notice(cx, copy::NOTICE_CLOSE_FIRST, true);
            return;
        }
        let ids: Vec<ProgramId> = entry.file.programs.iter().map(|p| p.id.clone()).collect();
        self.bring = Some(State {
            dir: dir.to_owned(),
            name: entry.name().to_owned(),
            step: Step::Looking,
            scroll: ScrollState::new(),
        });
        let (home, dir) = (self.home.clone(), dir.to_owned());
        self.spawn("pirita-bring-look", move |post| {
            let root = home.as_deref().and_then(find_bottles);
            let sources = root.map_or_else(Vec::new, |root| bottles_sync::list(&root));
            post(Message::Bring(Msg::Found(dir, candidates(&ids, sources))));
        });
    }

    pub(super) fn bring_pressed(&mut self, key: Key) {
        if key == cancel_key() {
            self.bring = None;
            return;
        }
        let Some(state) = self.bring.as_mut() else {
            return;
        };
        let Step::Choose {
            candidates,
            selected,
            warning,
        } = &mut state.step
        else {
            return;
        };
        if let Some(index) = (0..candidates.len()).find(|i| pick_key(*i) == key) {
            *selected = Some(index);
            *warning = None;
        } else if key == confirm_key() {
            if let Some(selected) = *selected {
                let (dir, candidates) = (state.dir.clone(), candidates.clone());
                self.bring_apply(dir, candidates, selected);
            }
        }
    }

    fn bring_apply(&mut self, dir: PathBuf, candidates: Vec<Candidate>, selected: usize) {
        let (Some(dirs), Some(picked), Some(entry)) = (
            self.dirs.clone(),
            candidates.get(selected).map(|c| c.source.clone()),
            self.library.entries.iter().find(|e| e.dir == dir),
        ) else {
            return;
        };
        let prefix = entry.prefix();
        let folder = dir.file_name().unwrap_or_default().to_string_lossy();
        let stamp = utc_stamp(pirita_io::watch::session::unix_now());
        let backup = dirs.copies.join(format!("{folder}-bottles-{stamp}"));
        // Held while the saves are written: no game starts, from any screen.
        let Some(claim) = self.claim(std::slice::from_ref(&dir)) else {
            return;
        };
        let started = self.spawn_job("pirita-bring", claim, move || {
            let proc = Path::new(PROC);
            // Checked here, right before writing: either side may have started.
            let why = if bottles_sync::wine_running(proc, &picked.dir) {
                Some(copy::bottles_running(&picked.name))
            } else if bottles_sync::wine_running(proc, &prefix) {
                Some(copy::NOTICE_CLOSE_FIRST.to_owned())
            } else {
                None
            };
            if let Some(why) = why {
                return Message::Bring(Msg::Running(dir, candidates, selected, why));
            }
            let result = bottles_sync::apply(
                &picked.dir.join("drive_c/users"),
                &prefix.join("drive_c/users"),
                &backup,
                &CancellationToken::new(),
            )
            .map_or_else(
                |_| Err(backup.exists().then(|| backup.clone())),
                |report| Ok((report, backup.clone())),
            );
            Message::Bring(Msg::Done(dir, picked.name, result))
        });
        if let Some(state) = self.bring.as_mut() {
            state.step = if started {
                Step::Working
            } else {
                Step::Failed(None)
            };
        }
    }

    pub(super) fn bring_message(&mut self, msg: Msg) {
        let (of, step) = match msg {
            Msg::Found(dir, candidates) => {
                let selected = candidates.iter().position(|c| c.shared > 0);
                (
                    dir,
                    Step::Choose {
                        candidates,
                        selected,
                        warning: None,
                    },
                )
            }
            Msg::Running(dir, candidates, selected, why) => (
                dir,
                Step::Choose {
                    candidates,
                    selected: Some(selected),
                    warning: Some(why),
                },
            ),
            Msg::Done(dir, from, result) => (
                dir,
                match result {
                    Ok((report, backup)) => Step::Done {
                        from,
                        report,
                        backup,
                    },
                    Err(backup) => Step::Failed(backup),
                },
            ),
        };
        if let Some(state) = self.bring.as_mut() {
            if state.dir == of {
                state.step = step;
            }
        }
    }
}
