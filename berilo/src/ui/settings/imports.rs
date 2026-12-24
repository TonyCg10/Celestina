//! Ajustes > Importar: the browsers that can be brought in again.

use berilo_core::import::Browser;
use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{group, info_row};
use crate::{
    copy,
    ui::{text_style, Effect},
};

fn k_again(i: usize) -> Key {
    Key::indexed("settings-import-again", i as u64)
}

const SOURCES: [(Browser, &str, &str); 2] = [
    (Browser::Zen, copy::IMPORT_ROW_ZEN, "monitor"),
    (Browser::Floorp, copy::IMPORT_ROW_FLOORP, "go-home"),
];

pub fn view(cx: &ViewCx<'_>) -> View {
    let rows = SOURCES
        .iter()
        .enumerate()
        .map(|(i, (_, name, icon))| {
            info_row(
                &format!("settings-import-row-{i}"),
                Some(*icon),
                name,
                None,
                Role::TextHi,
                vec![button_with_icon(
                    k_again(i),
                    "rotate-cw",
                    copy::SET_IMPORT_AGAIN,
                    ButtonKind::Normal,
                    true,
                    cx,
                )],
                cx,
            )
        })
        .collect();
    view::col(Key::named("settings-import"))
        .gap(12.0)
        .child(group(
            "settings-group-import",
            copy::SET_IMPORT_GROUP,
            rows,
            cx,
        ))
        .child(
            view::text(
                Key::named("settings-import-note"),
                copy::SET_IMPORT_NOTE,
                text_style(
                    cx.theme.type_scale.caption,
                    Weight::Regular,
                    Role::TextFaint,
                ),
            )
            .max_width(640.0),
        )
}

pub(super) fn click(key: Key) -> Option<Vec<Effect>> {
    SOURCES
        .iter()
        .enumerate()
        .find(|(i, _)| key == k_again(*i))
        .map(|(_, (browser, _, _))| vec![Effect::ImportRun(vec![*browser])])
}
