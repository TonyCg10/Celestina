//! Small marks: the banner, the chip, the hint and the selected tile.

use celestina_app::ViewCx;
use celestina_paint::{Role, Theme, Weight};
use celestina_tokens::generated::{border, icon, opacity};
use celestina_ui::{view, Align, Key, View, ViewKind};
use taffy::{LengthPercentageAuto, Position};

use crate::{part, style};

/// What a banner or a chip says about its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Info,
    Good,
    Warn,
    Danger,
}

impl Tone {
    /// Fill, outline and ink.
    fn roles(self) -> (Role, Role, Role) {
        match self {
            Tone::Plain => (Role::ControlFill, Role::HairlineControl, Role::TextHi),
            Tone::Info => (Role::AccentSoft, Role::AccentSoftBorder, Role::TextHi),
            Tone::Good => (Role::ControlFill, Role::Success, Role::TextHi),
            Tone::Warn => (Role::ControlFill, Role::Warning, Role::TextHi),
            Tone::Danger => (Role::DangerFill, Role::DangerBorder, Role::DangerFillInk),
        }
    }
}

/// A strip over a page: wrapping words and at most one action.
pub fn banner(key: Key, tone: Tone, text: &str, action: Option<View>, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let (fill, edge, ink) = tone.roles();
    let words = style(theme.type_scale.body, Weight::Regular, ink);
    view::row(key)
        .radius(theme.metrics.radius.row)
        .fill(fill)
        .stroke(edge)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
        .gap(theme.spacing.md)
        .align(Align::Center)
        .child(
            view::text(part(key, "text"), text, words)
                .wrap()
                .grow()
                .min_width(0.0),
        )
        .children(action.map(|view| view.shrink(0.0)))
}

/// A short word in a capsule, whatever the roundness.
pub fn chip(key: Key, text: &str, tone: Tone, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let (fill, edge, ink) = tone.roles();
    let height = theme.metrics.control;
    let words = style(theme.type_scale.caption, Weight::Semibold, ink);
    view::row(key)
        .height(height)
        .radius(height / 2.0)
        .fill(fill)
        .stroke(edge)
        .padding_xy(theme.spacing.md, 0.0)
        .align(Align::Center)
        .child(view::text(part(key, "text"), text, words).elide())
}

/// A faint note with its icon; its words wrap and give it its height.
pub fn hint(key: Key, icon: &'static str, text: &str, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let words = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        Role::TextLo,
    );
    view::row(key)
        .gap(theme.spacing.sm)
        .align(Align::Start)
        .child(
            view::icon(part(key, "icon"), icon, icon::SM)
                .tint(Role::TextLo)
                .shrink(0.0),
        )
        .child(
            view::text(part(key, "text"), text, words)
                .wrap()
                .grow()
                .min_width(0.0),
        )
}

/// `view` as the chosen tile or key: the accent wash and a thin, faint accent
/// outline laid over it, to its corners. Apply it only while it is chosen.
pub fn tile_selected(mut view: View, theme: &Theme) -> View {
    // Else the overlay spans the window, not the tile.
    if view.style.position != Position::Absolute {
        view.style.position = Position::Relative;
    }
    let radius = match view.kind {
        ViewKind::Box { radius, .. }
        | ViewKind::Draw { radius, .. }
        | ViewKind::Picture { radius, .. } => radius,
        _ => theme.metrics.radius.md,
    };
    let over = |name| {
        let mut over = view::col(part(view.key, name))
            .radius(radius)
            .absolute(0.0, 0.0);
        over.style.inset.right = LengthPercentageAuto::length(0.0);
        over.style.inset.bottom = LengthPercentageAuto::length(0.0);
        over
    };
    let wash = over("chosen").fill(Role::SelectedWash);
    let outline = over("chosen-outline")
        .stroke(Role::SelectedBar)
        .stroke_width(border::HAIRLINE)
        .opacity(opacity::SELECTED_OUTLINE);
    view.child(wash).child(outline)
}
