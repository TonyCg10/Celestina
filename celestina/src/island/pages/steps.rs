//! The steps of the connectivity sheets: what a sheet shows in place of its
//! list when a row needs a typed value or has a card (the approved preview's
//! variant B). One pure model shared by both sheets: [`SheetStep`] says which
//! step, [`StepModel`] adds what the Island holds while it is open, [`view`]
//! draws it, [`ask_for`] turns a node the person used into what the step
//! asks of the Island, and [`opens`] says which step a node of the list
//! opens. A click on a row never runs its action: it opens the row's card
//! (amendment 1 of the design), and the card's buttons ask.
//!
//! A click on a network row never connects, disconnects or switches
//! anything: it opens the row's card ([`SheetStep::NetDetail`]), whose
//! buttons ask for the action. The one exception is an unsaved passphrase
//! network (or a saved one whose password failed), which opens the password
//! step, its card. The card is the same for Wi-Fi, wired and VPN rows; it
//! shows the facts that row has and the buttons the domain accepts now.
//!
//! The back control is not drawn here: it lives in the sheet's subtitle,
//! which names it by [`back_key`] and the step by [`title`]. Keyboard: the
//! Island sends a typed character to the secret field first and nowhere
//! else; Enter on a button is `ask_for(model, focus_key(model))`, Escape is
//! `ask_for(model, back_key())`, and Tab walks [`StepModel::tab`]. A detail
//! card draws, walks and answers for the same buttons ([`DetailParts`] for a
//! network, [`DeviceParts`] for a device): the Island builds its model with
//! `DetailParts::of(state, step)` and `DeviceParts::of(state, step)`. The
//! primary button is the filled accent one on the right (Enter presses it),
//! the secondary one is the danger text button on the left.
//!
//! A view never holds or returns the secret: the field draws
//! [`SecretFieldState`]'s dots, one per typed character, and nothing else. The PIN of a device
//! is not a secret: the Island passes it in [`StepModel::name`], and nothing
//! here logs it.
//!
//! The Bluetooth steps are the card of every device row (`DeviceDetail`, the
//! device paired or in range) and the three questions of a pairing
//! (`Confirm`, `Passkey`, `Pin`). Leaving a pairing step by its cancel
//! control, Escape or the back control is one answer, [`StepAsk::Back`]: the
//! Island withdraws the request when it leaves such a step. A step whose
//! device is gone from the list is not drawn (an incoming file's is: its
//! sender need not be listed).
//!
//! Authorization, service and incoming file (`Authorize`, `Service`, `Push`)
//! are consent steps: the focus starts on the negative control and leaving
//! one says no. `Withdrawn` is the line a step ends in when the device
//! cancels.

use celestina_app::{
    controls::{button, secret_text_field_of, text_field_of, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::bluetooth_files::{FileKind, ServiceName};
use celestina_shell::connectivity::{
    validate, Action, BtAddress, BtIcon, BtRow, NetKind, NetRow, NetSection, NetSecurity, NetState,
    RowId,
};
use celestina_ui::{view, Key, SecretFieldState, View};
use taffy::{AlignItems, JustifyContent};

use super::{
    bluetooth::{self, alias_of},
    network::{self, hidden_key, row_key},
    rows::{self, Line, Trailing},
};
use crate::{
    connectivity::{
        pairing::pin_is_sound,
        state::{ConnectivityState, RowStatus},
        AskAgent, HiddenName, PushAsk,
    },
    copy,
    island::{
        state::PAGE_SIZE,
        view::{centred, text_style},
    },
};

/// The widest a sentence of a step gets before it wraps: the sheet's content
/// less the step's own side padding.
const WRAP_W: f32 = PAGE_SIZE.0 - 64.0;
/// The tile of a file's row and its glyph.
/// The room of the label beside a wrapped value.
const KV_LABEL_ROOM: f32 = 120.0;
/// Between the lines of the file's name and its size.
const FILE_LINE_GAP: f32 = 2.0;
const FILE_TILE: f32 = 36.0;
const FILE_GLYPH: f32 = 18.0;
/// The file row's inner padding and the gap between its tile and its text,
/// logical px (the approved preview's 10 / 12 / 12).
const FILE_PAD_Y: f32 = 10.0;
const FILE_PAD_X: f32 = 12.0;
const FILE_GAP: f32 = 12.0;
/// The wrap width of a file's name: what is left of [`WRAP_W`] beside the
/// tile.
const FILE_NAME_W: f32 = WRAP_W - 2.0 * FILE_PAD_X - FILE_TILE - FILE_GAP;

/// A line of the detail step: label left, value right.
const KV_H: f32 = 28.0;

/// A step of a connectivity sheet (not the domain's checked
/// `celestina_shell::connectivity::Step`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SheetStep {
    /// The password of network `row`; `wrong` when the last try was refused.
    Password { row: RowId, wrong: bool },
    /// A hidden network's name and password.
    Hidden,
    /// The card of network `row` (Wi-Fi, wired or VPN): its facts and the
    /// buttons that join, leave, switch or forget it.
    NetDetail(RowId),
    /// Confirm that a code matches the one the device shows.
    Confirm { device: BtAddress, passkey: u32 },
    /// A code to type on the device.
    Passkey { device: BtAddress, passkey: u32 },
    /// A PIN the device asks for.
    Pin(BtAddress),
    /// The card of a device: paired or in range.
    DeviceDetail(BtAddress),
    /// An unpaired device asks to pair with no code.
    Authorize(BtAddress),
    /// An unpaired device asks to use a service.
    Service {
        device: BtAddress,
        service: ServiceName,
        uuid: String,
    },
    /// A device sends a file.
    Push(PushAsk),
    /// The device withdrew what the step asked: the step's `title` and a
    /// line that says so, for a moment. Nothing waits on it.
    Withdrawn { title: String, alias: String },
}

impl SheetStep {
    /// Whether the step belongs to the Bluetooth sheet.
    #[must_use]
    pub fn is_bluetooth(&self) -> bool {
        matches!(
            self,
            Self::Confirm { .. }
                | Self::Passkey { .. }
                | Self::Pin(_)
                | Self::DeviceDetail(_)
                | Self::Authorize(_)
                | Self::Service { .. }
                | Self::Push(_)
                | Self::Withdrawn { .. }
        )
    }

    /// The device of a Bluetooth step.
    #[must_use]
    pub fn device(&self) -> Option<&BtAddress> {
        match self {
            Self::Confirm { device, .. }
            | Self::Passkey { device, .. }
            | Self::Pin(device)
            | Self::DeviceDetail(device)
            | Self::Authorize(device)
            | Self::Service { device, .. } => Some(device),
            Self::Push(push) => Some(&push.device),
            _ => None,
        }
    }

    /// The agent whose question the step would show.
    #[must_use]
    pub fn agent(&self) -> AskAgent {
        match self {
            Self::Push(_) => AskAgent::Files,
            _ => AskAgent::Pairing,
        }
    }

    /// The device of a pairing question: a step the agent or the device
    /// waits on, not a card.
    #[must_use]
    pub fn pairing_device(&self) -> Option<&BtAddress> {
        match self {
            Self::DeviceDetail(_) => None,
            other => other.device(),
        }
    }
}

/// Which part of the step the keyboard acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepFocus {
    /// The `n`-th field: 0 is the first (the name, in the hidden step).
    Field(u8),
    /// The button that acts.
    Primary,
    /// The other button: cancel, or forget in a card.
    Secondary,
    /// The back control of the sheet's subtitle.
    Back,
}

/// A step and what the Island holds while it is open.
#[derive(Clone, Copy, Debug)]
pub struct StepModel<'a> {
    pub step: &'a SheetStep,
    pub focus: StepFocus,
    /// What the secret field shows: never its content.
    pub secret: SecretFieldState,
    /// The typed network name of the hidden step, or the PIN of the PIN
    /// step; neither is a secret.
    pub name: &'a str,
    /// Which buttons a network's detail step has: [`DetailParts::of`] for
    /// this step and the state it is drawn from.
    pub detail: DetailParts,
    /// Which buttons a device's card has: [`DeviceParts::of`] for this step
    /// and the state it is drawn from.
    pub device: DeviceParts,
}

/// The buttons of a network's card. One rule decides what is drawn, what
/// Tab walks and what [`ask_for`] answers for: each is on only when the
/// domain's `validate` accepts its action now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DetailParts {
    /// The primary button leaves the network (a link in use).
    pub leave: bool,
    /// The primary button joins the network (a saved or open one not in use).
    pub join: bool,
    /// The secondary button forgets the network.
    pub forget: bool,
    /// For a VPN row, the primary button switches it: `Some(active)` holds
    /// whether the VPN is on now (the button asks for the opposite).
    pub vpn: Option<bool>,
    /// The password step's row waits for the system: the step sends nothing
    /// until the answer comes. A card of such a row has every button off
    /// instead.
    pub busy: bool,
}

impl DetailParts {
    /// The buttons of `step` in `state`: a card's, or for a password step
    /// only whether its row is busy; none for any other step and for a row
    /// that is gone.
    #[must_use]
    pub fn of(state: &ConnectivityState, step: &SheetStep) -> Self {
        let (SheetStep::NetDetail(row) | SheetStep::Password { row, .. }) = step else {
            return Self::default();
        };
        let found = state.network().ready().and_then(|section| section.row(row));
        match (step, found) {
            (_, None) => Self::default(),
            (SheetStep::NetDetail(_), Some(row)) => Self::of_row(state, row),
            (_, Some(row)) => Self {
                busy: state.net_status(row.id()) == RowStatus::Pending,
                ..Self::default()
            },
        }
    }

    /// The buttons of `row`'s card. A link in use can be left, one that is
    /// not can be joined when the domain takes the join; a saved profile can
    /// be forgotten (not a wired one). A VPN is switched by its primary
    /// button.
    pub(super) fn of_row(state: &ConnectivityState, row: &NetRow) -> Self {
        // A row that waits for the system offers nothing.
        if state.net_status(row.id()) == RowStatus::Pending {
            return Self::default();
        }
        let inventory = state.inventory();
        let accepted = |action: Action| validate(&action, &inventory).is_ok();
        let id = row.id();
        let active = row.state().is_active();
        let forget = accepted(Action::Forget(id.clone()));
        if row.kind() == NetKind::Vpn {
            return Self {
                vpn: accepted(Action::SetVpn(id.clone(), !active)).then_some(active),
                forget,
                ..Self::default()
            };
        }
        Self {
            leave: active && accepted(Action::Leave(id.clone())),
            join: !active && accepted(Action::Join(id.clone())),
            forget,
            vpn: None,
            busy: false,
        }
    }

    /// Whether the primary button is drawn.
    fn primary(self) -> bool {
        self.leave || self.join || self.vpn.is_some()
    }

    /// The buttons as the parts Tab walks, in order.
    fn order(self) -> Vec<StepFocus> {
        [
            self.primary().then_some(StepFocus::Primary),
            self.forget.then_some(StepFocus::Secondary),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// What the primary button of a device's card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceVerb {
    /// Disconnect a connected device.
    Disconnect,
    /// Connect a paired device that is not connected.
    Connect,
    /// Pair a device in range.
    Pair,
}

impl DeviceVerb {
    /// The action the verb names for `address`.
    fn action(self, address: &BtAddress) -> Action {
        let address = address.clone();
        match self {
            Self::Disconnect => Action::DisconnectDevice(address),
            Self::Connect => Action::ConnectDevice(address),
            Self::Pair => Action::Pair(address),
        }
    }

    /// What the Island is asked when the button is pressed.
    fn ask(self, address: &BtAddress) -> StepAsk {
        let address = address.clone();
        match self {
            Self::Disconnect => StepAsk::Disconnect(address),
            Self::Connect => StepAsk::Connect(address),
            Self::Pair => StepAsk::Pair(address),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Disconnect => copy::STEP_DISCONNECT,
            Self::Connect => copy::STEP_CONNECT,
            Self::Pair => copy::STEP_PAIR,
        }
    }
}

/// The buttons of a device's card. One rule decides what is drawn, what Tab
/// walks and what [`ask_for`] answers for; each button is there only when
/// the domain's `validate` would accept the action it asks for. Pairing is
/// left out as well while the shell has no pairing agent
/// ([`ConnectivityState::pairing_unavailable`]): nothing could answer what
/// the pairing asks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceParts {
    /// The primary button: disconnect a connected device, connect a paired
    /// one, pair one in range.
    pub primary: Option<DeviceVerb>,
    /// The secondary button: forget a paired device.
    pub forget: bool,
}

impl DeviceParts {
    /// The buttons of `step` in `state`; none for a step that is not a
    /// device's card and for a device that is gone.
    #[must_use]
    pub fn of(state: &ConnectivityState, step: &SheetStep) -> Self {
        let SheetStep::DeviceDetail(address) = step else {
            return Self::default();
        };
        let Some(row) = state
            .bluetooth()
            .ready()
            .and_then(|section| section.row(address))
        else {
            return Self::default();
        };
        let allowed = |action: Action| validate(&action, &state.inventory()).is_ok();
        let verb = if row.connected() {
            DeviceVerb::Disconnect
        } else if row.paired() {
            DeviceVerb::Connect
        } else {
            DeviceVerb::Pair
        };
        let offered = verb != DeviceVerb::Pair || !state.pairing_unavailable();
        Self {
            primary: (offered && allowed(verb.action(address))).then_some(verb),
            forget: allowed(Action::ForgetDevice(address.clone())),
        }
    }

    /// The buttons as the parts Tab walks, in order.
    fn order(self) -> Vec<StepFocus> {
        [
            self.primary.map(|_| StepFocus::Primary),
            self.forget.then_some(StepFocus::Secondary),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// What a step asks of the Island.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepAsk {
    /// Go back one level.
    Back,
    /// Send what is typed.
    Submit,
    /// Leave network `0`.
    Leave(RowId),
    /// Forget network `0`.
    Forget(RowId),
    /// Join network `0` (a saved or an open one).
    Join(RowId),
    /// Switch VPN `0` on (`true`) or off (`false`).
    SetVpn(RowId, bool),
    /// Disconnect a device.
    Disconnect(BtAddress),
    /// Connect a paired device.
    Connect(BtAddress),
    /// Pair a device in range.
    Pair(BtAddress),
    /// Forget a device.
    ForgetDevice(BtAddress),
    /// The code matches.
    Yes,
    /// The code does not match.
    No,
    /// Take the file.
    Accept,
    /// Refuse the file.
    Reject,
}

/// The back control of the sheet's subtitle.
#[must_use]
pub fn back_key() -> Key {
    Key::named("step-back")
}

/// The button that acts.
#[must_use]
pub fn primary_key() -> Key {
    Key::named("step-primary")
}

/// The other button.
#[must_use]
pub fn secondary_key() -> Key {
    Key::named("step-secondary")
}

/// The `n`-th field.
#[must_use]
pub fn field_key(n: u8) -> Key {
    Key::indexed("step-field", u64::from(n))
}

/// The node that carries `focus`.
#[must_use]
pub fn focus_key(focus: StepFocus) -> Key {
    match focus {
        StepFocus::Field(n) => field_key(n),
        StepFocus::Primary => primary_key(),
        StepFocus::Secondary => secondary_key(),
        StepFocus::Back => back_key(),
    }
}

impl StepModel<'_> {
    /// The parts Tab walks, in order: only what the step draws and takes.
    /// The back control is reached by Escape; the button that sends is left
    /// out while it is dim (it takes nothing).
    fn order(&self) -> Vec<StepFocus> {
        let sends = |ready: bool| ready.then_some(StepFocus::Primary);
        match self.step {
            SheetStep::Password { .. } => [
                Some(StepFocus::Field(0)),
                sends(self.ready()),
                Some(StepFocus::Secondary),
            ]
            .into_iter()
            .flatten()
            .collect(),
            SheetStep::Hidden => [
                Some(StepFocus::Field(0)),
                Some(StepFocus::Field(1)),
                sends(self.ready()),
                Some(StepFocus::Secondary),
            ]
            .into_iter()
            .flatten()
            .collect(),
            SheetStep::NetDetail(_) => self.detail.order(),
            SheetStep::DeviceDetail(_) => self.device.order(),
            SheetStep::Confirm { .. } => vec![StepFocus::Primary, StepFocus::Secondary],
            // Consent is never the default: the negative control is first.
            SheetStep::Authorize(_) | SheetStep::Service { .. } | SheetStep::Push(_) => {
                vec![StepFocus::Secondary, StepFocus::Primary]
            }
            SheetStep::Withdrawn { .. } => Vec::new(),
            SheetStep::Passkey { .. } => vec![StepFocus::Secondary],
            SheetStep::Pin(_) => [
                Some(StepFocus::Field(0)),
                sends(self.ready()),
                Some(StepFocus::Secondary),
            ]
            .into_iter()
            .flatten()
            .collect(),
        }
    }

    /// The part after (or, `backwards`, before) the focused one in Tab
    /// order, wrapping; the focus itself when the step has no parts.
    #[must_use]
    pub fn tab(&self, backwards: bool) -> StepFocus {
        let order = self.order();
        let last = order.len().saturating_sub(1);
        let at = order.iter().position(|part| *part == self.focus);
        let next = match (at, backwards) {
            (None, false) => 0,
            (None, true) => last,
            (Some(i), false) => (i + 1) % order.len().max(1),
            (Some(0), true) => last,
            (Some(i), true) => i - 1,
        };
        order.get(next).copied().unwrap_or(self.focus)
    }

    /// Whether the primary button of the step may send.
    fn ready(&self) -> bool {
        match self.step {
            SheetStep::Password { .. } => {
                !self.detail.busy && self.secret != SecretFieldState::Empty
            }
            // A name the lane would take: the same rule builds the join.
            SheetStep::Hidden => HiddenName::new(self.name).is_some(),
            // A PIN the agent would take: the same rule answers BlueZ.
            SheetStep::Pin(_) => pin_is_sound(self.name),
            _ => false,
        }
    }
}

/// The title the sheet's subtitle shows for `step`: the network's name, the
/// hidden-network word, a device's alias for its card, or `Pair <alias>` for
/// a pairing step; `None` for a step whose row or device vanished.
#[must_use]
pub fn title(state: &ConnectivityState, step: &SheetStep) -> Option<String> {
    match step {
        SheetStep::Password { row, .. } | SheetStep::NetDetail(row) => {
            let section = state.network().ready().copied()?;
            let row = section.row(row)?;
            Some(if row.name().is_empty() {
                copy::NET_UNNAMED.to_owned()
            } else {
                row.name().to_owned()
            })
        }
        SheetStep::Hidden => state
            .network()
            .ready()
            .map(|_| copy::STEP_HIDDEN_TITLE.to_owned()),
        SheetStep::DeviceDetail(device) => Some(alias_of(device_row(state, device)?)),
        SheetStep::Confirm { device, .. }
        | SheetStep::Passkey { device, .. }
        | SheetStep::Pin(device)
        | SheetStep::Authorize(device) => {
            Some(copy::bt_pair_title(&alias_of(device_row(state, device)?)))
        }
        SheetStep::Service { device, .. } => Some(copy::bt_service_title(&alias_of(device_row(
            state, device,
        )?))),
        // The sender of a file need not be a listed device.
        SheetStep::Push(push) => Some(copy::bt_push_title(&push.alias)),
        SheetStep::Withdrawn { title, .. } => Some(title.clone()),
    }
}

/// The step that tells the person the device withdrew `step`'s request: its
/// title and who withdrew it. `None` for a step nothing waits on.
#[must_use]
pub fn withdrawn_of(state: &ConnectivityState, step: &SheetStep) -> Option<SheetStep> {
    let alias = match step {
        SheetStep::Push(push) => push.alias.clone(),
        SheetStep::Confirm { device, .. }
        | SheetStep::Pin(device)
        | SheetStep::Authorize(device)
        | SheetStep::Service { device, .. } => alias_of(device_row(state, device)?),
        _ => return None,
    };
    Some(SheetStep::Withdrawn {
        title: title(state, step)?,
        alias,
    })
}

/// The device `address` of the Bluetooth list, when it is still there.
fn device_row<'a>(state: &'a ConnectivityState, address: &BtAddress) -> Option<&'a BtRow> {
    state.bluetooth().ready()?.row(address)
}

/// What the step asks when the node `key` is used (a click, or Enter on the
/// node that has the focus); `None` for a node that asks nothing, such as a
/// field, a button that is not ready or a card's button that is not drawn
/// ([`DetailParts`], [`DeviceParts`]).
#[must_use]
pub fn ask_for(model: &StepModel<'_>, key: Key) -> Option<StepAsk> {
    match model.step {
        SheetStep::Password { .. } | SheetStep::Hidden => {
            if key == back_key() || key == secondary_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() && model.ready() {
                Some(StepAsk::Submit)
            } else {
                None
            }
        }
        SheetStep::NetDetail(row) => {
            let parts = model.detail;
            if key == back_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() {
                if parts.leave {
                    Some(StepAsk::Leave(row.clone()))
                } else if parts.join {
                    Some(StepAsk::Join(row.clone()))
                } else {
                    parts
                        .vpn
                        .map(|active| StepAsk::SetVpn(row.clone(), !active))
                }
            } else if key == secondary_key() && parts.forget {
                Some(StepAsk::Forget(row.clone()))
            } else {
                None
            }
        }
        SheetStep::DeviceDetail(address) => {
            if key == back_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() {
                model.device.primary.map(|verb| verb.ask(address))
            } else if key == secondary_key() && model.device.forget {
                Some(StepAsk::ForgetDevice(address.clone()))
            } else {
                None
            }
        }
        SheetStep::Confirm { .. } => {
            if key == back_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() {
                Some(StepAsk::Yes)
            } else if key == secondary_key() {
                Some(StepAsk::No)
            } else {
                None
            }
        }
        SheetStep::Authorize(_) | SheetStep::Service { .. } => {
            if key == back_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() {
                Some(StepAsk::Yes)
            } else if key == secondary_key() {
                Some(StepAsk::No)
            } else {
                None
            }
        }
        SheetStep::Push(_) => {
            if key == back_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() {
                Some(StepAsk::Accept)
            } else if key == secondary_key() {
                Some(StepAsk::Reject)
            } else {
                None
            }
        }
        SheetStep::Withdrawn { .. } => (key == back_key()).then_some(StepAsk::Back),
        SheetStep::Passkey { .. } | SheetStep::Pin(_) => {
            if key == back_key() || key == secondary_key() {
                Some(StepAsk::Back)
            } else if key == primary_key() && model.ready() {
                Some(StepAsk::Submit)
            } else {
                None
            }
        }
    }
}

/// The step the list node `key` opens, if it opens one: the hidden-network
/// row; a network row: its password step when it needs a typed password
/// (reopening with the reason when the saved one failed), else its card (a
/// row with no button to offer opens nothing); and a device row (its card: a
/// click on a device never asks for its action).
#[must_use]
pub fn opens(state: &ConnectivityState, key: Key) -> Option<SheetStep> {
    net_opens(state, key).or_else(|| device_opens(state, key))
}

/// The card the Bluetooth row `key` opens.
fn device_opens(state: &ConnectivityState, key: Key) -> Option<SheetStep> {
    state
        .bluetooth()
        .ready()?
        .rows()
        .iter()
        .find(|row| bluetooth::row_key(row.address().as_str()) == key)
        .map(|row| SheetStep::DeviceDetail(row.address().clone()))
}

fn net_opens(state: &ConnectivityState, key: Key) -> Option<SheetStep> {
    let section = state.network().ready().copied()?;
    if key == hidden_key() {
        return section.wifi_enabled().then_some(SheetStep::Hidden);
    }
    let row = section
        .rows()
        .iter()
        .find(|row| row_key(row.id().as_str()) == key)?;
    // A radio that is off hides its networks.
    let listed = row.kind() != NetKind::Wifi || (section.wifi_enabled() && !section.airplane());
    listed.then(|| step_of_row(state, row)).flatten()
}

/// The step `row` opens: see [`opens`].
pub(super) fn step_of_row(state: &ConnectivityState, row: &NetRow) -> Option<SheetStep> {
    if let Some(wrong) = network::password_step(state, row) {
        return Some(SheetStep::Password {
            row: row.id().clone(),
            wrong,
        });
    }
    (DetailParts::of_row(state, row) != DetailParts::default())
        .then(|| SheetStep::NetDetail(row.id().clone()))
}

/// The step's content; `None` when the row or device it is about vanished
/// (the sheet goes back to its list).
#[must_use]
pub fn view_with(
    theme: &Theme,
    controls: &ViewCx<'_>,
    state: &ConnectivityState,
    model: &StepModel<'_>,
) -> Option<View> {
    match model.step {
        SheetStep::Confirm { device, passkey } => {
            let row = device_row(state, device)?;
            Some(confirm(theme, controls, row, *passkey))
        }
        SheetStep::Passkey { device, passkey } => {
            device_row(state, device)?;
            Some(passkey_step(theme, controls, *passkey))
        }
        SheetStep::Pin(device) => {
            device_row(state, device)?;
            Some(pin(theme, controls, model))
        }
        SheetStep::DeviceDetail(device) => {
            let row = device_row(state, device)?;
            Some(device_card(
                theme,
                controls,
                row,
                DeviceParts::of(state, model.step),
            ))
        }
        SheetStep::Authorize(device) => {
            device_row(state, device)?;
            Some(authorize(theme, controls))
        }
        SheetStep::Service {
            device,
            service,
            uuid,
        } => {
            device_row(state, device)?;
            Some(service_step(theme, controls, *service, uuid))
        }
        SheetStep::Push(push) => Some(push_step(theme, controls, push)),
        SheetStep::Withdrawn { alias, .. } => Some(withdrawn(theme, alias)),
        SheetStep::Password { .. } | SheetStep::Hidden | SheetStep::NetDetail(_) => {
            network_view(theme, controls, state, model)
        }
    }
}

/// [`view_with`] over controls at rest, for what only asks whether the step
/// still has something to show (the Island's own check that its row or
/// device did not vanish).
#[must_use]
pub fn view(theme: &Theme, state: &ConnectivityState, model: &StepModel<'_>) -> Option<View> {
    let tree = celestina_ui::Tree::new(true, theme);
    let look = celestina_app::SurfaceLook {
        theme,
        size: crate::island::state::PAGE_SIZE,
        text_scale: crate::island::text_scale_of(theme),
        reduced_motion: true,
    };
    celestina_app::ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |c| {
        view_with(theme, c, state, model)
    })
}

fn network_view(
    theme: &Theme,
    controls: &ViewCx<'_>,
    state: &ConnectivityState,
    model: &StepModel<'_>,
) -> Option<View> {
    let section = state.network().ready().copied()?;
    match model.step {
        SheetStep::Password { row, wrong } => {
            let row = section.row(row).filter(|row| row.kind() == NetKind::Wifi)?;
            Some(password(
                theme, controls, state, section, row, *wrong, model,
            ))
        }
        SheetStep::Hidden => Some(hidden(theme, controls, model)),
        SheetStep::NetDetail(row) => {
            let row = section.row(row)?;
            Some(detail(theme, controls, row, model.detail))
        }
        _ => None,
    }
}

fn prompt(theme: &Theme, key: &str, text: &str) -> View {
    view::text(
        Key::named(key),
        text,
        text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
    )
}

/// The secret field: the suite's password box keyed [`field_key`]`(n)`,
/// one dot per typed character up to the cap and never a character of the
/// secret; `error` shows under the box and keeps its line in the danger
/// tone.
fn secret_field(controls: &ViewCx<'_>, model: &StepModel<'_>, n: u8, error: Option<&str>) -> View {
    secret_text_field_of(field_key(n), model.secret, "", error, controls)
}

/// The field of a plain value, shown as typed, in the same box.
fn name_field(controls: &ViewCx<'_>, model: &StepModel<'_>, n: u8) -> View {
    text_field_of(field_key(n), model.name, "", None, true, controls)
}

/// The buttons, right-aligned; `first` sits at the left edge.
fn buttons(theme: &Theme, first: Option<View>, rest: Vec<View>) -> View {
    let mut row = centred(view::row(Key::named("step-buttons"))).gap(theme.spacing.sm);
    row.style.justify_content = JustifyContent::FLEX_END;
    if let Some(first) = first {
        row = row
            .child(first)
            .child(view::row(Key::named("step-spacer")).grow());
    }
    row.children(rest)
}

/// The way out of a step: text until the pointer comes.
fn cancel(cx: &ViewCx<'_>) -> View {
    button(
        secondary_key(),
        copy::POLKIT_CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    )
}

/// The step's one action: the accent, dim until the step may send.
fn connect(model: &StepModel<'_>, cx: &ViewCx<'_>) -> View {
    button(
        primary_key(),
        copy::STEP_CONNECT,
        ButtonKind::Main,
        model.ready(),
        cx,
    )
}

/// The part under the head: its padding and the gap between its parts.
fn ask(theme: &Theme) -> View {
    let mut ask = view::col(Key::named("step-ask")).padding_sides(
        theme.spacing.sm,
        theme.spacing.md,
        theme.spacing.xs,
    );
    ask = ask.gap(theme.spacing.md);
    ask.style.align_items = AlignItems::STRETCH;
    ask
}

/// The network's row, as the list draws it but with nothing to click.
fn head(theme: &Theme, state: &ConnectivityState, section: &NetSection, row: &NetRow) -> View {
    let mut line: Line = network::net_line(state, section, row);
    line.action = None;
    line.trailing = Trailing::Nothing;
    line.note = None;
    rows::static_list(theme, Key::named("step-head"), &[line])
}

fn password(
    theme: &Theme,
    controls: &ViewCx<'_>,
    state: &ConnectivityState,
    section: &NetSection,
    row: &NetRow,
    wrong: bool,
    model: &StepModel<'_>,
) -> View {
    let ask = ask(theme)
        .child(prompt(theme, "step-prompt", copy::STEP_SECRET_PROMPT))
        .child(secret_field(
            controls,
            model,
            0,
            wrong.then_some(copy::STEP_WRONG_SECRET),
        ))
        .child(buttons(
            theme,
            None,
            vec![cancel(controls), connect(model, controls)],
        ));
    view::col(Key::named("step"))
        .child(head(theme, state, section, row))
        .child(ask)
}

fn hidden(theme: &Theme, controls: &ViewCx<'_>, model: &StepModel<'_>) -> View {
    let ask = ask(theme)
        .child(prompt(theme, "step-prompt-name", copy::STEP_HIDDEN_NAME))
        .child(name_field(controls, model, 0))
        .child(prompt(theme, "step-prompt", copy::STEP_HIDDEN_SECRET))
        .child(secret_field(controls, model, 1, None))
        .child(buttons(
            theme,
            None,
            vec![cancel(controls), connect(model, controls)],
        ));
    view::col(Key::named("step")).child(ask)
}

/// One line of the detail: its label at the left, its value at the right.
fn kv(theme: &Theme, tag: &str, label: &str, value: &str, role: Role) -> View {
    let mut row = centred(view::row(Key::named(&format!("step-kv:{tag}"))))
        .height(KV_H)
        .padding_xy(theme.spacing.md, 0.0);
    row.style.justify_content = JustifyContent::SPACE_BETWEEN;
    row.child(view::text(
        Key::named(&format!("step-kv-label:{tag}")),
        label,
        text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
    ))
    .child(view::text(
        Key::named(&format!("step-kv-value:{tag}")),
        value,
        text_style(theme.type_scale.body, Weight::Regular, false, role),
    ))
}

fn signal_word(signal: u8) -> &'static str {
    match signal {
        75.. => copy::STEP_SIGNAL_VERY_GOOD,
        50..=74 => copy::STEP_SIGNAL_GOOD,
        25..=49 => copy::STEP_SIGNAL_FAIR,
        _ => copy::STEP_SIGNAL_WEAK,
    }
}

/// The state word of the card, and its ink.
fn state_word(row: &NetRow) -> (&'static str, Role) {
    match (row.state(), row.kind()) {
        (NetState::Connected, _) => (copy::NET_CONNECTED, Role::Accent),
        (NetState::Connecting, _) => (copy::NET_CONNECTING, Role::TextHi),
        (NetState::Disconnected, NetKind::Vpn) => (copy::NET_DISCONNECTED_VPN, Role::TextHi),
        (NetState::Disconnected, _) if row.known() => (copy::NET_SAVED, Role::TextHi),
        (NetState::Disconnected, _) => (copy::STEP_STATE_IN_RANGE, Role::TextHi),
    }
}

/// The card of `row`: its facts, then the buttons `parts` has.
fn detail(theme: &Theme, controls: &ViewCx<'_>, row: &NetRow, parts: DetailParts) -> View {
    let (word, role) = state_word(row);
    let address = row.address().map(|a| a.to_string());
    let mut lines = view::col(Key::named("step-head")).child(kv(
        theme,
        "state",
        copy::STEP_DETAIL_STATE,
        word,
        role,
    ));
    match row.kind() {
        NetKind::Wifi => {
            let security = if row.security() == NetSecurity::Open {
                copy::STEP_OPEN_WARNING
            } else {
                network::kind_word(row)
            };
            lines = lines
                .child(kv(
                    theme,
                    "security",
                    copy::STEP_DETAIL_SECURITY,
                    security,
                    Role::TextHi,
                ))
                .child(kv(
                    theme,
                    "signal",
                    copy::STEP_DETAIL_SIGNAL,
                    signal_word(row.signal()),
                    Role::TextHi,
                ));
        }
        NetKind::Vpn => {
            lines = lines.child(kv(
                theme,
                "type",
                copy::STEP_DETAIL_TYPE,
                copy::NET_VPN,
                Role::TextHi,
            ));
        }
        NetKind::Ethernet => {}
    }
    lines = lines.children(address.map(|address| {
        kv(
            theme,
            "address",
            copy::STEP_DETAIL_ADDRESS,
            &address,
            Role::TextHi,
        )
    }));
    let forget = parts.forget.then(|| {
        let label = if row.kind() == NetKind::Vpn {
            copy::STEP_FORGET_VPN
        } else {
            copy::STEP_FORGET
        };
        button(
            secondary_key(),
            label,
            ButtonKind::Destructive,
            true,
            controls,
        )
    });
    let label = match (parts.leave, parts.join, parts.vpn) {
        (true, _, _) | (_, _, Some(true)) => Some(copy::STEP_DISCONNECT),
        (_, true, _) | (_, _, Some(false)) => Some(copy::STEP_CONNECT),
        _ => None,
    };
    let primary = label.map(|label| button(primary_key(), label, ButtonKind::Main, true, controls));
    view::col(Key::named("step"))
        .child(lines)
        .child(ask(theme).child(buttons(theme, forget, primary.into_iter().collect())))
}

/// A number the device shows, as two groups of three digits ("482 913"),
/// zero padded; a value past six digits is held at 999 999.
fn code_text(passkey: u32) -> String {
    let passkey = passkey.min(999_999);
    format!("{:03} {:03}", passkey / 1000, passkey % 1000)
}

/// The code of a pairing, centred, in the large semibold tabular figures.
fn code(theme: &Theme, passkey: u32) -> View {
    let mut line = centred(view::row(Key::named("step-code-row")))
        .padding_xy(0.0, theme.spacing.xs)
        .child(view::text(
            Key::named("step-code"),
            &code_text(passkey),
            text_style(
                theme.type_scale.header_expanded,
                Weight::Semibold,
                true,
                Role::TextHi,
            ),
        ));
    line.style.justify_content = JustifyContent::CENTER;
    line
}

fn confirm(theme: &Theme, controls: &ViewCx<'_>, row: &BtRow, passkey: u32) -> View {
    let no = button(
        secondary_key(),
        copy::STEP_CODE_NO,
        ButtonKind::Cancel,
        true,
        controls,
    );
    let yes = button(
        primary_key(),
        copy::STEP_CODE_YES,
        ButtonKind::Main,
        true,
        controls,
    );
    let ask = ask(theme)
        .child(prompt(
            theme,
            "step-prompt",
            &copy::bt_confirm_prompt(&alias_of(row)),
        ))
        .child(code(theme, passkey))
        .child(buttons(theme, None, vec![no, yes]));
    view::col(Key::named("step")).child(ask)
}

fn passkey_step(theme: &Theme, controls: &ViewCx<'_>, passkey: u32) -> View {
    let ask = ask(theme)
        .child(prompt(theme, "step-prompt", copy::STEP_PASSKEY_PROMPT))
        .child(code(theme, passkey))
        .child(buttons(theme, None, vec![cancel(controls)]));
    view::col(Key::named("step")).child(ask)
}

fn pin(theme: &Theme, controls: &ViewCx<'_>, model: &StepModel<'_>) -> View {
    let send = button(
        primary_key(),
        copy::STEP_PAIR,
        ButtonKind::Main,
        model.ready(),
        controls,
    );
    let ask = ask(theme)
        .child(prompt(theme, "step-prompt", copy::STEP_PIN_PROMPT))
        .child(name_field(controls, model, 0))
        .child(buttons(theme, None, vec![cancel(controls), send]));
    view::col(Key::named("step")).child(ask)
}

fn kind_word(icon: BtIcon) -> Option<&'static str> {
    match icon {
        BtIcon::Audio => Some(copy::BT_KIND_AUDIO),
        BtIcon::Phone => Some(copy::BT_KIND_PHONE),
        BtIcon::Computer => Some(copy::BT_KIND_COMPUTER),
        BtIcon::Keyboard => Some(copy::BT_KIND_KEYBOARD),
        BtIcon::Pointer => Some(copy::BT_KIND_POINTER),
        // A kind the shell cannot name says nothing: the line is left out.
        BtIcon::Other => None,
    }
}

/// The card of a device: its facts and the buttons `parts` allows.
fn device_card(theme: &Theme, controls: &ViewCx<'_>, row: &BtRow, parts: DeviceParts) -> View {
    let (word, role) = match (row.connected(), row.paired()) {
        (true, _) => (copy::BT_CONNECTED, Role::Accent),
        (false, true) => (copy::BT_PAIRED, Role::TextHi),
        (false, false) => (copy::BT_NEARBY_STATE, Role::TextHi),
    };
    let mut lines = view::col(Key::named("step-head")).child(kv(
        theme,
        "state",
        copy::STEP_DETAIL_STATE,
        word,
        role,
    ));
    lines = lines
        .children(row.battery().map(|level| {
            kv(
                theme,
                "battery",
                copy::STEP_DETAIL_BATTERY,
                &copy::bt_battery_value(level),
                Role::TextHi,
            )
        }))
        .children(
            kind_word(row.icon())
                .map(|kind| kv(theme, "kind", copy::STEP_DETAIL_KIND, kind, Role::TextHi)),
        );
    let forget = parts.forget.then(|| {
        button(
            secondary_key(),
            copy::STEP_FORGET_DEVICE,
            ButtonKind::Destructive,
            true,
            controls,
        )
    });
    let primary = parts.primary.map(|verb| {
        button(
            primary_key(),
            verb.label(),
            ButtonKind::Main,
            true,
            controls,
        )
    });
    view::col(Key::named("step"))
        .child(lines)
        .child(ask(theme).child(buttons(theme, forget, primary.into_iter().collect())))
}

/// A sentence of a step, wrapped at the step's width.
fn body_text(theme: &Theme, key: &str, text: &str) -> View {
    prompt(theme, key, text).max_width(WRAP_W)
}

/// The two buttons of a consent step: the negative one (with the focus
/// first, see [`StepModel::order`]) and the positive one.
fn consent_buttons(theme: &Theme, controls: &ViewCx<'_>, no: &str, yes: &str) -> View {
    let no = button(secondary_key(), no, ButtonKind::Cancel, true, controls);
    let yes = button(primary_key(), yes, ButtonKind::Main, true, controls);
    buttons(theme, None, vec![no, yes])
}

fn authorize(theme: &Theme, controls: &ViewCx<'_>) -> View {
    let ask = ask(theme)
        .child(body_text(theme, "step-prompt", copy::BT_AUTHORIZE_BODY))
        .child(consent_buttons(
            theme,
            controls,
            copy::BT_DENY,
            copy::STEP_PAIR,
        ));
    view::col(Key::named("step")).child(ask)
}

fn service_step(theme: &Theme, controls: &ViewCx<'_>, service: ServiceName, uuid: &str) -> View {
    let mut uuid_value = centred(view::row(Key::named("step-kv:uuid")))
        .height(KV_H)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md);
    uuid_value.style.justify_content = JustifyContent::SPACE_BETWEEN;
    let uuid_row = uuid_value
        .child(view::text(
            Key::named("step-kv-label:uuid"),
            copy::BT_UUID_LABEL,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
        ))
        .child(
            view::text(
                Key::named("step-kv-value:uuid"),
                uuid,
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    true,
                    Role::TextHi,
                ),
            )
            .max_width(WRAP_W - KV_LABEL_ROOM),
        );
    let lines = view::col(Key::named("step-head"))
        .child(kv(
            theme,
            "service",
            copy::BT_SERVICE_LABEL,
            copy::bt_service_name(service),
            Role::TextHi,
        ))
        .child(kv(
            theme,
            "state",
            copy::STEP_DETAIL_STATE,
            copy::BT_UNPAIRED,
            Role::Warning,
        ))
        .child(uuid_row);
    view::col(Key::named("step"))
        .child(lines)
        .child(ask(theme).child(consent_buttons(
            theme,
            controls,
            copy::BT_DENY,
            copy::BT_ALLOW_ONCE,
        )))
}

/// The glyph of a file's kind.
fn file_glyph(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Image => "file-image",
        FileKind::Video => "file-video-camera",
        FileKind::Audio => "file-music",
        FileKind::Pdf | FileKind::Text => "file-text",
        FileKind::Other => "file",
    }
}

/// The file's row: its glyph in a tile, its name (wrapped, never cut) and
/// "size · kind".
fn file_row(theme: &Theme, push: &PushAsk) -> View {
    let mut tile = centred(view::row(Key::named("step-file-tile")))
        .size(FILE_TILE, FILE_TILE)
        .radius(theme.radius_md)
        .fill(Role::AccentSoft);
    tile.style.justify_content = JustifyContent::CENTER;
    let tile = tile.child(
        view::icon(
            Key::named("step-file-icon"),
            file_glyph(push.kind),
            FILE_GLYPH,
        )
        .tint(Role::AccentLink),
    );
    let text = view::col(Key::named("step-file-text"))
        .gap(FILE_LINE_GAP)
        .child(
            view::text(
                Key::named("step-file-name"),
                &push.name,
                text_style(theme.type_scale.body, Weight::Semibold, false, Role::TextHi),
            )
            .max_width(FILE_NAME_W),
        )
        .child(view::text(
            Key::named("step-file-meta"),
            &copy::bt_file_meta(push.size, push.kind),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    centred(view::row(Key::named("step-file")))
        .padding_xy(FILE_PAD_X, FILE_PAD_Y)
        .gap(FILE_GAP)
        .radius(theme.radius_md)
        .fill(Role::Card)
        .child(tile)
        .child(text)
}

fn push_step(theme: &Theme, controls: &ViewCx<'_>, push: &PushAsk) -> View {
    let lines = view::col(Key::named("step-head"))
        .child(
            view::col(Key::named("step-file-room"))
                .padding_xy(theme.spacing.xs, theme.spacing.xs)
                .child(file_row(theme, push)),
        )
        .child(kv(
            theme,
            "saves-in",
            copy::BT_SAVES_IN,
            copy::BT_DOWNLOADS,
            Role::TextHi,
        ));
    view::col(Key::named("step"))
        .child(lines)
        .child(ask(theme).child(consent_buttons(
            theme,
            controls,
            copy::BT_PUSH_REJECT,
            copy::BT_PUSH_ACCEPT,
        )))
}

/// The line a withdrawn step ends in.
fn withdrawn(theme: &Theme, alias: &str) -> View {
    let line = centred(view::row(Key::named("step-withdrawn")))
        .padding_xy(theme.spacing.md, theme.spacing.md)
        .gap(theme.spacing.sm)
        .child(
            view::icon(Key::named("step-withdrawn-icon"), "circle-alert", 16.0).tint(Role::Warning),
        )
        .child(view::text(
            Key::named("step-withdrawn-text"),
            &copy::bt_withdrawn(alias),
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
        ));
    view::col(Key::named("step")).child(line)
}
