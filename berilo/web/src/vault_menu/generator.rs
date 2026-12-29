//! The generator tab, and the switches and length it shares with the form's `"Generar"`.

use celestina_app::{controls::text_field, Key, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::GenSpec,
    menu::{GenOption, GenShown, MenuClick, MenuShown},
};

use super::{gen_key, parts, State, LENGTH};
use crate::kit::centred;

/// The width of the length's field.
const LENGTH_WIDTH: f32 = 72.0;

pub(super) fn switch_bindings(out: &mut Vec<(Key, MenuClick)>) {
    for option in [
        GenOption::Symbols,
        GenOption::DigitsOnly,
        GenOption::Nonconfusable,
    ] {
        out.push((gen_key(option), MenuClick::Gen(option)));
    }
}

pub(super) fn bindings(gen: &GenShown, out: &mut Vec<(Key, MenuClick)>) {
    switch_bindings(out);
    // Each mode's chip asks only when it is the other one.
    let other = if gen.spec.words {
        "vm-mode-password"
    } else {
        "vm-mode-phrase"
    };
    out.push((Key::named(other), MenuClick::Gen(GenOption::Words)));
    out.push((Key::named("vm-regenerate"), MenuClick::Regenerate));
    out.push((Key::named("vm-copy-generated"), MenuClick::CopyGenerated));
}

/// `"Longitud"` with its field, and the switches a password has.
pub(super) fn options(spec: GenSpec, cx: &ViewCx<'_>) -> View {
    let label = if spec.words {
        copy::VAULT_GEN_WORDS
    } else {
        copy::VAULT_GEN_LENGTH
    };
    let length = centred(view::row(Key::named("vm-length")))
        .gap(cx.theme.spacing.sm)
        .child(
            parts::text(
                Key::named("vm-length-label"),
                label,
                cx.theme.type_scale.caption,
                Weight::Regular,
                Role::TextHi,
            )
            .grow(),
        )
        .child(
            view::col(Key::named("vm-length-field"))
                .width(LENGTH_WIDTH)
                .child(text_field(
                    Key::indexed("vm-input", LENGTH.0),
                    LENGTH,
                    "",
                    None,
                    true,
                    cx,
                )),
        );
    let mut col = view::col(Key::named("vm-options"))
        .gap(cx.theme.spacing.xs)
        .child(length);
    if !spec.words {
        let chips = view::row(Key::named("vm-switches"))
            .gap(cx.theme.spacing.xs)
            .wrap_items()
            .child(parts::chip(
                gen_key(GenOption::Symbols),
                copy::VAULT_GEN_SYMBOLS,
                spec.symbols,
                cx,
            ))
            .child(parts::chip(
                gen_key(GenOption::DigitsOnly),
                copy::VAULT_GEN_DIGITS,
                spec.digits_only,
                cx,
            ))
            .child(parts::chip(
                gen_key(GenOption::Nonconfusable),
                copy::VAULT_GEN_NONCONFUSABLE,
                spec.nonconfusable,
                cx,
            ));
        col = col.child(chips);
    }
    col
}

pub(super) fn page(state: &State, shown: &MenuShown, gen: &GenShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = vec![parts::head(
        false,
        copy::VAULT_TAB_GENERATOR,
        Vec::new(),
        cx,
    )];
    let modes = view::row(Key::named("vm-modes"))
        .gap(cx.theme.spacing.xs)
        .child(parts::chip(
            Key::named("vm-mode-password"),
            copy::VAULT_GEN_PASSWORD,
            !gen.spec.words,
            cx,
        ))
        .child(parts::chip(
            Key::named("vm-mode-phrase"),
            copy::VAULT_GEN_PHRASE,
            gen.spec.words,
            cx,
        ));
    out.push(parts::foot("vm-modes", modes));
    let words = match &gen.output {
        Some(output) => output.as_str(),
        None if gen.hidden => copy::VAULT_SHARING,
        None => "\u{2026}",
    };
    let value = parts::text(
        Key::named("vm-output"),
        words,
        cx.theme.type_scale.row_title,
        Weight::Semibold,
        Role::TextHi,
    )
    .wrap()
    .min_width(0.0)
    .grow();
    let result = centred(view::row(Key::named("vm-result")))
        .padding(cx.theme.spacing.sm)
        .gap(cx.theme.spacing.xs)
        .child(value)
        .child(parts::small_button(
            Key::named("vm-regenerate"),
            "view-refresh",
            copy::VAULT_GEN_OTHER,
            true,
            cx,
        ))
        .child(parts::small_button(
            Key::named("vm-copy-generated"),
            "copy",
            copy::VAULT_COPY,
            gen.output.is_some(),
            cx,
        ));
    let mut body = parts::warnings(shown, cx);
    body.extend([
        parts::card("vm-result-card", vec![result], cx),
        parts::section("vm-options-title", copy::VAULT_GEN_OPTIONS, None, cx),
        options(gen.spec, cx),
    ]);
    out.push(parts::body(state, body, cx));
    out.push(parts::tabs(shown.screen, cx));
    out
}
