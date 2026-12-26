//! Permisos: the list of applications beside the editor, its order, groups and search.

use calisto_client::{
    ActionKind, AppKind, AppRef, Area, AreaState, BusPolicy, ContextEntry, FlatpakItem, Link,
    Origin, PermSource, PermissionItem, NEEDS_NEWER,
};
use celestina_app::{controls::text_field, FieldId, ViewCx};
use celestina_paint::{IconKey, Role, Weight};
use celestina_tokens::generated::{size, spacing};
use celestina_ui::{view, Key, Plate, View, ViewKind};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy, copy_profiles as words,
    source::{self, Env},
    widgets::{
        card_height, hint, id_of, label, note_height, plate, shorten, style, visible, LABEL_HEIGHT,
        TALL_ROW,
    },
};

pub const SEARCH: FieldId = FieldId(0x7003);
const ROW: &str = "barita-perm-app";
/// What the key of the global override and of the portal sessions without an application read.
pub const GLOBAL: &str = "global";

/// What the editor shows: an application, the global override or the screen-sharing sessions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Global,
    App(String),
    Screencast,
    /// A Calisto isolation profile, by name.
    Profile(String),
}

/// Where an entry stands in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Global,
    Profile,
    Installed,
    Leftover,
    NoApp,
}

/// One row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub target: Target,
    pub name: String,
    pub sub: String,
    /// The subtitle is amber: the application holds broad permissions.
    pub warn: bool,
    pub group: Group,
    /// The id the icon is looked up by when it is not the target's.
    pub icon: Option<String>,
}

/// What the list shows of Calisto's isolation profiles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Isolation {
    /// A Calisto older than protocol 8 has no profiles: the list is Flatpak's alone.
    Hidden,
    /// The group and, under its rows, a note and the row that isolates one.
    Shown { note: Option<String>, add: bool },
}

pub fn add_key() -> Key {
    Key::named("barita-iso-add-app")
}

pub fn isolation(env: &Env) -> Isolation {
    let area = env.source.area(Area::Profiles);
    if area.reason.as_deref() == Some(NEEDS_NEWER) {
        return Isolation::Hidden;
    }
    let note = match area.state {
        AreaState::Ready => env
            .source
            .profiles()
            .is_empty()
            .then(|| words::NOT_ISOLATED_YET.to_owned()),
        AreaState::Starting => Some(copy::states::LOADING.to_owned()),
        AreaState::Disabled => Some(copy::states::AREA_OFF_TITLE.to_owned()),
        _ => Some(copy::states::unreadable(words::GROUP)),
    };
    let add = area.state == AreaState::Ready
        && env.source.link() == Link::Ready
        && env.source.actions().contains(&ActionKind::ProfileCreate);
    Isolation::Shown { note, add }
}

fn profile_entries(env: &Env, query: &str) -> Vec<Entry> {
    let panic = env.source.panic_on() == Some(true);
    let apps = env.source.appimages();
    env.source
        .profiles()
        .into_iter()
        .map(|item| super::profile::named(item, &apps))
        .filter(|item| matches(query, &item.name, &item.id))
        .map(|item| {
            let app = apps.iter().find(|app| app.profile == item.key);
            let review = app.is_some_and(|app| app.review.is_some());
            let sub = match app {
                _ if item.error.is_some() => words::SUB_BAD.to_owned(),
                _ if panic => words::SUB_PANIC.to_owned(),
                Some(_) if review => words::SUB_APPIMAGE_REVIEW.to_owned(),
                Some(app) => {
                    let new =
                        app.update.available.as_deref().map(|new| {
                            shorten(&visible(new), super::profile_appimage::CHIP_VERSION)
                        });
                    words::appimage_sub(app.version.as_deref(), new.as_deref())
                }
                None if item.running > 0 => words::SUB_OPEN.to_owned(),
                None => words::SUB.to_owned(),
            };
            Entry {
                target: Target::Profile(item.key.clone()),
                sub: visible(&sub),
                warn: item.error.is_some() || panic || review,
                group: Group::Profile,
                icon: Some(super::profile::icon_id(&item.entry).to_owned())
                    .filter(|id| !id.is_empty()),
                name: visible(&item.name),
            }
        })
        .collect()
}

/// The key of the row of `target`.
pub fn row_key(target: &Target) -> Key {
    Key::indexed(ROW, id_of(&format!("{target:?}")))
}

pub fn search_key() -> Key {
    Key::named("barita-perm-search")
}

pub fn list_key() -> Key {
    Key::named("barita-perm-list")
}

/// The applications Calisto reports: the flatpak area when it is there, else what the permissions
/// area says, read as the same shape (a Calisto that speaks protocol 1 only).
pub fn items(env: &Env) -> Vec<FlatpakItem> {
    let flatpak = env.source.area(Area::Flatpak);
    if flatpak.state == AreaState::Ready {
        return source::flatpak(&flatpak).into_iter().cloned().collect();
    }
    let area = env.source.area(Area::Permissions);
    from_permissions(&source::permissions(&area))
}

/// The portal permissions in the permissions area.
pub fn portal(env: &Env) -> Vec<PermissionItem> {
    let area = env.source.area(Area::Permissions);
    source::permissions(&area)
        .into_iter()
        .filter(|item| item.source == PermSource::Portal)
        .cloned()
        .collect()
}

/// The applications of protocol 1's permission items, one item each.
fn from_permissions(items: &[&PermissionItem]) -> Vec<FlatpakItem> {
    let mut out: Vec<FlatpakItem> = Vec::new();
    for perm in items.iter().filter(|p| p.source == PermSource::Flatpak) {
        let at = match out.iter().position(|item| item.key == perm.app.id) {
            Some(at) => at,
            None => {
                out.push(FlatpakItem {
                    key: perm.app.id.clone(),
                    app: AppRef {
                        kind: AppKind::Flatpak,
                        ..perm.app.clone()
                    },
                    installed: perm.installed,
                    version: None,
                    runtime: None,
                    has_override: false,
                    context: Vec::new(),
                    bus: Vec::new(),
                    env: Vec::new(),
                    raw: None,
                    raw_truncated: false,
                });
                out.len() - 1
            }
        };
        let item = &mut out[at];
        let origin = match perm.set_by {
            calisto_client::SetBy::User => Origin::User,
            calisto_client::SetBy::Global => Origin::Global,
            _ => Origin::App,
        };
        let permission = calisto_client::Permission::from_word(&perm.permission);
        match perm.permission.as_str() {
            "override" => {
                item.has_override = true;
                item.raw = perm.value.first().cloned();
            }
            "session_bus" | "system_bus" => {
                let bus = if perm.permission == "session_bus" {
                    calisto_client::Bus::Session
                } else {
                    calisto_client::Bus::System
                };
                for word in &perm.value {
                    let (name, policy) = word.split_once('=').unwrap_or((word, "talk"));
                    item.bus.push(calisto_client::BusEntry {
                        bus: bus.clone(),
                        name: name.to_owned(),
                        policy: BusPolicy::from_word(policy),
                        origin: origin.clone(),
                        broad: perm.broad,
                    });
                }
            }
            _ => {
                for word in &perm.value {
                    let (entry, mode) = match word.rsplit_once(':') {
                        Some((path, "ro")) => (path, Some(calisto_client::EntryMode::Ro)),
                        Some((path, "rw")) => (path, Some(calisto_client::EntryMode::Rw)),
                        Some((path, "create")) => (path, Some(calisto_client::EntryMode::Create)),
                        _ => (word.as_str(), None),
                    };
                    item.context.push(ContextEntry {
                        permission: permission.clone(),
                        entry: entry.to_owned(),
                        mode,
                        on: true,
                        declared: true,
                        origin: origin.clone(),
                        broad: perm.broad,
                    });
                }
            }
        }
    }
    out
}

/// How many entries of `item` leave the sandbox.
pub fn broad_count(item: &FlatpakItem) -> u32 {
    let entries = item.context.iter().filter(|c| c.on && c.broad).count();
    let buses = item
        .bus
        .iter()
        .filter(|b| b.broad && b.policy != BusPolicy::None)
        .count();
    (entries + buses) as u32
}

fn lower(text: &str) -> String {
    text.to_lowercase()
}

fn matches(query: &str, name: &str, id: &str) -> bool {
    query.is_empty() || lower(name).contains(query) || lower(id).contains(query)
}

/// The list as the person sees it: the global entry, the installed applications (broad first, then
/// by name), the ones no longer installed, then the screen-sharing sessions.
pub fn entries(env: &Env, query: &str) -> Vec<Entry> {
    let query = lower(query.trim());
    let items = items(env);
    let portal = portal(env);
    let mut out = Vec::new();
    if query.is_empty() {
        out.push(Entry {
            target: Target::Global,
            name: copy::permissions::GLOBAL_NAME.to_owned(),
            sub: copy::permissions::GLOBAL_SUB.to_owned(),
            warn: false,
            group: Group::Global,
            icon: None,
        });
    }
    out.extend(profile_entries(env, &query));
    let mut installed: Vec<(&FlatpakItem, u32)> = items
        .iter()
        .filter(|item| item.installed && item.key != GLOBAL)
        .filter(|item| matches(&query, &item.app.name, &item.key))
        .map(|item| (item, broad_count(item)))
        .collect();
    installed.sort_by(|(a, wa), (b, wb)| {
        (*wb > 0)
            .cmp(&(*wa > 0))
            .then_with(|| lower(&a.app.name).cmp(&lower(&b.app.name)))
    });
    for (item, broad) in installed {
        out.push(Entry {
            target: Target::App(item.key.clone()),
            name: item.app.name.clone(),
            sub: if broad > 0 {
                copy::permissions::broad_count(broad)
            } else {
                copy::permissions::NO_BROAD.to_owned()
            },
            warn: broad > 0,
            group: Group::Installed,
            icon: None,
        });
    }
    let mut left: Vec<Entry> = items
        .iter()
        .filter(|item| !item.installed && item.key != GLOBAL)
        .filter(|item| matches(&query, &item.app.name, &item.key))
        .map(|item| Entry {
            target: Target::App(item.key.clone()),
            name: item.app.name.clone(),
            sub: copy::permissions::LEFTOVER_FLATPAK.to_owned(),
            warn: false,
            group: Group::Leftover,
            icon: None,
        })
        .collect();
    for perm in portal
        .iter()
        .filter(|p| !p.installed && !p.app.id.is_empty())
    {
        let id = &perm.app.id;
        let known = left
            .iter()
            .any(|entry| entry.target == Target::App(id.clone()));
        if !known && matches(&query, &perm.app.name, id) {
            left.push(Entry {
                target: Target::App(id.clone()),
                name: perm.app.name.clone(),
                sub: copy::permissions::LEFTOVER_PORTAL.to_owned(),
                warn: false,
                group: Group::Leftover,
                icon: None,
            });
        }
    }
    left.sort_by_key(|entry| lower(&entry.name));
    out.extend(left);
    let sessions = sessions(&portal).len();
    if query.is_empty() && sessions > 0 {
        out.push(Entry {
            target: Target::Screencast,
            name: copy::permissions::SCREENCAST.to_owned(),
            sub: copy::permissions::remembered(sessions as u32),
            warn: false,
            group: Group::NoApp,
            icon: None,
        });
    }
    out
}

/// The screen-sharing permissions the portal keeps without an application.
pub fn sessions(portal: &[PermissionItem]) -> Vec<&PermissionItem> {
    portal
        .iter()
        .filter(|p| p.app.id.is_empty() && p.permission == "screencast")
        .collect()
}

/// The item of a flatpak application or of `global`.
pub fn item_of(items: &[FlatpakItem], target: &Target) -> Option<FlatpakItem> {
    let key = match target {
        Target::Global => GLOBAL,
        Target::App(id) => id,
        Target::Screencast | Target::Profile(_) => return None,
    };
    items.iter().find(|item| item.key == key).cloned()
}

/// The empty item the editor shows for `global` or an application with nothing set yet.
pub fn blank_item(key: &str, name: &str) -> FlatpakItem {
    FlatpakItem {
        key: key.to_owned(),
        app: AppRef {
            kind: AppKind::Flatpak,
            id: key.to_owned(),
            name: name.to_owned(),
            exe: None,
            unit: None,
            package: None,
        },
        installed: true,
        version: None,
        runtime: None,
        has_override: false,
        context: Vec::new(),
        bus: Vec::new(),
        env: Vec::new(),
        raw: None,
        raw_truncated: false,
    }
}

/// The status line after the title: the applications with broad permissions (installed or not) and
/// the leftover overrides.
pub fn status(env: &Env) -> String {
    let items = items(env);
    let others = || items.iter().filter(|item| item.key != GLOBAL);
    let broad = others().filter(|item| broad_count(item) > 0).count() as u32;
    let leftovers = others()
        .filter(|item| !item.installed && item.has_override)
        .count() as u32;
    copy::permissions::broad_apps_status(broad, leftovers)
}

/// The tile of an application: its icon from the user's theme over a plate, or `glyph`.
pub fn tile(key: Key, app: Option<&str>, glyph: &'static str, side: f32) -> View {
    let inner = side * 0.64;
    let mut art = view::icon(
        Key::indexed("barita-perm-tile-icon", key_id(key)),
        glyph,
        inner,
    )
    .tint(Role::TextHi);
    if let (Some(id), ViewKind::Icon { key, .. }) = (app, &mut art.kind) {
        *key = IconKey::Theme(id.to_owned());
    }
    let mut tile = view::row(key)
        .size(side, side)
        .radius(side / 4.0)
        .fill(Role::ControlFill)
        .child(art);
    tile.style.align_items = AlignItems::CENTER;
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    tile
}

fn key_id(key: Key) -> u64 {
    id_of(&format!("{key:?}"))
}

/// The room the list takes at the left in a wide window.
pub const WIDTH: f32 = 288.0;

fn app_row(entry: &Entry, selected: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let (glyph, app) = match &entry.target {
        Target::Global => ("settings", None),
        Target::Screencast => ("monitor", None),
        Target::App(id) => ("app-window", Some(id.as_str())),
        Target::Profile(_) => ("app-window", entry.icon.as_deref()),
    };
    row_of(
        row_key(&entry.target),
        entry,
        glyph,
        app,
        selected,
        width,
        cx,
    )
}

pub(super) fn row_of(
    key: Key,
    entry: &Entry,
    glyph: &'static str,
    app: Option<&str>,
    selected: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let seed = key_id(key);
    let room = (width - 2.0 * spacing::SM - spacing::MD - size::GLYPH_TILE).max(0.0);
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
        if entry.warn {
            Role::Warning
        } else {
            Role::TextLo
        },
    );
    let text = view::col(Key::indexed("barita-perm-app-text", seed))
        .width(room)
        .clip()
        .child(view::text(
            Key::indexed("barita-perm-app-name", seed),
            &celestina_app::table::cut_to_width(&entry.name, first.size, room),
            first,
        ))
        .child(view::text(
            Key::indexed("barita-perm-app-sub", seed),
            &celestina_app::table::cut_to_width(&entry.sub, second.size, room),
            second,
        ));
    let mut row = view::row(key)
        .width(width)
        .height(TALL_ROW)
        .radius(theme.radius_md)
        .gap(spacing::MD)
        .clip()
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .label(entry.name.clone())
        .child(tile(
            Key::indexed("barita-perm-app-tile", seed),
            app,
            glyph,
            size::GLYPH_TILE,
        ))
        .child(text);
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::SM);
    row.style.padding.right = LengthPercentage::length(spacing::SM);
    if selected {
        row = row.fill(Role::SurfaceSelected);
    }
    row
}

/// The row that opens the dialog to isolate an application.
fn add_row(width: f32, cx: &ViewCx<'_>) -> View {
    let entry = Entry {
        target: Target::Global,
        name: words::ADD.to_owned(),
        sub: words::ADD_SUB.to_owned(),
        warn: false,
        group: Group::Profile,
        icon: None,
    };
    row_of(add_key(), &entry, "plus", None, false, width, cx)
}

/// The groups of rows and how tall they are together. `searching` hides the row that adds.
pub fn view_rows(
    entries: &[Entry],
    selected: Option<&Target>,
    isolation: &Isolation,
    searching: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (Vec<View>, f32) {
    let inner = width - 2.0 * spacing::CARD_INSET;
    let mut out = Vec::new();
    let mut total = 0.0;
    let mut at = 0;
    let isolated = *isolation != Isolation::Hidden;
    // Without profiles the global entry and the applications stay one card.
    let groups: Vec<(&[Group], Option<&str>)> = if isolated {
        vec![
            (&[Group::Global], None),
            (&[Group::Profile], Some(words::GROUP)),
            (&[Group::Installed], Some(words::FLATPAK_GROUP)),
            (&[Group::Leftover], Some(copy::permissions::LEFTOVERS)),
            (&[Group::NoApp], Some(copy::permissions::NO_APP)),
        ]
    } else {
        vec![
            (&[Group::Global, Group::Installed], None),
            (&[Group::Leftover], Some(copy::permissions::LEFTOVERS)),
            (&[Group::NoApp], Some(copy::permissions::NO_APP)),
        ]
    };
    for (group, title) in groups {
        let rows: Vec<&Entry> = entries
            .iter()
            .filter(|e| group.contains(&e.group))
            .collect();
        let (note, add) = match isolation {
            Isolation::Shown { note, add } if group == [Group::Profile] && !searching => {
                (note.as_deref(), *add)
            }
            _ => (None, false),
        };
        if rows.is_empty() && note.is_none() && !add {
            continue;
        }
        if let Some(title) = title {
            out.push(label(Key::indexed("barita-perm-group", at), title, cx));
            total += LABEL_HEIGHT + spacing::SM;
        }
        if let Some(note) = note {
            out.push(hint(
                Key::named("barita-iso-note"),
                "info",
                note,
                width,
                cx.theme,
            ));
            total += note_height(note, width, cx.theme) + spacing::SM;
        }
        let mut views: Vec<View> = rows
            .iter()
            .map(|entry| app_row(entry, selected == Some(&entry.target), inner, cx))
            .collect();
        if add {
            views.push(add_row(inner, cx));
        }
        if !views.is_empty() {
            total += card_height(views.len(), TALL_ROW) + spacing::SM;
            out.push(plate(
                Key::indexed("barita-perm-card", at),
                views,
                width,
                cx,
            ));
        }
        at += 1;
    }
    (out, total)
}

/// The search box of the list.
pub fn search(width: f32, cx: &ViewCx<'_>) -> View {
    text_field(
        search_key(),
        SEARCH,
        copy::permissions::SEARCH,
        None,
        true,
        cx,
    )
    .width(width)
}
