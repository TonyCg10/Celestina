//! The generator page: password, phrase or user name, its options and the result.

use celestina_app::{
    controls::{icon_button, segment_key, slider, text_field, Label, SliderSpec},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::menu::{
    plus_address, GenMode, GenOption, GenShown, MenuClick, MenuShown, Tab,
};

use super::{gen_key, parts, State, MAIL};
use crate::kit::centred;

fn k_modes() -> Key {
    Key::named("vm-modes")
}

fn k_user() -> Key {
    Key::named("vm-user-kind")
}

pub(super) fn k_length() -> Key {
    Key::named("vm-length")
}

/// The modes behind the segments, `user` standing for both user names.
const MODES: [GenMode; 3] = [GenMode::Password, GenMode::Phrase, GenMode::UserWords];
const USERS: [GenMode; 2] = [GenMode::UserWords, GenMode::UserPlus];

fn segment_of(mode: GenMode) -> usize {
    match mode {
        GenMode::Password => 0,
        GenMode::Phrase => 1,
        GenMode::UserWords | GenMode::UserPlus => 2,
    }
}

/// The shortest and longest the slider of `mode` asks for; `None`: it has
/// no length.
pub(super) fn lengths(mode: GenMode) -> Option<(u8, u8)> {
    match mode {
        GenMode::Password => Some((8, 128)),
        GenMode::Phrase => Some((3, 12)),
        GenMode::UserWords | GenMode::UserPlus => None,
    }
}

/// The switches of the mode on show: label, whether on and whether `rbw`
/// would heed it. One it would not heed shows off.
fn switches(gen: &GenShown) -> Vec<(GenOption, &'static str, bool, bool)> {
    let spec = gen.spec;
    match gen.mode {
        GenMode::Password => vec![
            (
                GenOption::Symbols,
                copy::VAULT_GEN_SYMBOLS,
                spec.symbols && !spec.digits_only && !spec.nonconfusable,
                !spec.digits_only && !spec.nonconfusable,
            ),
            (
                GenOption::DigitsOnly,
                copy::VAULT_GEN_DIGITS,
                spec.digits_only,
                true,
            ),
            (
                GenOption::Nonconfusable,
                copy::VAULT_GEN_NONCONFUSABLE,
                spec.nonconfusable && !spec.digits_only,
                !spec.digits_only,
            ),
        ],
        GenMode::UserWords => vec![
            (
                GenOption::UserNumber,
                copy::VAULT_GEN_NUMBER,
                gen.number,
                true,
            ),
            (
                GenOption::UserCapital,
                copy::VAULT_GEN_CAPITAL,
                gen.capital,
                true,
            ),
        ],
        GenMode::Phrase | GenMode::UserPlus => Vec::new(),
    }
}

pub(super) fn bindings(gen: &GenShown, out: &mut Vec<(Key, MenuClick)>) {
    // A segment asks only when it is not the one on show.
    for (i, mode) in MODES.into_iter().enumerate() {
        if i != segment_of(gen.mode) {
            out.push((segment_key(&k_modes(), i), MenuClick::GenMode(mode)));
        }
    }
    if USERS.contains(&gen.mode) {
        for (i, mode) in USERS.into_iter().enumerate() {
            if mode != gen.mode {
                out.push((segment_key(&k_user(), i), MenuClick::GenMode(mode)));
            }
        }
    }
    for (option, _, _, heeded) in switches(gen) {
        if heeded {
            out.push((gen_key(option), MenuClick::Gen(option)));
        }
    }
    out.push((Key::named("vm-regenerate"), MenuClick::Regenerate));
    out.push((Key::named("vm-copy-generated"), MenuClick::CopyGenerated));
}

/// The length's label and value over its slider and the slider's two ends.
fn length(gen: &GenShown, low: u8, high: u8, cx: &ViewCx<'_>) -> View {
    let label = if gen.spec.words {
        copy::VAULT_GEN_WORDS
    } else {
        copy::VAULT_GEN_LENGTH
    };
    let body = cx.theme.type_scale.body;
    let small = cx.theme.type_scale.mini;
    let number = |key: &str, value: u8| {
        parts::text(
            Key::named(key),
            &value.to_string(),
            small,
            Weight::Regular,
            Role::TextFaint,
        )
    };
    let head = centred(view::row(Key::named("vm-length-head")))
        .child(
            parts::text(
                Key::named("vm-length-label"),
                label,
                body,
                Weight::Regular,
                Role::TextHi,
            )
            .grow(),
        )
        .child(parts::text(
            Key::named("vm-length-value"),
            &gen.spec.len.to_string(),
            body,
            Weight::Semibold,
            Role::TextHi,
        ));
    let spec = SliderSpec {
        level: gen.spec.len.saturating_sub(low),
        max: high - low,
        mark: None,
        glyph: None,
        muted: None,
    };
    let ends = view::row(Key::named("vm-length-ends"))
        .child(number("vm-length-low", low).grow())
        .child(number("vm-length-high", high));
    view::col(Key::named("vm-length-row"))
        .gap(cx.theme.spacing.xs)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.xs)
        .child(head)
        .child(slider(k_length(), &spec, true, cx))
        .child(ends)
}

/// The plates under the result: what the mode on show can be told.
fn options(gen: &GenShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    if USERS.contains(&gen.mode) {
        let kind = parts::modes(
            k_user(),
            &[copy::VAULT_GEN_WORDS, copy::VAULT_GEN_PLUS],
            usize::from(gen.mode == GenMode::UserPlus),
            cx,
        );
        out.push(parts::section(
            "vm-kind-section",
            copy::VAULT_GEN_KIND,
            None,
            vec![parts::inset(Key::named("vm-kind-row"), kind, cx)],
            cx,
        ));
    }
    if gen.mode == GenMode::UserPlus {
        let field = text_field(Key::indexed("vm-input", MAIL.0), MAIL, "", None, true, cx);
        out.push(parts::section(
            "vm-mail-section",
            copy::VAULT_GEN_MAIL,
            None,
            vec![parts::inset(Key::named("vm-mail-row"), field, cx)],
            cx,
        ));
        return out;
    }
    let mut rows = Vec::new();
    if let Some((low, high)) = lengths(gen.mode) {
        rows.push(length(gen, low, high, cx));
    }
    for (option, label, on, heeded) in switches(gen) {
        rows.push(parts::switch_row(gen_key(option), label, on, heeded, cx));
    }
    out.push(parts::section(
        "vm-options-section",
        copy::VAULT_GEN_OPTIONS,
        None,
        rows,
        cx,
    ));
    out
}

pub(super) fn page(state: &State, shown: &MenuShown, gen: &GenShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = vec![parts::head(
        false,
        copy::VAULT_TAB_GENERATOR,
        Vec::new(),
        cx,
    )];
    out.push(parts::modes(
        k_modes(),
        &[
            copy::VAULT_GEN_PASSWORD,
            copy::VAULT_GEN_PHRASE,
            copy::VAULT_GEN_USER,
        ],
        segment_of(gen.mode),
        cx,
    ));
    out.extend(parts::notice(shown, cx));
    let no_mail = gen.mode == GenMode::UserPlus && plus_address(gen.mail.as_str(), "x").is_none();
    let words = match &gen.output {
        Some(output) => output.as_str(),
        None if gen.hidden => copy::VAULT_SHARING,
        None if no_mail => copy::VAULT_GEN_MAIL_BAD,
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
        .child(icon_button(
            Key::named("vm-regenerate"),
            "view-refresh",
            Label::new(copy::VAULT_GEN_OTHER),
            true,
            cx,
        ))
        .child(icon_button(
            Key::named("vm-copy-generated"),
            "copy",
            Label::new(copy::VAULT_COPY),
            gen.output.is_some(),
            cx,
        ));
    let mut body = parts::warnings(shown, cx);
    body.push(parts::card("vm-result-card", vec![result], cx));
    body.extend(options(gen, cx));
    out.push(parts::body(state, shown.screen, body, cx));
    out.push(parts::tabs(Tab::Generator, cx));
    out
}
