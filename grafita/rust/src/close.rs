//! Closing a tab or the window with unsaved text: the questions asked one tab
//! at a time, the answers, and the dialog (spec "Pages and states").

use std::{collections::VecDeque, path::PathBuf};

use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::type_scale;
use celestina_ui::{view, Key, View};
use taffy::{FlexDirection, JustifyContent};

use crate::{copy, tabs::Tabs};

pub fn save_key() -> Key {
    Key::named("grafita-dialog-save")
}

pub fn discard_key() -> Key {
    Key::named("grafita-dialog-discard")
}

pub fn cancel_key() -> Key {
    Key::named("grafita-dialog-cancel")
}

/// A button of the dialog, by its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Cancel,
    Discard,
    Save,
}

impl Answer {
    pub fn of(key: Key) -> Option<Answer> {
        [
            (cancel_key(), Answer::Cancel),
            (discard_key(), Answer::Discard),
            (save_key(), Answer::Save),
        ]
        .into_iter()
        .find_map(|(k, answer)| (k == key).then_some(answer))
    }
}

/// What the window does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The dialog for this tab is up.
    Asked(u32),
    /// Remove this tab.
    Close(u32),
    /// Save this tab to its file; `Grafita::finish_save` reports the end.
    Save(u32),
    /// This tab has no file: ask for one, then save.
    Choose(u32),
    /// The file the tab is to be saved as.
    Path(u32, PathBuf),
    /// Every question is answered: leave.
    Quit,
}

/// The sweep over the tabs to ask about. One tab for a close, every dirty
/// tab in order for a quit.
#[derive(Debug, Default)]
pub struct Closing {
    queue: VecDeque<u32>,
    quitting: bool,
    asking: Option<u32>,
    /// The tab whose answer was «save» and whose save has not ended.
    saving: Option<u32>,
}

impl Closing {
    /// The tab the dialog is about.
    pub fn asking(&self) -> Option<u32> {
        self.asking
    }

    /// The tab whose «save» answer is still saving or choosing a file.
    pub fn saving(&self) -> Option<u32> {
        self.saving
    }

    /// A sweep is under way.
    pub fn busy(&self) -> bool {
        self.asking.is_some() || self.saving.is_some()
    }

    /// The tab `id` is to close: at once when clean, else after the dialog.
    pub fn close_tab(&mut self, tabs: &Tabs, id: u32) -> Vec<Step> {
        let Some(tab) = tabs.get(id) else {
            return Vec::new();
        };
        if self.busy() {
            return Vec::new();
        }
        if !tab.dirty {
            return vec![Step::Close(id)];
        }
        self.queue = VecDeque::from([id]);
        self.quitting = false;
        self.next()
    }

    /// The window is to close: ask about each dirty tab, then quit.
    pub fn quit(&mut self, tabs: &Tabs) -> Vec<Step> {
        if self.busy() {
            return Vec::new();
        }
        self.queue = tabs
            .list()
            .iter()
            .filter(|tab| tab.dirty)
            .map(|tab| tab.id)
            .collect();
        self.quitting = true;
        self.next()
    }

    fn next(&mut self) -> Vec<Step> {
        match self.queue.front() {
            Some(&id) => {
                self.asking = Some(id);
                vec![Step::Asked(id)]
            }
            None => {
                let quit = std::mem::take(&mut self.quitting);
                if quit {
                    vec![Step::Quit]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Stops the sweep: nothing closes, nothing quits.
    pub fn cancel(&mut self) {
        *self = Closing::default();
    }

    /// The dialog's answer.
    pub fn answer(&mut self, tabs: &Tabs, answer: Answer) -> Vec<Step> {
        let Some(id) = self.asking.take() else {
            return Vec::new();
        };
        match answer {
            Answer::Cancel => {
                self.cancel();
                Vec::new()
            }
            Answer::Discard => {
                self.queue.pop_front();
                let mut steps = vec![Step::Close(id)];
                steps.extend(self.next());
                steps
            }
            Answer::Save => {
                self.saving = Some(id);
                if tabs.get(id).is_some_and(|tab| tab.path.is_some()) {
                    vec![Step::Save(id)]
                } else {
                    vec![Step::Choose(id)]
                }
            }
        }
    }

    /// The file dialog asked for `id` answered: no path stops the sweep, as
    /// the window does not close on a save nobody confirmed.
    pub fn chosen(&mut self, id: u32, paths: Vec<PathBuf>) -> Vec<Step> {
        if self.saving != Some(id) {
            return Vec::new();
        }
        match paths.into_iter().next() {
            Some(path) => vec![Step::Path(id, path)],
            None => {
                self.cancel();
                Vec::new()
            }
        }
    }

    /// The save of `id` ended, `saved` or not; a failed one stops the sweep.
    pub fn saved(&mut self, id: u32, saved: bool) -> Vec<Step> {
        if self.saving != Some(id) {
            return Vec::new();
        }
        self.saving = None;
        if !saved {
            self.cancel();
            return Vec::new();
        }
        self.queue.pop_front();
        let mut steps = vec![Step::Close(id)];
        steps.extend(self.next());
        steps
    }
}

/// The dialog about the tab named `name`: «Guardar» has the focus (it comes
/// first in the tab order and is laid out last).
pub fn dialog(cx: &ViewCx<'_>, name: &str) -> View {
    let title = view::text(
        Key::named("grafita-dialog-title"),
        copy::UNSAVED_TITLE,
        TextStyle {
            size: type_scale::ROW_TITLE,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        },
    );
    let text = view::text(
        Key::named("grafita-dialog-text"),
        &copy::unsaved_text(name),
        TextStyle {
            size: type_scale::BODY,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        },
    );
    let mut buttons = view::row(Key::named("grafita-dialog-buttons"))
        .gap(cx.theme.spacing.sm)
        .child(button(save_key(), copy::SAVE, ButtonKind::Main, true, cx))
        .child(button(
            discard_key(),
            copy::DISCARD,
            ButtonKind::Destructive,
            true,
            cx,
        ))
        .child(button(
            cancel_key(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    buttons.style.flex_direction = FlexDirection::RowReverse;
    buttons.style.justify_content = JustifyContent::FLEX_START;
    view::col(Key::named("grafita-dialog"))
        .gap(cx.theme.spacing.md)
        .child(title)
        .child(text)
        .child(buttons)
}
