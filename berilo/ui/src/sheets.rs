//! The sheets Berilo draws outside the page: permissions and external apps
//! under the address bar (5A), dialogs and sign-in from the page's top edge,
//! certificate and phishing interstitials over the page.

use berilo_core::{permissions::Kind, SidebarMode};
use berilo_engine::{CertError, DialogKind};
use celestina_app::{
    controls::{button, icon_button, secret_text_field_of, text_field, ButtonKind, Label},
    Key, ViewCx,
};
use celestina_app_pieces::{self as pieces, Actions};
use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Plate, View};

use super::{
    centred, floating_card, glyph,
    safety::{k_password, k_sheet, SheetButton, FIELD_PROMPT, FIELD_USER},
    text_style, window, Ui, SIDE_PAD,
};
use crate::{
    copy,
    guard::{Sheet, SheetKind},
    prompts::PromptKind,
};

/// Width of the sheet under the address bar; token candidate.
pub const ANCHOR_WIDTH: f32 = 440.0;
/// Where it hangs in the sidebar plate: under the address bar.
pub const ANCHOR_AT: (f32, f32) = (SIDE_PAD + 8.0, 108.0);

/// Where the panels and sheets under the address bar hang.
pub fn anchor(ui: &Ui, window_w: f32, theme: &Theme) -> (f32, f32) {
    if ui.mode() == SidebarMode::Rail {
        super::rail::anchor(ui, window_w)
    } else {
        let origin = window::sidebar_origin(ui, theme);
        (origin + ANCHOR_AT.0, origin + ANCHOR_AT.1)
    }
}
/// Width of the sheet from the page's top edge; token candidate.
pub const TOP_WIDTH: f32 = 460.0;
/// Width of the interstitial's text column; token candidate.
pub const INTERSTITIAL_WIDTH: f32 = 560.0;
const POPUP_WIDTH: f32 = 380.0;
/// Lines of a page's own message that show.
const MESSAGE_LINES: u16 = 12;

/// Where the page plate sits in the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn page_rect(ui: &Ui, size: (f32, f32), theme: &Theme) -> PageRect {
    let (side, top, bottom) = window::page_margins(ui, theme);
    let x = if ui.right() {
        side
    } else {
        ui.sidebar_width() + side
    };
    PageRect {
        x,
        y: top,
        w: (size.0 - ui.sidebar_width() - 2.0 * side).max(0.0),
        h: (size.1 - top - bottom).max(0.0),
    }
}

fn card(key: Key, cx: &ViewCx<'_>) -> View {
    floating_card(view::col(key), cx).fades_in()
}

fn card_row(key: Key, cx: &ViewCx<'_>) -> View {
    floating_card(centred(view::row(key)), cx).fades_in()
}

fn wrapped(
    key: &'static str,
    text: &str,
    size: f32,
    weight: Weight,
    role: Role,
    width: f32,
) -> View {
    view::text(Key::named(key), text, text_style(size, weight, role)).max_width(width)
}

fn push(sheet: &Sheet, b: SheetButton, label: &str, kind: ButtonKind, cx: &ViewCx<'_>) -> View {
    button(b.key(), label, kind, sheet.armed, cx)
}

fn actions(buttons: Vec<View>) -> View {
    centred(view::row(Key::named("sheet-actions")))
        .gap(8.0) // style: allow fixed geometry, no theme here
        .child(view::row(Key::named("sheet-actions-fill")).grow())
        .children(buttons)
}

fn kind_row(kind: Kind, cx: &ViewCx<'_>) -> Option<View> {
    let (icon, label) = match kind {
        Kind::Camera => ("camera", copy::PERM_CAMERA),
        Kind::Microphone => ("mic", copy::PERM_MICROPHONE),
        Kind::Notifications => ("bell", copy::PERM_NOTIFICATIONS),
        _ => return None,
    };
    Some(
        centred(view::row(Key::indexed(
            "sheet-kind",
            icon.len() as u64 + label.len() as u64,
        )))
        .height(cx.theme.metrics.floating_row)
        .gap(10.0) // style: allow off the spacing ladder
        .child(glyph(
            Key::named("sheet-kind-icon"),
            icon,
            20.0,
            Role::TextHi,
        ))
        .child(view::text(
            Key::named("sheet-kind-text"),
            label,
            text_style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextHi,
            ),
        )),
    )
}

/// The panel under the address bar for a permission or an external app.
fn anchored(sheet: &Sheet, kind: &PromptKind, at: (f32, f32), cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale;
    let inner = ANCHOR_WIDTH - 2.0 * (cx.theme.metrics.plate_padding + cx.theme.spacing.sm);
    let mut card = card(k_sheet(), cx)
        .padding(cx.theme.metrics.plate_padding + cx.theme.spacing.sm)
        .gap(10.0) // style: allow off the spacing ladder
        .width(ANCHOR_WIDTH)
        .absolute(at.0, at.1);
    match kind {
        PromptKind::Permission { kinds } => {
            // A kind asked alone is named in the title; devices have rows.
            let (icon, title, named) = match kinds.as_slice() {
                [Kind::Notifications] => ("bell", copy::wants_notifications(&sheet.site), true),
                [Kind::ClipboardRead] => {
                    ("clipboard-paste", copy::wants_clipboard(&sheet.site), true)
                }
                _ => ("camera", copy::wants_to_use(&sheet.site), false),
            };
            card = card.child(
                centred(view::row(Key::named("sheet-head")))
                    .gap(10.0) // style: allow off the spacing ladder
                    .child(glyph(Key::named("sheet-icon"), icon, 20.0, Role::TextHi))
                    .child(wrapped(
                        "sheet-title",
                        &title,
                        size.body,
                        Weight::Semibold,
                        Role::TextHi,
                        inner - 30.0,
                    )),
            );
            if !named {
                for row in kinds.iter().filter_map(|k| kind_row(*k, cx)) {
                    card = card.child(row);
                }
            }
            card = card.child(actions(vec![
                push(
                    sheet,
                    SheetButton::DenyAlways,
                    copy::PERM_BLOCK,
                    ButtonKind::Cancel,
                    cx,
                ),
                push(
                    sheet,
                    SheetButton::Allow,
                    copy::PERM_ONCE,
                    ButtonKind::Normal,
                    cx,
                ),
                push(
                    sheet,
                    SheetButton::AllowAlways,
                    copy::PERM_ALWAYS,
                    ButtonKind::Main,
                    cx,
                ),
            ]));
        }
        PromptKind::ExternalProtocol { scheme, .. } => {
            card = card
                .child(
                    centred(view::row(Key::named("sheet-head")))
                        .gap(10.0) // style: allow off the spacing ladder
                        .child(glyph(
                            Key::named("sheet-icon"),
                            "app-window",
                            20.0,
                            Role::TextHi,
                        ))
                        .child(wrapped(
                            "sheet-title",
                            &copy::ext_title(scheme),
                            size.body,
                            Weight::Semibold,
                            Role::TextHi,
                            inner - 30.0,
                        )),
                )
                .child(wrapped(
                    "sheet-note",
                    &copy::ext_note(&sheet.site, scheme),
                    size.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                    inner,
                ))
                .child(actions(vec![
                    push(
                        sheet,
                        SheetButton::Deny,
                        copy::EXT_DENY,
                        ButtonKind::Cancel,
                        cx,
                    ),
                    push(
                        sheet,
                        SheetButton::AllowAlways,
                        copy::EXT_ALWAYS,
                        ButtonKind::Normal,
                        cx,
                    ),
                    push(
                        sheet,
                        SheetButton::Allow,
                        copy::EXT_OPEN,
                        ButtonKind::Main,
                        cx,
                    ),
                ]));
        }
        // Asked every time: no "always" either way (6.4).
        PromptKind::Screen => {
            card = card
                .child(
                    centred(view::row(Key::named("sheet-head")))
                        .gap(10.0) // style: allow off the spacing ladder
                        .child(glyph(
                            Key::named("sheet-icon"),
                            "monitor",
                            20.0,
                            Role::TextHi,
                        ))
                        .child(wrapped(
                            "sheet-title",
                            &copy::share_title(&sheet.site),
                            size.body,
                            Weight::Semibold,
                            Role::TextHi,
                            inner - 30.0,
                        )),
                )
                .child(actions(vec![
                    push(
                        sheet,
                        SheetButton::Deny,
                        copy::SHARE_DENY,
                        ButtonKind::Cancel,
                        cx,
                    ),
                    push(
                        sheet,
                        SheetButton::Allow,
                        copy::SHARE_CHOOSE,
                        ButtonKind::Main,
                        cx,
                    ),
                ]));
        }
        _ => {}
    }
    card
}

/// The quiet indicator for a blocked popup.
fn popup(sheet: &Sheet, at: (f32, f32), cx: &ViewCx<'_>) -> View {
    card_row(k_sheet(), cx)
        .padding_xy(
            cx.theme.metrics.plate_padding + cx.theme.spacing.sm,
            cx.theme.metrics.plate_padding,
        )
        .gap(10.0) // style: allow off the spacing ladder
        .width(POPUP_WIDTH)
        .absolute(at.0, at.1)
        .child(glyph(
            Key::named("sheet-icon"),
            "app-window",
            18.0,
            Role::TextLo,
        ))
        .child(view::text(
            Key::named("sheet-title"),
            copy::POPUP_BLOCKED,
            text_style(
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextHi,
            ),
        ))
        .child(view::row(Key::named("sheet-popup-fill")).grow())
        .child(push(
            sheet,
            SheetButton::Allow,
            copy::POPUP_OPEN_ONCE,
            ButtonKind::Normal,
            cx,
        ))
        .child(icon_button(
            SheetButton::Deny.key(),
            "x",
            Label::new(copy::POPUP_DISMISS),
            sheet.armed,
            cx,
        ))
}

/// The sheet that comes down from the page's top edge. The asking site is
/// always named: by the title or by the first line under it.
fn top(ui: &Ui, sheet: &Sheet, page: PageRect, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale;
    let pad = cx.theme.metrics.plate_padding + cx.theme.spacing.sm;
    let width = TOP_WIDTH.min((page.w - 32.0).max(120.0));
    let inner = width - 2.0 * pad;
    let card = card(k_sheet(), cx)
        .padding(pad)
        .width(width)
        .absolute(page.x + (page.w - width) / 2.0, page.y);
    let says = copy::site_says(&sheet.site);
    let note =
        |key, text: &str, role| wrapped(key, text, size.caption, Weight::Regular, role, inner);
    let from = || note("sheet-says", &says, Role::TextLo);
    let deny = |label, cx| push(sheet, SheetButton::Deny, label, ButtonKind::Cancel, cx);
    let (title, body, end) = match &sheet.kind {
        SheetKind::Prompt(PromptKind::Dialog { kind, message, .. }) => {
            // A page's message is not ours: it never pushes the buttons away.
            let mut body = vec![wrapped(
                "sheet-message",
                message,
                size.body,
                Weight::Regular,
                Role::TextHi,
                inner,
            )
            .wrap_lines(MESSAGE_LINES)];
            if *kind == DialogKind::Prompt {
                body.push(text_field(
                    Key::named("sheet-prompt"),
                    FIELD_PROMPT,
                    copy::PROMPT_PLACEHOLDER,
                    None,
                    true,
                    cx,
                ));
            }
            let ok = if *kind == DialogKind::Prompt {
                SheetButton::Submit
            } else {
                SheetButton::Allow
            };
            let mut end = Vec::new();
            if *kind != DialogKind::Alert {
                end.push(deny(copy::DIALOG_CANCEL, cx));
            }
            end.push(push(sheet, ok, copy::DIALOG_OK, ButtonKind::Main, cx));
            (says.clone(), body, end)
        }
        SheetKind::Prompt(PromptKind::BeforeUnload { .. }) => (
            copy::LEAVE_TITLE.to_owned(),
            vec![from(), note("sheet-note", copy::LEAVE_NOTE, Role::TextLo)],
            vec![
                deny(copy::LEAVE_STAY, cx),
                push(
                    sheet,
                    SheetButton::Allow,
                    copy::LEAVE_GO,
                    ButtonKind::Destructive,
                    cx,
                ),
            ],
        ),
        SheetKind::Prompt(PromptKind::Auth { host, realm, proxy }) => {
            let mut body = vec![from()];
            if !realm.is_empty() {
                body.push(note("sheet-note", &copy::auth_realm(realm), Role::TextLo));
            }
            body.push(text_field(
                Key::named("sheet-user"),
                FIELD_USER,
                copy::AUTH_USER,
                None,
                true,
                cx,
            ));
            body.push(secret_text_field_of(
                k_password(),
                ui.safety.password.state(),
                copy::AUTH_PASSWORD,
                None,
                cx,
            ));
            body.push(note("sheet-note2", copy::AUTH_NOTE, Role::TextFaint));
            let enter = SheetButton::Submit;
            let end = vec![
                deny(copy::DIALOG_CANCEL, cx),
                push(sheet, enter, copy::AUTH_ENTER, ButtonKind::Main, cx),
            ];
            (copy::auth_title(host, *proxy), body, end)
        }
        SheetKind::Download { name } => {
            let named = copy::download_ask_name(name);
            let ok = SheetButton::Allow;
            (
                copy::DOWNLOAD_ASK.to_owned(),
                vec![
                    from(),
                    note("sheet-note", &named, Role::TextLo).elide_middle(),
                ],
                vec![
                    deny(copy::DIALOG_CANCEL, cx),
                    push(sheet, ok, copy::DOWNLOAD_ASK_OK, ButtonKind::Main, cx),
                ],
            )
        }
        SheetKind::Prompt(_) => return card,
    };
    let body = view::col(Key::named("sheet-body"))
        .gap(cx.theme.spacing.sm)
        .children(body);
    let actions = Actions { apart: None, end };
    card.child(pieces::dialog("sheet", &title, body, actions, cx))
}

fn cert_reason(error: CertError) -> (&'static str, String) {
    match error {
        CertError::Date => (copy::CERT_WHY_DATE, copy::CERT_DATE.to_owned()),
        CertError::Name => (copy::CERT_WHY_NAME, copy::CERT_NAME.to_owned()),
        CertError::Authority => (copy::CERT_WHY_AUTHORITY, copy::CERT_AUTHORITY.to_owned()),
        CertError::Final(code) => (copy::CERT_WHY_FINAL, copy::cert_final(code)),
    }
}

fn kv(label: &'static str, value: &str, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    view::row(Key::named(label))
        .gap(cx.theme.spacing.md)
        .child(
            view::text(
                Key::named("kv-key"),
                label,
                text_style(size, Weight::Regular, Role::TextLo),
            )
            .width(140.0), // style: allow fixed geometry
        )
        .child(view::text(
            Key::named("kv-value"),
            value,
            text_style(size, Weight::Regular, Role::TextHi),
        ))
}

/// The page-sized interstitial of a certificate error or a listed site.
fn interstitial(
    ui: &Ui,
    sheet: &Sheet,
    kind: &PromptKind,
    page: PageRect,
    cx: &ViewCx<'_>,
) -> View {
    let size = cx.theme.type_scale;
    let width = INTERSTITIAL_WIDTH.min((page.w - 48.0).max(120.0));
    let open = ui.details_open(sheet.id);
    let (title, body, details, may_continue, note) = match kind {
        PromptKind::Certificate {
            error,
            may_continue,
            ..
        } => {
            let (why, code) = cert_reason(*error);
            let rows = vec![
                kv(copy::CERT_KEY_ERROR, &code, cx),
                kv(copy::CERT_KEY_SITE, &sheet.site, cx),
            ];
            (
                copy::CERT_TITLE,
                format!("{} {why}", copy::cert_body(&sheet.site)),
                rows,
                *may_continue,
                copy::CERT_CONTINUE_NOTE,
            )
        }
        PromptKind::Phishing { .. } | PromptKind::PhishingBlocked { .. } => (
            copy::PHISHING_TITLE,
            copy::phishing_body(&sheet.site),
            Vec::new(),
            matches!(kind, PromptKind::Phishing { .. }),
            copy::PHISHING_NOTE,
        ),
        PromptKind::Insecure { may_continue, .. } => (
            copy::INSECURE_TITLE,
            copy::insecure_body(&sheet.site),
            Vec::new(),
            *may_continue,
            copy::INSECURE_NOTE,
        ),
        _ => return view::row(Key::named("sheet-none")),
    };
    // Nothing to tell and nothing to press: no "Details".
    let has_details = may_continue || !details.is_empty();
    let mut column = view::col(Key::named("sheet-column"))
        .width(width)
        .gap(14.0) // style: allow off the spacing ladder
        .child(glyph(
            Key::named("sheet-shield"),
            "shield",
            48.0,
            Role::Danger,
        ));
    column = column
        .child(wrapped(
            "sheet-title",
            title,
            size.title,
            Weight::Semibold,
            Role::TextHi,
            width,
        ))
        .child(wrapped(
            "sheet-body",
            &body,
            size.body,
            Weight::Regular,
            Role::TextHi,
            width,
        ));
    let more = if open {
        "chevron-down"
    } else {
        "chevron-right"
    };
    let mut buttons = centred(view::row(Key::named("sheet-buttons")))
        .gap(cx.theme.spacing.sm)
        .child(push(
            sheet,
            SheetButton::Deny,
            copy::CERT_BACK,
            ButtonKind::Main,
            cx,
        ));
    if has_details {
        buttons = buttons
            .child(push(
                sheet,
                SheetButton::Details,
                copy::CERT_DETAILS,
                ButtonKind::Cancel,
                cx,
            ))
            .child(glyph(Key::named("sheet-more"), more, 16.0, Role::TextFaint));
    }
    column = column.child(buttons);
    if open && has_details {
        let mut panel = view::col(Key::named("sheet-details"))
            .fill(Role::Card)
            .radius(cx.theme.metrics.radius.plate)
            .padding(14.0) // style: allow off the spacing ladder
            .gap(cx.theme.spacing.sm)
            .children(details);
        if may_continue {
            panel = panel
                .child(wrapped(
                    "sheet-note",
                    note,
                    size.caption,
                    Weight::Regular,
                    Role::TextLo,
                    width - 28.0,
                ))
                .child(push(
                    sheet,
                    SheetButton::Allow,
                    copy::CONTINUE_ANYWAY,
                    ButtonKind::Normal,
                    cx,
                ));
        }
        column = column.child(panel);
    }
    let mut root = view::col(k_sheet())
        .fill(Role::Canvas)
        .radius(cx.theme.metrics.radius.plate)
        .size(page.w, page.h)
        .absolute(page.x, page.y)
        .interactive()
        .plate(Plate::Field);
    root.style.align_items = taffy::AlignItems::CENTER;
    root.style.justify_content = taffy::JustifyContent::CENTER;
    root.child(column)
}

/// A card of the window's under the address bar, where the sheets hang.
pub fn hang(ui: &Ui, cx: &ViewCx<'_>, card: impl FnOnce((f32, f32)) -> View) -> View {
    ui.hung(card(anchor(ui, cx.size.0, cx.theme)))
}

/// The views of the sheet in front, if any, to put at the window's root.
pub fn overlay(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    let sheet = ui.sheet()?;
    let page = page_rect(ui, cx.size, cx.theme);
    Some(match &sheet.kind {
        SheetKind::Prompt(
            kind @ (PromptKind::Permission { .. }
            | PromptKind::ExternalProtocol { .. }
            | PromptKind::Screen),
        ) => ui.hung(anchored(sheet, kind, anchor(ui, cx.size.0, cx.theme), cx)),
        SheetKind::Prompt(PromptKind::PopupBlocked { .. }) => {
            ui.hung(popup(sheet, anchor(ui, cx.size.0, cx.theme), cx))
        }
        SheetKind::Prompt(
            kind @ (PromptKind::Certificate { .. }
            | PromptKind::Phishing { .. }
            | PromptKind::PhishingBlocked { .. }
            | PromptKind::Insecure { .. }),
        ) => interstitial(ui, sheet, kind, page, cx),
        _ => top(ui, sheet, page, cx),
    })
}
