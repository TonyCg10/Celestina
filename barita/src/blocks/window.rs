//! The floating 60 s bar of a block window (the preview's `.cdbar`): the emptying ring, what was
//! blocked, the countdown and «Deshacer ya» and «Mantener».

use std::{
    f32::consts::{FRAC_PI_2, TAU},
    time::Duration,
};

use celestina_app::{
    controls::{button, ButtonKind},
    nav, Glide, View, ViewCx,
};
use celestina_paint::{Role, ShapePath, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto, Position};

use super::Blocks;
use crate::{copy::blocks as words, source::Env, widgets::style};

/// The preview's `.cdbar{min-height:56px}` and `.ring{width:32px}`, its radius 9 and stroke 2.5 on
/// a 24 grid. Token candidates: no token names them.
const BAR_HEIGHT: f32 = 56.0;
const RING: f32 = 32.0;
const RING_RADIUS: f32 = 9.0 * RING / 24.0;
const RING_STROKE: f32 = 2.5 * RING / 24.0;
/// How long the ring takes to reach the new second.
const SWEEP: Duration = Duration::from_secs(1);

/// What the bar shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Bar {
    /// A request waits for the password.
    Waiting,
    /// A window runs.
    Open {
        /// `None` for the window of a resume, which is no application's.
        app: Option<String>,
        /// `None` is the application's whole network.
        dest: Option<String>,
        /// Whole seconds until Calisto undoes it.
        left: u32,
        /// `left` over the whole window, 0..1.
        share: f32,
        control: Control,
    },
}

/// Who may end the window the bar shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    /// This window asked for it: it keeps or undoes it.
    Held,
    /// Another client did (a terminal, a Barita before a restart): removing `rule` is what is left.
    Elsewhere { rule: Option<String> },
}

pub fn keep_key() -> Key {
    Key::named("barita-cd-keep")
}

pub fn undo_key() -> Key {
    Key::named("barita-cd-undo")
}

fn bar_key() -> Key {
    Key::named("barita-cd")
}

/// The first `share` of a circle about `(c, c)`, clockwise from twelve o'clock, in quarter turns.
fn arc(c: f32, radius: f32, share: f32) -> ShapePath {
    let total = share.clamp(0.0, 1.0) * TAU;
    let pieces = (total / FRAC_PI_2).ceil().max(1.0);
    let step = total / pieces;
    let pull = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    let at = |angle: f32| (c + radius * angle.cos(), c + radius * angle.sin());
    let mut path = ShapePath::new();
    let mut from = -FRAC_PI_2;
    let (x, y) = at(from);
    path.move_to(x, y);
    for _ in 0..pieces as u32 {
        let to = from + step;
        let (a, b) = (at(from), at(to));
        path.cubic_to(
            (a.0 - pull * from.sin(), a.1 + pull * from.cos()),
            (b.0 + pull * to.sin(), b.1 - pull * to.cos()),
            b,
        );
        from = to;
    }
    path
}

fn ring(share: f32) -> View {
    let circle = |share: f32, role: Role| DrawPart {
        shape: DrawShape::Line {
            path: arc(RING / 2.0, RING_RADIUS, share),
            width: RING_STROKE,
        },
        ink: Ink::of(role),
    };
    let mut parts = vec![circle(1.0, Role::ControlFill)];
    // A stroke of no length paints as a spike.
    if share > 0.005 {
        parts.push(circle(share, Role::Warning));
    }
    view::draw(Key::named("barita-cd-ring"), parts).size(RING, RING)
}

impl Blocks {
    /// The bar over whatever page is shown, along the bottom of the room beside the side list.
    pub fn bar_view(&self, env: &Env, cx: &ViewCx<'_>) -> Option<View> {
        let bar = self.bar(env)?;
        let theme = cx.theme;
        let side = nav::width(nav::mode(cx.size.0));
        let width = (cx.size.0 - side - 2.0 * spacing::LG).max(0.0);
        let title_style = |size| style(size, Weight::Semibold, false, Role::TextHi);
        let second_style: TextStyle = style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            true,
            Role::TextLo,
        );

        let mut buttons = Vec::new();
        let (share, title, second) = match bar {
            Bar::Waiting => (None, words::WAITING.to_owned(), None),
            Bar::Open {
                app,
                dest,
                left,
                share,
                control,
            } => {
                let title = app.map_or_else(
                    || words::RESUMING.to_owned(),
                    |app| words::blocked(&app, dest.as_deref()),
                );
                let second = match control {
                    Control::Held => {
                        buttons.push((undo_key(), words::UNDO_NOW, ButtonKind::Normal));
                        buttons.push((keep_key(), words::KEEP, ButtonKind::Main));
                        words::countdown(left)
                    }
                    Control::Elsewhere { rule } => {
                        if rule.is_some() {
                            buttons.push((undo_key(), words::UNDO_NOW, ButtonKind::Normal));
                        }
                        words::countdown_elsewhere(left)
                    }
                };
                // Reduced motion lands on each second at once.
                let share = cx.glide(bar_key(), 0, share, Glide::linear(SWEEP));
                (Some(share), title, Some(second))
            }
        };

        let taken: f32 = buttons
            .iter()
            .map(|(_, label, _)| {
                label.chars().count() as f32 * theme.control.button_text * 0.6
                    + 2.0 * theme.control.button_padding
                    + spacing::MD
            })
            .sum();
        let lead = share.map_or(0.0, |_| RING + spacing::MD);
        let room = (width - spacing::MD - spacing::SM - lead - taken).max(0.0);

        let title_size = theme.type_scale.row_title;
        let mut text = view::col(Key::named("barita-cd-text"))
            .width(room)
            .child(view::text(
                Key::named("barita-cd-title"),
                &nav::ellipsize(&title, room, title_size),
                title_style(title_size),
            ));
        if let Some(second) = second {
            text = text.child(
                view::text(Key::named("barita-cd-second"), &second, second_style).max_width(room),
            );
        }

        let mut row = view::row(bar_key())
            .width(width)
            .gap(spacing::MD)
            .radius(theme.radius_lg)
            .fill(Role::GlassFallback)
            .stroke(Role::Warning)
            // So a click on the bar does not reach the row under it.
            .interactive();
        if let Some(share) = share {
            row = row.child(ring(share));
        }
        row = row
            .child(text)
            .child(view::row(Key::named("barita-cd-space")).grow());
        for (key, label, kind) in buttons {
            row = row.child(button(key, label, kind, self.inflight.is_none(), cx));
        }
        row.style.min_size.height = LengthPercentageAuto::length(BAR_HEIGHT);
        row.style.align_items = AlignItems::CENTER;
        row.style.justify_content = JustifyContent::FLEX_START;
        row.style.padding.left = LengthPercentage::length(spacing::MD);
        row.style.padding.right = LengthPercentage::length(spacing::SM);
        row.style.padding.top = LengthPercentage::length(spacing::SM);
        row.style.padding.bottom = LengthPercentage::length(spacing::SM);
        row.style.position = Position::Absolute;
        row.style.inset.left = LengthPercentageAuto::length(side + spacing::LG);
        row.style.inset.bottom = LengthPercentageAuto::length(spacing::LG);
        Some(row)
    }
}
