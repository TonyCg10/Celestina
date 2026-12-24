//! Ajustes > vault page: connect, lock and disconnect the Bitwarden vault. Draws what the window's vault gives it and asks through effects.

use celestina_app::{
    controls::{button, button_with_icon, select, text_field, ButtonKind},
    FieldId, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{group, info_row, menu_entry, LOCK_CHOICES};
use crate::{
    copy,
    ui::{glyph, text_style, Effect, MenuAction, Ui},
};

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
}

/// What the vault page draws; the window's vault feeds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSettingsShown {
    NotSetUp { email_draft: String },
    Connected { email: String, lock_minutes: u32 },
    Off(VaultOff),
}

fn k_email() -> Key {
    Key::named("settings-vault-email")
}
fn k_connect() -> Key {
    Key::named("settings-vault-connect")
}
fn k_lock_after() -> Key {
    Key::named("settings-vault-lock-after")
}
fn k_lock_now() -> Key {
    Key::named("settings-vault-lock-now")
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

pub fn view(ui: &Ui, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let fallback = VaultSettingsShown::NotSetUp {
        email_draft: String::new(),
    };
    let shown = ui.settings.vault.as_ref().unwrap_or(&fallback);
    let mut page = view::col(Key::named("settings-vault")).gap(12.0);
    match shown {
        VaultSettingsShown::NotSetUp { .. } => {
            let error = ui
                .settings
                .email_invalid
                .then_some(copy::SET_VAULT_EMAIL_INVALID);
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
                    copy::SET_VAULT_NOTE,
                    text_style(scale.caption, Weight::Regular, Role::TextFaint),
                )
                .max_width(640.0),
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
            page = page.child(group(
                "settings-group-bitwarden",
                copy::SET_VAULT_GROUP,
                rows,
                cx,
            ));
        }
        VaultSettingsShown::Connected {
            email,
            lock_minutes,
        } => {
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
                info_row(
                    "settings-vault-lock-row",
                    Some("lock"),
                    copy::SET_VAULT_LOCK_AFTER,
                    None,
                    Role::TextHi,
                    vec![select(
                        k_lock_after(),
                        &copy::lock_minutes(*lock_minutes),
                        true,
                        cx,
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
            if ui.settings.confirm_disconnect {
                danger.push(
                    view::text(
                        Key::named("settings-vault-confirm"),
                        copy::SET_VAULT_DISCONNECT_CONFIRM,
                        text_style(scale.row_secondary, Weight::Regular, Role::Danger),
                    )
                    .max_width(640.0),
                );
            }
            page = page
                .child(group(
                    "settings-group-bitwarden",
                    copy::SET_VAULT_GROUP,
                    rows,
                    cx,
                ))
                .child(group(
                    "settings-group-disconnect",
                    copy::SET_VAULT_DISCONNECT_GROUP,
                    danger,
                    cx,
                ));
        }
        VaultSettingsShown::Off(kind) => {
            let (line, reset) = match kind {
                VaultOff::Missing => (copy::SET_VAULT_OFF_MISSING, false),
                VaultOff::Version => (copy::SET_VAULT_OFF_VERSION, false),
                VaultOff::Config => (copy::SET_VAULT_OFF_CONFIG, true),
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
            page = page.child(group(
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
    page
}

fn actions(buttons: Vec<View>, end: bool) -> View {
    let mut row = view::row(Key::named("settings-vault-actions"))
        .gap(8.0)
        .padding_xy(8.0, 4.0);
    if end {
        row = row.child(view::row(Key::named("settings-vault-actions-fill")).grow());
    }
    row.children(buttons)
}

pub(super) fn click(ui: &mut Ui, key: Key) -> Option<Vec<Effect>> {
    if key == k_connect() || key == k_email() {
        return Some(vec![Effect::ReadVaultEmail]);
    }
    if key == k_lock_after() {
        let current = match &ui.settings.vault {
            Some(VaultSettingsShown::Connected { lock_minutes, .. }) => *lock_minutes,
            _ => 0,
        };
        let items = LOCK_CHOICES
            .iter()
            .map(|m| menu_entry(&copy::lock_minutes(*m), *m == current))
            .collect();
        ui.menu = Some(
            LOCK_CHOICES
                .iter()
                .map(|m| Some(MenuAction::LockAfter(*m)))
                .collect(),
        );
        return Some(vec![Effect::Menu(k_lock_after(), items)]);
    }
    if key == k_lock_now() {
        return Some(vec![Effect::VaultLockNow]);
    }
    if key == k_disconnect() {
        if !matches!(
            ui.settings.vault,
            Some(VaultSettingsShown::Connected { .. })
        ) {
            return Some(Vec::new());
        }
        if ui.settings.confirm_disconnect {
            ui.settings.confirm_disconnect = false;
            return Some(vec![Effect::VaultDisconnect]);
        }
        ui.settings.confirm_disconnect = true;
        return Some(Vec::new());
    }
    if key == k_reset() {
        return Some(vec![Effect::VaultReset]);
    }
    None
}
