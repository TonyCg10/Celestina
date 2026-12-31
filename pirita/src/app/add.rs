//! Adding a program: the choice of file and home and the modal of each stage.
//! What it makes on disk is `pirita_io::adding`.

use celestina_app::controls::RowState;
use std::path::Path;

use celestina_app::{
    controls::{button, row, segmented, tall_row, ButtonKind},
    modal::{sized, DialogSize},
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Justify, Key, View};
use pirita_core::{Home, Program, ProgramId};

use super::ui;
use crate::copy;
pub use pirita_io::adding::{create_loose, name_of, new_program, new_program_id, Choice, Dest};
use pirita_io::library::Library;
use pirita_io::native::FileKind;
pub use pirita_io::shortcuts::{list_lnks, new_candidates, Candidate};

/// The program `choice` makes: an installer is named for its file.
pub fn program_of(choice: &Choice, id: ProgramId, home: Home) -> Program {
    let name = name_of(&choice.exe);
    let name = if choice.installer {
        copy::installer_name(&name)
    } else {
        name
    };
    new_program(id, &name, choice.exe.clone(), home)
}

pub fn pick_key(index: usize) -> Key {
    Key::indexed("pirita-add-pick", index as u64)
}

pub fn kind_key() -> Key {
    Key::named("pirita-add-kind")
}

pub fn confirm_key() -> Key {
    Key::named("pirita-add-confirm")
}

pub fn cancel_key() -> Key {
    Key::named("pirita-add-cancel")
}

pub fn done_key() -> Key {
    Key::named("pirita-add-done")
}

pub fn keep_key() -> Key {
    Key::named("pirita-add-keep")
}

/// The destinations the modal lists, in order: each bottle, then loose.
pub fn dests(library: &Library) -> Vec<(Dest, String)> {
    let mut dests: Vec<(Dest, String)> = library
        .bottles()
        .into_iter()
        .map(|b| {
            (
                Dest::Bottle(b.file.bottle.slug.clone()),
                b.name().to_owned(),
            )
        })
        .collect();
    dests.push((Dest::Loose, copy::ADD_NEW_LOOSE.to_owned()));
    dests
}

fn heading(words: &str, cx: &ViewCx<'_>) -> View {
    ui::text(
        Key::named("pirita-add-title"),
        words,
        cx.theme.type_scale.title,
        Weight::Semibold,
        Role::TextHi,
    )
    .wrap()
}

/// What the add dialog calls a native file.
fn native_words(exe: &Path, kind: FileKind) -> &'static str {
    let appimage = exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
    match kind {
        FileKind::Shebang | FileKind::Script => copy::NATIVE_SCRIPT,
        _ if appimage => copy::NATIVE_APPIMAGE,
        _ => copy::NATIVE_BINARY,
    }
}

/// Where a Windows program goes: installer or not, and its home.
fn windows_choices(cx: &ViewCx<'_>, choice: &Choice, library: &Library) -> Vec<View> {
    let rows: Vec<View> = dests(library)
        .into_iter()
        .enumerate()
        .map(|(index, (dest, name))| {
            let mut children = vec![ui::title_over_detail(
                "pirita-add-dest",
                index as u64,
                &name,
                "",
                cx,
            )];
            if dest == choice.dest {
                children.push(
                    view::icon(
                        Key::indexed("pirita-add-dest-check", index as u64),
                        "check",
                        icon::SM,
                    )
                    .tint(Role::AccentLink),
                );
            }
            row(pick_key(index), children, RowState::Control, cx)
        })
        .collect();
    vec![
        segmented(
            kind_key(),
            &[copy::ADD_INSTALLER, copy::ADD_INSTALLED],
            usize::from(!choice.installer),
            cx,
        ),
        ui::text(
            Key::named("pirita-add-where"),
            copy::ADD_WHERE,
            cx.theme.type_scale.mini,
            Weight::Semibold,
            Role::TextFaint,
        ),
        view::col(Key::named("pirita-add-dests")).children(rows),
    ]
}

/// The first stage: the file and, for a Windows one, its kind and destination.
pub fn choose_modal(cx: &ViewCx<'_>, choice: &Choice, library: &Library) -> View {
    let scale = &cx.theme.type_scale;
    let choices = match choice.native {
        Some(kind) => vec![tall_row(
            Key::named("pirita-add-native"),
            vec![
                view::icon(Key::named("pirita-add-native-icon"), "terminal", icon::MD)
                    .tint(Role::TextLo),
                ui::title_over_detail(
                    "pirita-add-native-words",
                    0,
                    native_words(&choice.exe, kind),
                    copy::NATIVE_HOW,
                    cx,
                ),
            ],
            RowState::Static,
            cx,
        )],
        None => windows_choices(cx, choice, library),
    };
    let body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_PROGRAM, cx))
        .child(
            ui::text(
                Key::named("pirita-add-file"),
                &choice.exe.display().to_string(),
                scale.row_secondary,
                Weight::Mono,
                Role::TextLo,
            )
            .elide_middle(),
        )
        .children(choices)
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    confirm_key(),
                    copy::ADD_CONFIRM,
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}

/// The installer is running in the prefix.
pub fn installing_modal(cx: &ViewCx<'_>) -> View {
    let body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_INSTALLER_RUNNING, cx))
        .child(ui::text(
            Key::named("pirita-add-hint"),
            copy::ADD_INSTALLER_HINT,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    done_key(),
                    copy::ADD_INSTALLER_DONE,
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}

/// The shortcuts the installer left, to take one as the program's executable.
/// The key of the proposals' scrolling list.
pub fn list_key() -> Key {
    Key::named("pirita-add-list")
}

/// The list's viewport: its rows, fewer in a window too low for them and the
/// rest of the dialog.
fn list_height(cx: &ViewCx<'_>, rows: usize) -> f32 {
    let row = ui::tall_row_height(cx);
    let around =
        cx.theme.metrics.button + 2.0 * cx.theme.type_scale.title * 1.4 + 8.0 * cx.theme.spacing.lg;
    (rows as f32 * row).min(cx.size.1 - around).max(row)
}

pub fn propose_modal(cx: &ViewCx<'_>, candidates: &[Candidate], scroll: &ScrollState) -> View {
    let mut body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_PROPOSE, cx));
    if candidates.is_empty() {
        body = body.child(ui::text(
            Key::named("pirita-add-none"),
            copy::ADD_NO_SHORTCUTS,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    let rows: Vec<View> = candidates
        .iter()
        .enumerate()
        .map(|(index, c)| {
            tall_row(
                pick_key(index),
                vec![ui::title_over_detail(
                    "pirita-add-cand",
                    index as u64,
                    &c.name,
                    &c.windows,
                    cx,
                )],
                RowState::Control,
                cx,
            )
        })
        .collect();
    body = body
        .child(scroll_area(
            list_key(),
            scroll,
            list_height(cx, candidates.len()),
            view::col(Key::named("pirita-add-cands")).children(rows),
        ))
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    keep_key(),
                    copy::ADD_KEEP_INSTALLER,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}
