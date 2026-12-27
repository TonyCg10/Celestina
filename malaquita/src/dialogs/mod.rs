//! The dialogs over the window: the confirmations of a removal, a cleanup and closing with an
//! operation running, and the question libalpm asks mid-transaction.

use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_app_pieces::{self as pieces, Actions, Confirm};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Align, Key, UiEvent, View};
use malaquita_core::run::Question;
use malaquita_proto::{Answer, QuestionKind};

use crate::{copy, jobs::Job, widgets::style};

/// The prefix of the keys of the dialogs.
const PREFIX: &str = "malaquita-dialog";

/// Between the lines of the list.
const LINE_GAP: f32 = 2.0;
/// The most lines of a list a dialog shows before the "and N more" line.
const MAX_LINES: usize = 12;
/// The height the rest of a list dialog takes, and one line's, in body type sizes.
const LIST_REST: f32 = 22.0;
const LINE_ROOM: f32 = 1.7;

/// What a removal confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoveConfirm {
    pub name: String,
    pub flatpak: bool,
    /// What goes with it, because it needs it: `(name, bytes)`.
    pub dependents: Vec<(String, u64)>,
    /// The dependencies nothing else uses, which `pacman -Rs` takes too.
    pub deps: Vec<(String, u64)>,
    /// What the removal frees, bytes; 0 when unknown (Flatpak).
    pub freed: u64,
    pub job: Job,
}

/// What a cleanup confirms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanConfirm {
    /// Each chosen row: its words and bytes.
    pub lines: Vec<(String, u64)>,
    pub total: u64,
    /// Some of it is deleted for good (`~/.cache`, paru clones).
    pub permanent: bool,
    /// The helper asks for the password once per privileged row.
    pub privileged: bool,
    pub job: Job,
}

/// A dialog the window owns, apart from the question of a running transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    Remove(RemoveConfirm),
    Clean(CleanConfirm),
    /// The window is asked to close with an operation running.
    Close,
    /// The same, when the operation is Calisto's: closing does not cancel it.
    CloseAppimage,
    /// Before removing an installed `AppImage`.
    RemoveAppimage {
        name: String,
        previous: bool,
        job: Box<Job>,
    },
}

/// What a dialog's button asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogAction {
    Cancel,
    Confirm,
}

pub fn confirm_key() -> Key {
    pieces::confirm_key(PREFIX)
}

pub fn cancel_key() -> Key {
    pieces::cancel_key(PREFIX)
}

pub fn choice_key(index: usize) -> Key {
    Key::indexed("malaquita-question-choice", index as u64)
}

pub fn yes_key() -> Key {
    Key::named("malaquita-question-yes")
}

pub fn no_key() -> Key {
    Key::named("malaquita-question-no")
}

impl Dialog {
    /// The button a click or an activation pressed.
    pub fn action(ev: &UiEvent) -> Option<DialogAction> {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if *key == confirm_key() => {
                Some(DialogAction::Confirm)
            }
            UiEvent::Click(key) | UiEvent::Activate(key) if *key == cancel_key() => {
                Some(DialogAction::Cancel)
            }
            _ => None,
        }
    }

    /// The job a confirmed dialog runs; none for closing.
    pub fn job(&self) -> Option<&Job> {
        match self {
            Dialog::Remove(remove) => Some(&remove.job),
            Dialog::Clean(clean) => Some(&clean.job),
            Dialog::RemoveAppimage { job, .. } => Some(job),
            Dialog::Close | Dialog::CloseAppimage => None,
        }
    }

    /// The dialog, for the window's modal card.
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let (title, lead, lines, extras, verb) = match self {
            Dialog::Remove(remove) => {
                let mut lines: Vec<(String, u64)> = vec![(remove.name.clone(), 0)];
                lines.extend(remove.dependents.iter().cloned());
                lines.extend(remove.deps.iter().cloned());
                let mut extras = Vec::new();
                if !remove.dependents.is_empty() {
                    extras.push(copy::dialog::remove_dependents(remove.dependents.len()));
                }
                if !remove.deps.is_empty() {
                    extras.push(copy::dialog::REMOVE_DEPS.to_owned());
                }
                if remove.flatpak {
                    extras.push(copy::dialog::REMOVE_FLATPAK_DATA.to_owned());
                } else if remove.freed > 0 {
                    extras.push(copy::dialog::frees(remove.freed));
                }
                (
                    copy::dialog::remove_title(&remove.name),
                    copy::dialog::REMOVE_LEAD,
                    lines,
                    extras,
                    copy::dialog::REMOVE,
                )
            }
            Dialog::Clean(clean) => {
                let mut extras = Vec::new();
                if clean.permanent {
                    extras.push(copy::dialog::CLEAN_PERMANENT.to_owned());
                }
                if clean.privileged {
                    extras.push(copy::dialog::CLEAN_PASSWORD.to_owned());
                }
                (
                    copy::dialog::clean_title(clean.total),
                    copy::dialog::CLEAN_LEAD,
                    clean.lines.clone(),
                    extras,
                    copy::dialog::CLEAN,
                )
            }
            Dialog::RemoveAppimage { name, previous, .. } => {
                let body = view::col(Key::named("malaquita-dialog-body")).child(paragraph(
                    "malaquita-dialog-lead",
                    copy::appimage::remove_body(*previous),
                    cx,
                ));
                return pieces::dialog(
                    PREFIX,
                    &copy::appimage::remove_title(name),
                    body,
                    destructive(copy::appimage::REMOVE, cx),
                    cx,
                );
            }
            Dialog::Close | Dialog::CloseAppimage => {
                let body = if matches!(self, Dialog::Close) {
                    copy::dialog::CLOSE_TEXT
                } else {
                    copy::dialog::CLOSE_APPIMAGE_TEXT
                };
                let spec = Confirm {
                    title: copy::dialog::CLOSE_TITLE,
                    body: Some(body),
                    verb: copy::dialog::CLOSE,
                    busy: false,
                };
                return pieces::confirm(PREFIX, spec, cx);
            }
        };
        let mut body = view::col(Key::named("malaquita-dialog-body"))
            .gap(cx.theme.spacing.md)
            .child(paragraph("malaquita-dialog-lead", lead, cx))
            .child(list(&lines, cx));
        for (at, text) in extras.iter().enumerate() {
            body = body.child(paragraph(&format!("malaquita-dialog-extra-{at}"), text, cx));
        }
        pieces::dialog(PREFIX, &title, body, destructive(verb, cx), cx)
    }
}

/// «Cancelar» and the button that removes.
fn destructive(verb: &str, cx: &ViewCx<'_>) -> Actions {
    let cancel = celestina_app_pieces::copy::CANCEL;
    Actions {
        apart: None,
        end: vec![
            button(cancel_key(), cancel, ButtonKind::Cancel, true, cx),
            button(confirm_key(), verb, ButtonKind::Destructive, true, cx),
        ],
    }
}

fn paragraph(key: &str, text: &str, cx: &ViewCx<'_>) -> View {
    view::text(
        Key::indexed("malaquita-dialog-text", crate::widgets::id_of(key)),
        text,
        style(
            cx.theme.type_scale.body,
            Weight::Regular,
            false,
            Role::TextLo,
        ),
    )
    .wrap()
    .min_width(0.0)
}

/// The things that go, one per line with its size, cut after as many as the window holds.
fn list(lines: &[(String, u64)], cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let name = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let size = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    // The title, the words and the buttons take what the minimum window has
    // to spare; a taller window shows more lines.
    let most = (((cx.size.1 / theme.type_scale.body - LIST_REST) / LINE_ROOM) as usize)
        .clamp(2, MAX_LINES);
    let mut col = view::col(Key::named("malaquita-dialog-list")).gap(LINE_GAP);
    for (at, (label, bytes)) in lines.iter().take(most).enumerate() {
        let line = view::text(
            Key::indexed("malaquita-dialog-line-name", at as u64),
            label,
            name,
        );
        let line = if label.contains('/') {
            line.elide_middle()
        } else {
            line.elide()
        };
        let mut row = view::row(Key::indexed("malaquita-dialog-line", at as u64))
            .gap(theme.spacing.md)
            .align(Align::Center)
            .child(line.grow().min_width(0.0));
        if *bytes > 0 {
            row = row.child(
                view::text(
                    Key::indexed("malaquita-dialog-line-size", at as u64),
                    &copy::size::binary(*bytes),
                    size,
                )
                .shrink(0.0),
            );
        }
        col = col.child(row);
    }
    if lines.len() > most {
        col = col.child(view::text(
            Key::named("malaquita-dialog-line-more"),
            &copy::card::and_more(lines.len() - most),
            size,
        ));
    }
    col
}

/// What a question's button decided.
pub fn question_answer(question: &Question, ev: &UiEvent) -> Option<Answer> {
    let key = match ev {
        UiEvent::Click(key) | UiEvent::Activate(key) => *key,
        _ => return None,
    };
    let id = question.id;
    if question.kind == QuestionKind::Provider {
        return (0..question.choices.len())
            .find(|at| choice_key(*at) == key)
            .map(|at| Answer {
                id,
                choice: at as u32,
            });
    }
    if key == yes_key() {
        Some(Answer { id, choice: 1 })
    } else if key == no_key() {
        Some(Answer { id, choice: 0 })
    } else {
        None
    }
}

/// The dialog of a question: libalpm waits for the answer.
pub fn question_view(question: &Question, cx: &ViewCx<'_>) -> View {
    let words = copy::question::words(question);
    let mut body = view::col(Key::named("malaquita-question"))
        .gap(cx.theme.spacing.md)
        .child(paragraph("malaquita-question-text", &words.text, cx));
    let mut end = Vec::new();
    if question.kind == QuestionKind::Provider {
        let mut column =
            view::col(Key::named("malaquita-question-choices")).gap(cx.theme.spacing.sm);
        for (at, choice) in question.choices.iter().enumerate() {
            column = column.child(button(choice_key(at), choice, ButtonKind::Normal, true, cx));
        }
        body = body.child(column);
    } else {
        // Saying yes deletes something that stays deleted.
        let yes = match question.kind {
            QuestionKind::ConflictRemoval | QuestionKind::CorruptedPackage => {
                ButtonKind::Destructive
            }
            _ => ButtonKind::Main,
        };
        end = vec![
            button(no_key(), words.no, ButtonKind::Cancel, true, cx),
            button(yes_key(), words.yes, yes, true, cx),
        ];
    }
    let actions = Actions { apart: None, end };
    pieces::dialog("malaquita-question-dialog", &words.title, body, actions, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(kind: QuestionKind, choices: &[&str]) -> Question {
        Question {
            id: 7,
            kind,
            subjects: vec!["jack".into()],
            choices: choices.iter().map(|c| (*c).to_owned()).collect(),
        }
    }

    #[test]
    fn answers_carry_the_question_id_and_the_choice() {
        let provider = question(QuestionKind::Provider, &["jack2", "pipewire-jack"]);
        let ev = UiEvent::Click(choice_key(1));
        assert_eq!(
            question_answer(&provider, &ev),
            Some(Answer { id: 7, choice: 1 })
        );
        let yes_no = question(QuestionKind::ConflictRemoval, &[]);
        assert_eq!(
            question_answer(&yes_no, &UiEvent::Click(yes_key())),
            Some(Answer { id: 7, choice: 1 })
        );
        assert_eq!(
            question_answer(&yes_no, &UiEvent::Activate(no_key())),
            Some(Answer { id: 7, choice: 0 })
        );
        assert_eq!(
            question_answer(&yes_no, &UiEvent::Click(confirm_key())),
            None
        );
    }
}
