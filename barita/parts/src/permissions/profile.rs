//! Permisos: the editor of one Calisto isolation profile (banners, sharing, sockets, devices, files,
//! portals, session bus, launcher). It is built as a list of pieces so a block can go in between.

use calisto_client::{
    valid_profile_name, AppimageItem, PathMode, PortalKey, ProfileBusPolicy, ProfileItem,
    ProfileKey, ProfilePathItem,
};
use celestina_app::{
    controls::{
        button, button_with_icon, check_capsule, icon_button, text_field, ButtonKind, Label,
    },
    FieldId, ViewCx,
};
use celestina_app_kit::page;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, size};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use crate::{
    clock, copy_profiles as words,
    source::Env,
    widgets::{id_of, label, plate, style, tag},
    widgets::{tilde, tilde_under, visible},
};

use super::{
    list::tile, profile_appimage as image, profile_handed::Shelf, profile_windows as windows,
};

pub const PATH_FIELD: FieldId = FieldId(0x7008);
pub const BUS_FIELD: FieldId = FieldId(0x7009);

/// The portals a profile can allow, in the preview's order, with their icons.
const PORTALS: [(PortalKey, &str); 6] = [
    (PortalKey::FileChooser, "folder-open"),
    (PortalKey::Notifications, "bell"),
    (PortalKey::Camera, "camera"),
    (PortalKey::Screenshot, "crop"),
    (PortalKey::Screencast, "monitor"),
    (PortalKey::OpenUri, "link"),
];

/// The room the icon at the left of a row takes.
pub(super) const LEAD: f32 = 28.0;
/// The room over and under the text of a row.
const PAD: f32 = 6.0;

pub fn switch_key(key: &ProfileKey) -> Key {
    Key::indexed("barita-iso-switch", id_of(key.as_str()))
}

pub fn portal_key(portal: &PortalKey) -> Key {
    Key::indexed("barita-iso-portal", id_of(portal.as_str()))
}

pub fn path_key(path: &str) -> Key {
    Key::indexed("barita-iso-path", id_of(path))
}

pub fn bus_key(name: &str) -> Key {
    Key::indexed("barita-iso-bus", id_of(name))
}

pub fn path_field_key() -> Key {
    Key::named("barita-iso-path-field")
}

pub fn path_add_key() -> Key {
    Key::named("barita-iso-path-add")
}

pub fn bus_field_key() -> Key {
    Key::named("barita-iso-bus-field")
}

pub fn bus_add_key() -> Key {
    Key::named("barita-iso-bus-add")
}

pub fn find_key() -> Key {
    Key::named("barita-iso-find")
}

pub fn remove_key() -> Key {
    Key::named("barita-iso-remove")
}

pub fn copy_key() -> Key {
    Key::named("barita-iso-copy")
}

/// A word of a MIME type that means nothing to a shell.
fn mime_word(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphanumeric())
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "#^_.+-".contains(c))
}

/// The command that binds the file types of the hidden entry to the isolated one. It is pasted
/// in a terminal, so a type or a name a shell would read as more than a word is left out.
pub fn mime_command(item: &ProfileItem) -> Option<String> {
    let types: Vec<&str> = item
        .mime
        .iter()
        .map(String::as_str)
        .filter(|mime| {
            mime.split_once('/')
                .is_some_and(|(kind, sub)| mime_word(kind) && mime_word(sub))
        })
        .collect();
    (valid_profile_name(&item.key) && mime_word(&item.id) && !types.is_empty())
        .then(|| format!("xdg-mime default {}.desktop {}", item.id, types.join(" ")))
}

/// The person's own home, from the profile's: `None` when its data folder is elsewhere.
pub fn person_home(item: &ProfileItem) -> Option<&str> {
    item.home
        .strip_suffix(&format!("/.local/share/calisto/homes/{}", item.id))
}

/// `item` called as the person knows it: Calisto's `name` is the key, an `AppImage` has its own.
pub fn named(mut item: ProfileItem, apps: &[AppimageItem]) -> ProfileItem {
    if let Some(app) = apps.iter().find(|app| app.profile == item.key) {
        item.name.clone_from(&app.name);
    }
    item
}

/// The entry's name without `.desktop`: the id its icon is looked up by.
pub fn icon_id(entry: &str) -> &str {
    entry.strip_suffix(".desktop").unwrap_or(entry)
}

fn part(prefix: &'static str, id: u64, n: u64) -> Key {
    Key::indexed(prefix, id.wrapping_mul(16).wrapping_add(n))
}

/// What a row of the profile says; unlike Flatpak's rows its text wraps.
#[derive(Default)]
pub(super) struct Spec<'a> {
    pub(super) id: u64,
    pub(super) lead: Option<&'static str>,
    pub(super) title: &'a str,
    /// The title is a path: two lines at most, cut in the middle.
    pub(super) path_title: bool,
    pub(super) mono: Option<&'a str>,
    /// An accent line over the text: what Calisto proposes.
    pub(super) note: Option<&'a str>,
    pub(super) text: Option<&'a str>,
    pub(super) chip: Option<(&'a str, Role)>,
    pub(super) muted: bool,
    /// A last line in the warning colour.
    pub(super) warn: Option<&'a str>,
    pub(super) trailing: Vec<View>,
}

pub(super) fn row(spec: Spec<'_>, width: f32, cx: &ViewCx<'_>) -> View {
    const P: &str = "barita-iso-row";
    let theme = cx.theme;
    let id = spec.id;
    // Names, paths and versions come from images and servers.
    let shown = |text: Option<&str>| text.map(visible);
    let (name, path, note) = (visible(spec.title), shown(spec.mono), shown(spec.note));
    let (said, tagged) = (shown(spec.text), spec.chip.map(|(t, r)| (visible(t), r)));
    let title = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        if spec.muted {
            Role::TextFaint
        } else {
            Role::TextHi
        },
    );
    let mono = style(
        theme.type_scale.caption,
        Weight::Regular,
        true,
        Role::TextLo,
    );
    let sub = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let text = view::text(part(P, id, 2), &name, title);
    let text = if spec.path_title {
        text.wrap_lines_middle(2)
    } else {
        text.wrap()
    };
    let mut head = view::row(part(P, id, 1))
        .gap(theme.spacing.sm)
        .child(text.min_width(0.0));
    head.style.align_items = AlignItems::CENTER;
    if let Some((text, role)) = &tagged {
        head = head.child(tag(part(P, id, 3), text, *role, cx).shrink(0.0));
    }
    let mut column = view::col(part(P, id, 5)).grow().min_width(0.0).child(head);
    if let Some(text) = &path {
        column = column.child(view::text(part(P, id, 6), text, mono).wrap());
    }
    if let Some(text) = &note {
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::Accent,
        );
        column = column.child(view::text(part(P, id, 11), text, ink).wrap());
    }
    if let Some(text) = &said {
        column = column.child(view::text(part(P, id, 7), text, sub).wrap());
    }
    if let Some(text) = spec.warn {
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::Warning,
        );
        column = column.child(view::text(part(P, id, 12), text, ink).wrap());
    }
    let mut node = view::row(part(P, id, 0))
        .width(width)
        .radius(theme.radius_md)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, PAD);
    node.style.min_size.height = LengthPercentageAuto::length(theme.metrics.large_row);
    if let Some(name) = spec.lead {
        let mut lead = view::row(part(P, id, 9))
            .size(LEAD, LEAD)
            .shrink(0.0)
            .child(view::icon(part(P, id, 10), name, icon::SM).tint(Role::TextLo));
        lead.style.align_items = AlignItems::CENTER;
        lead.style.justify_content = taffy::JustifyContent::CENTER;
        node = node.child(lead);
    }
    let trailing = spec.trailing.into_iter().map(|view| view.shrink(0.0));
    let mut node = node.child(column).children(trailing);
    node.style.align_items = AlignItems::CENTER;
    node
}

/// A switch at the end of a row.
fn switch(key: Key, on: bool, enabled: bool, name: &str, cx: &ViewCx<'_>) -> Vec<View> {
    vec![check_capsule(key, on, enabled, cx).label(name.to_owned())]
}

/// A titled card of rows.
pub(super) fn section(
    at: u64,
    title: &str,
    rows: Vec<View>,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    [
        label(Key::indexed("barita-iso-label", at), title, cx),
        plate(Key::indexed("barita-iso-card", at), rows, width, cx),
    ]
}

/// A note over the sections: the icon, then an optional bold title over the text and a control.
pub(super) struct Note<'a> {
    pub(super) at: u64,
    pub(super) icon: &'static str,
    pub(super) ink: Role,
    pub(super) title: Option<&'a str>,
    pub(super) text: &'a str,
    pub(super) action: Option<View>,
}

pub(super) fn banner(note: Note<'_>, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let k = |n: u64| part("barita-iso-banner", note.at, n);
    let body = style(theme.type_scale.body, Weight::Regular, false, Role::TextLo);
    let head = style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi);
    let mut column = view::col(k(1)).grow().min_width(0.0).gap(theme.spacing.xs);
    if let Some(title) = note.title.map(visible) {
        column = column.child(view::text(k(2), &title, head).wrap());
    }
    column = column.child(view::text(k(3), &visible(note.text), body).wrap());
    if let Some(action) = note.action {
        let mut line = view::row(k(5)).child(action);
        line.style.align_items = AlignItems::CENTER;
        column = column.child(line);
    }
    let mut node = view::row(k(0))
        .width(width)
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .gap(theme.spacing.sm)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
        .child(view::icon(k(4), note.icon, icon::SM).tint(note.ink))
        .child(column);
    node.style.align_items = AlignItems::FLEX_START;
    node
}

/// What the person has to know before the sections.
pub fn banners(item: &ProfileItem, env: &Env, width: f32, cx: &ViewCx<'_>) -> Vec<View> {
    let panic = env.source.panic_on() == Some(true);
    let mut out = Vec::new();
    let mut add = |at, icon, ink, title, text: &str| {
        let note = Note {
            at,
            icon,
            ink,
            title,
            text,
            action: None,
        };
        out.push(banner(note, width, cx));
    };
    if panic {
        add(0, "circle-alert", Role::Warning, None, words::PANIC_BANNER);
    }
    if let Some(error) = &item.error {
        add(
            1,
            "circle-alert",
            Role::Danger,
            Some(words::BAD_TITLE),
            &words::bad_line(error.line, error.key.as_deref(), &error.text),
        );
    }
    if item.hand_edited {
        add(2, "pencil", Role::TextLo, None, words::HAND_EDITED);
    }
    if item.running > 0 && !panic {
        add(3, "info", Role::TextLo, None, words::OPEN_BANNER);
    }
    if let Some(failure) = &item.last_failure {
        let at = clock::parse_iso(&failure.at).map(|at| env.zone.day_time(at));
        let text = words::launch_failed(at.as_deref(), &failure.reason);
        add(4, "circle-alert", Role::Warning, None, &text);
    }
    out
}

fn share(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let on = item.values.network;
    let proposed = image::proposal(app, &ProfileKey::Network, on);
    let trailing = switch(
        switch_key(&ProfileKey::Network),
        on,
        enabled,
        words::NETWORK,
        cx,
    );
    let network = row(
        Spec {
            id: 1,
            title: words::NETWORK,
            mono: Some("shared=network"),
            note: proposed.as_deref(),
            chip: proposed.as_ref().map(|_| image::PROPOSED),
            text: Some(if on {
                words::NETWORK_ON
            } else {
                words::NETWORK_OFF
            }),
            trailing,
            ..Spec::default()
        },
        width,
        cx,
    );
    section(0, words::SHARE, vec![network], outer(width, cx), cx)
}

/// The card's width over rows `width` wide.
fn outer(width: f32, cx: &ViewCx<'_>) -> f32 {
    width + 2.0 * cx.theme.metrics.plate_padding
}

fn sockets(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    env: &Env,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let mut rows = windows::rows(item, env.source.x11_support(), enabled, width, cx);
    let on = item.values.pulseaudio;
    let trailing = switch(
        switch_key(&ProfileKey::Pulseaudio),
        on,
        enabled,
        words::SOUND,
        cx,
    );
    let proposed = image::proposal(app, &ProfileKey::Pulseaudio, on);
    let sound = row(
        Spec {
            id: 4,
            title: words::SOUND,
            mono: Some("sockets=pulseaudio"),
            text: Some(words::SOUND_TEXT),
            note: proposed.as_deref(),
            chip: if on {
                Some((words::MIC_CHIP, Role::Warning))
            } else {
                proposed.as_ref().map(|_| image::PROPOSED)
            },
            trailing,
            ..Spec::default()
        },
        width,
        cx,
    );
    rows.push(sound);
    section(1, words::SOCKETS, rows, outer(width, cx), cx)
}

fn devices(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let proposed = image::proposal(app, &ProfileKey::Dri, item.values.dri);
    let trailing = switch(
        switch_key(&ProfileKey::Dri),
        item.values.dri,
        enabled,
        words::GPU,
        cx,
    );
    let gpu = row(
        Spec {
            id: 5,
            title: words::GPU,
            mono: Some("devices=dri"),
            note: proposed.as_deref(),
            chip: proposed.as_ref().map(|_| image::PROPOSED),
            text: Some(words::GPU_TEXT),
            trailing,
            ..Spec::default()
        },
        width,
        cx,
    );
    let trailing = switch(
        Key::named("barita-iso-other-devices"),
        false,
        false,
        words::OTHER_DEVICES,
        cx,
    );
    let other = row(
        Spec {
            id: 6,
            title: words::OTHER_DEVICES,
            mono: Some(words::OTHER_DEVICES_MONO),
            text: Some(words::OTHER_DEVICES_TEXT),
            muted: true,
            trailing,
            ..Spec::default()
        },
        width,
        cx,
    );
    section(2, words::DEVICES, vec![gpu, other], outer(width, cx), cx)
}

/// A field with its add button, and the note under it.
fn add_row(
    field: (Key, FieldId, &str),
    add: Key,
    note: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let (key, id, placeholder) = field;
    let mut line = view::row(part("barita-iso-add", id.0, 0))
        .gap(theme.spacing.sm)
        .child(
            text_field(key, id, placeholder, None, enabled, cx)
                .grow()
                .min_width(0.0),
        )
        .child(button(add, words::ADD_BUTTON, ButtonKind::Normal, enabled, cx).shrink(0.0));
    line.style.align_items = AlignItems::CENTER;
    let mut column = view::col(part("barita-iso-add", id.0, 1))
        .width(width)
        .gap(theme.spacing.xs)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
        .child(line);
    if let Some(note) = note {
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        column = column.child(view::text(part("barita-iso-add", id.0, 2), note, ink).wrap());
    }
    column
}

fn path_row(
    path: &ProfilePathItem,
    home: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let shown = words::xdg(&path.path).map_or_else(|| tilde_under(&path.path, home), str::to_owned);
    let mode = if path.mode == PathMode::Ro {
        words::RO
    } else {
        words::RW
    };
    let mono = if words::xdg(&path.path).is_some() {
        words::path_mono(&path.path, mode)
    } else {
        mode.to_owned()
    };
    let remove = icon_button(
        path_key(&path.path),
        "x",
        Label::owned(visible(&words::remove_item(&path.path))),
        enabled,
        cx,
    );
    row(
        Spec {
            id: id_of(&path.path),
            lead: Some("folder"),
            title: &shown,
            mono: Some(&mono),
            trailing: vec![remove],
            ..Spec::default()
        },
        width,
        cx,
    )
}

fn files(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let theme = cx.theme;
    let home = tilde(&item.home);
    let mut rows = vec![row(
        Spec {
            id: 7,
            lead: Some("go-home"),
            title: words::OWN_HOME,
            mono: Some(&home),
            text: Some(words::OWN_HOME_TEXT),
            trailing: vec![tag(
                Key::named("barita-iso-home-chip"),
                words::ALWAYS,
                Role::ControlFill,
                cx,
            )],
            ..Spec::default()
        },
        width,
        cx,
    )];
    if app.is_some() {
        rows.push(image::program_row(width, cx));
    }
    let trailing = switch(
        switch_key(&ProfileKey::Look),
        item.values.look,
        enabled,
        words::LOOK,
        cx,
    );
    rows.push(row(
        Spec {
            id: 8,
            lead: Some("paintbrush"),
            title: words::LOOK,
            mono: Some(words::LOOK_MONO),
            text: Some(words::LOOK_TEXT),
            trailing,
            ..Spec::default()
        },
        width,
        cx,
    ));
    rows.extend(
        item.paths
            .iter()
            .map(|path| path_row(path, person_home(item), enabled, width, cx)),
    );
    rows.push(add_row(
        (path_field_key(), PATH_FIELD, words::PATH_FIELD),
        path_add_key(),
        None,
        enabled,
        width,
        cx,
    ));
    let note = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut find = view::col(Key::named("barita-iso-find-row"))
        .width(width)
        .gap(theme.spacing.xs)
        .padding_xy(theme.spacing.md, 0.0)
        .child(button_with_icon(
            find_key(),
            "search",
            words::FIND,
            ButtonKind::Normal,
            enabled,
            cx,
        ))
        .child(view::text(Key::named("barita-iso-find-note"), words::FIND_NOTE, note).elide());
    find.style.padding.bottom = LengthPercentage::length(theme.spacing.sm);
    rows.push(find);
    section(3, words::FILES, rows, outer(width, cx), cx)
}

fn portals(item: &ProfileItem, enabled: bool, width: f32, cx: &ViewCx<'_>) -> [View; 2] {
    let mut rows = vec![row(
        Spec {
            id: 9,
            lead: Some("sun"),
            title: words::SETTINGS_PORTAL,
            mono: Some(words::SETTINGS_MONO),
            text: Some(words::SETTINGS_TEXT),
            trailing: vec![tag(
                Key::named("barita-iso-settings-chip"),
                words::ALWAYS,
                Role::ControlFill,
                cx,
            )],
            ..Spec::default()
        },
        width,
        cx,
    )];
    for (portal, icon_name) in PORTALS {
        let Some((title, text)) = words::portal(portal.as_str()) else {
            continue;
        };
        let trailing = switch(
            portal_key(&portal),
            item.portals.contains(&portal),
            enabled,
            title,
            cx,
        );
        let mono = format!("portals={}", portal.as_str());
        rows.push(row(
            Spec {
                id: id_of(portal.as_str()),
                lead: Some(icon_name),
                title,
                mono: Some(&mono),
                text: Some(text),
                trailing,
                ..Spec::default()
            },
            width,
            cx,
        ));
    }
    for (at, (title, why)) in words::NOT_OFFERED.iter().enumerate() {
        rows.push(row(
            Spec {
                id: 20 + at as u64,
                lead: Some("eye-off"),
                title,
                text: Some(why),
                muted: true,
                ..Spec::default()
            },
            width,
            cx,
        ));
    }
    section(4, words::PORTALS, rows, outer(width, cx), cx)
}

fn bus(item: &ProfileItem, enabled: bool, width: f32, cx: &ViewCx<'_>) -> [View; 2] {
    let mut rows: Vec<View> = item
        .bus
        .iter()
        .map(|entry| {
            let own = entry.policy == ProfileBusPolicy::Own;
            let word = if own {
                words::OWNER_CHIP
            } else {
                words::TALK_CHIP
            };
            let id = id_of(&entry.name);
            let trailing = vec![
                tag(
                    part("barita-iso-bus-chip", id, 0),
                    word,
                    Role::ControlFill,
                    cx,
                ),
                icon_button(
                    bus_key(&entry.name),
                    "x",
                    Label::owned(visible(&words::remove_item(&entry.name))),
                    enabled,
                    cx,
                ),
            ];
            row(
                Spec {
                    id,
                    title: &entry.name,
                    mono: Some(if own { words::BUS_OWN } else { words::BUS_TALK }),
                    trailing,
                    ..Spec::default()
                },
                width,
                cx,
            )
        })
        .collect();
    if rows.is_empty() {
        rows.push(row(
            Spec {
                id: 30,
                title: words::NO_BUS,
                muted: true,
                ..Spec::default()
            },
            width,
            cx,
        ));
    }
    rows.push(add_row(
        (bus_field_key(), BUS_FIELD, words::BUS_FIELD),
        bus_add_key(),
        Some(words::BUS_FIELD_NOTE),
        enabled,
        width,
        cx,
    ));
    section(5, words::BUS, rows, outer(width, cx), cx)
}

fn launcher(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    width: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let theme = cx.theme;
    let menu = format!("{}.desktop", item.id);
    // A file that could not be read has no command and may name no entry.
    let exec = (!item.exec.is_empty()).then(|| words::menu_line(&item.key, &item.exec.join(" ")));
    let hidden = if item.entry.is_empty() {
        item.launcher.hides.rsplit('/').next().unwrap_or_default()
    } else {
        &item.entry
    };
    let mut rows = vec![row(
        Spec {
            id: 40,
            lead: Some("app-window"),
            title: &menu,
            mono: exec.as_deref(),
            ..Spec::default()
        },
        width,
        cx,
    )];
    // An AppImage has no system entry to hide: its entry and icon come from the image.
    match app {
        Some(app) => rows.extend(image::icon_row(app, width, cx)),
        None if hidden.is_empty() => {}
        None => rows.push(row(
            Spec {
                id: 41,
                lead: Some("eye-off"),
                title: hidden,
                mono: Some(if item.launcher.prior {
                    words::HIDES_OWN
                } else {
                    words::HIDES
                }),
                ..Spec::default()
            },
            width,
            cx,
        )),
    }
    if let Some(command) = mime_command(item).filter(|_| app.is_none()) {
        let title = words::mime_title(item.mime.len(), &item.entry);
        let copy_button = button_with_icon(
            copy_key(),
            "copy",
            words::COPY,
            ButtonKind::Normal,
            true,
            cx,
        );
        rows.push(row(
            Spec {
                id: 42,
                lead: Some("circle-alert"),
                title: &title,
                text: Some(words::MIME_TEXT),
                trailing: vec![copy_button],
                ..Spec::default()
            },
            width,
            cx,
        ));
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            Role::TextHi,
        );
        let code = view::col(Key::named("barita-iso-mime-code"))
            .width(width)
            .radius(theme.radius_md)
            .fill(Role::ControlFill)
            .padding_xy(theme.spacing.md, theme.spacing.sm)
            .child(view::text(Key::named("barita-iso-mime-command"), &command, ink).wrap());
        rows.push(code);
    }
    let note = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    rows.push(
        view::col(Key::named("barita-iso-launcher-note"))
            .width(width)
            .padding_xy(theme.spacing.md, PAD)
            .child(
                view::text(
                    Key::named("barita-iso-launcher-note-text"),
                    words::LAUNCHER_NOTE,
                    note,
                )
                .wrap(),
            ),
    );
    section(6, words::LAUNCHER, rows, outer(width, cx), cx)
}

/// The editor's column under its header: banners, then the sections. A profile whose file cannot
/// be read says so and shows only its launcher: nothing else of it is known.
pub(super) fn body(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    env: &Env,
    enabled: bool,
    (shelf, width): (&Shelf, f32),
    cx: &ViewCx<'_>,
) -> Vec<View> {
    let known = item.error.is_none();
    let count = usize::from(app.is_some())
        + if known {
            6 + usize::from(shelf.shows(item))
        } else {
            0
        }
        + 1;
    let column = page::column_width(width, count);
    let rows = column - 2.0 * cx.theme.metrics.plate_padding;
    // The banners are not cards: they sit above them, full width.
    let mut out = banners(item, env, width, cx);
    let mut labelled: Vec<View> = Vec::new();
    if let Some(app) = app {
        out.extend(image::banners(app, item, env, width, cx));
        labelled.extend(image::origin(app, item, env, rows, cx));
    }
    if known {
        labelled.extend(share(item, app, enabled, rows, cx));
        labelled.extend(sockets(item, app, env, enabled, rows, cx));
        labelled.extend(devices(item, app, enabled, rows, cx));
        labelled.extend(files(item, app, enabled, rows, cx));
        labelled.extend(shelf.section(item, enabled, rows, cx));
        labelled.extend(portals(item, enabled, rows, cx));
        labelled.extend(bus(item, enabled, rows, cx));
    }
    labelled.extend(launcher(item, app, rows, cx));
    // Each section is its label and its card, in that order.
    let mut sections = Vec::new();
    let mut views = labelled.into_iter();
    while let (Some(label), Some(card)) = (views.next(), views.next()) {
        let weight = card.children.len() + 1;
        let key = Key::indexed("barita-iso-section", sections.len() as u64);
        sections.push((view::col(key).children([label, card]), weight));
    }
    out.push(page::cards("barita-iso", width, sections));
    out
}

/// The header: the tile, the name, the id and the entry it covers, and the remove button.
pub fn header(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    back: Option<View>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let sub = visible(&app.map_or_else(
        || {
            if item.entry.is_empty() {
                item.id.clone()
            } else {
                words::sub_line(&item.id, &item.entry)
            }
        },
        |app| words::appimage_head(&item.id, app.version.as_deref()),
    ));
    let text = view::col(Key::named("barita-iso-head-text"))
        .grow()
        .min_width(0.0)
        .clip()
        .child(
            view::text(
                Key::named("barita-iso-head-name"),
                &visible(&item.name),
                style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
            )
            .elide(),
        )
        .child(
            view::text(
                Key::named("barita-iso-head-sub"),
                &sub,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .elide(),
        );
    let mut head = view::row(Key::named("barita-iso-head"))
        .width(width)
        .height(super::editor::HEAD)
        .gap(theme.spacing.md);
    if let Some(back) = back {
        head = head.child(back);
    }
    let mut head = head
        .child(tile(
            Key::named("barita-iso-head-tile"),
            Some(icon_id(&item.entry)).filter(|id| !id.is_empty()),
            "app-window",
            size::GLYPH_TILE,
        ))
        .child(text)
        .child(
            button_with_icon(
                remove_key(),
                "user-trash",
                words::REMOVE_PROFILE,
                ButtonKind::Normal,
                enabled,
                cx,
            )
            .shrink(0.0),
        );
    head.style.align_items = AlignItems::CENTER;
    head
}
