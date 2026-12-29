//! Ajustes > vault page: connect, lock and disconnect the Bitwarden vault. Draws what the window's vault gives it and says what a click asks for.

use berilo_vault_io::{control::OwnNotice, items::OwnKind};
use celestina_app::{
    controls::{button, button_with_icon, card, section_label, text_field, ButtonKind},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_settings::{Settings, VaultServer};
use berilo_settings_ui::info_row;

use crate::kit::{glyph, text_style};

/// The email field of the not-set-up state.
pub const FIELD_EMAIL: FieldId = FieldId(0xBE10);
/// Longest address `rbw` is asked to take.
const MAX_EMAIL_CHARS: usize = 254;
const EMAIL_WIDTH: f32 = 320.0;

/// Why the vault is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultOff {
    /// `rbw` is not installed.
    Missing,
    /// `rbw` is not the audited version.
    Version,
    /// The configuration changed outside Berilo.
    Config,
    /// The account is on another server than the settings name.
    Server,
}

/// The own password as its row shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnShown {
    pub kind: OwnKind,
    /// The vault is open: it can be created or changed.
    pub open: bool,
    pub busy: bool,
    /// Said in place of the row's line.
    pub notice: Option<OwnNotice>,
}

/// What the vault page draws; the window's vault feeds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSettingsShown {
    NotSetUp {
        email_draft: String,
    },
    Connected {
        email: String,
        /// `None` while this `rbw` cannot keep an own password.
        own: Option<OwnShown>,
    },
    Off(VaultOff),
}

impl VaultSettingsShown {
    /// Whether the page offers to disconnect the account.
    fn can_disconnect(&self) -> bool {
        matches!(self, Self::Connected { .. } | Self::Off(VaultOff::Server))
    }
}

fn k_email() -> Key {
    Key::named("settings-vault-email")
}
fn k_connect() -> Key {
    Key::named("settings-vault-connect")
}
fn k_lock_now() -> Key {
    Key::named("settings-vault-lock-now")
}
fn k_own_set() -> Key {
    Key::named("settings-vault-own-set")
}
fn k_own_remove() -> Key {
    Key::named("settings-vault-own-remove")
}
fn k_disconnect() -> Key {
    Key::named("settings-vault-disconnect")
}
fn k_reset() -> Key {
    Key::named("settings-vault-reset")
}

/// An address that looks like one: one `@` between non-empty parts, no spaces.
pub fn plausible_email(text: &str) -> bool {
    let n = text.chars().count();
    if n == 0 || n > MAX_EMAIL_CHARS || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    matches!(text.split_once('@'), Some((user, host)) if !user.is_empty() && !host.is_empty() && !host.contains('@'))
}

/// The row above the unlock switches, in their card.
pub fn own_row(vault: Option<&VaultSettingsShown>, cx: &ViewCx<'_>) -> Option<View> {
    let Some(VaultSettingsShown::Connected { own: Some(own), .. }) = vault else {
        return None;
    };
    let set = own.kind != OwnKind::None;
    let mut end = Vec::new();
    if set {
        end.push(button(
            k_own_remove(),
            copy::SET_VAULT_OWN_REMOVE,
            ButtonKind::Normal,
            !own.busy,
            cx,
        ));
    }
    end.push(button(
        k_own_set(),
        if set {
            copy::SET_VAULT_OWN_CHANGE
        } else {
            copy::SET_VAULT_OWN_CREATE
        },
        ButtonKind::Normal,
        own.open && !own.busy,
        cx,
    ));
    let line = match own.notice {
        Some(OwnNotice::Dropped) => copy::SET_VAULT_OWN_DROPPED,
        Some(OwnNotice::NotSet(why)) => copy::vault_own_not_set(why),
        Some(OwnNotice::NotRemoved) => copy::SET_VAULT_OWN_NOT_REMOVED,
        None if own.open => copy::SET_VAULT_OWN_LINE,
        None => copy::SET_VAULT_OWN_LOCKED,
    };
    Some(info_row(
        "settings-vault-own",
        Some("lock"),
        copy::SET_VAULT_OWN,
        Some(line),
        Role::TextHi,
        end,
        cx,
    ))
}

/// What the page draws beside the vault: the settings, and its own state.
pub struct Page<'a> {
    pub vault: Option<&'a VaultSettingsShown>,
    pub values: &'a Settings,
    pub email_invalid: bool,
    /// `"Desconectar"` was pressed once and asks again.
    pub confirm_disconnect: bool,
}

pub fn view(page: &Page<'_>, cx: &ViewCx<'_>) -> View {
    let Page { values, .. } = *page;
    let scale = &cx.theme.type_scale;
    let fallback = VaultSettingsShown::NotSetUp {
        email_draft: String::new(),
    };
    let shown = page.vault.unwrap_or(&fallback);
    let mut cards = view::col(Key::named("settings-vault")).gap(cx.theme.spacing.md);
    match shown {
        VaultSettingsShown::NotSetUp { .. } => {
            let error = page.email_invalid.then_some(copy::SET_VAULT_EMAIL_INVALID);
            let note = match values.vault_server {
                VaultServer::Own => copy::vault_note(&values.vault_url),
                VaultServer::Bitwarden => copy::SET_VAULT_NOTE.to_owned(),
            };
            let field = text_field(
                k_email(),
                FIELD_EMAIL,
                copy::SET_VAULT_EMAIL_PLACEHOLDER,
                error,
                true,
                cx,
            )
            .width(EMAIL_WIDTH);
            let rows = vec![
                info_row(
                    "settings-vault-email-row",
                    Some("mail"),
                    copy::SET_VAULT_EMAIL,
                    None,
                    Role::TextHi,
                    vec![field],
                    cx,
                ),
                view::text(
                    Key::named("settings-vault-note"),
                    &note,
                    text_style(scale.caption, Weight::Regular, Role::TextFaint),
                )
                .max_width(640.0) // style: allow fixed geometry
                .wrap(),
                actions(
                    vec![button(
                        k_connect(),
                        copy::SET_VAULT_CONNECT,
                        ButtonKind::Main,
                        true,
                        cx,
                    )],
                    true,
                ),
            ];
            cards = cards.child(group(
                "settings-group-bitwarden",
                copy::SET_VAULT_GROUP,
                rows,
                cx,
            ));
        }
        VaultSettingsShown::Connected { email, .. } => {
            let rows = vec![
                info_row(
                    "settings-vault-account",
                    Some("key"),
                    &copy::vault_connected_as(email),
                    None,
                    Role::TextHi,
                    vec![glyph(
                        Key::named("settings-vault-ok"),
                        "check",
                        20.0,
                        Role::Success,
                    )],
                    cx,
                ),
                actions(
                    vec![button_with_icon(
                        k_lock_now(),
                        "lock",
                        copy::SET_VAULT_LOCK_NOW,
                        ButtonKind::Normal,
                        true,
                        cx,
                    )],
                    false,
                ),
            ];
            cards = cards.child(group(
                "settings-group-bitwarden",
                copy::SET_VAULT_GROUP,
                rows,
                cx,
            ));
        }
        VaultSettingsShown::Off(kind) => {
            let (line, reset) = match kind {
                VaultOff::Missing => (copy::SET_VAULT_OFF_MISSING, false),
                VaultOff::Version => (copy::SET_VAULT_OFF_VERSION, false),
                VaultOff::Config => (copy::SET_VAULT_OFF_CONFIG, true),
                VaultOff::Server => (copy::SET_VAULT_OFF_SERVER, false),
            };
            let end = if reset {
                vec![button(
                    k_reset(),
                    copy::SET_VAULT_RESET,
                    ButtonKind::Normal,
                    true,
                    cx,
                )]
            } else {
                Vec::new()
            };
            cards = cards.child(group(
                "settings-group-bitwarden",
                copy::SET_VAULT_GROUP,
                vec![info_row(
                    "settings-vault-off",
                    Some("circle-alert"),
                    line,
                    None,
                    Role::Danger,
                    end,
                    cx,
                )],
                cx,
            ));
        }
    }
    if shown.can_disconnect() {
        let mut danger = vec![info_row(
            "settings-vault-disconnect-row",
            Some("unplug"),
            copy::SET_VAULT_DISCONNECT_LINE,
            None,
            Role::TextHi,
            vec![button(
                k_disconnect(),
                copy::SET_VAULT_DISCONNECT,
                ButtonKind::Destructive,
                true,
                cx,
            )],
            cx,
        )];
        if page.confirm_disconnect {
            danger.push(
                view::text(
                    Key::named("settings-vault-confirm"),
                    copy::SET_VAULT_DISCONNECT_CONFIRM,
                    text_style(scale.row_secondary, Weight::Regular, Role::Danger),
                )
                .max_width(640.0), // style: allow fixed geometry
            );
        }
        cards = cards.child(group(
            "settings-group-disconnect",
            copy::SET_VAULT_DISCONNECT_GROUP,
            danger,
            cx,
        ));
    }
    cards
}

/// The label of a section, over its rows, inside one card.
pub fn group(name: &str, label: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut children = vec![section_label(
        Key::named(&format!("{name}-label")),
        label,
        cx,
    )];
    children.extend(rows);
    card(Key::named(name), children, cx)
}

fn actions(buttons: Vec<View>, end: bool) -> View {
    let mut row = view::row(Key::named("settings-vault-actions"))
        .gap(8.0) // style: allow fixed geometry, no theme here
        .padding_xy(8.0, 4.0); // style: allow fixed geometry, no theme here
    if end {
        row = row.child(view::row(Key::named("settings-vault-actions-fill")).grow());
    }
    row.children(buttons)
}

/// What a click on the page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Connect,
    LockNow,
    OwnSet,
    OwnRemove,
    Disconnect,
    Reset,
    /// A button that cannot act now.
    Nothing,
}

/// `None` for a key of another part of the settings.
pub fn click(vault: Option<&VaultSettingsShown>, key: Key) -> Option<Click> {
    let own = match vault {
        Some(VaultSettingsShown::Connected { own, .. }) => *own,
        _ => None,
    };
    let (click, can) = if key == k_connect() || key == k_email() {
        (Click::Connect, true)
    } else if key == k_lock_now() {
        (Click::LockNow, true)
    } else if key == k_own_set() {
        (Click::OwnSet, own.is_some_and(|own| own.open && !own.busy))
    } else if key == k_own_remove() {
        let can = own.is_some_and(|own| own.kind != OwnKind::None && !own.busy);
        (Click::OwnRemove, can)
    } else if key == k_disconnect() {
        let can = vault.is_some_and(VaultSettingsShown::can_disconnect);
        (Click::Disconnect, can)
    } else if key == k_reset() {
        (Click::Reset, true)
    } else {
        return None;
    };
    Some(if can { click } else { Click::Nothing })
}
