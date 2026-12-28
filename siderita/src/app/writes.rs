//! File operations in the app: the pending write requests and confirmed
//! dialogs become writes on workers (`crate::ops`), their reports move the
//! jobs, the P2 row and the callout, and their outcomes settle the
//! clipboard, the undo record, the folders on screen and the notices.
//!
//! Archives run here too: extract and compress as jobs, an encrypted archive
//! parks its batch on the password dialog. Left pending: formatting a
//! volume; marks wait while no config folder is set.

use std::{
    cell::RefCell,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Instant,
};

use celestina_app::{worker::run_worker, NoticeKind, UiEvent};
use celestina_core::CancellationToken;
use celestina_ui::ListKey;
use siderita_archive::Format;

use super::{Message, Siderita};
use crate::{
    actions::{DialogOp, MarkOp, Request, WriteOp},
    apps, bookmarks, copy,
    dialogs::{ArchiveFormat, Confirmed, Dialog, Resolution},
    display, favorites, icons, marks,
    ops::{
        self,
        archive::{self, Batch},
        clipboard, drag,
        jobs::{JobId, JobKind},
        paste::{self, ConflictStrategy, PastePlan, PendingPaste},
        undo, Done, OpEvent, UndoChange, Work,
    },
    pathkey,
    settings::{self, Settings},
    window::{
        info::{self, JobPress},
        Renaming,
    },
};

impl Siderita {
    /// Performs what the window and the dialogs left for the operations:
    /// file writes, confirmed dialogs and the marks this chunk writes.
    /// Questions, and what is not written yet, keep their place.
    pub fn perform(&mut self) {
        self.window.cut = clipboard::marks(&self.clipboard);
        let mut kept = Vec::new();
        for request in std::mem::take(&mut self.pending) {
            match request {
                Request::Write(
                    op @ (WriteOp::Paste { .. }
                    | WriteOp::Trash(_)
                    | WriteOp::Restore(_)
                    | WriteOp::Undo
                    | WriteOp::Extract { .. }),
                ) => self.write(op),
                Request::Marks(op) => kept.extend(self.mark(op).map(Request::Marks)),
                Request::Dialog(DialogOp::RenameVolume(device)) => {
                    self.start_volume_rename(&device);
                }
                other => kept.push(other),
            }
        }
        kept.append(&mut self.pending);
        self.pending = kept;
        let mut waiting = Vec::new();
        for confirmed in std::mem::take(&mut self.confirmed) {
            waiting.extend(self.confirm(confirmed));
        }
        self.confirmed = waiting;
    }

    fn write(&mut self, op: WriteOp) {
        match op {
            WriteOp::Paste { dest, paths, cut } => {
                // The paste asking its conflicts is still on screen.
                if self.ops.pending_paste.is_none() && !paths.is_empty() {
                    self.run_quick(paste::plan(paths, dest, cut));
                }
            }
            WriteOp::Trash(paths) if !paths.is_empty() => {
                let (total, first) = (paths.len(), first_name(&paths));
                self.start_job(
                    JobKind::Trash,
                    copy::JOB_TRASH,
                    first,
                    total,
                    |job, token| ops::trash(job, token, paths),
                );
            }
            WriteOp::Restore(paths) if !paths.is_empty() => {
                let (total, first) = (paths.len(), first_name(&paths));
                self.start_job(
                    JobKind::Restore,
                    copy::JOB_RESTORE,
                    first,
                    total,
                    |job, token| ops::restore(job, token, paths),
                );
            }
            WriteOp::Extract { sources, into } => self.extract(sources, into),
            WriteOp::Undo => {
                if let Some(action) = self.ops.undo.take() {
                    let (label, total) = (action.label(), action.len());
                    self.start_job(JobKind::Undo, label, String::new(), total, |job, token| {
                        undo::reverse(job, token, action)
                    });
                }
            }
            _ => {}
        }
    }

    /// A drop of `sources` into `dest` (chunk 16): the same plan and paste
    /// as the clipboard, a move or a copy.
    pub fn drop_paths(&mut self, sources: Vec<PathBuf>, dest: PathBuf, move_entries: bool) {
        let paths = drag::sources(sources, &dest);
        self.write(WriteOp::Paste {
            dest,
            paths,
            cut: move_entries,
        });
    }

    /// Renames one entry in place; undo puts the old name back.
    pub fn rename_entry(&mut self, path: PathBuf, name: OsString) {
        self.run_quick(ops::rename(path, name));
    }

    /// What a confirmed dialog asks; the value back when it waits.
    fn confirm(&mut self, confirmed: Confirmed) -> Option<Confirmed> {
        match confirmed {
            Confirmed::NewFolder { dir, name } => self.run_quick(ops::create(dir, name, true)),
            Confirmed::NewFile { dir, name } => self.run_quick(ops::create(dir, name, false)),
            Confirmed::BatchRename(pairs) => self.run_quick(ops::batch_rename(pairs)),
            Confirmed::Purge(paths) => {
                let (total, first) = (paths.len(), first_name(&paths));
                self.start_job(
                    JobKind::Purge,
                    copy::JOB_PURGE,
                    first,
                    total,
                    |job, token| ops::purge(job, token, paths),
                );
            }
            Confirmed::Conflict { resolution, all } => self.resolve(resolution, all),
            Confirmed::Hematita(path) => self.open_in_hematita(path),
            Confirmed::Icon { path, icon } => {
                self.accents.entry(pathkey::encode(&path)).or_default().icon =
                    icon.unwrap_or_default().to_owned();
                self.save_accents();
            }
            Confirmed::OpenWith {
                path,
                app_id,
                make_default,
            } => self.open_with(path, app_id, make_default),
            Confirmed::Compress {
                sources,
                into,
                name,
                format,
            } => self.compress(sources, into, &name, format),
            Confirmed::Password { .. } => {
                let password = self.dialog_password();
                self.answer_password(password);
            }
            Confirmed::PasswordSkipped { .. } => {
                if let Some(mut batch) = self.ops.parked.take() {
                    batch.skip_first();
                    self.resume_extract(batch, None);
                }
            }
            Confirmed::Format {
                device,
                fs,
                label,
                quick,
                whole_disk,
            } => self.format_volume(&device, fs.udisks(), &label, quick, whole_disk),
        }
        None
    }

    /// Extracts each archive into `into`, one job for the batch.
    fn extract(&mut self, sources: Vec<PathBuf>, into: PathBuf) {
        // A batch waiting on its password holds the one question.
        if sources.is_empty() || self.ops.parked.is_some() {
            return;
        }
        let (total, first) = (sources.len(), first_name(&sources));
        let folder = into.clone();
        let job = self.start_job(
            JobKind::Extract,
            copy::JOB_EXTRACT,
            first,
            total,
            |job, token| archive::extract(Batch::new(job, sources, into), token, None),
        );
        self.aim(job, &folder);
    }

    /// Packs `sources` into `name` inside `into`.
    fn compress(
        &mut self,
        sources: Vec<PathBuf>,
        into: PathBuf,
        name: &str,
        format: ArchiveFormat,
    ) {
        if sources.is_empty() {
            return;
        }
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            self.notice(
                copy::ARCHIVE_NAME_INVALID.to_owned(),
                NoticeKind::Error,
                "circle-alert",
            );
            return;
        }
        let format = match format {
            ArchiveFormat::Zip => Format::Zip,
            ArchiveFormat::TarGz => Format::TarGz,
        };
        let destination = into.join(name);
        let (total, first) = (sources.len(), display::display_name(&destination));
        let job = self.start_job(
            JobKind::Compress,
            copy::JOB_COMPRESS,
            first,
            total,
            |job, token| archive::compress(job, token, sources, destination, format),
        );
        self.aim(job, &into);
    }

    /// The secret the password dialog holds, as bytes the worker wipes.
    fn dialog_password(&mut self) -> Option<Vec<u8>> {
        let Some(Dialog::Password(dialog)) = self.dialog_mut() else {
            return None;
        };
        let secret = dialog.take();
        let mut bytes = Vec::with_capacity(secret.len());
        secret.write_to(&mut bytes).ok()?;
        Some(bytes)
    }

    /// Tries `password` on the parked batch; the dialog stays up until the
    /// archive opens (`OpEvent::Unlocked`) or the batch ends.
    pub fn answer_password(&mut self, password: Option<Vec<u8>>) {
        let Some(batch) = self.ops.parked.take() else {
            return;
        };
        self.resume_extract(batch, password);
    }

    fn resume_extract(&mut self, batch: Batch, password: Option<Vec<u8>>) {
        let Some(token) = self.ops.jobs.token(batch.job) else {
            return;
        };
        if let Err(error) = self.ops.runner.run(
            archive::extract(batch, token.clone(), password),
            Some(token),
        ) {
            self.start_failed(&error);
        }
    }

    /// The marks written through Siderita's config; the op back when it is
    /// not one, or when there is no config to write (tests).
    fn mark(&mut self, op: MarkOp) -> Option<MarkOp> {
        match op {
            MarkOp::SetAccent(path, accent) => {
                self.accents
                    .entry(pathkey::encode(&path))
                    .or_default()
                    .accent = accent.unwrap_or_default().to_owned();
                self.save_accents();
                return None;
            }
            MarkOp::RenameBookmark(index) => {
                if index < self.window.side.bookmarks.len() {
                    self.start_rename(Renaming::Bookmark(index));
                }
                return None;
            }
            _ => {}
        }
        let Some(dir) = self.config.clone() else {
            return Some(op);
        };
        // A hidden volume leaves at once; the device list is not re-read.
        // Menus name a volume by its device node, the settings by its name.
        let op = match op {
            MarkOp::HideVolume(device) => {
                let name = self
                    .devices
                    .volumes
                    .iter()
                    .find(|v| v.device == device)
                    .map_or(device, |v| v.name.clone());
                if !self.devices.hidden.contains(&name) {
                    self.devices.hidden.push(name.clone());
                }
                self.sync_side_devices();
                MarkOp::HideVolume(name)
            }
            MarkOp::ShowHiddenVolumes => {
                self.devices.hidden.clear();
                self.sync_side_devices();
                MarkOp::ShowHiddenVolumes
            }
            other => other,
        };
        let place = match &op {
            MarkOp::HidePlace(index) => Some(
                self.window
                    .side
                    .places
                    .get(*index)
                    .and_then(marks::place_key)?,
            ),
            _ => None,
        };
        let home = self.home.clone();
        self.run_marks(move |emit| {
            edit_marks(op, place, &dir);
            emit(OpEvent::Marks(Box::new(marks::load_in(&home, &dir))));
        });
        None
    }

    /// Runs a marks edit off the loop.
    /// Edits of the marks, settings and accents files are read-modify-write
    /// on workers: `CONFIG_EDITS` serializes them, in the order they start.
    pub(super) fn run_marks(&mut self, work: impl FnOnce(&dyn Fn(OpEvent)) + Send + 'static) {
        self.run_quick(Box::new(move |emit| {
            let _held = CONFIG_EDITS.lock().unwrap_or_else(|e| e.into_inner());
            work(emit);
        }));
    }

    /// Writes the accents off the loop (live only).
    fn save_accents(&mut self) {
        self.effects.redraw = true;
        if !self.live {
            return;
        }
        let accents = self.accents.clone();
        let ticket = ACCENT_TICKETS.fetch_add(1, Ordering::SeqCst) + 1;
        let started = std::thread::Builder::new()
            .name("siderita-accents".to_owned())
            .spawn(move || {
                let _held = CONFIG_EDITS.lock().unwrap_or_else(|e| e.into_inner());
                // A newer save already ran: this older snapshot must not win.
                if ACCENTS_WRITTEN.fetch_max(ticket, Ordering::SeqCst) > ticket {
                    return;
                }
                if let Err(error) = icons::save(&accents) {
                    eprintln!("siderita: the icon colours were not saved: {error}");
                }
            });
        if let Err(error) = started {
            eprintln!("siderita: no worker for the icon colours: {error}");
        }
    }

    fn open_with(&self, path: PathBuf, app_id: String, make_default: bool) {
        let Some(post) = self.posts.delivery() else {
            return;
        };
        let started = run_worker(
            "siderita-open-with",
            move || {
                if make_default {
                    if let Some(mime) = apps::detect_mime(&path) {
                        apps::set_default_app(&mime, &app_id)?;
                    }
                }
                apps::launch_with(&app_id, &path)
            },
            |result| result.err().map(Message::LaunchFailed),
            move |message| {
                if let Some(message) = message {
                    let _ = post(message);
                }
            },
        );
        if let Err(error) = started {
            eprintln!("siderita: no worker for the open-with launch: {error}");
        }
    }

    /// Runs a write that has no job of its own.
    fn run_quick(&mut self, work: Work) {
        if let Err(error) = self.ops.runner.run(work, None) {
            self.start_failed(&error);
        }
    }

    /// Registers a job and runs its worker.
    fn start_job(
        &mut self,
        kind: JobKind,
        label: &str,
        first: String,
        total: usize,
        work: impl FnOnce(JobId, CancellationToken) -> Work,
    ) -> JobId {
        let (job, token) = self.ops.jobs.start(kind, label, first, total);
        if let Err(error) = self.ops.runner.run(work(job, token.clone()), Some(token)) {
            self.ops.jobs.end(job);
            self.start_failed(&error);
        }
        self.sync_jobs();
        job
    }

    /// Says which folder job `job` writes into.
    fn aim(&mut self, job: JobId, folder: &Path) {
        self.ops.jobs.into_folder(job, folder);
        self.sync_jobs();
    }

    pub(super) fn start_failed(&mut self, error: &std::io::Error) {
        eprintln!("siderita: no worker for a write: {error}");
        self.notice(
            copy::start_failed(&error.kind().to_string()),
            NoticeKind::Error,
            "circle-alert",
        );
    }

    fn spawn_paste(
        &mut self,
        sources: Vec<PathBuf>,
        dest: PathBuf,
        cut: bool,
        strategies: Vec<ConflictStrategy>,
    ) {
        let (kind, label) = if cut {
            (JobKind::Move, copy::JOB_MOVE)
        } else {
            (JobKind::Copy, copy::JOB_COPY)
        };
        let (total, first) = (sources.len(), first_name(&sources));
        let folder = dest.clone();
        let job = self.start_job(kind, label, first, total, |job, token| {
            paste::run(job, token, sources, dest, cut, strategies)
        });
        self.aim(job, &folder);
    }

    /// The conflict dialog's answer for the paste waiting on it.
    fn resolve(&mut self, resolution: Resolution, all: bool) {
        let Some(strategy) = ConflictStrategy::from_resolution(resolution) else {
            self.ops.pending_paste = None;
            self.notice(
                copy::PASTE_CANCELLED.to_owned(),
                NoticeKind::Info,
                "circle-stop",
            );
            return;
        };
        let Some(pending) = self.ops.pending_paste.as_mut() else {
            return;
        };
        if !pending.decide(strategy, all) {
            if let Some((name, left)) = pending.asking() {
                self.ask_conflict(&name, left);
            }
            return;
        }
        if let Some(pending) = self.ops.pending_paste.take() {
            let strategies = pending.strategies();
            self.spawn_paste(
                pending.sources,
                pending.destination,
                pending.cut,
                strategies,
            );
        }
    }

    fn paste_planned(&mut self, plan: PastePlan, dest: PathBuf, cut: bool) {
        if self.ops.pending_paste.is_some() && !plan.colliding.is_empty() {
            return;
        }
        if plan.sources.is_empty() {
            // A cut into the folder its entries live in: nothing moves, and
            // the shortcut is never a silent no-op.
            if !plan.same_folder_cuts.is_empty() {
                self.clipboard.clear();
                self.window.cut.clear();
                let text = display::same_folder_cut_status(plan.same_folder_cuts.len());
                self.notice(text.to_owned(), NoticeKind::Info, "info");
            }
            return;
        }
        if plan.colliding.is_empty() {
            let strategies = paste::strategies(&plan.decisions);
            self.spawn_paste(plan.sources, dest, cut, strategies);
            return;
        }
        let pending = PendingPaste::new(plan, dest, cut);
        let asking = pending.asking();
        self.ops.pending_paste = Some(pending);
        if let Some((name, left)) = asking {
            self.ask_conflict(&name, left);
        }
    }

    /// A worker's report.
    pub(super) fn op_event(&mut self, event: OpEvent, now: Instant) {
        match event {
            OpEvent::Reached {
                job,
                done,
                bytes,
                name,
                detail,
            } => {
                self.ops.jobs.reached(job, done, bytes, name, detail);
                self.sync_jobs();
            }
            OpEvent::Sized { job, bytes } => {
                self.ops.jobs.sized(job, bytes);
                self.sync_jobs();
            }
            OpEvent::Password { batch, retry } => self.password_asked(*batch, retry),
            OpEvent::Unlocked { .. } => self.close_password(),
            OpEvent::Action { job, key } => {
                self.ops.jobs.act(job, &key);
                self.sync_jobs();
            }
            OpEvent::Planned { plan, dest, cut } => self.paste_planned(plan, dest, cut),
            OpEvent::Finished { job, done } => self.finished(job, done, now),
            OpEvent::Marks(side) => {
                self.window.side.hidden_places = side.hidden_places;
                self.window.side.places = side.places;
                self.window.side.bookmarks = side.bookmarks;
                self.window.side.favorites = side.favorites;
                self.sync_side_devices();
            }
            OpEvent::Disk(done) => self.disk_done(*done),
            OpEvent::Trash(generation, read) => self.trash_read(generation, read),
            OpEvent::Sample { generation, sample } => self.sample_read(generation, sample),
            OpEvent::UsageProgress {
                generation,
                entries,
                bytes,
            } => self.usage_progress(generation, entries, bytes),
            OpEvent::Usage { generation, result } => self.usage_done(generation, result),
            OpEvent::Recent(generation, entries) => self.recent_read(generation, entries),
            OpEvent::Searched(generation, outcome) => self.searched(generation, *outcome),
        }
    }

    /// The password question goes once its archive opened or the batch ended;
    /// not while a batch is parked on it.
    fn close_password(&mut self) {
        if self.ops.parked.is_none() && matches!(self.dialog, Some(Dialog::Password(_))) {
            self.dialog = None;
            self.effects.redraw = true;
        }
    }

    /// A batch parked on an encrypted archive: ask, or ask again.
    fn password_asked(&mut self, batch: Batch, retry: bool) {
        let Some(first) = batch.archives.first().cloned() else {
            return;
        };
        match self.dialog_mut() {
            Some(Dialog::Password(dialog)) if retry && dialog.archive() == &first => {
                dialog.wrong();
                self.effects.redraw = true;
            }
            _ => {
                self.ask_password(first);
                if retry {
                    if let Some(Dialog::Password(dialog)) = self.dialog_mut() {
                        dialog.wrong();
                    }
                }
            }
        }
        self.ops.parked = Some(batch);
    }

    fn finished(&mut self, job: Option<JobId>, done: Done, now: Instant) {
        if let Some(job) = job {
            self.ops.jobs.end(job);
            self.sync_jobs();
            self.close_password();
        }
        match done.undo {
            UndoChange::Keep => {}
            UndoChange::Clear => self.ops.undo = None,
            UndoChange::Set(action) => self.ops.undo = Some(action),
        }
        if let Some(settle) = done.cut {
            clipboard::settle(&mut self.clipboard, settle);
            self.window.cut = clipboard::marks(&self.clipboard);
        }
        self.refresh_tabs(now);
        self.reload_listing();
        if let Some(first) = done.failures.first() {
            for failure in &done.failures {
                eprintln!("siderita: {}", failure.log);
            }
            let failed = done.failures.len();
            let text = if failed == 1 && done.total <= 1 {
                first.line.clone()
            } else {
                format!(
                    "{}\n{}",
                    copy::failed_of(failed, done.total.max(failed)),
                    first.line
                )
            };
            self.notice(text, NoticeKind::Error, "circle-alert");
        } else if done.cancelled {
            self.notice(copy::CANCELLED.to_owned(), NoticeKind::Info, "circle-stop");
        } else if done.skipped > 0 {
            self.notice(copy::skipped(done.skipped), NoticeKind::Info, "info");
        }
    }

    /// Every tab reads its folder again: a write changed what is there.
    pub(super) fn refresh_tabs(&mut self, now: Instant) {
        let tabs: Vec<_> = self.window.tabs.iter().map(|t| t.id).collect();
        for tab in tabs {
            let request = self.window.tab_mut(tab).and_then(|t| t.folder.refresh(now));
            self.submit(tab, request, None);
        }
    }

    fn sync_jobs(&mut self) {
        self.window.jobs = self.ops.jobs.rows();
        self.ops.publish();
        // The card closes with its job, or when the pills regroup.
        let pills = crate::window::pills::pills(&self.window.jobs);
        if self.window.open_pill.is_some_and(|p| !pills.contains(&p)) {
            self.window.open_pill = None;
        }
        self.effects.redraw = true;
    }

    /// A press on the callout's pause or cancel; `false` for anything else.
    pub(super) fn job_pressed(&mut self, ev: &UiEvent) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return false;
        };
        match info::job_press(*key, &self.window.jobs) {
            Some(JobPress::Pause(id)) => self.ops.jobs.toggle_pause(id),
            Some(JobPress::Cancel(id)) => self.ops.jobs.cancel(id),
            None => return false,
        }
        self.sync_jobs();
        true
    }

    /// The arrows, Home and End among the rows of the open job card: the
    /// focus moves to the next row, and stops at the ends as a menu does.
    pub(super) fn job_row_keys(&mut self, ev: &UiEvent) -> bool {
        let UiEvent::Key(key, pressed, _) = ev else {
            return false;
        };
        let Some(pill) = self.window.open_pill else {
            return false;
        };
        let rows = info::row_keys(crate::window::pills::jobs_of(pill, &self.window.jobs));
        let Some(at) = rows.iter().position(|row| row == key) else {
            return false;
        };
        let to = match pressed {
            ListKey::Up => at.saturating_sub(1),
            ListKey::Down => (at + 1).min(rows.len() - 1),
            ListKey::Home => 0,
            ListKey::End => rows.len() - 1,
            _ => return false,
        };
        self.effects.focus = Some(rows[to]);
        self.effects.redraw = true;
        true
    }

    pub fn job_paused(&self, id: JobId) -> bool {
        self.ops.jobs.is_paused(id)
    }

    /// What `Ctrl+Z` would undo, for the folder menu.
    pub fn undo_label(&self) -> Option<&'static str> {
        self.ops.undo.as_ref().map(undo::UndoAction::label)
    }

    /// Runs one round of the inline writes and lands what they report.
    pub(super) fn pump_writes(&mut self, now: Instant) {
        for work in self.ops.runner.take_inline() {
            let events = RefCell::new(Vec::new());
            work(&|event| events.borrow_mut().push(event));
            for event in events.into_inner() {
                self.op_event(event, now);
            }
        }
    }
}

/// The first entry's name, which a job shows before its worker reports.
fn first_name(paths: &[PathBuf]) -> String {
    paths
        .first()
        .map(|p| display::display_name(p))
        .unwrap_or_default()
}

static CONFIG_EDITS: Mutex<()> = Mutex::new(());
static ACCENT_TICKETS: AtomicU64 = AtomicU64::new(0);
static ACCENTS_WRITTEN: AtomicU64 = AtomicU64::new(0);

/// Edits and saves the marks `op` names in the config folder `dir` (on a
/// worker); `place` is the settings key of a place to hide.
fn edit_marks(op: MarkOp, place: Option<&'static str>, dir: &Path) {
    let bookmarks_file = bookmarks::file_in(dir);
    let favorites_file = favorites::file_in(dir);
    let saved = match op {
        MarkOp::AddBookmark(path) => {
            let mut list = bookmarks::load_from(&bookmarks_file);
            let key = pathkey::encode(&path);
            if !list.iter().any(|b| b.path == key) {
                list.push(bookmarks::Bookmark {
                    name: display::display_name(&path),
                    path: key,
                });
            }
            bookmarks::save_to(&bookmarks_file, &list)
        }
        MarkOp::RemoveBookmark(index) => {
            let mut list = bookmarks::load_from(&bookmarks_file);
            if index < list.len() {
                list.remove(index);
            }
            bookmarks::save_to(&bookmarks_file, &list)
        }
        MarkOp::MoveBookmark { from, up } => {
            let mut list = bookmarks::load_from(&bookmarks_file);
            let to = if up {
                from.checked_sub(1)
            } else {
                from.checked_add(1)
            };
            match to {
                Some(to) if bookmarks::move_item(&mut list, from, to) => {
                    bookmarks::save_to(&bookmarks_file, &list)
                }
                _ => Ok(()),
            }
        }
        MarkOp::ToggleFavorite(path) => {
            let mut set = favorites::load_from(&favorites_file);
            let key = pathkey::encode(&path);
            if !set.remove(&key) {
                set.insert(key);
            }
            favorites::save_to(&favorites_file, &set)
        }
        MarkOp::RemoveFavorite(path) => {
            let mut set = favorites::load_from(&favorites_file);
            set.remove(&pathkey::encode(&path));
            favorites::save_to(&favorites_file, &set)
        }
        MarkOp::HidePlace(_) => edit_settings(dir, |s| match place {
            Some(key) if !s.hidden_places.iter().any(|h| h == key) => {
                s.hidden_places.push(key.to_owned());
                true
            }
            _ => false,
        }),
        MarkOp::ShowHiddenPlaces => {
            edit_settings(dir, |s| !std::mem::take(&mut s.hidden_places).is_empty())
        }
        MarkOp::HideVolume(name) => edit_settings(dir, |s| {
            let new = !s.hidden_devices.contains(&name);
            if new {
                s.hidden_devices.push(name);
            }
            new
        }),
        MarkOp::ShowHiddenVolumes => {
            edit_settings(dir, |s| !std::mem::take(&mut s.hidden_devices).is_empty())
        }
        MarkOp::SetAccent(..) | MarkOp::RenameBookmark(_) => Ok(()),
    };
    if let Err(error) = saved {
        eprintln!("siderita: the marks were not saved: {error}");
    }
}

/// Reads the settings in `dir`, lets `change` edit them and saves them when
/// it says it changed something.
fn edit_settings(dir: &Path, change: impl FnOnce(&mut Settings) -> bool) -> std::io::Result<()> {
    let file = settings::file_in(dir);
    let mut stored = settings::load_from(&file);
    if change(&mut stored) {
        settings::save_to(&file, &stored)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod archive_tests;
#[cfg(test)]
pub(super) mod tests;
