//! The pairing dialog's model: what the agent asked, one request at a time,
//! and the PIN the person types. The dialog is the window's modal; the page
//! decides what an answer does.
//!
//! The PIN lives in a [`SecretInput`] from the first key to the answer: it is
//! never a `String` before it leaves, never `Debug`, and the keyboard
//! leaving the window wipes it. Nothing here prints a request or a code.

use std::fmt;

use celestina_app::{
    controls::{button, secret_text_field, ButtonKind},
    Key, SecretInput, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Secret, SecretFieldState, MAX_SECRET_BYTES};
use cuprita_core::agent::{Agent, AgentAnswer, AgentBusy, AgentRequest};
use taffy::{AlignItems, FlexDirection, JustifyContent, LengthPercentageAuto};

use crate::copy;

/// The longest PIN BlueZ takes (a legacy PIN is 1 to 16 characters).
pub const MAX_PIN: usize = 16;

pub fn pin_key() -> Key {
    Key::named("cuprita-bt-pin")
}

pub fn confirm_key() -> Key {
    Key::named("cuprita-bt-dialog-confirm")
}

pub fn reject_key() -> Key {
    Key::named("cuprita-bt-dialog-reject")
}

pub fn accept_key() -> Key {
    Key::named("cuprita-bt-dialog-accept")
}

pub fn cancel_key() -> Key {
    Key::named("cuprita-bt-dialog-cancel")
}

/// The answer a typed `pin` makes: the PIN itself, or a cancellation when it
/// is empty or longer than BlueZ takes, so a wrong PIN is never sent. The
/// text is copied once, into the answer that goes to the agent.
pub fn pin_answer(pin: &Secret) -> AgentAnswer {
    if !(1..=MAX_PIN).contains(&SecretFieldState::of(pin).dots()) {
        return AgentAnswer::Cancelled;
    }
    let mut bytes = Vec::with_capacity(MAX_SECRET_BYTES);
    if pin.write_to(&mut bytes).is_err() {
        return AgentAnswer::Cancelled;
    }
    String::from_utf8(bytes).map_or(AgentAnswer::Cancelled, AgentAnswer::Pin)
}

/// What the dialog does with a key of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Confirm,
    Reject,
    Accept,
    Cancel,
}

/// The dialog's button that `key` is, if it is one.
pub fn press_of(key: Key) -> Option<Press> {
    [
        (confirm_key(), Press::Confirm),
        (reject_key(), Press::Reject),
        (accept_key(), Press::Accept),
        (cancel_key(), Press::Cancel),
    ]
    .into_iter()
    .find_map(|(own, press)| (own == key).then_some(press))
}

/// The one request on screen, the PIN being typed for it and where the
/// agent stands.
pub struct Pairing {
    agent: Agent,
    pin: SecretInput,
}

impl fmt::Debug for Pairing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The agent holds the request, with the device and the passkey.
        f.debug_struct("Pairing")
            .field("open", &self.agent.pending().is_some())
            .finish_non_exhaustive()
    }
}

impl Default for Pairing {
    fn default() -> Pairing {
        Pairing::new()
    }
}

impl Pairing {
    pub fn new() -> Pairing {
        Pairing {
            agent: Agent::new(),
            pin: SecretInput::new(pin_key()),
        }
    }

    /// Takes a request from the agent. `Cancel` withdraws the one on screen
    /// and clears the PIN; a request while another is on screen is `Busy`
    /// and leaves the one on screen alone.
    ///
    /// # Errors
    ///
    /// [`AgentBusy`]: a request is already on screen.
    pub fn request(&mut self, request: AgentRequest) -> Result<(), AgentBusy> {
        let withdraws = request == AgentRequest::Cancel;
        let taken = self.agent.request(request);
        if withdraws || taken.is_ok() {
            self.pin.clear();
        }
        taken
    }

    /// The request on screen.
    pub fn pending(&self) -> Option<&AgentRequest> {
        self.agent.pending()
    }

    /// The dialog is open.
    pub fn is_open(&self) -> bool {
        self.agent.pending().is_some()
    }

    /// The name of the device the request is about.
    pub fn device(&self) -> Option<&str> {
        match self.agent.pending()? {
            AgentRequest::Pin { device }
            | AgentRequest::Confirm { device, .. }
            | AgentRequest::DisplayPasskey { device, .. } => Some(device),
            AgentRequest::Cancel => None,
        }
    }

    /// The PIN's field, for the window to hand its keys to.
    pub fn secret(&mut self) -> &mut SecretInput {
        &mut self.pin
    }

    /// How many characters of PIN are typed.
    pub fn typed(&self) -> usize {
        self.pin.state().dots()
    }

    /// Whether the PIN can be sent: 1 to [`MAX_PIN`] characters.
    pub fn pin_ready(&self) -> bool {
        (1..=MAX_PIN).contains(&self.typed())
    }

    /// Closes the dialog with `answer` for the request on screen: the
    /// request and its answer, which the caller sends on. The PIN has its own
    /// way out: [`Pairing::submit_pin`].
    pub fn answer(&mut self, answer: AgentAnswer) -> Option<(AgentRequest, AgentAnswer)> {
        // A PIN is never handed in: only the field's own text may become one.
        let answer = match answer {
            AgentAnswer::Pin(_) => AgentAnswer::Cancelled,
            other => other,
        };
        self.pin.clear();
        self.agent.answer(answer)
    }

    /// Closes the dialog with the typed PIN, taken out of its field. An empty
    /// or over-long PIN cancels instead of sending a wrong one.
    pub fn submit_pin(&mut self) -> Option<(AgentRequest, AgentAnswer)> {
        let answer = self.take_pin();
        self.pin.clear();
        self.agent.answer(answer)
    }

    /// The typed PIN as an answer.
    fn take_pin(&mut self) -> AgentAnswer {
        pin_answer(&self.pin.take())
    }

    /// The dialog's content: the title, the line under it, the passkey or
    /// the PIN field, and the buttons. The first focusable node is the one
    /// the window focuses as the dialog opens: the field of a PIN, the
    /// button that agrees for a passkey to compare.
    pub fn view(&self, cx: &ViewCx<'_>) -> Option<View> {
        let request = self.agent.pending()?;
        let (kind, device, passkey) = request.presentation()?;
        let size = cx.theme.type_scale;
        let title = view::text(
            Key::named("cuprita-bt-dialog-title"),
            &copy::pair_with(device),
            TextStyle {
                size: size.title,
                weight: Weight::Semibold,
                tabular: false,
                role: Role::TextHi,
            },
        );
        let line = match kind {
            "pin" => copy::PAIR_TYPE_PIN,
            "confirm" => copy::PAIR_CHECK_CODE,
            _ => copy::PAIR_TYPE_CODE_THERE,
        };
        let line = view::text(
            Key::named("cuprita-bt-dialog-line"),
            line,
            TextStyle {
                size: size.body,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextLo,
            },
        );
        let mut content = view::col(Key::named("cuprita-bt-dialog"))
            .gap(spacing::SM)
            .child(title)
            .child(line);
        let buttons = match kind {
            "pin" => {
                content = content.child(secret_text_field(
                    &self.pin,
                    copy::PIN_PLACEHOLDER,
                    None,
                    cx,
                ));
                vec![
                    button(
                        accept_key(),
                        copy::ACCEPT,
                        ButtonKind::Main,
                        self.pin_ready(),
                        cx,
                    ),
                    button(cancel_key(), copy::CANCEL, ButtonKind::Cancel, true, cx),
                ]
            }
            "confirm" => {
                content = content.child(code(passkey, cx));
                vec![
                    button(confirm_key(), copy::MATCHES, ButtonKind::Main, true, cx),
                    button(
                        reject_key(),
                        copy::DOES_NOT_MATCH,
                        ButtonKind::Cancel,
                        true,
                        cx,
                    ),
                ]
            }
            _ => {
                content = content.child(code(passkey, cx));
                vec![button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )]
            }
        };
        // Reversed, so the button that agrees is first in the order Tab
        // walks and last on screen, as the preview draws it.
        let mut row = view::row(Key::named("cuprita-bt-dialog-buttons"))
            .gap(spacing::SM)
            .children(buttons);
        row.style.flex_direction = FlexDirection::RowReverse;
        row.style.justify_content = JustifyContent::FLEX_START;
        row.style.margin.top = LengthPercentageAuto::length(spacing::LG - spacing::SM);
        Some(content.child(row))
    }
}

/// The passkey, large and centred (the preview's `.code`).
fn code(passkey: u32, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(Key::named("cuprita-bt-dialog-code")).child(view::text(
        Key::named("cuprita-bt-dialog-code-text"),
        // Six digits, with the leading zeros a passkey has.
        &format!("{passkey:06}"),
        TextStyle {
            size: cx.theme.type_scale.display,
            weight: Weight::Semibold,
            tabular: true,
            role: Role::TextHi,
        },
    ));
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node.style.margin.top = LengthPercentageAuto::length(spacing::MD - spacing::SM);
    node
}
