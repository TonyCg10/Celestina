//! NetworkManager's secret agent, pure domain (CEL-I-072): what a `GetSecrets`
//! asks, its facts and fields, the errors and where each secret goes.

use std::fmt;
use std::time::Duration;

use crate::display_text::{sanitise_display, Limit};
pub use crate::prompt_gate::{
    Admission, Gate, Next, Outcome, BACKOFF_COOLDOWN, BACKOFF_ENDINGS, MAX_QUEUED,
    MAX_SHOWN_PER_MINUTE, RATE_WINDOW, REGRAB_GAP,
};

/// Where NetworkManager calls the agent.
pub const AGENT_PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";
/// The identifier the agent registers with.
pub const AGENT_IDENTIFIER: &str = "org.celestina.shell.secrets";
/// NetworkManager's well-known name: the only caller obeyed.
pub const NM_NAME: &str = "org.freedesktop.NetworkManager";
/// Every error name of the `SecretAgent` interface starts with this.
pub const ERROR_PREFIX: &str = "org.freedesktop.NetworkManager.SecretAgent.";
/// The error for a caller that is not NetworkManager.
pub const ERROR_PERMISSION_DENIED: &str =
    "org.freedesktop.NetworkManager.SecretAgent.PermissionDenied";
const ERROR_INVALID_CONNECTION: &str =
    "org.freedesktop.NetworkManager.SecretAgent.InvalidConnection";
const ERROR_NO_SECRETS: &str = "org.freedesktop.NetworkManager.SecretAgent.NoSecrets";
const ERROR_USER_CANCELED: &str = "org.freedesktop.NetworkManager.SecretAgent.UserCanceled";
const ERROR_AGENT_CANCELED: &str = "org.freedesktop.NetworkManager.SecretAgent.AgentCanceled";

/// `GetSecrets` flag: the agent may ask the person.
pub const ALLOW_INTERACTION: u32 = 0x1;
/// `GetSecrets` flag: the stored secret is wrong.
pub const REQUEST_NEW: u32 = 0x2;
/// `GetSecrets` flag: the person started the activation.
pub const USER_REQUESTED: u32 = 0x4;
/// `GetSecrets` flag: the access point's WPS button was pressed.
pub const WPS_PBC_ACTIVE: u32 = 0x8;
/// `GetSecrets` flag: raise no notice about this request.
pub const NO_ERRORS: u32 = 0x4000_0000;
/// `GetSecrets` flag: only system-owned secrets are wanted.
pub const ONLY_SYSTEM: u32 = 0x8000_0000;
/// Agent capability: VPN hints are understood.
pub const CAP_VPN_HINTS: u32 = 0x1;

/// The most settings in one connection.
pub const MAX_SETTINGS: usize = 64;
/// The most keys in one setting, and entries in one list or map value.
pub const MAX_KEYS: usize = 256;
/// The longest name, key, path or value, in bytes.
pub const MAX_VALUE_BYTES: usize = 4096;
/// The most hints in one request.
pub const MAX_HINTS: usize = 32;
/// The longest hint, in bytes: longer than the server's message as shown,
/// which is cut.
pub const MAX_HINT_BYTES: usize = MAX_VALUE_BYTES;
/// The most fields a VPN plugin may ask on one card.
pub const MAX_VPN_FIELDS: usize = 4;
/// The most characters in a field with no limit of its own:
/// `celestina_ui::MAX_SECRET_BYTES`, which this crate cannot name.
pub const MAX_SECRET_CHARS: usize = 510;

/// A name, identity, user or type as shown.
pub const NAME_LIMIT: Limit = Limit::new(64, 256);
/// A VPN plugin's field label as shown.
pub const LABEL_LIMIT: Limit = Limit::new(64, 256);
/// The VPN server's message as shown.
pub const QUOTE_LIMIT: Limit = Limit::new(512, 2048);
/// The hint that carries the VPN server's message.
pub const VPN_MESSAGE_HINT: &str = "x-vpn-message:";

/// How long NetworkManager waits for an answer: 1.58.1 passes 120000 ms to
/// `GetSecrets` (`src/core/settings/nm-secret-agent.c:432`) and sends no
/// `CancelGetSecrets` when it runs out.
pub const NM_WAIT: Duration = Duration::from_secs(120);
/// The age at which a card answers, while NetworkManager still listens.
pub const EXPIRE_AFTER: Duration = NM_WAIT.saturating_sub(Duration::from_secs(10));
/// How long an answered card waits to hear whether the secret worked.
pub const WAITING_FOR: Duration = Duration::from_secs(30);

const CONNECTION: &str = "connection";
const WIFI: &str = "802-11-wireless";
const WIFI_SECURITY: &str = "802-11-wireless-security";
const DOT1X: &str = "802-1x";
const VPN: &str = "vpn";
const GSM: &str = "gsm";
const PSK: &str = "psk";
const PASSWORD: &str = "password";
const PIN: &str = "pin";
const LAST_WEP_KEY: u32 = 3;
/// 63 characters, or the 64 hexadecimal digits of the raw key.
const MAX_PSK_CHARS: usize = 64;
const MAX_PIN_CHARS: usize = 8;

/// One value of a connection. It has no `Debug`: `vpn.data` may hold anything.
#[derive(Clone)]
pub enum Value {
    Str(String),
    Bytes(Vec<u8>),
    U32(u32),
    StrList(Vec<String>),
    StrMap(Vec<(String, String)>),
    /// A type no key this module reads has.
    Other,
}

/// A connection as the bus side converts it. No secret value enters this
/// module: the bus side leaves out every key [`is_secret_key`] names.
pub type Settings = Vec<(String, Vec<(String, Value)>)>;

/// Whether `setting.key` may hold a secret or key material. The bus side must
/// drop such a key unread; unknown settings err on the side of dropping.
#[must_use]
pub fn is_secret_key(setting: &str, key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    let key = key.strip_prefix("phase2-").unwrap_or(&key);
    match key {
        PSK | PIN | "private-key" | "preshared-key" | "mka-cak" | "wep-key0" | "wep-key1"
        | "wep-key2" | "wep-key3" => true,
        "secrets" => setting == VPN,
        _ => key.ends_with(PASSWORD) || key.ends_with("password-raw") || key.ends_with("-psk"),
    }
}

/// Why a request gets an error and no card. It carries none of the caller's
/// text, so a refusal can be logged as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The connection or the hints are oversized or malformed.
    InvalidConnection,
    /// The shell may not or cannot ask for this.
    NoSecrets,
}

impl Refusal {
    /// The D-Bus error NetworkManager is given.
    #[must_use]
    pub const fn error_name(self) -> &'static str {
        match self {
            Self::InvalidConnection => ERROR_INVALID_CONNECTION,
            Self::NoSecrets => ERROR_NO_SECRETS,
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidConnection => "the connection is oversized or malformed",
            Self::NoSecrets => "the shell cannot ask for these secrets",
        })
    }
}

impl std::error::Error for Refusal {}

/// The 802.1X method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eap {
    Peap,
    Ttls,
    Tls,
    Pwd,
    Fast,
    Leap,
}

impl Eap {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "peap" => Self::Peap,
            "ttls" => Self::Ttls,
            "tls" => Self::Tls,
            "pwd" => Self::Pwd,
            "fast" => Self::Fast,
            "leap" => Self::Leap,
            _ => return None,
        })
    }

    /// The protocol's name as shown.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Peap => "PEAP",
            Self::Ttls => "TTLS",
            Self::Tls => "TLS",
            Self::Pwd => "PWD",
            Self::Fast => "FAST",
            Self::Leap => "LEAP",
        }
    }
}

/// What is asked. The texts are sanitised for display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    WifiPersonal {
        sae: bool,
    },
    WifiWep {
        index: u8,
    },
    /// Every method but TLS, which is [`Kind::EnterpriseTls`].
    Enterprise {
        eap: Eap,
    },
    EnterpriseTls,
    Vpn {
        service: String,
    },
    SimPin,
    Other {
        conn_type: String,
    },
}

/// What a fact is about; the view owns the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactLabel {
    Network,
    Security,
    Identity,
    Vpn,
    Type,
    User,
    Connection,
}

/// A network's security, worded by the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    Wpa2Personal,
    Wpa3Personal,
    Wep,
    Wpa2Enterprise(Eap),
}

/// A fact's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FactValue {
    /// Sanitised text, or a product's name.
    Text(String),
    /// The connection has no name that can be shown.
    Unnamed,
    Security(Security),
}

/// One line of the card about the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub label: FactLabel,
    pub value: FactValue,
    /// An identifier, shown in the monospaced face.
    pub mono: bool,
}

/// What a field asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldLabel {
    Password,
    WepKey,
    PrivateKeyPassword,
    Pin,
    /// A VPN plugin's own label, sanitised by [`Request::with_vpn_fields`].
    Plugin(String),
}

/// One secret the card asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    /// The secret's key in the reply.
    pub key: String,
    pub label: FieldLabel,
    pub digits_only: bool,
    pub max_chars: usize,
}

impl FieldSpec {
    fn new(key: impl Into<String>, label: FieldLabel) -> Self {
        Self {
            key: key.into(),
            label,
            digits_only: false,
            max_chars: MAX_SECRET_CHARS,
        }
    }
}

/// One request, as the card needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The connection's object path; with `setting`, the request's identity.
    pub path: String,
    pub setting: String,
    pub kind: Kind,
    /// `None` when the connection has no name that can be shown.
    pub name: Option<String>,
    pub facts: Vec<Fact>,
    /// Empty for a VPN until [`Request::with_vpn_fields`].
    pub fields: Vec<FieldSpec>,
    /// What the VPN server says, sanitised.
    pub quote: Option<String>,
    /// NetworkManager's hints as they came, bounded but not sanitised.
    pub hints: Vec<String>,
    /// The stored secret did not work.
    pub request_new: bool,
    /// Always true from [`parse`], which refuses a request it may not ask.
    pub interactive: bool,
    /// Raise no notice about this request.
    pub no_errors: bool,
}

impl Request {
    /// The fields the VPN's dialog asks for: the first [`MAX_VPN_FIELDS`],
    /// with their labels and lengths bounded.
    #[must_use]
    pub fn with_vpn_fields(mut self, fields: Vec<FieldSpec>) -> Self {
        self.fields = fields
            .into_iter()
            .take(MAX_VPN_FIELDS)
            .map(|mut field| {
                if let FieldLabel::Plugin(label) = &field.label {
                    let label = sanitise_display(label, LABEL_LIMIT);
                    field.label = if label.is_empty() {
                        FieldLabel::Password
                    } else {
                        FieldLabel::Plugin(label)
                    };
                }
                field.max_chars = field.max_chars.min(MAX_SECRET_CHARS);
                field
            })
            .collect();
        self
    }
}

/// What the VPN plugin's dialog is started with. The texts are raw, checked
/// only for what would break an argument or the `DATA_KEY=`/`DATA_VAL=` lines;
/// they are never shown. It has no `Debug`: `data` may hold anything.
#[derive(Clone)]
pub struct VpnDialogInput {
    pub uuid: String,
    pub name: String,
    pub service: String,
    /// `vpn.data` without any key that reads like a secret.
    pub data: Vec<(String, String)>,
    pub hints: Vec<String>,
    pub request_new: bool,
}

/// What [`parse`] gives: the card's request and, for a VPN, its dialog's input,
/// kept apart so the event loop never holds `vpn.data`.
#[derive(Clone)]
pub struct Parsed {
    pub request: Request,
    pub vpn: Option<VpnDialogInput>,
}

fn fits(text: &str) -> bool {
    text.len() <= MAX_VALUE_BYTES
}

fn value_fits(value: &Value) -> bool {
    match value {
        Value::Str(text) => fits(text),
        Value::Bytes(bytes) => bytes.len() <= MAX_VALUE_BYTES,
        Value::StrList(list) => list.len() <= MAX_KEYS && list.iter().all(|text| fits(text)),
        Value::StrMap(map) => {
            map.len() <= MAX_KEYS && map.iter().all(|(key, text)| fits(key) && fits(text))
        }
        Value::U32(_) | Value::Other => true,
    }
}

fn bounded(connection: &Settings, path: &str, setting: &str, hints: &[String]) -> bool {
    fits(path)
        && fits(setting)
        && hints.len() <= MAX_HINTS
        && hints.iter().all(|hint| hint.len() <= MAX_HINT_BYTES)
        && connection.len() <= MAX_SETTINGS
        && connection.iter().all(|(name, keys)| {
            fits(name)
                && keys.len() <= MAX_KEYS
                && keys
                    .iter()
                    .all(|(key, value)| fits(key) && value_fits(value))
        })
}

fn value<'a>(connection: &'a Settings, setting: &str, key: &str) -> Option<&'a Value> {
    let (_, keys) = connection.iter().find(|(name, _)| name == setting)?;
    keys.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// The text at `setting.key`, empty when absent.
fn text<'a>(connection: &'a Settings, setting: &str, key: &str) -> Result<&'a str, Refusal> {
    match value(connection, setting, key) {
        None => Ok(""),
        Some(Value::Str(text)) => Ok(text),
        Some(_) => Err(Refusal::InvalidConnection),
    }
}

fn shown(text: &str) -> Option<String> {
    Some(sanitise_display(text, NAME_LIMIT)).filter(|text| !text.is_empty())
}

/// The connection's id or, without one, its SSID.
fn display_name(connection: &Settings) -> Result<Option<String>, Refusal> {
    if let Some(name) = shown(text(connection, CONNECTION, "id")?) {
        return Ok(Some(name));
    }
    match value(connection, WIFI, "ssid") {
        None => Ok(None),
        Some(Value::Bytes(ssid)) => Ok(std::str::from_utf8(ssid).ok().and_then(shown)),
        Some(_) => Err(Refusal::InvalidConnection),
    }
}

/// What one setting asks: the kind, its facts after the name, and its fields.
struct Asked {
    kind: Kind,
    name_label: FactLabel,
    facts: Vec<Fact>,
    fields: Vec<FieldSpec>,
}

fn text_fact(label: FactLabel, text: &str) -> Option<Fact> {
    shown(text).map(|text| Fact {
        label,
        value: FactValue::Text(text),
        mono: false,
    })
}

fn type_fact(identifier: &str) -> Option<Fact> {
    text_fact(FactLabel::Type, identifier).map(|fact| Fact { mono: true, ..fact })
}

fn network(kind: Kind, security: Security, field: FieldSpec) -> Asked {
    Asked {
        kind,
        name_label: FactLabel::Network,
        facts: vec![Fact {
            label: FactLabel::Security,
            value: FactValue::Security(security),
            mono: false,
        }],
        fields: vec![field],
    }
}

fn other(connection: &Settings, key: &str) -> Result<Asked, Refusal> {
    let conn_type = text(connection, CONNECTION, "type")?;
    Ok(Asked {
        kind: Kind::Other {
            conn_type: sanitise_display(conn_type, NAME_LIMIT),
        },
        name_label: FactLabel::Connection,
        facts: type_fact(conn_type).into_iter().collect(),
        fields: vec![FieldSpec::new(key, FieldLabel::Password)],
    })
}

fn wifi(connection: &Settings, hints: &[String]) -> Result<Asked, Refusal> {
    let personal = |sae, security| {
        network(
            Kind::WifiPersonal { sae },
            security,
            FieldSpec {
                // SAE has no limit of its own.
                max_chars: if sae { MAX_SECRET_CHARS } else { MAX_PSK_CHARS },
                ..FieldSpec::new(PSK, FieldLabel::Password)
            },
        )
    };
    match text(connection, WIFI_SECURITY, "key-mgmt")? {
        "wpa-psk" => Ok(personal(false, Security::Wpa2Personal)),
        "sae" => Ok(personal(true, Security::Wpa3Personal)),
        "none" => {
            let index = match value(connection, WIFI_SECURITY, "wep-tx-keyidx") {
                None => 0,
                Some(Value::U32(index)) if *index <= LAST_WEP_KEY => *index,
                Some(_) => return Err(Refusal::InvalidConnection),
            };
            let index = u8::try_from(index).map_err(|_| Refusal::InvalidConnection)?;
            Ok(network(
                Kind::WifiWep { index },
                Security::Wep,
                FieldSpec::new(format!("wep-key{index}"), FieldLabel::WepKey),
            ))
        }
        _ => {
            // Asked under the hinted key, so the reply holds the secret NM named.
            let named = [PSK, PASSWORD]
                .into_iter()
                .find(|key| hints.iter().any(|hint| hint == key));
            other(connection, named.ok_or(Refusal::NoSecrets)?)
        }
    }
}

fn dot1x(connection: &Settings) -> Result<Asked, Refusal> {
    let eap = match value(connection, DOT1X, "eap") {
        None => None,
        Some(Value::StrList(names)) => names.iter().find_map(|name| Eap::parse(name)),
        Some(_) => return Err(Refusal::InvalidConnection),
    };
    let identity = text(connection, DOT1X, "identity")?;
    let Some(eap) = eap else {
        return other(connection, PASSWORD);
    };
    let (kind, field) = match eap {
        Eap::Tls => (
            Kind::EnterpriseTls,
            FieldSpec::new("private-key-password", FieldLabel::PrivateKeyPassword),
        ),
        _ => (
            Kind::Enterprise { eap },
            FieldSpec::new(PASSWORD, FieldLabel::Password),
        ),
    };
    let mut asked = network(kind, Security::Wpa2Enterprise(eap), field);
    asked.facts.extend(text_fact(FactLabel::Identity, identity));
    Ok(asked)
}

/// A known VPN service's product name, by the last element of its type.
fn vpn_product(service: &str) -> Option<&'static str> {
    Some(match service.rsplit('.').next()? {
        "openvpn" => "OpenVPN",
        "openconnect" => "OpenConnect",
        "vpnc" => "Cisco (vpnc)",
        "l2tp" => "L2TP",
        "pptp" => "PPTP",
        "strongswan" => "IPsec (strongSwan)",
        _ => return None,
    })
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn vpn_input(
    connection: &Settings,
    hints: &[String],
    request_new: bool,
) -> Result<VpnDialogInput, Refusal> {
    let uuid = text(connection, CONNECTION, "uuid")?;
    let name = text(connection, CONNECTION, "id")?;
    let service = text(connection, VPN, "service-type")?;
    let data = match value(connection, VPN, "data") {
        None => &[][..],
        Some(Value::StrMap(data)) => data,
        Some(_) => return Err(Refusal::InvalidConnection),
    };
    let argument = |text: &str| !text.contains('\0');
    let line = |text: &str| !text.contains(['\0', '\n', '\r']);
    let sound = is_uuid(uuid)
        && argument(name)
        && !service.is_empty()
        && argument(service)
        && hints.iter().all(|hint| argument(hint))
        && data.iter().all(|(key, value)| line(key) && line(value));
    if !sound {
        return Err(Refusal::InvalidConnection);
    }
    Ok(VpnDialogInput {
        uuid: uuid.to_owned(),
        name: name.to_owned(),
        service: service.to_owned(),
        data: data
            .iter()
            .filter(|(key, _)| !is_secret_key(VPN, key))
            .cloned()
            .collect(),
        hints: hints.to_vec(),
        request_new,
    })
}

fn vpn(input: &VpnDialogInput) -> Asked {
    let kind = match vpn_product(&input.service) {
        Some(product) => text_fact(FactLabel::Type, product),
        None => type_fact(&input.service),
    };
    let user = input
        .data
        .iter()
        .find(|(key, _)| key == "username")
        .and_then(|(_, user)| text_fact(FactLabel::User, user));
    Asked {
        kind: Kind::Vpn {
            service: sanitise_display(&input.service, NAME_LIMIT),
        },
        name_label: FactLabel::Vpn,
        facts: kind.into_iter().chain(user).collect(),
        fields: Vec::new(),
    }
}

fn sim_pin() -> Asked {
    Asked {
        kind: Kind::SimPin,
        name_label: FactLabel::Connection,
        facts: Vec::new(),
        fields: vec![FieldSpec {
            digits_only: true,
            max_chars: MAX_PIN_CHARS,
            ..FieldSpec::new(PIN, FieldLabel::Pin)
        }],
    }
}

/// What one `GetSecrets` asks. A VPN's fields come later, from its dialog.
///
/// # Errors
///
/// [`Refusal::NoSecrets`] without [`ALLOW_INTERACTION`] or for Wi-Fi security
/// or hints the shell cannot ask about; [`Refusal::InvalidConnection`] over a bound,
/// for a key of the wrong type, or for VPN text its dialog cannot be given.
pub fn parse(
    connection: &Settings,
    path: &str,
    setting: &str,
    hints: &[String],
    flags: u32,
) -> Result<Parsed, Refusal> {
    if flags & ALLOW_INTERACTION == 0 {
        return Err(Refusal::NoSecrets);
    }
    if !bounded(connection, path, setting, hints) {
        return Err(Refusal::InvalidConnection);
    }
    let request_new = flags & REQUEST_NEW != 0;
    let name = display_name(connection)?;
    let mut input = None;
    let mut quote = None;
    let asked = match setting {
        WIFI_SECURITY => wifi(connection, hints)?,
        DOT1X => dot1x(connection)?,
        VPN => {
            quote = hints
                .iter()
                .find_map(|hint| hint.strip_prefix(VPN_MESSAGE_HINT))
                .map(|message| sanitise_display(message, QUOTE_LIMIT))
                .filter(|message| !message.is_empty());
            vpn(input.insert(vpn_input(connection, hints, request_new)?))
        }
        GSM if hints.is_empty() || hints.iter().any(|hint| hint == PIN) => sim_pin(),
        // The reply must hold the secret NetworkManager named; a hint that names
        // none the shell knows would only be asked again.
        _ => match hints.iter().find(|hint| is_secret_key(setting, hint)) {
            Some(key) => other(connection, key)?,
            None if hints.is_empty() => other(connection, PASSWORD)?,
            None => return Err(Refusal::NoSecrets),
        },
    };
    let mut facts = vec![Fact {
        label: asked.name_label,
        value: name.clone().map_or(FactValue::Unnamed, FactValue::Text),
        mono: false,
    }];
    facts.extend(asked.facts);
    Ok(Parsed {
        request: Request {
            path: path.to_owned(),
            setting: setting.to_owned(),
            kind: asked.kind,
            name,
            facts,
            fields: asked.fields,
            quote,
            hints: hints.to_vec(),
            request_new,
            interactive: true,
            no_errors: flags & NO_ERRORS != 0,
        },
        vpn: input,
    })
}

/// How a card or a waiting request ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The person gave the secrets.
    Answered,
    /// The person pressed the cancel button or Escape.
    Canceled,
    /// The card never reached the person.
    Unshown,
    /// The session locked.
    Locked,
    /// [`EXPIRE_AFTER`] passed.
    Expired,
    /// NetworkManager withdrew the request.
    NmCanceled,
}

impl Ending {
    /// What the gate counts. Escape counts here, unlike on the portal's card:
    /// NetworkManager may ask again on its own, so a person who closes the
    /// card three times has said no.
    #[must_use]
    pub const fn outcome(self) -> Outcome {
        match self {
            Self::Answered => Outcome::Answered,
            Self::Canceled | Self::Unshown | Self::Expired => Outcome::Unanswered,
            Self::Locked | Self::NmCanceled => Outcome::Neutral,
        }
    }
}

/// The D-Bus error for `ending`; `None` when the secrets are the reply.
#[must_use]
pub const fn error_name(ending: Ending) -> Option<&'static str> {
    match ending {
        Ending::Answered => None,
        Ending::Canceled | Ending::Unshown | Ending::Locked | Ending::Expired => {
            Some(ERROR_USER_CANCELED)
        }
        Ending::NmCanceled => Some(ERROR_AGENT_CANCELED),
    }
}

#[cfg(test)]
mod tests;
