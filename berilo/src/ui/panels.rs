//! The shield panel under the address bar and the downloads panel over the
//! sidebar's bottom row, and the downloads button with its progress ring.

use berilo_core::download::Class;
use berilo_engine::DownloadState;
use celestina_app::{
    controls::{check_capsule_mark, icon_button, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, ShapePath, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, View};

use super::{
    centred, glyph, k_downloads,
    safety::{
        k_dl_action, k_dl_clear, k_dl_folder, k_panel, k_shield_blocking, k_shield_dark, Panel,
    },
    sheets::anchor,
    sidebar::SECTION_GAP,
    text_style, Ui, BOTTOM_ROW, POPOVER_PAD, POPOVER_RADIUS, POPOVER_ROW,
};
use crate::{
    copy,
    downloads::{self, Row},
    guard::ShieldInfo,
};

pub const SHIELD_WIDTH: f32 = 400.0;
pub const DOWNLOADS_WIDTH: f32 = 440.0;
const DL_HEADER: f32 = 48.0;
const DL_ROW: f32 = 64.0;
/// Width the lines of a row wrap at.
const DL_TEXT: f32 = 290.0;
/// Rows the downloads panel lists, newest first.
pub const DL_MAX_ROWS: usize = 8;
const DL_BAR_WIDTH: f32 = 120.0;
const RING_SIZE: f32 = 32.0;
const RING_RADIUS: f32 = 13.0;
const RING_WIDTH: f32 = 2.0;

fn panel(width: f32) -> View {
    view::col(k_panel())
        .fill(Role::Card)
        .glass_plate()
        .radius(POPOVER_RADIUS)
        .padding(POPOVER_PAD)
        .width(width)
        .fades_in()
}

fn switch_row(
    key: Key,
    icon: &'static str,
    title: &str,
    hint: &str,
    on: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let mut row = centred(view::row(key))
        .height(POPOVER_ROW + 8.0)
        .radius(10.0)
        .padding_xy(10.0, 0.0)
        .gap(10.0)
        .child(glyph(Key::named("switch-icon"), icon, 20.0, Role::TextHi))
        .child(
            view::col(Key::named("switch-text"))
                .grow()
                .child(view::text(
                    Key::named("switch-title"),
                    title,
                    text_style(
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ),
                ))
                .child(view::text(
                    Key::named("switch-hint"),
                    hint,
                    text_style(
                        cx.theme.type_scale.caption,
                        Weight::Regular,
                        Role::TextFaint,
                    ),
                )),
        )
        .child(check_capsule_mark(
            key,
            Key::indexed("switch-capsule", u64::from(icon.len() as u32)),
            on,
            enabled,
            cx,
        ));
    if enabled {
        row = row.interactive().focusable();
    }
    row
}

/// The shield panel: the site and its two switches. The blocked count is
/// not shown: the engine does not report one.
pub fn shield(info: Option<&ShieldInfo>, at: (f32, f32), cx: &ViewCx<'_>) -> View {
    let head = info.map_or(copy::SHIELD_NO_SITE, |i| i.site.as_str());
    panel(SHIELD_WIDTH)
        .absolute(at.0, at.1)
        .child(
            centred(view::row(Key::named("panel-head")))
                .height(POPOVER_ROW)
                .padding_xy(10.0, 0.0)
                .gap(10.0)
                .child(glyph(
                    Key::named("panel-icon"),
                    "shield",
                    20.0,
                    Role::TextHi,
                ))
                .child(view::text(
                    Key::named("panel-title"),
                    head,
                    text_style(
                        cx.theme.type_scale.row_title,
                        Weight::Semibold,
                        Role::TextHi,
                    ),
                )),
        )
        .child(switch_row(
            k_shield_blocking(),
            "shield",
            copy::SHIELD_BLOCKING,
            copy::SHIELD_BLOCKING_HINT,
            info.is_some_and(|i| !i.blocking_off),
            info.is_some(),
            cx,
        ))
        .child(switch_row(
            k_shield_dark(),
            "moon",
            copy::SHIELD_DARK,
            copy::SHIELD_DARK_HINT,
            info.is_some_and(|i| !i.dark_off),
            info.is_some(),
            cx,
        ))
}

fn file_icon(row: &Row) -> &'static str {
    match (&row.state, row.class) {
        (DownloadState::Cancelled | DownloadState::Failed, _) => "circle-alert",
        (_, Some(Class::Executable)) => "file-code",
        (_, Some(Class::Archive)) => "file-archive",
        (_, Some(Class::Media)) => "file-video-camera",
        (_, Some(Class::Document)) => "file-text",
        _ => "file",
    }
}

fn action_icon(action: downloads::Action) -> (&'static str, &'static str) {
    match action {
        downloads::Action::Open => ("app-window", copy::DL_OPEN),
        downloads::Action::ShowInFolder => ("folder-open", copy::DL_SHOW),
        downloads::Action::Cancel => ("x", copy::DL_CANCEL),
    }
}

/// The fraction a running row has of its file, if its size is known.
pub fn fraction(row: &Row) -> Option<f32> {
    let total = row.total.filter(|t| *t > 0)?;
    Some((row.received as f64 / total as f64).clamp(0.0, 1.0) as f32)
}

fn download_row(row: &Row, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale;
    let (sub, role) = match (&row.state, row.class) {
        (DownloadState::Running, _) => (copy::dl_progress(row.received, row.total), Role::TextLo),
        (DownloadState::Cancelled, _) => (copy::DL_CANCELLED.to_owned(), Role::TextLo),
        (DownloadState::Failed, _) => (copy::DL_FAILED.to_owned(), Role::Danger),
        (DownloadState::Done(_), Some(Class::Executable)) => {
            (copy::DL_EXECUTABLE.to_owned(), Role::Warning)
        }
        (DownloadState::Done(_), _) => (copy::dl_done(row.received), Role::TextLo),
    };
    let mut text = view::col(Key::indexed("dl-text", u64::from(row.id.0)))
        .grow()
        .child(super::line(
            Key::named("dl-name"),
            &row.name,
            DL_TEXT,
            size.row_secondary,
            Weight::Regular,
            Role::TextHi,
        ));
    if row.state == DownloadState::Running {
        let filled = fraction(row).unwrap_or(0.0) * DL_BAR_WIDTH;
        text = text.child(
            view::row(Key::named("dl-bar"))
                .size(DL_BAR_WIDTH, 4.0)
                .radius(2.0)
                .fill(Role::ControlFill)
                .child(
                    view::row(Key::named("dl-bar-fill"))
                        .size(filled, 4.0)
                        .radius(2.0)
                        .fill(Role::Accent),
                ),
        );
    }
    text = text.child(
        view::text(
            Key::named("dl-sub"),
            &sub,
            text_style(size.caption, Weight::Regular, role),
        )
        .max_width(DL_TEXT),
    );
    let mut end = centred(view::row(Key::named("dl-end"))).gap(2.0);
    for action in row.actions() {
        let (icon, label) = action_icon(action);
        end = end.child(icon_button(
            k_dl_action(row.id, action),
            icon,
            Label::new(label),
            true,
            cx,
        ));
    }
    centred(view::row(Key::indexed("dl-row", u64::from(row.id.0))))
        .height(DL_ROW)
        .padding_xy(10.0, 0.0)
        .gap(10.0)
        .child(glyph(
            Key::named("dl-icon"),
            file_icon(row),
            24.0,
            Role::TextHi,
        ))
        .child(text)
        .child(end)
}

/// The downloads panel, newest first, hanging above the bottom row.
pub fn downloads(rows: &[Row], x: f32, cx: &ViewCx<'_>) -> View {
    let shown: Vec<&Row> = rows.iter().rev().take(DL_MAX_ROWS).collect();
    let body = shown.len().max(1) as f32 * DL_ROW;
    let height = 2.0 * POPOVER_PAD + DL_HEADER + body;
    let y = (cx.size.1 - BOTTOM_ROW - 2.0 * SECTION_GAP - height).max(8.0);
    let mut card = panel(DOWNLOADS_WIDTH).absolute(x, y).child(
        centred(view::row(Key::named("dl-head")))
            .height(DL_HEADER)
            .padding_xy(10.0, 0.0)
            .gap(6.0)
            .child(glyph(
                Key::named("dl-head-icon"),
                "arrow-down",
                20.0,
                Role::TextHi,
            ))
            .child(
                view::text(
                    Key::named("dl-head-title"),
                    copy::DOWNLOADS,
                    text_style(
                        cx.theme.type_scale.row_title,
                        Weight::Semibold,
                        Role::TextHi,
                    ),
                )
                .width(0.0)
                .grow(),
            )
            .child(icon_button(
                k_dl_folder(),
                "folder-open",
                Label::new(copy::DL_OPEN_FOLDER),
                true,
                cx,
            ))
            .child(icon_button(
                k_dl_clear(),
                "list-x",
                Label::new(copy::DL_CLEAR),
                true,
                cx,
            )),
    );
    if shown.is_empty() {
        return card.child(
            centred(view::row(Key::named("dl-empty")))
                .height(DL_ROW)
                .padding_xy(10.0, 0.0)
                .child(view::text(
                    Key::named("dl-empty-text"),
                    copy::DL_EMPTY,
                    text_style(
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextFaint,
                    ),
                )),
        );
    }
    for row in shown {
        card = card.child(download_row(row, cx));
    }
    card
}

fn arc(fraction: f32) -> ShapePath {
    let mut path = ShapePath::new();
    let centre = RING_SIZE / 2.0;
    let steps = ((fraction.clamp(0.0, 1.0) * 60.0).ceil() as usize).max(1);
    for i in 0..=steps {
        let angle = -std::f32::consts::FRAC_PI_2
            + fraction.clamp(0.0, 1.0) * std::f32::consts::TAU * (i as f32 / steps as f32);
        let (x, y) = (
            centre + RING_RADIUS * angle.cos(),
            centre + RING_RADIUS * angle.sin(),
        );
        if i == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path
}

/// The downloads button: an icon button, with a progress ring while
/// something downloads.
pub fn downloads_button(ui: &Ui, beside: bool, cx: &ViewCx<'_>) -> View {
    let mut label = Label::new(copy::DOWNLOADS);
    if beside {
        label = label.beside();
    }
    let Some(progress) = ui.download_ring() else {
        return icon_button(k_downloads(), "arrow-down", label, true, cx);
    };
    let mut parts = vec![DrawPart {
        shape: DrawShape::Line {
            path: arc(1.0),
            width: RING_WIDTH,
        },
        ink: Ink::of(Role::ControlFill),
    }];
    if progress > 0.0 {
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path: arc(progress),
                width: RING_WIDTH,
            },
            ink: Ink::of(Role::Accent),
        });
    }
    let mut ring = view::draw(k_downloads(), parts)
        .size(RING_SIZE, RING_SIZE)
        .interactive()
        .focusable()
        .label(label.label_text(true))
        .child(glyph(
            Key::named("downloads-icon"),
            "arrow-down",
            16.0,
            Role::TextHi,
        ));
    ring.style.align_items = taffy::AlignItems::CENTER;
    ring.style.justify_content = taffy::JustifyContent::CENTER;
    ring
}

/// The open panel's view.
pub fn overlay(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    Some(match ui.panel()? {
        Panel::Shield => shield(ui.safety.shield.as_ref(), anchor(ui), cx),
        Panel::Downloads => downloads(&ui.safety.rows, anchor(ui).0, cx),
        Panel::Vault => super::vault::panel(ui.safety.vault.as_ref()?, anchor(ui), cx),
    })
}
