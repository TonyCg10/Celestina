//! A document window's state (`DocState`): pages at a scale, zoom and fit, the
//! gliding 2-D offset, current page, dark reading, the tiles of its worker, and
//! the text, links, outline, search and selection over the pages, and its
//! edit session.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    ops::Range,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use calcita_core::annot::{Point, Rect};
use calcita_core::{
    reading::Reading,
    zoom::{self, ZoomMode},
};
use calcita_render::{OpenError, PageText, Raster};
use celestina_app::{controls::ImageHandle, TickCx};
use celestina_paint::Theme;
use celestina_tokens::{
    generated::{motion as motion_tokens, spacing},
    Density, Metrics, Roundness,
};
use celestina_ui::MotionMs;
use celestina_ui::{
    EditorId, FieldId, Glide, Key, PointerButton, PointerEvent, PointerPhase, Scroll, ONE_UI,
};

use crate::{
    bar::{self, BarState},
    canvas,
    edit::{self, Editing},
    links::{self, Links},
    outline::{self, Outline},
    reading::{self, PAPER_SIDE},
    search::{self, Search},
    selection::{self, Selection},
    tiles::{self, rgba_bytes, Gpu, Lru, TileKey, CPU_BUDGET, GPU_BUDGET},
    tools,
    worker::{self, wipe, Answer, EditWork, Job, Post, Reply, Request, Worker},
};

/// Between pages, and around them. Token candidate.
pub const PAGE_GAP: f32 = 12.0;
/// Taken from the view's width (and height) before fitting.
// style: allow the fit geometry, used without a theme
pub const FIT_MARGIN: f32 = spacing::XL;
/// Tiles this far above and below the view are drawn ahead.
pub const RING: f32 = 256.0;
/// A tile that takes longer is dropped and its worker restarted.
pub const WATCHDOG: Duration = Duration::from_secs(2);
/// Touchpad px of Ctrl+scroll that make one zoom step.
const WHEEL_STEP: f32 = 50.0;
const MIN_SCALE: f32 = 0.05;
/// A page longer than this on a side is drawn shrunk (`calcita_render::Limits`).
const MAX_PAGE_PT: f32 = 14_400.0;
/// A text job or search slice that takes longer counts as a stuck worker
/// (one hostile page's text can take seconds to build).
pub const TEXT_WATCHDOG: Duration = Duration::from_secs(10);
/// Page texts kept; the farthest from the current page go first.
const TEXT_PAGES: usize = 32;

/// A page's size in points, `/Rotate` applied and clamped as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageGeom {
    pub size: (f32, f32),
}

impl PageGeom {
    pub fn new((w, h): (f32, f32)) -> PageGeom {
        let ok = |v: f32| if v.is_finite() && v > 0.0 { v } else { 1.0 };
        let (w, h) = (ok(w), ok(h));
        let longest = w.max(h);
        let shrink = if longest > MAX_PAGE_PT {
            MAX_PAGE_PT / longest
        } else {
            1.0
        };
        PageGeom {
            size: (w * shrink, h * shrink),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Opening,
    Ready,
    Failed(OpenError),
    /// The worker died twice: the window shows the error card.
    Dead,
}

/// One axis of the offset: where it goes and where it shows.
#[derive(Clone, Copy, Debug, Default)]
struct Axis {
    scroll: Scroll,
    glide: Glide,
    shown: f32,
}

impl Axis {
    fn extent(&mut self, content: f32, view: f32) {
        self.scroll.set_extent(content, view);
        if !self.glide.is_moving() {
            self.shown = self.scroll.offset();
        }
    }

    fn target(&self) -> f32 {
        self.scroll.offset()
    }

    fn jump(&mut self, to: f32) {
        self.scroll.wheel(to - self.scroll.offset());
        self.glide = Glide::Rest;
        self.shown = self.scroll.offset();
    }

    fn ease_by(&mut self, by: f32) {
        if self.scroll.wheel(by) {
            self.glide = Glide::ease(self.shown);
        }
    }

    fn step(&mut self, now: Instant, reduced: bool) -> bool {
        let (shown, more) = self.glide.step(&mut self.scroll, now, reduced);
        self.shown = shown;
        more
    }
}

/// A point of a page: its index and points from its top left corner.
type DocPoint = (usize, f32, f32);

/// What the window must do for the document beyond drawing it again; the
/// window drains them with [`DocState::take_effects`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocEffect {
    Focus(Key),
    /// Offer the text to the clipboard (`AppCx::copy`).
    Copy(String),
    /// Open the URL (http, https or mailto) through `links::XdgOpen`.
    OpenExternal(String),
    /// Replace the text of a field (`Fields::set_text`).
    SetField(FieldId, String),
    /// Replace the text of an editor (`TextEditor`), as a card opens.
    SetEditor(EditorId, String),
    /// Tell the person (`AppCx::show_notice`); `error` marks a refusal.
    Notice {
        text: String,
        error: bool,
    },
    /// Open the save menu ([`edit::save_menu`]) under the node keyed so.
    SaveMenu(Key),
    /// The document now lives at this path (a copy saved beside): the
    /// window's title and recents follow.
    Moved(PathBuf),
    /// The window may close now (the question before it was answered).
    Close,
}

/// What the held button of the canvas does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    /// A middle drag pans from `start` (the offset at `from`).
    Pan { from: (f32, f32), start: (f32, f32) },
    /// A left drag selects text.
    Select,
    /// Pressed on link `.1` of page `.0`: a release on it follows it.
    Link((usize, usize)),
    /// In edit mode the left drag belongs to the armed tool.
    Edit,
}

/// The state of one document window.
pub struct DocState {
    pub path: PathBuf,
    pub pages: Vec<PageGeom>,
    pub zoom: ZoomMode,
    /// 0-based; the page at a third of the view, or the one gone to.
    pub page: usize,
    pub dark: bool,
    /// What the page field holds while it is being typed in.
    pub typed: Option<String>,
    pub page_error: Option<&'static str>,
    pub status: Status,
    scale: f32,
    /// The window's duration ladder.
    motion: MotionMs,
    /// The scale before the last change, whose tiles stand in meanwhile.
    prev_scale: Option<f32>,
    /// Device pixels per logical pixel; tiles render at `scale * dpr`.
    dpr: f32,
    viewport: (f32, f32),
    x: Axis,
    y: Axis,
    gen: u64,
    bytes: Arc<[u8]>,
    /// Kept for the restart; wiped on drop.
    password: String,
    post: Option<Post>,
    worker: Option<Worker>,
    epoch: u32,
    restarts: u8,
    cpu: Lru<TileKey, Arc<Raster>>,
    gpu: Lru<(TileKey, bool), ImageHandle>,
    failed: HashSet<TileKey>,
    last_batch: Vec<Request>,
    pending_reading: Option<Reading>,
    paper: [Option<ImageHandle>; 2],
    wheel_rest: f32,
    press: Option<Press>,
    pub search: Search,
    /// The theme's metrics of the last view, for what is built or followed
    /// without a `ViewCx`.
    pub metrics: Cell<Metrics>,
    pub selection: Selection,
    pub outline: Outline,
    pub links: Links,
    pub edit: Editing,
    texts: HashMap<usize, Arc<PageText>>,
    /// Jobs asked of this worker and not yet answered or dropped.
    asked: HashSet<Job>,
    effects: Vec<DocEffect>,
    /// Uploads of redrawn pages, released on the next [`DocState::images`].
    orphans: Vec<ImageHandle>,
    fade_pending: bool,
    fade_until: Option<Instant>,
    fading: bool,
    /// The last zoom step still running, drawn as the layout of the new
    /// scale shrunk back to the old one about the zoom's anchor.
    zoom_run: Option<ZoomRun>,
    /// The next rescale is a zoom step the person made: it glides.
    zoom_glides: bool,
    /// The scale the layout of the new one is drawn at, 1 at rest.
    zoom_shown: f32,
    /// The time of the last frame stepped.
    clock: Option<Instant>,
    /// Tiles uploaded since the last step, whose fade starts there.
    fresh: Vec<(TileKey, bool)>,
    /// When each tile still fading in began.
    born: HashMap<(TileKey, bool), Instant>,
}

/// A zoom step on its way: from `from` (the scale the new layout is drawn
/// at to look like the old one) to 1, about `anchor` in view px.
#[derive(Clone, Copy, Debug)]
struct ZoomRun {
    from: f32,
    anchor: (f32, f32),
    start: Option<Instant>,
}

impl std::fmt::Debug for DocState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocState")
            .field("path", &self.path)
            .field("pages", &self.pages.len())
            .field("status", &self.status)
            .field("page", &self.page)
            .field("zoom", &self.zoom)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

impl Drop for DocState {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.password));
    }
}

impl DocState {
    fn blank(path: PathBuf, bytes: Arc<[u8]>, password: String, post: Option<Post>) -> DocState {
        DocState {
            path,
            pages: Vec::new(),
            zoom: ZoomMode::FitWidth,
            page: 0,
            dark: false,
            typed: None,
            page_error: None,
            status: Status::Opening,
            scale: 1.0,
            prev_scale: None,
            dpr: 1.0,
            viewport: (0.0, 0.0),
            x: Axis::default(),
            y: Axis::default(),
            gen: 0,
            bytes,
            password,
            post,
            worker: None,
            epoch: 0,
            restarts: 0,
            cpu: Lru::new(CPU_BUDGET),
            gpu: Lru::new(GPU_BUDGET),
            failed: HashSet::new(),
            last_batch: Vec::new(),
            pending_reading: None,
            paper: [None, None],
            wheel_rest: 0.0,
            press: None,
            search: Search::default(),
            metrics: Cell::new(Metrics::of(Density::default(), Roundness::default())),
            selection: Selection::default(),
            outline: Outline::default(),
            links: Links::default(),
            edit: Editing::default(),
            texts: HashMap::new(),
            asked: HashSet::new(),
            effects: Vec::new(),
            orphans: Vec::new(),
            fade_pending: false,
            fade_until: None,
            fading: false,
            zoom_run: None,
            zoom_glides: false,
            zoom_shown: 1.0,
            clock: None,
            motion: Theme::dark().motion,
            fresh: Vec::new(),
            born: HashMap::new(),
        }
    }

    /// Opens `bytes` on a worker of its own; its replies go to `post` and
    /// come back through [`DocState::take`].
    pub fn open(path: PathBuf, bytes: Arc<[u8]>, password: String, post: Post) -> DocState {
        let mut doc = DocState::blank(path, bytes, password, Some(post));
        doc.spawn();
        doc
    }

    /// A document already measured, with no worker: the bench's.
    pub fn with_pages(path: PathBuf, sizes: &[(f32, f32)]) -> DocState {
        let mut doc = DocState::blank(path, Arc::from(Vec::new()), String::new(), None);
        doc.opened(sizes);
        doc
    }

    fn spawn(&mut self) {
        let Some(post) = self.post.clone() else {
            return;
        };
        match Worker::spawn(self.epoch, self.bytes.clone(), self.password.clone(), post) {
            Ok(worker) => self.worker = Some(worker),
            Err(_) => self.status = Status::Dead,
        }
    }

    fn opened(&mut self, sizes: &[(f32, f32)]) {
        self.pages = sizes.iter().map(|&size| PageGeom::new(size)).collect();
        self.status = Status::Ready;
        match self.pending_reading.take() {
            Some(reading) => self.restore(reading),
            None => self.refit(),
        }
    }

    /// The factor the pages are drawn at.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn viewport(&self) -> (f32, f32) {
        self.viewport
    }

    /// Where the view is going, in content px.
    pub fn offset(&self) -> (f32, f32) {
        (self.x.target(), self.y.target())
    }

    /// Where the view shows now, gliding to [`DocState::offset`].
    pub fn shown(&self) -> (f32, f32) {
        (self.x.shown, self.y.shown)
    }

    pub fn generation(&self) -> u64 {
        self.gen
    }

    fn widest(&self) -> f32 {
        self.pages.iter().map(|p| p.size.0).fold(1.0, f32::max)
    }

    /// The pages and their gaps, in px at the current scale.
    pub fn content_size(&self) -> (f32, f32) {
        let s = self.scale;
        let w = (self.widest() * s + 2.0 * PAGE_GAP).max(self.viewport.0);
        let h = self
            .pages
            .iter()
            .map(|p| p.size.1 * s + PAGE_GAP)
            .sum::<f32>()
            + PAGE_GAP;
        (w, h)
    }

    /// Each page's top in content px.
    pub fn page_tops(&self) -> Vec<f32> {
        let mut top = PAGE_GAP;
        self.pages
            .iter()
            .map(|p| {
                let at = top;
                top += p.size.1 * self.scale + PAGE_GAP;
                at
            })
            .collect()
    }

    /// Every page's rect (x, y, w, h) in content px.
    pub fn page_rects(&self) -> Vec<(f32, f32, f32, f32)> {
        let width = self.content_size().0;
        let mut top = PAGE_GAP;
        self.pages
            .iter()
            .map(|p| {
                let (w, h) = (p.size.0 * self.scale, p.size.1 * self.scale);
                let rect = ((width - w) / 2.0, top, w, h);
                top += h + PAGE_GAP;
                rect
            })
            .collect()
    }

    /// Page `index`'s rect (x, y, w, h) in content px.
    pub fn page_rect(&self, index: usize) -> Option<(f32, f32, f32, f32)> {
        self.page_rects().get(index).copied()
    }

    /// The view px where point (`u`, `v`) of `page` (in points) shows now.
    pub fn to_view(&self, page: usize, (u, v): (f32, f32)) -> Option<(f32, f32)> {
        let (x, y, _, _) = self.page_rect(page)?;
        Some((
            x + u * self.scale - self.x.shown,
            y + v * self.scale - self.y.shown,
        ))
    }

    /// The view rect (x, y, w, h) of `rect` (points) of `page`, as it shows now.
    pub fn to_view_rect(&self, page: usize, rect: &Rect) -> Option<(f32, f32, f32, f32)> {
        let (x, y) = self.to_view(page, (rect.x0 as f32, rect.y0 as f32))?;
        let s = self.scale;
        Some((
            x,
            y,
            (rect.x1 - rect.x0) as f32 * s,
            (rect.y1 - rect.y0) as f32 * s,
        ))
    }

    /// The page under view px `at` (as it shows now) and the point there,
    /// in the page's points; outside the view too, as a drag reports it.
    pub fn page_point(&self, (vx, vy): (f32, f32)) -> Option<(usize, Point)> {
        let (page, u, v) = self.doc_point((self.x.shown + vx, self.y.shown + vy))?;
        Some((
            page,
            Point {
                x: f64::from(u),
                y: f64::from(v),
            },
        ))
    }

    /// The pages the view at the target offset meets.
    pub fn visible_pages(&self) -> Range<usize> {
        let (oy, vh) = (self.y.target(), self.viewport.1);
        if vh <= 0.0 {
            return 0..0;
        }
        let rects = self.page_rects();
        let first = rects.iter().position(|r| r.1 + r.3 > oy);
        let Some(first) = first else {
            return 0..0;
        };
        let end = rects
            .iter()
            .rposition(|r| r.1 < oy + vh)
            .map_or(first, |i| i + 1);
        first..end.max(first)
    }

    /// Moves the least that shows `rect` (points) of `page`; a rect out of
    /// the view comes in at a third of it.
    pub fn show_rect(&mut self, page: usize, rect: &Rect) {
        let Some((x, y, _, _)) = self.page_rect(page) else {
            return;
        };
        let s = self.scale;
        let (left, right) = (x + rect.x0 as f32 * s, x + rect.x1 as f32 * s);
        let (top, bottom) = (y + rect.y0 as f32 * s, y + rect.y1 as f32 * s);
        let (ox, oy) = self.offset();
        let (vw, vh) = self.viewport;
        let ny = if top < oy || bottom > oy + vh {
            top - vh / 3.0
        } else {
            oy
        };
        let nx = if left < ox || right > ox + vw {
            (left + right - vw) / 2.0
        } else {
            ox
        };
        if (nx, ny) != (ox, oy) {
            self.pan_to((nx, ny));
        }
    }

    /// Shows page `index` with its point `at` (points) at the view's top.
    pub fn go_to_point(&mut self, index: usize, at: Option<Point>) {
        self.go_to(index);
        if let (Some(at), Some((_, y, _, _))) = (at, self.page_rect(index)) {
            let (ox, _) = self.offset();
            self.pan_to((ox, y + at.y as f32 * self.scale));
        }
    }

    /// The text of `page`, once its worker read it.
    pub fn text_of(&self, page: usize) -> Option<&Arc<PageText>> {
        self.texts.get(&page)
    }

    /// Asks the worker for `job` once (until it is answered or the worker
    /// restarts).
    pub fn ask(&mut self, job: Job) {
        if !self.asked.insert(job) {
            return;
        }
        if let Some(worker) = &self.worker {
            worker.job(job);
        }
    }

    /// Whether `job` was asked and is not answered yet.
    pub fn asking(&self, job: Job) -> bool {
        self.asked.contains(&job)
    }

    /// Starts search `id` for `query` on the worker, or stops it.
    pub fn ask_search(&self, run: Option<(u64, String)>) {
        if let Some(worker) = &self.worker {
            worker.search(run);
        }
    }

    /// Hands edit work to the worker; the bench, which has none, does it in
    /// place.
    pub fn ask_edit(&mut self, work: EditWork) {
        if let Some(worker) = &self.worker {
            worker.edit(work);
        } else if self.post.is_none() {
            let (answer, _) = worker::edit_answer(work);
            self.take(Reply {
                epoch: self.epoch,
                answer,
            });
        }
    }

    /// The bytes a restarted worker opens: the copy drawn now.
    pub fn set_bytes(&mut self, bytes: Arc<[u8]>) {
        self.bytes = bytes;
    }

    /// Forgets the tiles of `pages` (every page for `None`), drawn before an
    /// edit, and asks for them again.
    pub fn purge_pages(&mut self, pages: Option<&HashSet<usize>>) {
        let hit = |page: usize| pages.is_none_or(|p| p.contains(&page));
        self.cpu.remove_where(|k| hit(k.page));
        let gone = self.gpu.remove_where(|(k, _)| hit(k.page));
        self.orphans.extend(gone);
        self.failed.retain(|k| !hit(k.page));
        self.last_batch.clear();
        self.request_tiles();
    }

    pub fn effect(&mut self, effect: DocEffect) {
        self.effects.push(effect);
    }

    /// What the window must do, oldest first.
    pub fn take_effects(&mut self) -> Vec<DocEffect> {
        std::mem::take(&mut self.effects)
    }

    /// What the held button does.
    pub fn press(&self) -> Option<Press> {
        self.press
    }

    /// The text and links of the pages in view.
    fn request_layers(&mut self) {
        for page in self.visible_pages() {
            if !self.texts.contains_key(&page) {
                self.ask(Job::Text(page));
            }
            if !self.links.known(page) {
                self.ask(Job::Links(page));
            }
        }
    }

    /// Drops the texts farthest from the current page past [`TEXT_PAGES`],
    /// keeping those a selection spans.
    fn trim_texts(&mut self) {
        if self.texts.len() <= TEXT_PAGES {
            return;
        }
        let keep = selection::pages(self);
        let mut pages: Vec<usize> = self
            .texts
            .keys()
            .copied()
            .filter(|p| !keep.contains(p))
            .collect();
        pages.sort_by_key(|p| std::cmp::Reverse(p.abs_diff(self.page)));
        let excess = self.texts.len() - TEXT_PAGES;
        for page in pages.into_iter().take(excess) {
            self.texts.remove(&page);
        }
    }

    fn doc_point(&self, (cx, cy): (f32, f32)) -> Option<DocPoint> {
        let rects = self.page_rects();
        let index = rects
            .iter()
            .rposition(|r| r.1 <= cy + PAGE_GAP)
            .unwrap_or(0);
        let (x, y, _, _) = rects.get(index)?;
        Some((index, (cx - x) / self.scale, (cy - y) / self.scale))
    }

    fn content_point(&self, (index, u, v): DocPoint) -> Option<(f32, f32)> {
        let (x, y, _, _) = self.page_rect(index)?;
        Some((x + u * self.scale, y + v * self.scale))
    }

    fn update_extents(&mut self) {
        let (w, h) = self.content_size();
        self.x.extent(w, self.viewport.0);
        self.y.extent(h, self.viewport.1);
    }

    fn fit_scale(&self, mode: ZoomMode) -> f32 {
        let (vw, vh) = self.viewport;
        if vw <= 0.0 || vh <= 0.0 || self.pages.is_empty() {
            return match mode {
                ZoomMode::Free(factor) => factor,
                _ => 1.0,
            };
        }
        let room = |v: f32| (v - FIT_MARGIN).max(1.0);
        let fitted = match mode {
            ZoomMode::Free(factor) => return factor,
            ZoomMode::FitWidth => room(vw) / self.widest(),
            ZoomMode::FitPage => {
                let size = self.pages.get(self.page).map_or((1.0, 1.0), |p| p.size);
                (room(vw) / size.0).min(room(vh) / size.1)
            }
        };
        fitted.max(MIN_SCALE)
    }

    /// Draws at `scale`, the doc point under `from` (view px, before) shown
    /// under `to` (view px, after).
    fn rescale(&mut self, scale: f32, from: (f32, f32), to: (f32, f32)) {
        let (ox, oy) = self.offset();
        let anchor = self.doc_point((ox + from.0, oy + from.1));
        let glides = std::mem::take(&mut self.zoom_glides);
        if scale != self.scale {
            let ratio = scale / self.scale;
            self.zoom_run = (glides && ratio.is_finite() && ratio > 0.0).then(|| ZoomRun {
                from: self.zoom_shown / ratio,
                anchor: to,
                start: None,
            });
            self.zoom_shown = self.zoom_run.map_or(1.0, |run| run.from);
            self.prev_scale = Some(self.scale);
            self.scale = scale;
            self.gen += 1;
        }
        self.update_extents();
        if let Some(point) = anchor.and_then(|p| self.content_point(p)) {
            self.x.jump(point.0 - to.0);
            self.y.jump(point.1 - to.1);
        }
        self.page = self.page_at_third();
        self.request_tiles();
    }

    fn refit(&mut self) {
        let scale = self.fit_scale(self.zoom);
        let top = (self.viewport.0 / 2.0, 0.0);
        self.rescale(scale, top, top);
    }

    /// Fit width, fit page or a free factor, keeping the view's top.
    pub fn set_mode(&mut self, mode: ZoomMode) {
        self.zoom = mode;
        let page = self.page;
        self.refit();
        if !matches!(mode, ZoomMode::Free(_)) {
            self.go_to(page);
        }
    }

    /// One step of the ladder from the drawn factor, about the view's centre.
    pub fn zoom_step(&mut self, larger: bool) {
        self.zoom = bar::stepped(self.scale, larger);
        self.zoom_glides = true;
        let centre = (self.viewport.0 / 2.0, self.viewport.1 / 2.0);
        let scale = self.fit_scale(self.zoom);
        self.rescale(scale, centre, centre);
    }

    /// `steps` of the ladder (positive larger) about `at`, view px.
    pub fn zoom_at(&mut self, steps: i32, at: (f32, f32)) -> bool {
        let mut factor = self.scale;
        for _ in 0..steps.unsigned_abs() {
            factor = if steps > 0 {
                zoom::zoom_in(factor)
            } else {
                zoom::zoom_out(factor)
            };
        }
        if factor == self.scale {
            return false;
        }
        self.zoom = ZoomMode::Free(factor);
        self.zoom_glides = true;
        self.rescale(factor, at, at);
        true
    }

    /// The view's new size: a fitted zoom fits again, the top stays.
    pub fn set_viewport(&mut self, size: (f32, f32)) -> bool {
        if size == self.viewport || !(size.0 > 0.0 && size.1 > 0.0) {
            return false;
        }
        let first = self.viewport.0 <= 0.0;
        let from = (self.viewport.0 / 2.0, 0.0);
        self.viewport = size;
        let scale = self.fit_scale(self.zoom);
        self.rescale(scale, from, (size.0 / 2.0, 0.0));
        if first {
            self.go_to(self.page);
        }
        true
    }

    /// The page under a line a third down the view, or the last once the
    /// end is reached.
    pub fn page_at_third(&self) -> usize {
        let count = self.pages.len();
        if count == 0 {
            return 0;
        }
        let oy = self.y.target();
        let max = self.content_size().1 - self.viewport.1;
        if max > 0.0 && oy >= max - 1.0 {
            return count - 1;
        }
        let line = oy + self.viewport.1 / 3.0;
        self.page_tops()
            .iter()
            .rposition(|top| *top <= line)
            .unwrap_or(0)
    }

    /// Shows page `index` at the view's top.
    pub fn go_to(&mut self, index: usize) {
        let Some(top) = self.page_tops().get(index).copied() else {
            return;
        };
        self.page = index;
        self.y.jump(top - PAGE_GAP);
        self.request_tiles();
    }

    /// Moves by (`dx`, `dy`) px; `glide` eases it as a wheel notch does.
    pub fn scroll_by(&mut self, dx: f32, dy: f32, glide: bool) {
        if glide {
            self.x.ease_by(dx);
            self.y.ease_by(dy);
        } else {
            let (ox, oy) = self.offset();
            self.x.jump(ox + dx);
            self.y.jump(oy + dy);
        }
        self.page = self.page_at_third();
        self.request_tiles();
    }

    /// The page field's text: goes there, or says why not.
    pub fn submit_page(&mut self, text: &str) -> Result<(), &'static str> {
        let count = u32::try_from(self.pages.len()).unwrap_or(u32::MAX);
        let current = u32::try_from(self.page + 1).unwrap_or(u32::MAX);
        match bar::go_to(text, current, count) {
            Ok(page) => {
                self.typed = None;
                self.page_error = None;
                self.go_to(page.saturating_sub(1) as usize);
                Ok(())
            }
            Err(why) => {
                self.page_error = Some(why);
                Err(why)
            }
        }
    }

    pub fn toggle_dark(&mut self) {
        if edit::editing(self) {
            return;
        }
        self.dark = !self.dark;
        self.fade_pending = true;
    }

    /// The cross-fade runs (both rasters are kept uploaded).
    pub fn fading(&self) -> bool {
        self.fading
    }

    /// Advances the glide and the fade to `now`; whether another frame is due.
    pub fn step(&mut self, now: Instant, reduced: bool) -> bool {
        self.clock = Some(now);
        let notch = self.motion.ms(motion_tokens::WHEEL_GLIDE_MS);
        self.x.scroll.set_glide(notch);
        self.y.scroll.set_glide(notch);
        let mut moving = self.x.step(now, reduced) | self.y.step(now, reduced);
        moving |= self.step_zoom(now, reduced);
        moving |= self.step_tiles(now);
        if self.fade_pending {
            self.fade_pending = false;
            self.fade_until = Some(now + self.motion.normal_time());
        }
        self.fading = !reduced && self.fade_until.is_some_and(|until| now < until);
        moving || self.fading
    }

    fn step_zoom(&mut self, now: Instant, reduced: bool) -> bool {
        let Some(mut run) = self.zoom_run else {
            return false;
        };
        let start = *run.start.get_or_insert(now);
        let done = now.saturating_duration_since(start).as_secs_f32()
            / self.motion.normal_time().as_secs_f32();
        if reduced || done.is_nan() || done >= 1.0 {
            self.zoom_run = None;
            self.zoom_shown = 1.0;
            return false;
        }
        self.zoom_shown = run.from + (1.0 - run.from) * ONE_UI.eval(done);
        self.zoom_run = Some(run);
        true
    }

    fn step_tiles(&mut self, now: Instant) -> bool {
        for key in self.fresh.drain(..) {
            self.born.insert(key, now);
        }
        let fade = self.motion.exit_time();
        self.born
            .retain(|_, born| now.saturating_duration_since(*born) < fade);
        !self.born.is_empty()
    }

    /// The scale the layout is drawn at and the point it grows about, while
    /// a zoom step runs.
    pub fn zoom_pose(&self) -> Option<(f32, (f32, f32))> {
        self.zoom_run.map(|run| (self.zoom_shown, run.anchor))
    }

    /// How opaque the tile `key` is: a tile just uploaded comes in over
    /// the departure step.
    pub fn tile_alpha(&self, key: TileKey, dark: bool) -> f32 {
        if self.fresh.contains(&(key, dark)) {
            return 0.0;
        }
        match (self.born.get(&(key, dark)), self.clock) {
            (Some(born), Some(now)) => (now.saturating_duration_since(*born).as_secs_f32()
                / self.motion.exit_time().as_secs_f32())
            .clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    /// The canvas's pointer: Ctrl+wheel zooms about the pointer, the wheel
    /// scrolls (Shift sideways), a middle drag pans, a left drag selects
    /// text, a left click on a link follows it, a motion hovers links.
    /// Whether the view changed.
    pub fn pointer(&mut self, ev: &PointerEvent) -> bool {
        match ev.phase {
            PointerPhase::Wheel { dy, notches, .. } if ev.mods.ctrl => {
                let steps = if notches != 0.0 {
                    -(notches.signum() * notches.abs().round().max(1.0)) as i32
                } else {
                    self.wheel_rest += dy;
                    let steps = (self.wheel_rest / WHEEL_STEP).trunc();
                    self.wheel_rest -= steps * WHEEL_STEP;
                    -(steps as i32)
                };
                steps != 0 && self.zoom_at(steps, ev.pos)
            }
            PointerPhase::Wheel { dx, dy, notches } => {
                let (dx, dy) = if ev.mods.shift {
                    (dx + dy, 0.0)
                } else {
                    (dx, dy)
                };
                let before = self.offset();
                self.scroll_by(dx, dy, notches != 0.0);
                self.offset() != before
            }
            PointerPhase::Press => match ev.button {
                Some(PointerButton::Middle) => {
                    self.press = Some(Press::Pan {
                        from: ev.pos,
                        start: self.offset(),
                    });
                    true
                }
                Some(PointerButton::Left) if edit::editing(self) => {
                    self.press = Some(Press::Edit);
                    tools::press(self, ev)
                }
                Some(PointerButton::Left) => {
                    if let Some(link) = links::link_at(self, ev.pos) {
                        self.press = Some(Press::Link(link));
                        return false;
                    }
                    self.press = Some(Press::Select);
                    selection::press(self, ev)
                }
                _ => false,
            },
            PointerPhase::Drag => match self.press {
                Some(Press::Pan { from, start }) => {
                    self.pan_to((start.0 - (ev.pos.0 - from.0), start.1 - (ev.pos.1 - from.1)));
                    true
                }
                Some(Press::Select) => selection::drag(self, ev.pos),
                Some(Press::Edit) => tools::drag(self, ev.pos),
                _ => false,
            },
            PointerPhase::Release => match self.press.take() {
                Some(Press::Pan { .. }) => true,
                Some(Press::Select) => true,
                Some(Press::Link(link)) => {
                    links::link_at(self, ev.pos) == Some(link) && links::follow(self, link)
                }
                Some(Press::Edit) => tools::release(self, ev.pos),
                None => false,
            },
            PointerPhase::Cancel => match self.press.take() {
                Some(Press::Pan { start, .. }) => {
                    self.pan_to(start);
                    true
                }
                Some(Press::Select) => selection::clear(self),
                Some(Press::Edit) => tools::cancel(self),
                _ => false,
            },
            PointerPhase::Enter | PointerPhase::Move if edit::editing(self) => false,
            PointerPhase::Enter | PointerPhase::Move => links::hover(self, ev.pos),
            PointerPhase::Leave => links::unhover(self),
            PointerPhase::Letter(_) => false,
        }
    }

    fn pan_to(&mut self, (x, y): (f32, f32)) {
        self.x.jump(x);
        self.y.jump(y);
        self.page = self.page_at_third();
        self.request_tiles();
    }

    /// Page, zoom and mode as they were left; held until the pages are known.
    pub fn restore(&mut self, reading: Reading) {
        if self.status != Status::Ready {
            self.pending_reading = Some(reading);
            return;
        }
        self.zoom = reading.zoom;
        self.dark = reading.dark;
        let last = self.pages.len().saturating_sub(1);
        let page = (reading.page.max(1) as usize - 1).min(last);
        self.page = page;
        self.refit();
        self.go_to(page);
    }

    /// What is recorded on close.
    pub fn reading(&self) -> Reading {
        reading::reading_of(self.page, self.zoom, edit::reading_dark(self))
    }

    /// The tiles of the view at `offset`, grown by `ring` px above and below.
    pub fn tiles_at(&self, offset: (f32, f32), ring: f32) -> Vec<TileKey> {
        let (vw, vh) = self.viewport;
        if vw <= 0.0 || vh <= 0.0 {
            return Vec::new();
        }
        let (top, bottom) = (offset.1 - ring, offset.1 + vh + ring);
        let mut out = Vec::new();
        for (index, (page, (x, y, _, h))) in self.pages.iter().zip(self.page_rects()).enumerate() {
            if y + h <= top {
                continue;
            }
            if y >= bottom {
                break;
            }
            let render = self.scale * self.dpr;
            let px = tiles::page_px(page.size, render);
            let d = self.dpr;
            let area = (
                (offset.0 - x) * d,
                (top - y) * d,
                (offset.0 + vw - x) * d,
                (bottom - y) * d,
            );
            out.extend(tiles::tiles_in(index, render, px, area));
        }
        out
    }

    fn request_of(&self, key: TileKey) -> Option<Request> {
        let page = self.pages.get(key.page)?;
        Some(Request {
            gen: self.gen,
            page: key.page,
            scale: key.scale(),
            region: key.region(tiles::page_px(page.size, key.scale())),
        })
    }

    /// Asks the worker for the missing tiles of the view, then of the ring.
    pub fn request_tiles(&mut self) {
        if self.status != Status::Ready {
            return;
        }
        self.request_layers();
        let visible = self.tiles_at(self.offset(), 0.0);
        let ring = self.tiles_at(self.offset(), RING);
        let busy = self.worker.as_ref().and_then(Worker::busy).map(|(r, _)| r);
        let mut batch: Vec<Request> = Vec::new();
        for key in visible.into_iter().chain(ring) {
            let held = self.cpu.contains(&key)
                || (self.gpu.contains(&(key, false))
                    && (!self.dark || self.gpu.contains(&(key, true))));
            if held || self.failed.contains(&key) {
                continue;
            }
            if let Some(request) = self.request_of(key) {
                if Some(request) != busy && !batch.contains(&request) {
                    batch.push(request);
                }
            }
        }
        if batch == self.last_batch {
            return;
        }
        if let Some(worker) = &self.worker {
            worker.ask(self.gen, batch.clone());
        }
        self.last_batch = batch;
    }

    /// The batch last asked of the worker.
    pub fn asked(&self) -> &[Request] {
        &self.last_batch
    }

    /// Bytes held by the raster cache and by the uploads.
    pub fn held_bytes(&self) -> (usize, usize) {
        (self.cpu.bytes(), self.gpu.bytes())
    }

    /// Whether the raster of `key` is kept.
    pub fn has_raster(&self, key: &TileKey) -> bool {
        self.cpu.contains(key)
    }

    /// The raster of `key`, when kept.
    pub fn raster(&self, key: &TileKey) -> Option<Arc<Raster>> {
        self.cpu.peek(key).cloned()
    }

    /// The upload of `key`, plain or `dark`.
    pub fn upload_of(&self, key: TileKey, dark: bool) -> Option<ImageHandle> {
        self.gpu.peek(&(key, dark)).copied()
    }

    pub fn paper_of(&self, dark: bool) -> Option<ImageHandle> {
        self.paper[usize::from(dark)]
    }

    /// Device pixels per logical pixel the tiles are rendered for.
    pub fn dpr(&self) -> f32 {
        self.dpr
    }

    /// Follows the window's device scale; whether it changed. Tiles of the
    /// old one are keyed apart and age out, and none stand in at another
    /// density.
    pub fn set_dpr(&mut self, dpr: f32) -> bool {
        if dpr.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || dpr == self.dpr {
            return false;
        }
        self.dpr = dpr;
        self.prev_scale = None;
        // Replies drawn for the old density must not land.
        self.gen += 1;
        self.request_tiles();
        true
    }

    /// The scale whose tiles stand in while the current one's arrive.
    pub fn previous_scale(&self) -> Option<f32> {
        self.prev_scale
    }

    /// A reply of the worker; whether the window should be drawn again.
    pub fn take(&mut self, reply: Reply) -> bool {
        if reply.epoch != self.epoch {
            return false;
        }
        match reply.answer {
            Answer::Opened(Ok(sizes)) => {
                if self.pages.is_empty() {
                    self.opened(&sizes);
                } else {
                    self.last_batch.clear();
                    self.request_tiles();
                }
                true
            }
            Answer::Opened(Err(error)) => {
                self.status = if self.pages.is_empty() {
                    Status::Failed(error)
                } else {
                    Status::Dead
                };
                self.worker = None;
                true
            }
            Answer::Tile { request, raster } => {
                if request.gen != self.gen {
                    return false;
                }
                let key = TileKey::new(
                    request.page,
                    request.scale,
                    request.region.x / tiles::TILE,
                    request.region.y / tiles::TILE,
                );
                match raster {
                    Ok(raster) => {
                        let bytes = raster.rgba.len();
                        self.cpu.insert(key, Arc::new(raster), bytes);
                        let keep: HashSet<TileKey> =
                            self.tiles_at(self.offset(), 0.0).into_iter().collect();
                        self.cpu.evict(|k| keep.contains(k));
                    }
                    Err(_) => {
                        self.failed.insert(key);
                    }
                }
                true
            }
            Answer::Text { page, text } => {
                self.asked.remove(&Job::Text(page));
                self.texts.insert(page, text);
                self.trim_texts();
                true
            }
            Answer::Links { page, links } => {
                self.asked.remove(&Job::Links(page));
                self.links.set(page, links);
                true
            }
            Answer::Outline(items) => {
                self.asked.remove(&Job::Outline);
                outline::take(self, items);
                true
            }
            Answer::Hits { id, hits, done } => search::take(self, id, hits, done),
            Answer::Began { session, result } => edit::began(self, session, result),
            Answer::Revised { revision, result } => edit::revised(self, revision, result),
            Answer::Saved { result, bytes } => edit::saved(self, result, bytes),
        }
    }

    /// A worker that died or is stuck past [`WATCHDOG`] on a tile is
    /// restarted once (the stuck tile shows the paper); a second death
    /// leaves the window [`Status::Dead`]. Whether anything changed.
    pub fn check_worker(&mut self, now: Instant) -> bool {
        if self.status != Status::Ready {
            return false;
        }
        let Some(worker) = &self.worker else {
            return false;
        };
        let stuck = worker
            .busy()
            .filter(|(_, since)| now.saturating_duration_since(*since) > WATCHDOG);
        let stuck_job = worker
            .job_since()
            .is_some_and(|since| now.saturating_duration_since(since) > TEXT_WATCHDOG);
        if !(worker.is_finished() || stuck.is_some() || stuck_job) {
            return false;
        }
        if let Some((request, _)) = stuck {
            self.failed.insert(TileKey::new(
                request.page,
                request.scale,
                request.region.x / tiles::TILE,
                request.region.y / tiles::TILE,
            ));
        }
        self.worker = None;
        if self.restarts >= 1 {
            self.status = Status::Dead;
            return true;
        }
        self.restarts += 1;
        self.epoch += 1;
        self.last_batch.clear();
        self.asked.clear();
        self.spawn();
        if self.outline.waiting() {
            self.ask(Job::Outline);
        }
        search::resume(self);
        edit::resume(self);
        true
    }

    /// The restarts spent (at most one).
    pub fn restarts(&self) -> u8 {
        self.restarts
    }

    #[cfg(test)]
    pub fn kill_worker(&self) {
        if let Some(worker) = &self.worker {
            worker.kill();
        }
    }

    /// Uploads the paper and the rasters of the shown tiles (filtered too
    /// while dark or fading), then trims the uploads to their budget.
    /// Whether anything new was uploaded.
    pub fn images(&mut self, gpu: &mut impl Gpu) -> bool {
        for handle in self.orphans.drain(..) {
            gpu.release(handle);
        }
        let mut any = false;
        for dark in [false, true] {
            let slot = &mut self.paper[usize::from(dark)];
            if slot.is_none() {
                *slot = gpu.upload(&reading::paper(dark), (PAPER_SIDE, PAPER_SIDE));
                any |= slot.is_some();
            }
        }
        let shown = self.tiles_at(self.shown(), 0.0);
        let variants: &[bool] = match (self.dark, self.fading) {
            (_, true) => &[false, true],
            (true, false) => &[true],
            (false, false) => &[false],
        };
        let mut keep = HashSet::new();
        for key in &shown {
            for &dark in variants {
                keep.insert((*key, dark));
                if self.gpu.get(&(*key, dark)).is_some() {
                    continue;
                }
                let Some(raster) = self.cpu.get(key) else {
                    continue;
                };
                let first = !self.gpu.contains(&(*key, !dark));
                let uploaded = if dark {
                    gpu.upload(&reading::filtered(&raster.rgba), raster.px)
                } else {
                    gpu.upload(&raster.rgba, raster.px)
                };
                if let Some(handle) = uploaded {
                    if let Some(old) = self.gpu.insert((*key, dark), handle, rgba_bytes(raster.px))
                    {
                        gpu.release(old);
                    }
                    if first {
                        self.fresh.push((*key, dark));
                    }
                    any = true;
                }
            }
        }
        for handle in self.gpu.evict(|k| keep.contains(k)) {
            gpu.release(handle);
        }
        if any {
            self.request_tiles();
        }
        any
    }

    /// Frees every upload (the window closes).
    pub fn release_all(&mut self, gpu: &mut impl Gpu) {
        for handle in self
            .gpu
            .clear()
            .into_iter()
            .chain(self.paper.iter_mut().filter_map(Option::take))
            .chain(self.orphans.drain(..))
        {
            gpu.release(handle);
        }
    }

    /// Per frame: the canvas's size from the last layout, the glide, the
    /// fade and the watchdog.
    pub fn follow(&mut self, cx: &mut TickCx<'_>) {
        if self.set_dpr(cx.scale()) {
            cx.redraw();
        }
        if let Some(rect) = cx.rect_of(canvas::canvas_key()) {
            if self.set_viewport((rect.w, rect.h)) {
                cx.redraw();
            }
        }
        let now = cx.now();
        self.motion = cx.ladder();
        if self.step(now, cx.reduced_motion()) | self.check_worker(now) {
            cx.redraw();
        }
        outline::follow(self, cx);
        tools::follow(self, cx);
    }

    /// What the bar shows of this document.
    pub fn bar_state(&self) -> BarState {
        BarState {
            name: self
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            page: u32::try_from(self.page + 1).unwrap_or(u32::MAX),
            pages: u32::try_from(self.pages.len()).unwrap_or(u32::MAX),
            typed: self.typed.clone(),
            page_error: self.page_error,
            zoom: self.zoom,
            scale: self.scale,
            search_open: self.search.open,
            outline_open: self.outline.open,
            dark: self.dark,
            editing: edit::editing(self),
        }
    }
}
