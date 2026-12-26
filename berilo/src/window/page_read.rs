//! The system clipboard read for a page: the person's own paste, and the read of a site that may have it (threat model 6.3).

use std::time::{Duration, Instant};

use berilo_engine::ViewId;
use celestina_app::AppCx;

use super::{Browser, Host};
use crate::{
    clipboard::{self, Read},
    guard::clipboard_answer,
    vault::control::SECRET_HINT,
};

/// The system gives a selection within two seconds, or never.
const READ_WAIT: Duration = Duration::from_secs(3);

/// The reads granted to frames, answered one at a time.
#[derive(Debug, Default)]
pub(super) struct PageReads {
    /// View, frame and whether it takes a picture.
    pub(super) waiting: Vec<(ViewId, String, bool)>,
    asked: Option<(ViewId, String, Instant)>,
}

impl<E: Host> Browser<E> {
    /// The person pastes into `view`.
    pub(super) fn paste_into(&mut self, view: ViewId, cx: &mut AppCx<'_>) {
        self.guard.input(view, Instant::now());
        let offered = cx.clipboard_types();
        // Without a type to give no answer ever comes.
        if offered
            .iter()
            .any(|t| clipboard::PASTE_TYPES.contains(&t.as_str()))
        {
            self.paste_for = Some((view, Instant::now()));
            self.wake_after(READ_WAIT);
            cx.paste_typed(clipboard::PASTE_TYPES);
        }
    }

    fn answer_read(&mut self, view: ViewId, frame: String, content: Option<String>) {
        let _no_effects = self.run_tasks(vec![clipboard_answer(view, frame, content)]);
    }

    /// Starts the next granted read.
    pub(super) fn flush_page_reads(&mut self, cx: &mut AppCx<'_>) {
        if let Some((view, frame, _)) = self
            .page_reads
            .asked
            .take_if(|(_, _, at)| at.elapsed() >= READ_WAIT)
        {
            self.answer_read(view, frame, None);
        }
        // A paste that got no answer must not take the one of a page's read.
        self.paste_for.take_if(|(_, at)| at.elapsed() >= READ_WAIT);
        while self.paste_for.is_none()
            && self.page_reads.asked.is_none()
            && !self.page_reads.waiting.is_empty()
        {
            let (view, frame, images) = self.page_reads.waiting.remove(0);
            let read = if self.vault_copy.is_some() {
                Read::Refuse
            } else {
                clipboard::read(&cx.clipboard_types(), SECRET_HINT, images)
            };
            match read {
                Read::Refuse => self.answer_read(view, frame, None),
                Read::Empty => self.answer_read(view, frame, Some("{}".to_owned())),
                Read::Types(types) => {
                    cx.paste_typed(types);
                    self.page_reads.asked = Some((view, frame, Instant::now()));
                    self.wake_after(READ_WAIT);
                }
            }
        }
    }

    /// The system gave the selection: to the person's paste first.
    pub(super) fn pasted_here(&mut self, mime: &str, bytes: Vec<u8>, cx: &mut AppCx<'_>) {
        if let Some((view, _)) = self.paste_for.take() {
            if self.active_view() == Some(view) {
                if let Some(payload) = clipboard::paste_payload(mime, bytes) {
                    self.engine.bridge_send(view, None, "paste", &payload);
                }
            }
        } else if let Some((view, frame, _)) = self.page_reads.asked.take() {
            // A secret may have taken the selection since it was asked for.
            let secret = cx.clipboard_types().iter().any(|t| t == SECRET_HINT);
            let content = (!secret)
                .then(|| clipboard::paste_payload(mime, bytes))
                .flatten();
            self.answer_read(view, frame, content);
        }
        self.flush_page_reads(cx);
    }
}
