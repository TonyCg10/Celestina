//! A page's `<input type=file>` and file pickers: the system's file dialog
//! (portal) opens for the request, and what is chosen goes back to the page.

use std::path::PathBuf;

use berilo_engine::{Answer, ChooserMode, RequestId};
use celestina_app::{AppCx, FileFilter};

use super::{Browser, Host};

/// The tags of these dialogs start here; each request takes the next one, so
/// a late answer can never reach another request.
const TAG: u32 = 0x4649_0000;

/// The one page request waiting for a file.
pub(super) struct FileAsk {
    id: RequestId,
    tag: u32,
    mode: ChooserMode,
    accept: Vec<String>,
    asked: bool,
}

/// The page's `accept` list as a dialog filter, only when every entry is an
/// extension: a MIME type has no pattern here, and a partial filter would hide
/// files the page takes.
fn filter(accept: &[String]) -> Option<FileFilter> {
    let globs: Option<Vec<String>> = accept
        .iter()
        .map(|a| a.strip_prefix('.').map(|ext| format!("*.{ext}")))
        .collect();
    let globs = globs.filter(|g| !g.is_empty())?;
    Some(FileFilter {
        name: globs.join(" "),
        globs,
    })
}

impl<E: Host> Browser<E> {
    /// A page wants a file. One dialog at a time: while one is up, another
    /// request gets nothing. A page never saves through it: such a file would
    /// skip the download gate (threat model 5.6).
    pub(super) fn page_wants_file(
        &mut self,
        id: RequestId,
        mode: ChooserMode,
        accept: Vec<String>,
    ) {
        let busy = self.file_ask.as_ref().is_some_and(|a| a.asked);
        if busy || mode == ChooserMode::Save {
            self.engine.answer(id, Answer::Files(Vec::new()));
            return;
        }
        self.file_asks = self.file_asks.wrapping_add(1) & 0xffff;
        let ask = FileAsk {
            id,
            tag: TAG | self.file_asks,
            mode,
            accept,
            asked: false,
        };
        if let Some(old) = self.file_ask.replace(ask) {
            self.engine.answer(old.id, Answer::Files(Vec::new()));
        }
    }

    /// Opens the dialog of a request that has none yet.
    pub(super) fn open_page_chooser(&mut self, cx: &mut AppCx<'_>) {
        let Some(ask) = self.file_ask.as_mut().filter(|a| !a.asked) else {
            return;
        };
        ask.asked = true;
        match ask.mode {
            ChooserMode::Open | ChooserMode::OpenMany => {
                let many = ask.mode == ChooserMode::OpenMany;
                match filter(&ask.accept) {
                    Some(filter) => cx.choose_open_filtered(many, filter, ask.tag),
                    None => cx.choose_open(many, ask.tag),
                }
            }
            ChooserMode::OpenFolder => cx.choose_folder(ask.tag),
            ChooserMode::Save => {}
        }
    }

    /// A dialog ended; `true`: it was a page's.
    pub(super) fn page_file_chosen(&mut self, tag: u32, paths: &[PathBuf]) -> bool {
        if tag & 0xffff_0000 != TAG {
            // Another dialog ended: if the page's was refused while that one
            // was up, it opens now.
            if let Some(ask) = &mut self.file_ask {
                ask.asked = false;
            }
            return false;
        }
        if let Some(ask) = self.file_ask.take_if(|a| a.tag == tag) {
            self.engine.answer(ask.id, Answer::Files(paths.to_vec()));
        }
        true
    }
}
