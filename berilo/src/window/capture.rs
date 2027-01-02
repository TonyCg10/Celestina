//! The window's side of the full-page capture (design 2 row 12): asking the engine, what came of it, and keeping it for Selenita off the interface thread.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use berilo_engine::{
    world::{CaptureError, Captured, HEIGHT_MAX},
    EngineEvent, ViewId,
};
use celestina_app::AppCx;

use super::{Browser, Host, Message};
use crate::{
    copy,
    downloads::capture as disk,
    web::capture::{Card, Click},
};

/// A capture this close to the tallest one was cut by the cap: at a scaled
/// screen the cap falls a few pixels short of it.
const CAPPED_WITHIN: u32 = 8;

/// How keeping a capture ended.
#[derive(Debug)]
pub enum Kept {
    Opened,
    /// The file is in this folder, but Selenita did not start.
    Unopened(PathBuf),
    NotSaved,
}

/// Writes the picture and asks Selenita to show it. Blocking: workers only.
fn keep(shot: &Captured) -> Kept {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let Some(folder) = disk::folder(home.clone()) else {
        return Kept::NotSaved;
    };
    let saved = shot
        .base64()
        .and_then(|png| disk::save(&folder, copy::CAPTURE_STEM, SystemTime::now(), png).ok());
    let Some(file) = saved else {
        return Kept::NotSaved;
    };
    let opened = disk::selenita(home.as_deref(), Path::is_file)
        .is_some_and(|program| disk::open(&program, &file).is_ok());
    if opened {
        Kept::Opened
    } else {
        Kept::Unopened(folder)
    }
}

impl<E: Host> Browser<E> {
    fn capture_says(&mut self, text: &str) {
        self.ui.post("circle-alert", text.to_owned(), None);
        self.redraw_due = true;
    }

    /// The menu's row.
    pub(super) fn start_capture(&mut self, view: ViewId) {
        match self.engine.capture(view) {
            Ok(()) => {
                self.ui.web.capture.running = Some(view);
                self.redraw_due = true;
            }
            Err(why) => self.capture_failed(why),
        }
    }

    fn capture_failed(&mut self, why: CaptureError) {
        self.capture_says(match why {
            CaptureError::Failed => copy::CAPTURE_FAILED,
            CaptureError::TooLarge => copy::CAPTURE_TOO_LARGE,
            CaptureError::Interrupted => copy::CAPTURE_INTERRUPTED,
            CaptureError::Busy => copy::CAPTURE_BUSY,
        });
    }

    /// "Cancelar" or Esc.
    fn cancel_capture(&mut self) {
        if let Some(view) = self.ui.web.capture.running.take() {
            self.engine.cancel_capture(view);
            self.redraw_due = true;
        }
    }

    /// Esc while the page in front is being captured; whether it was.
    pub(super) fn capture_escape(&mut self) -> bool {
        let front = self.front_view();
        let shot = front.is_some() && self.ui.web.capture.running == front;
        if shot {
            self.cancel_capture();
        }
        shot
    }

    pub(super) fn capture_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::Captured { view, result } => {
                let back = self.live_window();
                if !self.owner_of(*view).is_some_and(|w| self.enter(w)) {
                    return;
                }
                self.captured(*view, result.clone());
                self.enter(back);
            }
            EngineEvent::Closed { view } => {
                let parked = self.parked.iter_mut().map(|p| &mut p.ui);
                for ui in std::iter::once(&mut self.ui).chain(parked) {
                    ui.web.capture.running.take_if(|running| running == view);
                }
            }
            _ => {}
        }
    }

    fn captured(&mut self, view: ViewId, result: Result<Captured, CaptureError>) {
        // One that was cancelled is not waited for.
        if self
            .ui
            .web
            .capture
            .running
            .take_if(|running| *running == view)
            .is_none()
        {
            return;
        }
        self.redraw_due = true;
        match result {
            // Nothing is written until the person says so.
            Ok(shot) if shot.height < shot.full => {
                let capped = shot.height + CAPPED_WITHIN >= HEIGHT_MAX;
                self.ui.web.capture.card = Some(Card::Cut { shot, capped });
            }
            Ok(shot) => self.keep_capture(view, shot),
            Err(why) => self.capture_failed(why),
        }
    }

    fn keep_capture(&mut self, view: ViewId, shot: Captured) {
        let Some(sender) = &self.sender else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-capture",
            sender,
            move || (view, keep(&shot)),
            |(view, kept)| Message::CaptureKept(view, kept),
        );
    }

    pub(super) fn capture_kept(&mut self, view: ViewId, kept: &Kept) {
        let back = self.live_window();
        // A closed tab's card is shown where the person is.
        if let Some(window) = self.owner_of(view) {
            self.enter(window);
        }
        match kept {
            Kept::Opened => {}
            Kept::Unopened(folder) => {
                self.ui.web.capture.card = Some(Card::NoSelenita {
                    folder: folder.clone(),
                });
                self.redraw_due = true;
            }
            Kept::NotSaved => self.capture_says(copy::CAPTURE_NOT_SAVED),
        }
        self.enter(back);
    }

    /// A press on the capsule or a card.
    pub(super) fn capture_click(&mut self, click: Click, cx: &mut AppCx<'_>) {
        match click {
            Click::Cancel => self.cancel_capture(),
            Click::Discard => self.ui.web.capture.card = None,
            Click::OpenPart(shot) => {
                self.ui.web.capture.card = None;
                if let Some(view) = self.front_view() {
                    self.keep_capture(view, shot);
                }
            }
            Click::OpenFolder(folder) => {
                self.ui.web.capture.card = None;
                self.open_capture_folder(folder);
            }
        }
        cx.redraw();
    }

    fn open_capture_folder(&self, folder: PathBuf) {
        let Some(sender) = &self.sender else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-capture-folder",
            sender,
            move || {
                let _ = Command::new("xdg-open")
                    .arg(&folder)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            },
            |()| Message::Wake,
        );
    }
}
