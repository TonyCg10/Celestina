//! The launcher (design §5.5, Launcher): a Haze card with a search field on
//! top and up to eight rows under it, centred on its own layer surface
//! (`celestina-overlay`, `Layer::Overlay`, anchored to every edge so it
//! fills the output, keyboard `Exclusive`). Outside the card the surface is
//! fully transparent: no dim, and the compositor blur covers the card only.
//! [`state`] is the pure query and selection, [`view`] the pure view,
//! [`commands`] the `/` switches, [`spawn`] the start of an application and
//! [`usage`] the use the ranking lifts ([`recent`] only seeds it); this file owns one open
//! launcher: its tree, its frame and its input.
//!
//! The app creates the surface on `celestina launcher toggle` and destroys
//! it on close. The launcher closes on Escape, on a launch or a switch
//! chosen with Enter or a click, on a press anywhere outside the card, and
//! on keyboard focus loss. The input region is the whole surface, so a
//! press outside the card reaches the launcher, never the window under it;
//! closing on it does not wait for the compositor to move the keyboard.
//! Nothing depends on focus-follows-mouse.
//!
//! The field holds the focus from the start, so typing goes to it; its
//! caret marks it. Up and Down move the selected row (wrapping), which then
//! also shows the focus ring: the ring appears only once the keyboard moved
//! the selection. Ctrl+V asks the runtime for the clipboard's text; the
//! input method's composition and commits and the pasted text edit the field
//! like keys do. While the launcher is open its surface asks for IME text
//! input with the caret's rectangle.
//!
//! A command's letter and a space (`/p `) turn the launcher into a search
//! [`search::Mode`]: the field is emptied, the pill shows the mode's chip and
//! the tab row the four modes. Backspace in the empty field leaves the mode
//! and puts the command back; the clear button leaves it too. There
//! Ctrl+Tab, Alt+1..Alt+4 and a click on a pill change the mode and keep the
//! query, and Ctrl+G does nothing. The files mode (`/b`) asks a worker that
//! walks the home directory, started on first entering the mode ([`lookup`]):
//! only the answer to the last query is kept, the pill's glyph turns into a
//! loader after 150 ms pending, and an answer that has not come in 5 s is no
//! longer waited for. The emoji mode (`/e`) lists its table at once. The
//! textures of the clipboard images' thumbnails are this file's: uploaded
//! while their rows show, released when they leave, and handed to a [`TextureBin`] when the launcher is dropped.
//!
//! The same overlay is the `Mod+K` selector of the minimised windows
//! (CEL-2-J, plan decision D3; [`selector`]): [`Launcher::selector`] opens
//! it over the bubbles source. There Tab and Shift+Tab move the selection
//! as Up and Down do, Enter or a click restores the selected window, and
//! Delete asks the selected window to close without closing the selector
//! (the row leaves when Melibea's next projection does; Delete edits the
//! field only while no window row is selected). Escape, a press outside the
//! card and focus loss close it as they close the launcher.

pub mod commands;
pub mod groups;
pub mod lookup;
pub mod recent;
pub mod search;
pub mod selector;
pub mod spawn;
pub mod state;
pub mod usage;
pub mod view;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use celestina_core::desktop_entry::{DesktopEntry, Locale};
use celestina_paint::{Caster, Painter, PixmapId, Rect, Role, Theme};
use celestina_ui::{
    fit_end, focus_ring, Interaction, Scroll, Tree, UiEvent, AMBIENT_FRAME, FOCUS_WIDTH, ONE_UI,
};
use celestina_wayland::{FrameCx, InputEvent, Modifiers, OutputId, SurfaceCtl, SurfaceId};

pub use commands::{commands_for, Switch};
pub use state::{AppRow, Context, LauncherState, ListView, Row, Source, Tab};

use celestina_ui::scrolling::{self, THUMB_LINGER};

use crate::bubbles::Bubbles;
use crate::clipboard::thumb::Thumb;
use crate::sheet::silhouette;
use lookup::Lookup;
use search::{
    clip::ClipHit,
    files::{FilesNews, Limits},
    windows::Place,
    Mode,
};

/// The launcher's layer-shell namespace.
pub const NAMESPACE: &str = "celestina-overlay";

const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const XKB_KEY_DELETE: u32 = 0xffff;
const XKB_KEY_BACKSPACE: u32 = 0xff08;
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;
const XKB_KEY_LOWER_G: u32 = 0x67;
const XKB_KEY_UPPER_G: u32 = 0x47;
const XKB_KEY_LOWER_V: u32 = 0x76;
const XKB_KEY_UPPER_V: u32 = 0x56;

/// How long the launcher stays open after the calculator's result is copied,
/// so the row can say "Copied" before it closes.
pub const COPY_CLOSE: Duration = Duration::from_millis(350);

/// The most cut names [`Launcher`] keeps: a few screens of grid cells.
const NAMES_KEPT: usize = 512;

/// Where the textures of a dropped launcher wait for the painter: a launcher
/// is closed in places that hold none, so its owner gives it a bin
/// ([`Launcher::set_texture_bin`]) and frees what lands there.
pub type TextureBin = Rc<RefCell<Vec<PixmapId>>>;

/// What the launcher asks the app to do; each one closes it except
/// [`LauncherAction::RequestClose`], [`LauncherAction::Copy`],
/// [`LauncherAction::ClipSelect`] and [`LauncherAction::SetView`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LauncherAction {
    /// Start this application.
    Launch(Box<DesktopEntry>),
    /// Run this switch.
    Switch(Switch),
    /// The selector: restore this minimised window.
    Restore(u64),
    /// The selector: ask this minimised window to close; the selector
    /// stays open and the row stays until Melibea's projection drops it.
    RequestClose(u64),
    /// Copy this text (the calculator's result) to the clipboard; the
    /// launcher stays open for [`COPY_CLOSE`] to say so, then finishes.
    Copy(String),
    /// Focus this open window.
    Focus(u64),
    /// Open this URL with the default browser.
    OpenUrl(String),
    /// Open this file or folder with its default application.
    OpenPath(PathBuf),
    /// Make the clipboard entry at `index` of the rows of `snapshot` the
    /// selection again; the launcher stays open for [`COPY_CLOSE`] as it
    /// does for [`LauncherAction::Copy`].
    ClipSelect { index: usize, snapshot: u64 },
    /// The author switched between the list and the grid: the app keeps the
    /// choice; the launcher stays open.
    SetView(ListView),
    /// Close without acting.
    Close,
}

impl LauncherAction {
    /// Whether the overlay closes for this action.
    #[must_use]
    pub fn closes(&self) -> bool {
        !matches!(
            self,
            LauncherAction::RequestClose(_)
                | LauncherAction::Copy(_)
                | LauncherAction::ClipSelect { .. }
                | LauncherAction::SetView(_)
        )
    }
}

/// A key chord of the launcher of applications.
#[derive(Clone, Copy)]
enum Chord {
    /// Ctrl+Tab and Ctrl+Shift+Tab: the next or previous tab.
    Step(i32),
    /// Alt+1..Alt+9: the tab at this position.
    Open(usize),
    /// Ctrl+G: the list or the grid.
    ToggleView,
}

/// One open launcher.
#[derive(Debug)]
pub struct Launcher {
    surface: SurfaceId,
    output: OutputId,
    /// The surface's logical size, (0, 0) until its first frame: the
    /// compositor sizes the surface to the output.
    size: (f32, f32),
    dpr: f32,
    theme: Theme,
    tree: Tree,
    input: Interaction,
    state: LauncherState,
    /// The view must be built again before the next layout.
    stale: bool,
    /// The keyboard moved the selection: the selected row shows the ring.
    keyboard_moved: bool,
    /// The clipboard duty runs, so the calculator row can copy.
    can_copy: bool,
    /// When the result was copied; the launcher finishes [`COPY_CLOSE`]
    /// later. Any close resets it.
    copied_at: Option<Instant>,
    /// The wait after a copy is over; taken once by [`Launcher::take_finished`].
    finished: bool,
    /// How far the list is scrolled.
    scroll: Scroll,
    /// The scroll bar shows until then: the offset last changed 800 ms
    /// before.
    thumb_until: Option<Instant>,
    /// The next layout moves the column at once (the wheel, a new answer)
    /// instead of sliding it.
    jump_next: bool,
    /// The grid's names cut to their cells, by name and width, so each
    /// rebuild measures none twice. Emptied when the theme changes and when it
    /// outgrows [`NAMES_KEPT`].
    names: HashMap<(String, u32), String>,
    /// The thumbnails whose textures `state.thumbs` holds, kept so their
    /// identities stay theirs while the textures live.
    thumb_pins: HashMap<usize, Thumb>,
    /// Where the textures go when the launcher is dropped.
    bin: TextureBin,
    /// The copy that waits is a clipboard selection, which the worker may
    /// still refuse; read through [`Launcher::awaits_selection`].
    clip_pending: bool,
    /// The files mode's search: started on first entering the mode, ended
    /// with the launcher.
    lookup: Lookup,
    /// Motion is reduced: the loader is drawn without turning.
    reduced: bool,
}

impl Drop for Launcher {
    /// The textures still held wait in the bin for whoever has the painter.
    fn drop(&mut self) {
        if self.state.thumbs.is_empty() {
            return;
        }
        match self.bin.try_borrow_mut() {
            Ok(mut bin) => bin.extend(self.state.thumbs.drain().map(|(_, id)| id)),
            Err(_) => tracing::warn!(
                textures = self.state.thumbs.len(),
                "launcher: the texture bin is in use; the thumbnails stay until exit"
            ),
        }
    }
}

impl Launcher {
    /// The launcher on `surface` of `output`, in `theme` under `reduced`
    /// motion, over `index` with the use `scores` and the names' `locale`,
    /// its field empty and focused, on the Recent tab in `view`.
    #[must_use]
    pub fn new(
        surface: SurfaceId,
        output: OutputId,
        theme: &Theme,
        reduced: bool,
        scores: HashMap<String, u64>,
        locale: Option<Locale>,
        view: ListView,
        index: &[DesktopEntry],
        cx: &Context<'_>,
    ) -> Launcher {
        let mut state = LauncherState::new(scores, locale);
        state.view = view;
        state.update(index, cx);
        Self::with_state(surface, output, theme, reduced, state)
    }

    /// Whether the clipboard duty runs, so the calculator's row can copy.
    /// A new launcher cannot until it is told so.
    pub fn set_can_copy(&mut self, can_copy: bool) {
        self.can_copy = can_copy;
    }

    /// The selector on `surface` of `output` over the minimised windows
    /// `bubbles`, its field empty and focused, the most recent window
    /// selected.
    #[must_use]
    pub fn selector(
        surface: SurfaceId,
        output: OutputId,
        theme: &Theme,
        reduced: bool,
        bubbles: &Bubbles,
    ) -> Launcher {
        let state = LauncherState::selector(bubbles.clone());
        Self::with_state(surface, output, theme, reduced, state)
    }

    fn with_state(
        surface: SurfaceId,
        output: OutputId,
        theme: &Theme,
        reduced: bool,
        state: LauncherState,
    ) -> Launcher {
        let mut tree = Tree::new(reduced, theme);
        tree.apply(
            view::launcher(
                &mut |s, _, _| s.to_owned(),
                theme,
                &state,
                (0.0, 0.0),
                &view::ListScroll::default(),
            ),
            Instant::now(),
        );
        let mut input = Interaction::new();
        // The field is the only node in the Tab order: a Tab focuses it.
        input.key(
            &mut tree,
            &InputEvent::Key {
                keysym: XKB_KEY_TAB,
                code: 0,
                utf8: None,
                modifiers: Modifiers::default(),
                pressed: true,
                serial: 0,
            },
        );
        Launcher {
            surface,
            output,
            size: (0.0, 0.0),
            dpr: 1.0,
            theme: theme.clone(),
            tree,
            input,
            state,
            stale: false,
            keyboard_moved: false,
            can_copy: false,
            copied_at: None,
            finished: false,
            scroll: Scroll::default(),
            thumb_until: None,
            jump_next: false,
            names: HashMap::new(),
            thumb_pins: HashMap::new(),
            bin: TextureBin::default(),
            clip_pending: false,
            lookup: Lookup::none(),
            reduced,
        }
    }

    /// Gives the launcher the files mode's source: the `root` its search
    /// walks (none: the mode says it is unavailable) and where its answers
    /// go. Nothing is walked until the mode is first entered, and the
    /// selector never has one.
    pub fn set_files_source(&mut self, root: Option<PathBuf>, post: lookup::Post) {
        self.lookup = Lookup::over(root, Limits::DEFAULT, post);
    }

    /// The files worker answered. Only the answer to the query asked last
    /// is kept ([`Lookup::accepts`]); the rows are answered again and the
    /// selection stays on its row when that row is still there. Returns
    /// whether a frame is due.
    pub fn files_news(&mut self, search: u64, news: FilesNews) -> bool {
        let FilesNews::Results {
            generation, hits, ..
        } = news;
        if self.state.mode != Some(Mode::Files) || !self.lookup.accepts(search, generation) {
            return false;
        }
        self.lookup.answered();
        self.state.set_files_phase(state::FilesPhase::Idle);
        self.state.loader = None;
        let selected = self.state.selected;
        let outcome = self.state.set_file_hits(hits);
        self.stale = true;
        if outcome == state::Refresh::Lost || self.state.rows.is_empty() {
            self.keyboard_moved = false;
        }
        self.sync_extent();
        if self.state.selected != selected || outcome == state::Refresh::Lost {
            self.reveal_selected(Instant::now(), true);
        }
        true
    }

    /// Gives the files search what the files mode shows now: the worker is
    /// asked when the query changed, forgotten when the mode was left.
    /// Returns whether the rows or the note changed.
    fn sync_files(&mut self, now: Instant) -> bool {
        if self.state.mode != Some(Mode::Files) {
            if !self.lookup.leave() {
                return false;
            }
            self.state.clear_files();
            self.stale = true;
            return true;
        }
        let text = self.state.query.text().to_owned();
        if !self.lookup.ask(&text, now) {
            return false;
        }
        if search::terms(&text).is_empty() {
            // Nothing to look for: the last answer is no longer one.
            self.state.clear_files();
        } else {
            // What the last answer held and the new query still names stays;
            // the rest is gone at once, not left to be chosen.
            let kept = self.state.narrowed_file_hits();
            if self.state.set_file_hits(kept) == state::Refresh::Lost {
                self.keyboard_moved = false;
            }
        }
        self.state.loader = None;
        self.state.set_files_phase(self.lookup.phase(now));
        self.stale = true;
        true
    }

    /// Moves the files search's clock to `now`: the phase of its answer and
    /// the loader's angle. Returns whether the view must be built again.
    fn advance_files(&mut self, now: Instant) -> bool {
        if self.state.mode != Some(Mode::Files) {
            return false;
        }
        let phase = self.lookup.phase(now);
        let mut changed = self.state.set_files_phase(phase);
        let loader = (phase == state::FilesPhase::Searching).then(|| {
            if self.reduced {
                0.0
            } else {
                self.lookup.angle(now)
            }
        });
        if self.state.loader != loader {
            self.state.loader = loader;
            changed = true;
        }
        if changed {
            self.stale = true;
        }
        changed
    }

    /// The next time the files search wants a frame: the loader's next step
    /// while it turns, else the moment its phase changes.
    fn files_wait(&self, now: Instant) -> Option<Duration> {
        let change = self.lookup.next_change(now);
        let turning = self.state.loader.is_some() && !self.reduced;
        match (change, turning) {
            (Some(change), true) => Some(change.min(AMBIENT_FRAME)),
            (None, true) => Some(AMBIENT_FRAME),
            (change, false) => change,
        }
    }

    /// Gives the launcher the bin its textures go to when it is dropped.
    pub fn set_texture_bin(&mut self, bin: TextureBin) {
        self.bin = bin;
    }

    /// What `cx` lends changed (the windows, the minimised windows or the
    /// clipboard's rows): the query is answered again from `cx`, over the
    /// `index` the launcher already has, and the selection follows its row.
    /// Returns whether the rows or the note changed (a frame is due). While
    /// a copy waits the rows stay, so the copied mark stays on its entry;
    /// the selector has its own windows ([`Launcher::set_bubbles`]).
    pub fn set_context(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> bool {
        if self.state.copied {
            return false;
        }
        let selected = self.state.selected;
        let outcome = self.state.refresh(index, cx);
        if outcome == state::Refresh::Same {
            return false;
        }
        if outcome == state::Refresh::Lost || self.state.rows.is_empty() {
            self.keyboard_moved = false;
        }
        self.stale = true;
        self.sync_extent();
        if self.state.selected != selected || outcome == state::Refresh::Lost {
            self.reveal_selected(Instant::now(), true);
        }
        true
    }

    /// Whether a [`LauncherAction::ClipSelect`] of this launcher still waits:
    /// the only time a refusal of the clipboard worker is this launcher's.
    #[must_use]
    pub fn awaits_selection(&self) -> bool {
        self.clip_pending && self.copied_at.is_some()
    }

    /// The clipboard did not take the last [`LauncherAction::ClipSelect`]
    /// (at once, or later because the history moved under the row): the row
    /// stops saying copied, the launcher stays open, and the rows are
    /// answered again from `cx`, which a waiting copy had held back.
    /// Returns whether a frame is due: always, the mark went.
    pub fn selection_refused(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> bool {
        self.copy_refused();
        self.set_context(index, cx);
        true
    }

    /// Uploads the thumbnails of the clipboard image rows that have no
    /// texture yet and releases the textures no row shows any more. A
    /// thumbnail the painter refuses leaves its row with the glyph.
    fn sync_thumbs(&mut self, painter: &mut Painter) {
        let wanted: Vec<Thumb> = self
            .state
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Clip(ClipHit::Image {
                    thumb: Some(thumb), ..
                }) => Some(thumb.clone()),
                _ => None,
            })
            .collect();
        if wanted.is_empty() && self.state.thumbs.is_empty() {
            return;
        }
        let gone: Vec<usize> = self
            .state
            .thumbs
            .keys()
            .filter(|key| !wanted.iter().any(|thumb| thumb.identity() == **key))
            .copied()
            .collect();
        for key in gone {
            if let Some(id) = self.state.thumbs.remove(&key) {
                painter.release_pixmap(id);
            }
            self.thumb_pins.remove(&key);
        }
        for thumb in wanted {
            let key = thumb.identity();
            if self.state.thumbs.contains_key(&key) {
                continue;
            }
            match painter.upload_pixmap(&thumb.argb(), thumb.width(), thumb.height()) {
                Ok(id) => {
                    self.state.thumbs.insert(key, id);
                    self.thumb_pins.insert(key, thumb);
                }
                Err(err) => tracing::debug!(%err, "launcher: a thumbnail was not uploaded"),
            }
        }
    }

    #[must_use]
    pub fn surface(&self) -> SurfaceId {
        self.surface
    }

    #[must_use]
    pub fn output(&self) -> OutputId {
        self.output
    }

    /// The query and the rows, for the app and the tests.
    #[must_use]
    pub fn state(&self) -> &LauncherState {
        &self.state
    }

    /// Whether this overlay is the selector of the minimised windows.
    #[must_use]
    pub fn is_selector(&self) -> bool {
        self.state.is_selector()
    }

    /// The selector's windows changed: the query is answered again and the
    /// selection follows its window. Returns whether a frame is due; the
    /// launcher of applications ignores it.
    pub fn set_bubbles(&mut self, bubbles: &Bubbles) -> bool {
        if self.state.set_bubbles(bubbles) {
            if self.state.rows.is_empty() {
                self.keyboard_moved = false;
            }
            self.stale = true;
        }
        self.stale
    }

    /// The surface just appeared: it takes IME text input and draws its
    /// first frame, which also sets the input region once the surface's
    /// size is known.
    pub fn opened(&self, ctl: &mut SurfaceCtl<'_>) {
        ctl.set_text_input_enabled(true);
        ctl.request_redraw();
    }

    /// The card's rect in the surface.
    #[must_use]
    pub fn card(&self) -> Rect {
        view::card_rect(self.size, view::card_size(&self.theme, &self.state.source))
    }

    /// The surface is about to go: no more text input for it.
    pub fn closing(ctl: &mut SurfaceCtl<'_>) {
        ctl.set_text_input_enabled(false);
        ctl.set_input_region(&[]);
    }

    /// A new desktop index: the query is answered again. Returns whether
    /// the rows changed (a frame is due).
    pub fn set_index(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> bool {
        let before = self.state.rows.clone();
        let selected = self.state.selected;
        let tab = self.state.tab;
        self.state.update(index, cx);
        if self.state.tab != tab {
            // The open group emptied: All shows from its top.
            self.keyboard_moved = false;
            self.scroll_to_top();
            self.stale = true;
        }
        self.sync_extent();
        if self.state.selected != selected {
            // The selection fell back to the first row: show it.
            self.reveal_selected(Instant::now(), true);
        }
        self.stale |= before != self.state.rows;
        self.stale
    }

    /// What casts the floating shadow at `now` (IDN-4): the card, as painted,
    /// at its opacity; nothing before it is laid out.
    fn shadow_caster(&self, now: Instant) -> Option<Caster> {
        let id = self.tree.node_by_key(view::card_key())?;
        Some(Caster {
            rect: self.tree.painted_rect(id, now),
            radius: self.theme.radius_lg,
            weight: self.tree.effective_opacity(id, now),
        })
    }

    /// The card's floating shadow, erased under the card: the surface's only
    /// glass.
    fn paint_shadow(&self, painter: &mut Painter, now: Instant) {
        let Some(card) = self.shadow_caster(now) else {
            return;
        };
        let shadow = self.theme.shadow.floating;
        if painter.shadow(&shadow, &[card], Rect::whole(self.size)) {
            painter.erase_rounded(card.rect, card.radius);
        }
    }

    /// Draws one frame: the card's shadow, the card, the selected row's ring
    /// once the keyboard moved it, the blur and input regions, the caret for
    /// the input method.
    pub fn frame(&mut self, cx: &mut FrameCx<'_>, painter: &mut Painter, reduced: bool) {
        let now = cx.now;
        self.reduced = reduced;
        let due = self.advance(now);
        self.tree.set_reduced_motion(reduced);
        if painter.theme() != &self.theme {
            self.theme = painter.theme().clone();
            self.tree.set_theme(&self.theme);
            self.names.clear();
            self.stale = true;
        }
        if cx.size != self.size {
            self.size = cx.size;
            self.stale = true;
        }
        self.dpr = cx.scale as f32;
        self.layout(painter, now);
        painter.begin(self.size, self.dpr, cx.blur_available);
        self.paint_shadow(painter, now);
        self.tree.paint(painter, now);
        if let Some((row, area)) = self.ring_parts(now) {
            // The whole row's ring, cut where the area ends.
            let (rect, radius) = focus_ring(row, self.theme.radius_md);
            painter.push_clip(area, 0.0);
            painter.stroke_rounded(rect, radius, FOCUS_WIDTH, self.theme.color(Role::FocusRing));
            painter.pop_clip();
        }
        painter.end();
        let (input, blur) = regions(self.size, &self.theme, &self.state.source);
        cx.ctl.set_blur_region(&blur);
        cx.ctl.set_input_region(&input);
        if let Some(caret) = self.caret() {
            cx.ctl.set_text_input_rect(caret);
        }
        if due || self.tree.is_animating(now) {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = self.files_wait(now) {
            cx.ctl.redraw_after(wait);
        }
    }

    /// The clipboard took nothing for the last [`LauncherAction::Copy`]: the
    /// row stops saying copied, no close is pending, and Enter can try again.
    pub fn copy_refused(&mut self) {
        self.clip_pending = false;
        self.copied_at = None;
        self.state.copied = false;
        self.stale = true;
    }

    /// Whether the wait after a copy is over, once: the app closes the
    /// launcher then, as it does for [`LauncherAction::Close`].
    pub fn take_finished(&mut self) -> bool {
        std::mem::take(&mut self.finished)
    }

    /// Moves the launcher's timed parts to `now`: the wait after a copy
    /// and the scroll bar's linger. Returns whether another frame is due
    /// for either.
    fn advance(&mut self, now: Instant) -> bool {
        let copying = self.advance_copy(now);
        let lingering = self.advance_thumb(now);
        self.advance_files(now);
        copying || lingering
    }

    /// While the scroll bar lingers a frame is due; once [`THUMB_LINGER`]
    /// has passed the view is rebuilt once without it, and the tree fades it
    /// out.
    fn advance_thumb(&mut self, now: Instant) -> bool {
        let Some(until) = self.thumb_until else {
            return false;
        };
        if now >= until {
            self.thumb_until = None;
            self.stale = true;
            return false;
        }
        true
    }

    /// Sets the scroll's extent from the rows and the area: the list's
    /// height in the area's.
    fn sync_extent(&mut self) {
        let row = self.theme.row_height;
        self.scroll.set_extent(
            view::content_height(&self.theme, &self.state),
            view::AREA_ROWS as f32 * row,
        );
    }

    /// The offset moved: the bar shows until [`THUMB_LINGER`] after `now`,
    /// and the view is built again.
    fn scrolled(&mut self, now: Instant) {
        self.thumb_until = Some(now + THUMB_LINGER);
        self.stale = true;
    }

    /// Scrolls the least that brings the selected row fully into view. A
    /// move shows the bar; `jump` moves the column at once instead of
    /// sliding it. Returns whether the offset moved.
    fn reveal_selected(&mut self, now: Instant, jump: bool) -> bool {
        self.sync_extent();
        let (top, height) = view::item_span(&self.theme, &self.state, self.state.selected);
        let want = scrolling::reveal_clear(
            self.scroll.offset(),
            top,
            height,
            view::AREA_ROWS as f32 * self.theme.row_height,
            self.theme.scroll_edge.reach(),
        );
        let moved = self.scroll.wheel(want - self.scroll.offset());
        if moved {
            self.jump_next |= jump;
            self.scrolled(now);
        }
        moved
    }

    /// A new answer: the list starts at the top, with no bar.
    fn scroll_to_top(&mut self) {
        if self.scroll.offset() != 0.0 {
            self.scroll = Scroll::default();
            self.jump_next = true;
        }
        self.thumb_until = None;
        self.sync_extent();
    }

    /// Whether a wheel on the node `key` scrolls the list: the area or one
    /// of its rows.
    fn scrolls_list(&self, key: celestina_ui::Key) -> bool {
        key == view::area_key() || view::row_of(key, self.state.rows.len()).is_some()
    }

    /// While a copy waits a frame is due; once [`COPY_CLOSE`] has passed the
    /// launcher is finished.
    fn advance_copy(&mut self, now: Instant) -> bool {
        let Some(at) = self.copied_at else {
            return false;
        };
        if now.saturating_duration_since(at) >= COPY_CLOSE {
            self.copied_at = None;
            self.finished = true;
            return false;
        }
        true
    }

    /// Builds the view when it is stale and lays the tree out (a no-op when
    /// nothing changed), so input hits what the next frame paints. Nothing
    /// is laid out before the first frame tells the surface's size, so the
    /// card never slides from a provisional place.
    fn layout(&mut self, painter: &mut Painter, now: Instant) {
        if !self.sized() {
            return;
        }
        if self.stale {
            // The rows may have changed: their thumbnails follow before the
            // view is built.
            self.sync_thumbs(painter);
        }
        let dpr = self.dpr;
        let text = painter.text();
        let mut names = std::mem::take(&mut self.names);
        if names.len() > NAMES_KEPT {
            names.clear();
        }
        self.apply(now, &mut |name, style, width| {
            names
                .entry((name.to_owned(), width.to_bits()))
                .or_insert_with(|| fit_end(name, width, |t| text.measure(t, style, None, dpr).0))
                .clone()
        });
        self.names = names;
        self.tree.layout(self.size, painter.text(), self.dpr);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "launcher: layout fault");
        }
    }

    /// Builds the view when it is stale; `fit` cuts the grid's names.
    fn apply(&mut self, now: Instant, fit: view::Fit<'_>) {
        if self.stale {
            self.sync_extent();
            let scroll = view::ListScroll::new(
                &self.theme,
                &self.state,
                self.scroll.offset(),
                self.thumb_until.is_some(),
            );
            if std::mem::take(&mut self.jump_next) {
                // Every node that moved is drawn at its new place at once:
                // the column too, so a keyboard slide still running ends.
                // (Marking the column "still" would leave that slide on.)
                self.tree.slide_with(Duration::ZERO, ONE_UI.into(), &[]);
            }
            self.tree.apply(
                view::launcher(fit, &self.theme, &self.state, self.size, &scroll),
                now,
            );
            self.stale = false;
        }
    }

    /// The first frame told the surface's size.
    fn sized(&self) -> bool {
        self.size.0 > 0.0 && self.size.1 > 0.0
    }

    /// The selected row's rect where it is drawn at `now`, and the area's,
    /// while the keyboard moved the selection and the row is built.
    fn ring_parts(&self, now: Instant) -> Option<(Rect, Rect)> {
        if !self.keyboard_moved || self.state.rows.is_empty() {
            return None;
        }
        let key = match self.state.chosen() {
            Some(Row::Calc { .. }) => view::calc_key(),
            _ => view::row_key(self.state.selected),
        };
        // A row beyond the built ones may still be fading out in the tree,
        // where it was: it is not on screen.
        let built = view::built_items(&self.theme, &self.state, self.scroll.offset());
        if !built.contains(&self.state.selected) {
            return None;
        }
        let row = self.tree.painted_rect(self.tree.node_by_key(key)?, now);
        let area = self
            .tree
            .painted_rect(self.tree.node_by_key(view::area_key())?, now);
        // A row scrolled out of view has no ring.
        Self::cut(row, area).map(|_| (row, area))
    }

    /// `row` cut to `area`, `None` when they do not meet.
    fn cut(row: Rect, area: Rect) -> Option<Rect> {
        let x = row.x.max(area.x);
        let y = row.y.max(area.y);
        let w = (row.x + row.w).min(area.x + area.w) - x;
        let h = (row.y + row.h).min(area.y + area.h) - y;
        (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
    }

    /// The selected row's ring rect: its rect cut to the area's, or `None`
    /// when the row is scrolled out of view (or the keyboard did not move
    /// the selection).
    #[cfg(test)]
    fn ring(&self, now: Instant) -> Option<Rect> {
        let (row, area) = self.ring_parts(now)?;
        Self::cut(row, area)
    }

    /// The caret's rectangle in the surface, for the input method.
    fn caret(&self) -> Option<Rect> {
        let node = self.tree.node_by_key(view::field_key())?;
        let field = self.tree.field(view::FIELD)?;
        let rect = self.tree.rect(node);
        Some(Rect {
            x: rect.x + field.caret_x() - field.scroll_x(),
            y: rect.y,
            w: 1.0,
            h: rect.h,
        })
    }

    /// Handles one input event on the launcher's surface; `painter`
    /// measures the view if it changed since the last frame, and `index` is
    /// what a changed query is answered from (the selector answers from its
    /// windows). Returns what the app must do, which closes the launcher
    /// unless [`LauncherAction::closes`] says otherwise.
    pub fn input(
        &mut self,
        ev: &InputEvent,
        ctl: &mut SurfaceCtl<'_>,
        painter: &mut Painter,
        index: &[DesktopEntry],
        cx: &Context<'_>,
    ) -> Option<LauncherAction> {
        let now = Instant::now();
        self.layout(painter, now);
        let outcome = self.handle(ev, index, cx, now);
        if outcome.paste {
            ctl.request_paste();
        }
        if outcome.changed {
            self.layout(painter, now);
            if let Some(caret) = self.caret() {
                ctl.set_text_input_rect(caret);
            }
            ctl.request_redraw();
        }
        outcome.action
    }

    /// [`Launcher::input`] without the painter and the surface. Any action
    /// that closes the launcher ends a copy's wait, so no second close
    /// follows it.
    fn handle(
        &mut self,
        ev: &InputEvent,
        index: &[DesktopEntry],
        cx: &Context<'_>,
        now: Instant,
    ) -> Outcome {
        let mut outcome = self.handle_event(ev, index, cx, now);
        outcome.changed |= self.sync_files(now);
        if outcome.action.as_ref().is_some_and(LauncherAction::closes) {
            self.copied_at = None;
        }
        outcome
    }

    fn handle_event(
        &mut self,
        ev: &InputEvent,
        index: &[DesktopEntry],
        cx: &Context<'_>,
        now: Instant,
    ) -> Outcome {
        let before = self.tree.highlight();
        let mut outcome = Outcome::default();
        let events = match ev {
            InputEvent::FocusLost => {
                outcome.action = Some(LauncherAction::Close);
                return outcome;
            }
            InputEvent::FocusEnter { .. } | InputEvent::PopupClosed { .. } => return outcome,
            InputEvent::Key {
                keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
                pressed: true,
                ..
            }
            | InputEvent::KeyRepeat {
                keysym: keysym @ (XKB_KEY_UP | XKB_KEY_DOWN),
                ..
            } => {
                let delta = if *keysym == XKB_KEY_UP { -1 } else { 1 };
                if view::use_grid(&self.state) {
                    self.state.move_grid(0, delta);
                } else {
                    self.state.move_selection(delta);
                }
                self.keyboard_moved = true;
                self.reveal_selected(now, false);
                self.stale = true;
                outcome.changed = true;
                return outcome;
            }
            // The grid's Left and Right move the selection while the field
            // is empty; with text they are the caret's.
            InputEvent::Key {
                keysym: keysym @ (XKB_KEY_LEFT | XKB_KEY_RIGHT),
                modifiers:
                    Modifiers {
                        ctrl: false,
                        alt: false,
                        logo: false,
                        shift: false,
                        ..
                    },
                pressed: true,
                ..
            }
            | InputEvent::KeyRepeat {
                keysym: keysym @ (XKB_KEY_LEFT | XKB_KEY_RIGHT),
                modifiers:
                    Modifiers {
                        ctrl: false,
                        alt: false,
                        logo: false,
                        shift: false,
                        ..
                    },
                ..
            } if view::use_grid(&self.state) && self.field_is_empty() => {
                self.state
                    .move_grid(if *keysym == XKB_KEY_LEFT { -1 } else { 1 }, 0);
                self.keyboard_moved = true;
                self.reveal_selected(now, false);
                self.stale = true;
                outcome.changed = true;
                return outcome;
            }
            // The launcher's chords (the selector keeps today's keys): they
            // act on a press, and their repeats are swallowed.
            InputEvent::Key {
                keysym,
                modifiers,
                pressed: true,
                ..
            }
            | InputEvent::KeyRepeat {
                keysym, modifiers, ..
            } if !self.state.is_selector() && Self::chord_of(*keysym, *modifiers).is_some() => {
                let is_press = matches!(ev, InputEvent::Key { .. });
                let chord = Self::chord_of(*keysym, *modifiers);
                if is_press {
                    match chord {
                        Some(Chord::Step(delta)) if self.state.mode.is_some() => {
                            self.step_mode(delta, index, cx);
                            outcome.changed = true;
                        }
                        Some(Chord::Open(n)) if self.state.mode.is_some() => {
                            if self.show_mode(n, index, cx) {
                                outcome.changed = true;
                            }
                        }
                        // A mode is always a list.
                        Some(Chord::ToggleView) if self.state.mode.is_some() => {}
                        Some(Chord::Step(delta)) => {
                            self.step_tab(delta, index, cx);
                            outcome.changed = true;
                        }
                        Some(Chord::Open(n)) => {
                            if let Some(tab) = self.state.visible_tabs().get(n).copied() {
                                self.show_tab(tab, index, cx);
                                outcome.changed = true;
                            }
                        }
                        Some(Chord::ToggleView) => {
                            outcome.action = Some(self.toggle_view(index, cx));
                            outcome.changed = true;
                        }
                        None => {}
                    }
                }
                return outcome;
            }
            InputEvent::Key {
                keysym: keysym @ (XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB),
                modifiers:
                    Modifiers {
                        ctrl: false,
                        alt: false,
                        logo: false,
                        shift,
                        // Caps Lock does not change what Tab means.
                        ..
                    },
                pressed: true,
                ..
            } if self.state.is_selector() => {
                let back = *shift || *keysym == XKB_KEY_ISO_LEFT_TAB;
                self.state.move_selection(if back { -1 } else { 1 });
                self.keyboard_moved = true;
                self.reveal_selected(now, false);
                self.stale = true;
                outcome.changed = true;
                return outcome;
            }
            // Backspace in a mode's empty field leaves the mode and puts its
            // command back. Only a press: a held key that emptied the field
            // stops there.
            InputEvent::Key {
                keysym: XKB_KEY_BACKSPACE,
                pressed: true,
                ..
            } if self.state.mode.is_some() && self.field_is_blank() => {
                self.leave_mode(index, cx);
                outcome.changed = true;
                return outcome;
            }
            InputEvent::Key {
                keysym: XKB_KEY_DELETE,
                modifiers:
                    Modifiers {
                        ctrl: false,
                        alt: false,
                        logo: false,
                        shift: false,
                        // Caps Lock does not change what Delete means.
                        ..
                    },
                pressed: true,
                ..
            } if self.chosen_window().is_some() && self.delete_is_free() => {
                outcome.action = self.chosen_window().map(LauncherAction::RequestClose);
                return outcome;
            }
            InputEvent::Key {
                keysym: XKB_KEY_LOWER_V | XKB_KEY_UPPER_V,
                modifiers:
                    Modifiers {
                        ctrl: true,
                        alt: false,
                        logo: false,
                        ..
                    },
                pressed: true,
                ..
            } => {
                outcome.paste = true;
                return outcome;
            }
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_) => self.input.key(&mut self.tree, ev),
            InputEvent::PointerPress { x, y, .. }
                if self.sized() && !self.card().contains(*x, *y) =>
            {
                outcome.action = Some(LauncherAction::Close);
                return outcome;
            }
            InputEvent::PointerPress { .. } => {
                self.keyboard_moved = false;
                self.input.pointer(&mut self.tree, ev, now)
            }
            // A wheel notch scrolls two rows, not the compositor's 15 px.
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                notches,
            } => {
                let stepped = InputEvent::Axis {
                    x: *x,
                    y: *y,
                    horizontal: *horizontal,
                    vertical: scrolling::wheel_px(*vertical, *notches),
                    notches: *notches,
                };
                self.input.pointer(&mut self.tree, &stepped, now)
            }
            _ => self.input.pointer(&mut self.tree, ev, now),
        };
        outcome.changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)))
            || self.tree.highlight() != before;
        for event in events {
            match event {
                UiEvent::FieldChanged(view::FIELD) => {
                    let text = self
                        .tree
                        .field(view::FIELD)
                        .map(|f| f.text().to_owned())
                        .unwrap_or_default();
                    if self.state.set_query(&text, index, cx) {
                        if self.state.query.text() != text {
                            // A command entered its mode: the field holds
                            // what was typed after it.
                            self.field_follows_query();
                        }
                        // The copied result is no longer on the screen.
                        self.copied_at = None;
                        self.keyboard_moved = false;
                        self.scroll_to_top();
                        self.stale = true;
                    }
                }
                UiEvent::Escape => {
                    outcome.action = Some(LauncherAction::Close);
                    return outcome;
                }
                UiEvent::Activate(key) if key == view::field_key() => {
                    if let Some(action) = self.chosen(index, cx, now) {
                        outcome.action = Some(action);
                        return outcome;
                    }
                }
                UiEvent::Click(key) if key == view::clear_key() => {
                    self.clear_query(index, cx);
                }
                UiEvent::Click(key) if key == view::view_button_key() => {
                    outcome.action = Some(self.toggle_view(index, cx));
                    outcome.changed = true;
                    return outcome;
                }
                UiEvent::Click(key) => {
                    if self.state.mode.is_some() {
                        if let Some(i) = view::mode_of(key) {
                            self.show_mode(i, index, cx);
                            continue;
                        }
                    }
                    let tabs = self.state.visible_tabs();
                    if let Some(i) = view::tab_of(key, tabs.len()) {
                        self.show_tab(tabs[i], index, cx);
                        continue;
                    }
                    if let Some(row) = view::row_of(key, self.state.rows.len()) {
                        self.state.selected = row;
                        if let Some(action) = self.chosen(index, cx, now) {
                            outcome.action = Some(action);
                            return outcome;
                        }
                    }
                }
                UiEvent::Scroll(key, _, vertical) if self.scrolls_list(key) => {
                    // The wheel jumps: no slide, the column is drawn at its
                    // new place at once.
                    self.sync_extent();
                    if self.scroll.wheel(vertical) {
                        self.jump_next = true;
                        self.scrolled(now);
                    }
                }
                UiEvent::FieldChanged(_)
                | UiEvent::Activate(_)
                | UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::SliderChanged(..)
                | UiEvent::Key(..)
                | UiEvent::DragStart(_)
                | UiEvent::DragEnded { .. }
                | UiEvent::DropHover { .. }
                | UiEvent::EditorChanged(_)
                | UiEvent::MiddleClick(_)
                | UiEvent::Dropped { .. }
                | UiEvent::NoticeAction(_)
                | UiEvent::Pointer(..) => {}
            }
        }
        outcome.changed |= self.stale;
        outcome
    }

    /// What the launcher's chord `keysym` with `modifiers` means, if it is
    /// one: Ctrl+Tab and Ctrl+Shift+Tab step the tabs, Alt+1..Alt+9 open
    /// the n-th, Ctrl+G toggles the view.
    fn chord_of(keysym: u32, modifiers: Modifiers) -> Option<Chord> {
        let Modifiers {
            ctrl,
            alt,
            logo,
            shift,
            ..
        } = modifiers;
        match keysym {
            XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB if ctrl && !alt && !logo => {
                let back = shift || keysym == XKB_KEY_ISO_LEFT_TAB;
                Some(Chord::Step(if back { -1 } else { 1 }))
            }
            0x31..=0x39 if alt && !ctrl && !logo => Some(Chord::Open((keysym - 0x31) as usize)),
            XKB_KEY_LOWER_G | XKB_KEY_UPPER_G if ctrl && !alt && !logo => Some(Chord::ToggleView),
            _ => None,
        }
    }

    /// The search field holds no text.
    fn field_is_empty(&self) -> bool {
        self.tree
            .field(view::FIELD)
            .is_none_or(|f| f.text().is_empty())
    }

    /// The search field holds no text and no composition.
    fn field_is_blank(&self) -> bool {
        self.tree
            .field(view::FIELD)
            .is_none_or(|f| f.text().is_empty() && f.preedit().is_none())
    }

    /// Sets the field's text to the state's query, the caret at its end.
    fn field_follows_query(&mut self) {
        let query = self.state.query.text().to_owned();
        if let Some(field) = self.tree.field_mut(view::FIELD) {
            field.set_text(&query);
        }
    }

    /// The answer changed whole (a mode entered, left or changed): it shows
    /// from its top, with no ring and no copy pending.
    fn answer_changed(&mut self) {
        self.keyboard_moved = false;
        self.copied_at = None;
        self.scroll_to_top();
        self.stale = true;
    }

    /// Enters `mode` with an empty query and field.
    fn enter_mode(&mut self, mode: Mode, index: &[DesktopEntry], cx: &Context<'_>) {
        self.state.enter_mode(mode, "", index, cx);
        self.field_follows_query();
        self.answer_changed();
    }

    /// Leaves the mode; the field holds its command again.
    fn leave_mode(&mut self, index: &[DesktopEntry], cx: &Context<'_>) {
        if self.state.leave_mode(index, cx).is_some() {
            self.field_follows_query();
            self.answer_changed();
        }
    }

    /// Opens the mode `delta` places from the open one; the query stays.
    fn step_mode(&mut self, delta: i32, index: &[DesktopEntry], cx: &Context<'_>) {
        self.state.step_mode(delta, index, cx);
        self.answer_changed();
    }

    /// Opens the mode at position `n` of [`Mode::ALL`], the query kept.
    /// Returns whether there is one and a mode is open.
    fn show_mode(&mut self, n: usize, index: &[DesktopEntry], cx: &Context<'_>) -> bool {
        let open = self
            .state
            .mode
            .and_then(|mode| Mode::ALL.iter().position(|m| *m == mode));
        let (Some(open), true) = (open, n < Mode::ALL.len()) else {
            return false;
        };
        let delta = i32::try_from(n).unwrap_or(0) - i32::try_from(open).unwrap_or(0);
        self.step_mode(delta, index, cx);
        true
    }

    /// Opens the tab `delta` places from the open one, wrapping.
    fn step_tab(&mut self, delta: i32, index: &[DesktopEntry], cx: &Context<'_>) {
        let tabs = self.state.visible_tabs();
        let next = state::wrapped(self.state.tab_position(), delta, tabs.len());
        if let Some(tab) = tabs.get(next) {
            self.show_tab(*tab, index, cx);
        }
    }

    /// Shows `tab` with an empty query and field, from its top.
    fn show_tab(&mut self, tab: Tab, index: &[DesktopEntry], cx: &Context<'_>) {
        self.state.set_tab(tab, index, cx);
        if let Some(field) = self.tree.field_mut(view::FIELD) {
            field.set_text("");
        }
        self.keyboard_moved = false;
        self.copied_at = None;
        self.scroll_to_top();
        self.stale = true;
    }

    /// Flips between the list and the grid, from the first row; the app
    /// is asked to keep the choice. The query is answered again: where the
    /// windows and switches sit among the applications depends on the view.
    fn toggle_view(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> LauncherAction {
        self.state.view = match self.state.view {
            ListView::List => ListView::Grid,
            ListView::Grid => ListView::List,
        };
        self.state.update(index, cx);
        self.state.selected = 0;
        self.keyboard_moved = false;
        self.scroll_to_top();
        self.stale = true;
        LauncherAction::SetView(self.state.view)
    }

    /// Empties the search field and answers the empty query, any mode
    /// left: the clear button's click.
    fn clear_query(&mut self, index: &[DesktopEntry], cx: &Context<'_>) {
        if let Some(field) = self.tree.field_mut(view::FIELD) {
            field.set_text("");
        }
        self.state.leave_mode(index, cx);
        self.state.set_query("", index, cx);
        self.copied_at = None;
        self.keyboard_moved = false;
        self.scroll_to_top();
        self.stale = true;
    }

    /// Whether Delete does nothing in the search field, so the selector may
    /// take it to ask the selected window to close: the field is empty, or its
    /// caret sits at the end with no selection. Anywhere else Delete edits the
    /// text and belongs to the field.
    fn delete_is_free(&self) -> bool {
        let Some(field) = self.tree.field(view::FIELD) else {
            return true;
        };
        field.selection().is_none() && field.cursor() >= field.text().len()
    }

    /// The selector's selected window, if a window row is selected.
    fn chosen_window(&self) -> Option<u64> {
        match self.state.chosen()? {
            Row::Bubble { window_id, .. } => Some(*window_id),
            _ => None,
        }
    }

    /// What choosing the selected row asks for. The calculator row copies:
    /// without the clipboard duty, or once it has copied, it asks nothing;
    /// otherwise the copy starts the wait before the launcher finishes. A
    /// clipboard row does the same with its entry. A mode's row enters the
    /// mode and asks nothing.
    fn chosen(
        &mut self,
        index: &[DesktopEntry],
        cx: &Context<'_>,
        now: Instant,
    ) -> Option<LauncherAction> {
        match self.state.chosen()? {
            Row::App(app) => Some(LauncherAction::Launch(Box::new(app.entry.clone()))),
            Row::Switch(switch) => Some(LauncherAction::Switch(*switch)),
            Row::Bubble { window_id, .. } => Some(LauncherAction::Restore(*window_id)),
            Row::Window(hit) => Some(match hit.place {
                Place::Workspace(_) => LauncherAction::Focus(hit.id),
                // Restored as the selector restores it.
                Place::Minimised => LauncherAction::Restore(hit.id),
            }),
            Row::Action(switch) => Some(LauncherAction::Switch(*switch)),
            Row::Mode(mode) => {
                let mode = *mode;
                self.enter_mode(mode, index, cx);
                None
            }
            Row::Web { query } => search::web::url(query).map(LauncherAction::OpenUrl),
            Row::File(hit) => Some(LauncherAction::OpenPath(hit.path.clone())),
            Row::Emoji(hit) => {
                if !self.can_copy || self.state.copied {
                    return None;
                }
                let glyph = hit.glyph.to_owned();
                self.clip_pending = false;
                self.copied_at = Some(now);
                self.state.copied = true;
                self.stale = true;
                Some(LauncherAction::Copy(glyph))
            }
            Row::Clip(hit) => {
                if self.state.copied {
                    return None;
                }
                let (ClipHit::Text { index, .. } | ClipHit::Image { index, .. }) = hit;
                let action = LauncherAction::ClipSelect {
                    index: *index,
                    snapshot: self.state.clip_snapshot,
                };
                self.copied_at = Some(now);
                self.clip_pending = true;
                self.state.copied = true;
                self.stale = true;
                Some(action)
            }
            Row::Calc { result } => {
                if !self.can_copy || self.state.copied {
                    return None;
                }
                let result = result.clone();
                self.clip_pending = false;
                self.copied_at = Some(now);
                self.state.copied = true;
                self.stale = true;
                Some(LauncherAction::Copy(result))
            }
        }
    }
}

/// The input and blur regions of a launcher surface of `size` in `theme`:
/// the input region is the whole surface, so a press outside the card
/// reaches the launcher and not the window under it; the blur region is the
/// card's silhouette, so the compositor blurs nothing outside it.
#[must_use]
pub fn regions(size: (f32, f32), theme: &Theme, source: &Source) -> (Vec<Rect>, Vec<Rect>) {
    let card = view::card_rect(size, view::card_size(theme, source));
    (
        vec![Rect::whole(size)],
        silhouette::blur(&[(card, theme.radius_lg)]),
    )
}

/// What one input event did.
#[derive(Debug, Default)]
struct Outcome {
    action: Option<LauncherAction>,
    /// The launcher's look changed: a frame is due.
    changed: bool,
    /// Ctrl+V: the clipboard's text is wanted.
    paste: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETURN: u32 = 0xff0d;
    const ESCAPE: u32 = 0xff1b;

    fn entry(id: &str, name: &str) -> DesktopEntry {
        DesktopEntry {
            id: format!("{id}.desktop"),
            name: name.to_owned(),
            exec: id.to_owned(),
            is_application: true,
            ..DesktopEntry::default()
        }
    }

    fn key(keysym: u32, text: Option<&str>, ctrl: bool) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: text.map(str::to_owned),
            modifiers: Modifiers {
                ctrl,
                ..Modifiers::default()
            },
            pressed: true,
            serial: 1,
        }
    }

    fn launcher(index: &[DesktopEntry]) -> Launcher {
        launcher_copying(index, true)
    }

    fn launcher_copying(index: &[DesktopEntry], can_copy: bool) -> Launcher {
        let mut l = Launcher::new(
            SurfaceId(5),
            OutputId(1),
            &Theme::dark(),
            false,
            HashMap::new(),
            None,
            ListView::List,
            index,
            &Context::empty(),
        );
        l.set_can_copy(can_copy);
        // The default tab is Recent and these tests list every entry.
        l.state.set_tab(state::Tab::All, index, &Context::empty());
        l
    }

    fn typed(l: &mut Launcher, text: &str, index: &[DesktopEntry]) {
        for c in text.chars() {
            let s = c.to_string();
            let o = l.handle(
                &key(u32::from(c), Some(&s), false),
                index,
                &Context::empty(),
                Instant::now(),
            );
            assert_eq!(o.action, None);
        }
    }

    #[test]
    fn typing_answers_the_query_and_enter_launches_the_selected_row() {
        let index = [entry("aa", "Aa"), entry("ab", "Ab"), entry("ac", "Ac")];
        let mut l = launcher(&index);
        assert_eq!(l.state().rows.len(), 3, "an empty query lists the index");
        typed(&mut l, "a", &index);
        assert_eq!(l.state().query.text(), "a");
        let down = l.handle(
            &key(XKB_KEY_DOWN, None, false),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert!(down.changed && down.action.is_none());
        assert!(l.keyboard_moved, "the ring shows after the arrow");
        let enter = l.handle(
            &key(RETURN, None, false),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(
            enter.action,
            Some(LauncherAction::Launch(Box::new(index[1].clone())))
        );
    }

    #[test]
    fn a_slash_lists_the_switches_and_an_unknown_command_chooses_nothing() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "/ban", &index);
        assert_eq!(l.state().rows, [Row::Switch(Switch::Bandeja)]);
        let enter = l.handle(
            &key(RETURN, None, false),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(enter.action, Some(LauncherAction::Switch(Switch::Bandeja)));

        let mut l = launcher(&index);
        typed(&mut l, "/zzz", &index);
        assert!(l.state().rows.is_empty());
        let enter = l.handle(
            &key(RETURN, None, false),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(enter.action, None, "Enter on nothing does nothing");
    }

    #[test]
    fn escape_and_focus_loss_close_and_ctrl_v_asks_for_the_clipboard() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        let paste = l.handle(
            &key(XKB_KEY_LOWER_V, Some("v"), true),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert!(paste.paste && paste.action.is_none());
        assert_eq!(l.state().query.text(), "", "Ctrl+V types nothing itself");
        let pasted = l.handle(
            &InputEvent::Paste("a\nb".to_owned()),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert!(pasted.changed);
        assert_eq!(l.state().query.text(), "a b");
        assert_eq!(
            l.handle(
                &key(ESCAPE, None, false),
                &index,
                &Context::empty(),
                Instant::now()
            )
            .action,
            Some(LauncherAction::Close)
        );
        assert_eq!(
            l.handle(
                &InputEvent::FocusLost,
                &index,
                &Context::empty(),
                Instant::now()
            )
            .action,
            Some(LauncherAction::Close)
        );
    }

    /// What the first frame does to the tree, with a fixed text measure.
    fn sized(l: &mut Launcher, size: (f32, f32)) {
        l.size = size;
        l.stale = true;
        l.apply(Instant::now(), &mut |s, _, _| s.to_owned());
        l.tree
            .layout_measured(size, |s, _, _| (7.0 * s.len() as f32, 16.0));
    }

    fn press(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 2,
        }
    }

    #[test]
    fn the_input_region_is_the_surface_and_the_blur_the_card() {
        let theme = Theme::dark();
        let surface = (2560.0, 1440.0);
        let source = Source::Apps;
        let (input, blur) = regions(surface, &theme, &source);
        assert_eq!(input, [Rect::whole(surface)]);
        let card = view::card_rect(surface, view::card_size(&theme, &source));
        assert_eq!(blur, silhouette::blur(&[(card, theme.radius_lg)]));
        assert!(!blur.is_empty());
        assert!(
            blur.iter().all(|r| r.x >= card.x
                && r.y >= card.y
                && r.x + r.w <= card.x + card.w
                && r.y + r.h <= card.y + card.h),
            "nothing outside the card is blurred"
        );
    }

    #[test]
    fn a_press_outside_the_card_closes_and_inside_does_not() {
        let index = [entry("aa", "Aa"), entry("ab", "Ab")];
        let mut l = launcher(&index);
        sized(&mut l, (2560.0, 1440.0));
        let card = l.card();
        assert_eq!((card.x, card.y), (1000.0, 498.0));
        for (x, y) in [
            (10.0, 10.0),
            (card.x - 1.0, card.y + 10.0),
            (card.x + card.w, card.y + 10.0),
            (card.x + 10.0, card.y + card.h),
            (2559.0, 1439.0),
        ] {
            assert_eq!(
                l.handle(&press(x, y), &index, &Context::empty(), Instant::now())
                    .action,
                Some(LauncherAction::Close),
                "a press at ({x}, {y}) is outside the card"
            );
        }
        // Inside the card, on its padding: nothing happens.
        let o = l.handle(
            &press(card.x + 2.0, card.y + 2.0),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(o.action, None);
        // A click on a row still launches it.
        let row = l
            .tree
            .node_by_key(view::row_key(1))
            .map(|id| l.tree.rect(id));
        let Some(row) = row else {
            panic!("the second row is laid out");
        };
        assert!(card.contains(row.x, row.y));
        let (x, y) = (row.x + row.w / 2.0, row.y + row.h / 2.0);
        let now = Instant::now();
        assert_eq!(
            l.handle(&press(x, y), &index, &Context::empty(), now)
                .action,
            None
        );
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 3,
        };
        assert_eq!(
            l.handle(&release, &index, &Context::empty(), now).action,
            Some(LauncherAction::Launch(Box::new(index[1].clone())))
        );
    }

    #[test]
    fn nothing_is_closed_or_laid_out_before_the_surface_has_a_size() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        assert!(!l.sized());
        assert_eq!(
            l.handle(
                &press(10.0, 10.0),
                &index,
                &Context::empty(),
                Instant::now()
            )
            .action,
            None,
            "no size yet: no card to be outside of"
        );
    }

    #[test]
    fn the_query_is_clamped_to_the_fields_limit() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        let long = "x".repeat(celestina_ui::MAX_CHARS * 4);
        l.handle(
            &InputEvent::Paste(long),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(
            l.state().query.text().chars().count(),
            celestina_ui::MAX_CHARS
        );
    }

    fn bubbles(ids: &[u64]) -> Bubbles {
        Bubbles {
            windows: ids
                .iter()
                .map(|&id| celestina_shell::melibea::Window {
                    id,
                    app_id: Some(format!("app{id}")),
                    title: Some(format!("Window {id}")),
                    icon_name: None,
                })
                .collect(),
            link: crate::bubbles::Link::Live,
        }
    }

    fn selector(windows: &Bubbles) -> Launcher {
        Launcher::selector(SurfaceId(6), OutputId(1), &Theme::dark(), false, windows)
    }

    fn shift_tab() -> InputEvent {
        InputEvent::Key {
            keysym: XKB_KEY_ISO_LEFT_TAB,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            pressed: true,
            serial: 1,
        }
    }

    #[test]
    fn enter_in_the_selector_restores_the_most_recent_window() {
        let mut l = selector(&bubbles(&[5, 3, 8]));
        assert!(l.is_selector());
        let enter = l.handle(
            &key(RETURN, None, false),
            &[],
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(enter.action, Some(LauncherAction::Restore(5)));
        assert!(enter.action.as_ref().is_some_and(LauncherAction::closes));
    }

    #[test]
    fn tab_and_shift_tab_move_the_selection_with_wrap_in_the_selector() {
        let mut l = selector(&bubbles(&[1, 2, 3]));
        let now = Instant::now();
        let tab = l.handle(&key(XKB_KEY_TAB, None, false), &[], &Context::empty(), now);
        assert!(tab.changed && tab.action.is_none());
        assert_eq!(l.state().selected, 1);
        assert!(l.keyboard_moved, "the ring shows after Tab");
        l.handle(&shift_tab(), &[], &Context::empty(), now);
        l.handle(&shift_tab(), &[], &Context::empty(), now);
        assert_eq!(
            l.state().selected,
            2,
            "Shift+Tab from the first is the last"
        );
        // Shift with the plain Tab keysym is Shift+Tab too.
        let mut shifted = key(XKB_KEY_TAB, None, false);
        if let InputEvent::Key { modifiers, .. } = &mut shifted {
            modifiers.shift = true;
        }
        l.handle(&shifted, &[], &Context::empty(), now);
        assert_eq!(l.state().selected, 1);
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &Context::empty(), now);
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &Context::empty(), now);
        assert_eq!(l.state().selected, 0, "Down wraps as in the launcher");
        let enter = l.handle(&key(RETURN, None, false), &[], &Context::empty(), now);
        assert_eq!(enter.action, Some(LauncherAction::Restore(1)));
    }

    #[test]
    fn delete_asks_the_selected_window_to_close_and_keeps_the_selector() {
        let mut l = selector(&bubbles(&[1, 2, 3]));
        let now = Instant::now();
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &Context::empty(), now);
        let delete = l.handle(
            &key(XKB_KEY_DELETE, None, false),
            &[],
            &Context::empty(),
            now,
        );
        assert_eq!(delete.action, Some(LauncherAction::RequestClose(2)));
        assert!(!LauncherAction::RequestClose(2).closes());
        // The row stays until the projection drops it...
        assert_eq!(l.state().rows.len(), 3);
        assert_eq!(l.state().selected, 1);
        // ...and then the selection takes the row in its place.
        assert!(l.set_bubbles(&bubbles(&[1, 3])));
        assert_eq!(
            l.state().chosen().map(|r| match r {
                Row::Bubble { window_id, .. } => *window_id,
                other => panic!("{other:?}"),
            }),
            Some(3)
        );
        // With a modifier, Delete is the field's.
        let mut ctrl_delete = key(XKB_KEY_DELETE, None, true);
        assert_eq!(
            l.handle(&ctrl_delete, &[], &Context::empty(), now).action,
            None
        );
        if let InputEvent::Key { modifiers, .. } = &mut ctrl_delete {
            modifiers.ctrl = false;
            modifiers.shift = true;
        }
        assert_eq!(
            l.handle(&ctrl_delete, &[], &Context::empty(), now).action,
            None
        );
    }

    #[test]
    fn delete_edits_the_search_text_when_the_caret_is_not_at_its_end() {
        let mut l = selector(&bubbles(&[1, 2, 3]));
        let now = Instant::now();
        typed(&mut l, "Window", &[]);
        // Caret at the end: Delete does nothing in the field, so it is the
        // selector's.
        assert_eq!(
            l.handle(
                &key(XKB_KEY_DELETE, None, false),
                &[],
                &Context::empty(),
                now
            )
            .action,
            Some(LauncherAction::RequestClose(1))
        );
        // Caret one step back: Delete removes the next character instead.
        l.handle(&key(XKB_KEY_LEFT, None, false), &[], &Context::empty(), now);
        let delete = l.handle(
            &key(XKB_KEY_DELETE, None, false),
            &[],
            &Context::empty(),
            now,
        );
        assert_eq!(delete.action, None, "no close request while editing");
        assert!(delete.changed);
        let text = l.tree.field(view::FIELD).map(|f| f.text().to_owned());
        assert_eq!(text.as_deref(), Some("Windo"));
    }

    fn repeat(keysym: u32, text: Option<&str>) -> InputEvent {
        InputEvent::KeyRepeat {
            keysym,
            code: 0,
            utf8: text.map(str::to_owned),
            modifiers: Modifiers::default(),
            serial: 1,
        }
    }

    #[test]
    fn a_repeated_down_moves_the_selection() {
        let index = [entry("aa", "Aa"), entry("ab", "Ab"), entry("ac", "Ac")];
        let mut l = launcher(&index);
        let now = Instant::now();
        let o = l.handle(&repeat(XKB_KEY_DOWN, None), &index, &Context::empty(), now);
        assert!(o.changed && o.action.is_none());
        assert_eq!(l.state().selected, 1);
        l.handle(&repeat(XKB_KEY_DOWN, None), &index, &Context::empty(), now);
        assert_eq!(l.state().selected, 2);
        l.handle(&repeat(XKB_KEY_UP, None), &index, &Context::empty(), now);
        assert_eq!(l.state().selected, 1);
    }

    #[test]
    fn a_repeated_letter_types() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        let now = Instant::now();
        l.handle(&repeat(0x61, Some("a")), &index, &Context::empty(), now);
        l.handle(&repeat(0x61, Some("a")), &index, &Context::empty(), now);
        assert_eq!(text(&l), "aa");
    }

    #[test]
    fn a_repeated_delete_in_the_selector_closes_no_window() {
        let mut l = selector(&bubbles(&[1, 2, 3]));
        let now = Instant::now();
        assert_eq!(
            l.handle(&repeat(XKB_KEY_DELETE, None), &[], &Context::empty(), now)
                .action,
            None
        );
        // A repeated Tab does not move the selection either.
        l.handle(&repeat(XKB_KEY_TAB, None), &[], &Context::empty(), now);
        assert_eq!(l.state().selected, 0);
        // The press still asks for the close.
        assert_eq!(
            l.handle(
                &key(XKB_KEY_DELETE, None, false),
                &[],
                &Context::empty(),
                now
            )
            .action,
            Some(LauncherAction::RequestClose(1))
        );
    }

    #[test]
    fn without_windows_the_selector_chooses_nothing_and_still_closes() {
        for windows in [bubbles(&[]), Bubbles::default()] {
            let mut l = selector(&windows);
            let now = Instant::now();
            assert!(l.state().rows.is_empty());
            for ev in [
                key(RETURN, None, false),
                key(XKB_KEY_DELETE, None, false),
                key(XKB_KEY_TAB, None, false),
            ] {
                assert_eq!(
                    l.handle(&ev, &[], &Context::empty(), now).action,
                    None,
                    "{ev:?}"
                );
            }
            assert_eq!(l.state().selected, 0);
            assert_eq!(
                l.handle(&key(ESCAPE, None, false), &[], &Context::empty(), now)
                    .action,
                Some(LauncherAction::Close)
            );
            assert_eq!(
                l.handle(&InputEvent::FocusLost, &[], &Context::empty(), now)
                    .action,
                Some(LauncherAction::Close)
            );
        }
    }

    #[test]
    fn typing_in_the_selector_filters_by_title_and_a_long_paste_is_clamped() {
        let mut l = selector(&bubbles(&[1, 2, 12]));
        typed(&mut l, "window 1", &[]);
        let ids: Vec<u64> = l
            .state()
            .rows
            .iter()
            .map(|r| match r {
                Row::Bubble { window_id, .. } => *window_id,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(ids, [1, 12]);
        let enter = l.handle(
            &key(RETURN, None, false),
            &[],
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(enter.action, Some(LauncherAction::Restore(1)));

        let mut l = selector(&bubbles(&[1]));
        let long = "x".repeat(10_000);
        l.handle(
            &InputEvent::Paste(long),
            &[],
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(
            l.state().query.text().chars().count(),
            celestina_ui::MAX_CHARS
        );
        assert!(l.state().rows.is_empty());
    }

    #[test]
    fn a_press_outside_the_selectors_card_closes_without_acting() {
        let windows = bubbles(&[1, 2]);
        let mut l = selector(&windows);
        sized(&mut l, (2560.0, 1440.0));
        assert_eq!(
            l.handle(&press(10.0, 10.0), &[], &Context::empty(), Instant::now())
                .action,
            Some(LauncherAction::Close)
        );
        // A click on a row restores its window.
        let mut l = selector(&windows);
        sized(&mut l, (2560.0, 1440.0));
        let Some(row) = l
            .tree
            .node_by_key(view::row_key(1))
            .map(|id| l.tree.rect(id))
        else {
            panic!("the second row is laid out");
        };
        let (x, y) = (row.x + row.w / 2.0, row.y + row.h / 2.0);
        let now = Instant::now();
        assert_eq!(
            l.handle(&press(x, y), &[], &Context::empty(), now).action,
            None
        );
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 3,
        };
        assert_eq!(
            l.handle(&release, &[], &Context::empty(), now).action,
            Some(LauncherAction::Restore(2))
        );
    }

    #[test]
    fn the_launcher_of_applications_keeps_tab_and_delete_for_the_field() {
        let index = [entry("aa", "Aa"), entry("ab", "Ab")];
        let mut l = launcher(&index);
        assert!(!l.is_selector());
        assert!(!l.set_bubbles(&bubbles(&[1])), "it takes no windows");
        let now = Instant::now();
        l.handle(
            &key(XKB_KEY_TAB, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state().selected, 0, "Tab does not move the rows here");
        assert_eq!(
            l.handle(
                &key(XKB_KEY_DELETE, None, false),
                &index,
                &Context::empty(),
                now
            )
            .action,
            None
        );
    }

    #[test]
    fn a_new_index_answers_the_open_query_again() {
        let mut l = launcher(&[]);
        assert!(l.state().rows.is_empty());
        let index = [entry("aa", "Aa")];
        assert!(l.set_index(&index, &Context::empty()));
        assert_eq!(
            l.state().rows,
            [Row::App(Box::new(AppRow {
                entry: index[0].clone(),
                name: "Aa".to_owned(),
                detail: String::new(),
            }))]
        );
    }

    /// Presses and releases the pointer on the node `key` names.
    fn click_on(l: &mut Launcher, key: celestina_ui::Key, index: &[DesktopEntry]) -> Outcome {
        let rect = l
            .tree
            .node_by_key(key)
            .map(|id| l.tree.rect(id))
            .expect("the node is laid out");
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let now = Instant::now();
        l.handle(&press(x, y), index, &Context::empty(), now);
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 3,
        };
        l.handle(&release, index, &Context::empty(), now)
    }

    #[test]
    fn the_clear_button_empties_the_query_and_keeps_the_launcher_and_the_focus() {
        let index = [entry("aa", "Aa"), entry("ab", "Ab")];
        let mut l = launcher(&index);
        sized(&mut l, (2560.0, 1440.0));
        typed(&mut l, "ab", &index);
        l.apply(Instant::now(), &mut |s, _, _| s.to_owned());
        l.tree
            .layout_measured((2560.0, 1440.0), |s, _, _| (7.0 * s.len() as f32, 16.0));
        assert_eq!(l.state().query.text(), "ab");

        let o = click_on(&mut l, view::clear_key(), &index);
        assert_eq!(o.action, None, "the launcher stays open");
        assert!(o.changed);
        assert_eq!(l.state().query.text(), "");
        assert_eq!(
            l.tree.field(view::FIELD).map(|f| f.text().to_owned()),
            Some(String::new())
        );
        assert_eq!(l.state().rows.len(), 2, "an empty query lists the index");
        assert!(l.stale);
        // The focus stays in the field: the next key still types.
        typed(&mut l, "a", &index);
        assert_eq!(l.state().query.text(), "a");
    }

    fn backspace(pressed: bool, shift: bool, ctrl: bool) -> InputEvent {
        InputEvent::Key {
            keysym: XKB_KEY_BACKSPACE,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                shift,
                ctrl,
                ..Modifiers::default()
            },
            pressed,
            serial: 1,
        }
    }

    fn text(l: &Launcher) -> String {
        l.tree
            .field(view::FIELD)
            .map(|f| f.text().to_owned())
            .unwrap_or_default()
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn repeated_backspace_deletes_one_grapheme_each_repeat() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "abc", &index);
        let t0 = Instant::now();
        // One grapheme of two scalars at the end.
        l.handle(
            &InputEvent::Paste("e\u{301}".to_owned()),
            &index,
            &Context::empty(),
            t0,
        );
        l.handle(
            &backspace(true, false, false),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(text(&l), "abc", "the press deletes the whole grapheme");
        for (i, want) in [(0, "ab"), (1, "a"), (2, "")] {
            let at = t0 + MS(290 + 21 * i);
            let o = l.handle(
                &repeat(XKB_KEY_BACKSPACE, None),
                &index,
                &Context::empty(),
                at,
            );
            assert!(o.changed && o.action.is_none());
            assert_eq!(text(&l), want);
            assert_eq!(l.state().query.text(), want);
        }
        // The frame the last repeat asked for is built, as `input` does.
        l.apply(t0 + MS(332), &mut |s, _, _| s.to_owned());
        let past = l.handle(
            &repeat(XKB_KEY_BACKSPACE, None),
            &index,
            &Context::empty(),
            t0 + MS(353),
        );
        assert!(!past.changed, "an empty field asks for no frame");
        assert_eq!(past.action, None, "the launcher stays open");
        assert_eq!(text(&l), "");
        let up = l.handle(
            &backspace(false, false, false),
            &index,
            &Context::empty(),
            t0 + MS(360),
        );
        assert_eq!(up.action, None);
        assert_eq!(text(&l), "");
    }

    #[test]
    fn a_held_backspace_with_no_repeat_deletes_once() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "steam", &index);
        let t0 = Instant::now();
        l.handle(
            &backspace(true, false, false),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(text(&l), "stea");
        assert!(!l.advance(t0 + MS(2000)), "no timer is left");
        assert_eq!(text(&l), "stea");
        assert_eq!(l.state().query.text(), "stea");
    }

    #[test]
    fn a_repeated_ctrl_backspace_deletes_a_word_each_repeat() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "one two three", &index);
        let t0 = Instant::now();
        l.handle(&backspace(true, false, true), &index, &Context::empty(), t0);
        assert_eq!(text(&l), "one two ");
        let ctrl_repeat = InputEvent::KeyRepeat {
            keysym: XKB_KEY_BACKSPACE,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
            serial: 1,
        };
        l.handle(&ctrl_repeat, &index, &Context::empty(), t0 + MS(290));
        assert_eq!(text(&l), "one ");
        l.handle(&ctrl_repeat, &index, &Context::empty(), t0 + MS(311));
        assert_eq!(text(&l), "");
        assert_eq!(l.state().query.text(), "");
    }

    #[test]
    fn shift_backspace_repeats_delete_too() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "steam", &index);
        let t0 = Instant::now();
        l.handle(&backspace(true, true, false), &index, &Context::empty(), t0);
        assert_eq!(text(&l), "stea");
        let shift_repeat = InputEvent::KeyRepeat {
            keysym: XKB_KEY_BACKSPACE,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
            serial: 1,
        };
        l.handle(&shift_repeat, &index, &Context::empty(), t0 + MS(290));
        assert_eq!(text(&l), "ste");
        assert_eq!(l.state().query.text(), "ste");
    }

    #[test]
    fn a_backspace_during_a_composition_edits_as_the_field_does() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "abcdef", &index);
        let t0 = Instant::now();
        l.handle(
            &InputEvent::Preedit {
                text: "ni".to_owned(),
                cursor: 2,
            },
            &index,
            &Context::empty(),
            t0,
        );
        let has_preedit = |l: &Launcher| {
            l.tree
                .field(view::FIELD)
                .is_some_and(|f| f.preedit().is_some())
        };
        assert!(has_preedit(&l));
        l.handle(
            &backspace(true, false, false),
            &index,
            &Context::empty(),
            t0,
        );
        assert!(!has_preedit(&l), "the press ends the composition");
        assert_eq!(text(&l), "abcde");
        l.handle(
            &repeat(XKB_KEY_BACKSPACE, None),
            &index,
            &Context::empty(),
            t0 + MS(290),
        );
        assert_eq!(text(&l), "abcd");
        assert_eq!(l.state().query.text(), "abcd");
    }

    #[test]
    fn the_selector_repeats_backspace_as_the_field_does() {
        let mut l = selector(&bubbles(&[1, 2]));
        typed(&mut l, "abc", &[]);
        let t0 = Instant::now();
        l.handle(&backspace(true, false, false), &[], &Context::empty(), t0);
        assert_eq!(text(&l), "ab");
        l.handle(
            &repeat(XKB_KEY_BACKSPACE, None),
            &[],
            &Context::empty(),
            t0 + MS(290),
        );
        assert_eq!(text(&l), "a");
        assert_eq!(l.state().query.text(), "a");
    }

    #[test]
    fn enter_on_the_calculator_row_copies_and_the_launcher_closes_350_ms_later() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2*(3+4)^2", &index);
        let t0 = Instant::now();
        let enter = l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        assert_eq!(enter.action, Some(LauncherAction::Copy("98".to_owned())));
        assert!(
            !enter.action.as_ref().is_some_and(LauncherAction::closes),
            "a copy does not close at once"
        );
        assert!(l.state().copied && l.stale, "the row says it copied");
        assert!(l.advance(t0 + Duration::from_millis(100)), "redraws");
        assert!(!l.take_finished());
        l.advance(t0 + Duration::from_millis(349));
        assert!(!l.take_finished(), "not yet at +349 ms");
        l.advance(t0 + Duration::from_millis(350));
        assert!(l.take_finished(), "done at +350 ms");
        assert!(!l.take_finished(), "and only once");
        assert!(!l.advance(t0 + Duration::from_millis(400)));
        assert!(!l.take_finished());
    }

    #[test]
    fn a_refused_copy_neither_says_copied_nor_closes() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        let t0 = Instant::now();
        let enter = l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        assert_eq!(enter.action, Some(LauncherAction::Copy("4".to_owned())));
        l.copy_refused();
        assert!(!l.state().copied, "the row does not say copied");
        assert!(!l.advance(t0 + COPY_CLOSE));
        assert!(!l.take_finished(), "the launcher stays open");
        let again = l.handle(
            &key(RETURN, None, false),
            &index,
            &Context::empty(),
            t0 + COPY_CLOSE,
        );
        assert_eq!(
            again.action,
            Some(LauncherAction::Copy("4".to_owned())),
            "Enter can try again"
        );
    }

    #[test]
    fn a_second_enter_does_not_copy_again() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        let t0 = Instant::now();
        let enter = l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        assert_eq!(enter.action, Some(LauncherAction::Copy("4".to_owned())));
        let again = l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        assert_eq!(again.action, None, "the copy stands once");
    }

    #[test]
    fn without_the_clipboard_duty_enter_on_the_calculator_row_does_nothing() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher_copying(&index, false);
        typed(&mut l, "2+2", &index);
        l.stale = false;
        let t0 = Instant::now();
        let enter = l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        assert_eq!(enter.action, None);
        assert!(!l.state().copied && !l.stale, "nothing changes");
        assert!(!l.advance(t0 + Duration::from_secs(1)));
        assert!(!l.take_finished(), "and the launcher stays open");
    }

    #[test]
    fn escape_inside_the_wait_closes_once_and_the_copy_does_not_close_again() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        let t0 = Instant::now();
        l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        let esc = l.handle(&key(ESCAPE, None, false), &index, &Context::empty(), t0);
        assert_eq!(esc.action, Some(LauncherAction::Close));
        l.advance(t0 + Duration::from_millis(500));
        assert!(!l.take_finished(), "the close reset the wait");
    }

    #[test]
    fn losing_the_focus_inside_the_wait_resets_it_too() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        let t0 = Instant::now();
        l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        let lost = l.handle(&InputEvent::FocusLost, &index, &Context::empty(), t0);
        assert_eq!(lost.action, Some(LauncherAction::Close));
        l.advance(t0 + Duration::from_millis(500));
        assert!(!l.take_finished());
    }

    #[test]
    fn typing_after_the_copy_cancels_the_pending_close() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        let t0 = Instant::now();
        l.handle(&key(RETURN, None, false), &index, &Context::empty(), t0);
        typed(&mut l, "3", &index);
        assert!(!l.state().copied);
        l.advance(t0 + Duration::from_millis(500));
        assert!(!l.take_finished());
    }

    #[test]
    fn the_calculator_row_is_chosen_not_launched_and_the_selector_never_has_it() {
        let index = [entry("aa", "Aa")];
        let mut l = launcher(&index);
        typed(&mut l, "2+2", &index);
        assert_eq!(l.state().selected, 0);
        assert!(matches!(l.state().rows[0], Row::Calc { .. }));
        assert_eq!(l.chosen_window(), None);
    }

    // The scrolled list (CEL-I-017).

    fn tools(n: usize) -> Vec<DesktopEntry> {
        (0..n)
            .map(|i| entry(&format!("t{i:03}"), &format!("Tool {i:03}")))
            .collect()
    }

    /// A sized launcher over `n` applications.
    fn listing(index: &[DesktopEntry]) -> Launcher {
        let mut l = launcher(index);
        sized(&mut l, (2560.0, 1440.0));
        l
    }

    /// What a frame does at `now`: builds the view when stale and lays out.
    fn relayout(l: &mut Launcher, now: Instant) {
        l.apply(now, &mut |s, _, _| s.to_owned());
        l.tree
            .layout_measured(l.size, |s, _, _| (7.0 * s.len() as f32, 16.0));
    }

    #[test]
    fn the_card_alone_casts_the_floating_shadow_near_it() {
        let index = tools(3);
        // Before the first layout the card has no area and casts nothing.
        let bare = launcher(&index);
        let unlaid = bare.shadow_caster(Instant::now());
        let floating = bare.theme.shadow.floating;
        assert!(unlaid.is_none_or(|c| floating
            .layer(&[c], Rect::whole((2560.0, 1440.0)))
            .is_none()));
        let l = listing(&index);
        // Past any fade the new card has.
        let now = Instant::now() + Duration::from_secs(1);
        let caster = l.shadow_caster(now).expect("the card casts");
        assert_eq!(caster.rect, rect_of(&l, view::card_key()));
        assert_eq!(caster.radius, l.theme.radius_lg);
        assert_eq!(caster.weight, 1.0);
        let shadow = l.theme.shadow.floating;
        assert_eq!(shadow, Theme::dark().shadow.floating, "not the capsule one");
        let surface = Rect::whole(l.size);
        let layer = shadow.layer(&[caster], surface).expect("on the surface");
        assert!(layer.w < surface.w && layer.h < surface.h, "{layer:?}");
        let reach = 3.0 * shadow.sigma() + 32.0;
        assert!(layer.x >= caster.rect.x - reach, "{layer:?}");
        assert!(
            layer.y + layer.h <= caster.rect.y + caster.rect.h + shadow.offset_y + reach,
            "{layer:?}"
        );
    }

    fn rect_of(l: &Launcher, key: celestina_ui::Key) -> Rect {
        l.tree
            .node_by_key(key)
            .map(|id| l.tree.rect(id))
            .expect("the node is laid out")
    }

    fn wheel_at(x: f32, y: f32, vertical: f32) -> InputEvent {
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical,
            notches: 0.0,
        }
    }

    /// Wheels `vertical` px over the row `i`.
    fn wheel_over_row(
        l: &mut Launcher,
        i: usize,
        vertical: f32,
        index: &[DesktopEntry],
        now: Instant,
    ) {
        let r = rect_of(l, view::row_key(i));
        l.handle(
            &wheel_at(r.x + r.w / 2.0, r.y + r.h / 2.0, vertical),
            index,
            &Context::empty(),
            now,
        );
        relayout(l, now);
    }

    fn down(l: &mut Launcher, times: usize, index: &[DesktopEntry], now: Instant) {
        for _ in 0..times {
            l.handle(
                &key(XKB_KEY_DOWN, None, false),
                index,
                &Context::empty(),
                now,
            );
        }
        relayout(l, now);
    }

    #[test]
    fn a_wheel_notch_scrolls_two_rows_and_a_touchpad_its_pixels() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        let r = rect_of(&l, view::row_key(2));
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        // niri sends a notch as 15 px and one notch.
        let notch = InputEvent::Axis {
            x: at.0,
            y: at.1,
            horizontal: 0.0,
            vertical: 15.0,
            notches: 1.0,
        };
        l.handle(&notch, &index, &Context::empty(), t0);
        assert_eq!(l.scroll.offset(), celestina_ui::scrolling::WHEEL_STEP);
        relayout(&mut l, t0);
        // A finger has no notches: its pixels pass through.
        let r = rect_of(&l, view::row_key(4));
        l.handle(
            &wheel_at(r.x + 4.0, r.y + 4.0, 10.0),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(
            l.scroll.offset(),
            celestina_ui::scrolling::WHEEL_STEP + 10.0
        );
    }

    #[test]
    fn a_wheel_over_a_row_scrolls_the_list_at_once_and_shows_the_bar() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        assert!(l.thumb_until.is_none());
        wheel_over_row(&mut l, 2, 120.0, &index, t0);
        assert_eq!(l.scroll.offset(), 120.0);
        assert_eq!(l.thumb_until, Some(t0 + scrolling::THUMB_LINGER));
        let area = rect_of(&l, view::area_key());
        assert_eq!(rect_of(&l, view::inner_key()).y, area.y - 120.0);
        // The wheel jumps: the column is drawn where it is laid out.
        let inner = l.tree.node_by_key(view::inner_key()).expect("inner");
        assert_eq!(l.tree.painted_rect(inner, t0), l.tree.rect(inner));
        assert!(l.tree.node_by_key(view::thumb_key()).is_some());
        // Row 3 (120 / 40) is the first row in view.
        assert_eq!(rect_of(&l, view::row_key(3)).y, area.y);
        // On the area itself, past the last row's end it also scrolls.
        let r = rect_of(&l, view::row_key(4));
        l.handle(
            &wheel_at(r.x + 4.0, r.y + 4.0, -50.0),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(l.scroll.offset(), 70.0);
    }

    #[test]
    fn a_wheel_over_the_field_or_the_tab_row_does_not_scroll() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        let field = rect_of(&l, view::field_key());
        l.handle(
            &wheel_at(field.x + 20.0, field.y + 5.0, 120.0),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(l.scroll.offset(), 0.0);
        assert!(l.thumb_until.is_none());
        // On the card's padding and outside the card: no list key either.
        let card = l.card();
        l.handle(
            &wheel_at(card.x + 2.0, card.y + 2.0, 120.0),
            &index,
            &Context::empty(),
            t0,
        );
        l.handle(
            &wheel_at(card.x - 20.0, card.y + 200.0, 120.0),
            &index,
            &Context::empty(),
            t0,
        );
        assert_eq!(l.scroll.offset(), 0.0);
    }

    #[test]
    fn a_list_that_fits_has_nothing_to_scroll() {
        let index = tools(5);
        let mut l = listing(&index);
        let t0 = Instant::now();
        wheel_over_row(&mut l, 1, 120.0, &index, t0);
        assert_eq!(l.scroll.offset(), 0.0);
        assert!(l.thumb_until.is_none(), "no bar for a list that fits");
        assert!(l.tree.node_by_key(view::thumb_key()).is_none());
    }

    #[test]
    fn down_from_the_last_visible_row_reveals_the_next_with_a_slide() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        down(&mut l, 6, &index, t0);
        assert_eq!(l.state().selected, 6);
        assert_eq!(l.scroll.offset(), 0.0, "row 6 is clear of the edge");
        down(&mut l, 2, &index, t0);
        assert_eq!(l.state().selected, 8);
        let reach = Theme::dark().scroll_edge.reach();
        assert_eq!(l.scroll.offset(), 40.0 + reach, "clear of the edge");
        assert!(l.thumb_until.is_some());
        let inner = l.tree.node_by_key(view::inner_key()).expect("inner");
        let (laid, drawn) = (l.tree.rect(inner), l.tree.painted_rect(inner, t0));
        assert!(
            drawn.y > laid.y,
            "the column still slides up from where it was"
        );
        let later = t0 + Duration::from_millis(400);
        assert_eq!(l.tree.painted_rect(inner, later), l.tree.rect(inner));
    }

    #[test]
    fn up_from_the_first_row_wraps_to_the_last_at_the_bottom_and_back() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        l.handle(&key(XKB_KEY_UP, None, false), &index, &Context::empty(), t0);
        relayout(&mut l, t0);
        assert_eq!(l.state().selected, 29);
        assert_eq!(l.scroll.offset(), 30.0 * 40.0 - 8.0 * 40.0);
        l.handle(
            &key(XKB_KEY_DOWN, None, false),
            &index,
            &Context::empty(),
            t0,
        );
        relayout(&mut l, t0);
        assert_eq!(l.state().selected, 0);
        assert_eq!(l.scroll.offset(), 0.0);
    }

    #[test]
    fn typing_resets_the_offset_but_a_new_index_keeps_it() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        wheel_over_row(&mut l, 2, 200.0, &index, t0);
        assert_eq!(l.scroll.offset(), 200.0);
        // The same answers again: the offset stays.
        assert!(!l.set_index(&index, &Context::empty()));
        assert_eq!(l.scroll.offset(), 200.0);
        // A longer index: the selected row (0) still exists, the offset stays.
        let longer = tools(40);
        assert!(l.set_index(&longer, &Context::empty()));
        relayout(&mut l, t0);
        assert_eq!(l.scroll.offset(), 200.0);
        // A shorter one clamps it to its end (10 rows: 400 - 320).
        let short = tools(10);
        assert!(l.set_index(&short, &Context::empty()));
        relayout(&mut l, t0);
        assert_eq!(l.scroll.offset(), 80.0);
        // The selection was reset to row 0 by nothing here; it is visible.
        assert_eq!(l.state().selected, 0);

        let mut l = listing(&longer);
        wheel_over_row(&mut l, 2, 200.0, &longer, t0);
        typed(&mut l, "t", &longer);
        relayout(&mut l, t0);
        assert_eq!(l.scroll.offset(), 0.0, "a new answer starts at the top");
        assert!(l.thumb_until.is_none(), "and no bar shows for it");
    }

    #[test]
    fn a_new_index_that_drops_the_selected_row_brings_the_new_selection_into_view() {
        let index = tools(40);
        let mut l = listing(&index);
        let t0 = Instant::now();
        down(&mut l, 30, &index, t0);
        assert_eq!(l.state().selected, 30);
        let short = tools(10);
        assert!(l.set_index(&short, &Context::empty()));
        relayout(&mut l, t0);
        assert_eq!(l.state().selected, 0);
        assert_eq!(l.scroll.offset(), 0.0);
    }

    #[test]
    fn the_bar_stays_800_ms_after_the_last_move_then_is_rebuilt_once_without_it() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        wheel_over_row(&mut l, 2, 120.0, &index, t0);
        l.stale = false;
        assert!(l.advance(t0 + Duration::from_millis(799)), "a frame is due");
        assert!(!l.stale, "nothing to rebuild while it lingers");
        assert!(l.thumb_until.is_some());
        assert!(!l.advance(t0 + Duration::from_millis(800)));
        assert!(l.thumb_until.is_none());
        assert!(l.stale, "rebuilt once with the bar hidden");
        relayout(&mut l, t0 + Duration::from_millis(800));
        assert!(!l.stale);
        assert!(!l.advance(t0 + Duration::from_millis(900)), "and no more");
        assert!(!l.stale);
        // Another move starts the 800 ms again.
        wheel_over_row(&mut l, 5, 40.0, &index, t0 + Duration::from_secs(2));
        assert!(l.thumb_until.is_some());
    }

    #[test]
    fn the_ring_is_none_for_a_row_out_of_view_and_clipped_for_a_half_visible_one() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        down(&mut l, 1, &index, t0);
        l.handle(&key(XKB_KEY_UP, None, false), &index, &Context::empty(), t0);
        relayout(&mut l, t0);
        assert_eq!(l.state().selected, 0);
        let area = rect_of(&l, view::area_key());
        let full = l.ring(t0).expect("row 0 is in view");
        assert_eq!((full.y, full.h), (area.y, 40.0));
        // 20 px of row 0 are scrolled away: the ring is cut at the area.
        wheel_over_row(&mut l, 2, 20.0, &index, t0);
        let half = l.ring(t0).expect("row 0 is half in view");
        assert_eq!((half.y, half.h), (area.y, 20.0));
        assert!(half.y >= area.y && half.y + half.h <= area.y + area.h);
        // Scrolled fully away: no ring, not outside the card.
        wheel_over_row(&mut l, 5, 400.0, &index, t0);
        assert_eq!(l.ring(t0), None);
        // Row 8 revealed at the bottom, then 20 px back up: its lower half
        // is under the area's end, and the ring is cut there.
        wheel_over_row(&mut l, 12, -1000.0, &index, t0);
        down(&mut l, 8, &index, t0);
        assert_eq!(l.state().selected, 8);
        let shown = 40.0 + Theme::dark().scroll_edge.reach();
        assert_eq!(l.scroll.offset(), shown);
        wheel_over_row(&mut l, 5, 20.0 - shown, &index, t0);
        let cut = l.ring(t0).expect("half of row 8 is in view");
        assert_eq!((cut.y, cut.h), (area.y + area.h - 20.0, 20.0));
    }

    #[test]
    fn a_click_on_a_half_hidden_row_launches_that_row() {
        let index = tools(30);
        let mut l = listing(&index);
        let t0 = Instant::now();
        wheel_over_row(&mut l, 2, 20.0, &index, t0);
        let area = rect_of(&l, view::area_key());
        let row0 = rect_of(&l, view::row_key(0));
        assert_eq!(row0.y, area.y - 20.0, "laid out above the area's top");
        let (x, y) = (area.x + 100.0, area.y + 5.0);
        l.handle(&press(x, y), &index, &Context::empty(), t0);
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 3,
        };
        assert_eq!(
            l.handle(&release, &index, &Context::empty(), t0).action,
            Some(LauncherAction::Launch(Box::new(index[0].clone()))),
            "the hidden half's row, not the one under"
        );
        // Above the area the same row is not under the pointer.
        let (x, y) = (area.x + 100.0, area.y - 5.0);
        l.handle(&press(x, y), &index, &Context::empty(), t0);
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: 0x110,
            serial: 3,
        };
        assert_eq!(
            l.handle(&release, &index, &Context::empty(), t0).action,
            None
        );
    }

    #[test]
    fn holding_down_through_three_hundred_rows_restarts_the_slide_each_time() {
        let index = tools(300);
        let mut l = listing(&index);
        let t0 = Instant::now();
        let step = Duration::from_millis(40);
        for i in 1..300u32 {
            let now = t0 + step * i;
            l.handle(&repeat(XKB_KEY_DOWN, None), &index, &Context::empty(), now);
            relayout(&mut l, now);
            assert_eq!(l.state().selected, i as usize);
            let inner = l.tree.node_by_key(view::inner_key()).expect("inner");
            let lag = l.tree.painted_rect(inner, now).y - l.tree.rect(inner).y;
            assert!(
                (0.0..=4.0 * 40.0).contains(&lag),
                "the column is drawn {lag} px behind its place at step {i}"
            );
            // Rows that left are fading out and do not count.
            let built: Vec<_> = l
                .tree
                .painted_children(inner, now)
                .into_iter()
                .map(|(key, _, _)| key)
                .collect();
            assert!(
                built.contains(&view::row_key(i as usize)),
                "the selected row is built at step {i}"
            );
            // At most the rows in view and the margin on both sides.
            assert!(
                built.len() <= 8 + 2 * 4 + 1,
                "{} rows at step {i}",
                built.len()
            );
        }
        assert_eq!(l.scroll.offset(), 300.0 * 40.0 - 8.0 * 40.0);
    }

    fn chord(keysym: u32, ctrl: bool, alt: bool, shift: bool) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                ctrl,
                alt,
                shift,
                ..Modifiers::default()
            },
            pressed: true,
            serial: 1,
        }
    }

    fn grouped() -> Vec<DesktopEntry> {
        let with = |id: &str, cats: &str| DesktopEntry {
            categories: vec![cats.to_owned()],
            ..entry(id, id)
        };
        vec![
            with("zed", "Development"),
            with("fox", "Network"),
            with("chess", "Game"),
        ]
    }

    /// A launcher on the Recent tab (the way the app opens it), sized.
    fn opened(index: &[DesktopEntry], view: ListView) -> Launcher {
        let mut l = Launcher::new(
            SurfaceId(5),
            OutputId(1),
            &Theme::dark(),
            false,
            HashMap::new(),
            None,
            view,
            index,
            &Context::empty(),
        );
        l.set_can_copy(true);
        sized(&mut l, (2560.0, 1440.0));
        l
    }

    fn open_tab(l: &Launcher) -> usize {
        let tabs = l.state.visible_tabs();
        tabs.iter().position(|t| *t == l.state.tab).expect("open")
    }

    #[test]
    fn the_launcher_opens_on_recent_with_the_view_it_is_given() {
        let index = grouped();
        let l = opened(&index, ListView::Grid);
        assert_eq!(l.state.tab, state::Tab::Recent);
        assert_eq!(l.state.view, ListView::Grid);
    }

    #[test]
    fn ctrl_tab_steps_the_tabs_and_wraps_and_the_shifted_chord_goes_back() {
        let index = grouped();
        let mut l = opened(&index, ListView::List);
        let count = l.state.visible_tabs().len();
        assert_eq!(count, 5);
        let now = Instant::now();
        let o = l.handle(
            &chord(XKB_KEY_TAB, true, false, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(o.action, None);
        assert_eq!(open_tab(&l), 1);
        for _ in 0..count - 1 {
            l.handle(
                &chord(XKB_KEY_TAB, true, false, false),
                &index,
                &Context::empty(),
                now,
            );
        }
        assert_eq!(open_tab(&l), 0, "wrapped");
        l.handle(
            &chord(XKB_KEY_TAB, true, false, true),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(open_tab(&l), count - 1, "Ctrl+Shift+Tab wraps backwards");
        l.handle(
            &chord(XKB_KEY_ISO_LEFT_TAB, true, false, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(open_tab(&l), count - 2);
        // A repeat is swallowed.
        let rep = InputEvent::KeyRepeat {
            keysym: XKB_KEY_TAB,
            code: 0,
            utf8: None,
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
            serial: 1,
        };
        l.handle(&rep, &index, &Context::empty(), now);
        assert_eq!(open_tab(&l), count - 2);
    }

    #[test]
    fn alt_digits_open_the_nth_tab_and_beyond_the_count_do_nothing() {
        let index = grouped();
        let mut l = opened(&index, ListView::List);
        let now = Instant::now();
        l.handle(
            &chord(0x33, false, true, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.tab, l.state.visible_tabs()[2]);
        l.handle(
            &chord(0x39, false, true, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.tab, l.state.visible_tabs()[2]);
        assert_eq!(text(&l), "");
        // Alt with a letter reaches the field as before: it inserts nothing.
        let mut a = chord(u32::from('a'), false, true, false);
        if let InputEvent::Key { utf8, .. } = &mut a {
            *utf8 = Some("a".to_owned());
        }
        let o = l.handle(&a, &index, &Context::empty(), now);
        assert_eq!(o.action, None);
        assert_eq!(text(&l), "");
        assert_eq!(l.state.tab, l.state.visible_tabs()[2]);
    }

    #[test]
    fn ctrl_g_toggles_the_view_without_closing() {
        let index = grouped();
        let mut l = opened(&index, ListView::List);
        let now = Instant::now();
        let o = l.handle(
            &chord(0x67, true, false, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(o.action, Some(LauncherAction::SetView(ListView::Grid)));
        assert!(!LauncherAction::SetView(ListView::Grid).closes());
        assert_eq!(l.state.view, ListView::Grid);
        assert_eq!(l.state.selected, 0);
        let o = l.handle(
            &chord(0x47, true, false, true),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(o.action, Some(LauncherAction::SetView(ListView::List)));
        assert_eq!(l.state.view, ListView::List);
    }

    #[test]
    fn a_click_on_the_view_button_toggles_the_view() {
        let index = grouped();
        let mut l = opened(&index, ListView::List);
        let o = click_on(&mut l, view::view_button_key(), &index);
        assert_eq!(o.action, Some(LauncherAction::SetView(ListView::Grid)));
    }

    #[test]
    fn grid_right_moves_the_selection_only_while_the_field_is_empty() {
        let index = tools(14);
        let mut l = opened(&index, ListView::Grid);
        let now = Instant::now();
        l.handle(
            &key(XKB_KEY_TAB, None, true),
            &index,
            &Context::empty(),
            now,
        ); // Ctrl+Tab: All
        assert_eq!(l.state.tab, state::Tab::All);
        l.handle(
            &key(XKB_KEY_RIGHT, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.selected, 1);
        l.handle(
            &key(XKB_KEY_DOWN, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.selected, 7, "a line of six down");
        let rep = InputEvent::KeyRepeat {
            keysym: XKB_KEY_RIGHT,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 1,
        };
        l.handle(&rep, &index, &Context::empty(), now);
        assert_eq!(l.state.selected, 8);
        typed(&mut l, "tool", &index);
        l.handle(
            &key(XKB_KEY_RIGHT, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.selected, 0, "the caret moves, not the selection");
    }

    #[test]
    fn the_list_leaves_left_and_right_to_the_field() {
        let index = tools(14);
        let mut l = listing(&index);
        l.handle(
            &key(XKB_KEY_RIGHT, None, false),
            &index,
            &Context::empty(),
            Instant::now(),
        );
        assert_eq!(l.state.selected, 0);
    }

    fn calc_grid(n: usize) -> (Vec<DesktopEntry>, Launcher) {
        let index: Vec<_> = (0..n)
            .map(|i| entry(&format!("t{i:03}"), &format!("2+2 Tool {i:03}")))
            .collect();
        let mut l = opened(&index, ListView::Grid);
        l.state.set_tab(state::Tab::All, &index, &Context::empty());
        typed(&mut l, "2+2", &index);
        relayout(&mut l, Instant::now());
        (index, l)
    }

    #[test]
    fn grid_down_from_the_calculator_row_reaches_cell_zero_and_the_scroll_counts_80_px_lines() {
        let (index, mut l) = calc_grid(60);
        let now = Instant::now();
        assert!(matches!(l.state.rows[0], Row::Calc { .. }));
        l.handle(
            &key(XKB_KEY_DOWN, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.selected, 1);
        l.handle(
            &key(XKB_KEY_UP, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.selected, 0);
        // Up from the calculator row wraps to the last line: its top is
        // 40 + 9 * 80, the extent 40 + 10 * 80.
        l.handle(
            &key(XKB_KEY_UP, None, false),
            &index,
            &Context::empty(),
            now,
        );
        assert!(l.state.selected >= 55);
        assert_eq!(l.scroll.offset(), 40.0 + 10.0 * 80.0 - 320.0);
        l.scroll.wheel(10_000.0);
        assert_eq!(l.scroll.offset(), 520.0);
    }

    #[test]
    fn a_click_on_a_tab_while_typing_empties_the_query_and_the_field() {
        let index = grouped();
        let mut l = opened(&index, ListView::List);
        let now = Instant::now();
        l.handle(
            &key(XKB_KEY_TAB, None, true),
            &index,
            &Context::empty(),
            now,
        );
        typed(&mut l, "zed", &index);
        assert!(l.state.searching());
        relayout(&mut l, now);
        // The open tab, All, is clickable while a query is typed.
        click_on(&mut l, view::tab_key(1), &index);
        assert_eq!(text(&l), "");
        assert_eq!(l.state.query.text(), "");
        assert_eq!(l.state.tab, state::Tab::All);
        assert_eq!(l.state.rows.len(), 3);
        relayout(&mut l, now);
        click_on(&mut l, view::tab_key(2), &index);
        assert_eq!(l.state.tab, l.state.visible_tabs()[2]);
    }

    #[test]
    fn a_group_that_empties_falls_back_to_all_with_the_scroll_at_the_top() {
        let mut index: Vec<_> = (0..30)
            .map(|i| DesktopEntry {
                categories: vec!["Game".to_owned()],
                ..entry(&format!("g{i:02}"), &format!("Game {i:02}"))
            })
            .collect();
        index.push(entry("plain", "Plain"));
        let mut l = opened(&index, ListView::List);
        let now = Instant::now();
        let games = state::Tab::Group(groups::Group::Games);
        let n = l.state.visible_tabs().iter().position(|t| *t == games);
        let digit = 0x31 + u32::try_from(n.expect("a Games tab")).expect("small");
        l.handle(
            &chord(digit, false, true, false),
            &index,
            &Context::empty(),
            now,
        );
        assert_eq!(l.state.tab, games);
        down(&mut l, 12, &index, now);
        assert!(l.scroll.offset() > 0.0);
        let rest = [entry("plain", "Plain")];
        assert!(l.set_index(&rest, &Context::empty()));
        assert_eq!(l.state.tab, state::Tab::All);
        assert_eq!(l.state.selected, 0);
        assert_eq!(l.scroll.offset(), 0.0);
        assert!(!l.keyboard_moved);
    }

    #[test]
    fn the_selector_ignores_the_tab_and_view_chords() {
        let windows = bubbles(&[1, 2]);
        let mut l = selector(&windows);
        let now = Instant::now();
        for ev in [
            chord(XKB_KEY_TAB, true, false, false),
            chord(0x32, false, true, false),
            chord(0x67, true, false, false),
        ] {
            let o = l.handle(&ev, &[], &Context::empty(), now);
            assert_eq!(o.action, None);
        }
        assert_eq!(l.state.view, ListView::List);
        assert_eq!(l.state.tab, state::Tab::Recent);
        assert_eq!(l.state.selected, 0);
    }

    // ---- Search modes, windows, the web and the clipboard (CEL-I-029).

    use crate::clipboard::ClipboardState;
    use search::Mode;

    /// Types `text` over `cx`, one key each.
    fn typed_over(l: &mut Launcher, text: &str, cx: &Context<'_>) {
        for c in text.chars() {
            let s = c.to_string();
            let o = l.handle(&key(u32::from(c), Some(&s), false), &[], cx, Instant::now());
            assert_eq!(o.action, None);
        }
    }

    fn enter(l: &mut Launcher, cx: &Context<'_>, now: Instant) -> Outcome {
        l.handle(&key(RETURN, None, false), &[], cx, now)
    }

    fn clipboard_of(texts: &[&str], snapshot: u64) -> ClipboardState {
        use crate::clipboard::worker::{ClipboardEvent, Preview, Row as ClipRow};
        let mut state = ClipboardState::default();
        state.apply(ClipboardEvent::Changed {
            rows: texts
                .iter()
                .enumerate()
                .map(|(index, text)| ClipRow {
                    index,
                    preview: Preview::Text((*text).to_owned()),
                })
                .collect(),
            total: texts.len(),
            snapshot,
        });
        state
    }

    #[test]
    fn a_command_and_a_space_enter_the_mode_and_backspace_gives_the_command_back() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p", &cx);
        assert_eq!((l.state.mode, text(&l).as_str()), (None, "/p"));
        typed_over(&mut l, " ", &cx);
        assert_eq!(l.state.mode, Some(Mode::Clipboard));
        assert_eq!(text(&l), "", "the field is emptied");
        assert_eq!(l.state.query.text(), "");
        // Typed text is the mode's query; a Backspace that only edits stays.
        typed_over(&mut l, "ab", &cx);
        let back = key(XKB_KEY_BACKSPACE, None, false);
        l.handle(&back, &[], &cx, Instant::now());
        l.handle(&back, &[], &cx, Instant::now());
        assert_eq!(
            (l.state.mode, text(&l).as_str()),
            (Some(Mode::Clipboard), "")
        );
        // With the field empty it leaves the mode and restores the command.
        let o = l.handle(&back, &[], &cx, Instant::now());
        assert!(o.changed && o.action.is_none());
        assert_eq!((l.state.mode, text(&l).as_str()), (None, "/p"));
        assert_eq!(l.state.query.text(), "/p");
        assert_eq!(l.state.rows, [Row::Mode(Mode::Clipboard)]);
        // A pasted command with its query enters too.
        let mut l = opened(&[], ListView::List);
        l.handle(
            &InputEvent::Paste("/N rust".to_owned()),
            &[],
            &cx,
            Instant::now(),
        );
        assert_eq!((l.state.mode, text(&l).as_str()), (Some(Mode::Web), "rust"));
    }

    #[test]
    fn a_held_backspace_does_not_leave_the_mode() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/n a", &cx);
        let repeat = InputEvent::KeyRepeat {
            keysym: XKB_KEY_BACKSPACE,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            serial: 1,
        };
        l.handle(&repeat, &[], &cx, Instant::now());
        l.handle(&repeat, &[], &cx, Instant::now());
        assert_eq!((l.state.mode, text(&l).as_str()), (Some(Mode::Web), ""));
    }

    #[test]
    fn enter_on_a_mode_row_enters_it_and_the_launcher_stays_open() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/n", &cx);
        assert_eq!(l.state.rows.first(), Some(&Row::Mode(Mode::Web)));
        let o = enter(&mut l, &cx, Instant::now());
        assert!(o.action.is_none() && o.changed);
        assert_eq!((l.state.mode, text(&l).as_str()), (Some(Mode::Web), ""));
    }

    #[test]
    fn enter_on_the_web_row_opens_the_encoded_url() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/n rust lifetimes", &cx);
        let o = enter(&mut l, &cx, Instant::now());
        assert_eq!(
            o.action,
            Some(LauncherAction::OpenUrl(format!(
                "{}rust%20lifetimes",
                search::web::SEARCH_URL
            )))
        );
        assert!(o.action.is_some_and(|a| a.closes()));
    }

    #[test]
    fn ctrl_tab_in_a_mode_steps_the_modes_and_keeps_the_query() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/n cargo", &cx);
        let now = Instant::now();
        let o = l.handle(&chord(XKB_KEY_TAB, true, false, false), &[], &cx, now);
        assert!(o.changed && o.action.is_none());
        assert_eq!(
            (l.state.mode, text(&l).as_str()),
            (Some(Mode::Clipboard), "cargo")
        );
        assert_eq!(l.state.query.text(), "cargo");
        l.handle(&chord(XKB_KEY_TAB, true, false, true), &[], &cx, now);
        assert_eq!(l.state.mode, Some(Mode::Web));
        // Alt+digit opens the mode at that place; past the fourth, nothing.
        l.handle(&chord(0x34, false, true, false), &[], &cx, now);
        assert_eq!(
            (l.state.mode, text(&l).as_str()),
            (Some(Mode::Emoji), "cargo")
        );
        l.handle(&chord(0x35, false, true, false), &[], &cx, now);
        assert_eq!(l.state.mode, Some(Mode::Emoji));
        // Ctrl+G does nothing in a mode: no view change, no action.
        let o = l.handle(&chord(XKB_KEY_LOWER_G, true, false, false), &[], &cx, now);
        assert_eq!(o.action, None);
        assert_eq!(l.state.view, ListView::List);
        assert_eq!(text(&l), "cargo", "the chord types nothing");
    }

    #[test]
    fn a_click_on_a_mode_pill_opens_it_and_the_clear_button_leaves_the_mode() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/b informe", &cx);
        let now = Instant::now();
        relayout(&mut l, now);
        click_on(&mut l, view::mode_key(1), &[]);
        assert_eq!(
            (l.state.mode, text(&l).as_str()),
            (Some(Mode::Web), "informe")
        );
        relayout(&mut l, now);
        let o = click_on(&mut l, view::clear_key(), &[]);
        assert_eq!(o.action, None);
        assert_eq!((l.state.mode, text(&l).as_str()), (None, ""));
        assert_eq!(l.state.query.text(), "");
        // With an empty field the button still leaves the mode.
        typed_over(&mut l, "/e ", &cx);
        relayout(&mut l, now);
        click_on(&mut l, view::clear_key(), &[]);
        assert_eq!(l.state.mode, None);
    }

    #[test]
    fn enter_on_a_clipboard_row_selects_it_with_the_snapshot_shown() {
        let shown = clipboard_of(&["first", "second"], 41);
        let cx = Context {
            clipboard: &shown,
            clipboard_on: true,
            ..Context::empty()
        };
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        assert_eq!(l.state.rows.len(), 2);
        let t0 = Instant::now();
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, t0);
        let o = enter(&mut l, &cx, t0);
        assert_eq!(
            o.action,
            Some(LauncherAction::ClipSelect {
                index: 1,
                snapshot: 41
            })
        );
        assert!(
            o.action.is_some_and(|a| !a.closes()),
            "it says copied first"
        );
        assert!(l.state.copied);
        assert_eq!(enter(&mut l, &cx, t0).action, None, "not selected twice");
        // The history moving under the copied row does not move the mark.
        let moved = clipboard_of(&["second", "first"], 42);
        let after = Context {
            clipboard: &moved,
            ..cx
        };
        assert!(!l.set_context(&[], &after));
        assert_eq!(l.state.clip_snapshot, 41);
        assert!(l.advance(t0 + MS(10)));
        assert!(!l.advance(t0 + COPY_CLOSE));
        assert!(l.take_finished(), "the launcher closes after the wait");
    }

    #[test]
    fn a_refused_selection_leaves_the_launcher_open_and_unmarked() {
        let shown = clipboard_of(&["first"], 5);
        let cx = Context {
            clipboard: &shown,
            clipboard_on: true,
            ..Context::empty()
        };
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        let t0 = Instant::now();
        assert!(enter(&mut l, &cx, t0).action.is_some());
        l.copy_refused();
        assert!(!l.state.copied);
        assert!(!l.advance(t0 + COPY_CLOSE));
        assert!(!l.take_finished());
        // The rows follow the history again, with its new snapshot.
        let newer = clipboard_of(&["zero", "first"], 6);
        let after = Context {
            clipboard: &newer,
            ..cx
        };
        assert!(l.set_context(&[], &after));
        assert_eq!((l.state.rows.len(), l.state.clip_snapshot), (2, 6));
        // The selection followed its entry, which is now the second.
        assert_eq!(
            enter(&mut l, &after, t0).action,
            Some(LauncherAction::ClipSelect {
                index: 1,
                snapshot: 6
            })
        );
    }

    #[test]
    fn enter_on_a_window_row_focuses_it_or_restores_a_minimised_one() {
        use crate::providers::niri::{NiriModel, Window, Workspace};
        let model = NiriModel {
            workspaces: vec![Workspace {
                id: 10,
                idx: 1,
                name: None,
                output: None,
                is_active: false,
                is_focused: false,
                columns: 0,
            }],
            windows: vec![Window {
                id: 7,
                title: Some("Pug walk".to_owned()),
                workspace_id: Some(10),
                ..Window::default()
            }],
            ..NiriModel::default()
        };
        let minimised = Bubbles {
            windows: vec![celestina_shell::melibea::Window {
                id: 9,
                app_id: None,
                title: Some("Pug hidden".to_owned()),
                icon_name: None,
            }],
            link: crate::bubbles::Link::Live,
        };
        let cx = Context {
            model: Some(&model),
            bubbles: &minimised,
            ..Context::empty()
        };
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "pug", &cx);
        assert_eq!(l.state.rows.len(), 2);
        let now = Instant::now();
        assert_eq!(
            enter(&mut l, &cx, now).action,
            Some(LauncherAction::Focus(7))
        );
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, now);
        assert_eq!(
            enter(&mut l, &cx, now).action,
            Some(LauncherAction::Restore(9))
        );
        // Delete is the selector's key: here it closes no window.
        let delete = l.handle(&key(XKB_KEY_DELETE, None, false), &[], &cx, now);
        assert_eq!(delete.action, None);
        // A window that goes leaves its row.
        assert!(l.set_context(&[], &Context::empty()));
        assert!(l.state.rows.is_empty());
        assert!(!l.set_context(&[], &Context::empty()), "nothing changed");
    }

    #[test]
    fn enter_on_a_switch_found_by_name_runs_it() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "bandeja", &cx);
        assert_eq!(l.state.rows, [Row::Action(Switch::Bandeja)]);
        assert_eq!(
            enter(&mut l, &cx, Instant::now()).action,
            Some(LauncherAction::Switch(Switch::Bandeja))
        );
    }

    #[test]
    fn the_view_toggle_answers_again_so_the_extra_rows_lead_the_grid() {
        use crate::providers::niri::{NiriModel, Window, Workspace};
        let model = NiriModel {
            workspaces: vec![Workspace {
                id: 10,
                idx: 1,
                name: None,
                output: None,
                is_active: false,
                is_focused: false,
                columns: 0,
            }],
            windows: vec![Window {
                id: 7,
                title: Some("Pug walk".to_owned()),
                workspace_id: Some(10),
                ..Window::default()
            }],
            ..NiriModel::default()
        };
        let cx = Context {
            model: Some(&model),
            ..Context::empty()
        };
        let index = [entry("pug", "Pug")];
        let mut l = opened(&index, ListView::List);
        for c in "pug".chars() {
            let s = c.to_string();
            l.handle(
                &key(u32::from(c), Some(&s), false),
                &index,
                &cx,
                Instant::now(),
            );
        }
        assert!(matches!(l.state.rows[0], Row::App(_)));
        l.handle(
            &chord(XKB_KEY_LOWER_G, true, false, false),
            &index,
            &cx,
            Instant::now(),
        );
        assert!(matches!(l.state.rows[0], Row::Window(_)));
        assert_eq!(l.state.grid_lead(), 1);
    }

    #[test]
    fn a_closed_launcher_leaves_its_thumbnail_textures_in_the_bin() {
        let bin = TextureBin::default();
        let mut l = opened(&[], ListView::List);
        l.set_texture_bin(std::rc::Rc::clone(&bin));
        l.state.thumbs.insert(1, celestina_paint::PixmapId(4));
        l.state.thumbs.insert(2, celestina_paint::PixmapId(5));
        drop(l);
        let mut waiting = bin.borrow().clone();
        waiting.sort_by_key(|id| id.0);
        assert_eq!(
            waiting,
            [celestina_paint::PixmapId(4), celestina_paint::PixmapId(5)]
        );
    }

    #[test]
    fn a_selection_refused_after_the_history_moved_answers_from_the_new_rows() {
        let shown = clipboard_of(&["first", "second"], 5);
        let cx = Context {
            clipboard: &shown,
            clipboard_on: true,
            ..Context::empty()
        };
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        let t0 = Instant::now();
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, t0);
        assert!(enter(&mut l, &cx, t0).action.is_some());
        assert!(l.awaits_selection());
        // The history moves while the row says copied: the rows stay.
        let moved = clipboard_of(&["zero", "first", "second"], 6);
        let after = Context {
            clipboard: &moved,
            ..cx
        };
        assert!(!l.set_context(&[], &after));
        assert_eq!(l.state.clip_snapshot, 5);
        // The worker refuses the stale snapshot: the rows are the new ones,
        // the selection still on its entry, and Enter sends the new snapshot.
        assert!(l.selection_refused(&[], &after));
        assert!(!l.state.copied && !l.awaits_selection());
        assert_eq!((l.state.rows.len(), l.state.clip_snapshot), (3, 6));
        assert_eq!(
            enter(&mut l, &after, t0).action,
            Some(LauncherAction::ClipSelect {
                index: 2,
                snapshot: 6
            })
        );
    }

    #[test]
    fn only_a_pending_clipboard_selection_awaits_a_refusal() {
        let shown = clipboard_of(&["first"], 5);
        let cx = Context {
            clipboard: &shown,
            clipboard_on: true,
            ..Context::empty()
        };
        // The calculator's copy is no selection.
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "2+2", &cx);
        let t0 = Instant::now();
        assert!(matches!(
            enter(&mut l, &cx, t0).action,
            Some(LauncherAction::Copy(_))
        ));
        assert!(!l.awaits_selection());
        // A selection awaits until its wait ends.
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        assert!(!l.awaits_selection());
        assert!(enter(&mut l, &cx, t0).action.is_some());
        assert!(l.awaits_selection());
        assert!(!l.advance(t0 + COPY_CLOSE));
        assert!(!l.awaits_selection(), "the wait is over");
    }

    #[test]
    fn a_new_context_keeps_the_selected_row_and_the_ring_or_drops_both() {
        let shown = clipboard_of(&["first", "second"], 5);
        let cx = Context {
            clipboard: &shown,
            clipboard_on: true,
            ..Context::empty()
        };
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        let t0 = Instant::now();
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, t0);
        let moved = clipboard_of(&["zero", "first", "second"], 6);
        let after = Context {
            clipboard: &moved,
            ..cx
        };
        assert!(l.set_context(&[], &after));
        assert_eq!(l.state.selected, 2, "still on its entry");
        assert!(l.keyboard_moved);
        assert_eq!(
            enter(&mut l, &after, t0).action,
            Some(LauncherAction::ClipSelect {
                index: 2,
                snapshot: 6
            })
        );
        // The selected entry leaves the history: the first row, no ring.
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/p ", &cx);
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, t0);
        let gone = clipboard_of(&["zero", "first"], 7);
        assert!(l.set_context(
            &[],
            &Context {
                clipboard: &gone,
                ..cx
            }
        ));
        assert_eq!((l.state.selected, l.keyboard_moved), (0, false));
    }

    // The files and emoji modes (CEL-I-031).

    use search::files::{FileHit, Kind};

    /// A few files under the temporary directory, named after the test and
    /// the process, removed when dropped: the launcher's search never
    /// walks the real home.
    struct Home(PathBuf);

    impl Home {
        fn new(test: &str, files: &[&str]) -> Home {
            let root = std::env::temp_dir()
                .join(format!("celestina-launcher-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("the test tree is created");
            for name in files {
                std::fs::write(root.join(name), b"x").expect("the test file is written");
            }
            Home(root)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn found(name: &str) -> FileHit {
        FileHit {
            path: PathBuf::from("/home/test").join(name),
            name: name.to_owned(),
            parent: "~".to_owned(),
            kind: Kind::Other,
        }
    }

    fn results(generation: u64, names: &[&str]) -> FilesNews {
        FilesNews::Results {
            generation,
            hits: names.iter().map(|name| found(name)).collect(),
            cut: false,
        }
    }

    /// A launcher whose files search walks `home`; the worker's answers
    /// wait in the returned channel, for the test to hand over or not.
    fn over(home: &Home) -> (Launcher, std::sync::mpsc::Receiver<FilesNews>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut l = opened(&[], ListView::List);
        l.set_files_source(
            Some(home.0.clone()),
            Box::new(move |_, news| {
                let _ = tx.send(news);
            }),
        );
        (l, rx)
    }

    fn pasted(l: &mut Launcher, text: &str, cx: &Context<'_>, now: Instant) {
        l.handle(&InputEvent::Paste(text.to_owned()), &[], cx, now);
    }

    #[test]
    fn entering_the_files_mode_asks_once_and_the_current_answer_becomes_rows() {
        let home = Home::new("asks-once", &["report.txt", "notes.md"]);
        let (mut l, _unused) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        assert!(!l.lookup.started(), "nothing walks before the mode");
        typed_over(&mut l, "/b", &cx);
        assert!(!l.lookup.started(), "nor for a command still typed");
        let (mut l, answers) = over(&home);
        pasted(&mut l, "/b rep", &cx, t0);
        assert_eq!(l.state.mode, Some(Mode::Files));
        assert!(l.lookup.started());
        assert!(
            l.lookup.accepts(l.lookup.token(), 1) && !l.lookup.accepts(l.lookup.token(), 2),
            "asked once"
        );
        assert!(l.state.rows.is_empty());
        assert_eq!(l.state.note(), Some(""), "no flash of no results");
        let news = answers
            .recv_timeout(Duration::from_secs(5))
            .expect("the worker answers");
        assert!(l.files_news(l.lookup.token(), news));
        assert_eq!(l.state.rows.len(), 1);
        let opened_path = home.0.join("report.txt");
        assert_eq!(
            enter(&mut l, &cx, t0).action,
            Some(LauncherAction::OpenPath(opened_path))
        );
    }

    #[test]
    fn the_files_mode_with_an_empty_query_shows_its_help_and_asks_no_one() {
        let home = Home::new("help", &["report.txt"]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        typed_over(&mut l, "/b ", &cx);
        assert_eq!(l.state.note(), Some(crate::copy::LAUNCHER_NOTE_FILES));
        assert!(l.lookup.started(), "the walk starts with the mode");
        assert!(
            !l.lookup.accepts(l.lookup.token(), 1),
            "but no query was asked"
        );
        assert_eq!(l.lookup.phase(Instant::now()), state::FilesPhase::Idle);
    }

    #[test]
    fn news_of_an_older_generation_is_ignored() {
        let home = Home::new("older", &[]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        pasted(&mut l, "/b a", &cx, t0);
        typed_over(&mut l, "b", &cx);
        assert!(
            l.lookup.accepts(l.lookup.token(), 2),
            "the second query is the one wanted"
        );
        assert!(
            !l.files_news(l.lookup.token(), results(1, &["old"])),
            "the first is stale"
        );
        assert!(l.state.rows.is_empty());
        assert!(!l.files_news(l.lookup.token(), results(3, &["future"])));
        assert!(l.files_news(l.lookup.token(), results(2, &["ab.txt"])));
        assert_eq!(l.state.rows.len(), 1);
        // The mode is left: whatever arrives is dropped.
        l.state.mode = None;
        assert!(!l.files_news(l.lookup.token(), results(2, &["late"])));
    }

    #[test]
    fn arriving_results_keep_the_selected_row() {
        let home = Home::new("keeps", &[]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        pasted(&mut l, "/b a", &cx, t0);
        assert!(l.files_news(l.lookup.token(), results(1, &["one", "two"])));
        l.handle(&key(XKB_KEY_DOWN, None, false), &[], &cx, t0);
        assert_eq!(l.state.selected, 1);
        assert!(l.files_news(l.lookup.token(), results(1, &["zero", "one", "two"])));
        assert_eq!(l.state.selected, 2, "still on the same file");
        assert_eq!(
            l.state.chosen(),
            Some(&Row::File(found("two"))),
            "the row the keyboard chose"
        );
        assert!(l.keyboard_moved);
        // Its file is no longer an answer: the first row, no ring.
        assert!(l.files_news(l.lookup.token(), results(1, &["nine"])));
        assert_eq!((l.state.selected, l.keyboard_moved), (0, false));
    }

    /// A launcher whose worker dies at its first answer; the test waits
    /// until its thread has ended.
    fn with_a_dead_worker(home: &Home) -> Launcher {
        let mut l = opened(&[], ListView::List);
        l.set_files_source(
            Some(home.0.clone()),
            Box::new(|_, _| panic!("the worker dies here, as a test asked")),
        );
        l
    }

    fn wait_for_the_end(l: &Launcher) {
        let until = Instant::now() + Duration::from_secs(5);
        while l.lookup.alive() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!l.lookup.alive(), "the worker's thread ended");
    }

    #[test]
    fn a_pending_query_shows_the_loader_after_150_ms_and_a_dead_worker_is_given_up_at_5_s() {
        let home = Home::new("giveup", &[]);
        let mut l = with_a_dead_worker(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        pasted(&mut l, "/b zz", &cx, t0);
        wait_for_the_end(&l);
        l.advance(at(149));
        assert_eq!((l.state.loader, l.state.note()), (None, Some("")));
        l.advance(at(150));
        assert_eq!(l.state.note(), Some(crate::copy::LAUNCHER_NOTE_SEARCHING));
        assert!(l.state.loader.is_some_and(|angle| angle >= 0.0));
        l.advance(at(450));
        assert!(
            l.state
                .loader
                .is_some_and(|angle| (angle - 180.0).abs() < 0.01),
            "half a turn in 450 ms: {:?}",
            l.state.loader
        );
        assert_eq!(l.files_wait(at(450)), Some(AMBIENT_FRAME));
        l.advance(at(5_000));
        assert_eq!(l.state.loader, None, "no loader once given up");
        assert_eq!(l.state.note(), None, "the plain no-results line");
        assert!(l.state.rows.is_empty());
        assert_eq!(l.files_wait(at(5_000)), None);
        // A new query waits again.
        typed_over(&mut l, "y", &cx);
        assert_eq!(l.lookup.phase(Instant::now()), state::FilesPhase::Waiting);
    }

    #[test]
    fn a_live_worker_keeps_the_searching_state_past_5_s_and_keys_keep_the_loader() {
        let home = Home::new("alive", &[]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        pasted(&mut l, "/b zz", &cx, t0);
        l.advance(at(200));
        assert!(l.state.loader.is_some());
        // A key typed meanwhile asks again and keeps the loader and its turn.
        l.handle(&key(u32::from('y'), Some("y"), false), &[], &cx, at(250));
        l.advance(at(250));
        assert!(l.state.loader.is_some(), "no flicker on a key");
        l.advance(at(60_000));
        assert!(l.state.loader.is_some());
        assert_eq!(l.state.note(), Some(crate::copy::LAUNCHER_NOTE_SEARCHING));
        // The answer comes, long after: it shows.
        assert!(l.files_news(l.lookup.token(), results(2, &["zzy.txt"])));
        assert_eq!((l.state.loader, l.state.rows.len()), (None, 1));
    }

    #[test]
    fn an_answer_of_another_search_with_the_same_generation_is_ignored() {
        let home = Home::new("token", &[]);
        let (mut l, _answers) = over(&home);
        pasted(&mut l, "/b a", &Context::empty(), Instant::now());
        let token = l.lookup.token();
        assert!(!l.files_news(token + 1, results(1, &["old.txt"])));
        assert!(l.state.rows.is_empty());
        assert!(l.files_news(token, results(1, &["new.txt"])));
        assert_eq!(l.state.rows.len(), 1);
    }

    #[test]
    fn typing_on_drops_the_rows_the_new_query_no_longer_names_at_once() {
        let home = Home::new("narrow", &[]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        pasted(&mut l, "/b rep", &cx, t0);
        assert!(l.files_news(l.lookup.token(), results(1, &["report.txt", "Repo.md"])));
        assert_eq!(l.state.rows.len(), 2);
        // Still named: kept, whatever the case.
        typed_over(&mut l, "o", &cx);
        assert_eq!(l.state.rows.len(), 2);
        assert_eq!(
            l.state.chosen(),
            Some(&Row::File(found("report.txt"))),
            "the selection stays"
        );
        // Not named any more: gone before the answer, and Enter does nothing.
        typed_over(&mut l, "x", &cx);
        assert!(l.state.rows.is_empty());
        assert_eq!(enter(&mut l, &cx, t0).action, None);
    }

    #[test]
    fn reduced_motion_draws_the_loader_without_turning() {
        let home = Home::new("reduced", &[]);
        let (mut l, _answers) = over(&home);
        l.reduced = true;
        let t0 = Instant::now();
        pasted(&mut l, "/b zz", &Context::empty(), t0);
        l.advance(t0 + Duration::from_millis(400));
        assert_eq!(l.state.loader, Some(0.0));
        l.advance(t0 + Duration::from_millis(800));
        assert_eq!(l.state.loader, Some(0.0));
        assert_eq!(
            l.files_wait(t0 + Duration::from_millis(800)),
            Some(Duration::from_millis(4_200)),
            "only the give-up deadline, no frames in between"
        );
    }

    #[test]
    fn a_mode_with_no_home_says_it_is_unavailable() {
        let mut l = opened(&[], ListView::List);
        l.set_files_source(None, Box::new(|_, _| {}));
        pasted(&mut l, "/b x", &Context::empty(), Instant::now());
        assert_eq!(
            l.state.note(),
            Some(crate::copy::LAUNCHER_NOTE_FILES_UNAVAILABLE)
        );
        assert!(!l.lookup.started());
    }

    #[test]
    fn leaving_the_files_mode_drops_its_answer_and_its_pending_query() {
        let home = Home::new("leaves", &[]);
        let (mut l, _answers) = over(&home);
        let cx = Context::empty();
        let t0 = Instant::now();
        pasted(&mut l, "/b a", &cx, t0);
        l.files_news(l.lookup.token(), results(1, &["one"]));
        l.handle(&key(XKB_KEY_BACKSPACE, None, false), &[], &cx, t0);
        l.handle(&key(XKB_KEY_BACKSPACE, None, false), &[], &cx, t0);
        assert_eq!(l.state.mode, None);
        assert!(!l.lookup.accepts(l.lookup.token(), 1));
        // Back in: no row of the earlier visit.
        typed_over(&mut l, " ", &cx);
        assert_eq!(l.state.mode, Some(Mode::Files));
        assert!(l.state.rows.is_empty());
    }

    #[test]
    fn the_selector_never_starts_a_file_search() {
        let home = Home::new("selector", &["report.txt"]);
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut l = selector(&bubbles(&[1, 2]));
        l.set_files_source(
            Some(home.0.clone()),
            Box::new(move |_, news| {
                let _ = tx.send(news);
            }),
        );
        let cx = Context::empty();
        typed_over(&mut l, "/b rep", &cx);
        assert_eq!(l.state.mode, None);
        assert!(!l.lookup.started());
        // The launcher's default search does not start it either.
        let (mut l, _answers) = over(&home);
        typed_over(&mut l, "report", &cx);
        assert!(!l.lookup.started());
    }

    #[test]
    fn enter_on_an_emoji_copies_it_and_the_launcher_closes_350_ms_later() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/e corazon", &cx);
        let heart = "\u{2764}\u{fe0f}";
        let at = l
            .state
            .rows
            .iter()
            .position(|row| matches!(row, Row::Emoji(hit) if hit.glyph == heart))
            .expect("the red heart answers");
        l.state.selected = at;
        let t0 = Instant::now();
        assert_eq!(
            enter(&mut l, &cx, t0).action,
            Some(LauncherAction::Copy(heart.to_owned()))
        );
        assert!(l.state.copied, "the row says it copied");
        assert!(l.advance(t0 + Duration::from_millis(100)));
        assert!(!l.take_finished());
        l.advance(t0 + COPY_CLOSE);
        assert!(l.take_finished());
        // A second Enter does not copy again; without the duty, none.
        assert_eq!(enter(&mut l, &cx, t0).action, None);
        let mut l = opened(&[], ListView::List);
        l.set_can_copy(false);
        typed_over(&mut l, "/e corazon", &cx);
        assert_eq!(enter(&mut l, &cx, t0).action, None);
    }

    #[test]
    fn the_emoji_mode_lists_the_whole_table_for_an_empty_query() {
        let cx = Context::empty();
        let mut l = opened(&[], ListView::List);
        typed_over(&mut l, "/e ", &cx);
        assert_eq!(l.state.rows.len(), search::emoji::hits("").len());
        assert_eq!(l.state.note(), None);
    }
}
