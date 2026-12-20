//! The analysed folder: its entries as a size list (the base's `usage_list`)
//! beside the treemap (`treemap`) at 42/58 of the room, the duplicate list in
//! the list's place while that filter is on, the details card under the list,
//! and the scan's progress before the result lands (the Qt build's
//! `StoragePage.qml`, `DuplicateList.qml`, `DetailsCard.qml` and
//! `ScanProgress.qml`; the approved preview's analysed and scanning boards).

use celestina_app::{
    controls::{
        button, icon_button, spinner, treemap, usage_list, ButtonKind, Label, Tile, Tone, UsageRow,
    },
    list::{list, Rows},
    Key, Rect, View, ViewCx,
};
use celestina_paint::{IconKey, Role, Theme, Weight};
use celestina_tokens::generated::{control, icon, radius, spacing};
use celestina_ui::{view, Plate};
use hematita_core::usage::tree::NodeId;
use hematita_engine::analysis_session::{Analysed, MORE_ID};
use taffy::{AlignItems, JustifyContent};

use super::{cancel_scan_key, duplicates_key, map_key, usage_key, Storage};
use crate::{
    copy::{self, storage as words},
    processes::table::{cut_to_width, size_text, text_style},
};

/// The list's part of the room beside the map (the Qt page's stretch
/// factors 42 and 58).
pub const LIST_SHARE: f32 = 0.42;
/// How tall a line of the details card is, in type sizes. Token candidate.
const LINE: f32 = 1.5;
/// The most identical copies the details card names. Token candidate.
const COPIES_SHOWN: usize = 3;

/// What an analysed row or tile stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ids {
    /// A node of the scanned tree.
    Node(NodeId),
    /// The list's merged row of the entries past its cap.
    More,
    /// The map's merged tile of what it does not draw one by one.
    Remainder,
}

impl Ids {
    /// The id the session published.
    pub fn of(id: f64) -> Ids {
        if id == MORE_ID {
            Ids::More
        } else if id < 0.0 || !id.is_finite() || id > f64::from(u32::MAX) {
            Ids::Remainder
        } else {
            Ids::Node(NodeId(id as u32))
        }
    }

    fn code(self) -> u64 {
        match self {
            Ids::Node(id) => u64::from(id.0),
            Ids::More => u64::MAX - 1,
            Ids::Remainder => u64::MAX,
        }
    }
}

/// A row of the duplicate list.
#[derive(Clone, Debug, PartialEq)]
pub enum DupRow {
    Header {
        group: usize,
        count: usize,
        size: f64,
        verified: bool,
        unreadable: bool,
    },
    Member {
        group: usize,
        id: NodeId,
        name: String,
        path: String,
    },
}

/// The node of the analysed row standing for `ids`.
pub fn row_key(ids: Ids) -> Key {
    Key::indexed("hematita-storage-row", ids.code())
}

/// The node of the map's tile standing for `ids`.
pub fn tile_key(ids: Ids) -> Key {
    Key::indexed("hematita-storage-tile", ids.code())
}

pub fn duplicate_key(at: usize) -> Key {
    Key::indexed("hematita-storage-duplicate", at as u64)
}

pub fn check_key(group: usize) -> Key {
    Key::indexed("hematita-storage-check", group as u64)
}

pub fn all_but_one_key(group: usize) -> Key {
    Key::indexed("hematita-storage-all-but-one", group as u64)
}

/// The tiles' ids in the map's order, from the flat `[id, x, y, w, h]`.
pub fn tile_ids(rects: &[f64]) -> Vec<Ids> {
    rects
        .as_chunks::<5>()
        .0
        .iter()
        .map(|tile| Ids::of(tile[0]))
        .collect()
}

/// The duplicate list's rows from the analysed lists: each set's header,
/// then its copies.
pub fn duplicate_rows(analysed: &Analysed) -> Vec<DupRow> {
    let groups = analysed
        .group_sizes
        .len()
        .min(analysed.group_counts.len())
        .min(analysed.group_verified.len())
        .min(analysed.group_unreadable.len());
    let members = analysed
        .member_groups
        .len()
        .min(analysed.member_ids.len())
        .min(analysed.member_names.len())
        .min(analysed.member_paths.len());
    let mut rows = Vec::new();
    let mut member = 0;
    for group in 0..groups {
        rows.push(DupRow::Header {
            group,
            count: analysed.group_counts[group] as usize,
            size: analysed.group_sizes[group],
            verified: analysed.group_verified[group] == 1.0,
            unreadable: analysed.group_unreadable[group] == 1.0,
        });
        while member < members && analysed.member_groups[member] as usize == group {
            if let Ids::Node(id) = Ids::of(analysed.member_ids[member]) {
                rows.push(DupRow::Member {
                    group,
                    id,
                    name: analysed.member_names[member].clone(),
                    path: analysed.member_paths[member].clone(),
                });
            }
            member += 1;
        }
    }
    rows
}

/// The tone a row paints with: the size rank picks one of the six palette
/// tones; the filters' marks keep their own, and what has no rank is neutral.
fn tone_of(analysed: &Analysed, at: usize) -> Tone {
    let flag = |list: &[f64]| list.get(at).is_some_and(|&value| value == 1.0);
    if flag(&analysed.unreadable) {
        Tone::Neutral
    } else if flag(&analysed.duplicate) {
        Tone::Coral
    } else if flag(&analysed.empty) {
        Tone::Amber
    } else if analysed.merged.get(at).is_some_and(|&merged| merged > 0.0) {
        Tone::Neutral
    } else {
        Tone::PALETTE[at % Tone::PALETTE.len()]
    }
}

impl Storage {
    pub(super) fn usage_row_of(&self, key: Key) -> Option<Ids> {
        (0..self.row_count())
            .filter_map(|at| self.row_ids(at))
            .find(|&ids| row_key(ids) == key)
    }

    pub(super) fn tile_of(&self, key: Key) -> Option<Ids> {
        tile_ids(&self.analysed.rects)
            .into_iter()
            .find(|&ids| tile_key(ids) == key)
    }

    pub(super) fn duplicate_row_of(&self, key: Key) -> Option<usize> {
        (0..self.duplicate_rows().len()).find(|&at| duplicate_key(at) == key)
    }

    pub(super) fn check_group(&self, key: Key) -> Option<usize> {
        (0..self.analysed.group_sizes.len()).find(|&group| check_key(group) == key)
    }

    pub(super) fn all_but_one_group(&self, key: Key) -> Option<usize> {
        (0..self.analysed.group_sizes.len()).find(|&group| all_but_one_key(group) == key)
    }

    fn marked(&self, ids: Ids) -> bool {
        matches!(ids, Ids::Node(id) if self.session.selection().contains(&id))
    }

    /// The analysed list's rows as the base's usage list draws them.
    pub fn usage_rows(&self) -> Vec<UsageRow> {
        let analysed = &self.analysed;
        (0..self.row_count())
            .map(|at| {
                let ids = self.row_ids(at).unwrap_or(Ids::Remainder);
                let kind = analysed.kinds.get(at).map_or("other", String::as_str);
                let merged = analysed.merged.get(at).copied().unwrap_or(0.0);
                let empty = analysed.empty.get(at).is_some_and(|&flag| flag == 1.0);
                let name = if merged > 0.0 {
                    words::more_rows(merged as u64)
                } else {
                    analysed.names.get(at).cloned().unwrap_or_default()
                };
                let copies = analysed.copies.get(at).copied().unwrap_or(0.0);
                let detail = if copies > 0.0 {
                    words::copies(copies as u32)
                } else {
                    String::new()
                };
                let glyph = match (merged > 0.0, kind) {
                    (true, _) => "files",
                    (false, "dir") => "folder",
                    (false, _) => "file",
                };
                UsageRow {
                    key: row_key(ids),
                    icon: Some(IconKey::Semantic(glyph)),
                    name,
                    detail,
                    size: if empty {
                        words::FOLDER_EMPTY.to_owned()
                    } else {
                        size_text(analysed.allocated.get(at).copied().unwrap_or(0.0))
                    },
                    share: analysed.shares.get(at).copied().unwrap_or(0.0) as f32,
                    tone: tone_of(analysed, at),
                    marked: self.marked(ids),
                }
            })
            .collect()
    }

    /// The map's tiles: each takes the tone and name of the row it lists; a
    /// tile the filter left out of the list is dimmed, and the remainder is
    /// dimmed whenever a filter is on.
    pub fn tiles(&self) -> Vec<Tile> {
        let analysed = &self.analysed;
        let filtered = self.show_duplicates || self.show_empty;
        analysed
            .rects
            .as_chunks::<5>()
            .0
            .iter()
            .map(|tile| {
                let ids = Ids::of(tile[0]);
                let at = (0..self.row_count()).find(|&at| self.row_ids(at) == Some(ids));
                let label = match (ids, at) {
                    (Ids::Remainder, _) => words::OTHERS.to_owned(),
                    (_, Some(at)) => analysed.names.get(at).cloned().unwrap_or_default(),
                    (_, None) => String::new(),
                };
                let size = at
                    .and_then(|at| analysed.allocated.get(at))
                    .map_or_else(String::new, |&bytes| size_text(bytes));
                Tile {
                    key: tile_key(ids),
                    rect: Rect {
                        x: tile[1] as f32,
                        y: tile[2] as f32,
                        w: tile[3] as f32,
                        h: tile[4] as f32,
                    },
                    label,
                    size,
                    tone: at.map_or(Tone::Neutral, |at| tone_of(analysed, at)),
                    marked: self.marked(ids),
                    dimmed: match ids {
                        Ids::Remainder => filtered,
                        _ => at.is_none(),
                    },
                    remainder: ids == Ids::Remainder,
                }
            })
            .collect()
    }

    /// The analysed body, `size` (width, height): the list (or the duplicate
    /// list) over the details card at 42 %, the map at 58 %.
    pub(super) fn analysed_view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let part = |n: u64| Key::indexed("hematita-storage-analysed", n);
        let room = (size.0 - spacing::SM).max(0.0);
        let left = room * LIST_SHARE;
        let right = room - left;
        let details = self.details_view(left, cx).filter(|_| self.details_shown);
        let details_height = details
            .as_ref()
            .map_or(0.0, |_| self.details_height(cx.theme) + spacing::SM);
        let list_height = (size.1 - details_height).max(0.0);
        let body = if self.show_duplicates {
            self.duplicates_view((left, list_height), cx)
        } else {
            let empty = if self.show_duplicates || self.show_empty {
                words::NOTHING_MATCHES
            } else {
                words::FOLDER_EMPTY
            };
            self.viewport
                .set((list_height - 2.0 * spacing::SM).max(0.0));
            usage_list(
                usage_key(),
                &self.usage_list,
                &self.usage_rows(),
                (left, list_height),
                empty,
                cx,
            )
        };
        let mut column = view::col(part(0))
            .size(left, size.1)
            .gap(spacing::SM)
            .child(body);
        if let Some(details) = details {
            column = column.child(details);
        }
        let tiles = self.tiles();
        let cursor = self
            .current
            .and_then(|current| tiles.iter().position(|tile| tile.key == tile_key(current)));
        let map = view::col(map_key()).size(right, size.1).child(treemap(
            part(1),
            &tiles,
            cursor,
            (right, size.1),
            cx,
        ));
        view::row(part(2))
            .size(size.0, size.1)
            .gap(spacing::SM)
            .children([column, map])
    }

    /// The duplicate sets, their copies under each, `size` (width, height).
    fn duplicates_view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let part = |n: u64| Key::indexed("hematita-storage-dup-page", n);
        let theme = cx.theme;
        let rows = self.duplicate_rows();
        let hidden = self.session.findings.hidden.len();
        let note_height = if hidden > 0 {
            theme.type_scale.caption * LINE
        } else {
            0.0
        };
        let panel = view::col(part(0))
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .size(size.0, size.1);
        if rows.is_empty() {
            let mut panel = panel.child(view::text(
                part(1),
                words::NO_DUPLICATES,
                text_style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            ));
            panel.style.align_items = AlignItems::CENTER;
            panel.style.justify_content = JustifyContent::CENTER;
            return panel;
        }
        let inner = (
            (size.0 - 2.0 * spacing::SM).max(0.0),
            (size.1 - 2.0 * spacing::SM - note_height).max(0.0),
        );
        self.viewport.set(inner.1);
        let focused = cx.lit(duplicates_key()).focused;
        let cursor = self.duplicate_list.cursor();
        let body = list(
            duplicates_key(),
            &self.duplicate_list,
            Rows::Uniform {
                count: rows.len(),
                height: spacing::ROW_HEIGHT,
            },
            inner.1,
            |at| match rows.get(at) {
                Some(row) => {
                    self.duplicate_row(at, row, inner.0, focused && cursor == Some(at), cx)
                }
                None => view::row(duplicate_key(at)).height(spacing::ROW_HEIGHT),
            },
        );
        let mut panel = panel.padding(spacing::SM).child(body);
        if hidden > 0 {
            panel = panel.child(view::text(
                part(2),
                &words::hidden_groups(hidden),
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            ));
        }
        panel
    }

    fn duplicate_row(
        &self,
        at: usize,
        row: &DupRow,
        width: f32,
        cursor: bool,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let key = duplicate_key(at);
        let part = |n: u64| Key::indexed("hematita-storage-dup-cell", (at as u64) * 16 + n);
        let title = text_style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let caption = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let mut node = view::row(key)
            .width(width)
            .height(spacing::ROW_HEIGHT)
            .radius(radius::SM)
            .plate(Plate::Row)
            .gap(spacing::MD)
            .interactive()
            .clip();
        node.style.align_items = AlignItems::CENTER;
        let marked = match row {
            DupRow::Header {
                group,
                count,
                size,
                verified,
                unreadable,
            } => {
                let mut tail = view::row(part(3)).gap(spacing::XS);
                tail.style.align_items = AlignItems::CENTER;
                let words_width = |text: &str| text.chars().count() as f32 * caption.size * 0.6;
                let mut tail_width = control::ICON_BUTTON_SIZE;
                if *unreadable {
                    tail = tail.child(view::text(part(4), words::UNREADABLE, caption));
                    tail_width += words_width(words::UNREADABLE) + spacing::XS;
                }
                if *verified {
                    tail = tail.child(view::text(part(5), words::VERIFIED, caption));
                    tail_width += words_width(words::VERIFIED) + spacing::XS;
                    if !*unreadable {
                        tail = tail.child(icon_button(
                            all_but_one_key(*group),
                            "files",
                            Label::new(copy::labels::MARK_ALL_BUT_ONE),
                            true,
                            cx,
                        ));
                    }
                } else {
                    tail = tail.child(icon_button(
                        check_key(*group),
                        "check",
                        Label::new(copy::labels::CHECK_GROUP)
                            .off_because(copy::labels::WAIT_FOR_IT),
                        !self.busy(),
                        cx,
                    ));
                }
                let room = (width - 2.0 * spacing::MD - icon::SM - 3.0 * spacing::MD - tail_width)
                    .max(0.0);
                let header = words::group(*count, &size_text(*size));
                let mut spacer = view::row(part(6)).grow();
                spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
                node = node.padding_xy(spacing::MD, 0.0).children([
                    view::icon(part(0), "copy", icon::SM).tint(Role::TextLo),
                    view::text(part(1), &cut_to_width(&header, title.size, room), title),
                    spacer,
                    tail,
                ]);
                false
            }
            DupRow::Member { id, name, path, .. } => {
                let marked = self.session.selection().contains(id);
                let glyph = if marked { "check" } else { "file" };
                let room = (width - 4.0 * spacing::MD - icon::SM - spacing::MD).max(0.0);
                let mut labels = view::col(part(7)).width(room).clip();
                labels.style.justify_content = JustifyContent::CENTER;
                labels = labels
                    .child(view::text(
                        part(8),
                        &cut_to_width(name, title.size, room),
                        title,
                    ))
                    .child(view::text(
                        part(9),
                        &cut_from_left(path, caption.size, room),
                        caption,
                    ));
                node = node.padding_sides(0.0, spacing::MD, 0.0).children([
                    view::icon(part(0), glyph, icon::SM).tint(Role::TextLo),
                    labels,
                ]);
                node.style.padding.left = taffy::LengthPercentage::length(3.0 * spacing::MD);
                marked
            }
        };
        if marked || cursor {
            node = node.fill(Role::SurfaceSelected);
        }
        node
    }

    /// The details card's height for the entry under the cursor.
    fn details_height(&self, theme: &Theme) -> f32 {
        let copies = self.identical_copies().len().min(COPIES_SHOWN);
        let lines = 2.0 + if copies > 0 { 1.0 + copies as f32 } else { 0.0 };
        2.0 * spacing::CARD_INSET
            + theme.type_scale.row_title * LINE
            + lines * theme.type_scale.caption * LINE
    }

    /// The other paths of the verified set the entry under the cursor is in.
    fn identical_copies(&self) -> Vec<String> {
        let Some(Ids::Node(id)) = self.current else {
            return Vec::new();
        };
        let analysed = &self.analysed;
        let Some(at) = analysed
            .member_ids
            .iter()
            .position(|&member| Ids::of(member) == Ids::Node(id))
        else {
            return Vec::new();
        };
        let Some(&group) = analysed.member_groups.get(at) else {
            return Vec::new();
        };
        if analysed.group_verified.get(group as usize) != Some(&1.0) {
            return Vec::new();
        }
        (0..analysed.member_ids.len())
            .filter(|&other| other != at && analysed.member_groups.get(other) == Some(&group))
            .filter_map(|other| analysed.member_paths.get(other).cloned())
            .collect()
    }

    /// The card under the list: the entry under the cursor's name, path,
    /// sizes and identical copies; none without an entry.
    fn details_view(&self, width: f32, cx: &ViewCx<'_>) -> Option<View> {
        let current = self.current?;
        let at = (0..self.row_count()).find(|&at| self.row_ids(at) == Some(current))?;
        let analysed = &self.analysed;
        let theme = cx.theme;
        let part = |n: u64| Key::indexed("hematita-storage-details", n);
        let room = (width - 2.0 * spacing::CARD_INSET).max(0.0);
        let title = text_style(
            theme.type_scale.row_title,
            Weight::Semibold,
            false,
            Role::TextHi,
        );
        let caption = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let numbers = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            true,
            Role::TextLo,
        );
        let name = match current {
            Ids::More => words::more_rows(analysed.merged.get(at).copied().unwrap_or(0.0) as u64),
            _ => analysed.names.get(at).cloned().unwrap_or_default(),
        };
        // The merged remainder is many entries and has no path of its own.
        let path = match (current, self.session.tree.as_ref()) {
            (Ids::Node(id), Some(tree)) => tree.path_of(id).to_string_lossy().into_owned(),
            _ => String::new(),
        };
        let files = analysed.files_below.get(at).copied().unwrap_or(0.0);
        let sizes = words::details(
            &size_text(analysed.allocated.get(at).copied().unwrap_or(0.0)),
            &size_text(analysed.apparent.get(at).copied().unwrap_or(0.0)),
            &thousands(files as u64),
        );
        let mut card = view::col(part(0))
            .width(width)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(spacing::CARD_INSET)
            .children([
                view::text(part(1), &cut_to_width(&name, title.size, room), title),
                view::text(part(2), &cut_from_left(&path, caption.size, room), caption),
                view::text(part(3), &cut_to_width(&sizes, numbers.size, room), numbers),
            ]);
        let copies = self.identical_copies();
        if !copies.is_empty() {
            card = card.child(view::text(
                part(4),
                words::IDENTICAL_COPIES,
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextHi,
                ),
            ));
            for (n, copy) in copies.iter().take(COPIES_SHOWN).enumerate() {
                card = card.child(view::text(
                    part(5 + n as u64),
                    &cut_from_left(copy, caption.size, room),
                    caption,
                ));
            }
        }
        Some(card)
    }

    /// The scan's progress in one panel, `size` (width, height): the busy
    /// mark, the count of files and bytes, the path it is in cut from the
    /// left, and «Cancelar».
    pub(super) fn scanning_view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let part = |n: u64| Key::indexed("hematita-storage-scanning", n);
        let room = (size.0 - 2.0 * spacing::XXL).max(0.0);
        let counts = words::progress(
            &thousands(self.progress.files),
            &size_text(self.progress.bytes as f64),
        );
        let path = self.progress.current.to_string_lossy();
        let caption = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let mut panel = view::col(part(0))
            .size(size.0, size.1)
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .gap(spacing::SM)
            .children([
                spinner(part(1), cx),
                view::text(
                    part(2),
                    &counts,
                    text_style(theme.type_scale.body, Weight::Regular, true, Role::TextHi),
                ),
                view::text(part(3), &cut_from_left(&path, caption.size, room), caption),
                button(
                    cancel_scan_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ),
            ]);
        panel.style.align_items = AlignItems::CENTER;
        panel.style.justify_content = JustifyContent::CENTER;
        panel
    }
}

/// `count` with a dot between thousands, as the Qt build's Spanish locale
/// prints it: `184.302`.
pub fn thousands(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (n, digit) in digits.chars().enumerate() {
        if n > 0 && (digits.len() - n).is_multiple_of(3) {
            out.push('.');
        }
        out.push(digit);
    }
    out
}

/// `text` cut from the left with an ellipsis to fit `room` px at type size
/// `size`: a path keeps its end, where the entry's own name is.
pub fn cut_from_left(text: &str, size: f32, room: f32) -> String {
    let reversed: String = text.chars().rev().collect();
    cut_to_width(&reversed, size, room).chars().rev().collect()
}
