//! The portal file chooser: each request opens a second window of this
//! process ([`window::Picker`]); [`Pickers`] keeps them, the view choice each
//! requesting app last made, and the window asks the host is to carry out.

pub mod rows;
pub mod service;
pub mod window;

#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, VecDeque},
    fmt,
    path::{Path, PathBuf},
    time::Instant,
};

use celestina_app::{
    controls::ImageHandle,
    worker::{run_worker, Posts},
    ImageCx, SecondWindowSpec, TickCx, WindowId, WindowInput,
};
use siderita_core::ScanResult;
use siderita_parts::{folder::TabId, message::Message, pick::Request};

use self::window::{Fx, Picker, MIN_SIZE, OPEN_SIZE};
use crate::{
    copy, recent,
    scan::Scans,
    search::SearchOutcome,
    settings, trash,
    watch::{Notify, Watches},
    window::side::SideData,
    window::views::{Entry, ViewMode},
};

/// What the pickers read and watch with: their own scans and watches (a
/// picker's tab ids never meet the main window's), the sources of the Trash
/// and Recientes, and the loop's posts. Without a loop (tests) a job runs at
/// once and its message waits in `inbox`.
pub struct Io {
    pub scans: Scans,
    pub watches: Watches,
    posts: Posts<Message>,
    pub inbox: VecDeque<Message>,
    pub trash: trash::Source,
    pub recent: recent::Source,
    pub offset: i64,
}

impl fmt::Debug for Io {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Io")
            .field("inbox", &self.inbox.len())
            .finish()
    }
}

impl Io {
    /// Scans and jobs run inline, answers pumped by the caller.
    pub fn inline() -> Io {
        Io {
            scans: Scans::inline(),
            watches: Watches::default(),
            posts: Posts::new(),
            inbox: VecDeque::new(),
            trash: trash::system_source(),
            recent: recent::system_source(),
            offset: 0,
        }
    }

    /// Scans and jobs on workers that post to the loop.
    pub fn live(posts: Posts<Message>) -> Io {
        Io {
            scans: Scans::workers(posts.clone()),
            posts,
            ..Io::inline()
        }
    }

    /// Starts the inotify watch, answering through the loop.
    pub fn watch(&mut self) {
        if let Some(delivery) = self.posts.delivery() {
            match Notify::new(move |folder| delivery(Message::PickChanged(folder))) {
                Some(backend) => self.watches.set_backend(Box::new(backend)),
                None => eprintln!("siderita-rust: no folder watch, pickers do not refresh"),
            }
        }
    }

    /// Runs `work` on a worker and posts `wrap` of its result; inline when no
    /// loop runs.
    pub fn spawn<T: Send + 'static>(
        &mut self,
        name: &str,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: impl FnOnce(T) -> Message + Send + 'static,
    ) {
        match self.posts.delivery() {
            Some(delivery) => {
                let started = run_worker(name, work, wrap, move |message| {
                    let _ = delivery(message);
                });
                if let Err(error) = started {
                    eprintln!("siderita-rust: {name}: {error}");
                }
            }
            None => self.inbox.push_back(wrap(work())),
        }
    }
}

/// A picker's folder scans are told apart from the tabs' by this base.
const TAB_BASE: TabId = 1 << 40;

/// What the host must do for the pickers, in order.
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// Open the window; the parent is the portal's `parent_window` word.
    Open {
        token: String,
        spec: SecondWindowSpec,
        parent: Option<String>,
    },
    Close(String),
}

#[derive(Debug)]
pub struct Pickers {
    open: Vec<Picker>,
    asks: Vec<Ask>,
    bound: Vec<(String, WindowId)>,
    views: HashMap<String, ViewMode>,
    next_tab: TabId,
    pub io: Io,
    synced: Option<SideData>,
    released: Vec<ImageHandle>,
}

impl Default for Pickers {
    fn default() -> Pickers {
        Pickers {
            open: Vec::new(),
            asks: Vec::new(),
            bound: Vec::new(),
            views: HashMap::new(),
            next_tab: 0,
            io: Io::inline(),
            synced: None,
            released: Vec::new(),
        }
    }
}

impl Pickers {
    /// The view choices the settings hold.
    pub fn load_views(&mut self, stored: &[(String, String)]) {
        self.views = stored
            .iter()
            .map(|(app, mode)| {
                let mode = if mode == "grid" {
                    ViewMode::Grid
                } else {
                    ViewMode::List
                };
                (app.clone(), mode)
            })
            .collect();
    }

    pub fn view_of(&self, app_id: &str) -> ViewMode {
        self.views.get(app_id).copied().unwrap_or(ViewMode::List)
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn owns(&self, tab: TabId) -> bool {
        tab >= TAB_BASE && self.open.iter().any(|p| p.tab == tab)
    }

    /// A request arrived: its window opens and its first folder is read.
    pub fn request(
        &mut self,
        request: Request,
        side: SideData,
        home: &Path,
        show_hidden: bool,
        now: Instant,
    ) {
        self.next_tab += 1;
        let title = if !request.title.is_empty() {
            request.title.clone()
        } else if request.mode == siderita_parts::pick::Mode::Open {
            copy::PICK_TITLE_OPEN.to_owned()
        } else {
            copy::PICK_TITLE_SAVE.to_owned()
        };
        let parent = request
            .parent_window
            .strip_prefix("wayland:")
            .filter(|handle| !handle.is_empty())
            .map(|_| request.parent_window.clone());
        let token = request.token.clone();
        let mode = self.view_of(&request.app_id);
        let mut picker = Picker::new(
            request,
            TAB_BASE + self.next_tab,
            home.to_path_buf(),
            side,
            mode,
            show_hidden,
        );
        if let Some(delivery) = self.io.posts.delivery() {
            let delivery = std::sync::Mutex::new(delivery);
            picker.set_wake(move || {
                if let Ok(delivery) = delivery.lock() {
                    let _ = delivery(Message::PicturesReady);
                }
            });
        }
        picker.start(&mut self.io, now);
        self.open.push(picker);
        self.asks.push(Ask::Open {
            token,
            spec: SecondWindowSpec {
                title,
                size: OPEN_SIZE,
                min_size: Some(MIN_SIZE),
                input: WindowInput::Controls,
            },
            parent,
        });
    }

    /// The portal withdrew the request `token`: its window goes, unanswered.
    pub fn withdraw(&mut self, token: &str) {
        let Some(at) = self.open.iter().position(|p| p.request.token == token) else {
            return;
        };
        let picker = self.open.remove(at);
        self.retire(picker);
        self.asks.push(Ask::Close(token.to_owned()));
    }

    /// A picker is done: cancelled if it was not answered; its scans, watch
    /// and pictures let go.
    fn retire(&mut self, mut picker: Picker) {
        picker.request.answer.send(None);
        picker.cancel_work();
        self.io.scans.close(picker.tab);
        self.io.watches.release(picker.tab);
        self.released.extend(picker.drain_pictures());
    }

    pub fn scanned(&mut self, tab: TabId, result: ScanResult, now: Instant) {
        let mut io = std::mem::replace(&mut self.io, Io::inline());
        if let Some(picker) = self.open.iter_mut().find(|p| p.tab == tab) {
            picker.scanned(result, &mut io, now);
        }
        self.io = io;
    }

    /// The Trash or Recientes of picker `token` was read.
    pub fn listed(&mut self, token: &str, generation: u64, read: Result<Vec<Entry>, String>) {
        if let Some(picker) = self.open.iter_mut().find(|p| p.request.token == token) {
            picker.listed_arrived(generation, read);
        }
    }

    pub fn searched(&mut self, token: &str, generation: u64, outcome: &SearchOutcome) {
        if let Some(picker) = self.open.iter_mut().find(|p| p.request.token == token) {
            picker.searched(generation, outcome);
        }
    }

    /// A watched folder changed (`None`: events were lost, every one is read
    /// again).
    pub fn changed(&mut self, folder: Option<PathBuf>, now: Instant) {
        let (folders, degraded) = match folder {
            Some(folder) => (vec![folder], false),
            None => (self.io.watches.folders(), true),
        };
        let mut io = std::mem::replace(&mut self.io, Io::inline());
        for folder in folders {
            for tab in io.watches.listeners(&folder) {
                if let Some(picker) = self.open.iter_mut().find(|p| p.tab == tab) {
                    picker.changed(&folder, degraded, &mut io, now);
                }
            }
        }
        self.io = io;
    }

    /// The window's panel is `side`: every picker takes it.
    pub fn sync_side(&mut self, side: &SideData, now: Instant) {
        if self.synced.as_ref() == Some(side) {
            return;
        }
        self.synced = Some(side.clone());
        let mut io = std::mem::replace(&mut self.io, Io::inline());
        for picker in &mut self.open {
            picker.set_side(side.clone(), &mut io, now);
        }
        self.io = io;
    }

    /// The messages that jobs run inline left (tests, no loop).
    pub fn take_inbox(&mut self) -> Vec<Message> {
        self.io.inbox.drain(..).collect()
    }

    /// The pictures of every picker for this frame, and the handles of
    /// closed ones.
    pub fn images(&mut self, cx: &mut ImageCx<'_>) {
        for handle in self.released.drain(..) {
            cx.release(handle);
        }
        for picker in &mut self.open {
            picker.images(cx);
        }
    }

    /// The frame of picker window `id`.
    pub fn tick(&mut self, id: WindowId, cx: &mut TickCx<'_>) {
        let Some(picker) = self.open.iter_mut().find(|p| p.window == Some(id)) else {
            return;
        };
        picker.tick(cx, &mut self.io);
    }

    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// The host opened the window of `token`.
    pub fn bound(&mut self, token: &str, id: WindowId) {
        if let Some(picker) = self.open.iter_mut().find(|p| p.request.token == token) {
            picker.window = Some(id);
        }
        self.bound.push((token.to_owned(), id));
    }

    /// The window of `token` is to be closed by the host: its id.
    pub fn unbind(&mut self, token: &str) -> Option<WindowId> {
        let at = self.bound.iter().position(|(t, _)| t == token)?;
        Some(self.bound.remove(at).1)
    }

    pub fn get(&self, id: WindowId) -> Option<&Picker> {
        self.open.iter().find(|p| p.window == Some(id))
    }

    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut Picker> {
        self.open.iter_mut().find(|p| p.window == Some(id))
    }

    /// Answers an event of window `id`; a picker that answered closes.
    pub fn event(
        &mut self,
        id: WindowId,
        f: impl FnOnce(&mut Picker, &mut Io) -> Fx,
    ) -> Option<Fx> {
        let mut io = std::mem::replace(&mut self.io, Io::inline());
        let fx = self.get_mut(id).map(|picker| f(picker, &mut io));
        self.io = io;
        let fx = fx?;
        let picker = self.get_mut(id)?;
        let (app, mode, token) = (
            picker.request.app_id.clone(),
            picker.mode,
            picker.request.token.clone(),
        );
        if fx.view_changed {
            self.views.insert(app, mode);
        }
        if fx.closes {
            if let Some(at) = self.open.iter().position(|p| p.request.token == token) {
                let picker = self.open.remove(at);
                self.retire(picker);
            }
            self.asks.push(Ask::Close(token));
        }
        Some(fx)
    }

    /// The window `id` is gone (closed by the person, or never made): its
    /// request is cancelled if it was still open.
    pub fn closed(&mut self, id: WindowId) {
        self.bound.retain(|(_, bound)| *bound != id);
        if let Some(at) = self.open.iter().position(|p| p.window == Some(id)) {
            let picker = self.open.remove(at);
            self.retire(picker);
        }
    }

    /// The choice of `app_id`, to write into the settings of `dir`.
    pub fn remember(&self, dir: &Path, app_id: &str) {
        let Some(mode) = self.views.get(app_id) else {
            return;
        };
        let mode = if *mode == ViewMode::Grid {
            "grid"
        } else {
            "list"
        };
        let file = settings::file_in(dir);
        let mut stored = settings::load_from(&file);
        stored.picker_views.retain(|(app, _)| app != app_id);
        stored
            .picker_views
            .push((app_id.to_owned(), mode.to_owned()));
        if let Err(error) = settings::save_to(&file, &stored) {
            eprintln!("siderita-rust: the picker's view was not saved: {error}");
        }
    }
}
