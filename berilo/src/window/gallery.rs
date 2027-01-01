//! The window's side of the gallery download (threat model 6.6): asking the page for its images,
//! their thumbnails, and starting what the person's press queued. The rules are `berilo-gallery`'s.

use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use berilo_engine::{EngineEvent, ViewId};
use berilo_gallery::{Choice, Queue, Target};
use berilo_settings::DownloadFolder;
use celestina_app::AppCx;

use super::{Browser, Host, Message};
use crate::guard;
use crate::web::gallery::{Card, Click, Phase, LIST_WITHIN};

/// Past a deadline, so that it has passed when the timer answers.
const SLACK: Duration = Duration::from_millis(50);
/// The tags of the gallery's folder dialog start here; the card's number is the
/// rest, so a late answer reaches no other card.
const TAG: u32 = 0x4741_0000;

/// The folder a download of `to` is written in, `downloads` being the resolved
/// downloads one; a chosen folder that threat model 5.6 refuses is an error,
/// never another folder. Blocking: workers only.
pub(super) fn folder_of(data: &Path, downloads: &Path, to: Option<&Target>) -> io::Result<PathBuf> {
    match to {
        None => Ok(downloads.to_path_buf()),
        Some(Target::Site(site)) => berilo_gallery::destination(downloads, site),
        Some(Target::Chosen(dir)) => {
            let chosen = berilo_downloads::Folder {
                chosen: Some(dir.clone()),
                per_profile: None,
            };
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
            match chosen.resolve(downloads, &home, data)? {
                (dir, false) => Ok(dir),
                (_, true) => Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            }
        }
    }
}

impl<E: Host> Browser<E> {
    fn page_url(&self, view: ViewId) -> Option<String> {
        let tab = self.tabs.tab_of(view)?;
        self.profile.tab(tab).map(|tab| tab.url.clone())
    }

    /// The menu's row: asks the page for its images, or shows the download
    /// already under way.
    pub(super) fn open_gallery(&mut self, view: ViewId) {
        let standard = self.settings.download_folder == DownloadFolder::Standard;
        let card = &mut self.ui.web.gallery;
        if let Some((of, to, queue)) = self.guard.gallery.as_ref().filter(|g| !g.2.finished()) {
            let site = match to {
                Target::Site(site) => site.clone(),
                Target::Chosen(_) => String::new(),
            };
            card.watch(view, site, standard, to, (*of, queue));
            return;
        }
        let Some(url) = self.page_url(view) else {
            return;
        };
        self.ui
            .web
            .gallery
            .search(view, berilo_gallery::folder(&url), standard);
        self.engine.bridge_send(view, None, "gallery-find", "null");
        self.wake_after(LIST_WITHIN + SLACK);
    }

    /// The top document listed its images.
    pub(super) fn gallery_listed(&mut self, view: ViewId, list: &str) {
        let back = self.live_window();
        if !self.owner_of(view).is_some_and(|w| self.enter(w)) {
            return;
        }
        // Nothing of a list nobody waits for is read.
        let url = self
            .page_url(view)
            .filter(|_| self.ui.web.gallery.searching(view));
        if let Some(url) = url {
            let choice = Choice::new(berilo_gallery::parse(list, &url));
            self.ui.web.gallery.listed(view, choice);
            self.redraw_due = true;
        }
        self.enter(back);
    }

    pub(super) fn gallery_thumbnail(
        &mut self,
        view: ViewId,
        id: u32,
        picture: Option<(Vec<u8>, (u32, u32))>,
    ) -> bool {
        let back = self.live_window();
        if !self.owner_of(view).is_some_and(|w| self.enter(w)) {
            return false;
        }
        self.ui.web.gallery.thumbnail_arrived(id, picture);
        self.gallery_pump();
        self.enter(back);
        true
    }

    /// A press on the card that reaches outside it.
    pub(super) fn gallery_click(&mut self, click: Click, cx: &mut AppCx<'_>) {
        match click {
            Click::Close => {
                let running = self.ui.web.gallery.open.as_ref().is_some_and(|c| {
                    matches!(
                        c.phase,
                        Phase::Running {
                            finished: false,
                            ..
                        }
                    )
                });
                // "Cancelar" under way stops it; Esc only closes the card.
                if running {
                    if let Some((_, _, queue)) = &mut self.guard.gallery {
                        for id in queue.cancel() {
                            self.engine.cancel_download(berilo_engine::DownloadId(id));
                        }
                    }
                }
                self.ui.web.gallery.close();
            }
            Click::ChooseFolder => {
                if let Some(serial) = self.ui.web.gallery.serial() {
                    cx.choose_folder(TAG | u32::from(serial));
                }
            }
            Click::OpenFolder => self.open_gallery_folder(),
            Click::Retry => {
                let card = self.ui.web.gallery.open.as_ref().map(|c| c.follows);
                let own = |g: &&mut (ViewId, Target, Queue)| Some(g.0) == card;
                if let Some((_, _, queue)) = self.guard.gallery.as_mut().filter(own) {
                    if let Some(again) = queue.retry() {
                        *queue = again;
                    }
                }
            }
            Click::Download => {
                // One gallery at a time: another window's press keeps its turn.
                if self.guard.gallery.as_ref().is_some_and(|g| !g.2.finished()) {
                    let text = crate::copy::GALLERY_BUSY.to_owned();
                    self.ui.post("circle-alert", text, None);
                } else if let Some(next) = self.ui.web.gallery.press() {
                    self.guard.start_gallery(next, Instant::now());
                }
            }
        }
        self.gallery_pump();
        cx.redraw();
    }

    /// A folder dialog ended; `true`: it was the gallery's. A folder Berilo
    /// never downloads into is not taken, and the person is told.
    pub(super) fn gallery_folder_chosen(&mut self, tag: u32, paths: &[PathBuf]) -> bool {
        if tag & 0xffff_0000 != TAG {
            return false;
        }
        if let Some(dir) = paths.first() {
            if crate::prefs::text::refused_folder(dir) {
                let text = crate::copy::GALLERY_REFUSED.to_owned();
                self.ui.post("circle-alert", text, None);
            } else {
                let serial = (tag & 0xffff) as u16;
                self.ui.web.gallery.chose(serial, dir.clone());
            }
        }
        true
    }

    /// Opens the folder of the gallery download.
    fn open_gallery_folder(&self) {
        let card = self.ui.web.gallery.open.as_ref();
        let (Some(sender), Some(to)) = (&self.sender, card.map(Card::target)) else {
            return;
        };
        let data = self.data.clone();
        let folder = guard::download_folder(&self.settings, &self.profile.name);
        let _ = celestina_app::worker::spawn_worker(
            "berilo-folder",
            sender,
            move || {
                let dir = Self::downloads_dir(&data, &folder)
                    .and_then(|(dir, _)| folder_of(&data, &dir, Some(&to)));
                if let Ok(dir) = dir {
                    let _ = Command::new("xdg-open")
                        .arg(&dir)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status();
                }
            },
            |()| Message::Wake,
        );
    }

    /// A card's page goes to another site, or is gone.
    pub(super) fn gallery_heard(&mut self, event: &EngineEvent) {
        let (view, url) = match event {
            EngineEvent::Url { view, url } => (*view, Some(url)),
            EngineEvent::Closed { view } | EngineEvent::Crashed { view, .. } => (*view, None),
            _ => return,
        };
        let parked = self.parked.iter_mut().map(|p| &mut p.ui);
        for ui in std::iter::once(&mut self.ui).chain(parked) {
            // A card following a queue keeps its folder's name, not its tab's site.
            let card = ui
                .web
                .gallery
                .open
                .as_ref()
                .filter(|c| c.view == view)
                .filter(|c| url.is_none() || !matches!(c.phase, Phase::Running { .. }));
            // A page may rewrite its own address while it is scrolled.
            if card.is_some_and(|c| url.is_none_or(|url| berilo_gallery::folder(url) != c.site)) {
                ui.web.gallery.close();
            }
        }
    }

    /// Asks for the thumbnails of the tiles in and about the grid's view.
    pub(super) fn gallery_thumbnails(&mut self) {
        let Some(view) = self.ui.web.gallery.open.as_ref().map(|c| c.view) else {
            return;
        };
        for (id, url) in self.ui.web.gallery.wanted() {
            self.engine.thumbnail(view, &url, id);
        }
    }

    /// Asks for the thumbnails and starts the downloads that are due; `true`
    /// when the card moved.
    pub(super) fn gallery_pump(&mut self) -> bool {
        let front = self.front_view();
        let mut moved = self.ui.web.gallery.give_up(Instant::now());
        // A card does not stay over another page than its own.
        let stale = self.ui.web.gallery.open.as_ref();
        if stale.is_some_and(|c| Some(c.view) != front) {
            moved |= self.ui.web.gallery.close();
        }
        // A card does not wait for a queue that is gone with its tab.
        let of = self.guard.gallery.as_ref().map(|g| g.0);
        if self
            .ui
            .web
            .gallery
            .waits_on()
            .is_some_and(|v| of != Some(v))
        {
            moved |= self.ui.web.gallery.close();
        }
        self.gallery_thumbnails();
        let now = Instant::now();
        if let Some((view, due)) = self.guard.gallery_due(now) {
            for url in due {
                self.engine.save(view, &url);
            }
        }
        // One timer for the addresses not yet answered.
        let next = self
            .guard
            .gallery
            .as_ref()
            .and_then(|g| g.2.next_deadline());
        if let Some(at) = next.filter(|_| self.gallery_wake.is_none_or(|armed| armed <= now)) {
            let wait = at.saturating_duration_since(now) + SLACK;
            self.gallery_wake = Some(now + wait);
            self.wake_after(wait);
        }
        if let Some((view, _, queue)) = &self.guard.gallery {
            moved |= self.ui.web.gallery.progress(*view, queue);
            for pane in &mut self.parked {
                moved |= pane.ui.web.gallery.progress(*view, queue);
            }
        }
        moved
    }
}
