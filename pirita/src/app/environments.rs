//! The dialogs that make, rename and delete an environment, and the workers
//! behind them.

use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button, row, select, text_field, ButtonKind, RowState},
    scroll_area, AppCx, ScrollState, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, FieldId, Key, View};
use pirita_core::BottleEdit;
use pirita_core::{BaseSettings, RunnerId};
use pirita_io::library::runner_layout;
use pirita_io::{copy::tree_size, manage, sandbox};

use super::{manage_words, nav::Page, ui, Message, Pirita};
use crate::copy;

/// The name's field, of both the new and the rename dialog.
pub const NAME_FIELD: FieldId = FieldId(0x5049_5205);
const PREFIX: &str = "pirita-env";
/// The most characters an environment's name keeps.
const MAX_NAME: usize = 64;
/// Programs the deletion question shows without scrolling.
const VISIBLE_PROGRAMS: usize = 6;

#[derive(Clone, Debug)]
pub enum Dialog {
    New {
        runner: Option<RunnerId>,
        creating: bool,
    },
    Rename {
        dir: PathBuf,
        name: String,
    },
    Delete {
        dir: PathBuf,
        name: String,
        programs: Vec<String>,
        /// The folder's bytes, once the worker has added them.
        size: Option<u64>,
        /// A program of it that is running or paused.
        running: Option<String>,
        scroll: ScrollState,
    },
}

/// What the environment's workers tell the loop.
#[derive(Debug)]
pub enum Msg {
    Created(Result<(), String>),
    Sized(PathBuf, u64),
    Deleted(Result<(), String>),
}

pub fn name_key() -> Key {
    Key::named("pirita-env-name")
}
pub fn runner_key() -> Key {
    Key::named("pirita-env-runner")
}
pub fn cancel_key() -> Key {
    Key::named("pirita-env-cancel")
}
pub fn confirm_key() -> Key {
    Key::named("pirita-env-confirm")
}
pub fn list_key() -> Key {
    Key::named("pirita-env-list")
}

/// The name as it is kept: trimmed and cut to [`MAX_NAME`] characters.
pub fn clean_name(text: &str) -> String {
    let cut: String = text.trim().chars().take(MAX_NAME).collect();
    cut.trim_end().to_owned()
}

fn name_field(cx: &ViewCx<'_>) -> View {
    text_field(name_key(), NAME_FIELD, copy::NAME, None, true, cx)
}

fn buttons(verb: &str, kind: ButtonKind, enabled: bool, cx: &ViewCx<'_>) -> Vec<View> {
    vec![
        button(cancel_key(), copy::CANCEL, ButtonKind::Cancel, true, cx),
        button(confirm_key(), verb, kind, enabled, cx),
    ]
}

/// The dialog; `typed` is the name field's text.
pub fn modal(cx: &ViewCx<'_>, dialog: &Dialog, typed: &str) -> View {
    let named = !clean_name(typed).is_empty();
    match dialog {
        Dialog::New { runner, creating } => {
            let mut body = vec![name_field(cx)];
            if let Some(runner) = runner {
                body.push(row(
                    Key::named("pirita-env-runner-row"),
                    vec![
                        ui::title_over_detail("pirita-env-runner", 0, copy::ROW_RUNNER, "", cx),
                        select(runner_key(), &runner.0, !creating, cx),
                    ],
                    RowState::Static,
                    cx,
                ));
            } else {
                body.push(ui::line(PREFIX, 0, copy::NO_RUNNER, Role::Warning, cx));
            }
            if *creating {
                body.push(ui::line(PREFIX, 1, copy::CREATING_PREFIX, Role::TextLo, cx));
            }
            let ready = named && runner.is_some() && !creating;
            let actions = buttons(copy::CREATE, ButtonKind::Main, ready, cx);
            ui::dialog(PREFIX, copy::NEW_BOTTLE, body, actions, cx)
        }
        Dialog::Rename { name, .. } => {
            let actions = buttons(copy::RENAME, ButtonKind::Main, named, cx);
            let title = copy::rename_title(name);
            ui::dialog(PREFIX, &title, vec![name_field(cx)], actions, cx)
        }
        Dialog::Delete {
            name,
            programs,
            size,
            running,
            scroll,
            ..
        } => {
            let mut body = Vec::new();
            if let Some(program) = running {
                let words = copy::close_before_delete(program);
                body.push(ui::line(PREFIX, 0, &words, Role::Warning, cx));
            } else {
                let words = copy::delete_bottle_body(*size, programs.len());
                body.push(ui::line(PREFIX, 0, &words, Role::TextHi, cx));
                if !programs.is_empty() {
                    let rows: Vec<View> = programs
                        .iter()
                        .enumerate()
                        .map(|(index, program)| {
                            ui::line(
                                "pirita-env-program",
                                index as u64,
                                program,
                                Role::TextHi,
                                cx,
                            )
                        })
                        .collect();
                    let row = cx.theme.type_scale.body + cx.theme.spacing.sm;
                    body.push(scroll_area(
                        list_key(),
                        scroll,
                        ui::list_height(rows.len(), VISIBLE_PROGRAMS, row, 5, cx),
                        view::col(Key::named("pirita-env-programs")).children(rows),
                    ));
                }
                body.push(ui::line(
                    PREFIX,
                    1,
                    copy::DELETE_BOTTLE_FOOTER,
                    Role::TextHi,
                    cx,
                ));
            }
            let actions = buttons(copy::DELETE, ButtonKind::Destructive, running.is_none(), cx);
            ui::dialog(
                PREFIX,
                &copy::delete_bottle_question(name),
                body,
                actions,
                cx,
            )
        }
    }
}

impl Pirita {
    pub(super) fn open_new_bottle(&mut self, cx: &mut AppCx<'_>) {
        cx.set_field_text(NAME_FIELD, "");
        self.typed_name.clear();
        cx.focus(name_key());
        self.environment = Some(Dialog::New {
            runner: self.runners.first().map(|r| r.id.clone()),
            creating: false,
        });
    }

    pub(super) fn open_rename(&mut self, dir: &Path, cx: &mut AppCx<'_>) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        let name = entry.name().to_owned();
        cx.set_field_text(NAME_FIELD, &name);
        self.typed_name.clone_from(&name);
        cx.focus(name_key());
        self.environment = Some(Dialog::Rename {
            dir: dir.to_owned(),
            name,
        });
    }

    /// The question before an environment goes, with its size read on a worker.
    pub(super) fn open_delete_bottle(&mut self, dir: &Path, cx: &mut AppCx<'_>) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        if self.busy_in(dir) {
            Self::notice(cx, copy::NOTICE_CLOSE_FIRST, true);
            return;
        }
        let programs = &entry.file.programs;
        let running = self.running_in(entry).map(str::to_owned);
        self.environment = Some(Dialog::Delete {
            dir: dir.to_owned(),
            name: entry.name().to_owned(),
            programs: programs.iter().map(|p| p.name.clone()).collect(),
            size: None,
            running,
            scroll: ScrollState::new(),
        });
        let dir = dir.to_owned();
        self.spawn("pirita-size", move |post| {
            if let Ok(size) = tree_size(&dir) {
                post(Message::Environment(Msg::Sized(dir, size)));
            }
        });
    }

    pub(super) fn environment_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        if key == cancel_key() {
            self.environment = None;
            return;
        }
        let typed = clean_name(cx.field_text(NAME_FIELD).unwrap_or_default());
        let submit = key == confirm_key() || key == name_key();
        match self.environment.clone() {
            Some(Dialog::New { runner, creating }) => {
                if key == runner_key() {
                    let entries = self
                        .runners
                        .iter()
                        .map(|r| (r.id.0.clone(), super::Pick::NewRunner(r.id.clone())))
                        .collect();
                    self.open_menu(key, None, None, entries, cx);
                } else if submit && !creating && !typed.is_empty() {
                    if let Some(runner) = runner {
                        self.create_bottle(typed, &runner, cx);
                    }
                }
            }
            Some(Dialog::Rename { dir, .. }) if submit && !typed.is_empty() => {
                if self.bottle_edit(&dir, BottleEdit::Rename(typed)) {
                    self.environment = None;
                }
            }
            Some(Dialog::Delete {
                dir, running: None, ..
            }) if key == confirm_key() => {
                self.delete_bottle(dir);
                self.environment = None;
            }
            _ => {}
        }
    }

    fn create_bottle(&mut self, name: String, runner: &RunnerId, cx: &mut AppCx<'_>) {
        let (Some(dirs), Some(info)) = (
            self.dirs.clone(),
            self.runners.iter().find(|r| &r.id == runner).cloned(),
        ) else {
            return;
        };
        let host: Vec<(String, String)> = pirita_io::host_env();
        let started = self.spawn("pirita-create", move |post| {
            let layout = runner_layout(&info);
            let settings = BaseSettings::default();
            let result = manage::create(&dirs, &name, &info.id, &layout, &host, |prefix| {
                let place = sandbox::Place {
                    runner: Some(&layout.dist),
                    prefix,
                    exe: None,
                    cwd: prefix,
                };
                sandbox::from_env(&dirs, host.clone(), &settings, place, sandbox::Run::Tool)
            })
            .map(|_| ())
            .map_err(|e| e.to_string());
            post(Message::Environment(Msg::Created(result)));
        });
        if !started {
            Self::notice(cx, copy::NOTICE_CREATE_FAILED, true);
        } else if let Some(Dialog::New { creating, .. }) = self.environment.as_mut() {
            *creating = true;
        }
    }

    fn delete_bottle(&mut self, dir: PathBuf) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        // Checked again: the question may have been open for a while.
        let live = self.live_in(&dir);
        let Some(claim) = self.claim(std::slice::from_ref(&dir)) else {
            return;
        };
        self.spawn_job("pirita-delete-bottle", claim, move || {
            let result = manage::delete(&dirs, &dir, &live).map_err(manage_words);
            Message::Environment(Msg::Deleted(result))
        });
    }

    pub(super) fn environment_message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Created(result) => {
                let waiting = matches!(self.environment, Some(Dialog::New { creating: true, .. }));
                if waiting {
                    self.environment = None;
                }
                match result {
                    Ok(()) => Self::notice(cx, copy::NOTICE_CREATED, false),
                    Err(_) => Self::notice(cx, copy::NOTICE_CREATE_FAILED, true),
                }
                self.reload();
            }
            Msg::Sized(of, bytes) => {
                if let Some(Dialog::Delete { dir, size, .. }) = self.environment.as_mut() {
                    if *dir == of {
                        *size = Some(bytes);
                    }
                }
            }
            Msg::Deleted(result) => {
                match result {
                    Ok(()) => {
                        // The page of what is gone has nothing to show.
                        if matches!(self.page, Page::Bottle(_)) {
                            self.go(Page::Library, cx);
                        }
                        Self::notice(cx, copy::NOTICE_BOTTLE_DELETED, false);
                    }
                    Err(why) => Self::refused(cx, &why, copy::NOTICE_DELETE_FAILED),
                }
                self.reload();
            }
        }
    }
}
