//! The access card (CEL-I-071, spec §4.3): polkit's card's look and metrics,
//! as a pure function of the request and where the card stands.
//!
//! The title, the body and every label are the shell's (`copy.rs`). Of what
//! the portal sent, the card shows only the app id, a name read from a trusted
//! `.desktop` file, the sanitised choice labels and, for a request of unknown
//! kind, its quoted text. The glyph is the shell's own, never the incoming
//! `icon`.

use celestina_app::controls::{button, check_capsule, segment_key, segmented, ButtonKind};
use celestina_app::{nav, ViewCx};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::access::{Choice, Identity, Kind, Request};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::copy;
use crate::island::view::{centred, text_style};
use crate::polkit::view::{CARD_W, GLYPH_SIZE};

/// The warning glyph beside an unverified or missing name, logical px (spec
/// §4.3).
const WARN_GLYPH: f32 = 14.0;
/// The left rule of the quoted request and the gap after it, logical px
/// (spec §4.3; no token names them).
const QUOTE_RULE: f32 = 2.0;
const QUOTE_INSET: f32 = 10.0;
/// The quoted text's padding above and below, beside the rule.
const QUOTE_PAD: f32 = 2.0;
/// The share of a choice row a pick's label may take; the segments get the
/// rest.
const PICK_LABEL_SHARE: f32 = 0.4;

/// What the keyboard acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The request's choice at this index.
    Choice(usize),
    Deny,
    Grant,
}

/// Where the card stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The card does not hold the keyboard: nothing acts.
    Preparing,
    /// The card takes the person's answer.
    Asking,
}

/// Everything the card shows, borrowed from the state.
#[derive(Clone, Copy, Debug)]
pub struct CardModel<'a> {
    pub request: &'a Request,
    pub focus: Focus,
    pub phase: Phase,
    /// The guard window after the keyboard came: grant is off.
    pub guard: bool,
}

impl CardModel<'_> {
    /// The parts in Tab order: the choices, deny, grant.
    #[must_use]
    pub fn parts(&self) -> Vec<Focus> {
        (0..self.request.choices.len())
            .map(Focus::Choice)
            .chain([Focus::Deny, Focus::Grant])
            .collect()
    }

    /// The part after (or before, `backwards`) the focused one, wrapping.
    #[must_use]
    pub fn cycle(&self, backwards: bool) -> Focus {
        let parts = self.parts();
        let count = parts.len();
        let at = parts.iter().position(|&p| p == self.focus).unwrap_or(0);
        let next = if backwards {
            (at + count - 1) % count
        } else {
            (at + 1) % count
        };
        parts.get(next).copied().unwrap_or(Focus::Deny)
    }

    /// Whether the deny button and the choices take an answer.
    #[must_use]
    pub fn asking(&self) -> bool {
        self.phase == Phase::Asking
    }

    /// Whether the grant button takes an answer.
    #[must_use]
    pub fn grant_enabled(&self) -> bool {
        self.asking() && !self.guard
    }

    /// The title, by kind.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self.request.kind {
            Kind::Camera => copy::ACCESS_TITLE_CAMERA,
            Kind::ScreenshotAlways => copy::ACCESS_TITLE_SCREENSHOT_ALWAYS,
            Kind::ScreenshotOnce => copy::ACCESS_TITLE_SCREENSHOT_ONCE,
            Kind::Location => copy::ACCESS_TITLE_LOCATION,
            Kind::Wallpaper => copy::ACCESS_TITLE_WALLPAPER,
            Kind::Generic { .. } => copy::ACCESS_TITLE_GENERIC,
        }
    }

    /// The body, by kind, with the host suffix after a space for an app
    /// without an id. A request of unknown kind has none but that suffix.
    #[must_use]
    pub fn body(&self) -> Option<String> {
        let base = match self.request.kind {
            Kind::Camera | Kind::Location | Kind::Wallpaper => Some(copy::ACCESS_BODY_REMEMBERED),
            Kind::ScreenshotAlways => Some(copy::ACCESS_BODY_SCREENSHOT_ALWAYS),
            Kind::ScreenshotOnce => Some(copy::ACCESS_BODY_SCREENSHOT_ONCE),
            Kind::Generic { .. } => None,
        };
        match (&self.request.identity, base) {
            (Identity::Host, Some(base)) => {
                Some(format!("{base} {}", copy::ACCESS_BODY_HOST_SUFFIX))
            }
            (Identity::Host, None) => Some(copy::ACCESS_BODY_HOST_SUFFIX.to_owned()),
            (_, base) => base.map(str::to_owned),
        }
    }

    /// The node the focus ring goes round: a pick's chosen segment, or the
    /// focused control.
    #[must_use]
    pub fn focus_key(&self) -> Key {
        match self.focus {
            Focus::Deny => deny_key(),
            Focus::Grant => grant_key(),
            Focus::Choice(index) => match self.request.choices.get(index) {
                Some(Choice::Pick { selected, .. }) => segment_key(&choice_key(index), *selected),
                _ => choice_key(index),
            },
        }
    }
}

/// The glyph of `kind`, from the suite's icons.
#[must_use]
pub fn glyph(kind: &Kind) -> &'static str {
    match kind {
        Kind::Camera => "video",
        Kind::ScreenshotAlways | Kind::ScreenshotOnce => "monitor",
        Kind::Location => "pin",
        Kind::Wallpaper => "image",
        Kind::Generic { .. } => "shield",
    }
}

/// The card.
#[must_use]
pub fn card_key() -> Key {
    Key::named("access-card")
}

/// The control of choice `index`.
#[must_use]
pub fn choice_key(index: usize) -> Key {
    Key::named(&format!("access-choice-{index}"))
}

/// The deny button.
#[must_use]
pub fn deny_key() -> Key {
    Key::named("access-deny")
}

/// The grant button.
#[must_use]
pub fn grant_key() -> Key {
    Key::named("access-grant")
}

fn inner_width(theme: &Theme) -> f32 {
    CARD_W - 2.0 * theme.spacing.lg
}

fn wrapped(key: Key, text: &str, size: f32, weight: Weight, role: Role, width: f32) -> View {
    view::text(key, text, text_style(size, weight, false, role)).max_width(width)
}

fn label(theme: &Theme, key: Key, text: &str) -> View {
    view::text(
        key,
        text,
        text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        ),
    )
}

/// A name the card cannot vouch for: the warning glyph and `text`.
fn warning(theme: &Theme, text: &str) -> View {
    centred(view::row(Key::named("access-name")))
        .gap(theme.spacing.xs)
        .child(
            view::icon(Key::named("access-name-glyph"), "circle-alert", WARN_GLYPH)
                .tint(Role::Warning),
        )
        .child(wrapped(
            Key::named("access-name-text"),
            text,
            theme.type_scale.row_secondary,
            Weight::Regular,
            Role::Warning,
            inner_width(theme) - WARN_GLYPH - theme.spacing.xs,
        ))
}

fn facts(theme: &Theme, identity: &Identity) -> View {
    let width = inner_width(theme);
    let value = |key: &'static str, text: &str, weight: Weight| {
        wrapped(
            Key::named(key),
            text,
            theme.type_scale.row_secondary,
            weight,
            Role::TextHi,
            width,
        )
    };
    let facts = view::col(Key::named("access-facts"))
        .gap(theme.spacing.xs)
        .child(label(
            theme,
            Key::named("access-app-label"),
            copy::ACCESS_APP_LABEL,
        ));
    let (name, app_id) = match identity {
        Identity::Host => (warning(theme, copy::ACCESS_HOST), None),
        Identity::Unverified(app_id) => (warning(theme, copy::ACCESS_UNVERIFIED), Some(app_id)),
        Identity::Verified { name, app_id } => {
            (value("access-name", name, Weight::Regular), Some(app_id))
        }
    };
    let facts = facts.child(name);
    match app_id {
        Some(app_id) => facts
            .child(label(
                theme,
                Key::named("access-id-label"),
                copy::ACCESS_ID_LABEL,
            ))
            // Geist Mono, wrapped anywhere: the id is never cut.
            .child(value("access-id", app_id.as_str(), Weight::Mono)),
        None => facts,
    }
}
/// A quote of someone else's text under `caption`: a rule beside the wrapped
/// words. Its nodes' keys start with `prefix`. The NetworkManager secret card
/// shares it.
pub(crate) fn quote(theme: &Theme, prefix: &str, caption: &str, text: &str) -> View {
    let key = |part: &str| Key::named(&format!("{prefix}-quote{part}"));
    let rule = view::col(key("-rule"))
        .width(QUOTE_RULE)
        .fill(Role::HairlineControlStrong);
    let words = view::col(key("-words"))
        .padding_sides(QUOTE_PAD, 0.0, QUOTE_PAD)
        .child(wrapped(
            key(""),
            text,
            theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
            inner_width(theme) - QUOTE_RULE - QUOTE_INSET,
        ));
    view::col(key("-block"))
        .gap(theme.spacing.xs)
        .child(label(theme, key("-label"), caption))
        .child(
            view::row(key("-row"))
                .gap(QUOTE_INSET)
                .child(rule)
                .child(words),
        )
}

/// One choice's row: its label, then a check capsule (a toggle) or a
/// segmented control (a pick) whose option labels are cut to share the
/// rest of the row.
fn choice(theme: &Theme, index: usize, item: &Choice, enabled: bool, cx: &ViewCx<'_>) -> View {
    let width = inner_width(theme);
    let gap = theme.spacing.md;
    let body = theme.type_scale.body;
    let (text, control_view, label_room) = match item {
        Choice::Toggle { label, on, .. } => (
            label.as_str(),
            check_capsule(choice_key(index), *on, enabled, cx),
            width - gap - control::CHECK_CAPSULE_WIDTH,
        ),
        Choice::Pick {
            label,
            options,
            selected,
            ..
        } => {
            let label_room = (width - gap) * PICK_LABEL_SHARE;
            let count = options.len().max(1) as f32;
            let room = width - gap - label_room;
            // The card's padding and gaps, then each segment's own padding.
            let per = (room - 2.0 * spacing::XS - (count - 1.0) * spacing::SM) / count
                - 2.0 * spacing::MD;
            let shown: Vec<String> = options
                .iter()
                .map(|(_, text)| nav::ellipsize(text, per, body))
                .collect();
            let words: Vec<&str> = shown.iter().map(String::as_str).collect();
            (
                label.as_str(),
                segmented(choice_key(index), &words, *selected, cx),
                label_room,
            )
        }
    };
    let words = view::col(Key::named(&format!("access-choice-{index}-words")))
        .grow()
        .child(wrapped(
            Key::named(&format!("access-choice-{index}-label")),
            text,
            body,
            Weight::Regular,
            Role::TextHi,
            label_room,
        ));
    centred(view::row(Key::named(&format!("access-choice-{index}-row"))))
        .height(spacing::ROW_HEIGHT)
        .gap(gap)
        .child(words)
        .child(control_view)
}

/// The card for `model` in `theme`, its controls built with `cx`.
#[must_use]
pub fn card(theme: &Theme, model: &CardModel<'_>, cx: &ViewCx<'_>) -> View {
    let space = theme.spacing;
    let width = inner_width(theme);
    let request = model.request;
    let mut column = view::col(card_key())
        .haze(theme.radius_lg)
        .width(CARD_W)
        .padding(space.lg)
        .gap(space.md);
    column.style.align_items = AlignItems::STRETCH;
    let header = centred(view::col(Key::named("access-header")))
        .gap(space.sm)
        .child(
            view::icon(Key::named("access-glyph"), glyph(&request.kind), GLYPH_SIZE)
                .tint(Role::Accent),
        )
        .child(wrapped(
            Key::named("access-title"),
            model.title(),
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
            width,
        ));
    column = column.child(header).child(facts(theme, &request.identity));
    if let Some(body) = model.body() {
        column = column.child(wrapped(
            Key::named("access-body"),
            &body,
            theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
            width,
        ));
    }
    if let Kind::Generic { quote: text } = &request.kind {
        column = column.child(quote(theme, "access", copy::ACCESS_QUOTE_LABEL, text));
    }
    for (index, item) in request.choices.iter().enumerate() {
        column = column.child(choice(theme, index, item, model.asking(), cx));
    }
    if model.phase == Phase::Preparing {
        column = column.child(
            centred(view::col(Key::named("access-preparing-row"))).child(wrapped(
                Key::named("access-preparing"),
                copy::ACCESS_PREPARING,
                theme.type_scale.body,
                Weight::Regular,
                Role::TextLo,
                width,
            )),
        );
    }
    let mut buttons = centred(view::row(Key::named("access-buttons"))).gap(space.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    column.child(
        buttons
            .child(button(
                deny_key(),
                copy::ACCESS_DENY,
                ButtonKind::Cancel,
                model.asking(),
                cx,
            ))
            .child(button(
                grant_key(),
                copy::ACCESS_GRANT,
                ButtonKind::Main,
                model.grant_enabled(),
                cx,
            )),
    )
}

/// The card's surface of a modal request: polkit's dim with the card centred
/// on it. A non-modal request's surface is the card alone.
#[must_use]
pub fn card_surface_in(
    theme: &Theme,
    size: (f32, f32),
    model: &CardModel<'_>,
    modal: bool,
    cx: &ViewCx<'_>,
) -> View {
    if modal {
        crate::polkit::view::dim(size).child(card(theme, model, cx))
    } else {
        card(theme, model, cx)
    }
}

/// [`card_surface_in`] with its controls at rest, for the tests.
#[cfg(test)]
#[must_use]
pub fn card_surface(theme: &Theme, size: (f32, f32), model: &CardModel<'_>, modal: bool) -> View {
    let look = celestina_app::SurfaceLook {
        theme,
        size,
        text_scale: crate::island::text_scale_of(theme),
        reduced_motion: true,
    };
    let tree = celestina_ui::Tree::new(true, theme);
    celestina_app::ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
        card_surface_in(theme, size, model, modal, cx)
    })
}

#[cfg(test)]
mod tests;
