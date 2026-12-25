//! The devices' sheet (CEL-I-044): the body of the Storage piece's capsule.
//! A subtitle, one tall row per mounted device (its glyph, its name and kind
//! and size, the used-space track, the free space, an eject button), a note
//! under a row whose eject failed, a divider and the row that opens every
//! drive in Siderita. The sheet shows what [`StorageState`] and the
//! [`UsageMap`] say; it never reads a disk, and nothing here runs a command:
//! a choice comes out as a [`StorageAction`] and the loop acts on it.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{icon_button, Label},
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_shell::storage::{DriveId, EjectError, Kind, StorageState};
use celestina_tokens::generated::control;
use celestina_ui::{fit_end, view, Interaction, Key, Plate, Tree, UiEvent, View, AMBIENT_FRAME};
use celestina_wayland::InputEvent;
use taffy::{Dimension, JustifyContent, LengthPercentage};

use crate::{
    copy,
    island::{
        menu::menu_events,
        text_scale_of,
        view::{centred, text_style},
    },
    launcher::lookup::turned,
    sheet::subtitle::{subtitle, SUBTITLE_H},
    sheet::Measure,
};

/// The sheet's width, logical px (the preview's page sheet, `.win.page`
/// width 360, padding included).
pub const SHEET_W: f32 = 360.0;
/// A tall row, logical px: `celestina_tokens::size::ROW_HEIGHT_LG`, which the
/// theme does not carry (preview `.row.lg`).
const ROW_HEIGHT_LG: f32 = 52.0;
/// A row's glyph box (`island/pages/rows.rs` `GLYPH`), and its icon, three
/// quarters of it.
const GLYPH: f32 = 24.0;
const GLYPH_ICON: f32 = GLYPH * 0.75;
/// The spinner's size, beside the eject button (preview `.row .st svg.i`).
const SPINNER: f32 = 14.0;
/// The divider's thickness, logical px (`session_menu/view.rs` `DIVIDER_H`).
const DIVIDER_H: f32 = 1.0;
/// The gap under a track, logical px (preview `.track` margin 4px 0 3px; the
/// 4 above it is `spacing.xs`).
const TRACK_BELOW: f32 = 3.0;
/// A track used past this share turns to the warning tone (preview `.track.full`).
const FULL_SHARE: f32 = 0.9;

/// What the loop reads of a drive's filesystems: the bytes free and the
/// bytes in all, summed over the drive's mounted volumes. It comes from
/// `statvfs` on each mount point, taken by the loop, never by a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub free: u64,
    pub total: u64,
}

impl Usage {
    /// The share of the space in use, 0 to 1; 0 for a filesystem of no size.
    #[must_use]
    pub fn used(self) -> f32 {
        if self.total == 0 {
            return 0.0;
        }
        let used = self.total.saturating_sub(self.free);
        ((used as f64 / self.total as f64) as f32).clamp(0.0, 1.0)
    }
}

/// The usage of each drive the loop has read; a drive it has not read yet is
/// absent and its row shows no track.
pub type UsageMap = BTreeMap<DriveId, Usage>;

/// What a row of the sheet asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageAction {
    /// Eject this drive.
    Eject(DriveId),
    /// Open this drive's mount point in Siderita.
    Open(DriveId),
    /// Open the user's media directory, with every drive, in Siderita.
    OpenAll,
}

/// What the sheet does with an input event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stays open; `changed` when its look did (a frame is due).
    Keep { changed: bool },
    /// Escape: the sheet closes.
    Close,
    /// A row or a button was chosen.
    Action(StorageAction),
}

/// One device's row, as the state and the usage give it.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    drive: DriveId,
    name: String,
    kind: Kind,
    size: u64,
    usage: Option<Usage>,
    ejecting: bool,
    failed: Option<EjectError>,
}

impl Row {
    fn icon(&self) -> &'static str {
        match self.kind {
            Kind::Usb => "usb",
            Kind::Disk | Kind::Optical => "hard-drive",
        }
    }

    fn tail(&self) -> String {
        copy::storage_row_tail(self.kind, self.size)
    }

    fn note(&self) -> Option<String> {
        self.failed
            .map(|error| copy::storage_eject_failed(error, &self.name))
    }
}

fn rows_of(state: &StorageState, usage: &UsageMap) -> Vec<Row> {
    state
        .mounted_devices()
        .map(|device| Row {
            drive: device.drive.clone(),
            name: super::notice::display_name(device).to_owned(),
            kind: device.kind,
            size: device.size,
            usage: usage.get(&device.drive).copied(),
            ejecting: state.ejecting.contains(&device.drive),
            failed: state.failed.get(&device.drive).copied(),
        })
        .collect()
}

/// The sheet card.
#[must_use]
pub fn sheet_key() -> Key {
    Key::named("storage-sheet")
}

/// Device row `n`.
#[must_use]
pub fn row_key(n: usize) -> Key {
    Key::indexed("storage-row", n as u64)
}

/// Device row `n`'s eject button.
#[must_use]
pub fn eject_key(n: usize) -> Key {
    Key::indexed("storage-eject", n as u64)
}

/// Device row `n`'s used-space track.
#[must_use]
pub fn track_key(n: usize) -> Key {
    Key::indexed("storage-track", n as u64)
}

/// The filled part of device row `n`'s track.
#[must_use]
pub fn fill_key(n: usize) -> Key {
    Key::indexed("storage-fill", n as u64)
}

/// Device row `n`'s name.
#[must_use]
pub fn name_key(n: usize) -> Key {
    Key::indexed("storage-name", n as u64)
}

/// Device row `n`'s glyph.
#[must_use]
pub fn glyph_key(n: usize) -> Key {
    Key::indexed("storage-glyph", n as u64)
}

/// Device row `n`'s caption (the free space, or "ejecting").
#[must_use]
pub fn caption_key(n: usize) -> Key {
    Key::indexed("storage-caption", n as u64)
}

/// Device row `n`'s spinner, while it ejects.
#[must_use]
pub fn spinner_key(n: usize) -> Key {
    Key::indexed("storage-spinner", n as u64)
}

/// The note under device row `n`, when its eject failed.
#[must_use]
pub fn note_key(n: usize) -> Key {
    Key::indexed("storage-note", n as u64)
}

/// The divider before the last row.
#[must_use]
pub fn divider_key() -> Key {
    Key::named("storage-divider")
}

/// The last row, which opens every drive.
#[must_use]
pub fn open_all_key() -> Key {
    Key::named("storage-open-all")
}

/// The sheet's size for `devices` rows and `notes` failure notes: the body's
/// padding (`xs` on top, `lg` at the sides and below), the subtitle, the gap
/// under it (`sm`), the tall rows, the notes, the divider with its margins
/// (`xs` above and below) and the row that opens every drive.
#[must_use]
pub fn list_size(theme: &Theme, devices: usize, notes: usize) -> (f32, f32) {
    (
        SHEET_W,
        theme.spacing.xs
            + SUBTITLE_H
            + theme.spacing.sm
            + devices as f32 * ROW_HEIGHT_LG
            + notes as f32 * theme.row_height
            + DIVIDER_H
            + 2.0 * theme.spacing.xs
            + theme.row_height
            + theme.spacing.lg,
    )
}

/// The width a row's name and kind have: the sheet inside its padding, the
/// row's padding, the glyph, the eject button, the gaps between, and the
/// spinner with its gap while the row ejects.
fn title_room(theme: &Theme, ejecting: bool) -> f32 {
    let spin = if ejecting {
        SPINNER + theme.spacing.md
    } else {
        0.0
    };
    SHEET_W
        - 2.0 * theme.spacing.lg
        - 2.0 * theme.spacing.md
        - GLYPH
        - 2.0 * theme.spacing.md
        - control::ICON_BUTTON_SIZE
        - spin
}

/// The width a failure note has: the row's text column, whole.
fn note_room(theme: &Theme) -> f32 {
    SHEET_W - 2.0 * theme.spacing.lg - 3.0 * theme.spacing.md - GLYPH
}

/// The text cut to the rooms the views have. A cut is measured once and kept
/// until the text goes.
#[derive(Debug, Default)]
struct Cuts {
    names: BTreeMap<(String, String, bool), String>,
    notes: BTreeMap<String, String>,
}

impl Cuts {
    fn name<'a>(&'a self, row: &'a Row) -> &'a str {
        self.names
            .get(&(row.name.clone(), row.tail(), row.ejecting))
            .map_or(row.name.as_str(), String::as_str)
    }

    fn note<'a>(&'a self, text: &'a str) -> &'a str {
        self.notes.get(text).map_or(text, String::as_str)
    }
}

/// The sheet.
#[must_use]
fn view(theme: &Theme, rows: &[Row], cuts: &Cuts, angle: f32, cx: &ViewCx<'_>) -> View {
    let notes = rows.iter().filter(|r| r.failed.is_some()).count();
    let (w, h) = list_size(theme, rows.len(), notes);
    let mut list = view::col(Key::named("storage-list"));
    for (n, row) in rows.iter().enumerate() {
        list = list.child(device_row(theme, n, row, cuts, angle, cx));
        if let Some(text) = row.note() {
            list = list.child(note_row(theme, n, cuts.note(&text)));
        }
    }
    list = list.child(divider(theme)).child(open_row(theme));
    view::col(sheet_key())
        .size(w, h)
        .padding_sides(theme.spacing.xs, theme.spacing.lg, theme.spacing.lg)
        .gap(theme.spacing.sm)
        .child(subtitle(
            theme,
            &crate::pieces::storage::face(),
            copy::PIECE_STORAGE,
            None,
        ))
        .child(list)
}

fn glyph_box(key: Key, icon_key: Key, name: &'static str, tint: Role) -> View {
    let mut box_ = centred(view::row(key)).size(GLYPH, GLYPH);
    box_.style.justify_content = JustifyContent::CENTER;
    box_.style.flex_shrink = 0.0;
    box_.child(view::icon(icon_key, name, GLYPH_ICON).tint(tint))
}

fn device_row(
    theme: &Theme,
    n: usize,
    row: &Row,
    cuts: &Cuts,
    angle: f32,
    cx: &ViewCx<'_>,
) -> View {
    let body = |tint| text_style(theme.type_scale.body, Weight::Regular, false, tint);
    let caption = |tint| text_style(theme.type_scale.caption, Weight::Regular, false, tint);
    let title = centred(view::row(Key::indexed("storage-title", n as u64)))
        .child(view::text(name_key(n), cuts.name(row), body(Role::TextHi)))
        .child(view::text(
            Key::indexed("storage-tail", n as u64),
            &row.tail(),
            body(Role::TextLo),
        ));
    let mut texts = view::col(Key::indexed("storage-texts", n as u64))
        .grow()
        .child(title);
    texts.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    if let Some(usage) = row.usage {
        let used = usage.used();
        let fill = if used > FULL_SHARE {
            near_full()
        } else {
            Role::Accent
        };
        let radius = theme.linear_track_height / 2.0;
        let mut inner = view::row(fill_key(n)).radius(radius).fill(fill);
        inner.style.size.width = Dimension::percent(used);
        inner.style.size.height = Dimension::percent(1.0);
        let track = view::row(track_key(n))
            .height(theme.linear_track_height)
            .radius(radius)
            .fill(Role::ControlFill)
            .clip()
            .child(inner);
        texts = texts.child(
            view::col(Key::indexed("storage-track-box", n as u64))
                .padding_sides(theme.spacing.xs, 0.0, TRACK_BELOW)
                .child(track),
        );
    }
    let line = if row.ejecting {
        Some(copy::STORAGE_EJECTING.to_owned())
    } else {
        row.usage.map(|u| copy::storage_free_caption(u.free))
    };
    texts =
        texts.children(line.map(|text| view::text(caption_key(n), &text, caption(Role::TextLo))));
    // A drive on its way out cannot be ejected again: its button is dimmed
    // and its spinner turns beside it.
    let mut eject = icon_button(
        eject_key(n),
        "eject",
        Label::new(copy::STORAGE_EJECT),
        !row.ejecting,
        cx,
    );
    eject.style.flex_shrink = 0.0;
    let spinner = row.ejecting.then(|| {
        let mut spinner = view::icon(spinner_key(n), "loader-circle", SPINNER)
            .tint(Role::TextLo)
            .rotate(angle)
            .at_once();
        spinner.style.flex_shrink = 0.0;
        spinner
    });
    let mut device = centred(view::row(row_key(n)))
        .height(ROW_HEIGHT_LG)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .child(glyph_box(
            glyph_key(n),
            Key::indexed("storage-glyph-icon", n as u64),
            row.icon(),
            Role::GlyphDevice,
        ))
        .child(texts)
        .children(spinner)
        .child(eject);
    // A drive on its way out opens nothing: its mount is going.
    if !row.ejecting {
        device = device.interactive().plate(Plate::Row).focusable();
    }
    device
}

fn note_row(theme: &Theme, n: usize, text: &str) -> View {
    let mut note = centred(view::row(note_key(n)))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0);
    // The text lines up with the row's own text, under its glyph.
    note.style.padding.left = LengthPercentage::length(theme.spacing.md + GLYPH + theme.spacing.md);
    note.child(
        view::text(
            Key::indexed("storage-note-text", n as u64),
            text,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::Danger,
            ),
        )
        .grow(),
    )
}

fn divider(theme: &Theme) -> View {
    view::col(divider_key())
        .padding_xy(0.0, theme.spacing.xs)
        .child(
            view::row(Key::named("storage-divider-line"))
                .height(DIVIDER_H)
                .fill(Role::Divider),
        )
}

fn open_row(theme: &Theme) -> View {
    let texts = view::col(Key::named("storage-open-texts"))
        .grow()
        .child(view::text(
            Key::named("storage-open-title"),
            copy::STORAGE_OPEN,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
        .child(view::text(
            Key::named("storage-open-detail"),
            copy::STORAGE_OPEN_ALL,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    centred(view::row(open_all_key()))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .interactive()
        .plate(Plate::Row)
        .focusable()
        .child(glyph_box(
            Key::named("storage-open-glyph"),
            Key::named("storage-open-icon"),
            "folder-open",
            Role::TextHi,
        ))
        .child(texts)
}

/// The tone a track takes past [`FULL_SHARE`].
fn near_full() -> Role {
    Role::Warning
}

/// The sheet without its painter.
pub struct StorageCore {
    theme: Theme,
    reduced: bool,
    rows: Vec<Row>,
    cuts: Cuts,
    /// When the first drive of this run of ejects began, for the spinner.
    spinning_since: Option<Instant>,
    angle: f32,
    tree: Tree,
    input: Interaction,
    /// The eject buttons' gliding values, beside the tree.
    controls: ControlSurface,
    /// The view is built once more after the buttons land.
    settling: bool,
}

impl std::fmt::Debug for StorageCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageCore")
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

impl StorageCore {
    /// The sheet in `theme` for `state`, with the `usage` the loop has read.
    #[must_use]
    pub fn new(
        theme: &Theme,
        reduced: bool,
        state: &StorageState,
        usage: &UsageMap,
        now: Instant,
    ) -> StorageCore {
        let rows = rows_of(state, usage);
        let mut core = StorageCore {
            theme: theme.clone(),
            reduced,
            spinning_since: rows.iter().any(|r| r.ejecting).then_some(now),
            rows,
            cuts: Cuts::default(),
            angle: 0.0,
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
            controls: ControlSurface::new(),
            settling: false,
        };
        core.rebuild(now);
        core
    }

    /// The size the sheet has now, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        let notes = self.rows.iter().filter(|r| r.failed.is_some()).count();
        list_size(&self.theme, self.rows.len(), notes)
    }

    /// How many devices the sheet lists.
    #[must_use]
    pub fn devices(&self) -> usize {
        self.rows.len()
    }

    /// The sheet's view at `now`, its buttons built over the tree's
    /// highlight.
    fn view(&self, now: Instant) -> View {
        let look = SurfaceLook {
            theme: &self.theme,
            size: self.size(),
            text_scale: text_scale_of(&self.theme),
            reduced_motion: self.reduced,
        };
        self.controls.build(&look, &self.tree, now, |cx| {
            view(&self.theme, &self.rows, &self.cuts, self.angle, cx)
        })
    }

    fn rebuild(&mut self, now: Instant) {
        let view = self.view(now);
        self.tree.apply(view, now);
    }

    /// Whether the view is built again at `now` for its buttons: one glides
    /// (each frame until it lands, and once more at the frame it lands on).
    /// Asking takes the answer: call it once a frame.
    fn follow(&mut self, now: Instant) -> bool {
        let moving = self.controls.is_animating(now);
        let due = moving || self.settling;
        self.settling = moving;
        due
    }

    /// Takes in the newest state and usage; whether the look changed. The
    /// text is cut again by the next [`StorageCore::sync`].
    pub fn set_state(&mut self, state: &StorageState, usage: &UsageMap, now: Instant) -> bool {
        let rows = rows_of(state, usage);
        if rows == self.rows {
            return false;
        }
        let ejecting = rows.iter().any(|r| r.ejecting);
        if !ejecting {
            self.spinning_since = None;
            self.angle = 0.0;
        } else if self.spinning_since.is_none() {
            self.spinning_since = Some(now);
        }
        self.rows = rows;
        self.rebuild(now);
        true
    }

    /// Rebuilds the view when the theme changed; whether it did.
    pub fn set_theme(&mut self, theme: &Theme, now: Instant) -> bool {
        if *theme == self.theme {
            return false;
        }
        self.theme = theme.clone();
        self.tree.set_theme(theme);
        self.cuts = Cuts::default();
        self.rebuild(now);
        true
    }

    /// The spinner's angle at `now`, in degrees: it turns in steps (so a frame
    /// in the same step builds nothing new), is never wrapped to a turn (the
    /// tree turns the node on a spring toward each angle) and stays at 0
    /// under reduced motion.
    fn angle_at(&self, now: Instant) -> f32 {
        let Some(since) = self.spinning_since.filter(|_| !self.reduced) else {
            return 0.0;
        };
        turned(now.saturating_duration_since(since))
    }

    /// Moves the spinner to `now`; whether the view was built again.
    pub fn tick(&mut self, now: Instant) -> bool {
        let angle = self.angle_at(now);
        if angle == self.angle {
            return false;
        }
        self.angle = angle;
        self.rebuild(now);
        true
    }

    /// When the sheet next wants a frame on its own: the spinner's next step.
    #[must_use]
    pub fn wait(&self, _now: Instant) -> Option<Duration> {
        (self.spinning_since.is_some() && !self.reduced).then_some(AMBIENT_FRAME)
    }

    /// Cuts the names and the notes to their rooms with `measure`; whether a
    /// cut is new (the view was built again).
    pub fn fit(&mut self, measure: &mut Measure<'_>, now: Instant) -> bool {
        let theme = self.theme.clone();
        let body = text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi);
        let caption = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::Danger,
        );
        let mut fresh = Cuts::default();
        let mut grew = false;
        let width =
            |measure: &mut Measure<'_>, text: &str, style: &TextStyle| measure(text, style, None).0;
        for row in &self.rows {
            let key = (row.name.clone(), row.tail(), row.ejecting);
            let cut = match self.cuts.names.get(&key) {
                Some(cut) => cut.clone(),
                None => {
                    grew = true;
                    let tail = width(measure, &row.tail(), &body);
                    let room = (title_room(&theme, row.ejecting) - tail).max(0.0);
                    fit_end(&row.name, room, |t| width(measure, t, &body))
                }
            };
            fresh.names.insert(key, cut);
            if let Some(text) = row.note() {
                let cut = match self.cuts.notes.get(&text) {
                    Some(cut) => cut.clone(),
                    None => {
                        grew = true;
                        fit_end(&text, note_room(&theme), |t| width(measure, t, &caption))
                    }
                };
                fresh.notes.insert(text, cut);
            }
        }
        let dropped = fresh.names.len() != self.cuts.names.len()
            || fresh.notes.len() != self.cuts.notes.len();
        self.cuts = fresh;
        if grew || dropped {
            self.rebuild(now);
        }
        grew
    }

    /// What the body does each frame: a new theme, the spinner's step, the
    /// cuts of its text and the buttons' glide. Whether the look changed.
    pub fn sync(&mut self, theme: &Theme, now: Instant, measure: &mut Measure<'_>) -> bool {
        let themed = self.set_theme(theme, now);
        let turned = self.tick(now);
        let cut = self.fit(measure, now);
        let gliding = self.follow(now);
        if gliding {
            self.rebuild(now);
        }
        themed || turned || cut || gliding
    }

    fn action_of(&self, key: Key) -> Option<StorageAction> {
        if key == open_all_key() {
            return Some(StorageAction::OpenAll);
        }
        self.rows.iter().enumerate().find_map(|(n, row)| {
            if row.ejecting {
                None
            } else if key == eject_key(n) {
                Some(StorageAction::Eject(row.drive.clone()))
            } else if key == row_key(n) {
                Some(StorageAction::Open(row.drive.clone()))
            } else {
                None
            }
        })
    }

    /// Handles one event.
    pub fn input(&mut self, ev: &InputEvent, now: Instant) -> Outcome {
        let before = self.tree.highlight();
        let events = menu_events(&mut self.input, &mut self.tree, ev, now);
        let changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)));
        // The buttons read the highlight: one under the pointer lifts its
        // plate.
        let lit = self.tree.highlight() != before;
        if lit {
            self.rebuild(now);
            self.settling = self.controls.is_animating(now);
        }
        for event in &events {
            match event {
                UiEvent::Escape => return Outcome::Close,
                UiEvent::Click(key) | UiEvent::Activate(key) => {
                    if let Some(action) = self.action_of(*key) {
                        return Outcome::Action(action);
                    }
                }
                UiEvent::HoverChanged(..)
                | UiEvent::Scroll(..)
                | UiEvent::FieldChanged(_)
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
        Outcome::Keep {
            changed: changed || lit,
        }
    }

    /// Lays the body out in its own size with `lay`.
    pub fn layout_in(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size();
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "storage body: layout fault");
        }
    }

    /// Paints the body at its own coordinates.
    pub fn paint(&mut self, painter: &mut celestina_paint::Painter, now: Instant) {
        self.tree.paint(painter, now);
    }

    /// The sheet's tree.
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// Whether the body's own animations (hover, focus, the spinner's turn)
    /// still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.controls.is_animating(now)
    }

    /// The rect of the body's node `key` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn node_rect(&self, key: Key) -> Option<celestina_paint::Rect> {
        self.tree.node_by_key(key).map(|id| self.tree.rect(id))
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::Rect;
    use celestina_shell::storage::FsState;
    use celestina_ui::{ViewKind, BTN_LEFT};
    use celestina_wayland::Modifiers;

    use super::*;
    use crate::pieces::tests_support::storage_device;
    use celestina_tokens::generated::control;

    const ESCAPE: u32 = 0xff1b;

    /// 7 px per char, 16 px a line.
    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn mounted() -> FsState {
        FsState::Mounted(vec!["/run/media/toni/x".into()])
    }

    /// KINGSTON (a stick, 39 % used) and WD Elements (a disk, 92 % used),
    /// the preview's two drives.
    fn state(names: &[&str]) -> (StorageState, UsageMap) {
        let mut state = StorageState::default();
        let mut usage = UsageMap::new();
        for name in names {
            let (kind, size, used_pct) = if *name == "KINGSTON" {
                (Kind::Usb, 31_914_983_424_u64, 39)
            } else {
                (Kind::Disk, 1_000_204_886_016, 92)
            };
            let mut device = storage_device(name, kind, mounted());
            device.size = size;
            usage.insert(
                device.drive.clone(),
                Usage {
                    free: size / 100 * (100 - used_pct),
                    total: size,
                },
            );
            state.devices.push(device);
        }
        (state, usage)
    }

    fn core_of(names: &[&str]) -> StorageCore {
        let (state, usage) = state(names);
        let mut core = StorageCore::new(&Theme::dark(), false, &state, &usage, Instant::now());
        lay(&mut core);
        core
    }

    fn lay(core: &mut StorageCore) {
        let size = core.size();
        core.tree.layout_measured(size, fake_measure);
    }

    fn rect_of(core: &StorageCore, key: Key) -> Rect {
        core.node_rect(key)
            .unwrap_or_else(|| panic!("no node for {key:?}"))
    }

    fn built(core: &StorageCore) -> View {
        core.view(Instant::now())
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn click(core: &mut StorageCore, key: Key) -> Outcome {
        let r = rect_of(core, key);
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let now = Instant::now();
        core.input(
            &InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial: 2,
            },
            now,
        );
        let out = core.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                serial: 3,
            },
            now,
        );
        lay(core);
        out
    }

    fn drive_of(name: &str) -> DriveId {
        storage_device(name, Kind::Usb, mounted()).drive
    }

    #[test]
    fn one_device_has_one_tall_row_a_divider_and_the_open_row() {
        let theme = Theme::dark();
        let one = list_size(&theme, 1, 0);
        // xs 4 + subtitle 40 + sm 8 + row 52 + divider 1 + 2 xs + row 40 + lg 16.
        assert_eq!(one, (360.0, 169.0));
        assert_eq!(list_size(&theme, 2, 0).1, one.1 + 52.0);
        assert_eq!(list_size(&theme, 1, 1).1, one.1 + 40.0);
        let core = core_of(&["KINGSTON"]);
        assert_eq!(core.size(), one);
        let card = rect_of(&core, sheet_key());
        assert_eq!((card.w, card.h), one);
        assert_eq!(rect_of(&core, row_key(0)).h, 52.0);
        assert_eq!(rect_of(&core, divider_key()).h, 9.0);
        assert_eq!(rect_of(&core, open_all_key()).h, 40.0);
        let (row, divider, open) = (
            rect_of(&core, row_key(0)),
            rect_of(&core, divider_key()),
            rect_of(&core, open_all_key()),
        );
        assert_eq!(divider.y, row.y + row.h);
        assert_eq!(open.y, divider.y + divider.h);
        let subtitle = rect_of(&core, crate::sheet::subtitle::row_key());
        assert_eq!(
            row.y,
            subtitle.y + subtitle.h + 8.0,
            "sm under the subtitle"
        );
        assert_eq!(open.y + open.h + 16.0, one.1, "lg below the last row");
        let two = core_of(&["KINGSTON", "WD Elements"]);
        assert_eq!(two.size(), list_size(&theme, 2, 0));
        assert_eq!(
            rect_of(&two, row_key(1)).y,
            rect_of(&two, row_key(0)).y + 52.0
        );
    }

    #[test]
    fn a_failed_eject_adds_a_note_row_under_its_device() {
        let (mut state, usage) = state(&["KINGSTON", "WD Elements"]);
        state.failed.insert(drive_of("KINGSTON"), EjectError::Busy);
        let mut core = StorageCore::new(&Theme::dark(), false, &state, &usage, Instant::now());
        lay(&mut core);
        assert_eq!(core.size(), list_size(&Theme::dark(), 2, 1));
        let (row, note, next) = (
            rect_of(&core, row_key(0)),
            rect_of(&core, note_key(0)),
            rect_of(&core, row_key(1)),
        );
        assert_eq!((note.y, note.h), (row.y + row.h, 40.0));
        assert_eq!(next.y, note.y + note.h);
        let text = rect_of(&core, Key::indexed("storage-note-text", 0));
        assert_eq!(text.x - note.x, 48.0, "12 + the 24 glyph + 12");
        let v = built(&core);
        let Some(View {
            kind: ViewKind::Text { text, style, .. },
            ..
        }) = find(&v, Key::indexed("storage-note-text", 0))
        else {
            panic!("the note's text");
        };
        assert_eq!(
            text,
            &copy::storage_eject_failed(EjectError::Busy, "KINGSTON")
        );
        assert_eq!((style.role, style.size), (Role::Danger, 11.0));
        // A click on the note asks for nothing.
        assert!(matches!(
            click(&mut core, note_key(0)),
            Outcome::Keep { .. }
        ));
    }

    #[test]
    fn a_usb_row_shows_the_usb_glyph_in_the_device_tone_and_a_disk_the_hard_drive() {
        let core = core_of(&["KINGSTON", "WD Elements"]);
        let v = built(&core);
        for (n, icon) in [(0, "usb"), (1, "hard-drive")] {
            let node = find(&v, Key::indexed("storage-glyph-icon", n)).expect("glyph");
            let ViewKind::Icon { key, tint, size } = &node.kind else {
                panic!("an icon");
            };
            assert_eq!(
                (key.clone(), *tint, *size),
                (
                    celestina_paint::IconKey::Semantic(icon),
                    Some(Role::GlyphDevice),
                    18.0
                )
            );
            let glyph = rect_of(&core, glyph_key(n as usize));
            assert_eq!((glyph.w, glyph.h), (24.0, 24.0));
        }
    }

    #[test]
    fn the_row_reads_name_kind_size_then_the_track_and_the_free_space() {
        let core = core_of(&["KINGSTON"]);
        let v = built(&core);
        let text_of = |key: Key| match &find(&v, key).expect("node").kind {
            ViewKind::Text { text, style, .. } => (text.clone(), style.role, style.size),
            other => panic!("not text: {other:?}"),
        };
        assert_eq!(
            text_of(name_key(0)),
            ("KINGSTON".to_owned(), Role::TextHi, 13.0)
        );
        assert_eq!(
            text_of(Key::indexed("storage-tail", 0)),
            (" · USB · 32 GB".to_owned(), Role::TextLo, 13.0)
        );
        let (_, usage) = state(&["KINGSTON"]);
        let free = usage.values().next().expect("usage").free;
        assert_eq!(
            text_of(caption_key(0)),
            (copy::storage_free_caption(free), Role::TextLo, 11.0)
        );
        let (title, track, caption) = (
            rect_of(&core, name_key(0)),
            rect_of(&core, track_key(0)),
            rect_of(&core, caption_key(0)),
        );
        assert!(title.y + title.h <= track.y && track.y + track.h <= caption.y);
        assert_eq!(track.h, 4.0);
        // The open row: the title and its detail.
        assert_eq!(
            text_of(Key::named("storage-open-title")).0,
            copy::STORAGE_OPEN
        );
        assert_eq!(
            text_of(Key::named("storage-open-detail")).0,
            copy::STORAGE_OPEN_ALL
        );
    }

    #[test]
    fn the_track_turns_warning_above_ninety_percent() {
        let core = core_of(&["KINGSTON", "WD Elements"]);
        let v = built(&core);
        let fill_of = |n| match &find(&v, fill_key(n)).expect("fill").kind {
            ViewKind::Box { fill, .. } => *fill,
            other => panic!("not a box: {other:?}"),
        };
        assert_eq!(fill_of(0), Some(Role::Accent));
        assert_eq!(fill_of(1), Some(near_full()));
        assert_ne!(near_full(), Role::Accent);
        for (n, share) in [(0, 0.39_f32), (1, 0.92)] {
            let (track, fill) = (rect_of(&core, track_key(n)), rect_of(&core, fill_key(n)));
            assert_eq!(fill.h, track.h);
            assert!(
                (fill.w / track.w - share).abs() < 0.01,
                "{n}: {}",
                fill.w / track.w
            );
        }
        assert_eq!(Usage { free: 0, total: 0 }.used(), 0.0);
        assert_eq!(Usage { free: 0, total: 10 }.used(), 1.0);
        assert_eq!(
            Usage {
                free: 20,
                total: 10
            }
            .used(),
            0.0
        );
    }

    #[test]
    fn a_drive_whose_usage_is_unread_shows_no_track() {
        let (state, _) = state(&["KINGSTON"]);
        let mut core = StorageCore::new(
            &Theme::dark(),
            false,
            &state,
            &UsageMap::new(),
            Instant::now(),
        );
        lay(&mut core);
        assert!(core.node_rect(track_key(0)).is_none());
        assert!(core.node_rect(caption_key(0)).is_none());
        assert_eq!(rect_of(&core, row_key(0)).h, 52.0);
    }

    /// The plate of the drawn control `key` in `v`: its first part's ink.
    fn plate_of(v: &View, key: Key) -> celestina_ui::Ink {
        match &find(v, key).expect("the control").kind {
            ViewKind::Draw { parts, .. } => parts[0].ink,
            other => panic!("not a drawn control: {other:?}"),
        }
    }

    fn motion(core: &mut StorageCore, key: Key) {
        let r = rect_of(core, key);
        core.input(
            &InputEvent::PointerMotion {
                x: r.x + r.w / 2.0,
                y: r.y + r.h / 2.0,
            },
            Instant::now(),
        );
        lay(core);
    }

    #[test]
    fn an_ejecting_device_shows_a_disabled_eject_and_a_spinner() {
        let (mut state, usage) = state(&["KINGSTON", "WD Elements"]);
        state.ejecting.insert(drive_of("KINGSTON"));
        let mut core = StorageCore::new(&Theme::dark(), false, &state, &usage, Instant::now());
        lay(&mut core);
        let v = built(&core);
        let spinner = find(&v, spinner_key(0)).expect("a spinner");
        let ViewKind::Icon { key, tint, size } = &spinner.kind else {
            panic!("an icon");
        };
        assert_eq!(
            (key.clone(), *tint, *size),
            (
                celestina_paint::IconKey::Semantic("loader-circle"),
                Some(Role::TextLo),
                14.0
            )
        );
        assert!(find(&v, spinner_key(1)).is_none(), "only the ejecting row");
        let ViewKind::Text { text, .. } = &find(&v, caption_key(0)).expect("caption").kind else {
            panic!("text");
        };
        assert_eq!(text, copy::STORAGE_EJECTING);
        // The suite's icon button, disabled: dimmed, no input, no focus.
        let button = find(&v, eject_key(0)).expect("button");
        assert!(
            matches!(button.kind, ViewKind::Draw { .. }),
            "the suite's icon button"
        );
        assert!(!button.interactive && !button.focusable, "disabled");
        assert_eq!(
            button.opacity,
            celestina_tokens::generated::opacity::DISABLED
        );
        let working = find(&v, eject_key(1)).expect("button");
        assert!(working.interactive && working.focusable && working.opacity == 1.0);
        // The spinner sits left of the button, a token-sized circle.
        let side = control::ICON_BUTTON_SIZE;
        let (sp, bt) = (rect_of(&core, spinner_key(0)), rect_of(&core, eject_key(0)));
        assert!(sp.x + sp.w <= bt.x);
        assert_eq!((bt.w, bt.h), (side, side));
        // A click on the disabled button, or on the row, asks for nothing.
        assert!(matches!(
            click(&mut core, eject_key(0)),
            Outcome::Keep { .. }
        ));
        assert!(matches!(click(&mut core, row_key(0)), Outcome::Keep { .. }));
        // The other drive's button still works.
        assert_eq!(
            click(&mut core, eject_key(1)),
            Outcome::Action(StorageAction::Eject(drive_of("WDElements")))
        );
    }

    #[test]
    fn back_eject_and_rescan_are_32_px_circles_with_a_plate_only_under_the_pointer() {
        // The eject (back and rescan are the Island's, tested there).
        let (state, usage) = state(&["KINGSTON"]);
        let mut core = StorageCore::new(&Theme::dark(), true, &state, &usage, Instant::now());
        lay(&mut core);
        let eject = rect_of(&core, eject_key(0));
        assert_eq!((eject.w, eject.h), (32.0, 32.0));
        let v = built(&core);
        let ViewKind::Draw { parts, radius } = &find(&v, eject_key(0)).expect("eject").kind else {
            panic!("a drawn control");
        };
        assert_eq!(*radius, 16.0, "a circle");
        assert!(
            matches!(parts[0].shape, celestina_ui::DrawShape::Plate { radius } if radius == 16.0)
        );
        assert_eq!(plate_of(&v, eject_key(0)).alpha, 0.0, "no plate at rest");
        motion(&mut core, eject_key(0));
        assert!(
            plate_of(&built(&core), eject_key(0)).alpha > 0.0,
            "a plate under the pointer"
        );
        // The row's own text leaves the circle its room.
        let texts = rect_of(&core, Key::indexed("storage-texts", 0));
        assert!(texts.x + texts.w <= eject.x);
    }

    #[test]
    fn clicks_map_to_actions() {
        let mut core = core_of(&["KINGSTON", "WD Elements"]);
        assert_eq!(
            click(&mut core, row_key(0)),
            Outcome::Action(StorageAction::Open(drive_of("KINGSTON")))
        );
        assert_eq!(
            click(&mut core, eject_key(1)),
            Outcome::Action(StorageAction::Eject(drive_of("WDElements")))
        );
        assert_eq!(
            click(&mut core, open_all_key()),
            Outcome::Action(StorageAction::OpenAll)
        );
        let escape = InputEvent::Key {
            keysym: ESCAPE,
            code: 0,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 1,
        };
        assert_eq!(core.input(&escape, Instant::now()), Outcome::Close);
    }

    #[test]
    fn a_hostile_name_cannot_widen_the_sheet() {
        let long = "A".repeat(4096);
        let (mut state, usage) = state(&["KINGSTON"]);
        state.devices[0].name = long.clone();
        let mut core = StorageCore::new(&Theme::dark(), false, &state, &usage, Instant::now());
        let now = Instant::now();
        assert!(core.fit(&mut fake_measure, now), "a new cut");
        lay(&mut core);
        let v = built(&core);
        let ViewKind::Text { text, .. } = &find(&v, name_key(0)).expect("name").kind else {
            panic!("text");
        };
        assert!(text.chars().count() < long.len() && text.ends_with('\u{2026}'));
        let (name, tail, texts) = (
            rect_of(&core, name_key(0)),
            rect_of(&core, Key::indexed("storage-tail", 0)),
            rect_of(&core, Key::indexed("storage-texts", 0)),
        );
        // The title never passes the text column; the tail stays whole.
        assert!(tail.x + tail.w <= texts.x + texts.w + 0.5);
        assert!(name.x + name.w <= tail.x + 0.5);
        assert_eq!(rect_of(&core, sheet_key()).w, SHEET_W);
        assert_eq!(rect_of(&core, row_key(0)).w, SHEET_W - 32.0);
        // A second pass finds the cut again and builds nothing.
        assert!(!core.fit(&mut fake_measure, now));
        // The same name, ejecting, has less room.
        state.ejecting.insert(state.devices[0].drive.clone());
        assert!(core.set_state(&state, &usage, now));
        assert!(core.fit(&mut fake_measure, now));
        lay(&mut core);
        let (name, tail) = (
            rect_of(&core, name_key(0)),
            rect_of(&core, Key::indexed("storage-tail", 0)),
        );
        let spinner = rect_of(&core, spinner_key(0));
        assert!(name.x + name.w <= tail.x + 0.5 && tail.x + tail.w <= spinner.x);
    }

    #[test]
    fn a_long_failure_note_is_cut_to_one_line() {
        let long = "B".repeat(2000);
        let (mut state, usage) = state(&["KINGSTON"]);
        state.devices[0].name = long;
        state
            .failed
            .insert(state.devices[0].drive.clone(), EjectError::Failed);
        let mut core = StorageCore::new(&Theme::dark(), false, &state, &usage, Instant::now());
        assert!(core.fit(&mut fake_measure, Instant::now()));
        lay(&mut core);
        let (note, text) = (
            rect_of(&core, note_key(0)),
            rect_of(&core, Key::indexed("storage-note-text", 0)),
        );
        assert!(text.x + text.w <= note.x + note.w);
        assert_eq!(note.h, 40.0);
    }

    #[test]
    fn set_state_follows_the_devices_and_says_when_the_look_changed() {
        let (one, usage) = state(&["KINGSTON"]);
        let now = Instant::now();
        let mut core = StorageCore::new(&Theme::dark(), false, &one, &usage, now);
        assert!(!core.set_state(&one, &usage, now), "the same state");
        let (two, usage2) = state(&["KINGSTON", "WD Elements"]);
        assert!(core.set_state(&two, &usage2, now));
        assert_eq!(core.devices(), 2);
        assert_eq!(core.size(), list_size(&Theme::dark(), 2, 0));
        lay(&mut core);
        assert!(core.node_rect(row_key(1)).is_some());
        // A drive that is not mounted any more is not listed.
        let mut gone = two.clone();
        gone.devices[0].volumes[0].state = FsState::Unmounted;
        assert!(core.set_state(&gone, &usage2, now));
        assert_eq!(core.devices(), 1);
        assert!(core.set_state(&StorageState::default(), &usage2, now));
        assert_eq!(core.devices(), 0);
        // The theme: unchanged says no.
        assert!(!core.set_theme(&Theme::dark(), now));
    }

    #[test]
    fn the_spinner_turns_in_steps_and_reduced_motion_stops_it() {
        let (mut state, usage) = state(&["KINGSTON"]);
        state.ejecting.insert(drive_of("KINGSTON"));
        let t0 = Instant::now();
        let mut turning = StorageCore::new(&Theme::dark(), false, &state, &usage, t0);
        assert_eq!(turning.wait(t0), Some(AMBIENT_FRAME));
        assert!(!turning.tick(t0), "no step yet");
        let later = t0 + Duration::from_millis(450);
        assert!(turning.tick(later), "half a turn is 12 steps");
        assert_eq!(turning.angle, 180.0);
        assert!(!turning.tick(later));
        let mut still = StorageCore::new(&Theme::dark(), true, &state, &usage, t0);
        assert_eq!(still.wait(t0), None);
        assert!(!still.tick(later));
        assert_eq!(still.angle, 0.0);
        // The spinner is drawn, at rest.
        assert!(find(&built(&still), spinner_key(0)).is_some());
        // Nothing ejecting, nothing to wait for.
        let (idle, usage) = self::state(&["KINGSTON"]);
        let calm = StorageCore::new(&Theme::dark(), false, &idle, &usage, t0);
        assert_eq!(calm.wait(t0), None);
        // The eject ending stops the clock.
        assert!(turning.set_state(&idle, &usage, later));
        assert_eq!(turning.wait(later), None);
    }

    #[test]
    fn a_nameless_device_row_uses_the_fallback_name() {
        let (mut state, usage) = state(&["KINGSTON"]);
        state.devices[0].name = String::new();
        let rows = rows_of(&state, &usage);
        assert_eq!(rows[0].name, copy::STORAGE_FALLBACK_NAME);
    }
}
