//! Permisos: what an uninstalled application left and the «Quitar» that removes it.

use calisto_client::{Action, FlatpakItem, PermissionItem};
use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, View};

use crate::{
    copy,
    widgets::{label, plate, style, LABEL_HEIGHT, TALL_ROW},
};

use super::{
    dialogs::{self, override_path},
    editor::{portal_rows, prow, Spec},
    list::broad_count,
    Change, Kind,
};

pub fn remove_key() -> Key {
    Key::named("barita-perm-leftover-remove")
}

/// The change that removes the override file and every portal permission of `app`.
pub fn change(
    app: &str,
    name: &str,
    item: Option<&FlatpakItem>,
    portal: &[&PermissionItem],
) -> Change {
    let mut actions = Vec::new();
    if item.is_some_and(|item| item.has_override) {
        actions.push(Action::FlatpakReset {
            app: app.to_owned(),
        });
    }
    actions.extend(
        portal_rows(portal)
            .into_iter()
            .map(|p| Action::PortalDelete {
                table: p.table,
                id: p.id,
                app: p.app,
            }),
    );
    // One `act` takes at most 64 actions; what is left shows again and goes
    // with the next removal.
    actions.truncate(calisto_client::MAX_ACTIONS);
    Change {
        actions,
        done: copy::permissions::leftover_done(name),
        name: name.to_owned(),
        what: name.to_owned(),
        kind: Kind::Other,
    }
}

/// The dialog the «Quitar» button opens.
pub fn dialog(
    app: &str,
    name: &str,
    item: Option<&FlatpakItem>,
    portal: &[&PermissionItem],
) -> dialogs::Dialog {
    let has_override = item.is_some_and(|item| item.has_override);
    dialogs::leftover(change(app, name, item, portal), app, has_override)
}

/// The body under the header: the file, the portal permissions and the removal row; how tall it is.
pub fn body(
    app: &str,
    item: Option<&FlatpakItem>,
    portal: &[&PermissionItem],
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (Vec<View>, f32) {
    let theme = cx.theme;
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut out = Vec::new();
    let mut total = 0.0;
    if let Some(item) = item.filter(|item| item.has_override) {
        let lead = view::icon(
            Key::named("barita-perm-leftover-file-icon"),
            "file-text",
            icon::SM,
        )
        .tint(Role::TextLo);
        let mut rows = vec![prow(
            Spec {
                id: 1,
                lead: Some(lead),
                title: &override_path(app),
                muted: false,
                chip: (broad_count(item) > 0).then_some(copy::permissions::BROAD_CHIP),
                sub: copy::permissions::LEFT_FILE_NOTE,
                note: None,
                trailing: Vec::new(),
                trail: 0.0,
            },
            inner,
            theme,
        )];
        let mut code = view::col(Key::named("barita-perm-leftover-raw"))
            .radius(theme.radius_md)
            .fill(Role::ControlFill)
            .padding(spacing::SM);
        let mut lines = 0;
        for (at, line) in item
            .raw
            .as_deref()
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .enumerate()
        {
            lines += 1;
            code = code.child(view::text(
                Key::indexed("barita-perm-leftover-line", at as u64),
                &celestina_app::table::cut_to_width(line, theme.type_scale.caption, inner),
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextLo,
                ),
            ));
        }
        out.push(label(
            Key::named("barita-perm-leftover-label"),
            copy::permissions::LEFT_FILE,
            cx,
        ));
        rows.push(code);
        out.push(plate(
            Key::named("barita-perm-leftover-file"),
            rows,
            width,
            cx,
        ));
        total += LABEL_HEIGHT
            + TALL_ROW
            + lines as f32 * theme.type_scale.caption * 1.45
            + 2.0 * spacing::SM
            + 2.0 * spacing::CARD_INSET
            + 2.0 * spacing::SM;
    }
    let rows = portal_rows(portal);
    if !rows.is_empty() {
        let views: Vec<View> = rows
            .iter()
            .enumerate()
            .map(|(at, p)| {
                let what = copy::permissions::portal_name(&p.table);
                prow(
                    Spec {
                        id: 100 + at as u64,
                        lead: None,
                        title: &what,
                        muted: false,
                        chip: None,
                        note: None,
                        sub: if p.on {
                            copy::permissions::ALLOWED
                        } else {
                            copy::permissions::DENIED
                        },
                        trailing: Vec::new(),
                        trail: 0.0,
                    },
                    inner,
                    theme,
                )
            })
            .collect();
        total += LABEL_HEIGHT
            + rows.len() as f32 * TALL_ROW
            + 2.0 * spacing::CARD_INSET
            + 2.0 * spacing::SM;
        out.push(label(
            Key::named("barita-perm-leftover-portal-label"),
            copy::permissions::LEFT_PORTAL,
            cx,
        ));
        out.push(plate(
            Key::named("barita-perm-leftover-portal"),
            views,
            width,
            cx,
        ));
    }
    let remove = button_with_icon(
        remove_key(),
        "user-trash",
        copy::permissions::REMOVE,
        ButtonKind::Destructive,
        enabled,
        cx,
    );
    let ask = prow(
        Spec {
            id: 200,
            lead: None,
            title: copy::permissions::LEFT_REMOVE,
            muted: false,
            chip: None,
            sub: copy::permissions::LEFT_REMOVE_NOTE,
            note: None,
            trailing: vec![remove],
            trail: 110.0,
        },
        inner,
        theme,
    );
    total += TALL_ROW + 2.0 * spacing::CARD_INSET + spacing::SM;
    out.push(plate(
        Key::named("barita-perm-leftover-ask"),
        vec![ask],
        width,
        cx,
    ));
    (out, total)
}
