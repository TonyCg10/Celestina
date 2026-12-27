//! Conexiones: the detail of one application: what is new, today's destinations, the notice switch
//! and how Calisto recognises it.

use calisto_client::{AppKind, BlockWhy, ConnectionItem, DestinationItem, Reach};
use celestina_app::{
    controls::{
        button_with_icon, check_capsule, icon_button, text_field, tool_button, ButtonKind, Label,
    },
    FieldId, ViewCx,
};
use celestina_app_kit::page;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, size};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::{
    clock::{self, parse_iso, Zone},
    copy,
    permissions::tile,
    widgets::{id_of, line, note, plate, style, tag, Line, Tone},
};

use super::{
    list::{name_of, UNRESOLVED},
    network::{self, Net},
};

pub const SEARCH: FieldId = FieldId(0x7004);
/// The header of the detail: tile, name, back button.
pub const HEAD: f32 = 56.0;
/// The search field shows when an application has more destinations than this.
pub const SEARCH_OVER: u32 = 8;
const DEST: &str = "barita-conn-dest";

pub fn search_key() -> Key {
    Key::named("barita-conn-search")
}

pub fn back_key() -> Key {
    Key::named("barita-conn-back")
}

pub fn detail_key() -> Key {
    Key::named("barita-conn-detail")
}

pub fn know_all_key() -> Key {
    Key::named("barita-conn-know-all")
}

pub fn notify_key() -> Key {
    Key::named("barita-conn-notify")
}

pub fn know_key(destination: &DestinationItem) -> Key {
    Key::indexed("barita-conn-know", id_of(&destination.key))
}

/// What the page lets the person do, and the clock the times are read by.
pub struct Facts<'a> {
    pub net: Net,
    pub can_ack: bool,
    pub can_notify: bool,
    pub now: i64,
    pub zone: &'a Zone,
    /// What stands for the destinations while they are not ready (just after a switch of
    /// application, or when Calisto cannot read them).
    pub waiting: Option<&'static str>,
}

/// The destinations of today the search leaves in, the new ones apart.
pub fn split<'a>(
    destinations: &'a [DestinationItem],
    query: &str,
) -> (Vec<&'a DestinationItem>, Vec<&'a DestinationItem>) {
    let query = query.trim().to_lowercase();
    let mut fresh: Vec<&DestinationItem> = destinations.iter().filter(|d| d.new).collect();
    let mut rest: Vec<&DestinationItem> = destinations
        .iter()
        .filter(|d| !d.new)
        .filter(|d| {
            query.is_empty()
                || d.name
                    .as_deref()
                    .is_some_and(|name| name.to_lowercase().contains(&query))
                || d.addresses
                    .iter()
                    .any(|address| address.to_lowercase().contains(&query))
        })
        .collect();
    let latest = |d: &&DestinationItem| std::cmp::Reverse(parse_iso(&d.last_seen).unwrap_or(0));
    fresh.sort_by_key(latest);
    rest.sort_by_key(latest);
    (fresh, rest)
}

fn mono_title(d: &DestinationItem) -> (String, bool) {
    match &d.name {
        Some(name) => (name.clone(), false),
        None => (d.addresses.first().cloned().unwrap_or_default(), true),
    }
}

fn dest_row(
    app: &ConnectionItem,
    d: &DestinationItem,
    facts: &Facts<'_>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    const P: &str = DEST;
    let theme = cx.theme;
    let id = id_of(&d.key);
    let part = |n: u64| Key::indexed(P, id.wrapping_mul(16).wrapping_add(n));
    let (title, mono) = mono_title(d);
    let mut chips: Vec<(&str, Role)> = Vec::new();
    if d.new {
        chips.push((copy::connections::CHIP_NEW, Role::AccentSoft));
    }
    match d.reach {
        Reach::Internet if d.name.is_none() => {
            chips.push((copy::connections::CHIP_NO_NAME, Role::ControlFill));
        }
        Reach::Lan => chips.push((copy::connections::CHIP_LAN, Role::ControlFill)),
        Reach::Multicast => chips.push((copy::connections::CHIP_MULTICAST, Role::ControlFill)),
        _ => {}
    }
    let service = copy::connections::service(&d.proto, d.port);
    let total = u32::try_from(d.addresses.len()).unwrap_or(u32::MAX) + d.addresses_more;
    let sub = facts.net.wide_rule(app, d).map_or_else(
        || {
            copy::connections::destination_sub(
                &service,
                d.name.is_some(),
                &d.addresses,
                total,
                d.port,
            )
        },
        |domain| copy::blocks::covered_by(&domain),
    );
    let ago = parse_iso(&d.last_seen).map_or_else(String::new, |at| clock::ago(facts.now, at));
    let mark = facts.net.mark(app, d);
    let rejected = mark.as_ref().and_then(|mark| mark.rejected);
    let meta_text = rejected.map_or_else(
        || copy::connections::times(d.count, &ago),
        copy::blocks::rejected_today,
    );
    let seen =
        |stamp: &str| parse_iso(stamp).map_or_else(String::new, |at| facts.zone.day_time(at));
    let meta = view::text(
        part(1),
        &meta_text,
        style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            if rejected.is_some() {
                Role::Danger
            } else {
                Role::TextFaint
            },
        ),
    )
    .hover_only()
    .label(copy::connections::seen_between(
        &seen(&d.first_seen),
        &seen(&d.last_seen),
    ));
    // The times show on hover only: they give way to the destination in a narrow pane.
    let mut trailing = vec![meta.elide().min_width(0.0)];
    if d.new {
        trailing.push(
            icon_button(
                know_key(d),
                "check",
                Label::owned(copy::connections::know_named(&title)),
                facts.can_ack,
                cx,
            )
            .shrink(0.0),
        );
    }
    if let Some(button) = facts.net.row_button(app, d, cx) {
        trailing.push(button.shrink(0.0));
    }
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        mono,
        Role::TextHi,
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let name = view::text(part(3), &title, first).elide();
    let least = theme.metrics.control;
    let name = if mark.is_some() {
        network::struck(part(14), part(15), name)
    } else {
        name
    }
    .min_width(least);
    let mut head = view::row(part(2)).gap(theme.spacing.sm).child(name);
    head.style.align_items = AlignItems::CENTER;
    if let Some(mark) = &mark {
        head = head.child(mark.chip(part(12), cx).shrink(0.0));
    }
    for (at, (text, role)) in chips.iter().enumerate() {
        head = head.child(tag(part(8 + 2 * at as u64), text, *role, cx).shrink(0.0));
    }
    let mut labels = view::col(part(4))
        .grow()
        .min_width(least)
        .clip()
        .child(head)
        .child(view::text(part(5), &sub, second).elide());
    labels.style.justify_content = JustifyContent::CENTER;
    let mut node = view::row(part(0))
        .width(width)
        .height(theme.metrics.large_row)
        .radius(theme.radius_md)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, 0.0)
        .clip()
        .child(
            view::icon(part(7), copy::connections::reach_icon(&d.reach), icon::MD)
                .tint(Role::TextLo),
        )
        .child(labels)
        .children(trailing);
    node.style.align_items = AlignItems::CENTER;
    node
}

/// A section's title with an optional count chip and an action at the right.
fn heading(
    id: u64,
    text: &str,
    count: Option<(String, Role)>,
    action: Option<View>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let part = |n: u64| Key::indexed("barita-conn-heading", id.wrapping_mul(8).wrapping_add(n));
    let ink = style(theme.type_scale.mini, Weight::Label, false, Role::TextFaint);
    let height = cx.theme.control.capsule_height;
    let has_action = action.is_some();
    let mut row = view::row(part(0))
        .width(width)
        .height(height)
        .gap(cx.theme.spacing.sm)
        .child(view::text(part(1), &text.to_uppercase(), ink));
    if let Some((count, role)) = count {
        row = row.child(tag(part(4), &count, role, cx));
    }
    row = row.child(view::row(part(3)).grow());
    if let Some(action) = action {
        row = row.child(action);
    }
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(control::SECTION_LABEL_INSET);
    if has_action {
        // The button must not push into the card below: the row keeps the
        // label's gap under it.
        let gap = control::SECTION_LABEL_GAP_BELOW;
        row.style.size.height = taffy::Dimension::length(height + gap);
        row.style.padding.bottom = LengthPercentage::length(gap);
    }
    row
}

fn recognition(item: &ConnectionItem, cx: &ViewCx<'_>) -> Vec<View> {
    let rule = copy::connections::rule(&item.app.kind, &item.key);
    let icon_name = copy::connections::icon(&item.app.kind);
    let rule_sub = match (&item.app.kind, &item.app.unit) {
        (AppKind::Exe | AppKind::Unknown, Some(unit)) => copy::connections::unit_group(unit),
        (AppKind::Exe | AppKind::Unknown, None) => copy::connections::NOT_AN_APP.to_owned(),
        (_, unit) => unit.clone().unwrap_or_else(|| item.app.id.clone()),
    };
    let plain = |id: u64, icon: &'static str, title: String, sub: String| {
        line(
            "barita-conn-how",
            Line {
                id,
                icon,
                badge: None,
                tone: Tone::Plain,
                title,
                sub: Some(sub),
                trailing: Vec::new(),
                interactive: false,
                selected: false,
            },
            cx,
        )
    };
    let mut rows = vec![plain(0, icon_name, rule.to_owned(), rule_sub)];
    for (at, program) in item.programs.iter().enumerate() {
        let sub = match (&program.package, program.exe.starts_with("/app/")) {
            (Some(package), _) => copy::connections::of_package(package),
            (None, true) => copy::connections::IN_FLATPAK.to_owned(),
            (None, false) => copy::connections::NO_PACKAGE.to_owned(),
        };
        rows.push(plain(1 + at as u64, "binary", program.exe.clone(), sub));
    }
    if item.programs_more > 0 {
        rows.push(plain(
            100,
            "binary",
            copy::connections::more(item.programs_more),
            String::new(),
        ));
    }
    if item.loopback > 0 {
        rows.push(plain(
            101,
            "rotate-ccw",
            copy::connections::loopback(item.loopback),
            copy::connections::LOOPBACK_SUB.to_owned(),
        ));
    }
    rows
}

/// The header of the detail: the tile, the name and its line, and the back button when narrow.
pub fn head(item: &ConnectionItem, back: Option<View>, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let name = name_of(item);
    let themed = matches!(
        item.app.kind,
        AppKind::Flatpak | AppKind::Desktop | AppKind::Profile
    )
    .then_some(item.app.id.as_str());
    let sub = if item.key == UNRESOLVED {
        copy::connections::UNRESOLVED_LINE.to_owned()
    } else {
        let id = match item.app.kind {
            AppKind::Exe => item.app.exe.as_deref().unwrap_or(&item.app.id),
            _ => &item.app.id,
        };
        copy::connections::head(copy::connections::rule(&item.app.kind, &item.key), id)
    };
    let state = if item.why == Some(BlockWhy::Protected) && !item.blockable {
        Some((copy::blocks::CHIP_PROTECTED, Role::Success))
    } else {
        item.cut
            .is_some()
            .then_some((copy::blocks::CHIP_CUT, Role::DangerFill))
    };
    let text = view::col(Key::named("barita-conn-head-text"))
        .grow()
        .min_width(0.0)
        .clip()
        .child(
            view::text(
                Key::named("barita-conn-head-name"),
                &name,
                style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
            )
            .elide(),
        )
        .child(
            view::text(
                Key::named("barita-conn-head-sub"),
                &sub,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .elide_middle(),
        );
    let mut head = view::row(Key::named("barita-conn-head"))
        .width(width)
        .height(HEAD)
        .gap(cx.theme.spacing.md);
    if let Some(back) = back {
        head = head.child(back);
    }
    let mut head = head
        .child(tile(
            Key::named("barita-conn-head-tile"),
            themed,
            copy::connections::icon(&item.app.kind),
            size::GLYPH_TILE,
        ))
        .child(text);
    if let Some((text, role)) = state {
        head = head.child(tag(Key::named("barita-conn-head-chip"), text, role, cx).shrink(0.0));
    }
    head.style.align_items = AlignItems::CENTER;
    head
}

/// The back button of the narrow detail.
pub fn back_button(cx: &ViewCx<'_>) -> View {
    tool_button(
        back_key(),
        "chevron-left",
        Label::new(copy::connections::BACK),
        false,
        true,
        cx,
    )
}

/// The sections of the detail.
pub fn body(
    item: &ConnectionItem,
    destinations: &[DestinationItem],
    query: &str,
    facts: &Facts<'_>,
    full: f32,
    cx: &ViewCx<'_>,
) -> View {
    let (fresh, rest) = split(destinations, query);
    let width = page::column_width(full, 4 + usize::from(!fresh.is_empty()));
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let part = |name: &'static str, parts: Vec<View>, rows: usize| {
        (view::col(Key::named(name)).children(parts), rows + 1)
    };
    let mut out: Vec<(View, usize)> = vec![part(
        "barita-conn-network",
        vec![
            heading(5, copy::blocks::NETWORK, None, None, width, cx),
            network::card(item, facts, width, cx),
        ],
        2,
    )];
    if !fresh.is_empty() {
        let know_all = button_with_icon(
            know_all_key(),
            "check",
            copy::connections::KNOW_ALL,
            ButtonKind::Normal,
            facts.can_ack,
            cx,
        );
        let bar = heading(
            1,
            copy::connections::NEW,
            Some((fresh.len().to_string(), Role::AccentSoft)),
            Some(know_all),
            width,
            cx,
        );
        let rows: Vec<View> = fresh
            .iter()
            .map(|d| dest_row(item, d, facts, inner, cx))
            .collect();
        let weight = rows.len();
        let card = plate(Key::named("barita-conn-new-card"), rows, width, cx);
        out.push(part("barita-conn-new", vec![bar, card], weight));
    }
    let mut today = vec![heading(
        2,
        copy::connections::TODAY,
        Some((item.destinations.to_string(), Role::ControlFill)),
        None,
        width,
        cx,
    )];
    if item.destinations > SEARCH_OVER {
        let mut search = text_field(
            search_key(),
            SEARCH,
            copy::connections::SEARCH,
            None,
            true,
            cx,
        )
        .width(width);
        // The bar sits `sm` above its card.
        search.style.margin.bottom = LengthPercentageAuto::length(cx.theme.spacing.sm);
        today.push(search);
    }
    let rows: Vec<View> = if rest.is_empty() {
        vec![line(
            "barita-conn-none",
            Line {
                id: 0,
                icon: "search",
                badge: None,
                tone: Tone::Plain,
                title: facts
                    .waiting
                    .unwrap_or(copy::connections::NO_MATCH)
                    .to_owned(),
                sub: None,
                trailing: Vec::new(),
                interactive: false,
                selected: false,
            },
            cx,
        )]
    } else {
        rest.iter()
            .map(|d| dest_row(item, d, facts, inner, cx))
            .collect()
    };
    let weight = rows.len();
    today.push(plate(Key::named("barita-conn-today-card"), rows, width, cx));
    out.push(part("barita-conn-today", today, weight));
    let notify = line(
        "barita-conn-notify-row",
        Line {
            id: 0,
            icon: if item.notify { "bell" } else { "bell-off" },
            badge: None,
            tone: Tone::Plain,
            title: copy::connections::NOTIFY_TITLE.to_owned(),
            sub: Some(copy::connections::NOTIFY_SUB.to_owned()),
            trailing: vec![
                check_capsule(notify_key(), item.notify, facts.can_notify, cx)
                    .label(copy::connections::NOTIFY_TITLE),
            ],
            interactive: false,
            selected: false,
        },
        cx,
    );
    out.push(part(
        "barita-conn-notices",
        vec![
            heading(3, copy::connections::NOTICES, None, None, width, cx),
            plate(
                Key::named("barita-conn-notify-card"),
                vec![notify],
                width,
                cx,
            ),
        ],
        1,
    ));
    let how = recognition(item, cx);
    let weight = how.len();
    out.push(part(
        "barita-conn-how-section",
        vec![
            heading(4, copy::connections::HOW, None, None, width, cx),
            plate(Key::named("barita-conn-how-card"), how, width, cx),
        ],
        weight,
    ));
    let hint = note(
        Key::named("barita-conn-hint"),
        "eye",
        copy::connections::HINT,
        cx,
    );
    page::stack(
        "barita-conn-detail",
        full,
        vec![page::cards("barita-conn-detail", full, out), hint],
    )
}
