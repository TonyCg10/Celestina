//! The window: the side list, the top bar and the content (gallery and music
//! list) over the library's state; what a click, a key or a worker's answer
//! asks of it; the stage (viewer and player) over it, the window's one player
//! slot shared with the gallery's glance; the item menu, the batch bar, the
//! dialogs and the drop over the window. The edit and trim pages hang from
//! here.

use std::{
    cell::Cell,
    collections::VecDeque,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use celestina_app::{
    controls::ImageHandle,
    list::Rows,
    nav,
    worker::{Delivery, Posts},
    App, AppCx, ImageCx, Key, MenuItem, MenuItemKind, Notice, NoticeKind, Shortcut, TickCx,
    UiEvent, VideoCx, View, ViewCx, WindowOptions, DROP_URI_LIST,
};
use celestina_app_kit::window::{SecondWindowSpec, WindowId};
use celestina_app_pieces::{self as pieces, search_shortcut, Frame};
use celestina_media::{
    media_cell::{cell_pointer, check_key, CellEvent, GlanceLook},
    transport::{seek_hover, streams_key},
};
use celestina_paint::IconThemes;
use celestina_tokens::{Density, Metrics, Roundness};
use celestina_ui::PointerPhase;
use celestina_ui::{view, ListKey};
use celestina_video::Player;
use fluorita_core::SourceId;
use fluorita_core::{MediaKind, PlaybackState};
use fluorita_engine::{Client, MpvEngine};

use crate::{
    activation,
    batch::{self, Batch, BatchPost, Control, Tools},
    copy,
    dialogs::{self, Dialog, DialogPost, Job},
    drop,
    edit::{
        desk::{Desk, Editors, Request},
        raster::{Offscreen, Paint, Raster},
        tools::Control as EditControl,
        work as edit_work,
    },
    gallery,
    glance::Glance,
    library::{detail, Effect, Escaped, Event, Library},
    menu, music,
    pacing::{self, Pacing},
    player::{Accepted, Announcer, FrameSaver, PlayerEvent, Purpose, Slot},
    sidebar::{self, Hit},
    stage::{self, Ask, Entry, Opening, Stage, StagePost, StageWorker, Verb},
    states,
    streams::{self, Offer, Pick},
    thumbnails::{Pictures, Want},
    topbar,
    trim::host::{self as trim_host, Trims},
    workers::Workers,
};

/// How the window opens, and the smallest it may become.
const OPEN_SIZE: (u32, u32) = (960, 640);
const MIN_SIZE: (u32, u32) = (420, 320);

/// The thumbnails the stage asks for (poster, filmstrip, cover): the
/// `large` entry's side.
const STAGE_THUMB: u32 = 256;

/// The Menu key and Shift+F10 ask for the item menu of the cursor's cell.
const SHORTCUT_MENU: u16 = 1;
const KEYSYM_MENU: u32 = 0xff67;
const KEYSYM_F10: u32 = 0xffc7;
/// Ctrl+E edits (or trims) the stage's item.
const SHORTCUT_EDIT: u16 = 2;
const KEYSYM_E: u32 = 0x65;
/// Ctrl+Shift+P records frame pacing; Ctrl+Shift+S writes its report.
/// With Shift held the keysym may be the capital: both are taken.
const SHORTCUT_PACING: u16 = 3;
const SHORTCUT_PACING_REPORT: u16 = 4;
const KEYSYMS_P: [u32; 2] = [0x50, 0x70];
const KEYSYMS_S: [u32; 2] = [0x53, 0x73];

/// The editor's own keys, live only in a window that holds one: Ctrl+Z,
/// Ctrl+Shift+Z or Ctrl+Y, Ctrl+S (both files) and Ctrl+W.
const SHORTCUT_UNDO: u16 = 5;
const SHORTCUT_REDO: u16 = 6;
const SHORTCUT_SAVE: u16 = 7;
const SHORTCUT_CLOSE_EDIT: u16 = 8;
/// Ctrl+F opens and focuses the search.
const SHORTCUT_SEARCH: u16 = 9;
const SHORTCUT_PREVIOUS: u16 = 10;
const SHORTCUT_NEXT: u16 = 11;
/// `4` and `6`, on the number row and on the keypad with and without its
/// lock.
const KEYSYMS_PREVIOUS: [u32; 3] = [0x34, 0xffb4, 0xff96];
const KEYSYMS_NEXT: [u32; 3] = [0x36, 0xffb6, 0xff98];

const EDITOR_KEYS: [(u16, u32, bool); 6] = [
    (SHORTCUT_UNDO, 0x7a, false),
    (SHORTCUT_REDO, 0x5a, true),
    (SHORTCUT_REDO, 0x7a, true),
    (SHORTCUT_REDO, 0x79, false),
    (SHORTCUT_SAVE, 0x73, false),
    (SHORTCUT_CLOSE_EDIT, 0x77, false),
];

/// The cover picture's file dialog, as `App::chosen` hears it.
const TAG_COVER: u32 = 1;

/// What the editor's workers and a trim's tell the loop.
pub type EditPost = fluorita_edit::work::EditPost<trim_host::TrimPost>;

/// What another launch or a worker tells the loop.
pub enum Message {
    /// A second launch with no files: raise the window.
    Activate,
    /// A second launch (or the first) with files to open.
    Open(Vec<PathBuf>),
    /// The loop runs: start the walk of the library.
    Started,
    /// A worker's answer for the library.
    Library(Event),
    /// The stage's workers and the player's session.
    Stage(StagePost),
    /// A batch run's progress and end.
    Batch(BatchPost),
    /// What a dialog's worker found or wrote.
    Dialog(DialogPost),
    /// Other programs (or `--edit`) ask for an editor on these files.
    Edit(Vec<PathBuf>),
    /// An editor's worker, or a save waiting for a frame.
    EditPost(EditPost),
}

/// How the window opens: the options of its first frame.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: vec![
            Shortcut {
                id: SHORTCUT_MENU,
                keysym: KEYSYM_MENU,
                ctrl: false,
                shift: false,
                alt: false,
            },
            Shortcut {
                id: SHORTCUT_MENU,
                keysym: KEYSYM_F10,
                ctrl: false,
                shift: true,
                alt: false,
            },
            Shortcut {
                id: SHORTCUT_EDIT,
                keysym: KEYSYM_E,
                ctrl: true,
                shift: false,
                alt: false,
            },
            search_shortcut(SHORTCUT_SEARCH),
        ]
        .into_iter()
        .chain(
            KEYSYMS_PREVIOUS
                .map(|keysym| (SHORTCUT_PREVIOUS, keysym))
                .into_iter()
                .chain(KEYSYMS_NEXT.map(|keysym| (SHORTCUT_NEXT, keysym)))
                .map(|(id, keysym)| Shortcut {
                    id,
                    keysym,
                    ctrl: false,
                    shift: false,
                    alt: false,
                }),
        )
        .chain(EDITOR_KEYS.map(|(id, keysym, shift)| Shortcut {
            id,
            keysym,
            ctrl: true,
            shift,
            alt: false,
        }))
        .chain(
            KEYSYMS_P
                .map(|keysym| (SHORTCUT_PACING, keysym))
                .into_iter()
                .chain(KEYSYMS_S.map(|keysym| (SHORTCUT_PACING_REPORT, keysym)))
                .map(|(id, keysym)| Shortcut {
                    id,
                    keysym,
                    ctrl: true,
                    shift: true,
                    alt: false,
                }),
        )
        .collect(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: Some(DROP_URI_LIST),
    }
}

/// Which list the pointer was last over, for a wheel turn over neither's
/// rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    Gallery,
    Music,
}

/// What a UI event asks of the loop besides the library's own effects.
#[derive(Debug, Default, PartialEq)]
pub struct Reaction {
    pub effects: Vec<Effect>,
    pub redraw: bool,
    /// The search text is to be emptied in its field.
    pub clear_field: bool,
    /// The folder the menu was asked for (Delete on its row), with the row.
    pub folder_menu: Option<(Key, SourceId)>,
    /// The search field takes the focus.
    pub focus_search: bool,
    /// The item whose menu was asked for (secondary button or Menu key).
    pub item_menu: Option<PathBuf>,
}

/// Where each part of the window lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub body_height: f32,
    pub side_width: f32,
    /// The gallery's and the music list's areas, none when empty.
    pub gallery: Option<(f32, f32)>,
    pub music: Option<(f32, f32)>,
    /// The content as a whole.
    pub content: (f32, f32),
}

/// The application's state.
pub struct Fluorita {
    /// Whether the compositor shows the main window fullscreen.
    fullscreen: bool,
    /// The files asked to open, in order; the player uses them in a later
    /// chunk.
    requested: Vec<PathBuf>,
    /// The one file `--edit` named, for the floating editor.
    edit: Option<PathBuf>,
    library: Library,
    pictures: Pictures,
    posts: Posts<Event>,
    workers: Workers,
    /// The narrow window's search button was pressed.
    search_open: bool,
    /// The item a click or Enter asked to open, until the stage takes it.
    opened: Option<PathBuf>,
    /// The folder whose menu is open.
    menu_for: Option<SourceId>,
    /// The item whose menu was asked for, until the menu opens.
    item_menu: Option<PathBuf>,
    /// The open item menu: its item and the rows it shows.
    item_entries: Option<(PathBuf, Vec<menu::Entry>)>,
    batch: Batch,
    batch_posts: Posts<BatchPost>,
    /// What a batch writes and trashes with.
    tools: Tools,
    /// The dialog over the window, if one is open.
    dialog: Option<Dialog>,
    dialog_posts: Posts<DialogPost>,
    /// A drag of files is over the window.
    drop_hover: bool,
    /// The item notice last shown, so it is said once.
    shown_item_notice: Option<String>,
    over: Over,
    /// The window's size at its last frame, for the thumbnails' wants.
    viewport: Cell<(f32, f32)>,
    /// The theme's metrics at the last frame: the layout outside a view
    /// (keys, wheel, thumbnail wants) uses what was drawn.
    metrics: Cell<Metrics>,
    /// Device px per logical px, from the last video step.
    scale: f32,
    /// The viewer and player, over the library while open.
    stage: Option<Stage>,
    /// The window's one player: the stage's or the glance's.
    slot: Slot<Client, Player>,
    /// The picture the slot's player rendered last.
    video_picture: Option<ImageHandle>,
    glance: Glance,
    /// How far the glance's film has played, 0..=1.
    glance_progress: f32,
    stage_posts: Posts<StagePost>,
    stage_worker: StageWorker,
    announcer: Announcer,
    frames: FrameSaver,
    /// What the open stream menu's items pick.
    stream_picks: Option<Vec<Option<Pick>>>,
    /// The edit page's verb, until chunk 12's page takes it.
    stage_verb: Option<Verb>,
    /// Handles of a closed stage, released on the next image step.
    released: Vec<ImageHandle>,
    /// A notice the next event or message shows.
    pending_notice: Option<Notice>,
    /// The frame pacing overlay of the stage.
    pacing: Pacing,
    /// The image editors: one over the stage, one per window.
    editors: Editors,
    /// The video trims: one over the stage, one per window.
    trims: Trims,
    edit_posts: Posts<EditPost>,
    /// Where the editors' marks are drawn for a save, on the loop thread.
    offscreen: Offscreen,
    /// The library window is not shown: `--edit` started alone.
    hidden: bool,
}

impl Default for Fluorita {
    fn default() -> Fluorita {
        Fluorita::new(Vec::new(), None)
    }
}

impl Fluorita {
    pub fn new(requested: Vec<PathBuf>, edit: Option<PathBuf>) -> Fluorita {
        let posts = Posts::new();
        let stage_posts: Posts<StagePost> = Posts::new();
        let session_posts = stage_posts.clone();
        let pacing = Pacing::default();
        let offscreen = Offscreen::default();
        let engine: Arc<dyn fluorita_engine::MediaEngine> = Arc::new(MpvEngine::new());
        let edit_posts: Posts<EditPost> = Posts::new();
        let trim_posts = edit_posts.clone();
        let trim_engine = Arc::clone(&engine);
        let trim_pacing = pacing.flag();
        let trims = Trims::with_player(Box::new(move |id| {
            let posts = trim_posts.clone();
            Slot::with_engine(Arc::clone(&trim_engine), trim_pacing.clone(), move || {
                let deliver = posts.delivery()?;
                let post: Delivery<PlayerEvent<Client>> = Box::new(move |event| {
                    deliver(EditPost::Other(trim_host::TrimPost::Player { id, event }))
                });
                Some(post)
            })
        }));
        let slot = Slot::with_engine(engine, pacing.flag(), move || {
            let deliver = session_posts.delivery()?;
            let post: Delivery<PlayerEvent<Client>> =
                Box::new(move |event| deliver(StagePost::Player(event)));
            Some(post)
        });
        let hidden = edit.is_some();
        Fluorita {
            requested,
            edit,
            library: Library::new(),
            pictures: Pictures::new(),
            workers: Workers::new(posts.clone()),
            posts,
            search_open: false,
            opened: None,
            menu_for: None,
            item_menu: None,
            item_entries: None,
            batch: Batch::default(),
            batch_posts: Posts::new(),
            tools: Tools::with_raster(Arc::new(Raster::new(Arc::new(offscreen.clone())))),
            dialog: None,
            dialog_posts: Posts::new(),
            drop_hover: false,
            shown_item_notice: None,
            over: Over::Gallery,
            viewport: Cell::new((OPEN_SIZE.0 as f32, OPEN_SIZE.1 as f32)),
            fullscreen: false,
            metrics: Cell::new(Metrics::of(Density::Normal, Roundness::Current)),
            scale: 1.0,
            stage: None,
            slot,
            video_picture: None,
            glance: Glance::default(),
            glance_progress: 0.0,
            stage_posts,
            stage_worker: StageWorker::default(),
            announcer: Announcer::default(),
            frames: FrameSaver::default(),
            stream_picks: None,
            stage_verb: None,
            released: Vec::new(),
            pending_notice: None,
            pacing,
            hidden,
            editors: Editors::default(),
            trims,
            edit_posts,
            offscreen,
        }
    }

    pub fn editors(&self) -> &Editors {
        &self.editors
    }

    pub fn editors_mut(&mut self) -> &mut Editors {
        &mut self.editors
    }

    pub fn trims(&self) -> &Trims {
        &self.trims
    }

    pub fn trims_mut(&mut self) -> &mut Trims {
        &mut self.trims
    }

    /// The way the editors' workers reach the loop.
    pub fn edit_posts(&self) -> Posts<EditPost> {
        self.edit_posts.clone()
    }

    /// The queue the save worker draws marks through; its wake is set when the
    /// loop runs.
    pub fn offscreen(&self) -> Offscreen {
        self.offscreen.clone()
    }

    /// Whether the library window starts unshown (`--edit` alone).
    pub fn starts_hidden(&self) -> bool {
        self.hidden
    }

    /// Opens an editor in a window of its own for each path, or raises the
    /// one already open for it.
    pub fn edit_files(&mut self, paths: &[PathBuf], desk: &mut dyn Desk) {
        for path in paths {
            if trim_host::trimmable(path) {
                match self.trims.in_window(path, desk) {
                    Some(_) => {}
                    None => {
                        self.pending_notice =
                            Some(error_notice(crate::editor_copy::NOT_EDITABLE.to_owned()))
                    }
                }
            } else if let Request::Refused(text) = self.editors.in_window(path, desk) {
                self.pending_notice = Some(error_notice(text));
            }
        }
    }

    /// The player opens the film a trim holds.
    fn start_trim_player(&mut self, path: &Path) {
        if let Some(message) = self.slot.open(Purpose::Stage, path, MediaKind::Video) {
            self.pending_notice = Some(error_notice(message));
        }
    }

    /// Starts the work the editors asked for.
    fn start_edit_work(&mut self) {
        for work in self.trims.take_work() {
            match self.edit_posts.delivery() {
                Some(post) => trim_host::start(work, post),
                None => eprintln!("fluorita: the trim has no loop to answer to"),
            }
        }
        for request in self.trims.take_transport() {
            self.slot.send(request);
        }
        for work in self.editors.take_work() {
            match self.edit_posts.delivery() {
                Some(post) => {
                    edit_work::start(work, self.tools.clone(), crate::adopt::request, post)
                }
                None => eprintln!("fluorita: the editor has no loop to answer to"),
            }
        }
    }

    /// What follows any editor handler: workers started, a last editor of a
    /// hidden app closing the app.
    fn pump_edit(&mut self, cx: &mut AppCx<'_>) {
        self.start_edit_work();
        if self.trims.take_focus_main() {
            cx.focus(crate::trim::track_key());
        }
        let trim_closed = self.trims.take_closed();
        if trim_closed && self.stage.is_none() {
            self.slot.close_for(Purpose::Stage);
            self.video_picture = None;
        }
        if self.ends_after(trim_closed) {
            cx.quit();
        }
        self.flush_notice(cx);
        cx.redraw();
    }

    /// Whether the app ends: an editor or a trim (`trim_closed`) has just
    /// closed, none is left and the library is not shown.
    pub(crate) fn ends_after(&mut self, trim_closed: bool) -> bool {
        let closed = self.editors.take_closed() || trim_closed;
        closed && self.hidden && self.editors.is_empty() && self.trims.is_empty()
    }

    /// The library window comes back after `--edit` hid it.
    fn show_library(&mut self, cx: &mut AppCx<'_>) {
        if self.hidden {
            self.hidden = false;
            cx.show_window();
        }
    }

    /// What an editor's worker found.
    pub fn edit_post_with(&mut self, post: EditPost, desk: &mut dyn Desk) {
        match post {
            EditPost::Opened { id, result } => self.editors.opened(id, result, desk),
            EditPost::Decoded { id, ticket, result } => {
                self.editors.decoded(id, ticket, result, desk);
            }
            EditPost::Saved { id, report } => self.editors.saved(id, report, desk),
            EditPost::Wake => {}
            EditPost::Other(post) => self.trims.post(post, desk),
        }
    }

    fn edit_post(&mut self, post: EditPost, cx: &mut AppCx<'_>) {
        self.edit_post_with(post, &mut CxDesk(cx));
    }

    pub fn requested(&self) -> &[PathBuf] {
        &self.requested
    }

    pub fn edit(&self) -> Option<&PathBuf> {
        self.edit.as_ref()
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn library_mut(&mut self) -> &mut Library {
        &mut self.library
    }

    /// The way workers reach the loop: connect it once the loop runs
    /// ([`Posts::connect_with`]).
    pub fn posts(&self) -> Posts<Event> {
        self.posts.clone()
    }

    /// The item a click or Enter asked to open.
    pub fn opened(&self) -> Option<&PathBuf> {
        self.opened.as_ref()
    }

    /// The way the stage's workers and sessions reach the loop.
    pub fn stage_posts(&self) -> Posts<StagePost> {
        self.stage_posts.clone()
    }

    /// The way a batch run reaches the loop.
    pub fn batch_posts(&self) -> Posts<BatchPost> {
        self.batch_posts.clone()
    }

    /// The way a dialog's worker reaches the loop.
    pub fn dialog_posts(&self) -> Posts<DialogPost> {
        self.dialog_posts.clone()
    }

    /// What a batch writes and trashes with (the tests' fakes, the editor's
    /// rasteriser).
    pub fn set_tools(&mut self, tools: Tools) {
        self.tools = tools;
    }

    pub fn batch(&self) -> &Batch {
        &self.batch
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn dialog_mut(&mut self) -> Option<&mut Dialog> {
        self.dialog.as_mut()
    }

    pub fn dropping(&self) -> bool {
        self.drop_hover
    }

    /// A drag is over `key` (none when it left): the rim shows while it is
    /// over a node that takes it.
    pub fn drop_hovered(&mut self, key: Option<Key>) {
        self.drop_hover = key.is_some_and(drop::accepts);
    }

    /// The words of the notice waiting to be shown.
    pub fn notice_text(&self) -> Option<&str> {
        self.pending_notice
            .as_ref()
            .map(|notice| notice.text.as_str())
    }

    pub fn stage(&self) -> Option<&Stage> {
        self.stage.as_ref()
    }

    pub fn glance_mut(&mut self) -> &mut Glance {
        &mut self.glance
    }

    /// An edit, trash or data verb from the item menu or the stage chrome.
    pub fn ask_verb(&mut self, verb: Verb) {
        self.stage_verb = Some(verb);
        self.answer_stage_verb();
    }

    /// The edit verb asked last (stage chrome, Ctrl+E or the item menu),
    /// taken by the page that answers it.
    pub fn take_stage_verb(&mut self) -> Option<Verb> {
        self.stage_verb.take()
    }

    /// The item menu of the cell under the keyboard cursor, as the Menu key
    /// asks; false when the grid has no cursor.
    pub fn ask_cursor_menu(&mut self) -> bool {
        let Some(row) = self
            .library
            .grid
            .cursor()
            .and_then(|index| self.library.gallery().get(index))
        else {
            return false;
        };
        self.item_menu = Some(row.path.clone());
        true
    }

    /// The item whose menu was asked for last.
    pub fn item_menu(&self) -> Option<&PathBuf> {
        self.item_menu.as_ref()
    }

    /// Opens the narrow window's search field, as its button does.
    pub fn open_search(&mut self) {
        self.search_open = true;
    }

    /// Takes the files another launch handed over; `false` when it gave none.
    pub fn open(&mut self, paths: Vec<PathBuf>) -> bool {
        if paths.is_empty() {
            return false;
        }
        self.requested = paths;
        true
    }

    /// Where each part lies in a window of `size`.
    pub fn layout(&self, size: (f32, f32)) -> Layout {
        let metrics = self.metrics.get();
        let mode = nav::mode(size.0);
        let body_height = (size.1 - metrics.title_band).max(0.0);
        let side_width = nav::width(mode);
        // The frame starts the content on the title's x and ends it the
        // window margin from the right and bottom edges.
        let inset = metrics.window_margin + metrics.plate_padding;
        let content = (
            (size.0
                - side_width
                - inset
                - celestina_app_kit::size::corner_inset(metrics.radius.window)
                    .max(metrics.window_margin))
            .max(0.0),
            (body_height - metrics.window_margin).max(0.0),
        );
        let (has_gallery, has_music) = (
            !self.library.gallery().is_empty(),
            !self.library.music().is_empty(),
        );
        let gap = if has_gallery && has_music {
            metrics.spacing.sm
        } else {
            0.0
        };
        let (gallery_h, music_h) =
            gallery::split((content.1 - gap).max(0.0), has_gallery, has_music);
        Layout {
            body_height,
            side_width,
            gallery: has_gallery.then_some((content.0, gallery_h)),
            music: has_music.then_some((content.0, music_h)),
            content,
        }
    }

    /// What a UI event does to the library and the window, without the loop:
    /// `ctrl` is whether Ctrl was held for a click.
    pub fn react(&mut self, ev: &UiEvent, ctrl: bool) -> Reaction {
        let mut out = Reaction::default();
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let plain = matches!(ev, UiEvent::Activate(_));
                out.effects = self.pressed(*key, ctrl && !plain, &mut out.focus_search);
                out.redraw = true;
            }
            UiEvent::Key(key, listkey, mods) => {
                out.effects = self.listed(*key, *listkey, mods.ctrl, &mut out);
                out.redraw = true;
            }
            UiEvent::Escape => {
                let (cleared, effects) = self.library.escape();
                out.effects = effects;
                match cleared {
                    Escaped::Query => {
                        out.clear_field = true;
                        out.redraw = true;
                    }
                    Escaped::Selection => out.redraw = true,
                    Escaped::Nothing => {
                        if self.search_open {
                            self.search_open = false;
                            out.redraw = true;
                        }
                    }
                }
            }
            UiEvent::Pointer(key, pointer) => {
                let size = gallery::LAYOUT.cell_size(self.layout(self.viewport.get()).content.0);
                let index = self.library.cell_of(*key);
                match pointer.phase {
                    PointerPhase::Enter => {
                        let film = index
                            .and_then(|index| self.library.gallery().get(index))
                            .filter(|row| row.kind == MediaKind::Video && row.available)
                            .map(|row| row.path.clone());
                        out.redraw |= self.hover_glance(film);
                    }
                    PointerPhase::Leave => out.redraw |= self.hover_glance(None),
                    _ => {}
                }
                if let Some(index) = index {
                    let cell = gallery::cell_key(&self.library.gallery()[index].path);
                    match cell_pointer(cell, size, ev) {
                        Some(CellEvent::Open) => {
                            out.effects = self.library.cell_clicked(index, false)
                        }
                        Some(CellEvent::ToggleSelect) => {
                            out.effects = self.library.cell_clicked(index, true)
                        }
                        Some(CellEvent::Menu) => {
                            self.library.grid.set_cursor(Some(index));
                            out.item_menu = Some(self.library.gallery()[index].path.clone());
                        }
                        None => {}
                    }
                    out.redraw = true;
                }
            }
            UiEvent::HoverChanged(key, true) => {
                if self.library.cell_of(*key).is_some() {
                    self.over = Over::Gallery;
                } else if self.track_at(*key).is_some() {
                    self.over = Over::Music;
                }
            }
            UiEvent::Scroll(key, _, dy) => {
                if self.glance.stop() {
                    self.slot.close_for(Purpose::Glance);
                }
                let target = if self.library.cell_of(*key).is_some() {
                    Over::Gallery
                } else if self.track_at(*key).is_some() || self.library.gallery().is_empty() {
                    Over::Music
                } else if self.library.music().is_empty() {
                    Over::Gallery
                } else {
                    self.over
                };
                out.redraw = match target {
                    Over::Gallery => self.library.grid.scroll_mut().wheel(*dy),
                    Over::Music => self.library.list.scroll_mut().wheel(*dy),
                };
            }
            _ => {}
        }
        out
    }

    /// The pointer rests over `film` now (or over nothing that glances);
    /// true when a running glance stopped.
    fn hover_glance(&mut self, film: Option<PathBuf>) -> bool {
        if self.stage.is_some() {
            return false;
        }
        let stopped = self.glance.hover(film, Instant::now());
        if stopped {
            self.slot.close_for(Purpose::Glance);
            self.video_picture = None;
        }
        stopped
    }

    /// A press on the batch bar: clear the selection, stop the run, or start
    /// a verb over what is chosen.
    fn batch_control(&mut self, control: Control) {
        match control {
            Control::Clear => self.library.clear_selection(),
            Control::Stop => self.batch.cancel(),
            Control::Run(op) => {
                let chosen = self.library.selected_paths();
                if !op.admits(&chosen) {
                    return;
                }
                if let Err(notice) = self.batch.start(chosen, op, &self.tools, &self.batch_posts) {
                    self.pending_notice = Some(error_notice(notice));
                }
            }
        }
    }

    /// What a batch run said.
    fn batch_post(&mut self, post: BatchPost) {
        if let BatchPost::Trashed(path) = &post {
            let moved = Event::Trashed {
                path: path.clone(),
                notice: String::new(),
            };
            let effects = self.library.on_event(moved);
            self.run(effects);
        }
        if let Some(text) = self.batch.on_post(&post) {
            self.library.clear_selection();
            self.pending_notice = Some(info_notice(text));
        }
    }

    /// The item menu of the item asked for, under its cell or row.
    fn show_item_menu(&mut self, cx: &mut AppCx<'_>) {
        let Some(path) = self.item_menu.take() else {
            return;
        };
        let known = self
            .library
            .gallery()
            .iter()
            .find(|row| row.path == path)
            .map(|row| (row.kind, row.available, gallery::cell_key(&path)))
            .or_else(|| {
                self.library
                    .music()
                    .iter()
                    .find(|row| row.path == path)
                    .map(|row| (MediaKind::Audio, row.available, music::track_key(&path)))
            });
        let Some((kind, available, anchor)) = known else {
            return;
        };
        let entries = menu::entries(kind, &path, available);
        self.menu_for = None;
        cx.open_menu(anchor, menu::items(&entries));
        self.item_entries = Some((path, entries));
    }

    /// What a pick of the item menu does.
    fn item_picked(&mut self, path: PathBuf, entry: menu::Entry) {
        match entry {
            menu::Entry::Edit | menu::Entry::Trim => {
                self.stage_verb = Some(Verb::Edit(path));
                self.answer_stage_verb();
            }
            menu::Entry::FileData => self.open_data(&path),
            menu::Entry::Properties => self.open_properties(&path),
            menu::Entry::Trash => {
                let effects = self.library.trash(&path);
                self.run(effects);
            }
        }
    }

    /// The stage's trash, file data and (for pictures) edit verbs; a video's
    /// trim waits for its page.
    fn answer_stage_verb(&mut self) {
        match self.stage_verb.clone() {
            Some(Verb::Edit(path)) if crate::edit::desk::editable(&path) => {
                self.stage_verb = None;
                self.close_stage();
                if let Request::Refused(text) = self.editors.in_main(&path) {
                    self.pending_notice = Some(error_notice(text));
                }
            }
            Some(Verb::Edit(path)) if trim_host::trimmable(&path) => {
                self.stage_verb = None;
                self.close_stage();
                match self.trims.in_main(&path) {
                    Some(true) => self.start_trim_player(&path),
                    Some(false) => {}
                    None => {
                        self.pending_notice =
                            Some(error_notice(crate::editor_copy::NOT_EDITABLE.to_owned()));
                    }
                }
            }
            Some(Verb::FileData(path)) => {
                self.stage_verb = None;
                self.open_data(&path);
            }
            Some(Verb::Trash(path)) => {
                self.stage_verb = None;
                let effects = self.library.trash(&path);
                self.run(effects);
            }
            _ => {}
        }
    }

    /// Opens the properties of the catalogued item at `path`.
    pub fn open_properties(&mut self, path: &Path) {
        let found = self.library.catalogue().find_by_path(path).map(|record| {
            (
                detail::describe(record, self.library.configured()),
                record.kind(),
            )
        });
        let Some((detail, kind)) = found else {
            self.pending_notice = Some(error_notice(copy::ITEM_GONE.to_owned()));
            return;
        };
        self.dialog = Some(Dialog::Properties(dialogs::Properties {
            path: path.to_path_buf(),
            detail,
            measures: None,
        }));
        if kind == MediaKind::Image {
            self.dialog_job(Job::Measure(path.to_path_buf()));
        }
    }

    /// Opens the file data of `path`, or says why there is none.
    pub fn open_data(&mut self, path: &Path) {
        match dialogs::Data::open(path) {
            Ok(data) => {
                let caps = data.caps;
                self.dialog = Some(Dialog::Data(data));
                self.dialog_job(Job::Read(path.to_path_buf(), caps));
            }
            Err(reason) => self.pending_notice = Some(error_notice(reason.to_owned())),
        }
    }

    /// Starts a dialog's work; a thread that would not start frees the dialog.
    fn dialog_job(&mut self, job: Job) {
        if let Err(notice) = dialogs::start(job, &self.tools.bin, &self.dialog_posts) {
            if let Some(Dialog::Data(data)) = &mut self.dialog {
                data.busy = false;
                data.notice = notice;
            }
        }
    }

    /// A press or key in the open dialog.
    fn dialog_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            let text = |id| cx.field_text(id).unwrap_or_default().to_owned();
            let action = self
                .dialog
                .as_mut()
                .and_then(|dialog| dialog.press(*key, &text));
            match action {
                Some(dialogs::Action::Close) => self.dialog = None,
                Some(dialogs::Action::Write(job)) => self.dialog_job(Job::Write(job)),
                Some(dialogs::Action::Cover) => cx.choose_open(false, TAG_COVER),
                None => {}
            }
        }
        self.fill_fields(cx);
        self.flush_notice(cx);
        cx.redraw();
    }

    /// What a dialog's worker found or wrote.
    pub fn dialog_post(&mut self, post: DialogPost) {
        match (post, self.dialog.as_mut()) {
            (DialogPost::Measured { path, size }, Some(Dialog::Properties(props)))
                if props.path == path =>
            {
                props.measures = size;
            }
            (DialogPost::Read { path, read }, Some(Dialog::Data(data))) if data.path == path => {
                data.loaded(read);
            }
            (
                DialogPost::Wrote {
                    path,
                    notice,
                    landed,
                },
                Some(Dialog::Data(data)),
            ) if data.path == path => {
                data.busy = false;
                if landed {
                    self.dialog = None;
                    self.pending_notice = Some(info_notice(notice));
                } else {
                    data.notice = notice;
                }
            }
            _ => {}
        }
    }

    /// Puts the file's own tags in the dialog's fields once they exist.
    fn fill_fields(&mut self, cx: &mut AppCx<'_>) {
        let Some(Dialog::Data(data)) = &mut self.dialog else {
            return;
        };
        if let Some(tags) = data.take_fill() {
            let all_set = dialogs::FIELDS
                .iter()
                .zip(&tags)
                .all(|((id, _, _), tag)| cx.set_field_text(*id, tag));
            if !all_set {
                data.refill();
            }
        }
    }

    /// Opens `paths` on the stage, as a second launch's files do.
    fn open_files(&mut self, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        if self.open(paths) {
            self.close_stage();
            self.opened = self.requested.first().cloned();
            cx.focus(stage::stage_key());
            cx.redraw();
        }
    }

    /// A drop of files: the first media file opens, a library folder is
    /// selected, any other folder is offered to the chooser.
    fn dropped(&mut self, bytes: &[u8], cx: &mut AppCx<'_>) {
        match self.drop_decision(bytes) {
            drop::Action::Open(path) => self.open_files(vec![path], cx),
            drop::Action::Select(id) => {
                let effects = self.library.select_source(Some(id));
                self.run(effects);
            }
            drop::Action::Offer(path) => {
                let effects = self.library.add_folder(Some(path));
                self.run(effects);
            }
            drop::Action::Nothing => {}
        }
        cx.activate();
    }

    /// What a drop of `bytes` comes to; entries that are not local raise the
    /// notice.
    pub fn drop_decision(&mut self, bytes: &[u8]) -> drop::Action {
        let held = drop::read(bytes);
        if held.refused > 0 {
            self.pending_notice = Some(error_notice(copy::dropped_ignored(held.refused)));
        }
        let sources = self.library.configured().sources();
        let source_of = |path: &Path| {
            sources
                .iter()
                .find(|source| source.root() == path)
                .map(fluorita_core::MediaSource::id)
        };
        drop::decide(&held.paths, &|path| path.is_dir(), &source_of)
    }

    /// An item notice the library holds is said once, when it appears.
    fn say_item_notice(&mut self) {
        let notice = self.library.item_notice().map(str::to_owned);
        if notice != self.shown_item_notice {
            if let Some(text) = &notice {
                self.pending_notice = Some(error_notice(text.clone()));
            }
            self.shown_item_notice = notice;
        }
    }

    fn track_at(&self, key: Key) -> Option<usize> {
        self.library
            .music()
            .iter()
            .position(|row| music::track_key(&row.path) == key)
    }

    fn pressed(&mut self, key: Key, ctrl: bool, focus_search: &mut bool) -> Vec<Effect> {
        if let Some(control) = batch::hit(key) {
            self.batch_control(control);
            return Vec::new();
        }
        if key == states::add_key() {
            return self.library.add_folder(None);
        }
        if let Some(hit) = sidebar::hit(&self.library, key) {
            return match hit {
                Hit::All => self.library.select_source(None),
                Hit::Folder(id) => self.library.select_source(Some(id)),
                Hit::Add => self.library.add_folder(None),
            };
        }
        if key == topbar::search_button_key() {
            self.search_open = true;
            *focus_search = true;
            return Vec::new();
        }
        if let Some(index) = self.library.cell_of(key) {
            let cell = gallery::cell_key(&self.library.gallery()[index].path);
            if key == cell {
                return self.library.cell_clicked(index, ctrl);
            }
            debug_assert_eq!(key, check_key(cell));
            self.library.toggle(index);
            return Vec::new();
        }
        if let Some(index) = self.track_at(key) {
            return self.library.track_clicked(index);
        }
        Vec::new()
    }

    fn listed(
        &mut self,
        key: Key,
        listkey: ListKey,
        _ctrl: bool,
        out: &mut Reaction,
    ) -> Vec<Effect> {
        let size = self.viewport.get();
        let layout = self.layout(size);
        if key == gallery::grid_key() {
            if let Some(area) = layout.gallery {
                let count = self.library.gallery().len();
                let cols = gallery::LAYOUT.columns(area.0);
                self.library
                    .grid
                    .key(listkey, cols, count, area.1, &gallery::LAYOUT, area.0);
            }
        } else if key == music::list_key() {
            if let Some(area) = layout.music {
                let entries = music::items(self.library.music());
                let tops = Rows::tops(music::heights(&entries, self.metrics.get().large_row));
                self.library.list.key(
                    listkey,
                    celestina_ui::KeyMods::default(),
                    Rows::Varied(&tops),
                    music::viewport(area.1, self.metrics.get().plate_padding),
                );
            }
        } else if listkey == ListKey::Delete {
            if let Some(Hit::Folder(id)) = sidebar::hit(&self.library, key) {
                out.folder_menu = Some((key, id));
            }
        }
        Vec::new()
    }

    /// Opens the stage on `path` among the items of the list it is in,
    /// growing from `cell`. The glance gives the slot up first.
    fn open_stage(
        &mut self,
        path: &std::path::Path,
        cell: Option<celestina_app::Rect>,
        now: Instant,
        reduced_motion: bool,
        ladder: celestina_ui::MotionMs,
    ) -> Vec<Ask> {
        self.stop_glance();
        let gallery = self.library.gallery();
        let music = self.library.music();
        let (items, index): (Vec<Entry>, Option<usize>) =
            if let Some(index) = gallery.iter().position(|row| row.path == path) {
                (
                    gallery.iter().map(Entry::from_gallery).collect(),
                    Some(index),
                )
            } else if let Some(index) = music.iter().position(|row| row.path == path) {
                (music.iter().map(Entry::from_music).collect(), Some(index))
            } else {
                let items: Vec<Entry> = self
                    .requested
                    .iter()
                    .cloned()
                    .chain((!self.requested.iter().any(|p| p == path)).then(|| path.to_path_buf()))
                    .filter_map(Entry::from_path)
                    .collect();
                let index = items.iter().position(|entry| entry.path == path);
                (items, index)
            };
        let Some(index) = index else {
            self.pending_notice = Some(error_notice(copy::UNKNOWN_KIND.to_owned()));
            return Vec::new();
        };
        let (stage, asks) = Stage::open(
            Opening {
                items,
                index,
                cell,
                view: self.viewport.get(),
                scale: self.scale,
            },
            now,
            reduced_motion,
            ladder,
        );
        self.stage = Some(stage);
        asks
    }

    /// The stage is gone: its pictures go back, its session stops, nothing
    /// plays on the bus.
    fn close_stage(&mut self) {
        if let Some(stage) = self.stage.take() {
            self.released.extend(stage.into_handles());
        }
        self.slot.close_for(Purpose::Stage);
        self.video_picture = None;
        self.stream_picks = None;
        self.announcer.end();
        self.library.set_playing(None);
        if self.pacing.capturing() {
            self.pacing.toggle(Instant::now());
        }
    }

    /// Ctrl+Shift+P / Ctrl+Shift+S, only while a film or a track is on the
    /// stage; the report only while recording.
    fn pacing_shortcut(&mut self, toggle: bool) {
        let timed = self
            .stage
            .as_ref()
            .and_then(Stage::current)
            .is_some_and(|entry| entry.kind != MediaKind::Image);
        if !timed {
            return;
        }
        if toggle {
            self.pacing.toggle(Instant::now());
        } else if self.pacing.capturing() {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs());
            let source = self.slot.path().map(Path::to_path_buf);
            self.pacing
                .write_report(pacing::report_dir().as_deref(), source.as_deref(), stamp);
        }
    }

    fn stop_glance(&mut self) {
        self.glance.stop();
        if self.slot.purpose() == Some(Purpose::Glance) {
            self.slot.close();
            self.video_picture = None;
        }
        self.glance_progress = 0.0;
    }

    /// Runs the stage's asks; true when the stream menu is to open.
    fn ask(&mut self, asks: Vec<Ask>) -> bool {
        let mut streams = false;
        for ask in asks {
            match ask {
                Ask::Decode {
                    ticket,
                    path,
                    max_px,
                } => self
                    .stage_worker
                    .decode(ticket, path, max_px, &self.stage_posts),
                Ask::Preview { item, path } => {
                    let (w, h) = self.viewport.get();
                    let px = ((w * self.scale) as u32, (h * self.scale) as u32);
                    self.stage_worker.preview(item, path, px, &self.stage_posts);
                }
                Ask::Play { path, kind } => {
                    self.video_picture = None;
                    if let Some(message) = self.slot.open(Purpose::Stage, &path, kind) {
                        if let Some(stage) = self.stage.as_mut() {
                            stage.failed(message);
                        }
                        continue;
                    }
                    self.announcer.begin(&path, kind, self.slot.commands());
                    self.library
                        .set_playing((kind == MediaKind::Audio).then_some(path));
                }
                Ask::Stop => {
                    self.slot.close_for(Purpose::Stage);
                    self.video_picture = None;
                    self.announcer.end();
                    self.library.set_playing(None);
                }
                Ask::Transport(request) => self.slot.send(request),
                Ask::Streams => streams = true,
                Ask::SaveFrame { path, at } => {
                    let done = self.stage_posts.delivery().map(|deliver| {
                        let said: Delivery<String> =
                            Box::new(move |text| deliver(StagePost::FrameSaved(text)));
                        said
                    });
                    let outcome = match done {
                        Some(done) => self.frames.save(&path, at, done),
                        None => Err(copy::WORKER_NOT_STARTED.to_owned()),
                    };
                    if let Err(message) = outcome {
                        self.pending_notice = Some(error_notice(message));
                    }
                }
                Ask::Verb(verb) => self.stage_verb = Some(verb),
                Ask::Closed => self.close_stage(),
            }
        }
        streams
    }

    /// The stream menu over its button, from what the engine confirmed.
    fn open_streams(&mut self, cx: &mut AppCx<'_>) {
        let Some(stage) = &self.stage else {
            return;
        };
        let Some(playback) = stage.playback() else {
            return;
        };
        let sections = streams::sections(&Offer {
            streams: &playback.streams,
            audio: playback.audio,
            subtitle: playback.subtitle,
            timed: true,
            continuation: stage.continuation,
            speed: playback.speed,
        });
        let (items, picks) = streams::menu(&sections);
        self.stream_picks = Some(picks);
        cx.open_menu(streams_key(stage::transport_key()), items);
    }

    /// A UI event while the stage is open.
    fn stage_event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        let Some(stage) = self.stage.as_mut() else {
            return;
        };
        if let Some(hover) = seek_hover(stage::transport_key(), &ev) {
            stage.seek_hover = hover;
        }
        if matches!(ev, UiEvent::Pointer(..) | UiEvent::Click(_)) {
            self.stream_picks = None;
        }
        let stage_area = stage::stage_key();
        if let Some(on) = stage.fullscreen_ask(&ev, self.fullscreen) {
            stage.poke(now);
            cx.set_fullscreen(on);
            cx.redraw();
            return;
        }
        let asks = if let Some(control) = stage.transport_of(&ev) {
            stage.poke(now);
            stage.transport_ask(control)
        } else {
            match ev {
                UiEvent::Escape => {
                    stage.escape(now);
                    cx.focus(gallery::grid_key());
                    Vec::new()
                }
                // Whatever still holds the focus (the cell the stage grew from,
                // a button just pressed), the stage is what is on screen.
                UiEvent::Key(_, listkey, _) => stage.key(listkey, now),
                UiEvent::Activate(key) if key == stage_area => {
                    stage.poke(now);
                    stage.play_pause()
                }
                UiEvent::Pointer(key, ref pointer) if key == stage_area => {
                    if let PointerPhase::Letter(letter) = pointer.phase {
                        stage.letter(letter, now)
                    } else {
                        stage.pointer(&ev, now);
                        Vec::new()
                    }
                }
                UiEvent::Click(key) | UiEvent::Activate(key) => stage.click(key, now),
                UiEvent::Pointer(..) => {
                    stage.poke(now);
                    Vec::new()
                }
                _ => Vec::new(),
            }
        };
        stage.focus_in_chrome = cx.focused().is_some_and(|key| key != stage_area);
        if stage.closing() {
            cx.focus(gallery::grid_key());
        }
        if self.ask(asks) {
            self.open_streams(cx);
        }
        // The library is not shown fullscreen.
        if self.fullscreen && self.stage.as_ref().is_none_or(Stage::closing) {
            cx.set_fullscreen(false);
        }
        cx.redraw();
    }

    /// What a session thread, a decode or the frame saver posted.
    fn stage_post(&mut self, post: StagePost) {
        match post {
            StagePost::Player(event) => {
                let purpose = self.slot.purpose();
                match (self.slot.on_event(event), purpose) {
                    (Some(Accepted::Snapshot(snapshot)), Some(Purpose::Stage)) => {
                        if let Some(path) = self.slot.path().map(Path::to_path_buf) {
                            self.trims.playback(
                                &path,
                                snapshot.duration,
                                snapshot.position,
                                snapshot.state == PlaybackState::Ended,
                            );
                            for request in self.trims.take_transport() {
                                self.slot.send(request);
                            }
                        }
                        self.announcer.reach(self.slot.commands());
                        self.announcer.report(&snapshot);
                        let asks = self
                            .stage
                            .as_mut()
                            .map(|stage| stage.apply(&snapshot))
                            .unwrap_or_default();
                        self.ask(asks);
                    }
                    (Some(Accepted::Snapshot(snapshot)), Some(Purpose::Glance)) => {
                        let share = |t: Option<Duration>| t.map_or(0.0, |t| t.as_secs_f32());
                        let whole = share(snapshot.duration);
                        self.glance_progress = if whole > 0.0 {
                            (share(snapshot.position) / whole).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                    }
                    (Some(Accepted::Failed(message)), Some(Purpose::Stage)) => {
                        if let Some(stage) = self.stage.as_mut() {
                            stage.failed(message);
                        }
                    }
                    (Some(Accepted::Failed(_)), Some(Purpose::Glance)) => self.stop_glance(),
                    (Some(Accepted::Pacing(stats)), Some(Purpose::Stage)) => {
                        self.pacing.record(stats, Instant::now());
                    }
                    _ => {}
                }
            }
            StagePost::Decoded { ticket, result } => {
                if let Some(stage) = self.stage.as_mut() {
                    stage.decoded(ticket, result);
                }
            }
            StagePost::Previewed {
                item,
                poster,
                light,
            } => {
                if let Some(stage) = self.stage.as_mut() {
                    stage.previewed(item, poster, light);
                }
            }
            StagePost::FrameSaved(text) => {
                self.pending_notice = Some(Notice {
                    icon: "info",
                    text,
                    kind: NoticeKind::Info,
                });
            }
        }
    }

    /// Runs `effects`, and what failing to run them answers, in order.
    fn run(&mut self, effects: Vec<Effect>) {
        let mut queue: VecDeque<Effect> = effects.into();
        while let Some(effect) = queue.pop_front() {
            if let Effect::Open(path) = effect {
                self.opened = Some(path);
                continue;
            }
            if let Some(failed) = self.workers.run(effect) {
                queue.extend(self.library.on_event(failed));
            }
        }
    }

    fn flush_notice(&mut self, cx: &mut AppCx<'_>) {
        if let Some(notice) = self.pending_notice.take() {
            cx.show_notice(notice);
        }
    }

    /// The picture loader asks the window for a frame when one is ready.
    fn wake_pictures(&mut self) {
        let Some(delivery) = self.posts.delivery() else {
            return;
        };
        let delivery = Mutex::new(delivery);
        self.pictures.set_wake(move || {
            if let Ok(delivery) = delivery.lock() {
                delivery(Event::PicturesReady);
            }
        });
    }
}

/// The content's own key per kind of content and per folder chosen: another
/// folder, or a gallery turning into a list, swaps the whole content like a
/// page, while a refresh of the same folder keeps it.
pub(crate) fn content_key(gallery: bool, music: bool, folder: Option<SourceId>) -> Key {
    let mut hasher = DefaultHasher::new();
    (gallery, music, folder).hash(&mut hasher);
    Key::indexed("fluorita-content", hasher.finish())
}

impl Fluorita {
    /// The library: sidebar, top bar, gallery or list, batch bar.
    fn content_view(&self, cx: &ViewCx<'_>) -> View {
        let layout = self.layout(cx.size);
        let content = match (layout.gallery, layout.music) {
            (None, None) => states::placeholder(&self.library, layout.content, cx),
            (g, m) => {
                let mut col = view::col(content_key(
                    g.is_some(),
                    m.is_some(),
                    self.library.selected(),
                ))
                .size(layout.content.0, layout.content.1)
                .gap(if g.is_some() && m.is_some() {
                    cx.theme.spacing.sm
                } else {
                    0.0
                });
                if let Some(area) = g {
                    let glance = self.glance.running().map(|path| {
                        (
                            path,
                            GlanceLook {
                                picture: self.video_picture,
                                progress: self.glance_progress,
                            },
                        )
                    });
                    col = col.child(gallery::view(
                        &self.library,
                        &self.pictures,
                        glance,
                        area,
                        cx,
                    ));
                }
                if let Some(area) = m {
                    col = col.child(music::view(&self.library, &self.pictures, area, cx));
                }
                col
            }
        };
        let bar = topbar::view(&self.library, cx);
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title: self.library.selected_name().unwrap_or(copy::ALL),
            search: Some(bar.search),
            search_open: self.search_open,
            trailing: Some(bar.summary),
            trailing_width: 0.0,
            nav: Some(sidebar::view(&self.library, cx)),
            content,
        };
        let mut root = view::col(Key::named("fluorita-root"))
            .size(cx.size.0, cx.size.1)
            .child(pieces::frame(sidebar::PREFIX, spec, cx));
        let running = self.batch.handled();
        if self.library.selection_count() > 0 || running.is_some() {
            let chosen = self.library.selected_paths();
            let look = batch::Look::of(self.library.selection_count(), &chosen, running);
            root = root.child(batch::view(&look, cx));
        }
        if self.drop_hover {
            root = root.child(drop::hover_view(cx));
        }
        root
    }
}

impl App for Fluorita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.viewport.set(cx.size);
        self.metrics.set(cx.theme.metrics);
        if let Some(editor) = self.editors.main() {
            return editor.view(cx);
        }
        if let Some(trim) = self.trims.main() {
            return trim.view(cx, self.video_picture);
        }
        // The window's content stays under the stage, so the picture grows
        // over it and the backdrop fades in over it.
        let mut window = view::col(Key::named("fluorita-window"))
            .size(cx.size.0, cx.size.1)
            .child(self.content_view(cx));
        if let Some(stage) = &self.stage {
            let mut stage_view = stage
                .view(&self.pictures, self.video_picture, cx)
                .absolute(0.0, 0.0);
            if let Some(shown) = self.pacing.shown() {
                stage_view = stage_view.child(pacing::view(&shown, cx));
            }
            window = window.child(stage_view);
        }
        window
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match &ev {
            UiEvent::DropHover { key } => {
                self.drop_hovered(*key);
                cx.redraw();
                return;
            }
            UiEvent::Dropped { key, bytes } => {
                self.drop_hover = false;
                if drop::accepts(*key) {
                    self.dropped(bytes, cx);
                    self.flush_notice(cx);
                }
                cx.redraw();
                return;
            }
            _ => {}
        }
        if self.editors.main().is_some() {
            let text = cx.field_text(crate::edit::TEXT_FIELD).map(str::to_owned);
            self.editors.event(None, ev, text, &mut CxDesk(cx));
            self.pump_edit(cx);
            return;
        }
        if self.trims.main().is_some() {
            self.trims.event(None, ev, &mut CxDesk(cx));
            self.pump_edit(cx);
            return;
        }
        if self.dialog.is_some() {
            self.dialog_event(&ev, cx);
            return;
        }
        if self.stage.is_some() {
            self.stage_event(ev, cx);
            self.answer_stage_verb();
            self.flush_notice(cx);
            return;
        }
        if let UiEvent::FieldChanged(id) = ev {
            if id == topbar::SEARCH_FIELD {
                if let Some(text) = cx.field_text(id) {
                    let text = text.to_owned();
                    self.library.type_query(&text, Instant::now());
                    cx.redraw();
                }
            }
            return;
        }
        let reaction = self.react(&ev, false);
        if reaction.clear_field {
            cx.set_field_text(topbar::SEARCH_FIELD, "");
        }
        if reaction.focus_search {
            cx.focus(topbar::search_field_key());
        }
        if let Some((anchor, id)) = reaction.folder_menu {
            self.menu_for = Some(id);
            self.item_entries = None;
            cx.open_menu(
                anchor,
                vec![MenuItem {
                    label: copy::REMOVE_FOLDER.to_owned(),
                    kind: MenuItemKind::Destructive,
                    enabled: true,
                    ..MenuItem::default()
                }],
            );
        }
        if reaction.item_menu.is_some() {
            self.item_menu = reaction.item_menu;
            self.show_item_menu(cx);
        }
        self.run(reaction.effects);
        if self.opened.is_some() {
            // Asked before the stage exists: the host keeps it until the
            // stage's node shows.
            cx.focus(stage::stage_key());
            cx.redraw();
        }
        if reaction.redraw || self.slot.needs_frame() {
            cx.redraw();
        }
        self.flush_notice(cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => {
                self.show_library(cx);
                cx.activate();
            }
            Message::Open(paths) => {
                self.show_library(cx);
                self.open_files(paths, cx);
                cx.activate();
            }
            Message::Edit(paths) => {
                self.edit_files(&paths, &mut CxDesk(cx));
                self.pump_edit(cx);
            }
            Message::EditPost(post) => {
                self.edit_post(post, cx);
                self.pump_edit(cx);
            }
            Message::Batch(post) => {
                self.batch_post(post);
                self.flush_notice(cx);
                cx.redraw();
            }
            Message::Dialog(post) => {
                self.dialog_post(post);
                self.fill_fields(cx);
                self.flush_notice(cx);
                cx.redraw();
            }
            Message::Stage(post) => {
                self.stage_post(post);
                self.flush_notice(cx);
                cx.redraw();
            }
            Message::Started => {
                if let Some(path) = self.edit.clone() {
                    self.edit_files(&[path], &mut CxDesk(cx));
                    self.pump_edit(cx);
                }
                if let Some(first) = self.requested.first() {
                    self.opened = Some(first.clone());
                    cx.focus(stage::stage_key());
                }
                self.wake_pictures();
                let effects = self.library.start_scan(None);
                self.run(effects);
                cx.redraw();
            }
            Message::Library(event) => {
                if matches!(event, Event::PostersProduced) {
                    self.pictures.retry_failed();
                }
                let cells = self.library.gallery().len();
                let trashed = match &event {
                    Event::Trashed { path, notice } if notice.is_empty() => Some(path.clone()),
                    _ => None,
                };
                let effects = self.library.on_event(event);
                if self.library.gallery().len() != cells {
                    self.stop_glance();
                }
                // The item on the stage went to the Trash: there is nothing
                // left to show of it.
                if trashed.as_deref()
                    == self
                        .stage
                        .as_ref()
                        .and_then(Stage::current)
                        .map(|entry| entry.path.as_path())
                {
                    self.close_stage();
                }
                self.run(effects);
                self.say_item_notice();
                self.flush_notice(cx);
                cx.redraw();
            }
        }
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if let Some(picks) = self.stream_picks.take() {
            if let Some(stage) = self.stage.as_mut() {
                stage.streams_open = false;
                match picks.get(index).copied().flatten() {
                    Some(Pick::Continuation(mode)) => stage.continuation = mode,
                    Some(pick) => {
                        if let Some(request) = streams::request(pick) {
                            self.slot.send(request);
                        }
                    }
                    None => {}
                }
            }
            cx.redraw();
            return;
        }
        if let Some((path, entries)) = self.item_entries.take() {
            if let Some(entry) = entries.get(index).copied() {
                self.item_picked(path, entry);
            }
            self.flush_notice(cx);
            cx.redraw();
            return;
        }
        if let (0, Some(id)) = (index, self.menu_for.take()) {
            let effects = self.library.remove_folder(id);
            self.run(effects);
            cx.redraw();
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        let now = cx.now();
        if let Some(path) = self.opened.take() {
            let cell = cx
                .rect_of(gallery::cell_key(&path))
                .or_else(|| cx.rect_of(music::track_key(&path)));
            let asks = self.open_stage(&path, cell, now, cx.reduced_motion(), cx.ladder());
            self.ask(asks);
            cx.redraw();
        }
        if let Some(stage) = self.stage.as_mut() {
            stage.resize(self.viewport.get(), self.scale);
            let cell = stage.current().and_then(|entry| {
                cx.rect_of(gallery::cell_key(&entry.path))
                    .or_else(|| cx.rect_of(music::track_key(&entry.path)))
            });
            let area = cx
                .rect_of(gallery::grid_key())
                .or_else(|| cx.rect_of(music::list_key()))
                .unwrap_or_else(|| celestina_app::Rect::whole(self.viewport.get()));
            stage.set_cell(cell, area);
            let asks = stage.tick(now);
            let awake = stage.wake_in(now).is_some();
            self.ask(asks);
            if awake || self.stage.is_none() {
                cx.redraw();
            }
        } else if let Some(film) = self.glance.tick(now) {
            if self
                .slot
                .open(Purpose::Glance, &film, MediaKind::Video)
                .is_some()
            {
                self.glance.stop();
            }
            cx.redraw();
        } else if self.glance.wake_in(now).is_some() {
            cx.redraw();
        }
        if self.slot.needs_frame()
            || self.editors.busy()
            || self.trims.busy()
            || self.trims.needs_frame()
        {
            cx.redraw();
        }
        self.library
            .grid
            .scroll_mut()
            .follow(gallery::grid_key(), cx);
        self.library.list.scroll_mut().follow(music::list_key(), cx);
        let now = cx.now();
        let effects = self.library.tick(now);
        if !effects.is_empty() {
            self.run(effects);
            cx.redraw();
        }
        // The frames go on until the typed search is due.
        if self.library.wake_in(now).is_some() {
            cx.redraw();
        }
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        for handle in self.released.drain(..) {
            cx.release(handle);
        }
        for handle in self.editors.take_released() {
            cx.release(handle);
        }
        for handle in self.trims.take_released() {
            cx.release(handle);
        }
        for trim in self.trims.iter_mut() {
            for handle in trim.upload(|rgba, size| cx.upload(rgba, size)) {
                cx.release(handle);
            }
        }
        for hosted in self.editors.iter_mut() {
            for handle in hosted.editor.upload(|rgba, size| cx.upload(rgba, size)) {
                cx.release(handle);
            }
        }
        // A save waits for the marks of its picture: drawn here, where the
        // painter is.
        for job in self.offscreen.take() {
            let composition = job.composition.clone();
            let drawn = cx
                .render_offscreen(job.size, |painter| {
                    crate::edit::raster::paint(&mut Paint(painter), &composition);
                })
                .map_err(|error| error.to_string());
            job.answer(drawn);
        }
        if self.editors.main().is_some() || self.trims.main().is_some() {
            for handle in self.pictures.sync(&[]) {
                cx.release(handle);
            }
            return;
        }
        if let Some(stage) = self.stage.as_mut() {
            for handle in stage.upload(|rgba, size| cx.upload(rgba, size)) {
                cx.release(handle);
            }
        }
        let layout = self.layout(self.viewport.get());
        let mut wants = Vec::new();
        if let Some(area) = layout.gallery {
            wants.extend(gallery::wants(&self.library, area));
        }
        if let Some(area) = layout.music {
            wants.extend(music::wants(
                &self.library,
                music::viewport(area.1, self.metrics.get().plate_padding),
                self.metrics.get().large_row,
            ));
        }
        if let Some(stage) = &self.stage {
            wants.extend(stage.wanted().into_iter().map(|(key, path)| Want {
                key,
                path,
                target: (STAGE_THUMB, STAGE_THUMB),
            }));
        }
        for handle in self.pictures.sync(&wants) {
            cx.release(handle);
        }
        self.pictures.poll(cx);
    }

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if let Some(window) = cx.window() {
            self.trims.video(window, cx);
            return;
        }
        let buffer = cx.buffer();
        let view = self.viewport.get();
        if view.0 > 0.0 {
            self.scale = buffer.0 as f32 / view.0;
        }
        let failure = self
            .slot
            .video_step(|client| Player::attach(client, cx).map_err(|error| error.to_string()));
        match failure {
            Some((Purpose::Stage, message)) => {
                if let Some(stage) = self.stage.as_mut() {
                    stage.failed(message);
                }
            }
            Some((Purpose::Glance, _)) => self.stop_glance(),
            None => {}
        }
        let cell = gallery::LAYOUT.cell_size(self.layout(view).content.0);
        let target = |purpose: Purpose| match purpose {
            Purpose::Stage => buffer,
            Purpose::Glance => (
                (cell.0 * self.scale).round().max(1.0) as u32,
                (cell.1 * self.scale).round().max(1.0) as u32,
            ),
        };
        self.video_picture = match self.slot.surface_mut() {
            Some((purpose @ Purpose::Stage, player)) => player.frame_fitted(cx, target(purpose)),
            Some((purpose @ Purpose::Glance, player)) => player.frame(cx, target(purpose)),
            None => None,
        };
    }

    /// `4` and `6` are the stage's only: anywhere else they are typed.
    fn claims_shortcut(
        &self,
        id: u16,
        window: Option<WindowId>,
        _focused: Option<Key>,
        text_focused: bool,
    ) -> bool {
        if id != SHORTCUT_PREVIOUS && id != SHORTCUT_NEXT {
            return true;
        }
        window.is_none()
            && !text_focused
            && self.stage.is_some()
            && self.dialog.is_none()
            && self.editors.main().is_none()
            && self.trims.main().is_none()
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == SHORTCUT_PREVIOUS || id == SHORTCUT_NEXT {
            if let Some(stage) = self.stage.as_mut() {
                let by = if id == SHORTCUT_NEXT { 1 } else { -1 };
                let asks = stage.turn(by, Instant::now());
                self.stream_picks = None;
                self.ask(asks);
                cx.redraw();
            }
            return;
        }
        if id == SHORTCUT_PACING || id == SHORTCUT_PACING_REPORT {
            self.pacing_shortcut(id == SHORTCUT_PACING);
            cx.redraw();
            return;
        }
        let editing = match id {
            SHORTCUT_UNDO => Some(EditControl::Undo),
            SHORTCUT_REDO => Some(EditControl::Redo),
            SHORTCUT_SAVE => Some(EditControl::SaveBoth),
            SHORTCUT_CLOSE_EDIT => Some(EditControl::Close),
            _ => None,
        };
        if let Some(control) = editing {
            let window = cx.window();
            if self.trims.get(window).is_some() {
                self.trims.shortcut(window, control, &mut CxDesk(cx));
                self.pump_edit(cx);
            } else if self.editors.shortcut(window, control, &mut CxDesk(cx)) {
                self.pump_edit(cx);
            }
            return;
        }
        if id == SHORTCUT_SEARCH {
            let library_shown = self.stage.is_none()
                && self.editors.main().is_none()
                && self.trims.main().is_none();
            if library_shown && cx.window().is_none() {
                self.search_open = true;
                cx.focus(topbar::search_field_key());
                cx.redraw();
            }
            return;
        }
        if id == SHORTCUT_EDIT {
            let editable = self
                .stage
                .as_ref()
                .and_then(Stage::current)
                .filter(|entry| entry.kind != MediaKind::Audio)
                .map(|entry| entry.path.clone());
            if let Some(path) = editable {
                self.stage_verb = Some(Verb::Edit(path));
                cx.redraw();
            }
            return;
        }
        if id == SHORTCUT_MENU
            && cx.focused() == Some(gallery::grid_key())
            && self.ask_cursor_menu()
        {
            self.show_item_menu(cx);
            cx.redraw();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(editor) = self.editors.get(cx.window()) {
            return editor.modal(cx);
        }
        if let Some(trim) = self.trims.get(cx.window()) {
            return trim.modal(cx);
        }
        self.dialog.as_ref().map(|dialog| dialogs::view(dialog, cx))
    }

    /// The unsaved question opens on its main answer; every other dialog
    /// does not show this key and keeps its first control.
    fn modal_focus(&self) -> Option<Key> {
        Some(EditControl::SaveBoth.key())
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(trim) = self.trims.get(Some(id)) {
            return Some(trim.view(cx, self.trims.picture(id)));
        }
        self.editors.get(Some(id)).map(|editor| editor.view(cx))
    }

    fn window_fullscreen(&mut self, window: Option<WindowId>, on: bool) {
        if window.is_none() {
            self.fullscreen = on;
        }
    }

    fn window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.trims.get(Some(id)).is_some() {
            self.trims.event(Some(id), ev, &mut CxDesk(cx));
            self.pump_edit(cx);
            return;
        }
        let text = cx.field_text(crate::edit::TEXT_FIELD).map(str::to_owned);
        self.editors.event(Some(id), ev, text, &mut CxDesk(cx));
        self.pump_edit(cx);
    }

    fn window_close_requested(&mut self, id: WindowId, cx: &mut AppCx<'_>) -> bool {
        let closes = if self.trims.get(Some(id)).is_some() {
            self.trims.close_requested(id, &mut CxDesk(cx))
        } else {
            self.editors.close_requested(id, &mut CxDesk(cx))
        };
        self.pump_edit(cx);
        closes
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        self.editors.window_closed(id);
        self.trims.window_closed(id);
        self.pump_edit(cx);
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        let window = cx.window();
        if self.trims.get(window).is_some() {
            self.trims.dismissed(window, &mut CxDesk(cx));
            self.pump_edit(cx);
            return;
        }
        if self.editors.get(window).is_some() {
            self.editors.dismissed(window, &mut CxDesk(cx));
            self.pump_edit(cx);
            return;
        }
        if self.dialog.as_ref().is_some_and(Dialog::dismissable) {
            self.dialog = None;
            cx.redraw();
        }
    }

    fn accepts_drop(&self, key: Key) -> bool {
        drop::accepts(key)
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let (TAG_COVER, Some(cover), Some(Dialog::Data(data))) =
            (tag, paths.into_iter().next(), self.dialog.as_mut())
        else {
            return;
        };
        data.busy = true;
        let path = data.path.clone();
        self.dialog_job(Job::Cover { path, cover });
        cx.redraw();
    }
}

/// The editors' view of the window a handler serves.
struct CxDesk<'a, 'b>(&'a mut AppCx<'b>);

impl Desk for CxDesk<'_, '_> {
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId {
        self.0.open_window(spec)
    }

    fn raise(&mut self, id: WindowId) {
        self.0.raise_window(id);
    }

    fn close(&mut self, id: WindowId) {
        self.0.close_window(id);
    }

    fn focus(&mut self, key: Key) {
        self.0.focus(key);
    }

    fn notice(&mut self, text: String, error: bool) {
        self.0.show_notice(if error {
            error_notice(text)
        } else {
            info_notice(text)
        });
    }

    fn start_drag(&mut self, key: Key, bytes: Vec<u8>) -> bool {
        self.0.start_drag(key, DROP_URI_LIST, bytes)
    }
}

fn info_notice(text: String) -> Notice {
    Notice {
        icon: "info",
        text,
        kind: NoticeKind::Info,
    }
}

fn error_notice(text: String) -> Notice {
    Notice {
        icon: "circle-alert",
        text,
        kind: NoticeKind::Error,
    }
}
