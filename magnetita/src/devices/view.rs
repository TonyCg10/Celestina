//! The views of Dispositivos: the banner, the cards, the media and activity
//! cards and the pairing dialog (boards `Main`, `A-estados` of the preview).

use celestina_app::{
    controls::{button, icon_button, text_field, ButtonKind, Label},
    qr::qr as qr_modules,
    View, ViewCx,
};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, radius, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, ShadeAxis, ViewKind};
use magnetita_client::{
    devices::{Device, LogEntry},
    projection,
};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto, Position};

use super::{keys, DevicesPage, CODE_FIELD};
use crate::{
    copy,
    inbox::{time_label, Clock},
    look::{centred, full, style},
    source::Link,
};

/// The call banner's height. Token candidate: none names it.
const BANNER_HEIGHT: f32 = 64.0;
/// Below this window width the banner's buttons go under the caller's name,
/// as the three capsules and the name no longer fit one row. Token candidate.
const BANNER_ONE_ROW_MIN: f32 = 640.0;
/// A device's glyph tile. Token candidate.
const TILE: f32 = 56.0;
/// The battery ring's side. Token candidate.
const RING: f32 = 54.0;
const RING_WIDTH: f32 = 4.0;
/// The media artwork tile. Token candidate.
const ARTWORK: (f32, f32) = (112.0, 63.0);
/// The play and pause disc. Token candidate.
const DISC: f32 = 40.0;
/// An activity row's height. Token candidate.
const ACTIVITY_ROW: f32 = 32.0;
/// The QR's side in the pairing dialog. Token candidate.
const QR_SIDE: f32 = 200.0;
/// The pairing code field's width. Token candidate.
const CODE_WIDTH: f32 = 120.0;
/// Segments of a ring's arc.
const ARC_STEPS: usize = 48;

fn text(key: &str, index: u64, s: &str, style: TextStyle) -> View {
    view::text(Key::indexed(key, index), s, style)
}

/// A capsule `node` of [`button`] with an icon before its label and/or one
/// after it, in the tone `ink` (the label keeps its own unless `ink` is
/// given). The capsule's padding is the node's own, so the icons sit inside it.
fn with_icons(
    mut node: View,
    lead: Option<&'static str>,
    trail: Option<&'static str>,
    ink: Role,
) -> View {
    if let Some(name) = lead {
        node.children.insert(
            0,
            view::icon(Key::named("lead-icon"), name, icon::SM).tint(ink),
        );
    }
    if let Some(name) = trail {
        node = node.child(view::icon(Key::named("trail-icon"), name, icon::SM).tint(ink));
    }
    node.gap(spacing::XS)
}

/// The label of a capsule `node` of [`button`] in the tone `role`.
fn inked(mut node: View, role: Role) -> View {
    for child in &mut node.children {
        if let ViewKind::Text { style, .. } = &mut child.kind {
            style.role = role;
        }
    }
    node
}

/// A level 1 surface in the page column.
fn surface(key: Key) -> View {
    full(
        view::col(key)
            .fill(Role::Card)
            .radius(radius::LG)
            .padding(spacing::LG)
            .gap(spacing::MD),
    )
}

pub(super) fn page(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    let mut column = full(view::col(Key::named("magnetita-devices")).gap(spacing::CARD_GAP));
    if let Some(banner) = banner(page, cx) {
        column = column.child(banner);
    }
    match &page.link {
        Link::Waiting => {}
        Link::Down(_) => column = column.child(service_down(cx)),
        Link::Up(devices) if devices.is_empty() => column = column.child(no_phone(cx)),
        Link::Up(devices) => {
            for (index, device) in devices.iter().enumerate() {
                column = column.child(card(page, index, device, cx));
            }
        }
    }
    if let Some(notice) = page.notice() {
        column = column.child(view::text(
            keys::notice(),
            notice,
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ),
        ));
    }
    if page.mirror.as_ref().is_some_and(|mirror| mirror.can_pair) {
        column = column.child(code_row(cx));
    }
    if matches!(page.link, Link::Up(_)) {
        column = column.child(media_card(page, cx));
    }
    column.child(activity_card(page, cx))
}

/// The trailing button of the top bar.
pub(super) fn pair_button(page: &DevicesPage, cx: &ViewCx<'_>) -> Option<View> {
    matches!(page.link, Link::Up(_)).then(|| {
        icon_button(
            keys::pair_phone(),
            "link",
            Label::new(copy::devices::PAIR_PHONE),
            true,
            cx,
        )
    })
}

fn banner(page: &DevicesPage, cx: &ViewCx<'_>) -> Option<View> {
    let device = page.devices().iter().find(|d| !d.call_state.is_empty())?;
    let ringing = device.call_state == "ringing";
    let live = ringing || device.call_state == "answered";
    let scale = &cx.theme.type_scale;
    let words = view::col(Key::named("magnetita-banner-words"))
        .child(view::text(
            Key::named("magnetita-banner-caption"),
            copy::devices::call_caption(&device.call_state),
            style(scale.caption, Weight::Regular, Role::TextLo),
        ))
        .child(view::text(
            Key::named("magnetita-banner-name"),
            &device.call_name,
            style(scale.row_title, Weight::Semibold, Role::TextHi),
        ))
        .grow();
    let one_row = cx.size.0 >= BANNER_ONE_ROW_MIN;
    let who = centred(view::row(Key::named("magnetita-banner-who")).gap(spacing::SM))
        .child(
            view::icon(Key::named("magnetita-banner-icon"), "phone", icon::MD)
                .tint(Role::GlyphDevice),
        )
        .child(words)
        .grow();
    let mut row = centred(view::row(Key::named("magnetita-banner-actions")).gap(spacing::SM));
    if ringing {
        row = row.child(with_icons(
            button(
                keys::call_mute(),
                copy::devices::MUTE,
                ButtonKind::Normal,
                true,
                cx,
            ),
            Some("bell-off"),
            None,
            Role::TextHi,
        ));
    }
    if live {
        row = row.child(with_icons(
            inked(
                button(
                    keys::call_hang_up(),
                    copy::devices::HANG_UP,
                    ButtonKind::Normal,
                    true,
                    cx,
                ),
                Role::Danger,
            ),
            Some("x"),
            None,
            Role::Danger,
        ));
    }
    if ringing {
        row = row.child(button(
            keys::call_answer(),
            copy::devices::ANSWER,
            ButtonKind::Main,
            true,
            cx,
        ));
    }
    let banner = full(view::col(Key::named("magnetita-banner")))
        .fill(Role::AccentSoft)
        .radius(radius::LG);
    Some(if one_row {
        centred(
            full(view::row(Key::named("magnetita-banner")))
                .height(BANNER_HEIGHT)
                .fill(Role::AccentSoft)
                .radius(radius::LG)
                .padding_xy(spacing::MD, 0.0)
                .gap(spacing::SM),
        )
        .child(who)
        .child(row)
    } else {
        let mut actions = row;
        actions.style.justify_content = taffy::JustifyContent::FLEX_END;
        banner
            .padding(spacing::MD)
            .gap(spacing::SM)
            .child(who)
            .child(full(actions))
    })
}

fn service_down(cx: &ViewCx<'_>) -> View {
    centred(
        surface(Key::named("magnetita-service-down"))
            .gap(spacing::SM)
            .padding(spacing::LG),
    )
    .child(
        view::icon(
            Key::named("magnetita-service-down-icon"),
            "circle-alert",
            icon::MD,
        )
        .tint(Role::Danger),
    )
    .child(view::text(
        Key::named("magnetita-service-down-text"),
        copy::devices::SERVICE_DOWN,
        style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
    ))
}

fn no_phone(cx: &ViewCx<'_>) -> View {
    surface(Key::named("magnetita-no-phone"))
        .child(view::text(
            Key::named("magnetita-no-phone-text"),
            copy::devices::NO_PHONE,
            style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
        ))
        .child(button(
            keys::pair_phone_empty(),
            copy::devices::PAIR_PHONE,
            ButtonKind::Main,
            true,
            cx,
        ))
}

fn kind_line(device: &Device) -> String {
    let kind = match device.device_type.as_str() {
        "phone" => copy::devices::KIND_PHONE,
        "tablet" => copy::devices::KIND_TABLET,
        other => other,
    };
    let place = if device.mounted && !device.mount_path.is_empty() {
        device.mount_path.as_str()
    } else {
        copy::devices::LOCAL_NETWORK
    };
    if kind.is_empty() {
        place.to_owned()
    } else {
        format!("{kind} · {place}")
    }
}

fn card(page: &DevicesPage, index: usize, device: &Device, cx: &ViewCx<'_>) -> View {
    let at = index as u64;
    let scale = &cx.theme.type_scale;
    let hovered = page.hover == Some(index);
    let (status, dot) = if device.connected {
        (copy::devices::CONNECTED, Role::Success)
    } else {
        (copy::devices::DISCONNECTED, Role::TextFaint)
    };
    let status_row = centred(view::row(Key::indexed("magnetita-card-status", at)).gap(spacing::SM))
        .child(
            view::col(Key::indexed("magnetita-card-dot", at))
                .size(
                    control::STATUS_INDICATOR_SIZE,
                    control::STATUS_INDICATOR_SIZE,
                )
                .radius(radius::PILL)
                .fill(dot),
        )
        .child(text(
            "magnetita-card-state",
            at,
            status,
            style(scale.caption, Weight::Regular, Role::TextLo),
        ));
    let mut words = view::col(Key::indexed("magnetita-card-words", at))
        .gap(2.0)
        .child(status_row)
        .child(text(
            "magnetita-card-name",
            at,
            &device.name,
            style(scale.row_title, Weight::Semibold, Role::TextHi),
        ))
        .child(text(
            "magnetita-card-kind",
            at,
            &kind_line(device),
            style(scale.caption, Weight::Regular, Role::TextLo),
        ))
        .grow();
    if !device.verification_key.is_empty() {
        words = words.child(view::text(
            Key::indexed("magnetita-card-verify", at),
            &format!("{}{}", copy::devices::VERIFY, device.verification_key),
            TextStyle {
                tabular: true,
                ..style(scale.caption, Weight::Regular, Role::TextLo)
            },
        ));
    }
    let mut tile = centred(
        view::col(Key::indexed("magnetita-card-tile", at))
            .size(TILE, TILE)
            .fill(Role::ControlFill)
            .radius(radius::MD),
    );
    tile.style.justify_content = JustifyContent::CENTER;
    let tile = tile.child(
        view::icon(Key::indexed("magnetita-card-glyph", at), "phone", icon::LG)
            .tint(Role::GlyphDevice),
    );
    let mut top = centred(view::row(Key::indexed("magnetita-card-top", at)).gap(spacing::MD))
        .child(tile)
        .child(words);
    if device.battery >= 0 {
        top = top.child(battery_ring(at, device, cx));
    }
    let mut actions =
        centred(view::row(Key::indexed("magnetita-card-actions", at)).gap(spacing::XS));
    if device.mounted {
        actions = actions.child(icon_button(
            keys::files(index),
            "folder-open",
            Label::new(copy::devices::OPEN_FILES),
            true,
            cx,
        ));
    }
    if !device.paired {
        actions = actions.child(icon_button(
            keys::pair_device(index),
            "key",
            Label::new(copy::devices::PAIR_DEVICE),
            true,
            cx,
        ));
    } else {
        actions = actions
            .child(icon_button(
                keys::ring(index),
                "bell",
                Label::new(copy::devices::RING),
                true,
                cx,
            ))
            .child(icon_button(
                keys::unpair(index),
                "unplug",
                Label::new(copy::devices::UNPAIR),
                true,
                cx,
            ));
    }
    let available = page.mirror.is_some() && device.connected;
    let active = page.mirror_active();
    let mut right = centred(
        view::row(Key::indexed("magnetita-card-mirror-row", at)).gap(spacing::XS),
    )
    .child(button(
        keys::mirror(index),
        if active {
            copy::devices::MIRROR_STOP
        } else {
            copy::devices::MIRROR_FULL
        },
        if active {
            ButtonKind::Normal
        } else {
            ButtonKind::Main
        },
        available,
        cx,
    ));
    if !active {
        right = right.child(with_icons(
            button(
                keys::mirror_app(index),
                copy::devices::MIRROR_APP,
                ButtonKind::Normal,
                available,
                cx,
            ),
            Some("app-window"),
            Some("chevron-down"),
            Role::TextHi,
        ));
    }
    right = right.child(icon_button(
        keys::mirror_menu(index),
        "settings",
        Label::new(copy::devices::MIRROR_SETTINGS),
        available,
        cx,
    ));
    right.style.flex_shrink = 0.0;
    let mut bottom = centred(view::row(Key::indexed("magnetita-card-bottom", at)))
        .child(actions)
        .child(view::row(Key::indexed("magnetita-card-fill", at)).grow())
        .child(right);
    bottom.style.justify_content = JustifyContent::SPACE_BETWEEN;
    // Narrow windows put the mirror buttons on a line of their own.
    bottom.style.flex_wrap = taffy::FlexWrap::Wrap;
    bottom.style.gap.height = taffy::LengthPercentage::length(spacing::SM);
    let mut node = surface(keys::card(index))
        .child(top)
        .child(full(
            view::row(Key::indexed("magnetita-card-line", at))
                .height(border::HAIRLINE)
                .fill(Role::Divider),
        ))
        .child(bottom);
    if available && !page.adb_ready() {
        node = node.child(no_adb_line(at, cx));
    }
    node.style.position = Position::Relative;
    if hovered {
        node = node
            .fill(Role::AccentSoft)
            .stroke(Role::Accent)
            .stroke_width(2.0)
            .child(drop_scrim(at, &device.name, cx));
    }
    node
}

/// The line under a card's buttons while the phone's adb does not answer.
fn no_adb_line(at: u64, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    centred(full(view::row(Key::indexed("magnetita-card-no-adb", at))).gap(spacing::SM))
        .child(
            view::icon(
                Key::indexed("magnetita-card-no-adb-icon", at),
                "circle-alert",
                icon::SM,
            )
            .tint(Role::TextLo),
        )
        .child(
            view::text(
                Key::indexed("magnetita-card-no-adb-text", at),
                copy::devices::NO_ADB,
                style(scale.row_secondary, Weight::Regular, Role::TextLo),
            )
            .max_width(
                (crate::app::column_width(cx.size.0) - 2.0 * spacing::LG - icon::SM - spacing::SM)
                    .max(0.0),
            )
            .grow(),
        )
}

/// The scrim over a card a file drag is over.
fn drop_scrim(at: u64, name: &str, cx: &ViewCx<'_>) -> View {
    let mut scrim = centred(
        view::row(Key::indexed("magnetita-card-scrim", at))
            .absolute(0.0, 0.0)
            .fill(Role::Scrim)
            .radius(radius::LG)
            .opacity(0.85),
    )
    .child(text(
        "magnetita-card-scrim-text",
        at,
        &copy::devices::drop_hint(name),
        style(
            cx.theme.type_scale.row_title,
            Weight::Semibold,
            Role::TextHi,
        ),
    ));
    scrim.style.inset.right = LengthPercentageAuto::length(0.0);
    scrim.style.inset.bottom = LengthPercentageAuto::length(0.0);
    scrim.style.justify_content = JustifyContent::CENTER;
    scrim
}

/// A ring `RING` px wide, filled `share` (0..=1) clockwise from the top.
fn ring_path(share: f32) -> ShapePath {
    let centre = RING / 2.0;
    let r = centre - RING_WIDTH / 2.0;
    let mut path = ShapePath::new();
    let steps = ((share * ARC_STEPS as f32).ceil() as usize).max(1);
    for step in 0..=steps {
        let sweep = share * step as f32 / steps as f32 * std::f32::consts::TAU;
        let angle = sweep - std::f32::consts::FRAC_PI_2;
        let (x, y) = (centre + r * angle.cos(), centre + r * angle.sin());
        if step == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path
}

fn battery_ring(at: u64, device: &Device, cx: &ViewCx<'_>) -> View {
    let share = (device.battery as f32 / 100.0).clamp(0.0, 1.0);
    let mut parts = vec![DrawPart {
        shape: DrawShape::Line {
            path: ring_path(0.9999),
            width: RING_WIDTH,
        },
        ink: Ink::of(Role::ControlFill),
    }];
    if share > 0.0 {
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path: ring_path(share),
                width: RING_WIDTH,
            },
            ink: Ink::of(Role::Success),
        });
    }
    let mut stack = centred(view::col(Key::indexed("magnetita-card-battery", at)).size(RING, RING));
    stack.style.justify_content = JustifyContent::CENTER;
    stack.style.position = Position::Relative;
    let mut ring = view::draw(Key::indexed("magnetita-card-ring-draw", at), parts)
        .size(RING, RING)
        .absolute(0.0, 0.0);
    ring.style.position = Position::Absolute;
    stack = stack.child(ring);
    if device.charging {
        stack = stack.child(
            view::icon(
                Key::indexed("magnetita-card-charging", at),
                "battery-charging",
                icon::SM,
            )
            .tint(Role::Success),
        );
    }
    stack.child(text(
        "magnetita-card-percent",
        at,
        &format!("{}%", device.battery),
        TextStyle {
            tabular: true,
            ..style(cx.theme.type_scale.caption, Weight::Semibold, Role::TextHi)
        },
    ))
}

fn code_row(cx: &ViewCx<'_>) -> View {
    let mut field = text_field(
        keys::code(),
        CODE_FIELD,
        copy::devices::PAIRING_CODE_PLACEHOLDER,
        None,
        true,
        cx,
    );
    field.style.size.width = taffy::Dimension::length(CODE_WIDTH);
    centred(view::row(Key::named("magnetita-code-row")).gap(spacing::SM))
        .child(view::text(
            Key::named("magnetita-code-label"),
            copy::devices::PAIRING_CODE,
            style(cx.theme.type_scale.row_title, Weight::Regular, Role::TextLo),
        ))
        .child(field)
        .child(button(
            keys::code_pair(),
            copy::devices::PAIR,
            ButtonKind::Main,
            true,
            cx,
        ))
}

/// `m:ss`, or `h:mm:ss`; `--:--` when unknown.
pub fn clock(ms: i64) -> String {
    if ms < 0 {
        return "--:--".to_owned();
    }
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{}:{s:02}", total / 60)
    }
}

fn media_card(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    let device = page.media_device();
    let scale = &cx.theme.type_scale;
    let has_media = device.is_some_and(|d| !d.media_player.is_empty());
    let mut card = centred(full(view::row(Key::named("magnetita-media"))))
        .radius(radius::LG)
        .padding(spacing::LG)
        .gap(spacing::LG);
    card.style.position = Position::Relative;
    let mut backdrop = view::shade(
        Key::named("magnetita-media-backdrop"),
        ShadeAxis::Diagonal,
        vec![
            (0.0, Role::MediaSurfaceStart, 1.0),
            (0.5, Role::MediaSurfaceMid, 1.0),
            (1.0, Role::MediaSurfaceEnd, 1.0),
        ],
        radius::LG,
    )
    .absolute(0.0, 0.0);
    backdrop.style.inset.right = LengthPercentageAuto::length(0.0);
    backdrop.style.inset.bottom = LengthPercentageAuto::length(0.0);
    card = card.child(backdrop);
    let (title, line) = match device {
        Some(device) if has_media => {
            let title = [
                &device.media_title,
                &device.media_now_playing,
                &device.media_player,
            ]
            .into_iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_default();
            let line = match (device.media_artist.as_str(), device.media_album.as_str()) {
                ("", album) => album.to_owned(),
                (artist, "") => artist.to_owned(),
                (artist, album) => format!("{artist} · {album}"),
            };
            (title, line)
        }
        _ => (
            copy::devices::NOTHING_PLAYING.to_owned(),
            copy::devices::CONTROLS_AUDIO.to_owned(),
        ),
    };
    let mut artwork = centred(
        view::shade(
            Key::named("magnetita-media-art"),
            ShadeAxis::Diagonal,
            vec![
                (0.0, Role::MediaArtworkStart, 1.0),
                (0.5, Role::MediaArtworkMid, 1.0),
                (1.0, Role::MediaArtworkEnd, 1.0),
            ],
            radius::MD,
        )
        .size(ARTWORK.0, ARTWORK.1),
    );
    artwork.style.justify_content = JustifyContent::CENTER;
    let artwork = artwork.child(
        view::icon(Key::named("magnetita-media-art-icon"), "music", icon::LG).tint(Role::TextLo),
    );
    let mut words = view::col(Key::named("magnetita-media-words"))
        .gap(spacing::XS)
        .child(view::text(
            Key::named("magnetita-media-caption"),
            if has_media {
                copy::devices::NOW_PLAYING
            } else {
                copy::devices::MEDIA_CONTROL
            },
            style(scale.mini, Weight::Semibold, Role::TextLo),
        ))
        .child(view::text(
            Key::named("magnetita-media-title"),
            &title,
            style(scale.row_title, Weight::Semibold, Role::TextHi),
        ))
        .child(view::text(
            Key::named("magnetita-media-line"),
            &line,
            style(scale.caption, Weight::Regular, Role::TextLo),
        ))
        .grow();
    if let Some(device) = device.filter(|_| has_media) {
        words = words.child(progress(device, cx));
    }
    card = card.child(artwork).child(words);
    let playing = device.is_some_and(|d| d.media_playing);
    let can = |f: fn(&Device) -> bool| device.is_some_and(f);
    let controls = centred(view::row(Key::named("magnetita-media-controls")).gap(spacing::XS))
        .child(icon_button(
            keys::previous(),
            "media-skip-back",
            Label::new(copy::devices::PREVIOUS),
            can(|d| d.media_can_previous),
            cx,
        ))
        .child(play_disc(
            playing,
            can(|d| {
                if d.media_playing {
                    d.media_can_pause
                } else {
                    d.media_can_play
                }
            }),
        ))
        .child(icon_button(
            keys::next(),
            "media-skip-forward",
            Label::new(copy::devices::NEXT),
            can(|d| d.media_can_next),
            cx,
        ));
    card.child(controls)
}

fn play_disc(playing: bool, enabled: bool) -> View {
    let (glyph, name) = if playing {
        ("media-pause-fill", copy::devices::PAUSE)
    } else {
        ("media-play-fill", copy::devices::PLAY)
    };
    let mut disc = centred(
        view::col(keys::play_pause())
            .size(DISC, DISC)
            .fill(Role::TextHi)
            .radius(DISC / 2.0)
            .label(name)
            .opacity(if enabled { 1.0 } else { 0.4 }),
    )
    .child(
        view::icon(Key::named("magnetita-media-disc-glyph"), glyph, icon::MD).tint(Role::Canvas),
    );
    disc.style.justify_content = JustifyContent::CENTER;
    if enabled {
        disc.interactive().focusable()
    } else {
        disc
    }
}

fn progress(device: &Device, cx: &ViewCx<'_>) -> View {
    let (position, length, kind) = projection::progress_fields(device);
    let small = style(cx.theme.type_scale.mini, Weight::Regular, Role::TextLo);
    match kind {
        "live" => view::text(
            Key::named("magnetita-media-live"),
            copy::devices::LIVE,
            style(cx.theme.type_scale.mini, Weight::Semibold, Role::TextHi),
        ),
        "finite" => {
            let share = (position as f32 / length.max(1) as f32).clamp(0.0, 1.0);
            let track = full(
                view::row(Key::named("magnetita-media-track"))
                    .height(4.0)
                    .fill(Role::MediaProgressTrack)
                    .radius(2.0),
            )
            .child(
                view::row(Key::named("magnetita-media-fill"))
                    .height(4.0)
                    .width(0.0)
                    .fill(Role::MediaProgress)
                    .radius(2.0),
            );
            let mut track = track;
            if let Some(fill) = track.children.first_mut() {
                fill.style.size.width = taffy::Dimension::percent(share);
            }
            full(view::col(Key::named("magnetita-media-progress")).gap(4.0))
                .child(track)
                .child(
                    full(view::row(Key::named("magnetita-media-times")))
                        .child(
                            view::text(
                                Key::named("magnetita-media-position"),
                                &clock(position),
                                TextStyle {
                                    tabular: true,
                                    ..small
                                },
                            )
                            .grow(),
                        )
                        .child(view::text(
                            Key::named("magnetita-media-length"),
                            &clock(length),
                            TextStyle {
                                tabular: true,
                                ..small
                            },
                        )),
                )
        }
        _ => view::row(Key::named("magnetita-media-none")),
    }
}

fn activity_card(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut card = surface(Key::named("magnetita-activity"))
        .gap(spacing::SM)
        .child(
            full(view::row(Key::named("magnetita-activity-head")))
                .child(
                    view::text(
                        Key::named("magnetita-activity-title"),
                        copy::devices::ACTIVITY,
                        style(scale.mini, Weight::Semibold, Role::TextFaint),
                    )
                    .grow(),
                )
                .child(view::text(
                    Key::named("magnetita-activity-day"),
                    copy::devices::TODAY,
                    style(scale.caption, Weight::Regular, Role::TextLo),
                )),
        );
    match &page.log {
        None => {
            card = card.child(view::text(
                Key::named("magnetita-activity-down"),
                copy::devices::ACTIVITY_DOWN,
                style(scale.body, Weight::Regular, Role::TextLo),
            ));
        }
        Some(log) if log.is_empty() => {
            card = card.child(view::text(
                Key::named("magnetita-activity-empty"),
                copy::devices::NO_ACTIVITY,
                style(scale.body, Weight::Regular, Role::TextLo),
            ));
        }
        Some(log) => {
            let clock = Clock::system();
            for (index, entry) in log.iter().rev().enumerate() {
                card = card.child(activity_row(index as u64, entry, clock, cx));
            }
        }
    }
    card
}

fn activity_row(at: u64, entry: &LogEntry, clock: Clock, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut row = centred(
        full(view::row(Key::indexed("magnetita-activity-row", at)))
            .height(ACTIVITY_ROW)
            .gap(spacing::SM),
    );
    if entry.failure {
        row = row.child(
            view::icon(
                Key::indexed("magnetita-activity-alert", at),
                "circle-alert",
                icon::SM,
            )
            .tint(Role::Danger),
        );
    }
    row.child(
        text(
            "magnetita-activity-line",
            at,
            &format!("{} — {}", entry.device, entry.message),
            style(
                scale.body,
                Weight::Regular,
                if entry.failure {
                    Role::Danger
                } else {
                    Role::TextHi
                },
            ),
        )
        .grow(),
    )
    .child(text(
        "magnetita-activity-time",
        at,
        &time_label(u64::try_from(entry.time_ms).unwrap_or(0), clock),
        TextStyle {
            tabular: true,
            ..style(scale.caption, Weight::Regular, Role::TextLo)
        },
    ))
}

pub(super) fn pairing_dialog(page: &DevicesPage, cx: &ViewCx<'_>) -> Option<View> {
    let pairing = page.pairing.as_ref()?;
    let scale = &cx.theme.type_scale;
    let mut dialog = view::col(Key::named("magnetita-pairing")).gap(spacing::MD);
    dialog.style.align_items = AlignItems::CENTER;
    dialog = dialog
        .child(view::text(
            Key::named("magnetita-pairing-title"),
            copy::devices::PAIR_PHONE,
            style(scale.title, Weight::Semibold, Role::TextHi),
        ))
        .child(qr_modules(
            Key::named("magnetita-pairing-qr"),
            &pairing.modules,
            pairing.side,
            QR_SIDE,
        ));
    let line = match (&pairing.arrived, pairing.expired()) {
        (Some(name), _) => copy::devices::pairing_arrived(name),
        (None, true) => copy::devices::PAIRING_EXPIRED.to_owned(),
        (None, false) => copy::devices::pairing_scan(pairing.seconds_left),
    };
    dialog = dialog.child(view::text(
        Key::named("magnetita-pairing-line"),
        &line,
        style(scale.row_secondary, Weight::Regular, Role::TextLo),
    ));
    let mut buttons = view::row(Key::named("magnetita-pairing-buttons")).gap(spacing::SM);
    buttons.style.padding.top = LengthPercentage::length(spacing::XS);
    buttons = buttons.child(button(
        keys::pairing_close(),
        copy::devices::PAIRING_CLOSE,
        ButtonKind::Cancel,
        true,
        cx,
    ));
    buttons = buttons.child(button(
        keys::pairing_again(),
        copy::devices::PAIRING_AGAIN,
        if pairing.expired() {
            ButtonKind::Main
        } else {
            ButtonKind::Normal
        },
        true,
        cx,
    ));
    Some(dialog.child(buttons))
}
