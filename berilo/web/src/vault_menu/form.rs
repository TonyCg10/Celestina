//! The create and edit form: every field of the type, the masked ones over
//! `crate::secret_field`, addresses, custom fields, folder, notes and the
//! generator inline.

use celestina_app::{
    controls::{button, button_with_icon, text_field, ButtonKind},
    Key, ViewCx,
};
use celestina_app_pieces::text_area;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::{Field, ItemKind},
    menu::{FormField, FormFieldShown, FormShown, MenuClick, MenuShown},
};

use super::{
    detail::field_name, field_id, generator, input_key, parts, Pick, State, NOTES, NOTES_HEIGHT,
};
use crate::kit::centred;

const TYPES: [ItemKind; 4] = [
    ItemKind::Login,
    ItemKind::Note,
    ItemKind::Card,
    ItemKind::Identity,
];

fn k_type(i: usize) -> Key {
    Key::indexed("vm-type", i as u64)
}
fn k_eye(field: FormField) -> Key {
    Key::indexed("vm-eye", field_id(field).0)
}
fn k_uri_remove(i: usize) -> Key {
    Key::indexed("vm-uri-remove", i as u64)
}
fn k_custom_remove(i: usize) -> Key {
    Key::indexed("vm-custom-remove", i as u64)
}
fn k_custom_hidden(i: usize) -> Key {
    Key::indexed("vm-custom-hidden", i as u64)
}

/// A field whose value is read and sent masked.
fn secret_of(shown: &FormFieldShown, hidden: bool) -> bool {
    match shown.field {
        FormField::Field(f) => super::is_secret(f),
        _ => hidden,
    }
}

pub(super) fn bindings(form: &FormShown, out: &mut Vec<(Key, MenuClick)>) {
    for (i, kind) in TYPES.into_iter().enumerate() {
        out.push((k_type(i), MenuClick::Type(kind)));
    }
    let custom = form.custom.iter().map(|c| (&c.value, c.hidden));
    for (input, hidden) in form.fields.iter().map(|f| (f, false)).chain(custom) {
        // Notes are masked for a shared screen only.
        if secret_of(input, hidden) || input.masked {
            let field = input.field;
            let click = if input.masked {
                MenuClick::RevealField(field)
            } else {
                MenuClick::HideField(field)
            };
            out.push((k_eye(field), click));
        }
    }
    for i in 0..form.uris.len() {
        out.push((k_uri_remove(i), MenuClick::RemoveUri(i)));
    }
    for i in 0..form.custom.len() {
        out.push((k_custom_remove(i), MenuClick::RemoveCustom(i)));
        out.push((k_custom_hidden(i), MenuClick::ToggleHidden(i)));
    }
    generator::switch_bindings(out);
    for (key, click) in [
        ("vm-generate", MenuClick::Generate),
        ("vm-uri-add", MenuClick::AddUri),
        ("vm-take", MenuClick::TakeFromPage),
        ("vm-custom-add", MenuClick::AddCustom(false)),
        ("vm-custom-add-hidden", MenuClick::AddCustom(true)),
        ("vm-favorite", MenuClick::ToggleFavorite),
        ("vm-cancel", MenuClick::Back),
        ("vm-save", MenuClick::Save),
    ] {
        out.push((Key::named(key), click));
    }
}

fn label(key: &str, s: &str, cx: &ViewCx<'_>) -> View {
    parts::text(
        Key::named(key),
        s,
        cx.theme.type_scale.caption,
        Weight::Regular,
        Role::TextHi,
    )
}

/// A label over a field and the buttons beside it.
fn labelled(key: &str, name: &str, input: View, buttons: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut grown = view::col(Key::named("vm-field-input")).grow().child(input);
    grown.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let line = centred(view::row(Key::named("vm-field-line")))
        .gap(cx.theme.spacing.xs)
        .child(grown)
        .children(buttons);
    let mut col = view::col(Key::named(key)).gap(cx.theme.spacing.xs);
    if !name.is_empty() {
        col = col.child(label("vm-field-label", name, cx));
    }
    col.child(line)
}

fn plain_input(field: FormField, placeholder: &str, cx: &ViewCx<'_>) -> View {
    text_field(
        input_key(field),
        field_id(field),
        placeholder,
        None,
        true,
        cx,
    )
}

fn eye(shown: &FormFieldShown, cx: &ViewCx<'_>) -> View {
    let (icon, name) = if shown.masked {
        ("eye", copy::VAULT_SHOW)
    } else {
        ("eye-off", copy::VAULT_HIDE)
    };
    parts::small_button(k_eye(shown.field), icon, name, true, cx)
}

/// The masked input and its `"Mostrar"`; one too long to edit stays dots.
fn secret_input(state: &State, shown: &FormFieldShown, cx: &ViewCx<'_>) -> (View, Vec<View>) {
    let Some(input) = state.secret(shown.field) else {
        let words = label("vm-not-editable", copy::VAULT_NOT_EDITABLE, cx);
        return (words, Vec::new());
    };
    let revealed = (!shown.masked).then(|| shown.value.as_str());
    let field = crate::secret_field::view(input, revealed, cx);
    (field, vec![eye(shown, cx)])
}

fn value_field(state: &State, shown: &FormFieldShown, form: &FormShown, cx: &ViewCx<'_>) -> View {
    let FormField::Field(field) = shown.field else {
        return view::col(Key::named("vm-no-field"));
    };
    let key = format!("vm-field-{}", field_id(shown.field).0);
    let name = match field {
        Field::Totp => copy::VAULT_F_TOTP_SEED,
        other => field_name(other),
    };
    let (input, mut buttons) = if super::is_secret(field) {
        secret_input(state, shown, cx)
    } else {
        (plain_input(shown.field, "", cx), Vec::new())
    };
    let generates = field == Field::Password && form.kind == ItemKind::Login;
    if generates {
        buttons.push(parts::small_button(
            Key::named("vm-generate"),
            "view-refresh",
            copy::VAULT_GEN_OTHER,
            true,
            cx,
        ));
    }
    let row = labelled(&key, name, input, buttons, cx);
    if generates {
        view::col(Key::named("vm-password"))
            .gap(cx.theme.spacing.xs)
            .child(row)
            .child(generator::options(form.spec, cx))
    } else {
        row
    }
}

fn addresses(form: &FormShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out: Vec<View> = (0..form.uris.len())
        .map(|i| {
            let remove = parts::small_button(
                k_uri_remove(i),
                "x",
                copy::VAULT_REMOVE,
                form.uris.len() > 1,
                cx,
            );
            labelled(
                &format!("vm-site-{i}"),
                copy::VAULT_F_SITE,
                plain_input(FormField::Uri(i), "", cx),
                vec![remove],
                cx,
            )
        })
        .collect();
    let actions = view::row(Key::named("vm-site-actions"))
        .gap(cx.theme.spacing.xs)
        .wrap_items()
        .child(button(
            Key::named("vm-take"),
            copy::VAULT_TAKE_PAGE,
            ButtonKind::Normal,
            form.can_take_from_page,
            cx,
        ))
        .child(button_with_icon(
            Key::named("vm-uri-add"),
            "plus",
            copy::VAULT_ADD_SITE,
            ButtonKind::Normal,
            true,
            cx,
        ));
    out.push(actions);
    out
}

fn custom_fields(state: &State, form: &FormShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    if !form.custom.is_empty() {
        out.push(parts::section(
            "vm-custom",
            copy::VAULT_SECTION_CUSTOM,
            None,
            cx,
        ));
    }
    for (i, custom) in form.custom.iter().enumerate() {
        let name = labelled(
            "vm-custom-name",
            copy::VAULT_FIELD_NAME,
            plain_input(FormField::CustomName(i), "", cx),
            vec![parts::small_button(
                k_custom_remove(i),
                "x",
                copy::VAULT_REMOVE,
                true,
                cx,
            )],
            cx,
        );
        let (input, buttons) = if custom.hidden {
            secret_input(state, &custom.value, cx)
        } else {
            (plain_input(custom.value.field, "", cx), Vec::new())
        };
        let hidden = parts::chip(
            k_custom_hidden(i),
            copy::VAULT_FIELD_HIDDEN,
            custom.hidden,
            cx,
        );
        let value = labelled(
            "vm-custom-value",
            copy::VAULT_FIELD_VALUE,
            input,
            buttons.into_iter().chain([hidden]).collect(),
            cx,
        );
        out.push(
            view::col(Key::indexed("vm-custom-row", i as u64))
                .gap(cx.theme.spacing.xs)
                .child(name)
                .child(value),
        );
    }
    let actions = view::row(Key::named("vm-custom-actions"))
        .gap(cx.theme.spacing.xs)
        .wrap_items()
        .child(button_with_icon(
            Key::named("vm-custom-add"),
            "plus",
            copy::VAULT_ADD_FIELD,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(button_with_icon(
            Key::named("vm-custom-add-hidden"),
            "plus",
            copy::VAULT_ADD_HIDDEN,
            ButtonKind::Normal,
            true,
            cx,
        ));
    out.push(actions);
    out
}

fn fields(state: &State, form: &FormShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    if form.id.is_none() {
        let types = TYPES
            .into_iter()
            .enumerate()
            .map(|(i, kind)| parts::chip(k_type(i), parts::kind_name(kind), form.kind == kind, cx));
        out.push(
            view::row(Key::named("vm-types"))
                .gap(cx.theme.spacing.xs)
                .wrap_items()
                .children(types),
        );
    }
    let notes = |f: &FormFieldShown| f.field == FormField::Field(Field::Notes);
    for input in form.fields.iter().filter(|f| !notes(f)) {
        out.push(value_field(state, input, form, cx));
    }
    if form.kind == ItemKind::Login {
        out.extend(addresses(form, cx));
    }
    let pick = parts::small_button(
        Pick::FormFolder.anchor(),
        "chevron-down",
        copy::VAULT_FOLDER_PICK,
        !form.folders.is_empty(),
        cx,
    );
    out.push(labelled(
        "vm-folder-field",
        copy::VAULT_F_FOLDER,
        plain_input(FormField::Folder, copy::VAULT_FOLDER_NONE, cx),
        vec![pick],
        cx,
    ));
    out.extend(custom_fields(state, form, cx));
    if let Some(shown) = form.fields.iter().find(|f| notes(f)) {
        let (input, buttons) = if shown.masked {
            let dots = label("vm-notes-mask", copy::VAULT_MASK, cx);
            (dots, vec![eye(shown, cx)])
        } else {
            let key = input_key(shown.field);
            (text_area(key, NOTES, NOTES_HEIGHT, cx), Vec::new())
        };
        out.push(labelled(
            "vm-notes-field",
            copy::VAULT_F_NOTES,
            input,
            buttons,
            cx,
        ));
    }
    let (icon, name) = if form.favorite {
        ("star", copy::VAULT_FAVOURITE_REMOVE)
    } else {
        ("star-outline", copy::VAULT_FAVOURITE_ADD)
    };
    out.push(
        view::row(Key::named("vm-favorite-row")).child(button_with_icon(
            Key::named("vm-favorite"),
            icon,
            name,
            ButtonKind::Normal,
            true,
            cx,
        )),
    );
    out
}

pub(super) fn page(
    state: &State,
    shown: &MenuShown,
    form: &FormShown,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let title = if form.id.is_none() {
        copy::VAULT_NEW_TITLE
    } else {
        copy::VAULT_EDIT_TITLE
    };
    let mut out = vec![parts::head(true, title, Vec::new(), cx)];
    let mut body = parts::warnings(shown, cx);
    if form.loading {
        body.push(label("vm-loading", copy::VAULT_READING, cx));
    } else {
        body.extend(fields(state, form, cx));
    }
    out.push(parts::body(state, body, cx));
    if let Some((title, line)) = form.error {
        let col = view::col(Key::named("vm-error"))
            .gap(cx.theme.spacing.xs)
            .child(parts::note("vm-error-title", title, Role::Danger, cx))
            .child(parts::note("vm-error-line", line, Role::TextHi, cx));
        out.push(parts::foot("vm-error", col));
    }
    out.push(parts::line("vm-rule"));
    let save = if form.error.is_some() && !form.unconfirmed {
        copy::VAULT_RETRY
    } else {
        copy::VAULT_SAVE
    };
    let actions = centred(view::row(Key::named("vm-actions")))
        .gap(cx.theme.spacing.sm)
        .child(view::row(Key::named("vm-actions-gap")).grow())
        .child(button(
            Key::named("vm-cancel"),
            copy::VAULT_CANCEL,
            ButtonKind::Cancel,
            !form.saving,
            cx,
        ))
        .child(button(
            Key::named("vm-save"),
            save,
            ButtonKind::Main,
            shown.writable && !form.loading && !form.saving,
            cx,
        ));
    out.push(parts::foot("vm-actions", actions));
    out
}
