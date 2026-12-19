//! The editors a window holds: at most one in the main window's stage, and
//! one in a window of its own per file.

use std::path::{Path, PathBuf};

use celestina_app::controls::ImageHandle;
use celestina_app_kit::window::{SecondWindowSpec, WindowId, WindowInput};
use celestina_core::file_uri;
use celestina_ui::{Key, UiEvent};
use fluorita_core::{EditCapabilities, MediaKind};

use super::{
    save::{Prepared, SaveJob},
    tools::{self, Control},
    Ask, Editor, MIN_HEIGHT, OPEN_SIZE,
};
use crate::editor_copy as words;

/// What the editors ask of the windows (the app's `AppCx`, a recorder under
/// test).
pub trait Desk {
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId;
    fn raise(&mut self, id: WindowId);
    fn close(&mut self, id: WindowId);
    /// Focus on a node of the window being served.
    fn focus(&mut self, key: Key);
    fn notice(&mut self, text: String, error: bool);
    /// Starts the drag of the node keyed `key` carrying `bytes` as a URI list.
    fn start_drag(&mut self, key: Key, bytes: Vec<u8>) -> bool;
}

/// What a worker is to do for an editor; the app starts it on a thread.
pub enum Work {
    Prepare {
        id: u64,
        path: PathBuf,
    },
    Decode {
        id: u64,
        ticket: u64,
        path: PathBuf,
    },
    Save {
        id: u64,
        job: SaveJob,
        cancel: celestina_core::CancellationToken,
    },
}

/// Where an editor is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The stage of the main window.
    Main,
    Window(WindowId),
}

pub struct Hosted {
    pub place: Place,
    pub editor: Editor,
}

/// What an edit request came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// A new editor, to be measured.
    Opened {
        id: u64,
        path: PathBuf,
    },
    /// The file was already open: its window comes forward.
    Raised(WindowId),
    /// The file is open in the main window already.
    InMain,
    Refused(String),
}

#[derive(Default)]
pub struct Editors {
    list: Vec<Hosted>,
    next: u64,
    work: Vec<Work>,
    released: Vec<ImageHandle>,
    /// What the last events closed: the app quits when it was the last.
    closed: bool,
}

/// The window's spec for a file: 1280×800, its least width the capsule's plus
/// the margins.
pub fn spec_for(path: &Path) -> SecondWindowSpec {
    let least = (tools::capsule_width() + 2.0 * super::SIDE).ceil() as u32;
    SecondWindowSpec {
        title: words::window_title(&fluorita_core::displayed_name(path)),
        size: (OPEN_SIZE.0.max(least), OPEN_SIZE.1),
        min_size: Some((least, MIN_HEIGHT)),
        input: WindowInput::Controls,
    }
}

/// Whether `path` is a picture the editor opens.
pub fn editable(path: &Path) -> bool {
    MediaKind::classify_path(path).is_some_and(|kind| {
        kind == MediaKind::Image && EditCapabilities::of(kind, path).is_editable()
    })
}

impl Editors {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    fn add(&mut self, place: Place, path: &Path) -> u64 {
        self.next += 1;
        self.list.push(Hosted {
            place,
            editor: Editor::new(self.next, path.to_path_buf()),
        });
        self.work.push(Work::Prepare {
            id: self.next,
            path: path.to_path_buf(),
        });
        self.next
    }

    /// The work asked since the last call.
    pub fn take_work(&mut self) -> Vec<Work> {
        std::mem::take(&mut self.work)
    }

    /// The handles of the editors closed since the last call.
    pub fn take_released(&mut self) -> Vec<ImageHandle> {
        std::mem::take(&mut self.released)
    }

    /// Whether an editor closed since the last call.
    pub fn take_closed(&mut self) -> bool {
        std::mem::take(&mut self.closed)
    }

    /// What a worker found.
    pub fn opened(&mut self, id: u64, result: Result<Prepared, String>, desk: &mut dyn Desk) {
        if let Some(hosted) = self.by_id(id) {
            let asks = hosted.editor.opened(result);
            self.apply(id, asks, desk);
        }
    }

    pub fn decoded(
        &mut self,
        id: u64,
        ticket: u64,
        result: Result<celestina_image::Decoded, String>,
        desk: &mut dyn Desk,
    ) {
        if let Some(hosted) = self.by_id(id) {
            let asks = hosted.editor.decoded(ticket, result);
            self.apply(id, asks, desk);
        }
    }

    pub fn saved(&mut self, id: u64, report: super::save::SaveReport, desk: &mut dyn Desk) {
        if let Some(hosted) = self.by_id(id) {
            let asks = hosted.editor.saved(report);
            self.apply(id, asks, desk);
        }
    }

    /// Does what an editor asked of the window around it.
    pub fn apply(&mut self, id: u64, asks: Vec<Ask>, desk: &mut dyn Desk) {
        for ask in asks {
            match ask {
                Ask::Notice(text) => desk.notice(text, false),
                Ask::FocusRoom => desk.focus(Editor::room()),
                Ask::FocusText => desk.focus(Editor::text_key()),
                Ask::Decode { ticket, path } => self.work.push(Work::Decode { id, ticket, path }),
                Ask::Save(choice) => {
                    let job = self.by_id(id).and_then(|h| {
                        let cancel = h.editor.cancellation().clone();
                        h.editor.save_job(choice).map(|job| (job, cancel))
                    });
                    match job {
                        Some((job, cancel)) => self.work.push(Work::Save { id, job, cancel }),
                        None => {
                            if let Some(h) = self.by_id(id) {
                                h.editor.save_failed();
                            }
                            desk.notice(words::NOTHING_TO_SAVE.to_owned(), true);
                        }
                    }
                }
                Ask::Close => self.close(id, desk),
                Ask::Reopen(path) => {
                    let Some(place) = self
                        .list
                        .iter()
                        .find(|h| h.editor.id() == id)
                        .map(|h| h.place)
                    else {
                        continue;
                    };
                    if let Some(old) = self.take(id) {
                        self.released.extend(old.editor.into_handles());
                    }
                    self.add(place, &path);
                }
            }
        }
    }

    /// Ends an editor: its window closes, its pictures are let go.
    pub fn close(&mut self, id: u64, desk: &mut dyn Desk) {
        if let Some(old) = self.take(id) {
            old.editor.cancellation().cancel();
            if let Place::Window(window) = old.place {
                desk.close(window);
            }
            self.released.extend(old.editor.into_handles());
            self.closed = true;
        }
    }

    /// The compositor closed the window: its editor goes with it.
    pub fn window_closed(&mut self, window: WindowId) {
        let found = self
            .list
            .iter()
            .find(|h| h.place == Place::Window(window))
            .map(|h| h.editor.id());
        if let Some(old) = found.and_then(|id| self.take(id)) {
            old.editor.cancellation().cancel();
            self.released.extend(old.editor.into_handles());
            self.closed = true;
        }
    }

    /// The window asked to close: `true` when it may (nothing to keep).
    pub fn close_requested(&mut self, window: WindowId, desk: &mut dyn Desk) -> bool {
        let Some(hosted) = self.at(Some(window)) else {
            return true;
        };
        let id = hosted.editor.id();
        let asks = hosted.editor.close_requested();
        if asks.contains(&Ask::Close) {
            return true;
        }
        self.apply(id, asks, desk);
        false
    }

    /// An event of the window `window` (the main one when none).
    pub fn event(
        &mut self,
        window: Option<WindowId>,
        ev: UiEvent,
        text: Option<String>,
        desk: &mut dyn Desk,
    ) {
        let Some(hosted) = self.at(window) else {
            return;
        };
        let id = hosted.editor.id();
        let editor = &mut hosted.editor;
        let asks = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => match tools::hit(key) {
                Some(Control::Place) => editor.place_text(&text.unwrap_or_default()),
                Some(Control::CancelText) => editor.cancel_text(),
                Some(control) => editor.press(control),
                None => Vec::new(),
            },
            UiEvent::Escape => editor.escape(),
            UiEvent::Key(_, key, mods) => editor.key(key, mods),
            UiEvent::Pointer(key, pointer) if key == super::room_key() => editor.pointer(&pointer),
            UiEvent::DragStart(key) if Editor::is_result(key) => {
                if let Some(written) = editor.written() {
                    if let Some(uri) = file_uri::from_path(written) {
                        desk.start_drag(key, format!("{uri}\r\n").into_bytes());
                    }
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        self.apply(id, asks, desk);
    }

    /// The window's modal was dismissed (Escape or the scrim).
    pub fn dismissed(&mut self, window: Option<WindowId>, desk: &mut dyn Desk) {
        if let Some(hosted) = self.at(window) {
            let id = hosted.editor.id();
            let asks = hosted.editor.dismissed();
            self.apply(id, asks, desk);
        }
    }

    /// A shortcut of the editor's window.
    pub fn shortcut(
        &mut self,
        window: Option<WindowId>,
        control: Control,
        desk: &mut dyn Desk,
    ) -> bool {
        let Some(hosted) = self.at(window) else {
            return false;
        };
        let id = hosted.editor.id();
        let asks = if control == Control::Close {
            hosted.editor.close_requested()
        } else {
            hosted.editor.press(control)
        };
        self.apply(id, asks, desk);
        true
    }

    /// An editor in a window of its own for `path`; the open one is raised.
    pub fn in_window(&mut self, path: &Path, desk: &mut dyn Desk) -> Request {
        if let Some(open) = self.list.iter().find(|h| h.editor.path() == path) {
            return match open.place {
                Place::Window(id) => {
                    desk.raise(id);
                    Request::Raised(id)
                }
                Place::Main => Request::InMain,
            };
        }
        if !editable(path) {
            return Request::Refused(words::NOT_EDITABLE.to_owned());
        }
        let id = desk.open(spec_for(path));
        let editor = self.add(Place::Window(id), path);
        Request::Opened {
            id: editor,
            path: path.to_path_buf(),
        }
    }

    /// An editor over the main window's stage for `path`.
    pub fn in_main(&mut self, path: &Path) -> Request {
        if let Some(open) = self.list.iter().find(|h| h.editor.path() == path) {
            let _ = open;
            return Request::InMain;
        }
        if self.main().is_some() || !editable(path) {
            return Request::Refused(words::NOT_EDITABLE.to_owned());
        }
        let id = self.add(Place::Main, path);
        Request::Opened {
            id,
            path: path.to_path_buf(),
        }
    }

    /// The editor of a window (the main one when none).
    pub fn get(&self, window: Option<WindowId>) -> Option<&Editor> {
        let place = window.map_or(Place::Main, Place::Window);
        self.list
            .iter()
            .find(|h| h.place == place)
            .map(|h| &h.editor)
    }

    /// Whether a save or an open is under way, for the frames' sake.
    pub fn busy(&self) -> bool {
        self.list.iter().any(|h| {
            h.editor.is_saving()
                || !h.editor.is_open() && h.editor.failure().is_none() && !h.editor.is_saved()
        })
    }

    pub fn main(&self) -> Option<&Editor> {
        self.list
            .iter()
            .find(|h| h.place == Place::Main)
            .map(|h| &h.editor)
    }

    /// The editor of a window: the main window's when `window` is none.
    pub fn at(&mut self, window: Option<WindowId>) -> Option<&mut Hosted> {
        let place = window.map_or(Place::Main, Place::Window);
        self.list.iter_mut().find(|h| h.place == place)
    }

    pub fn by_id(&mut self, id: u64) -> Option<&mut Hosted> {
        self.list.iter_mut().find(|h| h.editor.id() == id)
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Hosted> {
        self.list.iter_mut()
    }

    /// Takes the editor out, when its window or stage is done with it.
    pub fn take(&mut self, id: u64) -> Option<Hosted> {
        let at = self.list.iter().position(|h| h.editor.id() == id)?;
        Some(self.list.remove(at))
    }

    /// The window whose editor is `id`.
    pub fn window_of(&self, id: u64) -> Option<WindowId> {
        self.list
            .iter()
            .find_map(|h| match (h.editor.id() == id, h.place) {
                (true, Place::Window(window)) => Some(window),
                _ => None,
            })
    }
}
