//! "Cambiar portada": the dialog that searches SteamGridDB, shows the grids
//! and takes one, a file or no cover; and the window's side of the cover worker.

use std::{collections::HashMap, path::PathBuf};

use celestina_app::{
    controls::{button, spinner, text_field, ButtonKind},
    modal::{sized, DialogSize},
    AppCx, FileFilter, ViewCx,
};
use celestina_app_pieces::{state, State};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::border;
use celestina_ui::{view, FieldId, Justify, Key, View};
use pirita_core::Edit;
use pirita_core::{CoverOrigin, ProgramId};
use pirita_io::{
    covers::{self, CoverJob, CoverResult},
    steamgriddb::{Grid, SgdbError},
};
use taffy::AlignItems;

use super::{
    cover_host::HostIo,
    covers::{Art, Covers},
    ui, Message, Pirita,
};
use crate::copy;

/// The chooser tag of "Elegir archivo…".
pub const TAG_COVER: u32 = 4;
/// The search field's id: one modal at a time.
pub const COVER_FIELD: FieldId = FieldId(0x5049_5204);
/// Thumbnails per row.
const COLUMNS: usize = 4;
/// What the dialog holds besides its rows of thumbnails: title, field, count,
/// two rows of buttons, the card's padding and the window's margin.
const FRAME_HEIGHT: f32 = 270.0;

/// What the dialog shows under its search field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Searching,
    Choices(Vec<Grid>),
    NoKey,
    Offline,
    NotFound,
    Rejected,
}

/// The dialog's state.
#[derive(Clone, Debug)]
pub struct Dialog {
    pub program: ProgramId,
    pub name: String,
    /// What the last search asked for.
    pub term: String,
    pub stage: Stage,
    /// The index in `Stage::Choices` the person picked.
    pub chosen: Option<usize>,
    /// Downloaded thumbnails by grid id.
    pub thumbs: HashMap<u64, PathBuf>,
    /// The number of the last search: answers of an older one are dropped.
    pub seq: u64,
}

impl Dialog {
    pub fn new(program: ProgramId, name: &str) -> Dialog {
        Dialog {
            program,
            name: name.to_owned(),
            term: name.to_owned(),
            stage: Stage::Searching,
            chosen: None,
            thumbs: HashMap::new(),
            seq: 0,
        }
    }

    /// A new search starts: the choices and thumbnails of the last one go.
    pub fn searching(&mut self, term: &str) {
        self.term = term.to_owned();
        self.stage = Stage::Searching;
        self.chosen = None;
        self.thumbs.clear();
        self.seq += 1;
    }

    /// The grid "Usar esta" would take.
    pub fn chosen_grid(&self) -> Option<&Grid> {
        match (&self.stage, self.chosen) {
            (Stage::Choices(grids), Some(index)) => grids.get(index),
            _ => None,
        }
    }

    /// What a failed search leaves on screen.
    pub fn failed(&mut self, error: &SgdbError) {
        self.stage = match error {
            SgdbError::NoKey => Stage::NoKey,
            SgdbError::Rejected => Stage::Rejected,
            SgdbError::NotFound => Stage::NotFound,
            _ => Stage::Offline,
        };
    }
}

pub fn cancel_key() -> Key {
    Key::named("pirita-cover-cancel")
}

pub fn use_key() -> Key {
    Key::named("pirita-cover-use")
}

pub fn file_key() -> Key {
    Key::named("pirita-cover-file")
}

pub fn remove_key() -> Key {
    Key::named("pirita-cover-remove")
}

pub fn retry_key() -> Key {
    Key::named("pirita-cover-retry")
}

pub fn field_key() -> Key {
    Key::named("pirita-cover-field")
}

pub fn thumb_key(index: usize) -> Key {
    Key::indexed("pirita-cover-thumb", index as u64)
}

fn thumb_of(key: Key, count: usize) -> Option<usize> {
    (0..count).find(|i| thumb_key(*i) == key)
}

/// The picture filter of "Elegir archivo…".
pub fn image_filter() -> FileFilter {
    FileFilter {
        name: copy::COVER_IMAGE_FILTER.to_owned(),
        globs: ["png", "jpg", "jpeg", "webp"]
            .iter()
            .flat_map(|e| [format!("*.{e}"), format!("*.{}", e.to_uppercase())])
            .collect(),
    }
}

/// The thumbnail's id in the picture loader: apart from every cover's.
fn thumb_id(program: &ProgramId, grid: u64) -> ProgramId {
    ProgramId(format!("{}#t{grid}", program.0))
}

fn thumb_width(cx: &ViewCx<'_>) -> f32 {
    let card = DialogSize::XWide.width(cx.size.0, cx.theme);
    let inner = card - 2.0 * cx.theme.spacing.lg;
    ((inner - (COLUMNS as f32 - 1.0) * cx.theme.spacing.sm) / COLUMNS as f32)
        .floor()
        .max(1.0)
}

/// The rows of thumbnails that fit the window's height, at most the three
/// the dialog asks for.
fn rows_fitting(cx: &ViewCx<'_>) -> usize {
    let row = (thumb_width(cx) * 1.5).floor() + cx.theme.spacing.sm;
    (((cx.size.1 - FRAME_HEIGHT) / row).floor().max(1.0) as usize).min(3)
}

fn thumb(
    cx: &ViewCx<'_>,
    dialog: &Dialog,
    (index, total): (usize, usize),
    grid: &Grid,
    covers: &Covers,
) -> View {
    let width = thumb_width(cx);
    let size = (width, (width * 1.5).floor());
    let picture = dialog
        .thumbs
        .get(&grid.id)
        .and_then(|path| covers.show(&thumb_id(&dialog.program, grid.id), path, size, cx.scale))
        .map(Art::Cover);
    let selected = dialog.chosen == Some(index);
    let mut node = view::col(thumb_key(index))
        .label(copy::cover_thumb_label(index + 1, total, selected))
        .radius(cx.theme.metrics.radius.md)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(ui::cover(
            Key::indexed("pirita-cover-thumb-art", index as u64),
            size,
            cx.theme.metrics.radius.md,
            cx.scale,
            picture,
        ));
    if selected {
        node = node.stroke(Role::Accent).stroke_width(border::FOCUS);
    }
    node
}

fn message(
    cx: &ViewCx<'_>,
    name: &'static str,
    title: &str,
    body: &str,
    action: Option<View>,
) -> View {
    let spec = State {
        icon: "circle-alert",
        busy: false,
        phrase: title,
        explanation: (!body.is_empty()).then_some(body),
        action,
    };
    let mut view = state(name, spec, cx);
    // A card is not a pane: the pane's vertical room would pass a low window.
    let room = taffy::LengthPercentage::length(cx.theme.spacing.sm);
    view.style.padding.top = room;
    view.style.padding.bottom = room;
    view
}

fn plates(cx: &ViewCx<'_>) -> View {
    let width = thumb_width(cx);
    let mut row = view::row(Key::named("pirita-cover-plates")).gap(cx.theme.spacing.sm);
    for i in 0..COLUMNS {
        row = row.child(ui::cover(
            Key::indexed("pirita-cover-plate", i as u64),
            (width, (width * 1.5).floor()),
            cx.theme.metrics.radius.md,
            cx.scale,
            None,
        ));
    }
    row
}

fn body_of(cx: &ViewCx<'_>, dialog: &Dialog, covers: &Covers) -> View {
    let scale = &cx.theme.type_scale;
    match &dialog.stage {
        Stage::Searching => {
            let mut line = view::row(Key::named("pirita-cover-searching")).gap(cx.theme.spacing.sm);
            line.style.align_items = AlignItems::CENTER;
            view::col(Key::named("pirita-cover-state"))
                .gap(cx.theme.spacing.sm)
                .child(
                    line.child(spinner(Key::named("pirita-cover-spinner"), cx))
                        .child(ui::text(
                            Key::named("pirita-cover-searching-text"),
                            copy::COVER_SEARCHING,
                            scale.row_secondary,
                            Weight::Regular,
                            Role::TextLo,
                        )),
                )
                .child(plates(cx))
        }
        Stage::Choices(grids) if grids.is_empty() => message(
            cx,
            "pirita-cover-none",
            &copy::cover_none_title(&dialog.term),
            copy::COVER_NOT_FOUND_BODY,
            None,
        ),
        Stage::Choices(grids) => {
            let mut column = view::col(Key::named("pirita-cover-grids"))
                .gap(cx.theme.spacing.sm)
                .child(ui::text(
                    Key::named("pirita-cover-count"),
                    &copy::cover_count(grids.len()),
                    scale.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                ));
            let shown = grids.iter().take(rows_fitting(cx) * COLUMNS);
            let shown: Vec<&Grid> = shown.collect();
            for (row_at, chunk) in shown.chunks(COLUMNS).enumerate() {
                let mut row = view::row(Key::indexed("pirita-cover-row", row_at as u64))
                    .gap(cx.theme.spacing.sm);
                for (i, grid) in chunk.iter().enumerate() {
                    let index = row_at * COLUMNS + i;
                    row = row.child(thumb(cx, dialog, (index, grids.len()), grid, covers));
                }
                column = column.child(row);
            }
            column
        }
        Stage::NoKey => message(
            cx,
            "pirita-cover-nokey",
            copy::COVER_NO_KEY_TITLE,
            copy::COVER_NO_KEY_BODY,
            None,
        ),
        Stage::Offline => {
            let retry = button(retry_key(), copy::RETRY, ButtonKind::Normal, true, cx);
            message(
                cx,
                "pirita-cover-offline",
                copy::COVER_OFFLINE_TITLE,
                copy::COVER_OFFLINE_BODY,
                Some(retry),
            )
        }
        Stage::NotFound => message(
            cx,
            "pirita-cover-notfound",
            &copy::cover_none_title(&dialog.term),
            copy::COVER_NOT_FOUND_BODY,
            None,
        ),
        Stage::Rejected => message(cx, "pirita-cover-rejected", copy::COVER_REJECTED, "", None),
    }
}

/// The dialog, as the modal layer takes it.
pub fn modal(cx: &ViewCx<'_>, dialog: &Dialog, covers: &Covers) -> View {
    let scale = &cx.theme.type_scale;
    let body = view::col(Key::named("pirita-cover-body"))
        .gap(cx.theme.spacing.md)
        .child(
            ui::text(
                Key::named("pirita-cover-title"),
                &copy::cover_title(&dialog.name),
                scale.title,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(text_field(
            field_key(),
            COVER_FIELD,
            copy::COVER_SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        ))
        .child(body_of(cx, dialog, covers))
        .child(
            view::row(Key::named("pirita-cover-sources"))
                .gap(cx.theme.spacing.sm)
                .child(button(
                    file_key(),
                    copy::COVER_CHOOSE_FILE,
                    ButtonKind::Normal,
                    true,
                    cx,
                ))
                .child(button(
                    remove_key(),
                    copy::COVER_REMOVE,
                    ButtonKind::Normal,
                    true,
                    cx,
                )),
        )
        .child(
            view::row(Key::named("pirita-cover-buttons"))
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
                    use_key(),
                    copy::COVER_USE,
                    ButtonKind::Main,
                    dialog.chosen_grid().is_some(),
                    cx,
                )),
        );
    sized(DialogSize::XWide, body)
}

impl Pirita {
    /// The job channel; the worker starts with the first job. `None` without
    /// a data folder or a `curl`.
    fn cover_sender(&mut self) -> Option<std::sync::mpsc::Sender<CoverJob>> {
        if self.cover_jobs.is_none() {
            let dirs = self.dirs.clone()?;
            let curl = pirita_io::tools::check(&self.path).curl?;
            let delivery = self.posts.delivery()?;
            self.cover_jobs = covers::spawn_worker(
                HostIo::new(curl),
                dirs.art,
                dirs.steamgriddb,
                move |result| delivery(Message::Cover(result)),
            );
        }
        self.cover_jobs.clone()
    }

    fn cover_send(&mut self, job: CoverJob) -> bool {
        self.cover_sender()
            .is_some_and(|sender| sender.send(job).is_ok())
    }

    /// Asks for a cover for every program that has none and was not asked
    /// for yet in this run.
    pub(super) fn covers_enqueue(&mut self) {
        let jobs: Vec<CoverJob> = covers::wanted(self.library.programs().iter().map(|p| p.program))
            .into_iter()
            .filter(|job| match job {
                CoverJob::Auto { program, .. } => self.cover_asked.insert(program.clone()),
                _ => false,
            })
            .collect();
        for job in jobs {
            if !self.cover_send(job) {
                break;
            }
        }
    }

    pub(super) fn cover_open(&mut self, id: &ProgramId, cx: &mut AppCx<'_>) {
        let Some(name) = self.library.program(id).map(|p| p.program.name.clone()) else {
            return;
        };
        cx.set_field_text(COVER_FIELD, &name);
        cx.focus(field_key());
        self.cover_dialog = Some(Dialog::new(id.clone(), &name));
        self.cover_search(name, cx);
    }

    fn cover_search(&mut self, term: String, cx: &mut AppCx<'_>) {
        self.cover_search_start(term);
        cx.redraw();
    }

    pub(super) fn cover_search_start(&mut self, term: String) {
        let Some((program, seq)) = self.cover_dialog.as_mut().map(|d| {
            d.searching(&term);
            (d.program.clone(), d.seq)
        }) else {
            return;
        };
        if !self.cover_send(CoverJob::Search { program, term, seq }) {
            if let Some(dialog) = self.cover_dialog.as_mut() {
                dialog.failed(&SgdbError::Offline);
            }
        }
    }

    pub(super) fn cover_close(&mut self) {
        self.cover_dialog = None;
        if let Some(dirs) = &self.dirs {
            let art = dirs.art.clone();
            self.spawn("pirita-cover-thumbs", move |_| covers::clear_thumbs(&art));
        }
    }

    /// A press while the cover dialog is open; whether it was the dialog's.
    pub(super) fn cover_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        let Some(dialog) = self.cover_dialog.as_mut() else {
            return false;
        };
        let program = dialog.program.clone();
        let count = match &dialog.stage {
            Stage::Choices(grids) => grids.len(),
            _ => 0,
        };
        if key == cancel_key() {
            self.cover_close();
        } else if key == file_key() {
            cx.choose_open_filtered(false, image_filter(), TAG_COVER);
        } else if key == remove_key() {
            self.cover_remove(&program);
        } else if key == use_key() {
            if let Some(grid) = dialog.chosen_grid().cloned() {
                self.cover_send(CoverJob::Use { program, grid });
            }
        } else if key == retry_key() || key == field_key() {
            let term = cx
                .field_text(COVER_FIELD)
                .unwrap_or_default()
                .trim()
                .to_owned();
            if !term.is_empty() {
                self.cover_search(term, cx);
            }
        } else if let Some(index) = thumb_of(key, count) {
            dialog.chosen = Some(index);
        } else {
            return false;
        }
        true
    }

    pub(super) fn cover_remove(&mut self, program: &ProgramId) {
        // Through the queue, so an automatic job still waiting skips it.
        self.cover_send(CoverJob::Forget {
            program: program.clone(),
        });
        self.edit_program(program, Edit::Cover(None, CoverOrigin::Chosen));
        self.covers.replaced(program);
        self.cover_close();
    }

    /// The picture the person chose with the portal.
    pub(super) fn cover_file_chosen(&mut self, from: PathBuf) {
        if let Some(program) = self.cover_dialog.as_ref().map(|d| d.program.clone()) {
            self.cover_send(CoverJob::Copy { program, from });
        }
    }

    /// What the worker found, for the library and for an open dialog.
    pub(super) fn cover_result(&mut self, result: CoverResult, cx: &mut AppCx<'_>) {
        if self.cover_arrived(result) {
            Pirita::notice(cx, copy::COVER_FILE_REFUSED, true);
        }
    }

    /// Applies `result`; whether the person is owed a "file refused" notice.
    pub(super) fn cover_arrived(&mut self, result: CoverResult) -> bool {
        match result {
            CoverResult::Found {
                program,
                path,
                grid,
                auto,
            } => {
                // The person's choice, or a cover already there, wins over a
                // search nobody asked for; the dialog stays as it is.
                let settled = self.library.program(&program).is_none_or(|p| {
                    p.program.cover.is_some() || p.program.cover_origin == Some(CoverOrigin::Chosen)
                });
                if !(auto && settled) {
                    self.cover_set(&program, path, CoverOrigin::SteamGridDb { grid }, !auto);
                }
            }
            CoverResult::Copied { program, path } => {
                self.cover_set(&program, path, CoverOrigin::Chosen, true);
            }
            CoverResult::Choices {
                program,
                grids,
                seq,
            } => {
                if let Some(dialog) = self.cover_dialog_of(&program).filter(|d| d.seq == seq) {
                    dialog.stage = Stage::Choices(grids);
                    dialog.chosen = None;
                }
            }
            CoverResult::Thumb {
                program,
                grid,
                path,
                seq,
            } => {
                if let Some(dialog) = self.cover_dialog_of(&program).filter(|d| d.seq == seq) {
                    dialog.thumbs.insert(grid, path);
                }
            }
            CoverResult::Missing(_) | CoverResult::Failed { auto: true, .. } => {}
            CoverResult::Failed { program, error, .. } => {
                let searching = self
                    .cover_dialog_of(&program)
                    .is_some_and(|d| d.stage == Stage::Searching);
                if searching {
                    if let Some(dialog) = self.cover_dialog_of(&program) {
                        dialog.failed(&error);
                    }
                } else if self.cover_dialog_of(&program).is_some() {
                    return true;
                }
            }
        }
        false
    }

    fn cover_dialog_of(&mut self, program: &ProgramId) -> Option<&mut Dialog> {
        self.cover_dialog
            .as_mut()
            .filter(|dialog| &dialog.program == program)
    }

    fn cover_set(&mut self, program: &ProgramId, path: PathBuf, origin: CoverOrigin, close: bool) {
        self.edit_program(program, Edit::Cover(Some(path), origin));
        self.covers.replaced(program);
        if close && self.cover_dialog_of(program).is_some() {
            self.cover_close();
        }
    }
}
