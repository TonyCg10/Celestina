//! The data rows in the window: what each asks of the engine, of a worker and of the settings page.

use std::path::PathBuf;

use berilo_data::{
    history::{self, Range},
    sites, Done, Job,
};
use berilo_engine::DataSession;
use celestina_app::AppCx;

use super::{library_dir, now_secs, Browser, Host, Message};
use crate::{
    copy,
    prefs::{ActionId, Settings},
    prefs_ui,
    ui::Effect,
};

/// `App::chosen` tags of the two settings dialogs.
pub(super) const CHOOSE_EXPORT: u32 = 0x4441_5431;
pub(super) const CHOOSE_IMPORT: u32 = 0x4441_5432;

impl<E: Host> Browser<E> {
    /// Days of history to keep when a file is read.
    pub(super) fn retention(&self) -> Option<u64> {
        history::retention(self.settings.history, self.retention_unread)
    }

    fn data_job(&self, job: Job) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-data",
            sender,
            move || Box::new(berilo_data::run(job)),
            Message::Data,
        );
    }

    fn notice(&mut self, text: &str) {
        self.ui.post("circle-alert", text.to_owned(), None);
    }

    /// The person chose a shorter retention: what is past it goes now.
    pub(super) fn prune_history(&mut self, days: u64) {
        self.retention_unread = false;
        let now = now_secs();
        let cutoff = history::cutoff(now, days);
        self.ui.forget_older(cutoff);
        self.parked
            .iter_mut()
            .for_each(|p| p.ui.forget_older(cutoff));
        let mut pruned = Vec::new();
        for (profile, memory) in &mut self.zoom_memory {
            if memory.prune(cutoff) {
                pruned.push(profile.clone());
            }
        }
        pruned.iter().for_each(|p| self.save_zoom_memory(p));
        let mut pruned = Vec::new();
        for (profile, memory) in &mut self.pager_memory {
            if memory.prune(cutoff) {
                pruned.push(profile.clone());
            }
        }
        pruned.iter().for_each(|p| self.save_pager_memory(p));
        self.show_pagers();
        self.data_job(Job::Prune {
            data: self.data.clone(),
            now,
            days,
        });
    }

    fn session(&mut self) -> Option<DataSession> {
        let dir = self.data.join("cef").join(&self.profile.id.0);
        self.engine.data_session(&dir).ok()
    }

    /// The profile's sites with cookies, for the row's note and its sheet.
    /// `false` when they could not be read.
    pub(super) fn read_sites(&mut self) -> bool {
        let session = self.session();
        let read = session.and_then(|session| sites::listed(&mut self.engine, &session));
        let ok = read.is_some();
        self.ui.data_shown().sites = read;
        if !ok {
            self.notice(copy::SITES_UNREAD);
        }
        ok
    }

    /// Deletes one site's cookies and storage; whether all of it went.
    pub(super) fn clear_site(&mut self, name: &str) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let open = self.profile.spaces.iter().flat_map(|s| &s.tabs);
        let open = open.chain(&self.profile.pinned).map(|t| t.url.as_str());
        let visited = self.ui.library().0.entries().iter().map(|e| e.url.as_str());
        let cleared = sites::clear(&mut self.engine, &session, name, visited.chain(open));
        if !cleared {
            self.notice(copy::SITE_FAILED);
        }
        self.read_sites();
        cleared
    }

    /// A button of the history, import or factory sheet.
    pub(super) fn data_extra(&mut self, action: ActionId, i: usize) -> Vec<Effect> {
        self.ui.close_data();
        match action {
            ActionId::ClearHistory => {
                let dir = library_dir(&self.data, &self.profile.id.0);
                if let (Some(dir), Some(range)) = (dir, Range::ALL.get(i)) {
                    self.data_job(Job::ClearHistory {
                        profile: self.profile.id.clone(),
                        dir,
                        range: *range,
                        now: now_secs(),
                    });
                }
                Vec::new()
            }
            ActionId::Import => match self.incoming.take() {
                Some(values) => self.take_settings(*values),
                None => Vec::new(),
            },
            _ => self.take_settings(Settings::default()),
        }
    }

    fn take_settings(&mut self, values: Settings) -> Vec<Effect> {
        // The profile's flag from before the file kept it must not undo the
        // choice at the next start.
        self.profile.settings.hide_home_sites = false;
        for shelf in &mut self.shelved {
            shelf.profile.settings.hide_home_sites = false;
        }
        self.ui.adopt_settings(values)
    }

    /// A dialog answered for export or import.
    pub(super) fn data_chosen(&mut self, tag: u32, paths: Vec<PathBuf>) {
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        match tag {
            CHOOSE_EXPORT => self.data_job(Job::Export {
                path,
                settings: Box::new(self.settings.clone()),
            }),
            CHOOSE_IMPORT => {
                self.import_window = self.window;
                self.data_job(Job::Import { path });
            }
            _ => {}
        }
    }

    pub(super) fn data_done(&mut self, done: Done, cx: &mut AppCx<'_>) {
        let mut effects = Vec::new();
        match done {
            Done::HistoryCleared {
                profile,
                since,
                left,
                icons,
            } => {
                if self.profile.id == profile {
                    self.ui.forget_history(since, (*left).clone());
                    self.last_visit.clear();
                }
                for pane in self.parked.iter_mut().filter(|p| p.profile == profile) {
                    pane.ui.forget_history(since, (*left).clone());
                }
                // Saved again: a save made meanwhile may have put back what
                // the worker removed.
                let memory = self.zoom_memory.get_mut(&profile);
                if memory.is_some_and(|m| m.forget_since(since)) {
                    self.save_zoom_memory(&profile);
                }
                let memory = self.pager_memory.get_mut(&profile);
                if memory.is_some_and(|m| m.forget_since(since)) {
                    self.save_pager_memory(&profile);
                    self.show_pagers();
                }
                self.notice(if icons {
                    copy::HISTORY_CLEARED
                } else {
                    copy::ICONS_STAY
                });
            }
            Done::HistoryFailed => self.notice(copy::HISTORY_FAILED),
            Done::Pruned => {}
            Done::Exported(true) => self.notice(copy::EXPORTED),
            Done::Exported(false) => self.notice(copy::EXPORT_FAILED),
            Done::Imported(None) => self.notice(copy::IMPORT_REFUSED),
            Done::Imported(Some(loaded)) => effects = self.show_import(*loaded),
        }
        self.apply(effects, cx);
        cx.redraw();
    }

    /// The sheet of a read copy, in the window whose settings asked.
    fn show_import(&mut self, loaded: crate::prefs::Loaded) -> Vec<Effect> {
        let asked = self.import_window.take();
        if !self.enter(asked) || self.ui.settings_page().is_none() {
            for window in self.windows() {
                if self.enter(window) && self.ui.settings_page().is_some() {
                    break;
                }
            }
        }
        let mut next = loaded.settings;
        next.keep_texts_of(&self.settings);
        self.ui.data_shown().import = prefs_ui::import_rows(
            &self.settings,
            &next,
            loaded.bad.len(),
            &copy::SETTINGS_TEXTS,
            &copy::DATA_WORDS,
        );
        self.incoming = Some(Box::new(next));
        self.ui.open_data(ActionId::Import)
    }
}
