//! The page frame: the title band with its search field over the side list and
//! the content, which starts on the title's x.

use celestina_app::controls::{tool_button, Label};
use celestina_app::{Shortcut, ViewCx};
use celestina_app_kit::nav::{self, NavMode};
use celestina_app_kit::size::corner_inset;
use celestina_app_kit::{page, topbar};
use celestina_paint::{Role, Weight};
use celestina_tokens::control;
use celestina_ui::{view, Align, Key, View, ViewKind};
use taffy::{CompactLength, LengthPercentage, LengthPercentageAuto};

use crate::{copy, style};

/// The name's inset from the window margin, as the kit's bar has it.
const BRAND_INSET: f32 = 12.0;

/// How much faster than the title a status text gives way. Controls after the
/// title never give way: the title elides first. A `trailing` that mixes a
/// status with controls sets this shrink on itself.
pub const TRAILING_SHRINK: f32 = 100.0;

/// The search field's width in a wide band, and the least it shows at.
const SEARCH_WIDTH: f32 = 260.0;
const SEARCH_MIN: f32 = 170.0;
/// The room the title keeps beside the field at text scale 1.
const TITLE_ROOM: f32 = 200.0;

pub struct Frame<'a> {
    /// The application's name over the side list; the rail and a window
    /// without a list show none.
    pub brand: Option<&'a str>,
    /// What stands before the title (a back button), on the content's line.
    pub leading: Option<View>,
    pub title: &'a str,
    /// The search field. It takes the width the frame gives it.
    pub search: Option<View>,
    /// The person opened the search where the band only has room for its
    /// button: the field takes the title's place.
    pub search_open: bool,
    /// What follows the title (a status line, a control). Several controls
    /// are one row with gap `spacing.sm`.
    pub trailing: Option<View>,
    /// The width `trailing` keeps beside the title: its controls,
    /// `n * control.capsule_height + (n - 1) * spacing.sm` for icon buttons,
    /// [`estimated_width`] for a control sized by its words. A status text
    /// counts 0: it gives way to the title instead.
    pub trailing_width: f32,
    /// The side list, as `celestina_app_kit::nav` builds it.
    pub nav: Option<View>,
    pub content: View,
}

/// An upper bound of `text`'s width at `size`, for a control sized by its
/// words (a proportional UI face averages under 0.6 em a character).
pub fn estimated_width(text: &str, size: f32) -> f32 {
    0.6 * size * text.chars().count() as f32
}

/// The button that stands for the search field in a narrow band. Its press
/// sets `search_open` and focuses the field.
pub fn search_button_key(prefix: &str) -> Key {
    Key::named(&format!("{prefix}/search-button"))
}

/// Ctrl+F, which opens and focuses the search.
pub fn search_shortcut(id: u16) -> Shortcut {
    Shortcut {
        id,
        keysym: u32::from('f'),
        ctrl: true,
        shift: false,
        alt: false,
    }
}

/// The window of `cx.size`: the title band, and under it the side list and the
/// content. The content gets no inset of its own to add: it starts on the
/// title's x and ends the window margin from the right and bottom edges.
pub fn frame(prefix: &'static str, spec: Frame<'_>, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let (width, height) = cx.size;
    let mode = nav::mode(width);
    let part = |name: &str| Key::named(&format!("{prefix}/{name}"));
    let side = spec
        .nav
        .as_ref()
        .map_or(0.0, |list| outer_width(list, mode));
    let inset = page::inset(theme);
    let end = corner_inset(theme.metrics.radius.window);

    // The field's room is what the title leaves; under its least width, the
    // button takes its place.
    let lead = spec.leading.as_ref().map_or(0.0, |view| {
        length(view.style.size.width.into_raw()).unwrap_or(control::ICON_BUTTON_SIZE)
            + theme.spacing.sm
    });
    // `sm` is the gap between the title and the field or its button.
    let room = width
        - side
        - inset
        - lead
        - end
        - TITLE_ROOM * cx.text_scale
        - spec.trailing_width
        - theme.spacing.md
        - theme.spacing.sm;
    let collapsed = spec.search.is_some() && room < SEARCH_MIN;
    let open = collapsed && spec.search_open;

    let mut band = view::row(part("band"))
        .height(theme.metrics.title_band)
        .shrink(0.0)
        .align(Align::Center);
    if spec.nav.is_some() {
        let mut name = view::row(part("brand"))
            .width(side)
            .shrink(0.0)
            .align(Align::Center);
        if let Some(brand) = spec.brand.filter(|_| mode == NavMode::List) {
            let look = style(theme.type_scale.body, Weight::Semibold, Role::TextLo);
            name = name
                .padding_xy(theme.metrics.window_margin + BRAND_INSET, 0.0)
                .child(view::text(part("brand-name"), brand, look).elide());
        }
        band = band.child(name);
    }
    // What follows a leading view starts `sm` after it, not at the inset.
    let after = if spec.leading.is_some() {
        theme.spacing.sm
    } else {
        inset
    };
    if let Some(leading) = spec.leading {
        let mut slot = view::row(part("leading"))
            .shrink(0.0)
            .align(Align::Center)
            .child(leading);
        slot.style.padding.left = LengthPercentage::length(inset);
        band = band.child(slot);
    }
    if !open {
        let trailing = spec.trailing.map(|view| {
            if matches!(view.kind, ViewKind::Text { .. }) {
                view.min_width(0.0).shrink(TRAILING_SHRINK)
            } else if (view.style.flex_shrink - 1.0).abs() < f32::EPSILON {
                view.shrink(0.0)
            } else {
                view
            }
        });
        let mut title = topbar::title(theme, prefix, spec.title, trailing)
            .grow()
            .min_width(0.0)
            .clip();
        title.style.padding.left = LengthPercentage::length(after);
        band = band.child(title);
    }
    if let Some(field) = spec.search {
        band = band.child(if open {
            let mut slot = view::col(part("search")).grow().min_width(0.0);
            slot.style.padding.left = LengthPercentage::length(after);
            slot.child(field)
        } else if collapsed {
            let label = Label::new(copy::SEARCH);
            let mut button =
                tool_button(search_button_key(prefix), "search", label, true, true, cx).shrink(0.0);
            button.style.margin.left = LengthPercentageAuto::length(theme.spacing.sm);
            button
        } else {
            let mut slot = view::col(part("search"))
                .width(room.min(SEARCH_WIDTH))
                .shrink(0.0)
                .child(field);
            slot.style.margin.left = LengthPercentageAuto::length(theme.spacing.sm);
            slot
        });
    }
    band.style.padding.right = LengthPercentage::length(end);

    let body_height = (height - theme.metrics.title_band).max(0.0);
    let margin = theme.metrics.window_margin;
    let mut content = view::col(part("content"))
        .size((width - side).max(0.0), body_height)
        .child(spec.content);
    content.style.padding.left = LengthPercentage::length(inset);
    content.style.padding.right = LengthPercentage::length(margin);
    content.style.padding.bottom = LengthPercentage::length(margin);
    let body = view::row(part("body"))
        .height(body_height)
        .children(spec.nav)
        .child(content);

    view::col(part("frame"))
        .size(width, height)
        .child(band)
        .child(body)
}

fn length(raw: CompactLength) -> Option<f32> {
    (raw.tag() == CompactLength::LENGTH_TAG).then(|| raw.value())
}

/// What the list takes of the window: its own width and margins when it says
/// them, else the kit's width for `mode`.
fn outer_width(list: &View, mode: NavMode) -> f32 {
    let margin = list.style.margin;
    match length(list.style.size.width.into_raw()) {
        Some(own) => {
            own + length(margin.left.into_raw()).unwrap_or(0.0)
                + length(margin.right.into_raw()).unwrap_or(0.0)
        }
        None => nav::width(mode),
    }
}
