//! The views of Dispositivos: the banner, the cards, the media and activity
//! cards and the pairing dialog (boards `Main`, `A-estados` of the preview).

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        button, check_capsule_mark, equalizer, icon_button, ringing_bell, row, segmented,
        tool_button, ButtonKind, Label,
    },
    qr::qr as qr_modules,
    Glide, View, ViewCx,
};
use std::time::Duration;

use celestina_app_pieces::{state, State};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, radius};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, ShadeAxis, WaveShape};
use magnetita_client::{
    devices::{Device, LogEntry},
    projection,
};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto, Position};

use super::{keys, picker, DevicesPage};
use crate::{
    copy,
    inbox::{time_label, Clock},
    look::{centred, full, inked, style, with_icons},
    source::Link,
};

/// Between the lines of one row, and between the rows of a list.
const LINE_GAP: f32 = 2.0;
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
/// The ring runs to a new charge over this long.
const RING_GLIDE: Duration = Duration::from_millis(200);
/// The media progress runs to each new position over this long: the
/// phone reports one a second, so the wave moves on without stopping.
const PROGRESS_GLIDE: Duration = Duration::from_secs(1);
/// The media card's height (board `Dispositivos-2`). Token candidate.
const MEDIA_HEIGHT: f32 = 208.0;
/// The play and pause disc. Token candidate.
const DISC: f32 = 44.0;
/// The media card's inset for its chips, texts and progress. Token candidate.
const MEDIA_SIDE: f32 = 20.0;
const MEDIA_CORNER: f32 = 12.0;
/// The note of a card with no cover.
const NOTE: f32 = 48.0;
const CHIP_HEIGHT: f32 = 24.0;
const CHIP_PAD: f32 = 10.0;
/// Where the title, the artist, the controls and the progress sit in the card.
const MEDIA_TITLE_Y: f32 = 112.0;
const MEDIA_ARTIST_Y: f32 = 138.0;
const MEDIA_CONTROLS_Y: f32 = 112.0;
const MEDIA_PROGRESS_Y: f32 = 172.0;
const MEDIA_PROGRESS_HEIGHT: f32 = 24.0;
/// The veil over the cover: offsets down the card and the share of the media
/// scrim's alpha there, as the Now Bar's.
const VEIL: [(f32, f32); 5] = [
    (0.0, 0.5625),
    (0.24, 0.125),
    (0.36, 0.1875),
    (0.54, 0.9),
    (1.0, 1.0),
];
/// How wide a share of the card the player chip may take.
const PLAYER_CHIP_SHARE: f32 = 0.5;
/// A row of the wireless-mirror line under a card. Token candidate.
const WIRELESS_ROW: f32 = 44.0;
/// An activity row's height. Token candidate.
const ACTIVITY_ROW: f32 = 32.0;
/// The QR's side in the pairing dialog. Token candidate.
const QR_SIDE: f32 = 200.0;
/// Segments of a ring's arc.
const ARC_STEPS: usize = 48;

fn text(key: &str, index: u64, s: &str, style: TextStyle) -> View {
    view::text(Key::indexed(key, index), s, style)
}

/// A level 1 surface in the page column.
fn surface(key: Key, cx: &ViewCx<'_>) -> View {
    full(
        view::col(key)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(cx.theme.spacing.lg)
            .gap(cx.theme.spacing.md),
    )
}

pub(super) fn page(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    if matches!(page.link, Link::Down(_)) {
        return service_down(cx);
    }
    let width = crate::app::content_width(cx.theme, cx.size.0);
    // The banner and the notice are not cards: they go above them, full width.
    let mut above: Vec<View> = Vec::new();
    above.extend(banner(page, cx));
    if let Some(notice) = page.notice() {
        above.push(view::text(
            keys::notice(),
            notice,
            style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ),
        ));
    }
    let count = card_count(page);
    // Each card with a weight in rows, so the columns come out level.
    let mut cards: Vec<(View, usize)> = Vec::new();
    match &page.link {
        Link::Waiting | Link::Down(_) => {}
        Link::Up(devices) if devices.is_empty() => cards.push((no_phone(cx), 1)),
        Link::Up(devices) => {
            for (index, device) in devices.iter().enumerate() {
                cards.push((card(page, index, device, cx), 2));
            }
        }
    }
    if matches!(page.link, Link::Up(_)) {
        cards.push((media_card(page, count, cx), 2));
    }
    cards.push((activity_card(page, cx), 3));
    above.push(celestina_app::page::cards("magnetita", width, cards));
    celestina_app::page::stack("magnetita-devices", width, above)
}

/// How many cards the page puts in its columns: one per phone (or the empty
/// card), the media card with a link, the activity card.
fn card_count(page: &DevicesPage) -> usize {
    let phones = match &page.link {
        Link::Waiting | Link::Down(_) => 0,
        Link::Up(devices) => devices.len().max(1) + 1,
    };
    phones + 1
}

/// The trailing button of the top bar.
pub(super) fn pair_button(page: &DevicesPage, cx: &ViewCx<'_>) -> Option<View> {
    matches!(page.link, Link::Up(_)).then(|| {
        tool_button(
            keys::pair_phone(),
            "link",
            Label::new(copy::devices::PAIR_PHONE),
            false,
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
    let who = centred(view::row(Key::named("magnetita-banner-who")).gap(cx.theme.spacing.sm))
        .child(
            view::icon(Key::named("magnetita-banner-icon"), "phone", icon::MD)
                .tint(Role::GlyphDevice),
        )
        .child(words)
        .grow();
    let mut row =
        centred(view::row(Key::named("magnetita-banner-actions")).gap(cx.theme.spacing.sm));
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
            cx.theme.spacing.xs,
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
            cx.theme.spacing.xs,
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
        .radius(cx.theme.radius_lg)
        .fades_in();
    Some(if one_row {
        centred(
            full(view::row(Key::named("magnetita-banner")))
                .height(BANNER_HEIGHT)
                .fill(Role::AccentSoft)
                .radius(cx.theme.radius_lg)
                .padding_xy(cx.theme.spacing.md, 0.0)
                .gap(cx.theme.spacing.sm)
                .fades_in(),
        )
        .child(who)
        .child(row)
    } else {
        let mut actions = row;
        actions.style.justify_content = taffy::JustifyContent::FLEX_END;
        banner
            .padding(cx.theme.spacing.md)
            .gap(cx.theme.spacing.sm)
            .child(who)
            .child(full(actions))
    })
}

/// The page while the daemon does not answer: the state as the welcome of
/// an empty window, with nothing to do from it.
fn service_down(cx: &ViewCx<'_>) -> View {
    let spec = State {
        icon: "unplug",
        busy: false,
        phrase: copy::SERVICE_UNAVAILABLE,
        explanation: Some(copy::devices::SERVICE_DOWN),
        action: None,
    };
    let content = state("magnetita-devices", spec, cx);
    crate::app::single(cx.theme, content, cx.size.0)
}

fn no_phone(cx: &ViewCx<'_>) -> View {
    let pair = button(
        keys::pair_phone_empty(),
        copy::devices::PAIR_PHONE,
        ButtonKind::Main,
        true,
        cx,
    );
    let spec = State {
        icon: "phone",
        busy: false,
        phrase: copy::devices::NO_PHONE,
        explanation: None,
        action: Some(pair),
    };
    surface(Key::named("magnetita-no-phone"), cx).child(state("magnetita-no-phone", spec, cx))
}

/// The line under a device's name: how it is connected, never a path.
fn second_line(device: &Device) -> String {
    if device.connected {
        return if device.address.is_empty() {
            copy::devices::WIFI.to_owned()
        } else {
            format!("{} · {}", copy::devices::WIFI, device.address)
        };
    }
    match device.device_type.as_str() {
        "phone" => copy::devices::KIND_PHONE,
        "tablet" => copy::devices::KIND_TABLET,
        other => other,
    }
    .to_owned()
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
    let status_row =
        centred(view::row(Key::indexed("magnetita-card-status", at)).gap(cx.theme.spacing.sm))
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
        .gap(LINE_GAP)
        .child(status_row)
        .child(
            text(
                "magnetita-card-name",
                at,
                &device.name,
                style(scale.row_title, Weight::Semibold, Role::TextHi),
            )
            .elide(),
        )
        .child(
            text(
                "magnetita-card-kind",
                at,
                &second_line(device),
                style(scale.caption, Weight::Regular, Role::TextLo),
            )
            .elide(),
        )
        .grow()
        .min_width(0.0);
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
            .radius(cx.theme.radius_md),
    );
    tile.style.justify_content = JustifyContent::CENTER;
    let tile = tile.child(
        view::icon(Key::indexed("magnetita-card-glyph", at), "phone", icon::LG)
            .tint(Role::GlyphDevice),
    );
    let mut top =
        centred(view::row(Key::indexed("magnetita-card-top", at)).gap(cx.theme.spacing.md))
            .child(tile)
            .child(words);
    if device.battery >= 0 {
        top = top.child(battery_ring(at, device, cx));
    }
    let mut actions =
        centred(view::row(Key::indexed("magnetita-card-actions", at)).gap(cx.theme.spacing.xs));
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
        let mut bell = icon_button(
            keys::ring(index),
            "bell",
            Label::new(copy::devices::RING),
            true,
            cx,
        );
        let ringing = page.ringing.as_deref() == Some(device.id.as_str());
        if let Some(glyph) = bell.children.first_mut() {
            *glyph = ringing_bell(Key::named("icon"), icon::SM, Role::TextHi, ringing, cx);
        }
        actions = actions.child(bell).child(icon_button(
            keys::unpair(index),
            "unplug",
            Label::new(copy::devices::UNPAIR),
            true,
            cx,
        ));
    }
    let available = page.mirror.is_some() && device.connected;
    let active = page.mirror_active();
    let mut right =
        centred(view::row(Key::indexed("magnetita-card-mirror-row", at)).gap(cx.theme.spacing.xs))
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
            cx.theme.spacing.xs,
        ));
    }
    right = right.child(icon_button(
        keys::mirror_menu(index),
        "settings",
        Label::new(copy::devices::MIRROR_OPTIONS),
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
    bottom.style.gap.height = taffy::LengthPercentage::length(cx.theme.spacing.sm);
    let mut node = surface(keys::card(index), cx)
        .child(top)
        .child(full(
            view::row(Key::indexed("magnetita-card-line", at))
                .height(border::HAIRLINE)
                .fill(Role::Divider),
        ))
        .child(bottom);
    if available && !page.adb_ready() {
        node = node.child(wireless_row(index, cx));
    }
    node.style.position = Position::Relative;
    if hovered {
        // The drop highlight is painted by the app: a compositor plate would hide it.
        node.glass_plate = false;
        node = node
            .fill(Role::AccentSoft)
            .stroke(Role::Accent)
            .stroke_width(2.0)
            .child(drop_scrim(at, &device.name, cx));
    }
    node
}

/// The short row under a card's buttons while the phone's adb does not
/// answer: the wireless mirror is not paired, and `Vincular` pairs it.
fn wireless_row(index: usize, cx: &ViewCx<'_>) -> View {
    let at = index as u64;
    let scale = &cx.theme.type_scale;
    let line = |key: &str, text: &str, role: Role| {
        view::text(
            Key::indexed(key, at),
            text,
            style(scale.row_secondary, Weight::Regular, role),
        )
    };
    let words = centred(
        view::row(Key::indexed("magnetita-card-wireless-words", at)).gap(cx.theme.spacing.xs),
    )
    .child(line(
        "magnetita-card-wireless-label",
        copy::devices::WIRELESS_ROW,
        Role::TextHi,
    ))
    .child(line(
        "magnetita-card-wireless-state",
        copy::devices::UNPAIRED,
        Role::TextLo,
    ))
    .grow();
    centred(
        full(view::row(Key::indexed("magnetita-card-wireless", at)))
            .height(WIRELESS_ROW)
            .padding_xy(cx.theme.spacing.md, 0.0)
            .gap(cx.theme.spacing.md)
            .radius(cx.theme.radius_md)
            .fill(Role::Card),
    )
    .child(
        view::icon(
            Key::indexed("magnetita-card-wireless-icon", at),
            "wifi",
            icon::SM,
        )
        .tint(Role::TextLo),
    )
    .child(words)
    .child(button(
        keys::adb_pair(index),
        copy::devices::PAIR,
        ButtonKind::Normal,
        true,
        cx,
    ))
}

/// The scrim over a card a file drag is over.
fn drop_scrim(at: u64, name: &str, cx: &ViewCx<'_>) -> View {
    let mut scrim = centred(
        view::row(Key::indexed("magnetita-card-scrim", at))
            .absolute(0.0, 0.0)
            .fill(Role::Scrim)
            .radius(cx.theme.radius_lg)
            .opacity(0.85)
            .fades_in(),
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
    let share = cx.glide(
        Key::indexed("magnetita-card-ring-draw", at),
        0,
        (device.battery as f32 / 100.0).clamp(0.0, 1.0),
        Glide::standard(RING_GLIDE),
    );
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
            .tint(Role::Success)
            .fades_in(),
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

/// One chip over the cover: text in a pill on the scrim fill, `lead` before
/// the name and `trail` after it.
fn chip(
    key: &str,
    name: &str,
    lead: Option<View>,
    trail: Option<View>,
    max: f32,
    cx: &ViewCx<'_>,
) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let mut chip = centred(view::row(Key::named(key)))
        .height(CHIP_HEIGHT)
        .padding_xy(CHIP_PAD, 0.0)
        .max_width(max)
        .gap(cx.theme.spacing.sm)
        .radius(CHIP_HEIGHT / 2.0)
        .fill(Role::Scrim);
    if let Some(lead) = lead {
        chip = chip.child(lead);
    }
    chip = chip.child(
        view::text(
            Key::indexed(key, 1),
            name,
            style(size, Weight::Semibold, Role::TextHi),
        )
        .elide()
        .min_width(0.0),
    );
    if let Some(trail) = trail {
        chip = chip.child(trail);
    }
    chip
}

fn media_card(page: &DevicesPage, cards: usize, cx: &ViewCx<'_>) -> View {
    let device = page.media_device();
    let scale = &cx.theme.type_scale;
    let has_media = device.is_some_and(|d| !d.media_player.is_empty());
    let width = crate::app::card_width(cx.theme, cx.size.0, cards);
    let inner = (width - 2.0 * MEDIA_SIDE).max(0.0);
    let mut card = full(view::col(Key::named("magnetita-media")))
        .height(MEDIA_HEIGHT)
        .radius(cx.theme.radius_lg)
        .clip();
    card.style.position = Position::Relative;
    // The cover fills the card; without one, the gradient of the tokens.
    let cover = match page.cover.handle {
        Some(handle) => view::picture(
            Key::named("magnetita-media-cover"),
            handle.id,
            handle.size,
            cx.theme.radius_lg,
        )
        .size(width, MEDIA_HEIGHT)
        .absolute(0.0, 0.0),
        None => view::shade(
            Key::named("magnetita-media-backdrop"),
            ShadeAxis::Diagonal,
            vec![
                (0.0, Role::MediaArtworkStart, 1.0),
                (0.55, Role::MediaArtworkMid, 1.0),
                (1.0, Role::MediaArtworkEnd, 1.0),
            ],
            cx.theme.radius_lg,
        )
        .size(width, MEDIA_HEIGHT)
        .absolute(0.0, 0.0),
    };
    card = card.child(cover);
    if page.cover.handle.is_none() {
        card = card.child(
            view::icon(Key::named("magnetita-media-art-icon"), "music", NOTE)
                .tint(Role::TextHi)
                .opacity(0.8)
                .absolute((width - NOTE) / 2.0, 36.0),
        );
    }
    card = card.child(
        view::shade(
            Key::named("magnetita-media-veil"),
            ShadeAxis::Down,
            VEIL.iter()
                .map(|&(offset, share)| (offset, Role::MediaScrim, share))
                .collect(),
            cx.theme.radius_lg,
        )
        .size(width, MEDIA_HEIGHT)
        .absolute(0.0, 0.0),
    );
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
    let playing = device.is_some_and(|d| d.media_playing);
    // The chips: the player with its equalizer on the left, the phone on the right.
    let room = width - 2.0 * MEDIA_CORNER - cx.theme.spacing.sm;
    let player_max = room * PLAYER_CHIP_SHARE;
    let player = device
        .filter(|_| has_media)
        .map_or(copy::devices::NO_PLAYER, |d| d.media_player.as_str());
    let player_chip = chip(
        "magnetita-media-player",
        player,
        Some(
            view::icon(
                Key::named("magnetita-media-player-icon"),
                "media-play-fill",
                icon::SM,
            )
            .tint(Role::TextHi),
        ),
        has_media.then(|| equalizer(Key::named("magnetita-media-eq"), Role::Success, playing, cx)),
        player_max,
        cx,
    )
    .absolute(MEDIA_CORNER, MEDIA_CORNER);
    card = card.child(player_chip);
    if let Some(device) = device {
        let mut name = chip(
            "magnetita-media-device",
            &device.name,
            None,
            None,
            room - player_max,
            cx,
        )
        .absolute(0.0, MEDIA_CORNER);
        name.style.inset.left = LengthPercentageAuto::auto();
        name.style.inset.right = LengthPercentageAuto::length(MEDIA_CORNER);
        card = card.child(name);
    }
    // The transport, on the right; the words take what it leaves.
    let can = |f: fn(&Device) -> bool| device.is_some_and(f);
    let controls_width = 2.0 * control::ICON_BUTTON_SIZE + DISC + 2.0 * cx.theme.spacing.sm;
    let mut controls =
        centred(view::row(Key::named("magnetita-media-controls")).gap(cx.theme.spacing.sm))
            .absolute(0.0, MEDIA_CONTROLS_Y)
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
    controls.style.inset.left = LengthPercentageAuto::auto();
    controls.style.inset.right = LengthPercentageAuto::length(MEDIA_SIDE);
    let words = (inner - controls_width - cx.theme.spacing.lg).max(0.0);
    let title_size = scale.row_title;
    card = card
        .child(
            view::marquee(
                Key::named("magnetita-media-title"),
                &title.replace('\n', " "),
                style(title_size, Weight::Semibold, Role::TextHi),
                playing,
            )
            .size(words, title_size * 1.4)
            .absolute(MEDIA_SIDE, MEDIA_TITLE_Y),
        )
        .child(
            view::text(
                Key::named("magnetita-media-line"),
                &line,
                style(scale.body, Weight::Regular, Role::MediaProgress),
            )
            .elide()
            .width(words)
            .absolute(MEDIA_SIDE, MEDIA_ARTIST_Y),
        )
        .child(controls);
    card.child(progress(device.filter(|_| has_media), playing, inner, cx))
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

/// The wave progress with the elapsed time before it and the length after it.
fn progress(device: Option<&Device>, playing: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let (position, length, kind) = device.map_or((-1, -1, "none"), projection::progress_fields);
    let small = TextStyle {
        tabular: true,
        ..style(
            cx.theme.type_scale.caption,
            Weight::Regular,
            Role::MediaProgress,
        )
    };
    let (elapsed, total, target) = match kind {
        "finite" => (
            clock(position),
            clock(length),
            (position as f32 / length.max(1) as f32).clamp(0.0, 1.0),
        ),
        "live" => (copy::devices::LIVE.to_owned(), String::new(), 1.0),
        _ => (String::new(), String::new(), 0.0),
    };
    let share = cx.glide(
        Key::named("magnetita-media-waves"),
        0,
        target,
        Glide::linear(PROGRESS_GLIDE),
    );
    let waves = view::waves(
        Key::named("magnetita-media-waves"),
        playing,
        WaveShape::Progress { fraction: share },
    )
    .height(MEDIA_PROGRESS_HEIGHT)
    .grow();
    let mut row = centred(view::row(Key::named("magnetita-media-progress")))
        .absolute(MEDIA_SIDE, MEDIA_PROGRESS_Y)
        .size(width, MEDIA_PROGRESS_HEIGHT)
        .gap(cx.theme.spacing.sm);
    if !elapsed.is_empty() {
        row = row.child(view::text(
            Key::named("magnetita-media-position"),
            &elapsed,
            small,
        ));
    }
    row = row.child(waves);
    if !total.is_empty() {
        row = row.child(view::text(
            Key::named("magnetita-media-length"),
            &total,
            small,
        ));
    }
    row
}

fn activity_card(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut card = surface(Key::named("magnetita-activity"), cx)
        .gap(cx.theme.spacing.sm)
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
            .gap(cx.theme.spacing.sm),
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
        .elide()
        .grow()
        .min_width(0.0),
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
    let mut dialog = view::col(Key::named("magnetita-pairing")).gap(cx.theme.spacing.md);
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
    dialog = dialog.child(
        view::text(
            Key::named("magnetita-pairing-line"),
            &line,
            style(scale.row_secondary, Weight::Regular, Role::TextLo),
        )
        .wrap()
        .max_width(picker::content_width(cx.theme, cx.size.0)),
    );
    let mut buttons = view::row(Key::named("magnetita-pairing-buttons")).gap(cx.theme.spacing.sm);
    buttons.style.padding.top = LengthPercentage::length(cx.theme.spacing.xs);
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

/// The mirror's options, a panel in the window's modal slot (board
/// `Dispositivos-2`): sound as a segment, the phone's screen as a switch and
/// the way to pair the wireless mirror.
pub(super) fn options_panel(page: &DevicesPage, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let audio = page.option("audio", "phone");
    let screen_off = page.option("screenOff", "false") == "true";
    let label = |key: &'static str, text: &str| {
        view::text(
            Key::named(key),
            text,
            style(scale.body, Weight::Regular, Role::TextHi),
        )
        .grow()
    };
    let lead = |key: &'static str, name: &'static str| {
        view::icon(Key::named(key), name, icon::MD).tint(Role::TextLo)
    };
    let sound = centred(full(
        view::row(Key::named("magnetita-options-sound-row")).gap(cx.theme.spacing.md),
    ))
    .child(lead("magnetita-options-sound-icon", "media-volume"))
    .child(label("magnetita-options-sound-label", copy::devices::SOUND))
    .child(segmented(
        keys::sound(),
        &[copy::devices::SOUND_PHONE, copy::devices::SOUND_PC],
        usize::from(audio == "desktop"),
        cx,
    ));
    let screen = row(
        keys::screen_off(),
        vec![
            lead("magnetita-options-screen-icon", "monitor"),
            label("magnetita-options-screen-label", copy::devices::SCREEN_OFF),
            check_capsule_mark(
                keys::screen_off(),
                Key::named("magnetita-options-screen-mark"),
                screen_off,
                true,
                cx,
            ),
        ],
        RowState::Control,
        cx,
    )
    .label(copy::devices::SCREEN_OFF.to_owned());
    let wireless = centred(full(
        view::row(Key::named("magnetita-options-wireless-row")).gap(cx.theme.spacing.md),
    ))
    .child(lead("magnetita-options-wireless-icon", "wifi"))
    .child(label(
        "magnetita-options-wireless-label",
        copy::devices::WIRELESS,
    ))
    .child(button(
        keys::options_pair(),
        copy::devices::PAIR,
        ButtonKind::Normal,
        true,
        cx,
    ));
    let mut panel = full(view::col(Key::named("magnetita-options")).gap(cx.theme.spacing.md))
        .child(sound)
        .child(full(screen))
        .child(full(
            view::row(Key::named("magnetita-options-rule"))
                .height(border::HAIRLINE)
                .fill(Role::Divider),
        ))
        .child(wireless);
    if page.mirror_active() {
        panel = panel.child(view::text(
            Key::named("magnetita-options-note"),
            copy::devices::MIRROR_OPEN,
            style(scale.caption, Weight::Regular, Role::TextLo),
        ));
    }
    panel
}
