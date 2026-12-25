//! Permisos: the screen-sharing sessions the portal remembers and «Olvidar todos».

use calisto_client::{Action, PermissionItem};
use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, spacing};
use celestina_ui::{view, Key, View};

use crate::{
    copy,
    widgets::{hint, id_of, note_height, plate, style, TALL_ROW},
};

use super::{
    dialogs,
    editor::{forget, portal_rows, prow, PortalRow, Spec},
    Change, Kind,
};

/// The sessions listed before the line that counts the rest.
const SHOWN: usize = 8;

pub fn forget_all_key() -> Key {
    Key::named("barita-perm-scast-all")
}

fn forget_key(row: &PortalRow) -> Key {
    Key::indexed("barita-perm-scast-forget", id_of(&row.id))
}

fn actions(rows: &[PortalRow]) -> Vec<Action> {
    rows.iter()
        .take(calisto_client::MAX_ACTIONS)
        .map(|p| Action::PortalDelete {
            table: p.table.clone(),
            id: p.id.clone(),
            app: p.app.clone(),
        })
        .collect()
}

/// The change that forgets every session: one `act`, so one undo.
pub fn change_all(sessions: &[&PermissionItem]) -> Change {
    let rows = portal_rows(sessions);
    // One `act` takes at most 64 actions: the notice counts what it forgot.
    let actions = actions(&rows);
    Change {
        done: copy::permissions::forgot_all(actions.len()),
        actions,
        name: copy::permissions::SCREENCAST.to_owned(),
        what: copy::permissions::SCREENCAST.to_owned(),
        kind: Kind::Other,
    }
}

pub fn dialog(sessions: &[&PermissionItem]) -> dialogs::Dialog {
    let change = change_all(sessions);
    let count = change.actions.len();
    dialogs::forget_all(change, count)
}

/// What a click on a session's «Olvidar» asks for.
pub fn change_for(key: Key, sessions: &[&PermissionItem]) -> Option<Change> {
    portal_rows(sessions)
        .into_iter()
        .find(|row| forget_key(row) == key)
        .map(|row| forget(&row, copy::permissions::SCREENCAST))
}

/// The «Olvidar todos» button of the header.
pub fn forget_all_button(enabled: bool, cx: &ViewCx<'_>) -> View {
    button_with_icon(
        forget_all_key(),
        "x",
        copy::permissions::FORGET_ALL,
        ButtonKind::Destructive,
        enabled,
        cx,
    )
}

/// The sessions, the count of the rest and the note; how tall they are.
pub fn body(
    sessions: &[&PermissionItem],
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (Vec<View>, f32) {
    let theme = cx.theme;
    let inner = width - 2.0 * spacing::CARD_INSET;
    let rows = portal_rows(sessions);
    let mut views: Vec<View> = rows
        .iter()
        .take(SHOWN)
        .map(|row| {
            let lead = view::icon(
                Key::indexed("barita-perm-scast-lead", id_of(&row.id)),
                "monitor",
                icon::SM,
            )
            .tint(Role::TextLo);
            prow(
                Spec {
                    id: id_of(&row.id),
                    lead: Some(lead),
                    title: copy::permissions::SESSION,
                    muted: false,
                    chip: None,
                    sub: &row.id,
                    note: None,
                    trailing: vec![icon_button(
                        forget_key(row),
                        "x",
                        Label::new(copy::permissions::FORGET),
                        enabled,
                        cx,
                    )],
                    trail: control::ICON_BUTTON_SIZE,
                },
                inner,
                theme,
            )
        })
        .collect();
    let mut total = views.len() as f32 * TALL_ROW + 2.0 * spacing::CARD_INSET + spacing::SM;
    if rows.len() > SHOWN {
        views.push(
            view::row(Key::named("barita-perm-scast-more"))
                .padding_xy(spacing::MD, spacing::SM)
                .child(view::text(
                    Key::named("barita-perm-scast-more-text"),
                    &copy::permissions::more(rows.len() - SHOWN),
                    style(
                        theme.type_scale.caption,
                        Weight::Regular,
                        true,
                        Role::TextFaint,
                    ),
                )),
        );
        total += spacing::ROW_HEIGHT;
    }
    let note = hint(
        Key::named("barita-perm-scast-hint"),
        "info",
        copy::permissions::SCREENCAST_HINT,
        width,
        theme,
    );
    total += note_height(copy::permissions::SCREENCAST_HINT, width, theme) + spacing::SM;
    (
        vec![
            plate(Key::named("barita-perm-scast-card"), views, width, cx),
            note,
        ],
        total,
    )
}
