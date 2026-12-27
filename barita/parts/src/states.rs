//! The boards of the preview's «Estados»: Calisto not installed, stopped, switched off or newer than
//! Barita, and an area that is still loading, unavailable or off. A page never draws over them.

use calisto_client::{Area, AreaState, Link, NEEDS_NEWER};
use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy,
    message::Section,
    source::Env,
    widgets::{blank, line, note, page_area, plate, style, Line, Tone},
};

/// The key of «Copiar orden» on the stopped and the switched-off boards.
pub fn copy_key() -> Key {
    Key::named("barita-states-copy")
}

/// The command a board of `link` offers, and «Copiar orden» copies.
pub fn command(link: Link) -> Option<&'static str> {
    match link {
        Link::Stopped => Some(copy::states::STOPPED_COMMAND),
        Link::Disabled => Some(copy::states::PANIC_OFF_COMMAND),
        _ => None,
    }
}

/// The command of `link` as a line and the button that copies it.
fn command_parts(link: Link, cx: &ViewCx<'_>) -> Vec<View> {
    let Some(text) = command(link) else {
        return Vec::new();
    };
    vec![
        code_line("barita-state-command", text, cx),
        button_with_icon(
            copy_key(),
            "copy",
            copy::states::COPY_COMMAND,
            ButtonKind::Normal,
            true,
            cx,
        ),
    ]
}

/// What stands where the page would: `None` when Calisto and the area are there to be read.
pub fn board(env: &Env, section: Section, cx: &ViewCx<'_>) -> Option<View> {
    let area_size = page_area(cx);
    match env.source.link() {
        Link::Absent => Some(blank(
            "barita-state-absent",
            "shield",
            copy::states::ABSENT_TITLE,
            copy::states::ABSENT_TEXT,
            Vec::new(),
            area_size,
            cx,
        )),
        Link::Stopped => Some(blank(
            "barita-state-stopped",
            "unplug",
            copy::states::STOPPED_TITLE,
            copy::states::STOPPED_TEXT,
            command_parts(Link::Stopped, cx),
            area_size,
            cx,
        )),
        Link::Disabled => Some(blank(
            "barita-state-disabled",
            "power",
            copy::states::DISABLED_TITLE,
            copy::states::DISABLED_TEXT,
            command_parts(Link::Disabled, cx),
            area_size,
            cx,
        )),
        Link::Incompatible => Some(blank(
            "barita-state-newer",
            "circle-alert",
            copy::states::NEWER_TITLE,
            copy::states::NEWER_TEXT,
            Vec::new(),
            area_size,
            cx,
        )),
        Link::ReadOnly | Link::Ready => {
            area_board(env, section.area(), section.title(), area_size, cx)
        }
    }
}

/// What stands where the content of `area` would, `size` large and named `title`: `None` when the
/// area is ready.
pub fn area_board(
    env: &Env,
    area: Area,
    title: &str,
    size: (f32, f32),
    cx: &ViewCx<'_>,
) -> Option<View> {
    let view = env.source.area(area);
    match view.state {
        AreaState::Ready => None,
        AreaState::Starting => Some(loading(size, cx)),
        AreaState::Disabled => Some(blank(
            "barita-state-area-off",
            "power",
            copy::states::AREA_OFF_TITLE,
            copy::states::AREA_OFF_TEXT,
            Vec::new(),
            size,
            cx,
        )),
        _ => {
            // Antivirus shows what Calisto said of its areas; the other pages keep their one line.
            let antivirus = matches!(area, Area::Scans | Area::Quarantine);
            let reason = match view.reason.as_deref() {
                Some(NEEDS_NEWER) if antivirus => copy::antivirus::NEEDS_NEWER.to_owned(),
                Some(reason) if antivirus => copy::states::calisto_says(reason),
                _ => copy::states::calisto_says(copy::states::NO_REASON),
            };
            Some(unavailable(title, reason, size, cx))
        }
    }
}

pub fn code_line(prefix: &'static str, text: &str, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let mut row = view::row(Key::named(prefix))
        .radius(theme.radius_md)
        .fill(Role::ControlFill)
        .child(view::text(
            Key::indexed(prefix, 1),
            text,
            style(theme.type_scale.body, Weight::Regular, true, Role::TextHi),
        ));
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(cx.theme.spacing.md);
    row.style.padding.right = LengthPercentage::length(cx.theme.spacing.md);
    row.style.padding.top = LengthPercentage::length(cx.theme.spacing.sm);
    row.style.padding.bottom = LengthPercentage::length(cx.theme.spacing.sm);
    row
}

/// The height of a loading page's bar.
const SKELETON_BAR: f32 = 10.0;
/// The widths of the five grey bars of a loading page, as a share of the row.
const SKELETON: [f32; 5] = [0.62, 0.48, 0.70, 0.40, 0.56];

pub fn loading(area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let width = area.0;
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let rows: Vec<View> = SKELETON
        .iter()
        .enumerate()
        .map(|(index, share)| {
            let bar = |n: u64, part: f32, opacity: f32| {
                view::col(Key::indexed("barita-state-skeleton", index as u64 * 4 + n))
                    .size(
                        (inner - 2.0 * cx.theme.spacing.md) * share * part,
                        SKELETON_BAR,
                    )
                    .radius(SKELETON_BAR / 2.0)
                    .fill(Role::ControlFill)
                    .opacity(opacity)
            };
            let mut row = view::col(Key::indexed("barita-state-skeleton-row", index as u64))
                .width(inner)
                .height(theme.metrics.large_row)
                .gap(cx.theme.spacing.sm)
                .child(bar(1, 1.0, 1.0))
                .child(bar(2, 0.5, 0.6));
            row.style.justify_content = taffy::JustifyContent::CENTER;
            row.style.padding.left = LengthPercentage::length(cx.theme.spacing.md);
            row
        })
        .collect();
    view::col(Key::named("barita-state-loading"))
        .size(area.0, area.1)
        .gap(celestina_tokens::generated::control::SECTION_GAP)
        .child(plate(
            Key::named("barita-state-loading-card"),
            rows,
            width,
            cx,
        ))
        .child(
            note(
                Key::named("barita-state-loading-hint"),
                "loader-circle",
                copy::states::LOADING,
                cx,
            )
            .width(width),
        )
}

fn unavailable(title: &str, reason: String, area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let width = area.0;
    let row = line(
        "barita-state-unavailable",
        Line {
            id: 0,
            icon: "circle-alert",
            badge: None,
            tone: Tone::Warn,
            title: copy::states::unreadable(title),
            sub: Some(reason),
            trailing: Vec::new(),
            interactive: false,
            selected: false,
        },
        cx,
    )
    .width(width - 2.0 * theme.metrics.plate_padding);
    view::col(Key::named("barita-state-unavailable-page"))
        .size(area.0, area.1)
        .gap(celestina_tokens::generated::control::SECTION_GAP)
        .child(plate(
            Key::named("barita-state-unavailable-card"),
            vec![row],
            width,
            cx,
        ))
        .child(
            note(
                Key::named("barita-state-unavailable-hint"),
                "info",
                copy::states::OTHER_AREAS,
                cx,
            )
            .width(width),
        )
}
