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
    table::cut_to_width,
    FieldId, ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_tokens::generated::{control, icon, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use crate::{
    clock, copy_profiles as words,
    source::Env,
    widgets::{chip, chip_width, id_of, label, plate, style, GLYPH_SHARE, LABEL_HEIGHT},
    widgets::{tilde, tilde_under, visible},
};

use super::{list::tile, profile_appimage as image, profile_handed::Shelf};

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
/// The share of its size a line of text takes.
const LINE: f32 = 1.45;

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

/// One view of the editor's column and the height it takes.
pub type Piece = (View, f32);

/// How many lines `text` takes at `size` in `room`.
pub fn lines(text: &str, size: f32, room: f32) -> f32 {
    (text.chars().count() as f32 * size * GLYPH_SHARE / room.max(1.0))
        .ceil()
        .max(1.0)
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
    pub(super) mono: Option<&'a str>,
    /// An accent line over the text: what Calisto proposes.
    pub(super) note: Option<&'a str>,
    pub(super) text: Option<&'a str>,
    pub(super) chip: Option<(&'a str, Role)>,
    pub(super) muted: bool,
    pub(super) trailing: Vec<View>,
    /// Their widths and the gaps between them.
    pub(super) trail: f32,
}

pub(super) fn row(spec: Spec<'_>, width: f32, theme: &Theme) -> Piece {
    const P: &str = "barita-iso-row";
    let id = spec.id;
    // Names, paths and versions come from images and servers.
    let shown = |text: Option<&str>| text.map(visible);
    let (name, path, note) = (visible(spec.title), shown(spec.mono), shown(spec.note));
    let (said, tagged) = (shown(spec.text), spec.chip.map(|(t, r)| (visible(t), r)));
    let lead = spec.lead.map_or(0.0, |_| LEAD + spacing::MD);
    let room = (width - 2.0 * spacing::MD - lead - spec.trail - spacing::MD).max(1.0);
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
    let chip_room = tagged
        .as_ref()
        .map_or(0.0, |(text, _)| chip_width(text, theme) + spacing::SM);
    let mut head = view::row(part(P, id, 1))
        .gap(spacing::SM)
        .child(view::text(part(P, id, 2), &name, title).max_width((room - chip_room).max(1.0)));
    head.style.align_items = AlignItems::CENTER;
    if let Some((text, role)) = &tagged {
        let role = *role;
        head = head.child(chip(part(P, id, 3), part(P, id, 4), text, role, theme));
    }
    let mut height = lines(&name, title.size, room - chip_room) * title.size * LINE;
    let mut column = view::col(part(P, id, 5)).width(room).child(head);
    if let Some(text) = &path {
        column = column.child(view::text(part(P, id, 6), text, mono).max_width(room));
        height += lines(text, mono.size, room) * mono.size * LINE;
    }
    if let Some(text) = &note {
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::Accent,
        );
        column = column.child(view::text(part(P, id, 11), text, ink).max_width(room));
        height += lines(text, ink.size, room) * ink.size * LINE;
    }
    if let Some(text) = &said {
        column = column.child(view::text(part(P, id, 7), text, sub).max_width(room));
        height += lines(text, sub.size, room) * sub.size * LINE;
    }
    let height = (height + 2.0 * PAD).max(size::ROW_HEIGHT_LG);
    let mut spacer = view::row(part(P, id, 8)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut node = view::row(part(P, id, 0))
        .width(width)
        .height(height)
        .radius(theme.radius_md)
        .gap(spacing::MD);
    if let Some(name) = spec.lead {
        let mut lead = view::row(part(P, id, 9))
            .size(LEAD, LEAD)
            .child(view::icon(part(P, id, 10), name, icon::SM).tint(Role::TextLo));
        lead.style.align_items = AlignItems::CENTER;
        lead.style.justify_content = taffy::JustifyContent::CENTER;
        node = node.child(lead);
    }
    let mut node = node.child(column).child(spacer).children(spec.trailing);
    node.style.align_items = AlignItems::CENTER;
    node.style.padding.left = LengthPercentage::length(spacing::MD);
    node.style.padding.right = LengthPercentage::length(spacing::MD);
    (node, height)
}

/// A switch at the end of a row and the room it takes.
fn switch(key: Key, on: bool, enabled: bool, name: &str, cx: &ViewCx<'_>) -> (Vec<View>, f32) {
    (
        vec![check_capsule(key, on, enabled, cx).label(name.to_owned())],
        control::CHECK_CAPSULE_WIDTH,
    )
}

/// The room a text button takes.
pub(super) fn button_room(text: &str, theme: &Theme) -> f32 {
    text.chars().count() as f32 * theme.type_scale.body * GLYPH_SHARE + 2.0 * spacing::LG + icon::SM
}

/// A titled card of rows.
pub(super) fn section(
    at: u64,
    title: &str,
    rows: Vec<Piece>,
    width: f32,
    cx: &ViewCx<'_>,
) -> [Piece; 2] {
    let height: f32 = rows.iter().map(|(_, h)| h).sum::<f32>() + 2.0 * spacing::CARD_INSET;
    let views = rows.into_iter().map(|(view, _)| view).collect();
    [
        (
            label(Key::indexed("barita-iso-label", at), title, cx),
            LABEL_HEIGHT,
        ),
        (
            plate(Key::indexed("barita-iso-card", at), views, width, cx),
            height,
        ),
    ]
}

/// A note over the sections: the icon, then an optional bold title over the text and a control.
pub(super) struct Note<'a> {
    pub(super) at: u64,
    pub(super) icon: &'static str,
    pub(super) ink: Role,
    pub(super) title: Option<&'a str>,
    pub(super) text: &'a str,
    pub(super) action: Option<Piece>,
}

pub(super) fn banner(note: Note<'_>, width: f32, theme: &Theme) -> Piece {
    let k = |n: u64| part("barita-iso-banner", note.at, n);
    let room = (width - 2.0 * spacing::MD - icon::SM - spacing::SM).max(1.0);
    let body = style(theme.type_scale.body, Weight::Regular, false, Role::TextLo);
    let head = style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi);
    let mut column = view::col(k(1)).width(room).gap(spacing::XS);
    let said = visible(note.text);
    let mut height = lines(&said, body.size, room) * body.size * LINE;
    if let Some(title) = note.title.map(visible) {
        let title = title.as_str();
        column = column.child(view::text(k(2), title, head).max_width(room));
        height += lines(title, head.size, room) * head.size * LINE + spacing::XS;
    }
    column = column.child(view::text(k(3), &said, body).max_width(room));
    if let Some((action, tall)) = note.action {
        let mut line = view::row(k(5)).child(action);
        line.style.align_items = AlignItems::CENTER;
        column = column.child(line.height(tall));
        height += tall + spacing::XS;
    }
    let height = height + 2.0 * spacing::SM;
    let mut node = view::row(k(0))
        .width(width)
        .height(height)
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .gap(spacing::SM)
        .child(view::icon(k(4), note.icon, icon::SM).tint(note.ink))
        .child(column);
    node.style.align_items = AlignItems::FLEX_START;
    node.style.padding.left = LengthPercentage::length(spacing::MD);
    node.style.padding.right = LengthPercentage::length(spacing::MD);
    node.style.padding.top = LengthPercentage::length(spacing::SM);
    node.style.padding.bottom = LengthPercentage::length(spacing::SM);
    (node, height)
}

/// What the person has to know before the sections.
pub fn banners(item: &ProfileItem, env: &Env, width: f32, theme: &Theme) -> Vec<Piece> {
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
        out.push(banner(note, width, theme));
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
) -> [Piece; 2] {
    let theme = cx.theme;
    let on = item.values.network;
    let proposed = image::proposal(app, &ProfileKey::Network, on);
    let (trailing, trail) = switch(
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
            trail,
            ..Spec::default()
        },
        width,
        theme,
    );
    section(0, words::SHARE, vec![network], outer(width), cx)
}

/// The card's width over rows `width` wide.
fn outer(width: f32) -> f32 {
    width + 2.0 * spacing::CARD_INSET
}

fn sockets(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [Piece; 2] {
    let theme = cx.theme;
    let wayland = row(
        Spec {
            id: 2,
            title: words::WAYLAND,
            mono: Some("sockets=wayland"),
            text: Some(words::WAYLAND_TEXT),
            trailing: vec![chip(
                Key::named("barita-iso-restricted"),
                Key::named("barita-iso-restricted-text"),
                words::RESTRICTED,
                Role::ControlFill,
                theme,
            )],
            trail: chip_width(words::RESTRICTED, theme),
            ..Spec::default()
        },
        width,
        theme,
    );
    let (trailing, trail) = switch(Key::named("barita-iso-x11"), false, false, words::X11, cx);
    let x11 = row(
        Spec {
            id: 3,
            title: words::X11,
            mono: Some("sockets=x11"),
            text: Some(words::X11_TEXT),
            muted: true,
            trailing,
            trail,
            ..Spec::default()
        },
        width,
        theme,
    );
    let on = item.values.pulseaudio;
    let (trailing, trail) = switch(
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
            trail,
            ..Spec::default()
        },
        width,
        theme,
    );
    section(
        1,
        words::SOCKETS,
        vec![wayland, x11, sound],
        outer(width),
        cx,
    )
}

fn devices(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [Piece; 2] {
    let theme = cx.theme;
    let proposed = image::proposal(app, &ProfileKey::Dri, item.values.dri);
    let (trailing, trail) = switch(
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
            trail,
            ..Spec::default()
        },
        width,
        theme,
    );
    let (trailing, trail) = switch(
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
            trail,
            ..Spec::default()
        },
        width,
        theme,
    );
    section(2, words::DEVICES, vec![gpu, other], outer(width), cx)
}

/// A field with its add button, and the note under it.
fn add_row(
    field: (Key, FieldId, &str),
    add: Key,
    note: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> Piece {
    let theme = cx.theme;
    let (key, id, placeholder) = field;
    let inner = width - 2.0 * spacing::MD;
    let button_width = button_room(words::ADD_BUTTON, theme);
    let field_width = (inner - button_width - spacing::SM).max(1.0);
    let mut line = view::row(part("barita-iso-add", id.0, 0))
        .gap(spacing::SM)
        .child(text_field(key, id, placeholder, None, enabled, cx).width(field_width))
        .child(button(
            add,
            words::ADD_BUTTON,
            ButtonKind::Normal,
            enabled,
            cx,
        ));
    line.style.align_items = AlignItems::CENTER;
    let mut column = view::col(part("barita-iso-add", id.0, 1))
        .width(width)
        .gap(spacing::XS)
        .padding_xy(spacing::MD, spacing::SM)
        .child(line);
    let mut height = control::FIELD_HEIGHT + 2.0 * spacing::SM;
    if let Some(note) = note {
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        column =
            column.child(view::text(part("barita-iso-add", id.0, 2), note, ink).max_width(inner));
        height += lines(note, ink.size, inner) * ink.size * LINE + spacing::XS;
    }
    (column.height(height), height)
}

fn path_row(
    path: &ProfilePathItem,
    home: Option<&str>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> Piece {
    let theme = cx.theme;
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
            trail: control::ICON_BUTTON_SIZE,
            ..Spec::default()
        },
        width,
        theme,
    )
}

fn files(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> [Piece; 2] {
    let theme = cx.theme;
    let home = tilde(&item.home);
    let mut rows = vec![row(
        Spec {
            id: 7,
            lead: Some("go-home"),
            title: words::OWN_HOME,
            mono: Some(&home),
            text: Some(words::OWN_HOME_TEXT),
            trailing: vec![chip(
                Key::named("barita-iso-home-chip"),
                Key::named("barita-iso-home-chip-text"),
                words::ALWAYS,
                Role::ControlFill,
                theme,
            )],
            trail: chip_width(words::ALWAYS, theme),
            ..Spec::default()
        },
        width,
        theme,
    )];
    if app.is_some() {
        rows.push(image::program_row(width, theme));
    }
    let (trailing, trail) = switch(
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
            trail,
            ..Spec::default()
        },
        width,
        theme,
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
    let inner = width - 2.0 * spacing::MD;
    let note = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let height = size::CONTROL_HEIGHT + note.size * LINE + spacing::XS + spacing::SM;
    let find = view::col(Key::named("barita-iso-find-row"))
        .width(width)
        .height(height)
        .gap(spacing::XS)
        .padding_xy(spacing::MD, 0.0)
        .child(button_with_icon(
            find_key(),
            "search",
            words::FIND,
            ButtonKind::Normal,
            enabled,
            cx,
        ))
        .child(view::text(
            Key::named("barita-iso-find-note"),
            &cut_to_width(words::FIND_NOTE, note.size, inner),
            note,
        ));
    rows.push((find, height));
    section(3, words::FILES, rows, outer(width), cx)
}

fn portals(item: &ProfileItem, enabled: bool, width: f32, cx: &ViewCx<'_>) -> [Piece; 2] {
    let theme = cx.theme;
    let mut rows = vec![row(
        Spec {
            id: 9,
            lead: Some("sun"),
            title: words::SETTINGS_PORTAL,
            mono: Some(words::SETTINGS_MONO),
            text: Some(words::SETTINGS_TEXT),
            trailing: vec![chip(
                Key::named("barita-iso-settings-chip"),
                Key::named("barita-iso-settings-chip-text"),
                words::ALWAYS,
                Role::ControlFill,
                theme,
            )],
            trail: chip_width(words::ALWAYS, theme),
            ..Spec::default()
        },
        width,
        theme,
    )];
    for (portal, icon_name) in PORTALS {
        let Some((title, text)) = words::portal(portal.as_str()) else {
            continue;
        };
        let (trailing, trail) = switch(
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
                trail,
                ..Spec::default()
            },
            width,
            theme,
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
            theme,
        ));
    }
    section(4, words::PORTALS, rows, outer(width), cx)
}

fn bus(item: &ProfileItem, enabled: bool, width: f32, cx: &ViewCx<'_>) -> [Piece; 2] {
    let theme = cx.theme;
    let mut rows: Vec<Piece> = item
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
                chip(
                    part("barita-iso-bus-chip", id, 0),
                    part("barita-iso-bus-chip", id, 1),
                    word,
                    Role::ControlFill,
                    theme,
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
                    trail: chip_width(word, theme) + control::ICON_BUTTON_SIZE + spacing::MD,
                    ..Spec::default()
                },
                width,
                theme,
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
            theme,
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
    section(5, words::BUS, rows, outer(width), cx)
}

fn launcher(
    item: &ProfileItem,
    app: Option<&AppimageItem>,
    width: f32,
    cx: &ViewCx<'_>,
) -> [Piece; 2] {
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
        theme,
    )];
    // An AppImage has no system entry to hide: its entry and icon come from the image.
    match app {
        Some(app) => rows.extend(image::icon_row(app, width, theme)),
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
            theme,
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
                trail: button_room(words::COPY, theme),
                ..Spec::default()
            },
            width,
            theme,
        ));
        let inner = width - 2.0 * spacing::MD;
        let ink = style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            Role::TextHi,
        );
        let height = lines(&command, ink.size, inner) * ink.size * LINE + 2.0 * spacing::SM;
        let code = view::col(Key::named("barita-iso-mime-code"))
            .width(width)
            .height(height)
            .radius(theme.radius_md)
            .fill(Role::ControlFill)
            .padding_xy(spacing::MD, spacing::SM)
            .child(
                view::text(Key::named("barita-iso-mime-command"), &command, ink).max_width(inner),
            );
        rows.push((code, height));
    }
    let note = style(
        theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let inner = width - 2.0 * spacing::MD;
    let height = lines(words::LAUNCHER_NOTE, note.size, inner) * note.size * LINE + 2.0 * PAD;
    rows.push((
        view::col(Key::named("barita-iso-launcher-note"))
            .width(width)
            .height(height)
            .padding_xy(spacing::MD, PAD)
            .child(
                view::text(
                    Key::named("barita-iso-launcher-note-text"),
                    words::LAUNCHER_NOTE,
                    note,
                )
                .max_width(inner),
            ),
        height,
    ));
    section(6, words::LAUNCHER, rows, outer(width), cx)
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
) -> Vec<Piece> {
    let rows = width - 2.0 * spacing::CARD_INSET;
    let mut out = banners(item, env, width, cx.theme);
    if let Some(app) = app {
        out.extend(image::banners(app, item, env, width, cx));
        out.extend(image::origin(app, item, env, rows, cx));
    }
    if item.error.is_none() {
        out.extend(share(item, app, enabled, rows, cx));
        out.extend(sockets(item, app, enabled, rows, cx));
        out.extend(devices(item, app, enabled, rows, cx));
        out.extend(files(item, app, enabled, rows, cx));
        out.extend(shelf.section(item, enabled, rows, cx));
        out.extend(portals(item, enabled, rows, cx));
        out.extend(bus(item, enabled, rows, cx));
    }
    out.extend(launcher(item, app, rows, cx));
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
    let back_room = back
        .as_ref()
        .map_or(0.0, |_| control::ICON_BUTTON_SIZE + spacing::MD);
    let button_width = button_room(words::REMOVE_PROFILE, theme);
    let room = (width - size::GLYPH_TILE - 2.0 * spacing::MD - button_width - back_room).max(1.0);
    let text = view::col(Key::named("barita-iso-head-text"))
        .width(room)
        .clip()
        .child(view::text(
            Key::named("barita-iso-head-name"),
            &cut_to_width(&visible(&item.name), theme.type_scale.body, room),
            style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
        ))
        .child(view::text(
            Key::named("barita-iso-head-sub"),
            &cut_to_width(
                &visible(&app.map_or_else(
                    || {
                        if item.entry.is_empty() {
                            item.id.clone()
                        } else {
                            words::sub_line(&item.id, &item.entry)
                        }
                    },
                    |app| words::appimage_head(&item.id, app.version.as_deref()),
                )),
                theme.type_scale.caption,
                room,
            ),
            style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    let mut spacer = view::row(Key::named("barita-iso-head-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut head = view::row(Key::named("barita-iso-head"))
        .width(width)
        .height(super::editor::HEAD)
        .gap(spacing::MD);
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
        .child(spacer)
        .child(button_with_icon(
            remove_key(),
            "user-trash",
            words::REMOVE_PROFILE,
            ButtonKind::Normal,
            enabled,
            cx,
        ));
    head.style.align_items = AlignItems::CENTER;
    head
}
