//! The boards of the preview's «Estados»: Calisto not installed, stopped, switched off or newer than
//! Barita, and an area that is still loading, unavailable or off. A page never draws over them.

use calisto_client::{AreaState, Link};
use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    app::Section,
    copy,
    source::Env,
    widgets::{blank, hint, line, page_area, plate, style, Line, Tone},
};

/// The key of «Copiar orden», the stopped board's button.
pub fn copy_key() -> Key {
    Key::named("barita-states-copy")
}

/// What stands where the page would: `None` when Calisto and the area are there to be read.
pub fn board(env: &Env, section: Section, cx: &ViewCx<'_>) -> Option<View> {
    let area_size = page_area(cx.size);
    let theme = cx.theme;
    match env.source.link() {
        Link::Absent => Some(blank(
            "barita-state-absent",
            "shield",
            copy::states::ABSENT_TITLE,
            copy::states::ABSENT_TEXT,
            Vec::new(),
            area_size,
            theme,
        )),
        Link::Stopped => {
            let command = code_line("barita-state-command", copy::states::STOPPED_COMMAND, cx);
            let copy_button = button_with_icon(
                copy_key(),
                "copy",
                copy::states::COPY_COMMAND,
                ButtonKind::Normal,
                true,
                cx,
            );
            Some(blank(
                "barita-state-stopped",
                "unplug",
                copy::states::STOPPED_TITLE,
                copy::states::STOPPED_TEXT,
                vec![command, copy_button],
                area_size,
                theme,
            ))
        }
        Link::Disabled => Some(blank(
            "barita-state-disabled",
            "power",
            copy::states::DISABLED_TITLE,
            copy::states::DISABLED_TEXT,
            vec![code_line(
                "barita-state-file",
                copy::states::DISABLED_FILE,
                cx,
            )],
            area_size,
            theme,
        )),
        Link::Incompatible => Some(blank(
            "barita-state-newer",
            "circle-alert",
            copy::states::NEWER_TITLE,
            copy::states::NEWER_TEXT,
            Vec::new(),
            area_size,
            theme,
        )),
        Link::ReadOnly | Link::Ready => {
            let state = env.source.area(section.area()).state;
            match state {
                AreaState::Ready => None,
                AreaState::Starting => Some(loading(area_size, cx)),
                AreaState::Disabled => Some(blank(
                    "barita-state-area-off",
                    "power",
                    copy::states::AREA_OFF_TITLE,
                    copy::states::AREA_OFF_TEXT,
                    Vec::new(),
                    area_size,
                    theme,
                )),
                _ => Some(unavailable(section, area_size, cx)),
            }
        }
    }
}

pub(crate) fn code_line(prefix: &'static str, text: &str, cx: &ViewCx<'_>) -> View {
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
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    row.style.padding.right = LengthPercentage::length(spacing::MD);
    row.style.padding.top = LengthPercentage::length(spacing::SM);
    row.style.padding.bottom = LengthPercentage::length(spacing::SM);
    row
}

/// The widths of the five grey bars of a loading page, as a share of the row.
const SKELETON: [f32; 5] = [0.62, 0.48, 0.70, 0.40, 0.56];

pub(crate) fn loading(area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let width = crate::widgets::column_width(area.0);
    let inner = width - 2.0 * spacing::CARD_INSET;
    let rows: Vec<View> = SKELETON
        .iter()
        .enumerate()
        .map(|(index, share)| {
            let bar = |n: u64, part: f32, opacity: f32| {
                view::col(Key::indexed("barita-state-skeleton", index as u64 * 4 + n))
                    .size((inner - 2.0 * spacing::MD) * share * part, 10.0)
                    .radius(5.0)
                    .fill(Role::ControlFill)
                    .opacity(opacity)
            };
            let mut row = view::col(Key::indexed("barita-state-skeleton-row", index as u64))
                .width(inner)
                .height(crate::widgets::TALL_ROW)
                .gap(spacing::SM)
                .child(bar(1, 1.0, 1.0))
                .child(bar(2, 0.5, 0.6));
            row.style.justify_content = taffy::JustifyContent::CENTER;
            row.style.padding.left = LengthPercentage::length(spacing::MD);
            row
        })
        .collect();
    view::col(Key::named("barita-state-loading"))
        .size(area.0, area.1)
        .gap(spacing::SM)
        .child(plate(
            Key::named("barita-state-loading-card"),
            rows,
            width,
            cx,
        ))
        .child(hint(
            Key::named("barita-state-loading-hint"),
            "loader-circle",
            copy::states::LOADING,
            width,
            theme,
        ))
}

fn unavailable(section: Section, area: (f32, f32), cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let width = crate::widgets::column_width(area.0);
    let row = line(
        "barita-state-unavailable",
        Line {
            id: 0,
            icon: "circle-alert",
            badge: None,
            tone: Tone::Warn,
            title: copy::states::unreadable(section.title()),
            sub: Some(copy::states::calisto_says(copy::states::NO_REASON)),
            trailing: Vec::new(),
            trail: 0.0,
            interactive: false,
            selected: false,
        },
        width - 2.0 * spacing::CARD_INSET,
        theme,
    );
    view::col(Key::named("barita-state-unavailable-page"))
        .size(area.0, area.1)
        .gap(spacing::SM)
        .child(plate(
            Key::named("barita-state-unavailable-card"),
            vec![row],
            width,
            cx,
        ))
        .child(hint(
            Key::named("barita-state-unavailable-hint"),
            "info",
            copy::states::OTHER_AREAS,
            width,
            theme,
        ))
}
