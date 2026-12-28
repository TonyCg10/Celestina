//! The app's part of the Island's file tray (CEL-D-050): what is dropped on
//! it, what is dragged out of it, and its buttons: send to the phone, scan
//! with Calisto, empty.

use std::path::PathBuf;

use celestina_core::file_uri;
use celestina_paint::{glyph_rgba, Role};
use celestina_shell::{
    notifications::{Incoming, Urgency},
    phone::PhoneState,
};
use celestina_tokens::generated::icon;
use celestina_wayland::{DragIcon, InputEvent, RuntimeCtl, SurfaceCtl, SurfaceId};

use super::App;
use crate::{
    copy,
    island::live::{
        drag::Dragged,
        files::{Files, OwnDrag, URI_LIST},
        slot::Slot,
    },
    message::Message,
    providers::{
        calisto::{Asked, ScanQueue},
        file_look::{look, picture_all, Errand, FilesEvent, Found},
        magnetita::PhoneRequest,
        notifications::NotificationsCommand,
    },
};

/// The most looks at once: one at a mount that does not answer never ends.
const MAX_LOOKS: usize = 4;

/// The tray and what goes on with its files.
#[derive(Debug, Default)]
pub(super) struct Tray {
    pub(super) files: Files,
    pub(super) own: OwnDrag,
    pub(super) scans: ScanQueue,
    /// How many looks have not answered.
    looks: usize,
    /// A thread makes thumbnails.
    picturing: bool,
    /// Its card was open on some Island at the last frame.
    open: bool,
}

/// The notice of a drop of which `left_out` files did not fit.
fn full_notice(left_out: usize) -> Incoming {
    Incoming {
        app_name: copy::FILES_NOTICE_APP.to_owned(),
        summary: copy::FILES_FULL_TITLE.to_owned(),
        body: copy::files_left_out(left_out),
        urgency: Urgency::Normal,
        expire_timeout: -1,
        ..Incoming::default()
    }
}

impl App {
    /// What the Islands take when something is dropped on them.
    pub(super) fn drop_type(&self) -> Option<&'static str> {
        (!self.session_locked && self.settings.current().island.drop_enabled).then_some(URI_LIST)
    }

    /// Tells every Island's surface [`App::drop_type`]: one that is locked may
    /// get no frame.
    pub(super) fn tell_drop_types(&self, ctl: &mut RuntimeCtl<'_>) {
        for slot in self.islands.iter() {
            if let Some(mut surface) = ctl.surface(slot.surface) {
                surface.set_drop_mime(self.drop_type());
            }
        }
    }

    /// The events of a drag over an Island and of one from it; whether `ev`
    /// was one.
    pub(super) fn drop_input(&mut self, ev: &InputEvent, ctl: &mut SurfaceCtl<'_>) -> bool {
        let Some(redraw) = self.drop_event(ev, ctl.id()) else {
            return false;
        };
        if redraw {
            ctl.request_redraw();
        }
        true
    }

    /// [`App::drop_input`] on the Island of `surface`: `None` when `ev` is
    /// none of those, else whether that Island owes a frame.
    fn drop_event(&mut self, ev: &InputEvent, surface: SurfaceId) -> Option<bool> {
        let shown = match *ev {
            InputEvent::DropMotion { x, y, .. } => {
                if self.file_tray.own.moved() {
                    self.slot_at(surface, x, y)
                } else {
                    Slot::Closed
                }
            }
            InputEvent::PointerPress { .. } => {
                self.file_tray.own.pressed();
                return None;
            }
            InputEvent::DropLeave => Slot::Closed,
            InputEvent::Dropped {
                x, y, ref bytes, ..
            } => {
                if self.file_tray.own.dropped() && self.slot_at(surface, x, y) == Slot::Lit {
                    self.keep_files(bytes);
                }
                Slot::Closed
            }
            // Dropped or not, the tray keeps its files until it is emptied.
            InputEvent::DragEnded { .. } => {
                self.file_tray.own.ended(surface);
                return Some(false);
            }
            _ => return None,
        };
        let island = self.islands.get_mut(surface);
        Some(island.is_some_and(|island| island.set_drop_slot(shown)))
    }

    /// How a drag at (`x`, `y`) leaves the slot of the Island of `surface`.
    fn slot_at(&mut self, surface: SurfaceId, x: f32, y: f32) -> Slot {
        if self.drop_type().is_none() {
            return Slot::Closed;
        }
        let reach = self.settings.current().island.drop_reach as f32;
        let area = self.islands.get_mut(surface).and_then(|i| i.drop_area());
        match area {
            Some(area) if area.contains(x, y) => Slot::Lit,
            Some(area) => {
                let dx = (area.x - x).max(x - (area.x + area.w)).max(0.0);
                let dy = (area.y - y).max(y - (area.y + area.h)).max(0.0);
                if dx.hypot(dy) <= reach {
                    Slot::Open
                } else {
                    Slot::Closed
                }
            }
            None => Slot::Closed,
        }
    }

    /// Keeps the files a drop names.
    fn keep_files(&mut self, bytes: &[u8]) {
        let max = self.settings.current().island.files_max as usize;
        let kept = self.file_tray.files.keep(bytes, max);
        tracing::info!(
            named = kept.look.len(),
            left_out = kept.left_out,
            "files: a drop on the Island"
        );
        if kept.left_out > 0 {
            let post = NotificationsCommand::Post(Box::new(full_notice(kept.left_out)));
            if !self.notifications.send(post) {
                tracing::info!("files: another program holds the notices; nothing says it");
            }
        }
        if !kept.look.is_empty() {
            self.look_at(kept.look, None);
            self.post(Message::LiveDue);
        }
    }

    /// Looks at every file of the tray again, for `errand` when there is one.
    pub(super) fn look_at_files(&mut self, errand: Option<Errand>) {
        self.look_at(self.file_tray.files.to_look(), errand);
    }

    fn look_at(&mut self, files: Vec<(u64, PathBuf)>, errand: Option<Errand>) {
        if files.is_empty() {
            return;
        }
        let Some(sender) = self.sender.get() else {
            return;
        };
        if self.file_tray.looks >= MAX_LOOKS {
            tracing::warn!(
                ?errand,
                "files: too many looks do not answer; not looked at"
            );
            return;
        }
        if look(files, errand, sender.clone()) {
            self.file_tray.looks += 1;
        }
    }

    /// The files are looked at again when the card opens on some Island.
    pub(super) fn watch_files_card(&mut self) {
        let open = self.islands.iter().any(|slot| slot.island.files_open());
        if open && !std::mem::replace(&mut self.file_tray.open, open) {
            self.look_at_files(None);
        }
        self.file_tray.open = open;
    }

    /// Takes in what a look saw.
    pub(super) fn files_event(&mut self, event: FilesEvent, ctl: &mut RuntimeCtl<'_>) {
        match event {
            FilesEvent::Found { found, errand } => {
                self.file_tray.looks = self.file_tray.looks.saturating_sub(1);
                self.files_found(&found, errand);
            }
            FilesEvent::Thumb(id, thumb) => {
                let Some(file) = self.file_tray.files.get_mut(id) else {
                    return;
                };
                let Some(Ok(mut painter)) = self.painter.as_ref().map(|p| p.try_borrow_mut())
                else {
                    tracing::debug!("files: no painter at hand; a file keeps its glyph");
                    return;
                };
                let size = (thumb.width(), thumb.height());
                match painter.upload_rgba(thumb.rgba(), size.0, size.1) {
                    Ok(pixmap) => file.thumb = Some((pixmap, size)),
                    Err(err) => tracing::warn!(%err, "files: a thumbnail is not uploaded"),
                }
            }
            FilesEvent::Pictured => {
                self.file_tray.picturing = false;
                self.picture_files();
            }
        }
        self.read_live();
        self.redraw_all(ctl);
    }

    fn files_found(&mut self, found: &[Found], errand: Option<Errand>) {
        for one in found {
            if let Some(file) = self.file_tray.files.get_mut(one.id) {
                file.gone = one.gone;
                file.folder = one.folder;
            }
        }
        self.picture_files();
        let ids: Vec<u64> = found.iter().map(|one| one.id).collect();
        match errand {
            None => {}
            Some(Errand::ToPhone(device_id)) => {
                let files = self.file_tray.files.here(&ids, false);
                let uris: Vec<String> = files.into_iter().filter_map(file_uri::from_path).collect();
                if uris.is_empty() {
                    tracing::info!("files: none of them is there to be sent");
                    return;
                }
                let count = uris.len();
                let request = PhoneRequest::SendFiles { device_id, uris };
                match self.phone.get().map(|phone| phone.request(request)) {
                    Some(Ok(())) => tracing::info!(count, "files: asked Magnetita"),
                    Some(Err(why)) => tracing::info!("files: nothing was sent: {why}"),
                    None => tracing::info!("files: no phone duty; nothing was sent"),
                }
            }
            Some(Errand::Analyze) => {
                let files = self.file_tray.files.here(&ids, true);
                self.file_tray
                    .scans
                    .add(files.into_iter().map(PathBuf::from));
                self.next_scan();
            }
        }
    }

    /// Makes the thumbnails nobody has asked for, one batch at a time.
    fn picture_files(&mut self) {
        let Some(sender) = self.sender.get().filter(|_| !self.file_tray.picturing) else {
            return;
        };
        let files = self.file_tray.files.to_picture();
        if !files.is_empty() {
            self.file_tray.picturing = picture_all(files, sender.clone());
        }
    }

    /// Sends the files to the phone that is connected, after a look at them.
    pub(super) fn files_to_phone(&mut self) {
        let PhoneState::Present(phone) = &self.phone_state else {
            tracing::info!("files: no phone is connected; nothing was sent");
            return;
        };
        let errand = Errand::ToPhone(phone.id.clone());
        self.look_at_files(Some(errand));
    }

    /// Lets go of every file.
    pub(super) fn empty_files(&mut self) {
        // A look at a dead mount never answers: emptying starts over.
        self.file_tray.looks = 0;
        self.file_tray.picturing = false;
        let freed = self.file_tray.files.empty();
        self.dead_textures.extend(freed);
        self.free_dead_textures();
        self.post(Message::LiveDue);
    }

    /// Asks for the next scan of the queue, if the engine is free.
    pub(super) fn next_scan(&mut self) {
        let Some(calisto) = self.calisto.get() else {
            return;
        };
        if let Some(path) = self.file_tray.scans.next(calisto.busy()) {
            calisto.launch(path);
        }
    }

    /// The engine answered for the scan of `path`.
    pub(super) fn scan_asked(&mut self, path: PathBuf, asked: Asked, ctl: &mut RuntimeCtl<'_>) {
        if self.file_tray.scans.answered(path, asked) {
            if let Some(calisto) = self.calisto.get() {
                calisto.stop_scan();
            }
        }
        self.next_scan();
        self.refresh_live(ctl);
    }

    /// Starts the drag of `what` from the press of `serial`.
    pub(super) fn drag_out(&mut self, what: Dragged, serial: u32, ctl: &mut SurfaceCtl<'_>) {
        let id = match what {
            Dragged::File(id) => Some(id),
            Dragged::Files => None,
        };
        let Some((bytes, glyph)) = self
            .file_tray
            .files
            .offer(id)
            .filter(|_| !self.session_locked)
        else {
            return;
        };
        let side = icon::LG as u32;
        let ink = self.theme().color(Role::Accent);
        let icon = glyph_rgba(glyph, side, (ink.0, ink.1, ink.2)).map(|rgba| DragIcon {
            rgba,
            size: (side, side),
            opacity: 1.0,
        });
        self.file_tray.own.started(ctl.id());
        ctl.start_drag(serial, URI_LIST, bytes, icon);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use celestina_paint::TextSystem;
    use celestina_settings::shell_file::Settings;
    use celestina_shell::live::Kind;
    use celestina_wayland::{DropAction, OutputId};

    use super::*;
    use crate::{app::Appearance, island::Island, providers::settings::ShellSettings};

    const HERE: SurfaceId = SurfaceId(1);

    fn app() -> App {
        let mut app = App::new(
            TextSystem::new(&celestina_paint::default_font_dirs()).expect("the checkout's fonts"),
            Appearance::default(),
            ShellSettings::load_from(None),
            Rc::default(),
            Rc::default(),
            Rc::default(),
            false,
        );
        let mut island = Island::new("DP-1", (1920.0, 560.0));
        island.set_line(200.0);
        app.islands.add(OutputId(1), HERE, island);
        app
    }

    fn over(app: &mut App) -> Option<bool> {
        let ev = InputEvent::DropMotion {
            x: 960.0,
            y: 20.0,
            action: Some(DropAction::Copy),
        };
        app.drop_event(&ev, HERE)
    }

    fn dropped(app: &mut App, bytes: &[u8]) -> usize {
        app.drop_event(&InputEvent::DropLeave, HERE);
        let ev = InputEvent::Dropped {
            x: 960.0,
            y: 20.0,
            bytes: bytes.to_vec(),
            action: DropAction::Copy,
        };
        app.drop_event(&ev, HERE);
        app.file_tray.files.list().len()
    }

    #[test]
    fn files_dropped_on_the_island_become_an_activity_until_emptied() {
        let mut app = app();
        assert_eq!(over(&mut app), Some(true), "the slot lights");
        assert_eq!(over(&mut app), Some(false));
        assert_eq!(dropped(&mut app, b"file:///n/a\nfile:///n/b\n"), 2);
        assert!(app.read_live());
        let tray = app.live.first().expect("an activity");
        assert_eq!(
            (tray.kind, tray.title.as_str()),
            (Kind::Files, "2 archivos")
        );
        assert!(tray.no_phone && tray.no_scan);
        app.empty_files();
        assert!(app.read_live() && app.live.is_empty());
        let press = InputEvent::PointerLeave;
        assert_eq!(app.drop_event(&press, HERE), None);
    }

    #[test]
    fn a_locked_session_takes_no_drop() {
        let mut app = app();
        assert_eq!(app.drop_type(), Some(URI_LIST));
        app.session_locked = true;
        assert_eq!(app.drop_type(), None);
        assert_eq!(over(&mut app), Some(false));
        // Its bytes were on their way when it locked.
        assert_eq!(dropped(&mut app, b"file:///n/a\n"), 0);
        app.session_locked = false;
        let mut settings = Settings::default();
        settings.island.drop_enabled = false;
        app.settings.adopt(settings);
        assert_eq!(app.drop_type(), None);
        assert_eq!(dropped(&mut app, b"file:///n/a\n"), 0);
    }

    #[test]
    fn files_dragged_from_the_tray_are_not_dropped_on_it() {
        let mut app = app();
        app.file_tray.own.started(HERE);
        assert_eq!(over(&mut app), Some(false), "no slot opens");
        let ended = InputEvent::DragEnded {
            dropped: true,
            action: Some(DropAction::Copy),
        };
        assert_eq!(app.drop_event(&ended, HERE), Some(false));
        assert_eq!(dropped(&mut app, b"file:///n/a\n"), 0);
        assert_eq!(over(&mut app), Some(true), "the next drag is another's");
        assert_eq!(dropped(&mut app, b"file:///n/a\n"), 1);
    }

    #[test]
    fn a_look_marks_what_is_gone() {
        let mut app = app();
        dropped(&mut app, b"file:///n/a\nfile:///n/b\n");
        let found = app
            .file_tray
            .files
            .to_look()
            .into_iter()
            .map(|(id, _)| Found {
                id,
                gone: id == 1,
                folder: false,
            });
        let found: Vec<Found> = found.collect();
        app.files_found(&found, Some(Errand::Analyze));
        assert!(app.file_tray.files.list()[0].gone && !app.file_tray.files.list()[1].gone);
        assert_eq!(app.file_tray.scans.next(false), Some(PathBuf::from("/n/b")));
        assert_eq!(app.file_tray.scans.next(false), None);
    }
}
