//! The card of a document window whose file did not open: unreadable, missing,
//! damaged, or its worker gone; `"Cerrar"` and `"Abrir otro…"`.

use celestina_app::{
    controls::{button, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{spacing, type_scale};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::{canvas, copy};

/// The card's width at most. Token candidate.
const CARD_WIDTH: f32 = 420.0;

/// Why a document did not open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Missing,
    Unreadable,
    Damaged,
    /// The worker died twice.
    Stopped,
}

impl Failure {
    /// What a read of the file that failed with `error` says.
    pub fn of_read(error: &std::io::Error) -> Failure {
        if error.kind() == std::io::ErrorKind::NotFound {
            Failure::Missing
        } else {
            Failure::Unreadable
        }
    }

    /// The card's cause line.
    pub fn cause(self) -> &'static str {
        match self {
            Failure::Missing => copy::CAUSE_MISSING,
            Failure::Unreadable => copy::CAUSE_UNREADABLE,
            Failure::Damaged => copy::CAUSE_DAMAGED,
            Failure::Stopped => copy::CAUSE_STOPPED,
        }
    }
}

pub fn card_key() -> Key {
    Key::named("calcita-failure")
}

pub fn close_key() -> Key {
    Key::named("calcita-failure-close")
}

pub fn other_key() -> Key {
    Key::named("calcita-failure-other")
}

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The whole window: the card centred on it.
pub fn window_view(failure: Failure, cx: &ViewCx<'_>) -> View {
    let mut buttons = view::row(Key::named("calcita-failure-buttons"))
        .gap(spacing::SM)
        .child(button(
            close_key(),
            copy::CLOSE,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(button(
            other_key(),
            copy::OPEN_OTHER,
            ButtonKind::Main,
            true,
            cx,
        ));
    buttons.style.justify_content = JustifyContent::FLEX_END;
    let card = view::col(card_key())
        .fill(Role::Card)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .padding(spacing::LG)
        .gap(spacing::MD)
        .width(CARD_WIDTH.min(cx.size.0))
        .child(view::text(
            Key::named("calcita-failure-title"),
            copy::UNREADABLE_TITLE,
            style(type_scale::TITLE, Weight::Semibold, Role::TextHi),
        ))
        .child(view::text(
            Key::named("calcita-failure-cause"),
            failure.cause(),
            style(type_scale::BODY, Weight::Regular, Role::TextLo),
        ))
        .child(buttons);
    let mut window = view::col(canvas::document_key())
        .size(cx.size.0, cx.size.1)
        .child(card);
    window.style.align_items = AlignItems::CENTER;
    window.style.justify_content = JustifyContent::CENTER;
    window
}
