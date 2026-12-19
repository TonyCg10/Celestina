//! The conflict dialog: one collision of a paste or a drop, asked at a time, with the
//! choice applying to every conflict left when the box is ticked.

use celestina_app::{
    controls::{button, check_capsule, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, paragraph,
    second_key, text_style, third_key, Answer, Confirmed,
};
use crate::copy;

pub fn all_key() -> Key {
    Key::named("sid-conflict-all")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// Leave the existing one.
    Skip,
    /// Write `name (copia).ext`.
    KeepBoth,
    /// The new one in place; the old one goes to the trash.
    Replace,
    /// Abort the whole paste.
    Cancel,
}

#[derive(Debug)]
pub struct ConflictDialog {
    name: String,
    /// Conflicts left, this one included.
    remaining: usize,
    apply_all: bool,
}

impl ConflictDialog {
    pub fn new(name: &str, remaining: usize) -> ConflictDialog {
        ConflictDialog {
            name: name.to_owned(),
            remaining: remaining.max(1),
            apply_all: false,
        }
    }

    /// The apply-to-all box shows from two conflicts.
    pub fn offers_all(&self) -> bool {
        self.remaining > 1
    }

    pub fn remaining(&self) -> usize {
        self.remaining
    }

    pub fn applies_to_all(&self) -> bool {
        self.apply_all
    }

    pub fn toggle_all(&mut self) {
        if self.offers_all() {
            self.apply_all = !self.apply_all;
        }
    }

    fn choose(&self, resolution: Resolution) -> Answer {
        Answer::Confirm(Confirmed::Conflict {
            resolution,
            all: self.apply_all && self.offers_all() && resolution != Resolution::Cancel,
        })
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == all_key() {
            self.toggle_all();
            Answer::Stay
        } else if key == confirm_key() {
            self.choose(Resolution::Replace)
        } else if key == second_key() {
            self.choose(Resolution::KeepBoth)
        } else if key == third_key() {
            self.choose(Resolution::Skip)
        } else if key == cancel_key() {
            self.choose(Resolution::Cancel)
        } else {
            Answer::Stay
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let mut parts = vec![
            heading(cx, "sid-conflict-title", copy::CONFLICT_TITLE),
            paragraph(
                cx,
                "sid-conflict-body",
                &copy::conflict_body(&self.name, self.remaining - 1),
                Role::TextLo,
            ),
        ];
        if self.offers_all() {
            let mut line = view::row(Key::named("sid-conflict-all-row")).gap(spacing::SM);
            line.style.align_items = taffy::AlignItems::CENTER;
            parts.push(line.children([
                check_capsule(all_key(), self.apply_all, true, cx),
                view::text(
                    Key::named("sid-conflict-all-text"),
                    &copy::conflict_all(self.remaining),
                    text_style(
                        cx,
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ),
                ),
            ]));
        }
        parts.push(buttons(
            "sid-conflict-buttons",
            vec![
                cancel_button(cx, copy::DIALOG_CANCEL),
                button(third_key(), copy::DIALOG_SKIP, ButtonKind::Normal, true, cx),
                button(
                    second_key(),
                    copy::CONFLICT_KEEP_BOTH,
                    ButtonKind::Normal,
                    true,
                    cx,
                ),
                confirm_button(cx, copy::CONFLICT_REPLACE, ButtonKind::Main, true),
            ],
        ));
        column("sid-conflict", parts)
    }
}
