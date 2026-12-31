//! One item on show: its values by section, `"Mostrar"` and `"Copiar"` on the secret ones, the star and the actions.

use celestina_app::{
    controls::{
        button, button_with_icon, icon_button, row, tool_button, ButtonKind, Label, RowState,
    },
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::{Field, ItemKind},
    menu::{DetailShown, FieldShown, MenuClick, MenuShown, Slot},
};

use super::{parts, State};
use crate::kit::centred;

/// The fields, then the old passwords: the number is in the buttons' keys.
fn slots(detail: &DetailShown) -> impl Iterator<Item = (usize, &FieldShown)> {
    detail.fields.iter().chain(&detail.history).enumerate()
}

fn k_reveal(i: usize) -> Key {
    Key::indexed("vm-reveal", i as u64)
}
fn k_copy(i: usize) -> Key {
    Key::indexed("vm-copy-value", i as u64)
}
fn k_uri(i: usize) -> Key {
    Key::indexed("vm-copy-uri", i as u64)
}

pub(super) fn bindings(detail: &DetailShown, out: &mut Vec<(Key, MenuClick)>) {
    out.push((Key::named("vm-star"), MenuClick::ToggleFavorite));
    if detail.confirm.is_some() {
        out.push((Key::named("vm-confirm"), MenuClick::Confirm));
        out.push((Key::named("vm-cancel-confirm"), MenuClick::CancelConfirm));
    } else {
        out.push((Key::named("vm-trash"), MenuClick::Trash));
        out.push((Key::named("vm-edit"), MenuClick::Edit));
        if detail.fillable {
            let click = MenuClick::Fill(detail.id.clone());
            out.push((Key::named("vm-fill-item"), click));
        }
    }
    let coded = |field: &FieldShown| field.slot == Slot::Field(Field::Totp);
    if detail.code_fill && detail.fields.iter().any(coded) {
        let click = MenuClick::FillCode(detail.id.clone());
        out.push((Key::named("vm-fill-code"), click));
    }
    for (i, field) in slots(detail) {
        let slot = field.slot;
        if field.secret {
            // A value on show is hidden by the same button.
            let click = if field.value.is_some() {
                MenuClick::Hide(slot)
            } else {
                MenuClick::Reveal(slot)
            };
            out.push((k_reveal(i), click));
        }
        out.push((k_copy(i), MenuClick::CopyValue(slot)));
    }
    for i in 0..detail.uris.len() {
        out.push((k_uri(i), MenuClick::CopyUri(i)));
    }
}

pub(super) fn field_name(field: Field) -> &'static str {
    use Field as F;
    match field {
        F::Name => copy::VAULT_F_NAME,
        F::Notes => copy::VAULT_F_NOTES,
        F::Username => copy::VAULT_F_USER,
        F::Password => copy::VAULT_F_PASSWORD,
        F::Totp => copy::VAULT_F_TOTP,
        F::Uris => copy::VAULT_F_SITE,
        F::CardholderName => copy::VAULT_F_HOLDER,
        F::Number => copy::VAULT_F_NUMBER,
        F::Brand => copy::VAULT_F_BRAND,
        F::ExpMonth => copy::VAULT_F_MONTH,
        F::ExpYear => copy::VAULT_F_YEAR,
        F::Code => copy::VAULT_F_CODE,
        F::Title => copy::VAULT_F_TITLE,
        F::FirstName => copy::VAULT_F_FIRST_NAME,
        F::MiddleName => copy::VAULT_F_MIDDLE_NAME,
        F::LastName => copy::VAULT_F_LAST_NAME,
        F::Address1 => copy::VAULT_F_ADDRESS1,
        F::Address2 => copy::VAULT_F_ADDRESS2,
        F::Address3 => copy::VAULT_F_ADDRESS3,
        F::City => copy::VAULT_F_CITY,
        F::State => copy::VAULT_F_STATE,
        F::PostalCode => copy::VAULT_F_POSTAL,
        F::Country => copy::VAULT_F_COUNTRY,
        F::Company => copy::VAULT_F_COMPANY,
        F::Phone => copy::VAULT_F_PHONE,
        F::Email => copy::VAULT_F_EMAIL,
        F::Ssn => copy::VAULT_F_SSN,
        F::PassportNumber => copy::VAULT_F_PASSPORT,
        F::LicenseNumber => copy::VAULT_F_LICENSE,
        F::PrivateKey => copy::VAULT_F_PRIVATE_KEY,
        F::PublicKey => copy::VAULT_F_PUBLIC_KEY,
        F::Fingerprint => copy::VAULT_F_FINGERPRINT,
        F::Custom(_) => copy::VAULT_FIELD_VALUE,
    }
}

/// `"482 913 · 18 s"`.
fn code(value: &str, left: Option<u64>) -> String {
    let half = value.len() / 2;
    let split = match (value.get(..half), value.get(half..)) {
        (Some(a), Some(b)) if !a.is_empty() => format!("{a} {b}"),
        _ => value.to_owned(),
    };
    match left {
        Some(left) => format!("{split} \u{b7} {left} s"),
        None => split,
    }
}

/// A label over its value, and the row's buttons.
fn value_row(key: Key, label: &str, value: &str, buttons: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut words = view::col(Key::named("vm-kv-words"))
        .grow()
        .gap(cx.theme.spacing.xs)
        .child(parts::elided(
            Key::named("vm-kv-label"),
            label,
            cx.theme.type_scale.caption,
            Weight::Regular,
            Role::TextFaint,
        ))
        .child(
            parts::text(
                Key::named("vm-kv-value"),
                value,
                cx.theme.type_scale.body,
                Weight::Regular,
                Role::TextHi,
            )
            .wrap()
            .min_width(0.0),
        );
    words.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let buttons = buttons.into_iter().map(|button| button.shrink(0.0));
    let children = std::iter::once(words).chain(buttons).collect();
    row(key, children, RowState::Static, cx).padding_xy(cx.theme.spacing.sm, cx.theme.spacing.xs)
}

fn field_row(
    i: usize,
    shown: &FieldShown,
    detail: &DetailShown,
    old: Option<usize>,
    cx: &ViewCx<'_>,
) -> View {
    let label = match (old, &shown.name, shown.slot) {
        (Some(n), ..) => copy::vault_old_password(n),
        (None, Some(name), _) => name.as_str().to_owned(),
        (None, None, Slot::Field(Field::Notes)) => copy::VAULT_F_NOTE.to_owned(),
        (None, None, Slot::Field(field)) => field_name(field).to_owned(),
        (None, None, Slot::History(_)) => String::new(),
    };
    let value = match &shown.value {
        Some(value) if shown.slot == Slot::Field(Field::Totp) => {
            code(value.as_str(), detail.totp_left)
        }
        Some(value) => value.as_str().to_owned(),
        None if shown.secret => copy::VAULT_MASK.to_owned(),
        None => "\u{2026}".to_owned(),
    };
    let mut buttons = Vec::new();
    if shown.secret {
        let (icon, name) = if shown.value.is_some() {
            ("eye-off", copy::VAULT_HIDE)
        } else {
            ("eye", copy::VAULT_SHOW)
        };
        buttons.push(icon_button(k_reveal(i), icon, Label::new(name), true, cx));
    }
    if shown.slot == Slot::Field(Field::Totp) && detail.code_fill {
        buttons.push(button(
            Key::named("vm-fill-code"),
            copy::VAULT_FILL_CODE,
            ButtonKind::Normal,
            true,
            cx,
        ));
    }
    buttons.push(icon_button(
        k_copy(i),
        "copy",
        Label::new(copy::VAULT_COPY),
        true,
        cx,
    ));
    value_row(Key::indexed("vm-kv", i as u64), &label, &value, buttons, cx)
}

fn title_of(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Login => copy::VAULT_VIEW_LOGIN,
        ItemKind::Note => copy::VAULT_VIEW_NOTE,
        ItemKind::Card => copy::VAULT_VIEW_CARD,
        ItemKind::Identity => copy::VAULT_VIEW_IDENTITY,
        ItemKind::SshKey => copy::VAULT_VIEW_SSH,
    }
}

/// Icon, name, folder and the star.
fn identity(detail: &DetailShown, writable: bool, cx: &ViewCx<'_>) -> View {
    let mut words = view::col(Key::named("vm-item-words"))
        .grow()
        .child(parts::elided(
            Key::named("vm-item-name"),
            detail.name.as_str(),
            cx.theme.type_scale.row_title,
            Weight::Semibold,
            Role::TextHi,
        ));
    if let Some(folder) = &detail.folder {
        words = words.child(parts::elided(
            Key::named("vm-item-folder"),
            folder.as_str(),
            cx.theme.type_scale.caption,
            Weight::Regular,
            Role::TextFaint,
        ));
    }
    words.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let (star, label) = if detail.favorite {
        ("star", copy::VAULT_FAVOURITE_REMOVE)
    } else {
        ("star-outline", copy::VAULT_FAVOURITE_ADD)
    };
    let row = centred(view::row(Key::named("vm-item")))
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(parts::icon_box(Key::named("vm-item-icon"), detail.kind))
        .child(words)
        .child(tool_button(
            Key::named("vm-star"),
            star,
            Label::new(label),
            true,
            writable,
            cx,
        ));
    parts::foot("vm-item", row)
}

fn sections(detail: &DetailShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    let mut block = |key: &str, title: &str, rows: Vec<View>| {
        if rows.is_empty() {
            return;
        }
        out.push(parts::section(key, title, None, rows, cx));
    };
    let pick = |keep: &dyn Fn(&FieldShown) -> bool| -> Vec<View> {
        slots(detail)
            .take(detail.fields.len())
            .filter(|(_, f)| keep(f))
            .map(|(i, f)| field_row(i, f, detail, None, cx))
            .collect()
    };
    let custom = |f: &FieldShown| matches!(f.slot, Slot::Field(Field::Custom(_)));
    let notes = |f: &FieldShown| f.slot == Slot::Field(Field::Notes);
    let first = match detail.kind {
        ItemKind::Login => copy::VAULT_SECTION_LOGIN,
        ItemKind::SshKey => copy::VAULT_SSH_KEY,
        _ => copy::VAULT_SECTION_DATA,
    };
    block("vm-values", first, pick(&|f| !custom(f) && !notes(f)));
    let uris = detail
        .uris
        .iter()
        .enumerate()
        .map(|(i, uri)| {
            let label = Label::new(copy::VAULT_COPY);
            let copy_uri = icon_button(k_uri(i), "copy", label, true, cx);
            value_row(
                Key::indexed("vm-uri", i as u64),
                copy::VAULT_F_SITE,
                uri.as_str(),
                vec![copy_uri],
                cx,
            )
        })
        .collect();
    block("vm-autofill", copy::VAULT_SECTION_AUTOFILL, uris);
    block("vm-notes", copy::VAULT_SECTION_NOTES, pick(&notes));
    block("vm-custom", copy::VAULT_SECTION_CUSTOM, pick(&custom));
    let old: Vec<View> = slots(detail)
        .skip(detail.fields.len())
        .enumerate()
        .map(|(n, (i, f))| field_row(i, f, detail, Some(n + 1), cx))
        .collect();
    let edited = copy::vault_edited(&detail.edited);
    if !edited.is_empty() || !old.is_empty() {
        let mut rows = Vec::new();
        if !edited.is_empty() {
            let line = parts::note("vm-edited", &edited, Role::TextFaint, cx);
            rows.push(parts::inset(Key::named("vm-edited-row"), line, cx));
        }
        if !old.is_empty() {
            let title = copy::vault_history(old.len());
            let line = parts::note("vm-old-title", &title, Role::TextFaint, cx);
            rows.push(parts::inset(Key::named("vm-old-row"), line, cx));
            rows.extend(old);
        }
        out.push(parts::section(
            "vm-history",
            copy::VAULT_SECTION_HISTORY,
            None,
            rows,
            cx,
        ));
    }
    out
}

fn actions(detail: &DetailShown, shown: &MenuShown, cx: &ViewCx<'_>) -> View {
    let mut row = centred(view::row(Key::named("vm-actions")))
        .gap(cx.theme.spacing.sm)
        .child(tool_button(
            Key::named("vm-trash"),
            "user-trash",
            Label::new(copy::VAULT_TO_TRASH),
            true,
            shown.writable,
            cx,
        ))
        .child(view::row(Key::named("vm-actions-gap")).grow())
        .child(button_with_icon(
            Key::named("vm-edit"),
            "pencil",
            copy::VAULT_EDIT,
            ButtonKind::Normal,
            detail.editable,
            cx,
        ));
    if detail.fillable {
        row = row.child(button(
            Key::named("vm-fill-item"),
            copy::VAULT_FILL,
            ButtonKind::Main,
            true,
            cx,
        ));
    }
    parts::foot("vm-actions", row)
}

pub(super) fn page(
    state: &State,
    shown: &MenuShown,
    detail: &DetailShown,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let mut out = vec![
        parts::head(true, title_of(detail.kind), Vec::new(), cx),
        identity(detail, shown.writable, cx),
    ];
    out.extend(parts::notice(shown, cx));
    let mut body = parts::warnings(shown, cx);
    body.extend(sections(detail, cx));
    if detail.kind == ItemKind::Login {
        if let Some(refusal) = &detail.refusal {
            body.push(parts::note("vm-refusal", refusal, Role::TextFaint, cx));
        }
    }
    out.push(parts::body(state, shown.screen, body, cx));
    // The question a fill asks takes the actions' place, so that a short
    // window still shows values.
    out.push(match &detail.confirm {
        Some(line) => parts::confirm(line, cx),
        None => actions(detail, shown, cx),
    });
    out
}
