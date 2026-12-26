//! The NetworkManager secret card (CEL-I-072, spec §4.3): facts, the server's
//! quote, one password field per secret and the buttons, as a pure view.
//!
//! No field shows a glyph of its secret: one dot per character up to
//! [`celestina_ui::MAX_SECRET_DOTS`], as polkit's does.

use celestina_app::controls::{button, secret_text_field_of_enabled, ButtonKind};
use celestina_app::ViewCx;
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::nm_secrets::{
    Fact, FactLabel, FactValue, FieldLabel, FieldSpec, Kind, Request, Security,
};
use celestina_ui::{view, Key, SecretFieldState, View};
use taffy::{AlignItems, JustifyContent};

use crate::access::view::quote;
use crate::copy;
use crate::island::view::{centred, text_style};
use crate::polkit::view::{CARD_W, GLYPH_SIZE};

/// The spinner beside the waiting line, logical px (preview A).
const SPINNER_SIZE: f32 = 14.0;
/// The gap between two fields, logical px (preview A; no token names it).
const FIELD_GAP: f32 = 10.0;
/// The fewest digits a SIM takes as a PIN.
const MIN_PIN_DIGITS: usize = 4;

/// What the keyboard acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The field at this index.
    Field(usize),
    Cancel,
    Main,
}

/// Where the card stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The card does not hold the keyboard: nothing acts.
    Preparing,
    /// The card takes the secrets.
    Asking,
    /// The secrets are with NetworkManager: only cancel acts.
    Waiting,
}

/// Why the card asks again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardError {
    /// The stored secret did not work.
    SavedFailed,
    /// The one typed on this card did not work.
    Wrong,
}

/// Everything the card shows.
pub struct CardModel<'a> {
    pub request: &'a Request,
    /// One per field of the request, in its order.
    pub fields: Vec<SecretFieldState>,
    pub error: Option<CardError>,
    pub focus: Focus,
    pub phase: Phase,
    /// The waiting spinner's angle, degrees.
    pub spin: f32,
}

impl CardModel<'_> {
    /// The parts in Tab order: the fields, cancel, main.
    #[must_use]
    pub fn parts(&self) -> Vec<Focus> {
        if self.phase == Phase::Waiting {
            return vec![Focus::Cancel];
        }
        (0..self.fields.len())
            .map(Focus::Field)
            .chain([Focus::Cancel, Focus::Main])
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
        parts.get(next).copied().unwrap_or(Focus::Cancel)
    }

    /// Whether the main button acts: every field has content, and a PIN enough
    /// digits. Whether a password is well formed is NetworkManager's to judge.
    #[must_use]
    pub fn ready(&self) -> bool {
        let least = match self.request.kind {
            Kind::SimPin => MIN_PIN_DIGITS,
            _ => 1,
        };
        self.phase == Phase::Asking
            && !self.fields.is_empty()
            && self.fields.iter().all(|field| field.dots() >= least)
    }

    /// Whether the cancel button acts.
    #[must_use]
    pub fn can_cancel(&self) -> bool {
        self.phase != Phase::Preparing
    }

    /// The line under the first field.
    #[must_use]
    pub fn error_line(&self) -> Option<&'static str> {
        let sim = self.request.kind == Kind::SimPin;
        self.error.map(|error| match error {
            CardError::SavedFailed if sim => copy::NMS_PIN_SAVED_FAILED,
            CardError::SavedFailed => copy::NMS_SAVED_FAILED,
            CardError::Wrong if sim => copy::NMS_PIN_WRONG,
            CardError::Wrong => copy::NMS_WRONG,
        })
    }

    /// Whether the field at `index` shows the error under it.
    #[must_use]
    pub fn field_has_error(&self, index: usize) -> bool {
        index == 0 && self.error.is_some()
    }

    /// The title, by kind.
    #[must_use]
    pub fn title(&self) -> &'static str {
        match self.request.kind {
            Kind::WifiPersonal { .. } | Kind::WifiWep { .. } => copy::NMS_TITLE_WIFI,
            Kind::Enterprise { .. } | Kind::EnterpriseTls => copy::NMS_TITLE_ENTERPRISE,
            Kind::Vpn { .. } => copy::NMS_TITLE_VPN,
            Kind::SimPin => copy::NMS_TITLE_SIM,
            Kind::Other { .. } => copy::NMS_TITLE_OTHER,
        }
    }

    /// The main button's label.
    #[must_use]
    pub fn main_label(&self) -> &'static str {
        match self.request.kind {
            Kind::SimPin => copy::NMS_UNLOCK,
            _ => copy::NMS_CONNECT,
        }
    }

    /// The line over the buttons, none while the card asks.
    #[must_use]
    pub fn status(&self) -> Option<&'static str> {
        match self.phase {
            Phase::Preparing => Some(copy::NMS_PREPARING),
            Phase::Asking => None,
            Phase::Waiting if self.request.kind == Kind::SimPin => Some(copy::NMS_UNLOCKING),
            Phase::Waiting => Some(copy::NMS_CONNECTING),
        }
    }
}

/// The glyph of `kind`, from the suite's icons.
#[must_use]
pub fn glyph(kind: &Kind) -> &'static str {
    match kind {
        Kind::WifiPersonal { .. } | Kind::WifiWep { .. } => "wifi",
        Kind::Enterprise { .. } | Kind::EnterpriseTls => "key",
        Kind::Vpn { .. } => "lock",
        Kind::SimPin => "hash",
        Kind::Other { .. } => "shield",
    }
}

/// The words of a fact's label.
#[must_use]
pub fn fact_label(label: FactLabel) -> &'static str {
    match label {
        FactLabel::Network => copy::NMS_FACT_NETWORK,
        FactLabel::Security => copy::NMS_FACT_SECURITY,
        FactLabel::Identity => copy::NMS_FACT_IDENTITY,
        FactLabel::Vpn => copy::NMS_FACT_VPN,
        FactLabel::Type => copy::NMS_FACT_TYPE,
        FactLabel::User => copy::NMS_FACT_USER,
        FactLabel::Connection => copy::NMS_FACT_CONNECTION,
    }
}

/// The words of a fact's value.
#[must_use]
pub fn fact_value(value: &FactValue) -> String {
    match value {
        FactValue::Text(text) => text.clone(),
        FactValue::Unnamed => copy::NET_UNNAMED.to_owned(),
        FactValue::Security(security) => match security {
            Security::Wpa2Personal => copy::NMS_WPA2_PERSONAL.to_owned(),
            Security::Wpa3Personal => copy::NMS_WPA3_PERSONAL.to_owned(),
            Security::Wep => copy::NET_WEP.to_owned(),
            Security::Wpa2Enterprise(eap) => copy::nms_wpa2_enterprise(eap.name()),
        },
    }
}

/// The words of a field's label: the shell's, or a VPN plugin's own.
#[must_use]
pub fn field_label(label: &FieldLabel) -> &str {
    match label {
        FieldLabel::Password => copy::NMS_FIELD_PASSWORD,
        FieldLabel::WepKey => copy::NMS_FIELD_WEP,
        FieldLabel::PrivateKeyPassword => copy::NMS_FIELD_PRIVATE_KEY,
        FieldLabel::Pin => copy::NMS_FIELD_PIN,
        FieldLabel::Plugin(label) => label,
    }
}

/// The card.
#[must_use]
pub fn card_key() -> Key {
    Key::named("nm-secret-card")
}

/// The field at `index`.
#[must_use]
pub fn field_key(index: usize) -> Key {
    Key::named(&format!("nm-secret-field-{index}"))
}

/// The cancel button.
#[must_use]
pub fn cancel_key() -> Key {
    Key::named("nm-secret-cancel")
}

/// The main button.
#[must_use]
pub fn main_key() -> Key {
    Key::named("nm-secret-main")
}

/// The node that carries `focus`.
#[must_use]
pub fn focus_key(focus: Focus) -> Key {
    match focus {
        Focus::Field(index) => field_key(index),
        Focus::Cancel => cancel_key(),
        Focus::Main => main_key(),
    }
}

fn inner_width(theme: &Theme) -> f32 {
    CARD_W - 2.0 * theme.spacing.lg
}

fn wrapped(key: Key, text: &str, size: f32, weight: Weight, role: Role, width: f32) -> View {
    view::text(key, text, text_style(size, weight, false, role)).max_width(width)
}

/// A caption over a value or a field, wrapped: a plugin's label may be long.
fn label(theme: &Theme, key: Key, text: &str) -> View {
    wrapped(
        key,
        text,
        theme.type_scale.caption,
        Weight::Regular,
        Role::TextLo,
        inner_width(theme),
    )
}

fn facts(theme: &Theme, facts: &[Fact]) -> View {
    let mut column = view::col(Key::named("nm-secret-facts")).gap(theme.spacing.xs);
    for (index, fact) in facts.iter().enumerate() {
        let weight = if fact.mono {
            Weight::Mono
        } else {
            Weight::Regular
        };
        column = column
            .child(label(
                theme,
                Key::named(&format!("nm-secret-fact-{index}-label")),
                fact_label(fact.label),
            ))
            .child(wrapped(
                Key::named(&format!("nm-secret-fact-{index}")),
                &fact_value(&fact.value),
                theme.type_scale.row_secondary,
                weight,
                Role::TextHi,
                inner_width(theme),
            ));
    }
    column
}

fn field(
    theme: &Theme,
    model: &CardModel<'_>,
    index: usize,
    spec: &FieldSpec,
    cx: &ViewCx<'_>,
) -> View {
    let name = field_label(&spec.label);
    let placeholder = match spec.label {
        FieldLabel::Pin => copy::NMS_FIELD_PIN_PLACEHOLDER,
        _ => name,
    };
    view::col(Key::named(&format!("nm-secret-field-{index}-block")))
        .gap(theme.spacing.xs)
        .child(label(
            theme,
            Key::named(&format!("nm-secret-field-{index}-label")),
            name,
        ))
        .child(secret_text_field_of_enabled(
            field_key(index),
            model.fields.get(index).copied().unwrap_or_default(),
            placeholder,
            model.error_line().filter(|_| model.field_has_error(index)),
            model.phase == Phase::Asking,
            cx,
        ))
}

fn status(theme: &Theme, model: &CardModel<'_>, text: &str) -> View {
    let mut row = centred(view::row(Key::named("nm-secret-status"))).gap(theme.spacing.sm);
    row.style.justify_content = JustifyContent::CENTER;
    if model.phase == Phase::Waiting {
        row = row.child(
            view::icon(
                Key::named("nm-secret-spinner"),
                "loader-circle",
                SPINNER_SIZE,
            )
            .tint(Role::TextLo)
            .rotate(model.spin)
            .at_once(),
        );
    }
    row.child(view::text(
        Key::named("nm-secret-status-text"),
        text,
        text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
    ))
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
    let header = centred(view::col(Key::named("nm-secret-header")))
        .gap(space.sm)
        .child(
            view::icon(
                Key::named("nm-secret-glyph"),
                glyph(&request.kind),
                GLYPH_SIZE,
            )
            .tint(Role::Accent),
        )
        .child(wrapped(
            Key::named("nm-secret-title"),
            model.title(),
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
            width,
        ));
    column = column.child(header).child(facts(theme, &request.facts));
    if request.kind == Kind::SimPin {
        column = column.child(wrapped(
            Key::named("nm-secret-body"),
            copy::NMS_BODY_SIM,
            theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
            width,
        ));
    }
    if let Some(text) = &request.quote {
        column = column.child(quote(theme, "nm-secret", copy::NMS_QUOTE_LABEL, text));
    }
    let mut fields = view::col(Key::named("nm-secret-fields")).gap(FIELD_GAP);
    for (index, spec) in request.fields.iter().enumerate() {
        fields = fields.child(field(theme, model, index, spec, cx));
    }
    column = column.child(fields);
    if let Some(text) = model.status() {
        column = column.child(status(theme, model, text));
    }
    let mut buttons = centred(view::row(Key::named("nm-secret-buttons"))).gap(space.sm);
    buttons.style.justify_content = JustifyContent::FLEX_END;
    column.child(
        buttons
            .child(button(
                cancel_key(),
                copy::NMS_CANCEL,
                ButtonKind::Cancel,
                model.can_cancel(),
                cx,
            ))
            .child(button(
                main_key(),
                model.main_label(),
                ButtonKind::Main,
                model.ready(),
                cx,
            )),
    )
}

/// The card's surface: polkit's dim with the card centred on it.
#[must_use]
pub fn card_surface_in(
    theme: &Theme,
    size: (f32, f32),
    model: &CardModel<'_>,
    cx: &ViewCx<'_>,
) -> View {
    crate::polkit::view::dim(size).child(card(theme, model, cx))
}

/// [`card_surface_in`] with its controls at rest, for the tests.
#[cfg(test)]
#[must_use]
pub fn card_surface(theme: &Theme, size: (f32, f32), model: &CardModel<'_>) -> View {
    let look = celestina_app::SurfaceLook {
        theme,
        size,
        text_scale: crate::island::text_scale_of(theme),
        reduced_motion: true,
    };
    let tree = celestina_ui::Tree::new(true, theme);
    celestina_app::ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
        card_surface_in(theme, size, model, cx)
    })
}

#[cfg(test)]
mod tests;
