//! Conexiones: the applications Calisto saw talk to the network, grouped and ordered, and their
//! rows in the list beside the detail.

use calisto_client::{AppKind, Area, ConnectionItem};
use celestina_app::{table::cut_to_width, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::widgets::tinted_chip;
use crate::{
    clock::parse_iso,
    copy,
    permissions::tile,
    source::{self, Env},
    widgets::{card_height, chip, chip_width, id_of, label, plate, style, LABEL_HEIGHT, TALL_ROW},
};

/// The key of the bucket of connections whose executable Calisto could not name exactly.
pub const UNRESOLVED: &str = "exe:unresolved";
/// The room the list takes at the left in a wide window: wider than Permisos' so that
/// «Programas sin nombre exacto» fits whole.
pub const WIDTH: f32 = 320.0;
const ROW: &str = "barita-conn-app";

/// Where an application stands in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Apps,
    Services,
    Unknown,
}

impl Group {
    fn title(self) -> &'static str {
        match self {
            Group::Apps => copy::connections::GROUP_APPS,
            Group::Services => copy::connections::GROUP_SERVICES,
            Group::Unknown => copy::connections::GROUP_NONE,
        }
    }
}

pub fn group_of(item: &ConnectionItem) -> Group {
    match item.app.kind {
        AppKind::Flatpak | AppKind::Desktop | AppKind::Profile => Group::Apps,
        AppKind::Unit => Group::Services,
        _ => Group::Unknown,
    }
}

/// What the person reads as the application's name.
pub fn name_of(item: &ConnectionItem) -> String {
    if item.key == UNRESOLVED {
        copy::connections::UNRESOLVED_NAME.to_owned()
    } else if item.app.name.is_empty() {
        item.app.id.clone()
    } else {
        item.app.name.clone()
    }
}

/// The applications in list order: by group, the unnamed bucket last in its group, then the most
/// recently seen first.
pub fn items(env: &Env) -> Vec<ConnectionItem> {
    let area = env.source.area(Area::Connections);
    let mut out: Vec<ConnectionItem> = source::connections(&area).into_iter().cloned().collect();
    out.sort_by(|a, b| {
        let at = |item: &ConnectionItem| parse_iso(&item.last_seen).unwrap_or(0);
        (group_of(a), a.key == UNRESOLVED)
            .cmp(&(group_of(b), b.key == UNRESOLVED))
            .then_with(|| at(b).cmp(&at(a)))
            .then_with(|| a.key.cmp(&b.key))
    });
    out
}

pub fn row_key(key: &str) -> Key {
    Key::indexed(ROW, id_of(key))
}

pub fn list_key() -> Key {
    Key::named("barita-conn-list")
}

fn row(item: &ConnectionItem, selected: bool, push: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let seed = id_of(&item.key);
    let key = row_key(&item.key);
    let name = name_of(item);
    let sub = copy::connections::destinations(item.destinations, !item.notify);
    let chip_text = (item.new > 0).then(|| copy::connections::new_chip(item.new));
    let chip_room = chip_text
        .as_ref()
        .map_or(0.0, |text| chip_width(text, theme) + spacing::MD);
    let cut_text = item.cut.is_some().then_some(copy::blocks::CHIP_CUT);
    let chip_room = chip_room + cut_text.map_or(0.0, |text| chip_width(text, theme) + spacing::MD);
    let go_room = if push { icon::MD + spacing::MD } else { 0.0 };
    let room =
        (width - 2.0 * spacing::SM - spacing::MD - size::GLYPH_TILE - chip_room - go_room).max(0.0);
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let second = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut text = view::col(Key::indexed("barita-conn-app-text", seed))
        .width(room)
        .clip()
        .child(view::text(
            Key::indexed("barita-conn-app-name", seed),
            &cut_to_width(&name, first.size, room),
            first,
        ))
        .child(view::text(
            Key::indexed("barita-conn-app-sub", seed),
            &cut_to_width(&sub, second.size, room),
            second,
        ));
    text.style.justify_content = JustifyContent::CENTER;
    let themed = matches!(
        item.app.kind,
        AppKind::Flatpak | AppKind::Desktop | AppKind::Profile
    )
    .then_some(item.app.id.as_str());
    let mut spacer = view::row(Key::indexed("barita-conn-app-spacer", seed)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut node = view::row(key)
        .width(width)
        .height(TALL_ROW)
        .radius(theme.radius_md)
        .gap(spacing::MD)
        .clip()
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .label(name)
        .child(tile(
            Key::indexed("barita-conn-app-tile", seed),
            themed,
            copy::connections::icon(&item.app.kind),
            size::GLYPH_TILE,
        ))
        .child(text)
        .child(spacer);
    if let Some(cut_text) = cut_text {
        node = node.child(tinted_chip(
            Key::indexed("barita-conn-app-cut", seed),
            Key::indexed("barita-conn-app-cut-text", seed),
            cut_text,
            Role::DangerFill,
            Role::DangerFillInk,
            theme,
        ));
    }
    if let Some(chip_text) = &chip_text {
        node = node.child(chip(
            Key::indexed("barita-conn-app-chip", seed),
            Key::indexed("barita-conn-app-chip-text", seed),
            chip_text,
            Role::AccentSoft,
            theme,
        ));
    }
    if push {
        node = node.child(
            view::icon(
                Key::indexed("barita-conn-app-go", seed),
                "chevron-right",
                icon::MD,
            )
            .tint(Role::TextFaint),
        );
    }
    node.style.align_items = AlignItems::CENTER;
    node.style.padding.left = LengthPercentage::length(spacing::SM);
    node.style.padding.right = LengthPercentage::length(spacing::SM);
    if selected && !push {
        node = node.fill(Role::SurfaceSelected);
    }
    node
}

/// The groups of rows and how tall they are together. `push` is the narrow window, where a row
/// leads to the detail page and is never «selected».
pub fn view_rows(
    items: &[ConnectionItem],
    selected: Option<&str>,
    push: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (Vec<View>, f32) {
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut out = Vec::new();
    let mut total = 0.0;
    for (at, group) in [Group::Apps, Group::Services, Group::Unknown]
        .into_iter()
        .enumerate()
    {
        let rows: Vec<View> = items
            .iter()
            .filter(|item| group_of(item) == group)
            .map(|item| row(item, selected == Some(item.key.as_str()), push, inner, cx))
            .collect();
        if rows.is_empty() {
            continue;
        }
        total += LABEL_HEIGHT + card_height(rows.len(), TALL_ROW) + 2.0 * spacing::SM;
        out.push(label(
            Key::indexed("barita-conn-group", at as u64),
            group.title(),
            cx,
        ));
        out.push(plate(
            Key::indexed("barita-conn-card", at as u64),
            rows,
            width,
            cx,
        ));
    }
    (out, total)
}
