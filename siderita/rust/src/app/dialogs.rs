//! Dialogs in the app: opening the ones the pending requests ask for, one at
//! a time, routing the keys and the clicks the dialog's tree reaches, and
//! queueing what a confirmed dialog asks the operations (chunk 12) to do.

use std::path::PathBuf;

use celestina_app::{worker::run_worker, AppCx, Key, UiEvent, View, ViewCx};
use celestina_ui::ListKey;

use super::{Message, Siderita};
use crate::actions::{DialogOp, Request};
use crate::apps::Choices;
use crate::dialogs::properties::{self, Properties};
use crate::dialogs::{
    self, batch, compress, format, name, Answer, Confirmed, ConflictDialog, Dialog, Facts,
    PasswordDialog,
};
use crate::pathkey;

impl Siderita {
    /// The facts a dialog opens with, read from the window.
    fn dialog_facts(&self) -> Facts {
        Facts {
            existing: self
                .window
                .listed()
                .iter()
                .filter_map(|e| e.path.file_name().map(|n| n.to_owned()))
                .collect(),
            volume: self.pending.iter().find_map(|request| match request {
                Request::Dialog(DialogOp::Format(device)) => self.format_target(device),
                _ => None,
            }),
            utc_offset: self.window.utc_offset,
        }
    }

    /// Opens the dialog the pending requests ask for, if none is open: the
    /// first one that is a question. Every other request keeps its place.
    pub fn open_dialogs(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        let facts = self.dialog_facts();
        if let Some(target) = &facts.volume {
            self.choose_volume(&target.device);
        }
        let mut kept = Vec::new();
        let queue = std::mem::take(&mut self.pending);
        for request in queue {
            if self.dialog.is_some() {
                kept.push(request);
                continue;
            }
            match Dialog::from_request(request, &facts) {
                Ok(dialog) => self.show_dialog(dialog),
                Err(request) => kept.push(request),
            }
        }
        self.pending = kept;
    }

    fn show_dialog(&mut self, mut dialog: Dialog) {
        match &mut dialog {
            Dialog::OpenWith(d) => self.read_choices(d.path().clone()),
            Dialog::Properties(d) => self.read_properties(d.path().to_path_buf(), d.utc_offset()),
            Dialog::Icon(d) => {
                let current = self.accents.get(&pathkey::encode(d.path()));
                d.set_current(current.map(|a| a.icon.clone()).filter(|i| !i.is_empty()));
            }
            _ => {}
        }
        self.effects.focus = dialog.focus();
        self.effects.redraw = true;
        self.dialog = Some(dialog);
        self.dialog_filled = false;
    }

    /// Opens the conflict question for the paste in flight (`ops`).
    pub fn ask_conflict(&mut self, name: &str, remaining: usize) {
        self.show_dialog(Dialog::Conflict(ConflictDialog::new(name, remaining)));
    }

    /// Opens the password question of an encrypted archive (`ops`).
    pub fn ask_password(&mut self, archive: PathBuf) {
        self.show_dialog(Dialog::Password(PasswordDialog::new(archive)));
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        self.dialog.as_mut()
    }

    /// What the confirmed dialogs asked for since the last take.
    pub fn take_confirmed(&mut self) -> Vec<Confirmed> {
        std::mem::take(&mut self.confirmed)
    }

    /// The modal the window shows now.
    pub(super) fn dialog_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog.as_ref().map(|d| d.view(cx))
    }

    /// The dialog's answer: closes it, or queues what it confirmed.
    pub fn dialog_answered(&mut self, answer: Answer) {
        self.effects.redraw = true;
        match answer {
            Answer::Stay => {}
            Answer::Close => self.dialog = None,
            Answer::Confirm(confirmed) => {
                // A password stays asked until the archive opens or is skipped.
                if !matches!(confirmed, Confirmed::Password { .. }) {
                    self.dialog = None;
                }
                self.confirmed.push(confirmed);
            }
        }
    }

    /// Escape, or a click on the scrim.
    pub(super) fn dialog_dismissed(&mut self) {
        if let Some(dialog) = self.dialog.as_mut() {
            let answer = dialog.dismiss();
            self.dialog_answered(answer);
        }
    }

    /// An event of the open dialog's tree; `false` when no dialog is open.
    pub(super) fn dialog_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let Some(dialog) = self.dialog.as_mut() else {
            return false;
        };
        let answer = match ev {
            UiEvent::Click(key) => dialog.press(*key),
            UiEvent::Activate(key) if is_field(*key) => dialog.enter(),
            UiEvent::Activate(key) => dialog.press(*key),
            UiEvent::Scroll(_, _, dy) => {
                dialog.wheel(*dy);
                Answer::Stay
            }
            UiEvent::FieldChanged(id) => {
                if let Some(text) = cx.field_text(*id) {
                    let text = text.to_owned();
                    dialog.typed(*id, &text);
                }
                Answer::Stay
            }
            UiEvent::Key(_, key, _) => {
                if let Dialog::OpenWith(d) = dialog {
                    match key {
                        ListKey::Up => d.move_selection(-1),
                        ListKey::Down => d.move_selection(1),
                        _ => {}
                    }
                }
                Answer::Stay
            }
            _ => Answer::Stay,
        };
        self.dialog_answered(answer);
        self.sync_dialog_fields(cx);
        true
    }

    /// Sets each field to what its dialog holds, once the frame shows it and
    /// whenever the dialog changed it (FAT32 capitals, a followed name).
    pub(super) fn sync_dialog_fields(&mut self, cx: &mut AppCx<'_>) {
        let Some(dialog) = self.dialog.as_ref() else {
            return;
        };
        let mut shown = true;
        for (id, text) in dialog.fill() {
            match cx.field_text(id) {
                Some(now) if now == text => {}
                Some(_) | None => shown &= cx.set_field_text(id, &text),
            }
        }
        self.dialog_filled = shown;
    }

    fn read_choices(&self, path: PathBuf) {
        let Some(post) = self.posts.delivery() else {
            return;
        };
        let target = path.clone();
        let started = run_worker(
            "siderita-open-with",
            move || crate::apps::choices_for(&target),
            move |choices| Message::Choices(path, choices),
            move |message| {
                let _ = post(message);
            },
        );
        if let Err(error) = started {
            eprintln!("siderita-rust: no worker for the applications: {error}");
        }
    }

    fn read_properties(&self, path: PathBuf, offset: i64) {
        let Some(post) = self.posts.delivery() else {
            return;
        };
        let started = run_worker(
            "siderita-properties",
            move || properties::gather(&path, offset),
            |props| Message::Properties(Box::new(props)),
            move |message| {
                let _ = post(message);
            },
        );
        if let Err(error) = started {
            eprintln!("siderita-rust: no worker for the properties: {error}");
        }
    }

    /// The applications of the open «Abrir con…» arrived.
    pub(super) fn choices_arrived(&mut self, path: &PathBuf, choices: Option<Choices>) {
        if let Some(Dialog::OpenWith(d)) = self.dialog.as_mut() {
            if d.path() == path {
                d.loaded(choices);
                self.effects.redraw = true;
            }
        }
    }

    /// The properties of the open dialog arrived.
    pub(super) fn properties_arrived(&mut self, props: Properties) {
        let walk = match self.dialog.as_mut() {
            Some(Dialog::Properties(d)) if d.path().to_string_lossy() == props.path => {
                let folder = props.is_dir.then(|| d.path().to_path_buf());
                d.loaded(props);
                folder
            }
            _ => None,
        };
        self.effects.redraw = true;
        if let Some(folder) = walk {
            self.start_usage(folder, crate::quicklook::usage::PROPERTIES);
        }
    }
}

/// Whether `key` is a node that holds a dialog's text, where Enter confirms.
fn is_field(key: Key) -> bool {
    [
        name::field_key(),
        compress::field_key(),
        format::field_key(),
        batch::pattern_key(),
        batch::find_key(),
        batch::replace_key(),
        batch::start_key(),
        dialogs::password::field_key(),
    ]
    .contains(&key)
}

#[cfg(test)]
mod tests;
