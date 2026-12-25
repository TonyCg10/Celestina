//! The document window's top bar: name, page field, zoom capsule, fit
//! segments and the icon buttons, as a host-free view of a [`BarState`].

use calcita_core::{
    pagelabel::GoTo,
    zoom::{self, ZoomMode, LADDER},
};
use celestina_app::{
    controls::{icon_button, segmented, text_field, text_field_of, Label},
    topbar::title,
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{radius, spacing, type_scale};
use celestina_ui::{fit_middle, view, FieldId, Key, View};
use taffy::AlignItems;

use crate::copy;

/// The page field's width. Token candidate.
const PAGE_FIELD_WIDTH: f32 = 92.0;
/// The page field while it is typed in.
pub const PAGE_FIELD: FieldId = FieldId(0xca1c_9a6e);
/// Under this window width the name and the fit segments are hidden. Token
/// candidate.
pub const NARROW: f32 = 760.0;
/// A glyph of the name is estimated this wide, in ems (a view has no measure).
const GLYPH_EM: f32 = 0.6;
/// What the bar takes besides the name, estimated: the field, the zoom
/// capsule, the fit segments, five buttons and their gaps.
const AROUND_NAME: f32 = 520.0;

/// The bar's controls, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Name,
    Page,
    ZoomOut,
    ZoomIn,
    Fit,
    Search,
    Outline,
    Dark,
    Edit,
    Open,
}

/// Every control, in the order the bar shows them.
pub const ORDER: [Control; 10] = [
    Control::Name,
    Control::Page,
    Control::ZoomOut,
    Control::ZoomIn,
    Control::Fit,
    Control::Search,
    Control::Outline,
    Control::Dark,
    Control::Edit,
    Control::Open,
];

pub fn key(control: Control) -> Key {
    Key::named(match control {
        Control::Name => "calcita-bar-name",
        Control::Page => "calcita-bar-page",
        Control::ZoomOut => "calcita-bar-zoom-out",
        Control::ZoomIn => "calcita-bar-zoom-in",
        Control::Fit => "calcita-bar-fit",
        Control::Search => "calcita-bar-search",
        Control::Outline => "calcita-bar-outline",
        Control::Dark => "calcita-bar-dark",
        Control::Edit => "calcita-bar-edit",
        Control::Open => "calcita-bar-open",
    })
}

/// The page field's text input, shown while the field is typed in; the
/// field shows `"n / N"` under [`key`]`(Control::Page)` otherwise.
pub fn page_input_key() -> Key {
    Key::named("calcita-bar-page-input")
}

/// The plate behind a button that is on.
pub fn plate_key(control: Control) -> Key {
    Key::indexed("calcita-bar-plate", control as u64)
}

/// What the bar shows.
#[derive(Clone, Debug, PartialEq)]
pub struct BarState {
    pub name: String,
    /// 1-based, and the page count.
    pub page: u32,
    pub pages: u32,
    /// What was typed in the page field since it was opened; `None` shows
    /// `"n / N"`, `Some` the text input (which holds the text itself).
    pub typed: Option<String>,
    pub page_error: Option<&'static str>,
    pub zoom: ZoomMode,
    /// The factor the pages are drawn at.
    pub scale: f32,
    pub search_open: bool,
    pub outline_open: bool,
    pub dark: bool,
    pub editing: bool,
}

/// What the page field shows when nothing was typed.
pub fn page_label(page: u32, pages: u32) -> String {
    format!("{page} / {pages}")
}

/// The page the field's `text` names, or the words that say why not.
pub fn go_to(text: &str, current: u32, pages: u32) -> Result<u32, &'static str> {
    GoTo::parse(text, current, pages).map_err(|error| error.message_es())
}

/// The percentage the zoom capsule shows.
pub fn percent_label(scale: f32) -> String {
    format!("{} %", (scale * 100.0).round() as i32)
}

/// The mode after one step of the ladder from `scale`.
pub fn stepped(scale: f32, larger: bool) -> ZoomMode {
    ZoomMode::Free(if larger {
        zoom::zoom_in(scale)
    } else {
        zoom::zoom_out(scale)
    })
}

/// The segment of `mode`: none when the factor is free.
fn fit_index(mode: ZoomMode) -> usize {
    match mode {
        ZoomMode::FitWidth => 0,
        ZoomMode::FitPage => 1,
        ZoomMode::Free(_) => 2,
    }
}

/// A button wrapped in the plate that marks it on: `surfaceSelected` behind,
/// `accentLink` on the glyph. The wrapper is there when off too, so the
/// tree keeps its shape.
fn toggled(which: Control, button: View, on: bool) -> View {
    let button = if on {
        tint(button, Role::AccentLink)
    } else {
        button
    };
    let mut plate = view::row(plate_key(which))
        .radius(radius::PILL)
        .child(button);
    if on {
        plate = plate.fill(Role::SurfaceSelected);
    }
    plate
}

fn tint(mut button: View, role: Role) -> View {
    if !button.children.is_empty() {
        let icon = button.children.remove(0).tint(role);
        button.children.insert(0, icon);
    }
    button
}

/// The document's name as the bar's title, cut to the room the controls leave.
fn name_view(state: &BarState, cx: &ViewCx<'_>) -> View {
    let room = (cx.size.0 - AROUND_NAME).max(0.0);
    let glyph = GLYPH_EM * cx.theme.type_scale.title;
    let name = fit_middle(&state.name, room, |s| s.chars().count() as f32 * glyph);
    view::row(key(Control::Name))
        .grow()
        .child(title(cx.theme, "calcita", &name, None))
}

fn zoom_capsule(state: &BarState, cx: &ViewCx<'_>) -> View {
    let low = state.scale <= LADDER[0];
    let high = state.scale >= LADDER[LADDER.len() - 1];
    let value = view::text(
        Key::named("calcita-bar-zoom-value"),
        &percent_label(state.scale),
        TextStyle {
            size: type_scale::BODY,
            weight: Weight::Regular,
            tabular: true,
            role: Role::TextHi,
        },
    );
    let mut capsule = view::row(Key::named("calcita-bar-zoom"))
        .fill(Role::Card)
        .radius(radius::PILL)
        .child(icon_button(
            key(Control::ZoomOut),
            "minus",
            Label::new(copy::ZOOM_OUT).key("Ctrl+-"),
            !low,
            cx,
        ))
        .child(value)
        .child(icon_button(
            key(Control::ZoomIn),
            "zoom-in",
            Label::new(copy::ZOOM_IN).key("Ctrl++"),
            !high,
            cx,
        ));
    capsule.style.align_items = AlignItems::CENTER;
    capsule
}

/// The bar of a window of `cx.size`.
pub fn bar(state: &BarState, cx: &ViewCx<'_>) -> View {
    let wide = cx.size.0 >= NARROW;
    let enabled = state.pages > 0;
    // A new input node starts empty: what is typed replaces `"n / N"`.
    let page = match state.typed {
        Some(_) => text_field(
            page_input_key(),
            PAGE_FIELD,
            copy::GO_TO_PAGE,
            state.page_error,
            enabled,
            cx,
        ),
        None => text_field_of(
            key(Control::Page),
            &page_label(state.page, state.pages),
            copy::GO_TO_PAGE,
            state.page_error,
            enabled,
            cx,
        ),
    }
    .width(PAGE_FIELD_WIDTH);
    let dark = if state.dark {
        Label::new(copy::READ_LIGHT)
    } else {
        Label::new(copy::READ_DARK)
    }
    .key(copy::KEY_READING)
    .off_because(copy::READING_OFF);
    // The title carries the bar's left inset; the controls end at its right.
    let mut row = view::row(Key::named("calcita-bar"))
        .height(spacing::TOP_BAR_HEIGHT)
        .gap(spacing::SM);
    row.style.padding.right = taffy::LengthPercentage::length(
        celestina_app_kit::size::corner_inset(cx.theme.material.radius_window),
    );
    row = if wide {
        row.child(name_view(state, cx))
    } else {
        let mut spacer = view::col(Key::named("calcita-bar-spacer")).grow();
        spacer.style.padding.left = taffy::LengthPercentage::length(spacing::LG);
        row.child(spacer)
    };
    row = row.child(page).child(zoom_capsule(state, cx));
    if wide {
        row = row.child(segmented(
            key(Control::Fit),
            &[copy::FIT_WIDTH, copy::FIT_PAGE],
            fit_index(state.zoom),
            cx,
        ));
    }
    row = row
        .child(toggled(
            Control::Search,
            icon_button(
                key(Control::Search),
                "search",
                Label::new(copy::SEARCH).key(copy::KEY_SEARCH),
                true,
                cx,
            ),
            state.search_open,
        ))
        .child(toggled(
            Control::Outline,
            icon_button(
                key(Control::Outline),
                "view-list",
                Label::new(copy::OUTLINE).key(copy::KEY_OUTLINE),
                true,
                cx,
            ),
            state.outline_open,
        ))
        .child(toggled(
            Control::Dark,
            icon_button(key(Control::Dark), "sun", dark, !state.editing, cx),
            state.dark,
        ))
        .child(toggled(
            Control::Edit,
            icon_button(
                key(Control::Edit),
                "pencil",
                Label::new(copy::EDIT).key(copy::KEY_EDIT),
                true,
                cx,
            ),
            state.editing,
        ))
        .child(icon_button(
            key(Control::Open),
            "folder-open",
            Label::new(copy::OPEN).key(copy::KEY_OPEN),
            true,
            cx,
        ));
    row.style.align_items = AlignItems::CENTER;
    row
}
