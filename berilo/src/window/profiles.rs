//! The window's profile: the picker's list of every saved profile, and switching the window to
//! another profile with its own data session, guard, history and packages.

use std::{collections::HashSet, time::Instant};

use berilo_core::{Bookmarks, History, Profile, ProfileId, TabId};

use super::{library_dir, panes::Shelved, Browser, Host, Message};
use crate::{guard::Guard, session_io, ui::profile_menu::ProfileEntry, ui::Effect};

/// A saved profile as the picker needs it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Known {
    pub id: ProfileId,
    pub name: String,
    pub colour: String,
}

impl Known {
    pub(super) fn of(profile: &Profile) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            colour: profile.colour.clone(),
        }
    }
}

impl<E: Host> Browser<E> {
    /// The saved profiles, as the registry read them at start.
    pub fn know_profiles(&mut self, saved: &[Profile]) {
        self.known = saved.iter().map(Known::of).collect();
        self.refresh_profiles();
    }

    /// Gives every window's picker the profiles: the saved ones in file
    /// order, then any loaded one the file lacks; a loaded profile's name
    /// and colour are its model's.
    pub(super) fn refresh_profiles(&mut self) {
        let mut known = self.known.clone();
        for profile in std::iter::once(&self.profile).chain(self.shelved.iter().map(|s| &s.profile))
        {
            match known.iter_mut().find(|k| k.id == profile.id) {
                Some(slot) => *slot = Known::of(profile),
                None => known.push(Known::of(profile)),
            }
        }
        self.known = known;
        let shown: Vec<(Option<celestina_app::WindowId>, ProfileId)> =
            std::iter::once((self.window, self.profile.id.clone()))
                .chain(self.parked.iter().map(|p| (p.window, p.profile.clone())))
                .collect();
        let entries = |window: Option<celestina_app::WindowId>| -> Vec<ProfileEntry> {
            self.known
                .iter()
                .map(|k| ProfileEntry {
                    id: k.id.clone(),
                    name: k.name.clone(),
                    colour: k.colour.clone(),
                    elsewhere: shown.iter().any(|(w, p)| *w != window && *p == k.id),
                })
                .collect()
        };
        let live = entries(self.window);
        let parked: Vec<Vec<ProfileEntry>> =
            self.parked.iter().map(|p| entries(p.window)).collect();
        self.ui.set_profiles(live);
        for (pane, list) in self.parked.iter_mut().zip(parked) {
            pane.ui.set_profiles(list);
        }
    }

    /// The window handled now shows `to`: its views close, its tabs sleep
    /// unless another window shows them, and it takes `to`'s data session,
    /// guard, history and packages. The profile it leaves is saved, and
    /// dropped once no window shows it.
    pub(super) fn switch_to(&mut self, to: ProfileId) -> Vec<Effect> {
        if to == self.profile.id || !berilo_profiles::valid_profile_id(&to.0) {
            return self.ui.adopt_profile(&self.profile);
        }
        let session = match self.engine.data_session(&self.data.join("cef").join(&to.0)) {
            Ok(session) => session,
            Err(error) => {
                eprintln!("berilo: no data session for the profile: {error}");
                return self.ui.adopt_profile(&self.profile);
            }
        };
        let leaving = (self.profile.id.clone(), self.window_entry());
        let elsewhere: HashSet<TabId> = self
            .parked_with(&self.profile.id)
            .flat_map(|p| p.tabs.held())
            .collect();
        let tasks = self.guard.share_stop_all();
        let _ = self.run_tasks(tasks);
        self.tabs.leave(
            &mut self.engine,
            &mut self.profile,
            &elsewhere,
            Some(session),
        );
        self.active = None;
        self.saved = None;
        let loaded = self.shelved.iter().any(|s| s.profile.id == to);
        if loaded {
            self.bring_profile(&to);
        } else {
            let mut shelf = self.fresh_profile(&to);
            self.swap_profile(&mut shelf);
            self.shelved.push(shelf);
        }
        self.drop_unshown(&leaving.0, Some(leaving.1));
        // A profile another window shows shares its library; any other one
        // (a new one included) reads its files as a start does.
        if self.parked.iter().any(|p| p.profile == to) {
            self.share_library();
        } else {
            self.ui
                .set_library(History::default(), Bookmarks::default());
            self.load_profile_files();
        }
        self.apply_settings(self.settings.clone(), false);
        // The downloads panel shows the new profile's guard; a package
        // staged for the profile left is not installed into this one.
        self.sync_downloads();
        self.pkg_pending = None;
        self.refresh_profiles();
        self.ui.adopt_profile(&self.profile)
    }

    /// `id` loaded from the session file (a new empty one when it has none),
    /// with a new guard and no history yet.
    pub(super) fn fresh_profile(&self, id: &ProfileId) -> Shelved {
        let start = session_io::from_session(
            session_io::load(&self.data),
            &id.0,
            Vec::new(),
            crate::copy::DEFAULT_SPACE,
        );
        let mut guard = Guard::new(Instant::now());
        if let Some((_, blocker)) = &self.lists {
            guard.set_blocker(std::sync::Arc::clone(blocker));
        }
        Shelved {
            profile: start.profile,
            guard,
            library: library_dir(&self.data, &id.0),
            visits: None,
        }
    }

    /// Reads the handled profile's history, bookmarks, guard files and
    /// packages, as a start does.
    pub(super) fn load_profile_files(&mut self) {
        if let Some(sender) = self.sender.clone() {
            self.link(&sender);
        }
        self.load_packages();
        if self.library.is_none() {
            let tasks = self
                .guard
                .loaded(crate::guard::Loaded::default(), Instant::now());
            let _ = self.run_tasks(tasks);
        }
    }

    /// The handled window takes the history another window of its profile
    /// already read.
    pub(super) fn share_library(&mut self) {
        let id = &self.profile.id;
        let shared = self
            .parked
            .iter()
            .find(|p| p.profile == *id)
            .map(|p| p.ui.library())
            .map(|(h, b)| (h.clone(), b.clone()));
        if let Some((history, bookmarks)) = shared {
            self.ui.set_library(history, bookmarks);
        }
        if let Some(pane) = self.parked.iter().find(|p| p.profile == *id) {
            self.ui.favicons.share_cache(&pane.ui.favicons);
        }
    }

    /// Drops the loaded profile `id` when no window shows it, after a last
    /// save with `window` as its window entry. The save is on this thread so
    /// a delete that follows can never be undone by it.
    pub(super) fn drop_unshown(&mut self, id: &ProfileId, window: Option<berilo_core::Window>) {
        if self.is_shown(id) {
            return;
        }
        let Some(at) = self.shelved.iter().position(|s| s.profile.id == *id) else {
            return;
        };
        let shelf = self.shelved.swap_remove(at);
        if !self.keep_session {
            return;
        }
        let profile = shelf.profile;
        let _ = match window {
            Some(window) => {
                session_io::save_merged(&self.data, &profile, &window, session_io::ticket())
            }
            None => session_io::update(&self.data, |session| {
                match session.profiles.iter_mut().find(|p| p.id == profile.id) {
                    Some(slot) => *slot = profile,
                    None => session.profiles.push(profile),
                }
            }),
        };
    }

    /// Enters a window that shows `id`; `false` when none does.
    pub(super) fn enter_profile(&mut self, id: &ProfileId) -> bool {
        if self.profile.id == *id {
            return true;
        }
        let window = self
            .parked
            .iter()
            .find(|p| p.profile == *id)
            .map(|p| p.window);
        match window {
            Some(window) => self.enter(window),
            None => false,
        }
    }

    /// The saved and loaded profiles, as models with their ids and names.
    fn all_profiles(&self) -> Vec<Profile> {
        self.known
            .iter()
            .map(|k| Profile::new(k.id.clone(), k.name.clone()))
            .collect()
    }

    /// The ids of the profiles some window shows.
    fn open_profiles(&self) -> Vec<ProfileId> {
        std::iter::once(self.profile.id.clone())
            .chain(self.parked.iter().map(|p| p.profile.clone()))
            .collect()
    }

    /// Creates the profile, writes it to the session file and switches the
    /// handled window to it.
    pub(super) fn create_profile(&mut self, name: &str, colour: &str) -> Vec<Effect> {
        let Ok(profile) = berilo_profiles::registry::new_profile(
            name,
            colour,
            &self.all_profiles(),
            crate::copy::DEFAULT_SPACE,
        ) else {
            return Vec::new();
        };
        let id = profile.id.clone();
        self.ui
            .profile_notice(crate::copy::profile_created(&profile.name));
        self.known.push(Known::of(&profile));
        if self.keep_session {
            let saved = profile.clone();
            let _ = session_io::update(&self.data, |session| {
                if !session.profiles.iter().any(|p| p.id == saved.id) {
                    session.profiles.push(saved);
                }
            });
        }
        let mut shelf = self.fresh_profile(&id);
        shelf.profile = profile;
        self.shelved.push(shelf);
        self.switch_to(id)
    }

    /// Renames and recolours `id` in every window and in the session file.
    pub(super) fn edit_profile(&mut self, id: &ProfileId, name: &str, colour: &str) {
        let others = self.all_profiles();
        let Ok(name) = berilo_profiles::registry::check_name(name, &others, Some(id)) else {
            return;
        };
        for profile in std::iter::once(&mut self.profile)
            .chain(self.shelved.iter_mut().map(|s| &mut s.profile))
            .filter(|p| p.id == *id)
        {
            profile.name.clone_from(&name);
            profile.colour = colour.to_owned();
        }
        if let Some(known) = self.known.iter_mut().find(|k| k.id == *id) {
            known.name.clone_from(&name);
            known.colour = colour.to_owned();
        }
        if self.keep_session {
            if let Some(sender) = self.sender.clone() {
                let (data, id, colour) = (self.data.clone(), id.clone(), colour.to_owned());
                let _ = celestina_app::worker::spawn_worker(
                    "berilo-profile-edit",
                    &sender,
                    move || {
                        let _ = berilo_profiles::registry::edit(&data, &id, &name, &colour);
                    },
                    |()| Message::Wake,
                );
            }
        }
        self.refresh_profiles();
    }

    /// Deletes `id` on a worker when no window shows it; the registry checks
    /// again there.
    pub(super) fn delete_profile(&mut self, id: &ProfileId) {
        let open = self.open_profiles();
        let Some(name) = self
            .known
            .iter()
            .find(|k| k.id == *id)
            .map(|k| k.name.clone())
        else {
            return;
        };
        let Some(sender) = self.sender.clone().filter(|_| !open.contains(id)) else {
            self.ui
                .profile_notice(crate::copy::profile_not_deleted(&name));
            return;
        };
        let (data, target) = (self.data.clone(), id.clone());
        let _ = celestina_app::worker::spawn_worker(
            "berilo-profile-delete",
            &sender,
            move || {
                let done = berilo_profiles::registry::delete(&data, &target, &open);
                if let Err(error) = &done {
                    eprintln!("berilo: the profile was not deleted: {error}");
                }
                (target, name, done.is_ok())
            },
            |(id, name, done)| Message::ProfileDeleted { id, name, done },
        );
    }

    /// The delete worker answered.
    pub(super) fn profile_deleted(&mut self, id: &ProfileId, name: &str, done: bool) {
        if done {
            self.known.retain(|k| k.id != *id);
            self.zoom_memory.remove(id);
            self.pager_memory.remove(id);
            self.show_pagers();
            self.rules.remove(id);
            self.ui.profile_notice(crate::copy::profile_deleted(name));
        } else {
            self.ui
                .profile_notice(crate::copy::profile_not_deleted(name));
        }
        self.refresh_profiles();
    }
}
