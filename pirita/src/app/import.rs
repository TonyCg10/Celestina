//! The import page of Bottles' bottles and its worker; the import itself is
//! [`pirita_io::import`].

use celestina_app::controls::RowState;

use celestina_app::{
    controls::{button, card, check_capsule_mark, first_section, section, tall_row, ButtonKind},
    AppCx, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Justify, Key, View};

use super::{first_start::Probe, nav::Page, ui, Message, Pirita};
use crate::copy;
use pirita_io::import::{run, scan, Ask, Candidate, Mode, Unreadable};

pub use pirita_io::import::Msg;

/// The import page's state.
#[derive(Debug, Default)]
pub struct ImportState {
    pub candidates: Vec<Candidate>,
    pub unreadable: Vec<Unreadable>,
    pub chosen: Vec<bool>,
    pub components: bool,
    pub scanned: bool,
    pub running: bool,
    pub ask: Option<Ask>,
    pub progress: u64,
    pub cancel: Option<CancellationToken>,
}

impl ImportState {
    /// The candidates the person ticked that are not in Pirita yet.
    pub fn selection(&self) -> Vec<Candidate> {
        self.candidates
            .iter()
            .zip(&self.chosen)
            .filter(|(cand, on)| **on && !cand.exists)
            .map(|(cand, _)| cand.clone())
            .collect()
    }

    pub fn load(&mut self, candidates: Vec<Candidate>) {
        self.chosen = candidates.iter().map(|c| !c.exists).collect();
        self.candidates = candidates;
        self.components = true;
        self.scanned = true;
    }
}

pub fn pick_key(index: usize) -> Key {
    Key::indexed("pirita-import-pick", index as u64)
}

pub fn components_key() -> Key {
    Key::named("pirita-import-components")
}

pub fn start_key() -> Key {
    Key::named("pirita-import-start")
}

pub fn later_key() -> Key {
    Key::named("pirita-import-later")
}

pub fn copy_key() -> Key {
    Key::named("pirita-import-copy")
}

pub fn cancel_key() -> Key {
    Key::named("pirita-import-cancel")
}

fn note(prefix: &str, index: u64, title: &str, detail: &str, cx: &ViewCx<'_>) -> View {
    tall_row(
        Key::indexed(&format!("{prefix}-row"), index),
        vec![
            view::icon(
                Key::indexed(&format!("{prefix}-icon"), index),
                "info",
                icon::SM,
            )
            .tint(Role::TextLo),
            ui::title_over_detail(prefix, index, title, detail, cx),
        ],
        RowState::Static,
        cx,
    )
}

/// The page: the bottles found, what comes with them, the notes and the buttons.
pub fn page(
    cx: &ViewCx<'_>,
    state: &ImportState,
    probe: Option<&Probe>,
    content_width: f32,
) -> View {
    let scale = &cx.theme.type_scale;
    let mut rows: Vec<View> = state
        .candidates
        .iter()
        .enumerate()
        .map(|(index, cand)| {
            let on = state.chosen.get(index).copied().unwrap_or(false);
            let detail = if cand.exists {
                copy::ALREADY_IMPORTED.to_owned()
            } else {
                copy::bottle_line(
                    cand.imported.programs.len(),
                    &cand.imported.bottle.base.runner.0,
                    cand.size,
                )
            };
            tall_row(
                pick_key(index),
                vec![
                    ui::title_over_detail("pirita-import", index as u64, cand.name(), &detail, cx),
                    check_capsule_mark(
                        pick_key(index),
                        Key::indexed("pirita-import-check", index as u64),
                        on && !cand.exists,
                        !cand.exists,
                        cx,
                    ),
                ],
                if cand.exists {
                    RowState::Disabled
                } else {
                    RowState::Control
                },
                cx,
            )
        })
        .collect();
    for (index, bad) in state.unreadable.iter().enumerate() {
        rows.push(note(
            "pirita-import-bad",
            index as u64,
            &bad.name,
            &copy::unreadable_line(bad.error.as_deref().unwrap_or(copy::BOTTLE_YML_UNREADABLE)),
            cx,
        ));
    }
    if state.candidates.is_empty() && state.unreadable.is_empty() && state.scanned {
        rows.push(
            ui::middle(
                view::row(Key::named("pirita-import-none"))
                    .height(cx.theme.metrics.window_row)
                    .padding_xy(cx.theme.spacing.sm, 0.0),
            )
            .child(ui::text(
                Key::named("pirita-import-none-text"),
                copy::IMPORT_NONE,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )),
        );
    }
    let names: Vec<String> = state
        .candidates
        .iter()
        .filter(|c| !c.exists)
        .flat_map(|c| [&c.runner_dir, &c.dxvk_dir, &c.vkd3d_dir])
        .flatten()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let mut found_rows = rows;
    if !names.is_empty() {
        found_rows.push(tall_row(
            components_key(),
            vec![
                ui::title_over_detail(
                    "pirita-import-comp",
                    0,
                    copy::RUNNERS_AND_COMPONENTS,
                    &names.join(", "),
                    cx,
                ),
                check_capsule_mark(
                    components_key(),
                    Key::named("pirita-import-comp-check"),
                    state.components,
                    true,
                    cx,
                ),
            ],
            RowState::Control,
            cx,
        ));
    }
    let found_count = found_rows.len();
    let found = first_section(
        Key::named("pirita-import-found"),
        &copy::found_in_bottles(state.candidates.len()),
        card(Key::named("pirita-import-found-card"), found_rows, cx),
        cx,
    );
    let tools_line = match probe {
        Some(p) if !p.missing.is_empty() => copy::tools_line(&p.missing),
        Some(_) => copy::ALL_PRESENT.to_owned(),
        None => String::new(),
    };
    let notes = section(
        Key::named("pirita-import-notes-section"),
        copy::NOTES,
        card(
            Key::named("pirita-import-notes"),
            vec![
                note(
                    "pirita-import-btrfs",
                    0,
                    copy::BTRFS_NOTE,
                    copy::BOTTLES_UNTOUCHED,
                    cx,
                ),
                note(
                    "pirita-import-tools",
                    1,
                    copy::SYSTEM_TOOLS,
                    &tools_line,
                    cx,
                ),
            ],
            cx,
        ),
        cx,
    );
    let count = state.selection().len();
    let mut column = view::col(Key::named("pirita-import-actions"))
        .width(content_width)
        .gap(cx.theme.spacing.md);
    if let Some(ask) = &state.ask {
        column = column.child(card(
            Key::named("pirita-import-ask"),
            vec![
                note(
                    "pirita-import-ask",
                    0,
                    copy::NO_REFLINK,
                    &copy::ask_line(&ask.name, ask.size, ask.free),
                    cx,
                ),
                view::row(Key::named("pirita-import-ask-buttons"))
                    .gap(cx.theme.spacing.sm)
                    .justify(Justify::End)
                    .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
                    .child(button(
                        cancel_key(),
                        copy::CANCEL,
                        ButtonKind::Cancel,
                        true,
                        cx,
                    ))
                    .child(button(
                        copy_key(),
                        copy::REAL_COPY,
                        ButtonKind::Main,
                        true,
                        cx,
                    )),
            ],
            cx,
        ));
    } else if state.running {
        column = column.child(
            ui::text(
                Key::named("pirita-import-running"),
                &format!("{} · {}", copy::IMPORTING, copy::size_text(state.progress)),
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .padding_xy(cx.theme.spacing.sm, 0.0),
        );
        column = column.child(button(
            cancel_key(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    } else {
        column = column.child(
            view::row(Key::named("pirita-import-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    later_key(),
                    copy::NOT_NOW,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    start_key(),
                    &copy::import_n(count),
                    ButtonKind::Main,
                    count > 0,
                    cx,
                )),
        );
    }
    view::col(Key::named("pirita-import-page"))
        .gap(control::SECTION_GAP)
        .child(celestina_app::page::cards(
            "pirita-import",
            content_width,
            vec![(found, found_count), (notes, 2)],
        ))
        .child(column)
}

impl Pirita {
    /// Reads Bottles' folder on a worker.
    pub(super) fn import_scan(&mut self) {
        let (Some(dirs), Some(root)) = (
            self.dirs.clone(),
            self.probe.as_ref().and_then(|p| p.bottles_root.clone()),
        ) else {
            self.import.scanned = true;
            return;
        };
        self.import.scanned = false;
        self.spawn("pirita-import-scan", move |post| {
            let _ = post(Message::Import(Msg::Scanned(scan(&root, &dirs.bottles))));
        });
    }

    fn import_start(&mut self, mode: Mode) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let chosen = self.import.selection();
        if chosen.is_empty() {
            return;
        }
        let cancel = CancellationToken::new();
        self.import.cancel = Some(cancel.clone());
        self.import.running = true;
        self.import.ask = None;
        self.import.progress = 0;
        let components = self.import.components;
        let home = self.home.clone();
        self.spawn("pirita-import", move |post| {
            run(
                &dirs,
                home.as_deref(),
                &chosen,
                components,
                mode,
                &cancel,
                &|m| post(Message::Import(m)),
            );
        });
    }

    /// A click on the import page; whether `key` was one of its keys.
    pub(super) fn import_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if key == later_key() {
            self.go(Page::Library, cx);
        } else if key == start_key() {
            self.import_start(Mode::Reflink);
        } else if key == copy_key() {
            self.import_start(Mode::Real);
        } else if key == cancel_key() {
            match self.import.cancel.take() {
                Some(cancel) if self.import.running => cancel.cancel(),
                _ => {}
            }
            self.import.ask = None;
            self.import.running = false;
        } else if key == components_key() {
            self.import.components = !self.import.components;
        } else if let Some(index) = (0..self.import.candidates.len()).find(|i| pick_key(*i) == key)
        {
            if let Some(on) = self.import.chosen.get_mut(index) {
                *on = !*on;
            }
        } else {
            return false;
        }
        true
    }

    pub(super) fn import_message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Scanned(scan) => {
                self.import.unreadable = scan.unreadable;
                self.import.load(scan.candidates);
            }
            Msg::Ask(ask) => {
                self.import.running = false;
                self.import.ask = Some(ask);
            }
            Msg::Progress(bytes) => self.import.progress = bytes,
            Msg::Done(result) => {
                self.import.running = false;
                self.import.cancel = None;
                match result {
                    Ok(count) => {
                        if count > 0 {
                            Self::notice(cx, copy::NOTICE_IMPORT_DONE, false);
                            self.reload();
                            self.read_runners();
                            self.go(Page::Library, cx);
                        }
                        self.import_scan();
                    }
                    Err(_) => Self::notice(cx, copy::NOTICE_IMPORT_FAILED, true),
                }
            }
        }
    }
}
