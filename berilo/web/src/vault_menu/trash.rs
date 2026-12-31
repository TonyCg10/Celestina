//! The trash tab: its search and its rows with `"Restaurar"`. Nothing here deletes for good.

use celestina_app::{
    controls::{icon_button, icon_field, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::menu::{MenuClick, MenuShown, Tab, TrashShown};

use super::{list::sub, parts, State, SEARCH};

fn k_restore(i: usize) -> Key {
    Key::indexed("vm-restore", i as u64)
}

pub(super) fn bindings(trash: &TrashShown, out: &mut Vec<(Key, MenuClick)>) {
    for (i, row) in trash.rows.iter().enumerate() {
        out.push((k_restore(i), MenuClick::Restore(row.id.clone())));
    }
}

pub(super) fn page(
    state: &State,
    shown: &MenuShown,
    trash: &TrashShown,
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let search = view::col(Key::named("vm-search-row")).child(icon_field(
        Key::indexed("vm-input", SEARCH.0),
        SEARCH,
        "search",
        copy::VAULT_SEARCH_TRASH,
        true,
        cx,
    ));
    let mut out = vec![
        parts::head(true, copy::VAULT_TAB_TRASH, Vec::new(), cx),
        parts::foot("vm-search-row", search),
    ];
    out.extend(parts::notice(shown, cx));
    let rows: Vec<View> = trash
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let restore = icon_button(
                k_restore(i),
                "undo",
                Label::new(copy::VAULT_RESTORE),
                shown.writable,
                cx,
            );
            parts::item_row(
                Key::indexed("vm-row", i as u64),
                row.kind,
                row.name.as_str(),
                sub(row),
                vec![restore],
                state.icon(row.icon.as_deref()),
                cx,
            )
        })
        .collect();
    let mut body = parts::warnings(shown, cx);
    if rows.is_empty() {
        let words = if trash.search.is_empty() {
            copy::VAULT_TRASH_EMPTY.to_owned()
        } else {
            copy::vault_no_match(trash.search.as_str())
        };
        body.push(
            parts::text(
                Key::named("vm-empty-words"),
                &words,
                cx.theme.type_scale.row_secondary,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        );
    } else {
        body.push(parts::card("vm-trash-card", rows, cx));
    }
    body.push(parts::note(
        "vm-trash-note",
        copy::VAULT_TRASH_NOTE,
        Role::TextFaint,
        cx,
    ));
    out.push(parts::body(state, shown.screen, body, cx));
    out.push(parts::tabs(Tab::Trash, cx));
    out
}
