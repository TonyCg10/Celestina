//! The folder's usage in the quick look and the folder properties: the scan
//! on a worker (stopped on leave), the session of the tree and where the
//! person stands in it, the size list at 42 % beside the treemap at 58 %,
//! the totals line and the footer. Walk, tree and layout are Hematita's
//! (`hematita-core`); the controls are the toolkit's.

use std::{collections::HashSet, path::PathBuf, time::Instant};

use celestina_app::{
    controls::{button, ButtonKind},
    list::{ListOutcome, ListState, Rows},
    Key, Rect, UiEvent, ViewCx,
};
use celestina_app_pieces::usage::{treemap, usage_list, Tile, Tone, UsageRow};
use celestina_core::CancellationToken;
use celestina_paint::{IconKey, Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, KeyMods, ListKey, View};
use hematita_core::usage::{
    mounts::{mount_targets, parse_mountinfo},
    tree::Tree,
    view::REMAINDER_ID,
    walk::{scan, Progress, ScanError},
};
use taffy::AlignItems;

use crate::{
    copy,
    dialogs::size_es,
    ops::{OpEvent, Work},
    usage_session::{Projection, UsageSession},
};

/// Who asked for the scan: the quick look, or the properties of a folder.
pub const QUICKLOOK: &str = "quicklook";
pub const PROPERTIES: &str = "properties";

/// The list's share of the body (token candidate: Qt `FolderUsage`).
const LIST_SHARE: f32 = 0.42;
/// How often a running scan reports, at most.
const PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_millis(250);
/// Heights of the crumbs row, the totals line and the footer (token
/// candidates).
const CRUMBS_HEIGHT: f32 = 28.0;
const TOTALS_HEIGHT: f32 = 18.0;
const FOOTER_HEIGHT: f32 = 36.0;

pub fn list_key() -> Key {
    Key::named("sid-usage-list")
}
pub fn go_key() -> Key {
    Key::named("sid-usage-go")
}
pub fn hematita_key() -> Key {
    Key::named("sid-usage-hematita")
}
pub fn crumb_key(depth: usize) -> Key {
    Key::indexed("sid-usage-crumb", depth as u64)
}
pub fn row_key(id: f64) -> Key {
    Key::indexed("sid-usage-row", id_number(id))
}
pub fn tile_key(id: f64) -> Key {
    Key::indexed("sid-usage-tile", id_number(id))
}

fn id_number(id: f64) -> u64 {
    if id < 0.0 {
        u64::MAX
    } else {
        id as u64
    }
}

/// Why a scan gave no tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NotFolder,
    TooMany,
    Start,
    Read,
}

impl Failure {
    pub fn of(error: &ScanError) -> Failure {
        match error {
            ScanError::NotADirectory { .. } => Failure::NotFolder,
            ScanError::TooManyEntries { .. } => Failure::TooMany,
            ScanError::Root { .. } | ScanError::Cancelled => Failure::Read,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Failure::NotFolder => copy::USAGE_FAIL_NOT_FOLDER,
            Failure::TooMany => copy::USAGE_FAIL_TOO_MANY,
            Failure::Start => copy::USAGE_FAIL_START,
            Failure::Read => copy::USAGE_FAIL_READ,
        }
    }
}

/// Where the scan of the session stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Idle,
    Scanning { entries: u64, bytes: u64 },
    Analysed,
    Failed(Failure),
}

/// What the keys and clicks of the usage asked of the window.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    /// Nothing the window needs to do.
    None,
    /// The view changed.
    Redraw,
    /// Take the focus to this node.
    Focus(Key),
    /// Go to this entry in the window: a folder opens itself, a file's
    /// folder opens with the file selected. The quick look closes.
    Go(PathBuf),
    /// Hand this folder to Hematita.
    Hematita(PathBuf),
}

/// The scan's session with its state and the list's cursor.
pub struct Usage {
    pub session: UsageSession,
    pub mode: Mode,
    pub list: ListState,
    /// The hand-off to Hematita failed: the footer says so.
    pub hematita_failed: bool,
    /// The treemap's cursor: the row the keys walk.
    cursor: Option<usize>,
    /// The current folder as plain values, projected once per move.
    shown: Projection,
    /// The list's height as the last frame drew it.
    pub viewport: std::cell::Cell<f32>,
}

impl std::fmt::Debug for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Usage")
            .field("owner", &self.session.owner)
            .field("mode", &self.mode)
            .finish()
    }
}

impl Default for Usage {
    fn default() -> Usage {
        Usage {
            session: UsageSession::default(),
            mode: Mode::Idle,
            list: ListState::new(),
            hematita_failed: false,
            cursor: None,
            shown: Projection::default(),
            viewport: std::cell::Cell::new(0.0),
        }
    }
}

impl Usage {
    /// Asks for the scan of `root` for `owner`: the work to run and its
    /// token, or `None` when that folder is already scanned or running.
    pub fn begin(&mut self, root: PathBuf, owner: &str) -> Option<(Work, CancellationToken)> {
        let (generation, token) = self.session.begin(root.clone(), owner)?;
        self.mode = Mode::Scanning {
            entries: 0,
            bytes: 0,
        };
        self.list = ListState::new();
        self.cursor = None;
        self.shown = Projection::default();
        self.hematita_failed = false;
        let work_token = token.clone();
        let work: Work = Box::new(move |emit| {
            let boundaries = mount_boundaries();
            let mut last: Option<Instant> = None;
            let mut report = |progress: Progress| {
                let now = Instant::now();
                if last.is_some_and(|last| now.duration_since(last) < PROGRESS_EVERY) {
                    return;
                }
                last = Some(now);
                emit(OpEvent::UsageProgress {
                    generation,
                    entries: progress.files,
                    bytes: progress.bytes,
                });
            };
            let result = scan(&root, &boundaries, &work_token, &mut report).map(Box::new);
            emit(OpEvent::Usage { generation, result });
        });
        Some((work, token))
    }

    /// The scan could not start (no thread): the footer says so.
    pub fn start_failed(&mut self) {
        self.mode = Mode::Failed(Failure::Start);
    }

    /// Stops the scan and forgets the tree when `owner` asked for it last.
    pub fn leave(&mut self, owner: &str) {
        if self.session.close_by(owner) {
            self.mode = Mode::Idle;
            self.list = ListState::new();
            self.cursor = None;
            self.shown = Projection::default();
        }
    }

    /// Whether `owner` holds the session.
    pub fn owned_by(&self, owner: &str) -> bool {
        self.session.owner == owner
    }

    pub fn progress(&mut self, generation: u64, entries: u64, bytes: u64) -> bool {
        if generation != self.session.generation || self.session.cancel.is_none() {
            return false;
        }
        self.mode = Mode::Scanning { entries, bytes };
        true
    }

    /// The scan ended; `true` when its answer is the current one.
    pub fn finished(&mut self, generation: u64, result: Result<Box<Tree>, ScanError>) -> bool {
        match result {
            Ok(tree) => {
                if !self.session.accept(generation, *tree) {
                    return false;
                }
                self.mode = Mode::Analysed;
                self.list = ListState::new();
                self.land_cursor();
                true
            }
            Err(ScanError::Cancelled) => false,
            Err(error) => {
                if !self.session.failed(generation) {
                    return false;
                }
                eprintln!("siderita: usage: {error}");
                self.mode = Mode::Failed(Failure::of(&error));
                true
            }
        }
    }

    fn land_cursor(&mut self) {
        self.shown = self.session.project();
        let first = (!self.shown.row_ids.is_empty()).then_some(0);
        self.list.set_cursor(first);
        self.cursor = first;
    }

    /// The rows of the folder on screen, biggest first, as the list draws
    /// them: the merged rest is `otros (N)`.
    pub fn rows(&self) -> Vec<UsageRow> {
        rows_of(&self.shown)
    }

    /// The path of the row the cursor is on, or the folder itself.
    pub fn current_entry(&self) -> Option<PathBuf> {
        let projection = &self.shown;
        let at = self.list.cursor()?;
        let id = *projection.row_ids.get(at)?;
        if id == REMAINDER_ID {
            return None;
        }
        self.session.path_of(id as i32)
    }

    /// What the folder on screen holds, once analysed.
    pub fn content(&self) -> Option<crate::dialogs::properties::Content> {
        (self.mode == Mode::Analysed).then_some(crate::dialogs::properties::Content {
            files: self.shown.files_below as u64,
            folders: self.shown.folders_below as u64,
            bytes: self.shown.total_bytes as u64,
        })
    }

    /// The folder the scan started from.
    pub fn root(&self) -> Option<PathBuf> {
        self.session.root.clone()
    }

    fn row_id(&self, at: usize) -> Option<f64> {
        self.shown.row_ids.get(at).copied()
    }

    fn enter_cursor(&mut self) -> bool {
        let Some(id) = self.list.cursor().and_then(|at| self.row_id(at)) else {
            return false;
        };
        let moved = id != REMAINDER_ID && self.session.enter(id as i32);
        if moved {
            self.land_cursor();
        }
        moved
    }

    fn up(&mut self) -> bool {
        let moved = self.session.up();
        if moved {
            self.land_cursor();
        }
        moved
    }

    fn row_of_key(&self, key: Key) -> Option<usize> {
        let ids = &self.shown.row_ids;
        ids.iter()
            .position(|&id| row_key(id) == key || tile_key(id) == key)
    }

    fn move_cursor(&mut self, by: isize) -> bool {
        let count = self.shown.row_ids.len();
        let Some(last) = count.checked_sub(1) else {
            return false;
        };
        let now = self.list.cursor().unwrap_or(0) as isize;
        let next = (now + by).clamp(0, last as isize) as usize;
        let moved = self.list.cursor() != Some(next);
        self.list.set_cursor(Some(next));
        self.cursor = Some(next);
        moved
    }

    /// One event of the usage's nodes; `viewport` is the list's height.
    pub fn event(&mut self, ev: &UiEvent, viewport: f32) -> Act {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if *key == go_key() => self
                .current_entry()
                .or_else(|| self.root())
                .map_or(Act::None, Act::Go),
            UiEvent::Click(key) | UiEvent::Activate(key) if *key == hematita_key() => {
                self.root().map_or(Act::None, Act::Hematita)
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if let Some(depth) =
                    (0..self.shown.crumbs.len()).find(|&depth| crumb_key(depth) == *key)
                {
                    return if self.session.up_to(depth) {
                        self.land_cursor();
                        Act::Redraw
                    } else {
                        Act::None
                    };
                }
                if let Some(at) = self.row_of_key(*key) {
                    self.list.set_cursor(Some(at));
                    self.cursor = Some(at);
                    return Act::Focus(self.focus_of(*key));
                }
                if *key == list_key() && matches!(ev, UiEvent::Activate(_)) {
                    return redraw_if(self.enter_cursor());
                }
                Act::None
            }
            UiEvent::Key(key, ListKey::Backspace, _) if self.is_usage_node(*key) => {
                redraw_if(self.up())
            }
            UiEvent::Key(key, list_key_, mods) if *key == list_key() => {
                self.list_key(*list_key_, *mods, viewport)
            }
            UiEvent::Key(key, k, _) if self.is_usage_node(*key) => match k {
                ListKey::Up | ListKey::Left => redraw_if(self.move_cursor(-1)),
                ListKey::Down | ListKey::Right => redraw_if(self.move_cursor(1)),
                _ => Act::None,
            },
            UiEvent::Scroll(key, _, dy) if *key == list_key() => {
                redraw_if(self.list.scroll_mut().wheel(*dy))
            }
            _ => Act::None,
        }
    }

    fn list_key(&mut self, key: ListKey, mods: KeyMods, viewport: f32) -> Act {
        let count = self.shown.row_ids.len();
        let rows = Rows::Uniform {
            count,
            height: spacing::ROW_HEIGHT, // style: allow keyboard paging, no theme here
        };
        match self.list.key(key, mods, rows, viewport) {
            ListOutcome::Moved => {
                self.cursor = self.list.cursor();
                Act::Redraw
            }
            ListOutcome::Unused => Act::None,
        }
    }

    /// Whether `key` is a node of the analysis: the list or a tile.
    pub fn is_usage_node(&self, key: Key) -> bool {
        key == list_key()
            || self
                .session
                .project()
                .row_ids
                .iter()
                .any(|&id| tile_key(id) == key)
    }

    /// A click in the list keeps the list's focus; one on a tile, the tile's.
    fn focus_of(&self, key: Key) -> Key {
        let tile = self
            .session
            .project()
            .row_ids
            .iter()
            .any(|&id| tile_key(id) == key);
        if tile {
            key
        } else {
            list_key()
        }
    }

    /// The totals line.
    pub fn totals(&self) -> String {
        match self.mode {
            Mode::Idle => String::new(),
            Mode::Scanning { entries, bytes } => {
                copy::usage_scanning(&grouped(entries), &size_es(bytes))
            }
            Mode::Analysed => {
                let p = &self.shown;
                let count = |n: f64| (n > 0.0).then(|| grouped(n as u64));
                copy::usage_totals(
                    &size_es(p.total_bytes as u64),
                    &grouped(p.files_below as u64),
                    &grouped(p.folders_below as u64),
                    count(p.unreadable_below).as_deref(),
                    count(p.other_devices).as_deref(),
                )
            }
            Mode::Failed(failure) => failure.text().to_owned(),
        }
    }

    /// The body: crumbs, totals, list and treemap, footer; `size` is what the
    /// quick look leaves it.
    pub fn view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let part = |n: u64| Key::indexed("sid-usage", n);
        let projection = &self.shown;
        let failed = matches!(self.mode, Mode::Failed(_));
        let mut column = view::col(part(0))
            .size(size.0, size.1)
            .gap(cx.theme.spacing.sm);
        if !failed && !projection.crumbs.is_empty() {
            column = column.child(self.crumbs(projection, cx));
        }
        column = column.child(
            view::text(
                part(1),
                &self.totals(),
                TextStyle {
                    size: scale.caption,
                    weight: Weight::Regular,
                    tabular: true,
                    role: Role::TextLo,
                },
            )
            .height(TOTALS_HEIGHT),
        );
        if !failed {
            let crumbs = if projection.crumbs.is_empty() {
                0.0
            } else {
                CRUMBS_HEIGHT + cx.theme.spacing.sm
            };
            let body_h =
                (size.1 - crumbs - TOTALS_HEIGHT - FOOTER_HEIGHT - 2.0 * cx.theme.spacing.sm)
                    .max(0.0);
            let room = (size.0 - cx.theme.spacing.sm).max(0.0);
            let (left, right) = (room * LIST_SHARE, room * (1.0 - LIST_SHARE));
            let empty = match self.mode {
                Mode::Scanning { .. } => copy::USAGE_CALCULATING,
                _ => copy::USAGE_EMPTY,
            };
            self.viewport
                .set((body_h - 2.0 * cx.theme.spacing.sm).max(0.0));
            let rows = rows_of(projection);
            let tiles = tiles_of(projection, &rows);
            let list = usage_list(list_key(), &self.list, &rows, (left, body_h), empty, cx);
            let map = view::col(part(2)).size(right, body_h).child(treemap(
                part(3),
                &tiles,
                self.cursor,
                (right, body_h),
                cx,
            ));
            column = column.child(
                view::row(part(4))
                    .size(size.0, body_h)
                    .gap(cx.theme.spacing.sm)
                    .children([list, map]),
            );
            column = column.child(self.footer(size.0, cx));
        }
        column
    }

    fn crumbs(&self, projection: &Projection, cx: &ViewCx<'_>) -> View {
        let last = projection.crumbs.len().saturating_sub(1);
        let mut row = view::row(Key::named("sid-usage-crumbs"))
            .gap(cx.theme.spacing.xs)
            .height(CRUMBS_HEIGHT);
        row.style.align_items = AlignItems::CENTER;
        for (depth, name) in projection.crumbs.iter().enumerate() {
            if depth > 0 {
                row = row.child(
                    view::icon(
                        Key::indexed("sid-usage-chevron", depth as u64),
                        "chevron-right",
                        icon::SM,
                    )
                    .tint(Role::TextLo),
                );
            }
            let kind = if depth == last {
                ButtonKind::Normal
            } else {
                ButtonKind::Cancel
            };
            row = row.child(button(crumb_key(depth), name, kind, true, cx));
        }
        row
    }

    fn footer(&self, width: f32, cx: &ViewCx<'_>) -> View {
        let mut row = view::row(Key::named("sid-usage-footer"))
            .width(width)
            .height(FOOTER_HEIGHT)
            .gap(cx.theme.spacing.sm);
        row.style.align_items = AlignItems::CENTER;
        let note = if self.hematita_failed {
            copy::USAGE_HEMATITA_FAILED
        } else {
            ""
        };
        let analysed = self.mode == Mode::Analysed;
        row.children([
            view::text(
                Key::named("sid-usage-note"),
                note,
                TextStyle {
                    size: cx.theme.type_scale.caption,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextLo,
                },
            )
            .grow(),
            button(
                go_key(),
                copy::USAGE_GO,
                ButtonKind::Cancel,
                analysed && self.current_entry().is_some(),
                cx,
            ),
            button(
                hematita_key(),
                copy::USAGE_HEMATITA,
                ButtonKind::Normal,
                self.session.root.is_some(),
                cx,
            ),
        ])
    }
}

fn redraw_if(changed: bool) -> Act {
    if changed {
        Act::Redraw
    } else {
        Act::None
    }
}

/// `1.204`, thousands grouped with a point as Spanish writes them.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// The list's rows of a projection; the rank colours cycle, the rest is
/// neutral.
pub fn rows_of(p: &Projection) -> Vec<UsageRow> {
    (0..p.row_ids.len())
        .map(|at| {
            let id = p.row_ids[at];
            let merged = p.row_merged.get(at).copied().unwrap_or(0.0);
            let kind = p.row_kinds.get(at).map_or("other", String::as_str);
            let unreadable = p.row_unreadable.get(at).copied().unwrap_or(0.0);
            let (name, glyph) = if merged > 0.0 {
                (copy::usage_others(merged as u64), "files")
            } else if kind == "dir" {
                (p.row_names[at].clone(), "folder")
            } else {
                (p.row_names[at].clone(), "file")
            };
            UsageRow {
                key: row_key(id),
                icon: Some(IconKey::Semantic(glyph)),
                name,
                detail: if unreadable > 0.0 {
                    format!("{} no legibles", grouped(unreadable as u64))
                } else {
                    String::new()
                },
                size: size_es(p.row_allocated.get(at).copied().unwrap_or(0.0) as u64),
                share: p.row_shares.get(at).copied().unwrap_or(0.0) as f32,
                tone: if id == REMAINDER_ID {
                    Tone::Neutral
                } else {
                    Tone::PALETTE[at % Tone::PALETTE.len()]
                },
                marked: false,
            }
        })
        .collect()
}

/// The treemap's tiles: each takes the tone and name of the row it lists.
pub fn tiles_of(p: &Projection, rows: &[UsageRow]) -> Vec<Tile> {
    p.rects
        .as_chunks::<5>()
        .0
        .iter()
        .map(|tile| {
            let at = p.row_ids.iter().position(|&id| id == tile[0]);
            let row = at.and_then(|at| rows.get(at));
            Tile {
                key: tile_key(tile[0]),
                rect: Rect {
                    x: tile[1] as f32,
                    y: tile[2] as f32,
                    w: tile[3] as f32,
                    h: tile[4] as f32,
                },
                label: row.map(|r| r.name.clone()).unwrap_or_default(),
                size: row.map(|r| r.size.clone()).unwrap_or_default(),
                tone: row.map_or(Tone::Neutral, |r| r.tone),
                marked: false,
                dimmed: false,
                remainder: tile[0] == REMAINDER_ID,
            }
        })
        .collect()
}

/// The mounts of other devices, which the walk does not cross.
fn mount_boundaries() -> HashSet<PathBuf> {
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|text| mount_targets(&parse_mountinfo(&text)))
        .unwrap_or_default()
}
