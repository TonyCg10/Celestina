//! The Arranque page as the approved preview (variant A) draws it: a card for
//! the fallback's state, one for the current copy, one for the backup and one
//! for the old copies, and the dialog that asks before a change.

use celestina_app::{
    controls::{button, icon_button, ButtonKind, Label},
    Key, View, ViewCx,
};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, dialog, Actions, Confirm};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::view;
use cuprita_core::boot::{Copy, Fallback, Running, Snapshot};

use super::{delete_key, retry_key, save_key, unpin_key, use_key, Ask, Page, PREFIX};
use crate::{
    cards::{failure_card, line, page as cards_page, plain_row, section, title_style},
    copy,
};

fn key(name: &str, at: u64) -> Key {
    Key::indexed(name, at)
}

pub fn page(state: &Page, cx: &ViewCx<'_>) -> View {
    let Some(snapshot) = &state.state.snapshot else {
        let card = if state.state.broken {
            failure_card(
                copy::BOOT_UNAVAILABLE,
                copy::BOOT_UNAVAILABLE_DETAIL,
                copy::BOOT_FALLBACK,
                (retry_key(), copy::RETRY),
                cx,
            )
        } else {
            let row = line(key("cuprita-boot-reading", 0), true, copy::BOOT_READING, cx);
            section(0, copy::BOOT_FALLBACK, vec![row], cx)
        };
        return cards_page(vec![card], cx);
    };
    cards_page(
        vec![
            section(0, copy::BOOT_FALLBACK, status_rows(snapshot, cx), cx),
            section(1, copy::BOOT_CURRENT, current_rows(snapshot, cx), cx),
            section(2, copy::BOOT_PREVIOUS, previous_rows(snapshot, cx), cx),
            section(
                3,
                copy::BOOT_OLD,
                old_rows(snapshot, state.state.refused.as_deref(), cx),
                cx,
            ),
        ],
        cx,
    )
}

/// The row every line of the page is: an optional glyph, a title, an optional
/// second line in `tone` and the controls at the end.
struct Line<'a> {
    at: u64,
    glyph: Option<(&'static str, Role)>,
    title: &'a str,
    detail: Vec<(String, Role)>,
    controls: Vec<View>,
}

fn item(spec: Line<'_>, separated: bool, cx: &ViewCx<'_>) -> View {
    let at = spec.at;
    let second = TextStyle {
        size: cx.theme.type_scale.row_secondary,
        weight: Weight::Regular,
        tabular: true,
        role: Role::TextLo,
    };
    let mut words =
        vec![view::text(key("cuprita-boot-title", at), spec.title, title_style(cx)).elide()];
    words.extend(
        spec.detail
            .into_iter()
            .enumerate()
            .map(|(index, (text, role))| {
                let style = TextStyle { role, ..second };
                view::text(
                    key("cuprita-boot-detail", at * 8 + index as u64),
                    &text,
                    style,
                )
                .wrap()
                .min_width(0.0)
            }),
    );
    let mut children = Vec::new();
    if let Some((name, role)) = spec.glyph {
        children.push(view::icon(key("cuprita-boot-glyph", at), name, icon::SM).tint(role));
    }
    children.push(
        view::col(key("cuprita-boot-words", at))
            .padding_xy(0.0, cx.theme.spacing.xs)
            .min_width(0.0)
            .grow()
            .children(words),
    );
    children.extend(spec.controls);
    plain_row(key("cuprita-boot-row", at), separated, children, cx)
}

fn status_rows(snapshot: &Snapshot, cx: &ViewCx<'_>) -> Vec<View> {
    let (glyph, tone) = match &snapshot.fallback {
        Fallback::Active {
            running: Running::Current | Running::Replaced,
            ..
        } => ("check", Role::Success),
        Fallback::Active { .. } => ("circle-alert", Role::Warning),
        Fallback::NextLogin { .. } | Fallback::NotInstalled | Fallback::Unknown => {
            ("info", Role::Warning)
        }
    };
    let (title, detail) = copy::boot_state(&snapshot.fallback);
    let presence = |at: u64, title: &str, present: bool, absent: &str| {
        item(
            Line {
                at,
                glyph: Some(if present {
                    ("check", Role::Success)
                } else {
                    ("circle-alert", Role::Warning)
                }),
                title,
                detail: vec![(
                    if present {
                        copy::BOOT_INSTALLED
                    } else {
                        absent
                    }
                    .to_owned(),
                    Role::TextLo,
                )],
                controls: Vec::new(),
            },
            true,
            cx,
        )
    };
    let failure = match &snapshot.failure {
        Some(failure) => Line {
            at: 3,
            glyph: Some(("circle-alert", Role::Danger)),
            title: copy::BOOT_LAST_FAILURE,
            detail: std::iter::once((copy::boot_failure(failure), Role::TextLo))
                .chain(failure.error.clone().map(|error| (error, Role::Danger)))
                .collect(),
            controls: Vec::new(),
        },
        None if snapshot.failure_unread => Line {
            at: 3,
            glyph: Some(("circle-alert", Role::Warning)),
            title: copy::BOOT_LAST_FAILURE,
            detail: vec![(copy::BOOT_FAILURE_UNREAD.to_owned(), Role::TextLo)],
            controls: Vec::new(),
        },
        None => Line {
            at: 3,
            glyph: Some(("check", Role::Success)),
            title: copy::BOOT_LAST_FAILURE,
            detail: vec![(copy::BOOT_NO_FAILURE.to_owned(), Role::TextLo)],
            controls: Vec::new(),
        },
    };
    vec![
        item(
            Line {
                at: 0,
                glyph: Some((glyph, tone)),
                title: &title,
                detail: vec![(detail, Role::TextLo)],
                controls: Vec::new(),
            },
            false,
            cx,
        ),
        presence(
            1,
            copy::BOOT_ENTRY,
            snapshot.entry,
            copy::BOOT_ENTRY_MISSING,
        ),
        presence(2, copy::BOOT_HOOK, snapshot.hook, copy::BOOT_HOOK_MISSING),
        item(failure, true, cx),
    ]
}

/// A copy's second line, in danger when it does not start.
fn described(copy_of: &Copy, year: bool) -> (String, Role) {
    let role = if copy_of.version.is_ok() {
        Role::TextLo
    } else {
        Role::Danger
    };
    (copy::boot_copy(copy_of, year), role)
}

fn current_rows(snapshot: &Snapshot, cx: &ViewCx<'_>) -> Vec<View> {
    let Some(current) = &snapshot.current else {
        let key = key("cuprita-boot-nocurrent", 0);
        return vec![line(key, false, copy::BOOT_NO_CURRENT, cx)];
    };
    let label = if snapshot.same {
        copy::BOOT_ALREADY_PREVIOUS
    } else {
        copy::BOOT_SAVE
    };
    let enabled = !snapshot.same && current.version.is_ok();
    vec![item(
        Line {
            at: 10,
            glyph: None,
            title: &current.name,
            detail: vec![described(current, true)],
            controls: vec![button(save_key(), label, ButtonKind::Normal, enabled, cx)],
        },
        false,
        cx,
    )]
}

fn previous_rows(snapshot: &Snapshot, cx: &ViewCx<'_>) -> Vec<View> {
    let mut rows = vec![match &snapshot.previous {
        Some(previous) => item(
            Line {
                at: 20,
                glyph: None,
                title: &previous.name,
                detail: vec![described(previous, true)],
                controls: Vec::new(),
            },
            false,
            cx,
        ),
        None => line(
            key("cuprita-boot-noprevious", 0),
            false,
            copy::BOOT_NO_PREVIOUS,
            cx,
        ),
    }];
    if snapshot.previous.is_none() && !snapshot.pinned {
        return rows;
    }
    let (glyph, title, detail, controls) = if snapshot.pinned {
        let unpin = button(unpin_key(), copy::BOOT_UNPIN, ButtonKind::Normal, true, cx);
        (
            "pin",
            copy::BOOT_PINNED,
            copy::BOOT_PINNED_DETAIL,
            vec![unpin],
        )
    } else {
        (
            "view-refresh",
            copy::BOOT_AUTOMATIC,
            copy::BOOT_AUTOMATIC_DETAIL,
            Vec::new(),
        )
    };
    rows.push(item(
        Line {
            at: 21,
            glyph: Some((glyph, Role::TextHi)),
            title,
            detail: vec![(detail.to_owned(), Role::TextLo)],
            controls,
        },
        true,
        cx,
    ));
    let broken = snapshot
        .previous
        .as_ref()
        .is_some_and(|previous| previous.version.is_err());
    let warnings = [
        (
            !snapshot.pin_honoured,
            copy::BOOT_PIN_IGNORED,
            copy::BOOT_PIN_IGNORED_DETAIL,
        ),
        (
            broken,
            copy::BOOT_PINNED_BROKEN,
            copy::BOOT_PINNED_BROKEN_DETAIL,
        ),
    ];
    for (at, (shown, title, detail)) in (22..).zip(warnings) {
        if snapshot.pinned && shown {
            rows.push(item(
                Line {
                    at,
                    glyph: Some(("circle-alert", Role::Warning)),
                    title,
                    detail: vec![(detail.to_owned(), Role::TextLo)],
                    controls: Vec::new(),
                },
                true,
                cx,
            ));
        }
    }
    rows
}

/// The room the old copies take: each file once, and none that `niri` or
/// `niri.prev` also holds.
fn old_bytes(snapshot: &Snapshot) -> u64 {
    let mut counted: Vec<(u64, u64)> = snapshot
        .current
        .iter()
        .chain(&snapshot.previous)
        .map(|copy| (copy.id.device, copy.id.inode))
        .collect();
    let mut bytes = 0;
    for old in &snapshot.old {
        let file = (old.id.device, old.id.inode);
        if !counted.contains(&file) {
            counted.push(file);
            bytes += old.size;
        }
    }
    bytes
}

fn old_rows(snapshot: &Snapshot, refused: Option<&str>, cx: &ViewCx<'_>) -> Vec<View> {
    let mut rows: Vec<View> = snapshot
        .old
        .iter()
        .enumerate()
        .map(|(index, old)| {
            let name = copy::boot_name(&old.name);
            let mut controls = Vec::new();
            if old.version.is_ok() {
                controls.push(button(
                    use_key(&old.name),
                    copy::BOOT_USE,
                    ButtonKind::Normal,
                    true,
                    cx,
                ));
            }
            controls.push(icon_button(
                delete_key(&old.name),
                "user-trash",
                Label::new(copy::BOOT_DELETE),
                true,
                cx,
            ));
            item(
                Line {
                    at: 100 + index as u64,
                    glyph: None,
                    title: &name,
                    detail: vec![described(old, false)],
                    controls,
                },
                index > 0,
                cx,
            )
        })
        .collect();
    if let Some(text) = refused {
        rows.push(item(
            Line {
                at: 30,
                glyph: Some(("circle-alert", Role::Danger)),
                title: text,
                detail: Vec::new(),
                controls: Vec::new(),
            },
            true,
            cx,
        ));
    }
    let key = key("cuprita-boot-total", 0);
    let total = if snapshot.old.is_empty() {
        copy::BOOT_NO_OLD.to_owned()
    } else {
        copy::boot_total(snapshot.old.len(), old_bytes(snapshot))
    };
    rows.push(line(key, false, &total, cx));
    rows
}

/// The dialog the page's question asks for.
pub fn dialog_of(state: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let ask = state.ask.as_ref()?;
    let snapshot = state.state.snapshot.as_ref()?;
    let (title, body, verb) = match ask {
        Ask::Delete(name, _) => {
            let old = state.copy_named(name)?;
            let spec = Confirm {
                title: copy::BOOT_DELETE_TITLE,
                body: Some(&copy::boot_delete_body(old)),
                verb: copy::BOOT_DELETE,
                busy: false,
            };
            return Some(confirm(PREFIX, spec, cx));
        }
        Ask::Use(name, _) => (
            copy::BOOT_USE_TITLE,
            copy::boot_use_body(state.copy_named(name)?),
            copy::BOOT_USE,
        ),
        Ask::Save(_) => (
            copy::BOOT_SAVE_TITLE,
            copy::boot_save_body(snapshot),
            copy::BOOT_SAVE_VERB,
        ),
    };
    let style = TextStyle {
        size: cx.theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let text = view::text(Key::named("cuprita-boot/body"), &body, style)
        .wrap()
        .min_width(0.0);
    // Cancel first: the dialog opens on it.
    let actions = Actions {
        apart: None,
        end: vec![
            button(
                cancel_key(PREFIX),
                copy::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ),
            button(confirm_key(PREFIX), verb, ButtonKind::Main, true, cx),
        ],
    };
    Some(dialog(PREFIX, title, text, actions, cx))
}
