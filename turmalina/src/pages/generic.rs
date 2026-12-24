//! Board 7: a device with no driver shows what the system knows of it,
//! three facts.

use celestina_app::{controls::card, ViewCx};
use celestina_paint::Role;
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use turmalina_core::{Capability, Device};

use crate::{copy, look, page};

/// The key of the plate.
pub fn plate_key() -> Key {
    Key::named("turmalina-no-driver")
}

/// The one plate: the notice, then maker, connection and identifier.
pub fn body(device: &Device, cx: &ViewCx<'_>) -> Vec<View> {
    let (maker, detail) = device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Info { maker, detail } => Some((maker.clone(), detail.clone())),
            _ => None,
        })
        .unwrap_or_default();
    let unknown = || copy::UNKNOWN.to_owned();
    let facts = [
        (copy::FACT_MAKER, maker.unwrap_or_else(unknown)),
        (copy::FACT_CONNECTION, page::via(device)),
        (
            copy::FACT_IDENTIFIER,
            detail.unwrap_or_else(|| device.id.to_string()),
        ),
    ];
    let scale = &cx.theme.type_scale;
    let notice = look::middle(
        view::row(Key::named("turmalina-no-driver-notice"))
            .gap(spacing::MD)
            .child(
                view::icon(
                    Key::named("turmalina-no-driver-icon"),
                    "info",
                    page::HEAD_ICON,
                )
                .tint(Role::TextLo),
            )
            .child(
                look::static_row(
                    "turmalina-no-driver-note",
                    0,
                    copy::NO_DRIVER_TITLE,
                    copy::NO_DRIVER_DETAIL,
                    None,
                    cx,
                )
                .grow(),
            )
            .padding_xy(spacing::SM, 0.0),
    );
    let mut children = vec![notice, divider()];
    for (index, (name, value)) in facts.iter().enumerate() {
        children.push(look::static_row(
            "turmalina-fact",
            index as u64,
            name,
            "",
            Some(look::text(
                Key::indexed("turmalina-fact-value", index as u64),
                value,
                scale.body,
                celestina_paint::Weight::Regular,
                Role::TextLo,
            )),
            cx,
        ));
    }
    vec![card(plate_key(), children, cx)]
}

/// A hairline between a plate's rows.
pub fn divider() -> View {
    view::col(Key::named("turmalina-divider"))
        .height(1.0)
        .fill(Role::HairlineCard)
}
