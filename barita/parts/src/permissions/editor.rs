//! Permisos: the editor of one application's override, in Flatseal's order, and what its controls ask.

use calisto_client::{
    Action, Bus, BusPolicy, ContextEntry, EntryMode, EntryState, FlatpakItem, Origin, Permission,
    PermissionItem,
};
use celestina_app::{
    controls::{button_with_icon, check_capsule, icon_button, ButtonKind, Label},
    table::cut_to_width,
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_tokens::generated::{control, icon, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::{
    copy,
    widgets::{chip, chip_width, id_of, label, plate, style, LABEL_HEIGHT, TALL_ROW},
};

use super::{
    list::{blank_item, tile, Target},
    vocabulary, Change, Kind,
};

const TOGGLE: &str = "barita-perm-toggle";
const REVERT: &str = "barita-perm-revert";
const DROP: &str = "barita-perm-drop";
const PORTAL: &str = "barita-perm-portal";
const FORGET: &str = "barita-perm-forget";
/// The height of the line that names «Otras rutas».
const DIVIDER_ROW: f32 = 28.0;
/// The blue dot before «puesto por ti». Token candidate: none names it.
const DOT: f32 = 6.0;
/// The header of the editor: tile, name, button.
pub const HEAD: f32 = 56.0;

/// A permission or entry of the override file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryRow {
    pub permission: Permission,
    pub entry: String,
    pub mode: Option<EntryMode>,
    pub on: bool,
    pub broad: bool,
    /// The override sets it (the person did): shown with its blue mark and a way back.
    pub mine: bool,
    pub label: String,
    pub mono: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusRow {
    pub bus: Bus,
    pub name: String,
    pub policy: BusPolicy,
    pub mine: bool,
    pub broad: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvRow {
    pub name: String,
    pub value: String,
    pub mine: bool,
}

/// A portal permission of an installed application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortalRow {
    pub table: String,
    pub id: String,
    pub app: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Entry(EntryRow),
    Divider,
    Bus(BusRow),
    Env(EnvRow),
    Portal(PortalRow),
}

impl Row {
    fn height(&self) -> f32 {
        match self {
            Row::Divider => DIVIDER_ROW,
            _ => TALL_ROW,
        }
    }
}

/// A titled card of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub title: String,
    pub rows: Vec<Row>,
}

fn entry_id(permission: &Permission, entry: &str) -> u64 {
    id_of(&format!("{}={entry}", permission.as_str()))
}

fn bus_id(bus: &Bus, name: &str) -> u64 {
    id_of(&format!("bus:{}:{name}", bus.as_str()))
}

fn env_id(name: &str) -> u64 {
    id_of(&format!("env:{name}"))
}

fn portal_id(table: &str, id: &str, app: &str) -> u64 {
    id_of(&format!("portal:{table}:{id}:{app}"))
}

/// The row of an entry the editor lists whether or not the override has it.
fn entry_row(permission: &Permission, entry: &str, found: Option<&ContextEntry>) -> EntryRow {
    let known = vocabulary::is_listed(permission, entry);
    let broad = found.map_or_else(
        || {
            vocabulary::entries(permission)
                .iter()
                .any(|k| k.entry == entry && k.broad)
        },
        |c| c.broad,
    );
    let mode = found.and_then(|c| c.mode.clone());
    let word = |suffix: &str| format!("{}={entry}{suffix}", permission.as_str());
    let removed_path = !known
        && found.is_some_and(|c| !c.on && c.declared && c.origin == Origin::User)
        && *permission == Permission::Filesystems;
    let mono = if known || *permission != Permission::Filesystems {
        word("")
    } else if removed_path {
        copy::permissions::PATH_REMOVED.to_owned()
    } else {
        copy::permissions::path_mode(mode.as_ref()).to_owned()
    };
    EntryRow {
        permission: permission.clone(),
        entry: entry.to_owned(),
        mode,
        on: found.is_some_and(|c| c.on),
        broad,
        mine: found.is_some_and(|c| c.origin == Origin::User),
        label: vocabulary::label(permission, entry),
        mono,
    }
}

/// Every block of the editor for `item`, with its portal rows.
pub fn blocks(item: &FlatpakItem, portal: &[&PermissionItem], global: bool) -> Vec<Block> {
    let mut out = Vec::new();
    let mut permissions: Vec<Permission> = vocabulary::order().to_vec();
    for context in &item.context {
        if !permissions.contains(&context.permission) {
            permissions.push(context.permission.clone());
        }
    }
    for permission in permissions {
        let mut rows: Vec<Row> = vocabulary::entries(&permission)
            .iter()
            .map(|known| {
                let found = item
                    .context
                    .iter()
                    .find(|c| c.permission == permission && c.entry == known.entry);
                Row::Entry(entry_row(&permission, known.entry, found))
            })
            .collect();
        let extra: Vec<&ContextEntry> = item
            .context
            .iter()
            .filter(|c| c.permission == permission && !vocabulary::is_listed(&permission, &c.entry))
            .collect();
        if permission == Permission::Filesystems && !extra.is_empty() {
            rows.push(Row::Divider);
        }
        rows.extend(
            extra
                .into_iter()
                .map(|c| Row::Entry(entry_row(&permission, &c.entry, Some(c)))),
        );
        if !rows.is_empty() {
            out.push(Block {
                title: vocabulary::title(&permission),
                rows,
            });
        }
    }
    for (bus, title) in [
        (Bus::Session, copy::permissions::SESSION_BUS),
        (Bus::System, copy::permissions::SYSTEM_BUS),
    ] {
        let rows: Vec<Row> = item
            .bus
            .iter()
            .filter(|b| b.bus == bus)
            .map(|b| {
                Row::Bus(BusRow {
                    bus: b.bus.clone(),
                    name: b.name.clone(),
                    policy: b.policy.clone(),
                    mine: b.origin == Origin::User,
                    broad: b.broad,
                })
            })
            .collect();
        if !rows.is_empty() {
            out.push(Block {
                title: title.to_owned(),
                rows,
            });
        }
    }
    if !item.env.is_empty() {
        out.push(Block {
            title: copy::permissions::ENVIRONMENT.to_owned(),
            rows: item
                .env
                .iter()
                .map(|e| {
                    Row::Env(EnvRow {
                        name: e.name.clone(),
                        value: e.value.clone(),
                        mine: e.origin == Origin::User,
                    })
                })
                .collect(),
        });
    }
    let rows: Vec<Row> = portal_rows(portal)
        .into_iter()
        .filter(|_| !global)
        .map(Row::Portal)
        .collect();
    if !rows.is_empty() {
        out.push(Block {
            title: copy::permissions::PORTALS.to_owned(),
            rows,
        });
    }
    out
}

/// The portal permissions of one application, read from their keys (`portal:TABLE:ID:APP`).
pub fn portal_rows(portal: &[&PermissionItem]) -> Vec<PortalRow> {
    portal
        .iter()
        .filter_map(|p| {
            let mut parts = p.key.splitn(4, ':');
            let (_, table, id, app) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
            Some(PortalRow {
                table: table.to_owned(),
                id: id.to_owned(),
                app: app.to_owned(),
                on: p.value.first().is_some_and(|v| v == "yes"),
            })
        })
        .collect()
}

/// Flatpak only adds persistent paths: Calisto refuses a `deny` there, so only grant and default remain.
fn can_deny(permission: &Permission) -> bool {
    *permission != Permission::Persistent
}

fn kind_of(permission: &Permission) -> Kind {
    match permission {
        Permission::Filesystems => Kind::Files,
        Permission::Devices => Kind::Devices,
        _ => Kind::Other,
    }
}

/// What a click on the control keyed `key` asks for, if it is one of the rows'.
pub fn change_for(key: Key, app: &str, name: &str, blocks: &[Block]) -> Option<Change> {
    for row in blocks.iter().flat_map(|b| b.rows.iter()) {
        match row {
            Row::Entry(e) => {
                let state = if key == toggle_key(&e.permission, &e.entry) {
                    if e.on && !can_deny(&e.permission) {
                        return None;
                    }
                    Some(if e.on {
                        EntryState::Deny
                    } else {
                        EntryState::Grant
                    })
                } else if key == revert_key(&e.permission, &e.entry) {
                    Some(EntryState::Default)
                } else {
                    None
                };
                if let Some(state) = state {
                    let done = match &state {
                        EntryState::Grant => copy::permissions::granted(name, &e.label),
                        EntryState::Deny => copy::permissions::revoked(name, &e.label),
                        _ => copy::permissions::reverted(name, &e.label),
                    };
                    return Some(Change {
                        actions: vec![Action::FlatpakEntry {
                            app: app.to_owned(),
                            permission: e.permission.clone(),
                            entry: e.entry.clone(),
                            mode: e.mode.clone(),
                            state,
                        }],
                        done,
                        name: name.to_owned(),
                        what: e.label.clone(),
                        kind: kind_of(&e.permission),
                    });
                }
            }
            Row::Bus(b) if key == Key::indexed(DROP, bus_id(&b.bus, &b.name)) => {
                return Some(Change {
                    actions: vec![Action::FlatpakBus {
                        app: app.to_owned(),
                        bus: b.bus.clone(),
                        name: b.name.clone(),
                        policy: BusPolicy::Default,
                    }],
                    done: copy::permissions::revoked(name, &b.name),
                    name: name.to_owned(),
                    what: b.name.clone(),
                    kind: Kind::Other,
                });
            }
            Row::Env(e) if key == Key::indexed(DROP, env_id(&e.name)) => {
                return Some(Change {
                    actions: vec![Action::FlatpakEnv {
                        app: app.to_owned(),
                        name: e.name.clone(),
                        value: None,
                    }],
                    done: copy::permissions::revoked(name, &e.name),
                    name: name.to_owned(),
                    what: e.name.clone(),
                    kind: Kind::Other,
                });
            }
            Row::Portal(p) => {
                let id = portal_id(&p.table, &p.id, &p.app);
                let what = copy::permissions::portal_name(&p.table);
                if key == Key::indexed(PORTAL, id) {
                    let word = if p.on { "no" } else { "yes" };
                    return Some(Change {
                        actions: vec![Action::PortalSet {
                            table: p.table.clone(),
                            id: p.id.clone(),
                            app: p.app.clone(),
                            value: vec![word.to_owned()],
                        }],
                        done: if p.on {
                            copy::permissions::denied(name, &what)
                        } else {
                            copy::permissions::allowed(name, &what)
                        },
                        name: name.to_owned(),
                        what,
                        kind: Kind::Other,
                    });
                }
                if key == Key::indexed(FORGET, id) {
                    return Some(forget(p, name));
                }
            }
            _ => {}
        }
    }
    None
}

/// The change that makes the portal ask again about one permission.
pub fn forget(p: &PortalRow, name: &str) -> Change {
    let what = copy::permissions::portal_name(&p.table);
    Change {
        actions: vec![Action::PortalDelete {
            table: p.table.clone(),
            id: p.id.clone(),
            app: p.app.clone(),
        }],
        done: copy::permissions::forgot(name, &what),
        name: name.to_owned(),
        what,
        kind: Kind::Other,
    }
}

/// The key of the switch of an entry.
pub fn toggle_key(permission: &Permission, entry: &str) -> Key {
    Key::indexed(TOGGLE, entry_id(permission, entry))
}

/// The key of the arrow that gives an entry back to what the application declares.
pub fn revert_key(permission: &Permission, entry: &str) -> Key {
    Key::indexed(REVERT, entry_id(permission, entry))
}

pub fn reset_key() -> Key {
    Key::named("barita-perm-reset")
}

pub fn back_key() -> Key {
    Key::named("barita-perm-back")
}

pub fn editor_key() -> Key {
    Key::named("barita-perm-editor")
}

/// What a row of the editor holds, to lay it out.
pub struct Spec<'a> {
    pub id: u64,
    pub lead: Option<View>,
    pub title: &'a str,
    pub muted: bool,
    pub chip: Option<&'a str>,
    pub sub: &'a str,
    /// The blue «puesto por ti» that follows the line under the title.
    pub note: Option<&'a str>,
    pub trailing: Vec<View>,
    /// Their widths and the gaps between them.
    pub trail: f32,
}

fn part(prefix: &'static str, id: u64, n: u64) -> Key {
    Key::indexed(prefix, id.wrapping_mul(16).wrapping_add(n))
}

/// A row of a card `width` wide: the optional lead, the title with its chip over the key, what trails.
pub fn prow(spec: Spec<'_>, width: f32, theme: &Theme) -> View {
    const P: &str = "barita-perm-row";
    let id = spec.id;
    let lead_width = if spec.lead.is_some() {
        icon::SM + spacing::MD
    } else {
        0.0
    };
    let room = (width - 3.0 * spacing::MD - lead_width - spec.trail - 2.0 * spacing::SM).max(0.0);
    let chip_room = spec
        .chip
        .map_or(0.0, |text| chip_width(text, theme) + spacing::SM);
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        if spec.muted {
            Role::TextFaint
        } else {
            Role::TextHi
        },
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let mut head = view::row(part(P, id, 1)).gap(spacing::SM).child(view::text(
        part(P, id, 2),
        &cut_to_width(spec.title, first.size, (room - chip_room).max(0.0)),
        first,
    ));
    head.style.align_items = AlignItems::CENTER;
    if let Some(text) = spec.chip {
        head = head.child(chip(
            part(P, id, 3),
            part(P, id, 4),
            text,
            Role::Warning,
            theme,
        ));
    }
    let note_room = spec.note.map_or(0.0, |text| {
        text.chars().count() as f32 * theme.type_scale.caption * 0.58 + DOT + 2.0 * spacing::SM
    });
    let mut under = view::row(part(P, id, 8)).gap(spacing::SM).child(view::text(
        part(P, id, 6),
        &cut_to_width(spec.sub, second.size, (room - note_room).max(0.0)),
        second,
    ));
    under.style.align_items = AlignItems::CENTER;
    if let Some(text) = spec.note {
        let blue = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::AccentLink,
        );
        under = under
            .child(
                view::row(part(P, id, 9))
                    .size(DOT, DOT)
                    .radius(DOT / 2.0)
                    .fill(Role::AccentLink),
            )
            .child(view::text(part(P, id, 10), text, blue));
    }
    let mut labels = view::col(part(P, id, 5))
        .width(room)
        .clip()
        .child(head)
        .child(under);
    labels.style.justify_content = JustifyContent::CENTER;
    let mut spacer = view::row(part(P, id, 7)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut node = view::row(part(P, id, 0))
        .width(width)
        .height(TALL_ROW)
        .radius(theme.radius_md)
        .gap(spacing::MD)
        .clip();
    if let Some(lead) = spec.lead {
        node = node.child(lead);
    }
    let mut node = node.child(labels).child(spacer).children(spec.trailing);
    node.style.align_items = AlignItems::CENTER;
    node.style.padding.left = LengthPercentage::length(spacing::MD);
    node.style.padding.right = LengthPercentage::length(spacing::MD);
    node
}

fn glyph(id: u64, name: &'static str) -> View {
    view::icon(part("barita-perm-lead", id, 0), name, icon::SM).tint(Role::TextLo)
}

fn row_view(row: &Row, enabled: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    match row {
        Row::Divider => view::row(Key::named("barita-perm-other-paths"))
            .height(DIVIDER_ROW)
            .padding_xy(spacing::MD, 0.0)
            .child(view::text(
                Key::named("barita-perm-other-paths-text"),
                copy::permissions::OTHER_PATHS,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextFaint,
                ),
            )),
        Row::Entry(e) => {
            let id = entry_id(&e.permission, &e.entry);
            let mut trailing = Vec::new();
            let mut trail = 0.0;
            if e.mine {
                trailing.push(icon_button(
                    revert_key(&e.permission, &e.entry),
                    "rotate-ccw",
                    Label::owned(copy::permissions::revert_row(&e.label)),
                    enabled,
                    cx,
                ));
                trail += control::ICON_BUTTON_SIZE + spacing::MD;
            }
            trailing.push(
                check_capsule(
                    toggle_key(&e.permission, &e.entry),
                    e.on,
                    enabled && (!e.on || can_deny(&e.permission)),
                    cx,
                )
                .label(e.label.clone()),
            );
            trail += control::CHECK_CAPSULE_WIDTH;
            let lead = (e.permission == Permission::Filesystems
                && !vocabulary::is_listed(&e.permission, &e.entry))
            .then(|| glyph(id, if e.on { "folder" } else { "eye-off" }));
            prow(
                Spec {
                    id,
                    lead,
                    title: &e.label,
                    muted: !e.on && e.mine && !vocabulary::is_listed(&e.permission, &e.entry),
                    chip: (e.broad && e.on).then_some(copy::permissions::BROAD_CHIP),
                    sub: &e.mono,
                    note: e.mine.then_some(if e.on {
                        copy::permissions::YOU_SET
                    } else {
                        copy::permissions::YOU_REMOVED
                    }),
                    trailing,
                    trail,
                },
                width,
                theme,
            )
        }
        Row::Bus(b) => {
            let id = bus_id(&b.bus, &b.name);
            let mut trailing = Vec::new();
            let mut trail = 0.0;
            let word = copy::permissions::policy_chip(&b.policy);
            trailing.push(chip(
                part("barita-perm-policy", id, 0),
                part("barita-perm-policy", id, 1),
                &word,
                if b.broad {
                    Role::Warning
                } else {
                    Role::ControlFill
                },
                theme,
            ));
            trailing.push(icon_button(
                Key::indexed(DROP, id),
                "x",
                Label::owned(copy::permissions::drop_name(&b.name)),
                enabled && b.mine,
                cx,
            ));
            trail += chip_width(&word, theme) + control::ICON_BUTTON_SIZE + spacing::MD;
            prow(
                Spec {
                    id,
                    lead: None,
                    title: &b.name,
                    muted: false,
                    chip: None,
                    sub: &copy::permissions::policy_text(&b.policy),
                    note: b.mine.then_some(copy::permissions::YOU_SET),
                    trailing,
                    trail,
                },
                width,
                theme,
            )
        }
        Row::Env(e) => {
            let id = env_id(&e.name);
            let mut trailing = Vec::new();
            let mut trail = 0.0;
            trailing.push(icon_button(
                Key::indexed(DROP, id),
                "x",
                Label::owned(copy::permissions::drop_name(&e.name)),
                enabled && e.mine,
                cx,
            ));
            trail += control::ICON_BUTTON_SIZE;
            let sub = if e.value.is_empty() {
                copy::permissions::EMPTY_VALUE
            } else {
                &e.value
            };
            prow(
                Spec {
                    id,
                    lead: None,
                    title: &e.name,
                    muted: false,
                    chip: None,
                    sub,
                    note: e.mine.then_some(copy::permissions::YOU_SET),
                    trailing,
                    trail,
                },
                width,
                theme,
            )
        }
        Row::Portal(p) => {
            let id = portal_id(&p.table, &p.id, &p.app);
            let what = copy::permissions::portal_name(&p.table);
            let trailing = vec![
                icon_button(
                    Key::indexed(FORGET, id),
                    "x",
                    Label::new(copy::permissions::FORGET_ASKS),
                    enabled,
                    cx,
                ),
                check_capsule(Key::indexed(PORTAL, id), p.on, enabled, cx).label(what.clone()),
            ];
            let trail = control::ICON_BUTTON_SIZE + control::CHECK_CAPSULE_WIDTH + spacing::MD;
            prow(
                Spec {
                    id,
                    lead: None,
                    title: &what,
                    muted: false,
                    chip: None,
                    sub: if p.on {
                        copy::permissions::ALLOWED
                    } else {
                        copy::permissions::DENIED
                    },
                    note: None,
                    trailing,
                    trail,
                },
                width,
                theme,
            )
        }
    }
}

/// The blocks as views, and how tall they are together.
pub fn blocks_view(
    blocks: &[Block],
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (Vec<View>, f32) {
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut out = Vec::new();
    let mut total = 0.0;
    for (at, block) in blocks.iter().enumerate() {
        let rows: Vec<View> = block
            .rows
            .iter()
            .map(|row| row_view(row, enabled, inner, cx))
            .collect();
        total += LABEL_HEIGHT
            + block.rows.iter().map(Row::height).sum::<f32>()
            + 2.0 * spacing::CARD_INSET
            + 2.0 * spacing::SM;
        out.push(label(
            Key::indexed("barita-perm-block-label", at as u64),
            &block.title,
            cx,
        ));
        out.push(plate(
            Key::indexed("barita-perm-block", at as u64),
            rows,
            width,
            cx,
        ));
    }
    (out, total)
}

/// The header of an editor: the tile, the name and its line, then what the page puts at the right.
pub fn header(
    target: &Target,
    name: &str,
    sub: &str,
    back: Option<View>,
    action: Option<View>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let (app, glyph_name) = match target {
        Target::App(id) => (Some(id.as_str()), "app-window"),
        Target::Global => (None, "settings"),
        Target::Screencast => (None, "monitor"),
        Target::Profile(_) => (None, "app-window"),
    };
    let button_room = action.as_ref().map_or(0.0, |_| 160.0);
    let back_room = back
        .as_ref()
        .map_or(0.0, |_| control::ICON_BUTTON_SIZE + spacing::MD);
    let room = (width - size::GLYPH_TILE - 2.0 * spacing::MD - button_room - back_room).max(0.0);
    let text = view::col(Key::named("barita-perm-head-text"))
        .width(room)
        .clip()
        .child(view::text(
            Key::named("barita-perm-head-name"),
            &cut_to_width(name, theme.type_scale.body, room),
            style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
        ))
        .child(view::text(
            Key::named("barita-perm-head-sub"),
            &cut_to_width(sub, theme.type_scale.caption, room),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    let mut spacer = view::row(Key::named("barita-perm-head-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut head = view::row(Key::named("barita-perm-head"))
        .width(width)
        .height(HEAD)
        .gap(spacing::MD);
    if let Some(back) = back {
        head = head.child(back);
    }
    let mut head = head
        .child(tile(
            Key::named("barita-perm-head-tile"),
            app,
            glyph_name,
            size::GLYPH_TILE,
        ))
        .child(text)
        .child(spacer);
    if let Some(action) = action {
        head = head.child(action);
    }
    head.style.align_items = AlignItems::CENTER;
    head
}

/// The «Restablecer» button of the header.
pub fn reset_button(enabled: bool, cx: &ViewCx<'_>) -> View {
    button_with_icon(
        reset_key(),
        "rotate-ccw",
        copy::permissions::RESET,
        ButtonKind::Normal,
        enabled,
        cx,
    )
}

/// The sub line of an application's header: id, version and runtime that Calisto gave.
pub fn sub_line(item: &FlatpakItem, global: bool) -> String {
    if global {
        return copy::permissions::GLOBAL_HEAD.to_owned();
    }
    let mut parts = vec![item.key.clone()];
    parts.extend(item.version.clone());
    parts.extend(item.runtime.clone());
    parts.join(" · ")
}

/// The item the editor opens for `target` when Calisto has none (nothing set yet).
pub fn item_or_blank(found: Option<FlatpakItem>, target: &Target, name: &str) -> FlatpakItem {
    found.unwrap_or_else(|| {
        let key = match target {
            Target::App(id) => id.as_str(),
            _ => super::list::GLOBAL,
        };
        blank_item(key, name)
    })
}
