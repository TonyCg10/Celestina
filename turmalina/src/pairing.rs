//! The pairing modal (board 8C): adding to the Bolt receiver and the states of
//! the receiver's search, from searching to done.

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{button, row, spinner, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, View};
use taffy::LengthPercentageAuto;
use turmalina_client::contract::{Candidate, PairingState, Side};

use crate::{copy, dialogs, look};

pub fn candidate_key(index: usize) -> Key {
    Key::indexed("turmalina-pair-candidate", index as u64)
}

pub fn retry_key() -> Key {
    Key::named("turmalina-pair-retry")
}

pub fn cuprita_key() -> Key {
    Key::named("turmalina-pair-cuprita")
}

/// Whether the daemon still holds a pairing that "Cancelar" must stop.
pub fn is_open(state: &PairingState) -> bool {
    !matches!(
        state,
        PairingState::Done { .. } | PairingState::Failed { .. }
    )
}

fn words(key: &'static str, text: &str, role: Role, cx: &ViewCx<'_>) -> View {
    look::text(
        Key::named(key),
        text,
        cx.theme.type_scale.body,
        Weight::Regular,
        role,
    )
}

fn cap(index: usize, text: &str, cx: &ViewCx<'_>) -> View {
    look::centred(
        view::row(Key::indexed("turmalina-pair-cap", index as u64))
            .height(look::KEY_CAP)
            .radius(look::KEY_CAP_RADIUS)
            .fill(Role::ControlFill)
            .padding_xy(cx.theme.spacing.md, 0.0),
    )
    .child(look::text(
        Key::indexed("turmalina-pair-cap-text", index as u64),
        text,
        cx.theme.type_scale.body,
        Weight::Semibold,
        Role::TextHi,
    ))
}

fn searching(cx: &ViewCx<'_>) -> View {
    look::middle(
        view::row(Key::named("turmalina-pair-searching"))
            .gap(cx.theme.spacing.md)
            .child(spinner(Key::named("turmalina-pair-spinner"), cx))
            .child(words(
                "turmalina-pair-searching-text",
                copy::PAIR_SEARCHING,
                Role::TextHi,
                cx,
            )),
    )
}

/// The way out for Bluetooth, which the receiver does not pair.
fn bluetooth(cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut column = view::col(Key::named("turmalina-pair-bluetooth-col"))
        .grow()
        .child(
            words(
                "turmalina-pair-bluetooth-title",
                copy::PAIR_IS_BLUETOOTH,
                Role::TextHi,
                cx,
            )
            .wrap(),
        )
        .child(
            look::text(
                Key::named("turmalina-pair-bluetooth-detail"),
                copy::PAIR_VIA_CUPRITA,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    // The button keeps its width; the words give way to it and wrap.
    column.style.min_size.width = LengthPercentageAuto::length(0.0);
    look::middle(
        view::row(Key::named("turmalina-pair-bluetooth"))
            .gap(cx.theme.spacing.md)
            .child(
                view::icon(
                    Key::named("turmalina-pair-bluetooth-icon"),
                    "bluetooth",
                    icon::MD,
                )
                .tint(Role::TextHi),
            )
            .child(column)
            .child(button(
                cuprita_key(),
                copy::OPEN_CUPRITA,
                ButtonKind::Normal,
                true,
                cx,
            )),
    )
}

fn candidate(index: usize, found: &Candidate, cx: &ViewCx<'_>) -> View {
    row(
        candidate_key(index),
        vec![
            view::icon(
                Key::indexed("turmalina-pair-candidate-icon", index as u64),
                look::kind_glyph(found.kind),
                icon::MD,
            )
            .tint(Role::TextHi),
            look::text(
                Key::indexed("turmalina-pair-candidate-name", index as u64),
                &found.name,
                cx.theme.type_scale.body,
                Weight::Regular,
                Role::TextHi,
            )
            .elide()
            .grow()
            .min_width(0.0),
        ],
        RowState::Control,
        cx,
    )
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => copy::SIDE_LEFT,
        Side::Right => copy::SIDE_RIGHT,
    }
}

fn caps(parts: Vec<String>, cx: &ViewCx<'_>) -> View {
    let mut caps =
        look::middle(view::row(Key::named("turmalina-pair-caps")).gap(cx.theme.spacing.xs))
            .wrap_items();
    for (index, part) in parts.iter().enumerate() {
        caps = caps.child(cap(index, part, cx));
    }
    caps
}

fn footer(state: &PairingState, cx: &ViewCx<'_>) -> Vec<View> {
    let close = |words, kind| button(dialogs::cancel_key(), words, kind, true, cx);
    match state {
        PairingState::Done { .. } => vec![close(copy::DONE, ButtonKind::Main)],
        PairingState::Failed { .. } => vec![
            close(copy::CLOSE, ButtonKind::Cancel),
            button(retry_key(), copy::RETRY, ButtonKind::Main, true, cx),
        ],
        _ => vec![close(copy::CANCEL, ButtonKind::Cancel)],
    }
}

fn divider() -> View {
    view::col(Key::named("turmalina-pair-divider"))
        .height(1.0)
        .fill(Role::Divider)
}

/// The modal for `state`.
pub fn view(state: &PairingState, cx: &ViewCx<'_>) -> View {
    let mut body = view::col(Key::named("turmalina-pair-body")).gap(cx.theme.spacing.md);
    match state {
        PairingState::Idle | PairingState::Searching => {
            body = body
                .child(dialogs::detail(copy::PAIR_DETAIL, cx))
                .child(searching(cx))
                .child(divider())
                .child(bluetooth(cx));
        }
        PairingState::Found { devices } => {
            body = body.child(dialogs::detail(copy::PAIR_FOUND, cx));
            let mut list = view::col(Key::named("turmalina-pair-list")).gap(cx.theme.spacing.xs);
            for (index, found) in devices.iter().enumerate() {
                list = list.child(candidate(index, found, cx));
            }
            body = body.child(list).child(divider()).child(bluetooth(cx));
        }
        PairingState::Passkey { digits, clicks } => {
            let (text, parts) = match (digits, clicks) {
                (Some(digits), _) => (
                    copy::PAIR_DIGITS,
                    digits.chars().map(|digit| digit.to_string()).collect(),
                ),
                (None, Some(clicks)) => (
                    copy::PAIR_CLICKS,
                    clicks
                        .iter()
                        .map(|side| side_name(*side).to_owned())
                        .collect(),
                ),
                (None, None) => (copy::PAIR_DETAIL, Vec::new()),
            };
            body = body.child(dialogs::detail(text, cx)).child(caps(parts, cx));
        }
        PairingState::Done { slot } => {
            body = body.child(dialogs::detail(&copy::pair_done(*slot), cx));
        }
        PairingState::Failed { reason } => {
            body = body.child(dialogs::detail(copy::PAIR_FAILED, cx)).child(
                look::text(
                    Key::named("turmalina-pair-reason"),
                    reason,
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                )
                .wrap()
                .min_width(0.0),
            );
        }
    }
    dialogs::framed(copy::PAIR_TITLE, body, footer(state, cx), cx)
}
