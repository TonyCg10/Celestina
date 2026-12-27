//! The tabs: their state, their order, the strip that scrolls them and the
//! view of one tab (spec "Window": 32 high, 72 to 220 wide, dot or x slot).

use std::{cell::Cell, path::PathBuf, time::Duration};

use celestina_app::{controls::Label, Glide, ViewCx};
use celestina_app_kit::selection;
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, EditorId, Key, View};
use taffy::{AlignItems, LengthPercentageAuto, Position};

use crate::copy;

/// The height of a tab. Token candidate: none names it.
pub const TAB_HEIGHT: f32 = 32.0;
/// The narrowest and the widest a tab gets. Token candidates.
pub const TAB_MIN_WIDTH: f32 = 72.0;
pub const TAB_MAX_WIDTH: f32 = 220.0;
/// The slot of the close `x` and the dirty dot, and the dot. Token candidates.
const SLOT: f32 = 22.0;
const DOT: f32 = 8.0;
const CLOSE_ICON: f32 = 14.0;
const FILE_ICON: f32 = 16.0;
/// The gap between a tab's parts.
const INNER_GAP: f32 = 6.0;

/// One tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    /// Never reused while the window lives; the tab's keys and its tag in
    /// the file dialog.
    pub id: u32,
    /// The editor this tab's text lives in.
    pub editor: EditorId,
    pub path: Option<PathBuf>,
    /// The page shows the editor; otherwise it shows the new-tab page.
    pub document: bool,
    /// The text differs from the file (the session keeps this).
    pub dirty: bool,
    /// A save is under way.
    pub saving: bool,
    /// A grammar applies: the icon is `file-code`, else `file-text`.
    pub code: bool,
}

impl Tab {
    /// A tab for `path`, or the new-tab page when there is none.
    pub fn new(id: u32, path: Option<PathBuf>) -> Tab {
        Tab {
            id,
            editor: EditorId(u64::from(id)),
            document: path.is_some(),
            path,
            dirty: false,
            saving: false,
            code: false,
        }
    }

    /// The name the tab shows: the file's, or the untitled one.
    pub fn title(&self) -> String {
        self.path
            .as_deref()
            .and_then(|path| path.file_name())
            .map_or_else(
                || copy::UNTITLED.to_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
    }
}

/// The key of the tab `id`.
pub fn tab_key(id: u32) -> Key {
    Key::indexed("grafita-tab", u64::from(id))
}

/// The key of the close `x` of the tab `id`.
pub fn close_key(id: u32) -> Key {
    Key::indexed("grafita-tab-close", u64::from(id))
}

/// The key of the editor of the tab `id`.
pub fn editor_key(id: u32) -> Key {
    Key::indexed("grafita-editor", u64::from(id))
}

/// The strip runs to a new offset over this long, as a wheel notch does.
const OFFSET_GLIDE: Duration = Duration::from_millis(180);

/// Where the tabs lie in a strip `available` px wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub tab_width: f32,
    /// What the tabs take together.
    pub content: f32,
    /// What the strip shows of it.
    pub viewport: f32,
    /// Between one tab and the next.
    pub gap: f32,
}

impl Strip {
    /// The tabs share `available` equally between 72 and 220 px each; what
    /// does not fit scrolls.
    pub fn of(count: usize, available: f32, gap: f32) -> Strip {
        let n = count.max(1) as f32;
        let gaps = gap * (n - 1.0);
        let tab_width = ((available - gaps) / n).clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH);
        let content = n * tab_width + gaps;
        Strip {
            tab_width,
            content,
            viewport: content.min(available.max(0.0)),
            gap,
        }
    }

    /// The farthest the strip scrolls.
    pub fn max_offset(&self) -> f32 {
        (self.content - self.viewport).max(0.0)
    }
}

/// The tabs, left to right, and the one shown.
#[derive(Debug)]
pub struct Tabs {
    list: Vec<Tab>,
    active: usize,
    next_id: u32,
    /// How far the strip is scrolled; the view clamps it, for only there is
    /// the width known.
    offset: Cell<f32>,
    /// The active tab is to be brought into view by the next frame.
    reveal: Cell<bool>,
}

impl Tabs {
    /// One tab per path, or one new-tab page when there are none; the last is
    /// active.
    pub fn new(paths: Vec<PathBuf>) -> Tabs {
        let mut tabs = Tabs {
            list: Vec::new(),
            active: 0,
            next_id: 1,
            offset: Cell::new(0.0),
            reveal: Cell::new(true),
        };
        if !tabs.open(paths) {
            tabs.add_page();
        }
        tabs
    }

    pub fn list(&self) -> &[Tab] {
        &self.list
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn current(&self) -> Option<&Tab> {
        self.list.get(self.active)
    }

    pub fn current_mut(&mut self) -> Option<&mut Tab> {
        self.list.get_mut(self.active)
    }

    pub fn get(&self, id: u32) -> Option<&Tab> {
        self.list.iter().find(|tab| tab.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Tab> {
        self.list.iter_mut().find(|tab| tab.id == id)
    }

    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.list.iter().position(|tab| tab.id == id)
    }

    /// The tab whose tab or close key is `key`.
    pub fn owner_of(&self, key: Key) -> Option<u32> {
        self.list
            .iter()
            .find(|tab| key == tab_key(tab.id) || key == close_key(tab.id))
            .map(|tab| tab.id)
    }

    fn fresh(&mut self, path: Option<PathBuf>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.list.push(Tab::new(id, path));
        self.list.len() - 1
    }

    /// A new-tab page after the others, active.
    pub fn add_page(&mut self) {
        self.active = self.fresh(None);
        self.reveal.set(true);
    }

    /// A tab for each path not already open; the last of `paths` is active
    /// (an open one is only focused). True when `paths` was not empty.
    pub fn open(&mut self, paths: Vec<PathBuf>) -> bool {
        let any = !paths.is_empty();
        for path in paths {
            let at = match self
                .list
                .iter()
                .position(|tab| tab.path.as_ref() == Some(&path))
            {
                Some(at) => at,
                None => self.fresh(Some(path)),
            };
            self.active = at;
        }
        if any {
            self.reveal.set(true);
        }
        any
    }

    /// Opens `paths` as [`Tabs::open`] does, except that the first one fills
    /// the active tab when that shows the new-tab page. True when `paths`
    /// was not empty.
    pub fn open_here(&mut self, mut paths: Vec<PathBuf>) -> bool {
        let any = !paths.is_empty();
        let is_page = self.current().is_some_and(|tab| !tab.document);
        let first_free = paths
            .iter()
            .position(|path| !self.list.iter().any(|tab| tab.path.as_ref() == Some(path)));
        if let (true, Some(at)) = (is_page, first_free) {
            let path = paths.remove(at);
            if let Some(tab) = self.current_mut() {
                tab.path = Some(path);
                tab.document = true;
            }
        }
        self.open(paths);
        self.reveal.set(true);
        any
    }

    pub fn activate(&mut self, index: usize) {
        if index < self.list.len() {
            self.active = index;
            self.reveal.set(true);
        }
    }

    /// The next tab (`forward`) or the previous one, wrapping round.
    pub fn cycle(&mut self, forward: bool) {
        let n = self.list.len();
        if n > 1 {
            let at = if forward {
                (self.active + 1) % n
            } else {
                (self.active + n - 1) % n
            };
            self.activate(at);
        }
    }

    /// Removes the tab `id`. The last tab left is replaced by a new-tab
    /// page, so the window never has none. The tab that was next becomes
    /// active when the active one goes.
    pub fn close(&mut self, id: u32) {
        let Some(at) = self.index_of(id) else {
            return;
        };
        self.list.remove(at);
        if self.list.is_empty() {
            self.add_page();
            return;
        }
        if at < self.active || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.reveal.set(true);
    }

    /// Moves the tab `id` to where the tab `target` is; the active tab stays
    /// the same tab.
    pub fn move_to(&mut self, id: u32, target: u32) {
        let (Some(from), Some(to)) = (self.index_of(id), self.index_of(target)) else {
            return;
        };
        let current = self.current().map(|tab| tab.id);
        let tab = self.list.remove(from);
        self.list.insert(to, tab);
        if let Some(current) = current {
            self.active = self.index_of(current).unwrap_or(0);
        }
    }

    /// Scrolls the strip by `delta` px.
    pub fn scroll(&self, delta: f32) {
        self.offset.set((self.offset.get() + delta).max(0.0));
    }

    /// The offset the strip shows at in `strip`: clamped, and moved to show
    /// the active tab when it was asked for.
    pub fn offset_in(&self, strip: &Strip) -> f32 {
        let mut offset = self.offset.get();
        if self.reveal.replace(false) {
            let left = self.active as f32 * (strip.tab_width + strip.gap);
            let right = left + strip.tab_width;
            if left < offset {
                offset = left;
            } else if right > offset + strip.viewport {
                offset = right - strip.viewport;
            }
        }
        let offset = offset.clamp(0.0, strip.max_offset());
        self.offset.set(offset);
        offset
    }
}

fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node
}

/// The strip of `tabs` laid out as `strip` says.
pub fn strip_view(cx: &ViewCx<'_>, tabs: &Tabs, strip: &Strip) -> View {
    let offset = cx.glide(
        Key::named("grafita-tabs-inner"),
        0,
        tabs.offset_in(strip),
        Glide::standard(OFFSET_GLIDE),
    );
    let mut inner = view::row(Key::named("grafita-tabs-inner"))
        .gap(strip.gap)
        .absolute(-offset, 0.0)
        .still();
    // Both of its edges stay free: the row is as wide as its tabs.
    inner.style.inset.right = LengthPercentageAuto::auto();
    for (at, tab) in tabs.list().iter().enumerate() {
        inner = inner.child(tab_view(cx, tab, at == tabs.active(), strip.tab_width));
    }
    let mut node = view::row(Key::named("grafita-tabs"))
        .size(strip.viewport, TAB_HEIGHT)
        .clip()
        .child(inner);
    node.style.position = Position::Relative;
    node
}

fn tab_view(cx: &ViewCx<'_>, tab: &Tab, current: bool, width: f32) -> View {
    let key = tab_key(tab.id);
    let hovered = cx.lit(key).hovered || cx.lit(close_key(tab.id)).hovered;
    tab_node(cx.theme, tab, current, hovered, width)
}

/// The tab drawn `width` wide, as it looks with the pointer over it
/// (`hovered`) or not.
pub fn tab_node(theme: &Theme, tab: &Tab, current: bool, hovered: bool, width: f32) -> View {
    let key = tab_key(tab.id);
    let name = view::text(
        Key::named("name"),
        &tab.title(),
        TextStyle {
            size: theme.type_scale.body,
            weight: if current {
                Weight::Semibold
            } else {
                Weight::Regular
            },
            tabular: false,
            role: if current { Role::TextHi } else { Role::TextLo },
        },
    );
    let icon = if tab.code { "file-code" } else { "file-text" };
    let mut node = centred(view::row(key))
        .size(width, TAB_HEIGHT)
        .padding_xy(theme.spacing.sm, 0.0)
        .gap(INNER_GAP)
        .radius(theme.radius_md)
        .interactive()
        .focusable()
        .child(
            view::icon(Key::named("icon"), icon, FILE_ICON)
                .tint(Role::TextLo)
                .shrink(0.0),
        )
        .child(name.elide_middle().grow().min_width(0.0))
        .child(slot(tab, current, hovered).shrink(0.0));
    if current {
        // Else the bar spans the window, not the tab.
        node.style.position = Position::Relative;
        let mut bar = selection::mark(Key::named("chosen"), theme.radius_md)
            .size(width, TAB_HEIGHT)
            .absolute(0.0, 0.0)
            .at_once();
        // It moves with the current tab: a fade would hide a new one.
        bar.children = bar.children.into_iter().map(View::at_once).collect();
        node = node.fill(Role::SelectedWash).child(bar);
    }
    if let Some(path) = &tab.path {
        node = node.label(path.display().to_string());
    }
    node
}

/// What the slot at a tab's end holds: the dot of unsaved text until the
/// pointer comes, else the `x` (always on the current tab, on others while
/// hovered), else nothing. Both swap in place at once: a fade of either
/// would make the tree fade whatever enters with it, a new tab included.
fn slot(tab: &Tab, current: bool, hovered: bool) -> View {
    let show_close = hovered || (current && !tab.dirty);
    let mut slot = view::row(Key::named("slot")).size(SLOT, SLOT);
    slot.style.align_items = AlignItems::CENTER;
    slot.style.justify_content = taffy::JustifyContent::CENTER;
    if show_close {
        let label = Label::new(copy::CLOSE).key(copy::KEY_CLOSE).text(true);
        let mut close = view::row(close_key(tab.id))
            .size(SLOT, SLOT)
            .radius(SLOT / 2.0)
            .interactive()
            .at_once()
            .label(label)
            .child(view::icon(Key::named("icon"), "x", CLOSE_ICON).tint(Role::TextLo));
        close.style.align_items = AlignItems::CENTER;
        close.style.justify_content = taffy::JustifyContent::CENTER;
        slot.child(close)
    } else if tab.dirty {
        slot.child(
            view::col(Key::named("dot"))
                .size(DOT, DOT)
                .radius(DOT / 2.0)
                .fill(Role::TextHi)
                .at_once(),
        )
    } else {
        slot
    }
}
