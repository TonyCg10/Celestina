//! The vault panel under the address bar (preview 3A): drawn by Berilo,
//! outside the page. It shows what the window's vault model gives it and
//! turns clicks into [`VaultClick`]s; it never holds a password.

use celestina_app::{
    controls::{button, icon_button, ButtonKind, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

pub use berilo_vault_io::shown::{Body, PanelShown, VaultClick};

use crate::kit::{centred, floating_card, glyph, text_style, BUTTON};
use berilo_copy as copy;

pub const VAULT_WIDTH: f32 = 400.0;
const MAX_ROWS: usize = 8;

pub fn k_vault_key() -> Key {
    Key::named("address-vault")
}
fn k_unlock() -> Key {
    Key::named("vault-unlock")
}
fn k_lock() -> Key {
    Key::named("vault-lock")
}
fn k_confirm() -> Key {
    Key::named("vault-confirm")
}
fn k_fill_code() -> Key {
    Key::named("vault-fill-code")
}
fn k_row(i: usize) -> Key {
    Key::indexed("vault-row", i as u64)
}
fn k_copy(i: usize) -> Key {
    Key::indexed("vault-copy", i as u64)
}
fn k_code(i: usize) -> Key {
    Key::indexed("vault-code", i as u64)
}

/// The click a view key stands for.
pub fn click_of(key: Key) -> Option<VaultClick> {
    if key == k_vault_key() {
        return Some(VaultClick::Toggle);
    }
    if key == k_unlock() {
        return Some(VaultClick::Unlock);
    }
    if key == k_lock() {
        return Some(VaultClick::Lock);
    }
    if key == k_confirm() {
        return Some(VaultClick::Confirm);
    }
    if key == k_fill_code() {
        return Some(VaultClick::FillCode);
    }
    (0..MAX_ROWS).find_map(|i| {
        if key == k_row(i) {
            Some(VaultClick::Row(i))
        } else if key == k_copy(i) {
            Some(VaultClick::Copy(i))
        } else if key == k_code(i) {
            Some(VaultClick::Code(i))
        } else {
            None
        }
    })
}

fn small(key: &'static str, s: &str, role: Role, cx: &ViewCx<'_>) -> View {
    view::text(
        Key::named(key),
        s,
        text_style(cx.theme.type_scale.caption, Weight::Regular, role),
    )
}

fn row(i: usize, name: &str, user: &str, fillable: bool, cx: &ViewCx<'_>) -> View {
    let mut r = centred(view::row(k_row(i)))
        .height(cx.theme.metrics.window_row + cx.theme.spacing.sm)
        .radius(cx.theme.radius_button)
        .padding_xy(10.0, 0.0) // style: allow off the spacing ladder
        .gap(10.0) // style: allow off the spacing ladder
        .child(glyph(
            Key::named("vault-row-icon"),
            "key",
            18.0,
            Role::TextHi,
        ))
        .child(
            view::col(Key::named("vault-row-text"))
                .grow()
                .child(view::text(
                    Key::named("vault-row-name"),
                    name,
                    text_style(
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ),
                ))
                .child(small("vault-row-user", user, Role::TextFaint, cx)),
        )
        .child(
            icon_button(
                k_code(i),
                "hourglass",
                Label::new(copy::VAULT_CODE),
                true,
                cx,
            )
            .size(BUTTON, BUTTON),
        )
        .child(
            icon_button(k_copy(i), "copy", Label::new(copy::VAULT_COPY), true, cx)
                .size(BUTTON, BUTTON),
        );
    if fillable {
        r = r.interactive().focusable();
    }
    r
}

/// The panel's view.
pub fn panel(shown: &PanelShown, at: (f32, f32), cx: &ViewCx<'_>) -> View {
    let mut head = centred(view::row(Key::named("vault-head")))
        .height(cx.theme.metrics.window_row)
        .padding_xy(10.0, 0.0) // style: allow off the spacing ladder
        .gap(10.0) // style: allow off the spacing ladder
        .child(glyph(Key::named("vault-icon"), "key", 20.0, Role::TextHi))
        .child(
            view::text(
                Key::named("vault-title"),
                &copy::vault_head(&shown.site),
                text_style(
                    cx.theme.type_scale.row_title,
                    Weight::Semibold,
                    Role::TextHi,
                ),
            )
            .grow(),
        );
    if matches!(shown.body, Body::List) {
        head = head.child(
            icon_button(k_lock(), "lock", Label::new(copy::VAULT_LOCK_NOW), true, cx)
                .size(BUTTON, BUTTON),
        );
    }
    let mut col = floating_card(view::col(Key::named("vault-panel")), cx)
        .padding(cx.theme.metrics.plate_padding)
        .gap(6.0) // style: allow off the spacing ladder
        .width(VAULT_WIDTH)
        .fades_in()
        .absolute(at.0, at.1)
        .child(head);
    match &shown.body {
        Body::Off(reason) => col = col.child(small("vault-off", reason, Role::TextFaint, cx)),
        Body::Busy => col = col.child(small("vault-busy", "\u{2026}", Role::TextFaint, cx)),
        Body::Locked => {
            col = col
                .child(glyph(
                    Key::named("vault-locked-icon"),
                    "lock",
                    32.0,
                    Role::TextHi,
                ))
                .child(view::text(
                    Key::named("vault-locked"),
                    copy::VAULT_LOCKED,
                    text_style(
                        cx.theme.type_scale.row_secondary,
                        Weight::Semibold,
                        Role::TextHi,
                    ),
                ))
                .child(small(
                    "vault-locked-hint",
                    copy::VAULT_LOCKED_HINT,
                    Role::TextFaint,
                    cx,
                ))
                .child(button(
                    k_unlock(),
                    copy::VAULT_UNLOCK,
                    ButtonKind::Main,
                    true,
                    cx,
                ));
        }
        Body::List => {
            if let Some(refusal) = &shown.refusal {
                col = col.child(small("vault-refusal", refusal, Role::Danger, cx));
            }
            if shown.rows.is_empty() {
                col = col
                    .child(view::text(
                        Key::named("vault-none"),
                        &copy::vault_none(&shown.site),
                        text_style(
                            cx.theme.type_scale.row_secondary,
                            Weight::Semibold,
                            Role::TextHi,
                        ),
                    ))
                    .child(small(
                        "vault-none-hint",
                        copy::VAULT_NONE_HINT,
                        Role::TextFaint,
                        cx,
                    ));
            }
            for (i, (name, user)) in shown.rows.iter().take(MAX_ROWS).enumerate() {
                col = col.child(row(i, name, user, shown.fillable, cx));
            }
            if let Some(line) = &shown.confirm {
                col = col
                    .child(small("vault-confirm-line", line, Role::TextHi, cx))
                    .child(button(
                        k_confirm(),
                        copy::VAULT_SEND,
                        ButtonKind::Normal,
                        true,
                        cx,
                    ));
            }
            if let Some(code) = &shown.code {
                col = col
                    .child(view::text(
                        Key::named("vault-code-shown"),
                        code,
                        text_style(
                            cx.theme.type_scale.row_title,
                            Weight::Semibold,
                            Role::TextHi,
                        ),
                    ))
                    .child(button(
                        k_fill_code(),
                        copy::VAULT_FILL_CODE,
                        ButtonKind::Normal,
                        shown.fillable,
                        cx,
                    ));
            }
            if shown.offline {
                col = col
                    .child(small(
                        "vault-offline",
                        copy::VAULT_OFFLINE,
                        Role::TextHi,
                        cx,
                    ))
                    .child(small(
                        "vault-offline-hint",
                        copy::VAULT_OFFLINE_HINT,
                        Role::TextFaint,
                        cx,
                    ));
            }
        }
    }
    if let Some(notice) = shown.notice {
        col = col.child(small("vault-notice", notice, Role::TextFaint, cx));
    }
    col
}

/// The key in the address bar: lit while the page shows a login form.
pub fn key_button(lit: bool, cx: &ViewCx<'_>) -> View {
    icon_button(k_vault_key(), "key", Label::new(copy::VAULT_KEY), lit, cx).size(BUTTON, BUTTON)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_map_back_to_clicks() {
        assert_eq!(click_of(k_vault_key()), Some(VaultClick::Toggle));
        assert_eq!(click_of(k_row(3)), Some(VaultClick::Row(3)));
        assert_eq!(click_of(k_copy(0)), Some(VaultClick::Copy(0)));
        assert_eq!(click_of(Key::named("other")), None);
    }
}
