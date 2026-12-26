//! Permisos: the dialogs over the page (broad grant, reset, removal, failure) and the lines they show.

use calisto_client::Effect;
use celestina_app::{
    controls::{button, ButtonKind},
    modal::{sized, DialogSize},
    table::cut_to_width,
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use taffy::JustifyContent;

use crate::{
    copy,
    widgets::{style, visible},
};

use super::{Change, Kind};

/// The most lines of an override the dialog's box shows before it says how many more.
const MAX_LINES: usize = 10;
/// Where Calisto keeps an application's override; the dialogs name it before a change is made.
const OVERRIDES: &str = "~/.local/share/flatpak/overrides";

/// What a dialog asks before a change, with the lines it would add and remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub change: Change,
    pub title: String,
    pub text: String,
    pub path: Option<String>,
    pub removed: Vec<String>,
    pub added: Vec<String>,
    pub ok: &'static str,
    pub danger: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// A change that grants something broad, with what the dry run says it writes.
    Broad(Ask),
    /// A change that always asks first.
    Confirm(Ask),
    /// A call that did not work: nothing changed that we know of.
    Failed {
        text: String,
        detail: Option<String>,
    },
}

pub fn cancel_key() -> Key {
    Key::named("barita-perm-dialog-cancel")
}

pub fn ok_key() -> Key {
    Key::named("barita-perm-dialog-ok")
}

/// The lines of `before` that `after` lacks and the lines of `after` that `before` lacks, in order.
pub fn diff_lines(before: Option<&str>, after: Option<&str>) -> (Vec<String>, Vec<String>) {
    let lines = |text: Option<&str>| -> Vec<String> {
        text.unwrap_or_default()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (old, new) = (lines(before), lines(after));
    let removed = old.iter().filter(|l| !new.contains(l)).cloned().collect();
    let added = new.iter().filter(|l| !old.contains(l)).cloned().collect();
    (removed, added)
}

/// The dialog for a grant the dry run called broad.
pub fn broad(change: Change, effects: &[Effect]) -> Dialog {
    let mut path = None;
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    for effect in effects {
        if let Effect::FlatpakOverride {
            path: file,
            before,
            after,
            ..
        } = effect
        {
            let (gone, new) = diff_lines(before.as_deref(), after.as_deref());
            removed.extend(gone);
            added.extend(new);
            path.get_or_insert_with(|| file.clone());
        }
    }
    Dialog::Broad(Ask {
        title: copy::permissions::dialog_broad_title(&change.name, &change.what),
        text: match change.kind {
            Kind::Files => copy::permissions::DIALOG_BROAD_FILES,
            Kind::Devices => copy::permissions::DIALOG_BROAD_DEVICES,
            Kind::Other => copy::permissions::DIALOG_BROAD_OTHER,
        }
        .to_owned(),
        path,
        removed,
        added,
        ok: copy::permissions::GRANT,
        danger: false,
        change,
    })
}

/// The file an override is kept in, as the dialogs name it.
pub fn override_path(app: &str) -> String {
    format!("{OVERRIDES}/{app}")
}

/// The dialog before wiping an override: it shows the file's lines, which would go.
pub fn reset(
    change: Change,
    app: &str,
    global: bool,
    raw: Option<&str>,
    truncated: bool,
) -> Dialog {
    let mut removed: Vec<String> = raw
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_owned)
        .collect();
    if truncated {
        removed.push("…".to_owned());
    }
    Dialog::Confirm(Ask {
        title: copy::permissions::dialog_reset_title(&change.name),
        text: if global {
            copy::permissions::DIALOG_RESET_GLOBAL
        } else {
            copy::permissions::DIALOG_RESET_APP
        }
        .to_owned(),
        path: Some(override_path(app)),
        removed,
        added: Vec::new(),
        ok: copy::permissions::RESET,
        danger: true,
        change,
    })
}

/// The dialog before removing what an uninstalled application left.
pub fn leftover(change: Change, app: &str, has_override: bool) -> Dialog {
    Dialog::Confirm(Ask {
        title: copy::permissions::dialog_leftover_title(&change.name),
        text: if has_override {
            copy::permissions::DIALOG_LEFTOVER_FLATPAK
        } else {
            copy::permissions::DIALOG_LEFTOVER_PORTAL
        }
        .to_owned(),
        path: None,
        removed: if has_override {
            vec![override_path(app)]
        } else {
            Vec::new()
        },
        added: Vec::new(),
        ok: copy::permissions::REMOVE,
        danger: true,
        change,
    })
}

/// The dialog before forgetting every remembered screen-sharing session.
pub fn forget_all(change: Change, count: usize) -> Dialog {
    Dialog::Confirm(Ask {
        title: copy::permissions::dialog_forget_title(count),
        text: copy::permissions::DIALOG_FORGET_TEXT.to_owned(),
        path: None,
        removed: Vec::new(),
        added: Vec::new(),
        ok: copy::permissions::FORGET_ALL,
        danger: true,
        change,
    })
}

pub fn failed(text: String, detail: Option<String>) -> Dialog {
    Dialog::Failed {
        text: visible(&text),
        detail: detail.as_deref().map(visible),
    }
}

impl Dialog {
    /// The change this dialog would make if the person agrees.
    pub fn change(&self) -> Option<&Change> {
        match self {
            Dialog::Broad(ask) | Dialog::Confirm(ask) => Some(&ask.change),
            Dialog::Failed { .. } => None,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Dialog::Broad(ask) | Dialog::Confirm(ask) => &ask.title,
            Dialog::Failed { .. } => copy::permissions::FAILED_TITLE,
        }
    }

    fn has_box(&self) -> bool {
        match self {
            Dialog::Broad(ask) | Dialog::Confirm(ask) => {
                !ask.added.is_empty() || !ask.removed.is_empty()
            }
            Dialog::Failed { detail, .. } => detail.is_some(),
        }
    }
}

/// One line of the box: its text and its ink.
fn box_lines(dialog: &Dialog) -> Vec<(String, Role)> {
    let mut out = Vec::new();
    match dialog {
        Dialog::Broad(ask) | Dialog::Confirm(ask) => {
            if let Some(path) = &ask.path {
                out.push((path.clone(), Role::TextLo));
            }
            let signed = |sign: &str, lines: &[String], role: Role, out: &mut Vec<_>| {
                for line in lines.iter().take(MAX_LINES.saturating_sub(out.len())) {
                    out.push((format!("{sign} {line}"), role));
                }
            };
            signed("−", &ask.removed, Role::Danger, &mut out);
            signed("+", &ask.added, Role::Success, &mut out);
            let shown = out.len() - usize::from(ask.path.is_some());
            let total = ask.removed.len() + ask.added.len();
            if total > shown {
                out.push((copy::permissions::more(total - shown), Role::TextFaint));
            }
        }
        Dialog::Failed { detail, .. } => {
            if let Some(detail) = detail {
                out.push((detail.clone(), Role::TextLo));
            }
        }
    }
    out
}

fn paragraph(dialog: &Dialog) -> &str {
    match dialog {
        Dialog::Broad(ask) | Dialog::Confirm(ask) => &ask.text,
        Dialog::Failed { text, .. } => text,
    }
}

/// The dialog's card content: title, text, the box of lines and the buttons.
pub fn view(dialog: &Dialog, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let size = if dialog.has_box() {
        DialogSize::Wide
    } else {
        DialogSize::Base
    };
    let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
    let k = |n: u64| Key::indexed("barita-perm-dialog", n);
    let mut body = view::col(k(0)).gap(spacing::MD).child(
        view::text(
            k(1),
            dialog.title(),
            style(
                theme.type_scale.title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        )
        .max_width(room),
    );
    body = body.child(
        view::text(
            k(2),
            paragraph(dialog),
            style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
        )
        .max_width(room),
    );
    let lines = box_lines(dialog);
    if !lines.is_empty() {
        let inner = (room - 2.0 * spacing::MD).max(0.0);
        let mut code = view::col(k(3))
            .radius(theme.radius_md)
            .fill(Role::ControlFill)
            .padding(spacing::MD);
        for (at, (text, role)) in lines.iter().enumerate() {
            let ink = style(theme.type_scale.caption, Weight::Regular, true, *role);
            code = code.child(view::text(
                Key::indexed("barita-perm-dialog-line", at as u64),
                &cut_to_width(text, ink.size, inner),
                ink,
            ));
        }
        body = body.child(code);
    }
    let (ok_label, ok_kind, with_cancel) = match dialog {
        Dialog::Broad(ask) | Dialog::Confirm(ask) => (
            ask.ok,
            if ask.danger {
                ButtonKind::Destructive
            } else {
                ButtonKind::Main
            },
            true,
        ),
        Dialog::Failed { .. } => (copy::permissions::UNDERSTOOD, ButtonKind::Main, false),
    };
    let mut buttons = view::row(k(4)).gap(spacing::SM);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    if with_cancel {
        buttons = buttons.child(button(
            cancel_key(),
            copy::permissions::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    }
    buttons = buttons.child(button(ok_key(), ok_label, ok_kind, true, cx));
    sized(size, body.child(buttons))
}
