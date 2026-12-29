//! The menu's list: search, the folder and type filters, the frame's suggestions, favourites and everything else.

use celestina_app::{
    controls::{button, button_with_icon, select, text_field, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::ItemKind,
    menu::{ListShown, MenuClick, MenuShown, RowShown},
};

use super::{parts, Pick, State, SEARCH};

/// The rows of the three blocks, numbered through: the number is in each
/// button's key.
pub(super) fn rows(list: &ListShown) -> impl Iterator<Item = (usize, &RowShown)> {
    list.suggestions
        .iter()
        .chain(&list.favorites)
        .chain(&list.all)
        .enumerate()
}

fn k_open(i: usize) -> Key {
    Key::indexed("vm-open", i as u64)
}
fn k_copy(i: usize) -> Key {
    Key::indexed("vm-copy", i as u64)
}
fn k_fill(i: usize) -> Key {
    Key::indexed("vm-fill", i as u64)
}

pub(super) fn bindings(list: &ListShown, out: &mut Vec<(Key, MenuClick)>) {
    out.push((Key::named("vm-confirm"), MenuClick::Confirm));
    out.push((Key::named("vm-cancel-confirm"), MenuClick::CancelConfirm));
    out.push((Key::named("vm-new-empty"), MenuClick::New));
    for (i, row) in rows(list) {
        let id = row.id.clone();
        out.push((k_open(i), MenuClick::Open(id.clone())));
        out.push((k_copy(i), MenuClick::Copy(id.clone())));
        out.push((k_fill(i), MenuClick::Fill(id)));
    }
}

/// The line under a row's name.
pub(super) fn sub(row: &RowShown) -> &str {
    match (&row.user, row.kind) {
        (Some(user), _) if !user.is_empty() => user.as_str(),
        (_, ItemKind::Note) => copy::VAULT_SECURE_NOTE,
        (_, ItemKind::Identity) => copy::VAULT_IDENTITY,
        (_, ItemKind::SshKey) => copy::VAULT_SSH_KEY,
        _ => "",
    }
}

fn row(
    state: &State,
    i: usize,
    shown: &RowShown,
    fill: bool,
    managed: bool,
    cx: &ViewCx<'_>,
) -> View {
    let mut actions = Vec::new();
    if fill && shown.fillable {
        actions.push(
            button(k_fill(i), copy::VAULT_FILL, ButtonKind::Normal, true, cx)
                .height(crate::kit::BUTTON),
        );
    }
    actions.push(parts::small_button(
        k_copy(i),
        "copy",
        copy::VAULT_COPY,
        true,
        cx,
    ));
    actions.push(parts::small_button(
        k_open(i),
        "chevron-right",
        copy::VAULT_OPEN,
        managed,
        cx,
    ));
    parts::item_row(
        Key::indexed("vm-row", i as u64),
        shown.kind,
        shown.name.as_str(),
        sub(shown),
        actions,
        state.icon(shown.icon.as_deref()),
        cx,
    )
}

fn filters(list: &ListShown, cx: &ViewCx<'_>) -> View {
    let folder = match &list.folder {
        None => copy::VAULT_FOLDER,
        Some(None) => copy::VAULT_FOLDER_NONE,
        Some(Some(name)) => name.as_str(),
    };
    let kind = list.kind.map_or(copy::VAULT_KIND, parts::kind_name);
    let chips = view::row(Key::named("vm-filters"))
        .gap(cx.theme.spacing.xs)
        .child(select(Pick::Folder.anchor(), folder, true, cx))
        .child(select(Pick::Kind.anchor(), kind, true, cx));
    parts::foot("vm-filters", chips)
}

/// Nothing to list: still reading, an empty vault or a search without match.
fn empty(list: &ListShown, shown: &MenuShown, cx: &ViewCx<'_>) -> View {
    let words = if shown.busy {
        copy::VAULT_READING.to_owned()
    } else if list.search.is_empty() {
        copy::VAULT_EMPTY.to_owned()
    } else {
        copy::vault_no_match(list.search.as_str())
    };
    let mut col = view::col(Key::named("vm-empty"))
        .padding(cx.theme.spacing.md)
        .gap(cx.theme.spacing.sm);
    col.style.align_items = taffy::AlignItems::CENTER;
    col = col.child(
        parts::text(
            Key::named("vm-empty-words"),
            &words,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        )
        .wrap(),
    );
    if !shown.busy && shown.writable {
        col = col.child(button_with_icon(
            Key::named("vm-new-empty"),
            "plus",
            copy::VAULT_NEW_ITEM,
            ButtonKind::Normal,
            true,
            cx,
        ));
    }
    col
}

pub(super) fn page(
    state: &State,
    shown: &MenuShown,
    list: &ListShown,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let actions = vec![
        button_with_icon(
            Key::named("vm-new"),
            "plus",
            copy::VAULT_NEW,
            ButtonKind::Main,
            shown.writable,
            cx,
        ),
        parts::small_button(
            Key::named("vm-sync"),
            "view-refresh",
            copy::VAULT_SYNC,
            true,
            cx,
        ),
        parts::small_button(
            Key::named("vm-lock"),
            "lock",
            copy::VAULT_LOCK_NOW,
            true,
            cx,
        ),
    ];
    let search = view::col(Key::named("vm-search-row")).child(text_field(
        Key::indexed("vm-input", SEARCH.0),
        SEARCH,
        copy::VAULT_SEARCH,
        None,
        true,
        cx,
    ));
    let mut out = vec![parts::head(false, copy::VAULT_TITLE, actions, cx)];
    // The question a fill asks takes the search's place, so that a short
    // window still shows rows.
    match &list.confirm {
        Some(line) => out.push(parts::confirm(line, cx)),
        None => {
            out.push(parts::foot("vm-search-row", search));
            out.push(filters(list, cx));
        }
    }

    let mut body = parts::warnings(shown, cx);
    if let Some(refusal) = &list.refusal {
        body.push(parts::note("vm-refusal", refusal, Role::TextFaint, cx));
    }
    let mut numbered = rows(list);
    let mut block = |key: &str, cards: &str, title: String, held: &[RowShown], fill: bool| {
        if held.is_empty() {
            return;
        }
        let drawn = numbered
            .by_ref()
            .take(held.len())
            .map(|(i, shown_row)| row(state, i, shown_row, fill, shown.managed, cx))
            .collect();
        body.push(parts::section(key, &title, Some(held.len()), cx));
        body.push(parts::card(cards, drawn, cx));
    };
    block(
        "vm-suggested",
        "vm-suggested-card",
        format!("{} {}", copy::VAULT_SUGGESTIONS, shown.site),
        &list.suggestions,
        true,
    );
    block(
        "vm-favorite",
        "vm-favorite-card",
        copy::VAULT_FAVORITES.to_owned(),
        &list.favorites,
        false,
    );
    block(
        "vm-all",
        "vm-all-card",
        copy::VAULT_ALL.to_owned(),
        &list.all,
        false,
    );
    if list.all.is_empty() {
        body.push(empty(list, shown, cx));
    }
    out.push(parts::body(state, body, cx));
    out.push(parts::tabs(shown.screen, cx));
    out
}
