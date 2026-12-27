//! The restore dialog of the quarantine tab: what the newest dry run said about where the file goes,
//! the exemption switch and the two buttons.

use calisto_client::{
    proto::{QuarantineEntry, QuarantineState},
    Action, ActionKind, Effect, ResultStatus,
};
use celestina_app::{
    controls::{button, check_capsule, ButtonKind},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use super::{
    calls::{refusal, Handled, Kind, Run},
    entry, folder, quarantine_readable, tilde, Antivirus,
};
use crate::{
    copy::antivirus as words,
    source::{Acted, Env},
    widgets::{shorten, style, visible},
};

/// The characters of a name, a folder or a signature the dialog shows, and those of the path: the
/// buttons stay inside the smallest window.
pub(super) const NAME_SHOWN: usize = 28;
pub(super) const PATH_SHOWN: usize = 90;

/// What the newest dry run said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Asked; the path the last answer gave stays on screen, not to be confirmed.
    Pending(Option<String>),
    /// Calisto went away while the dialog was open: what it said may no longer hold.
    Lost,
    /// The path the file would go to.
    Ready(String),
    /// Calisto would not, or the call failed: why, in words.
    Refused(String),
}

/// The file the dialog asks about, as it was shown when the dialog opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Restore {
    id: String,
    name: String,
    from: String,
    signature: String,
    /// The exemption switch.
    allow: bool,
    /// The generation of the dry run sent for this dialog; an older answer is dropped.
    tag: u64,
    answer: Answer,
}

impl Restore {
    fn kind(&self) -> Kind {
        Kind::Restore {
            id: self.id.clone(),
            name: self.name.clone(),
        }
    }

    fn action(&self) -> Action {
        Action::QuarantineRestore {
            id: self.id.clone(),
            allow: self.allow,
        }
    }

    /// The file is still in quarantine.
    fn there(&self, env: &Env) -> bool {
        entry(env, &self.id).is_some_and(|e| e.state == QuarantineState::Quarantined)
    }
}

pub fn cancel_key() -> Key {
    Key::named("barita-av-dialog-cancel")
}

pub fn ok_key() -> Key {
    Key::named("barita-av-dialog-ok")
}

/// The exemption switch.
pub fn never_key() -> Key {
    Key::named("barita-av-dialog-never")
}

impl Antivirus {
    /// Whether the restore dialog is over the window.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Opens the dialog on `file` and asks Calisto where it would go.
    pub(super) fn ask_restore(&mut self, env: &Env, file: &QuarantineEntry) -> Handled {
        if file.state != QuarantineState::Quarantined
            || !self.can(env, &ActionKind::QuarantineRestore)
        {
            return Handled::taken();
        }
        // The card stays on this file while it is asked about, so the focus has its way back.
        self.selected = Some(file.key.clone());
        self.dialog = Some(Restore {
            id: file.key.clone(),
            name: file.name.clone(),
            from: file.from.clone(),
            signature: file.signature.clone(),
            allow: true,
            tag: 0,
            answer: Answer::Lost,
        });
        Handled {
            focus: Some(cancel_key()),
            ..self.ask_again(env)
        }
    }

    /// Asks where the open dialog's file would go with the switch as it stands; an answer on its
    /// way for an earlier question is dropped.
    fn ask_again(&mut self, env: &Env) -> Handled {
        let tag = self.issue();
        let Some(dialog) = &mut self.dialog else {
            return Handled::taken();
        };
        dialog.tag = tag;
        dialog.answer = match std::mem::replace(&mut dialog.answer, Answer::Lost) {
            Answer::Ready(to) | Answer::Pending(Some(to)) => Answer::Pending(Some(to)),
            _ => Answer::Pending(None),
        };
        Handled {
            job: Some(Self::job(env, tag, Run::Dry(dialog.action()))),
            ..Handled::taken()
        }
    }

    /// What an open dialog does when Calisto's data changed: it forgets the answer of a Calisto
    /// that went away, and asks again once the quarantine can be read.
    pub(super) fn renew(&mut self, env: &Env) -> Handled {
        let readable = quarantine_readable(env);
        let lost = match &self.dialog {
            Some(dialog) => dialog.answer == Answer::Lost,
            None => return Handled::default(),
        };
        if !readable && !lost {
            let tag = self.issue();
            if let Some(dialog) = &mut self.dialog {
                dialog.tag = tag;
                dialog.answer = Answer::Lost;
            }
        } else if readable && lost {
            return self.ask_again(env);
        }
        Handled::default()
    }

    /// What a click or a key on the open dialog does.
    pub(super) fn answer_dialog(&mut self, key: Key, env: &Env) -> Handled {
        if key == cancel_key() {
            return self.dismiss(env);
        }
        if key == never_key() {
            if let Some(dialog) = &mut self.dialog {
                dialog.allow = !dialog.allow;
            }
            // With Calisto away the question waits for it.
            return if quarantine_readable(env) {
                self.ask_again(env)
            } else {
                Handled::taken()
            };
        }
        if key != ok_key() {
            return Handled::default();
        }
        let ready = self
            .dialog
            .as_ref()
            .is_some_and(|d| matches!(d.answer, Answer::Ready(_)) && d.there(env));
        if !ready || !self.can(env, &ActionKind::QuarantineRestore) {
            return Handled::taken();
        }
        match self.dialog.take() {
            Some(dialog) => self.call(env, dialog.kind(), Run::Act(dialog.action()), None),
            None => Handled::taken(),
        }
    }

    /// Closes the dialog and gives the focus back to the button that opened it, when it still shows.
    pub(super) fn dismiss(&mut self, env: &Env) -> Handled {
        let Some(dialog) = self.dialog.take() else {
            return Handled::default();
        };
        Handled {
            focus: (dialog.there(env) && self.free(env)).then(Antivirus::restore_key),
            ..Handled::taken()
        }
    }

    /// A dry run's answer: the dialog takes it when it is the one it waits for.
    pub(super) fn answer_dry_run(&mut self, acted: Acted) {
        let Some(dialog) = self.dialog.as_mut().filter(|d| d.tag == acted.tag) else {
            return;
        };
        dialog.answer = match acted.result {
            Err(error) => Answer::Refused(calisto_client::copy::call_error(&error)),
            Ok(result) if result.status == ResultStatus::Applied && result.dry_run => {
                let to = result.effects.into_iter().find_map(|effect| match effect {
                    Effect::Quarantine { id, to, .. } if id == dialog.id => Some(to),
                    _ => None,
                });
                to.map_or_else(
                    || Answer::Refused(words::NO_DESTINATION.to_owned()),
                    Answer::Ready,
                )
            }
            Ok(result) if result.status == ResultStatus::Already => {
                Answer::Refused(words::LEFT_QUARANTINE.to_owned())
            }
            Ok(result) => Answer::Refused(
                refusal(&dialog.kind(), &result.status, result.reason.as_ref()).to_owned(),
            ),
        };
    }
}

fn text(key: u64, words: &str, size: f32, weight: Weight, role: Role, width: f32) -> View {
    view::text(
        Key::indexed("barita-av-dialog", key),
        &visible(words),
        style(size, weight, false, role),
    )
    .max_width(width)
}

/// The dialog's card in a window of `cx.size`.
pub(super) fn view(dialog: &Restore, env: &Env, can: bool, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let size = DialogSize::Wide;
    let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
    let k = |n: u64| Key::indexed("barita-av-dialog", n);
    let body_size = theme.type_scale.body;
    let there = dialog.there(env);
    let name = shorten(&dialog.name, NAME_SHOWN);
    let title = words::restore_title(&name, &shorten(&folder(&dialog.from), NAME_SHOWN));
    let mut body = view::col(k(0))
        .gap(cx.theme.spacing.md)
        .child(text(
            1,
            &title,
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
            room,
        ))
        .child(text(
            2,
            &words::restore_text(&shorten(&dialog.signature, NAME_SHOWN)),
            body_size,
            Weight::Regular,
            Role::TextLo,
            room,
        ));
    let note = |id: u64, words: &str, ink: Role| {
        let width = (room - icon::SM - cx.theme.spacing.sm).max(1.0);
        let mut row = view::row(k(id))
            .gap(cx.theme.spacing.sm)
            .child(view::icon(k(id + 1), "circle-alert", icon::SM).tint(ink))
            .child(text(
                id + 2,
                words,
                theme.type_scale.caption,
                Weight::Regular,
                ink,
                width,
            ));
        row.style.align_items = AlignItems::FLEX_START;
        row
    };
    match &dialog.answer {
        Answer::Lost => body = body.child(note(10, words::NO_ANSWER, Role::Warning)),
        _ if !quarantine_readable(env) => {
            body = body.child(note(10, words::NO_ANSWER, Role::Warning));
        }
        _ if !there => body = body.child(note(10, words::LEFT_QUARANTINE, Role::Warning)),
        Answer::Pending(None) => {
            body = body.child(text(
                3,
                words::ASKING,
                theme.type_scale.caption,
                Weight::Regular,
                Role::TextFaint,
                room,
            ));
        }
        Answer::Refused(why) => body = body.child(note(20, why, Role::Danger)),
        Answer::Pending(Some(to)) | Answer::Ready(to) => {
            let inner = (room - 2.0 * cx.theme.spacing.md).max(0.0);
            let path = view::text(
                k(4),
                &visible(&shorten(&tilde(to), PATH_SHOWN)),
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextHi,
                ),
            )
            .max_width(inner);
            body = body.child(
                view::col(k(5))
                    .radius(theme.radius_md)
                    .fill(Role::ControlFill)
                    .padding(cx.theme.spacing.md)
                    .child(path),
            );
            if *to != dialog.from {
                body = body.child(note(30, &words::occupied(&name), Role::Warning));
            }
        }
    }
    let label_room = (room - control::CHECK_CAPSULE_WIDTH - cx.theme.spacing.md).max(1.0);
    let labels = view::col(k(6))
        .width(label_room)
        .child(text(
            7,
            words::NEVER_AGAIN,
            theme.type_scale.row_title,
            Weight::Regular,
            Role::TextHi,
            label_room,
        ))
        .child(text(
            8,
            words::NEVER_AGAIN_SUB,
            theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
            label_room,
        ));
    let mut never = view::row(k(9))
        .gap(cx.theme.spacing.md)
        .child(labels)
        .child(check_capsule(never_key(), dialog.allow, true, cx).label(words::NEVER_AGAIN));
    never.style.align_items = AlignItems::CENTER;
    let ready = there && can && matches!(dialog.answer, Answer::Ready(_));
    let mut buttons = view::row(k(40))
        .gap(cx.theme.spacing.sm)
        .child(button(
            cancel_key(),
            words::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            ok_key(),
            words::RETURN,
            ButtonKind::Destructive,
            ready,
            cx,
        ));
    buttons.style.justify_content = JustifyContent::FLEX_END;
    sized(size, body.child(never).child(buttons))
}
