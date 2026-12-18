//! One tab's document: a `grafita-core` session, its worker, and the mirror
//! between the session and the tab's editor (open, edit, undo, save, close).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use celestina_ui::{EditChange, Pos, TextEditor};
use grafita_core::{
    open::Limits, save::Durability, session::InPlace, Changed, Completion, DocumentSession,
    DocumentWorker, Edit, Event, Job, Match, Outcome, Position, Query, SessionState, Span,
};

use crate::{colour::Colouring, copy, encoding};

/// Hands a worker's completion back to the loop, tagged with its tab.
pub type Post = Arc<dyn Fn(Completion) + Send + Sync>;

/// What the window must do after the session answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// The text in the editor was replaced: re-pick the grammar.
    Replaced,
    /// Replace-all rewrote the text: re-pick the grammar, keep the focus.
    Rewritten,
    /// Save went nowhere yet: ask the portal where.
    DestinationNeeded,
    /// The guarded close finished.
    Closed,
    /// A path was not opened: this sentence says why.
    Declined(String),
}

pub struct Document {
    session: DocumentSession,
    /// Started on the first job, so a tab that never opens a file has no thread.
    worker: Option<DocumentWorker>,
    post: Post,
    pub colouring: Colouring,
    /// The tab's editor until the tree has made its own (see the window's
    /// `with_document`).
    pub staged: Option<TextEditor>,
    /// A refusal naming the file, kept over the general wording of the same one.
    declined: Option<String>,
}

impl Document {
    pub fn new(post: Post) -> Self {
        Self::with_recent(post, grafita_core::recent::storage())
    }

    /// `recent` is where opened files are remembered; `None` remembers nothing.
    pub fn with_recent(post: Post, recent: Option<PathBuf>) -> Self {
        let session = DocumentSession::new(Limits {
            guess: Some(encoding::guess),
            ..Limits::default()
        })
        .with_recent_store(recent);
        Self {
            session,
            worker: None,
            post,
            colouring: Colouring::default(),
            staged: None,
            declined: None,
        }
    }

    pub const fn state(&self) -> &SessionState {
        self.session.state()
    }

    pub fn session(&self) -> &DocumentSession {
        &self.session
    }

    /// The file's name for the grammar pick, `""` for a new document.
    pub fn syntax_file_name(&self) -> String {
        self.session.syntax_file_name()
    }

    /// The refusal to show, newest first: one naming the file, else the
    /// session's own failure.
    pub fn error_text(&self) -> Option<String> {
        self.declined.clone().or_else(|| {
            self.state()
                .failure
                .as_ref()
                .map(copy::failure_text)
                .filter(|text| !text.is_empty())
        })
    }

    pub fn conflict_text(&self) -> Option<&'static str> {
        self.state().conflict.as_ref().map(copy::conflict_text)
    }

    /// The container an imported document came out of ("PDF", "EPUB"…).
    pub fn container_label(&self) -> Option<&'static str> {
        self.state()
            .container
            .map(grafita_core::import::Format::label)
    }

    pub fn status_text(&self) -> Option<&'static str> {
        match self.state().saved {
            Some(Durability::Durable) => Some(copy::SAVED),
            Some(Durability::Reduced { .. }) => Some(copy::SAVED_UNSYNCED),
            None => None,
        }
    }

    pub fn new_document(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.new_document();
        self.dispatch(outcome, editor)
    }

    pub fn open(&mut self, path: &Path, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.open(path);
        self.dispatch(outcome, editor)
    }

    /// Hands the editor's own edits to the core, in order, as one batch.
    pub fn edited(&mut self, changes: &[EditChange], editor: &mut TextEditor) -> Vec<Reaction> {
        if changes.is_empty() {
            return Vec::new();
        }
        self.colouring.edited(changes);
        let edits: Vec<Edit> = changes.iter().map(edit_of).collect();
        let before = self.session.revision();
        let outcome = self.session.edit(&edits);
        let mut reactions = self.dispatch(outcome, editor);
        // A batch the core took moves its revision; one it refused leaves it
        // (the failure itself stays set until the next open or save). Then the
        // editor no longer matches the document and takes its text again.
        if self.session.revision() == before {
            let text = self.session.display_text().to_owned();
            let cursor = editor.cursor();
            editor.set_text(&text);
            editor.set_cursor(cursor);
            reactions.push(Reaction::Replaced);
        }
        reactions
    }

    pub fn undo(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let done = self.session.undo_in_place();
        self.in_place(done, editor)
    }

    pub fn redo(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let done = self.session.redo_in_place();
        self.in_place(done, editor)
    }

    /// Edits an undo's or a redo's span into the editor and puts the caret
    /// where the core does.
    fn in_place(&mut self, done: Option<InPlace>, editor: &mut TextEditor) -> Vec<Reaction> {
        self.declined = None;
        let Some(InPlace { changed, caret }) = done else {
            return Vec::new();
        };
        let mut reactions = Vec::new();
        if !self.mirror(&changed, editor) {
            reactions.push(Reaction::Replaced);
        }
        // The core's column counts the document's bytes; the editor's line
        // is the view text, so the caret goes through the shared UTF-16 offset.
        let offset = self
            .session
            .document()
            .map_or(0, |document| document.caret_utf16(caret));
        editor.set_cursor(utf16_to_pos(&self.session, editor, offset));
        reactions
    }

    pub fn save(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.save();
        self.dispatch(outcome, editor)
    }

    /// The portal's answer for a document without a file; `None` = dismissed.
    pub fn save_as(&mut self, path: Option<&Path>, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = match path {
            Some(path) => self.session.save_as(path),
            None => self.session.cancel_save_as(),
        };
        self.dispatch(outcome, editor)
    }

    pub fn request_close(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.request_close();
        self.dispatch(outcome, editor)
    }

    pub fn save_and_close(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.save_and_close();
        self.dispatch(outcome, editor)
    }

    pub fn discard_and_close(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.discard_and_close();
        self.dispatch(outcome, editor)
    }

    pub fn cancel_close(&mut self, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.cancel_close();
        self.dispatch(outcome, editor)
    }

    /// A worker's answer; a stale one is dropped by the session.
    pub fn receive(&mut self, completion: Completion, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.receive(completion);
        self.dispatch(outcome, editor)
    }

    /// Runs a session call the window drives directly (find, go to line).
    pub fn drive(
        &mut self,
        call: impl FnOnce(&mut DocumentSession) -> Outcome,
        editor: &mut TextEditor,
    ) -> Vec<Reaction> {
        let outcome = call(&mut self.session);
        self.dispatch(outcome, editor)
    }

    /// Every occurrence of the search, kept by the core as the text changes.
    pub fn search_matches(&self) -> &[Match] {
        self.session.search_matches()
    }

    /// Sets the search without selecting anything (a tab that takes over the
    /// card's pattern, or the card closing), so the text never moves.
    pub fn quiet_search(&mut self, pattern: &str, query: Query) {
        drop(self.session.set_search(pattern, query));
    }

    /// Replaces the selected match; the next one is selected. The core's
    /// answer is the next selection, not the new text, so the editor takes
    /// the edit here.
    pub fn replace_current(&mut self, replacement: &str, editor: &mut TextEditor) -> Vec<Reaction> {
        let found = self
            .state()
            .search_index
            .and_then(|index| self.search_matches().get(index).copied());
        let Outcome {
            job,
            event,
            changed,
        } = self.session.replace_current(replacement);
        if let (Some(found), Some(_)) = (found, &event) {
            let from = pos_of(found.span().start());
            let to = pos_of(found.span().end());
            editor.apply(from, to, replacement);
            self.colouring.edited(&[
                EditChange::Delete { from, to },
                EditChange::Insert {
                    at: from,
                    text: replacement.to_owned(),
                },
            ]);
            editor.set_cursor(end_of(from, replacement));
        }
        let event = match event {
            Some(Event::PushText { .. }) => None,
            other => other,
        };
        self.dispatch(
            Outcome {
                job,
                event,
                changed,
            },
            editor,
        )
    }

    /// Replaces every match as one undo step.
    pub fn replace_all(&mut self, replacement: &str, editor: &mut TextEditor) -> Vec<Reaction> {
        let outcome = self.session.replace_all(replacement);
        let mut reactions = self.dispatch(outcome, editor);
        for reaction in &mut reactions {
            if *reaction == Reaction::Replaced {
                *reaction = Reaction::Rewritten;
            }
        }
        reactions
    }

    /// The single funnel every session answer passes through.
    fn dispatch(&mut self, outcome: Outcome, editor: &mut TextEditor) -> Vec<Reaction> {
        let Outcome {
            job,
            event,
            changed,
        } = outcome;
        if let Some(job) = job {
            self.submit(job);
        }
        // An undo or a redo names its span; its whole-text push is for hosts
        // that take the text again, so it is not applied twice here.
        let mirrored = changed.is_some();
        let mut reactions = Vec::new();
        if let Some(changed) = changed {
            if !self.mirror(&changed, editor) {
                reactions.push(Reaction::Replaced);
            }
        }
        self.declined = None;
        match event {
            Some(Event::PushText { caret, .. }) if mirrored => {
                // The span is in; the caret is where the core puts it.
                editor.set_cursor(utf16_to_pos(&self.session, editor, caret));
            }
            Some(Event::PushText { text, caret }) => {
                editor.set_text(&text);
                editor.set_cursor(utf16_to_pos(&self.session, editor, caret));
                reactions.push(Reaction::Replaced);
            }
            Some(Event::Select { start, end }) => {
                let start = utf16_to_pos(&self.session, editor, start);
                let end = utf16_to_pos(&self.session, editor, end);
                editor.select(start, end);
                editor.scroll_to(start.0);
            }
            Some(Event::Declined { path, reason }) => {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                let message = format!("{name}: {}", copy::decline_text(reason));
                self.declined = Some(message.clone());
                reactions.push(Reaction::Declined(message));
            }
            Some(Event::DestinationNeeded) => reactions.push(Reaction::DestinationNeeded),
            Some(Event::Closed) => reactions.push(Reaction::Closed),
            // The window opens what it is given and never asks a classify-only
            // question; named so a new event is considered here.
            Some(Event::Classified { .. }) | None => {}
        }
        reactions
    }

    /// Applies an undo's or a redo's span to the editor; false when the
    /// editor no longer matched the document and took its whole text.
    fn mirror(&mut self, changed: &Changed, editor: &mut TextEditor) -> bool {
        let from = pos_of(changed.span.start());
        let Some(to) = self.old_end(changed, editor) else {
            let text = self.session.display_text().to_owned();
            editor.set_text(&text);
            editor.set_cursor(end_of(from, &changed.text));
            return false;
        };
        editor.apply(from, to, &changed.text);
        // Removed lines first, then inserted ones, as the editor itself
        // reports a replacement.
        self.colouring.edited(&[
            EditChange::Delete { from, to },
            EditChange::Insert {
                at: from,
                text: changed.text.clone(),
            },
        ]);
        editor.set_cursor(end_of(from, &changed.text));
        true
    }

    /// Where `changed` ended before it happened, in the editor that still
    /// holds that text. The core names the span as it is now; outside it
    /// nothing moved, so the old end keeps the same distance from the end of
    /// the text: as many lines after it, as many bytes after it on its line.
    fn old_end(&self, changed: &Changed, editor: &TextEditor) -> Option<Pos> {
        let buffer = self.session.document()?.buffer();
        let end = pos_of(changed.span.end());
        let tail = buffer.line(end.0)?.text().len().checked_sub(end.1)?;
        let lines_after = buffer.line_count() - end.0;
        let line = editor.line_count().checked_sub(lines_after)?;
        let column = editor.line(line).len().checked_sub(tail)?;
        ((line, column) >= pos_of(changed.span.start())).then_some((line, column))
    }

    fn submit(&mut self, job: Job) {
        if self.worker.is_none() {
            let post = Arc::clone(&self.post);
            match DocumentWorker::new(move |completion| post(completion)) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.declined = Some(format!("{}: {error}", copy::WORKER_FAILED));
                    return;
                }
            }
        }
        if let Some(worker) = &self.worker {
            // A stopped worker only happens while the window closes.
            let _ = worker.submit(job);
        }
    }
}

fn pos_of(position: Position) -> Pos {
    (position.line, position.column)
}

fn edit_of(change: &EditChange) -> Edit {
    match change {
        EditChange::Insert { at, text } => Edit::Insert {
            at: Position::new(at.0, at.1),
            text: text.clone(),
        },
        EditChange::Delete { from, to } => Edit::Delete {
            span: Span::ordered(Position::new(from.0, from.1), Position::new(to.0, to.1)),
        },
    }
}

/// Where the caret ends after `text` goes in at `at`.
fn end_of(at: Pos, text: &str) -> Pos {
    match text.rsplit_once('\n') {
        Some((head, tail)) => (at.0 + head.matches('\n').count() + 1, tail.len()),
        None => (at.0, at.1 + text.len()),
    }
}

/// The editor position of a UTF-16 offset into the document's text, the
/// unit the session's events still count in. Past the end clamps.
pub fn utf16_to_pos(session: &DocumentSession, editor: &TextEditor, offset: usize) -> Pos {
    let count = editor.line_count();
    // The last line starting at or before `offset`.
    let (mut low, mut high) = (0, count);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if session.line_start_utf16(mid) <= offset {
            low = mid;
        } else {
            high = mid;
        }
    }
    let mut left = offset.saturating_sub(session.line_start_utf16(low));
    let mut column = 0;
    for ch in editor.line(low).chars() {
        if left < ch.len_utf16() {
            break;
        }
        left -= ch.len_utf16();
        column += ch.len_utf8();
    }
    (low, column)
}

#[cfg(test)]
mod tests;
