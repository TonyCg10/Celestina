//! The side panel: collapsible sections of places, devices, phones,
//! favorites and bookmarks (`siderita-qt-main-window.md` §10). The data
//! comes from the services in later chunks; here it is a plain value.

use celestina_tokens::generated::{control, icon};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use celestina_app::{nav::group_label, scroll_area, FieldId, Key, Rect, ScrollState, View};
use celestina_paint::{Role, TextStyle, Weight, LINE_HEIGHT};
use celestina_ui::{view, Plate};

use super::{views::current_mark, Frame, Location};
use crate::copy;
pub use siderita_model::sidedata::{Phone, Section, SideData, SideRow, Volume};

/// Row height at scale 1 and the pitch between rows.
pub fn row_height(theme: &celestina_paint::Theme) -> f32 {
    // 30, 34 and 40 by density.
    theme.metrics.control + 6.0
}
/// The gap between stacked rows.
const ROW_SPACE: f32 = 2.0;
const ICON: f32 = icon::SM;
/// Status dot of a phone.
const DOT: f32 = 7.0;

pub fn panel_key() -> Key {
    Key::named("siderita-side")
}

/// The key of the panel's scroll area.
pub fn scroll_key() -> Key {
    Key::named("siderita-side-scroll")
}

/// Whether a scroll reported under `key` happened over the panel's rows or
/// headers (the area's own wheel catcher has a key this crate cannot name).
pub fn owns(data: &SideData, key: Key) -> bool {
    let rows = [
        (Section::Places, data.places.len()),
        (Section::Devices, data.volumes.len()),
        (Section::Phone, data.phones.len()),
        (Section::Favorites, data.favorites.len()),
        (Section::Bookmarks, data.bookmarks.len()),
    ];
    // The gaps between rows are the scroll area's own wheel catcher.
    key == scroll_key()
        || key == celestina_app::wheel_key(scroll_key())
        || Section::ALL.into_iter().any(|s| section_key(s) == key)
        || rows
            .into_iter()
            .any(|(s, n)| (0..n).any(|i| row_key(s, i) == key))
        || (0..data.volumes.len()).any(|i| eject_key(i) == key)
}

pub fn section_key(section: Section) -> Key {
    Key::indexed("siderita-side-section", section as u64)
}

/// The key of row `index` of `section`.
pub fn row_key(section: Section, index: usize) -> Key {
    Key::indexed("siderita-side-row", (section as u64) << 32 | index as u64)
}

pub fn eject_key(index: usize) -> Key {
    Key::indexed("siderita-side-eject", index as u64)
}

/// What a click on `key` lands on among the devices: a volume's row or its
/// eject button, or a phone's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevicePress {
    Volume(usize),
    Eject(usize),
    Phone(usize),
}

pub fn device_press(data: &SideData, key: Key) -> Option<DevicePress> {
    (0..data.volumes.len())
        .find_map(|i| {
            (row_key(Section::Devices, i) == key)
                .then_some(DevicePress::Volume(i))
                .or_else(|| (eject_key(i) == key).then_some(DevicePress::Eject(i)))
        })
        .or_else(|| {
            (0..data.phones.len())
                .find(|i| row_key(Section::Phone, *i) == key)
                .map(DevicePress::Phone)
        })
}

/// The location a click on `key` opens, if it is a row of `data`.
pub fn target_of(data: &SideData, key: Key) -> Option<Location> {
    let rows = |section, rows: &[SideRow]| {
        rows.iter()
            .enumerate()
            .find(|(i, _)| row_key(section, *i) == key)
            .map(|(_, r)| r.target.clone())
    };
    rows(Section::Places, &data.places)
        .or_else(|| rows(Section::Favorites, &data.favorites))
        .or_else(|| rows(Section::Bookmarks, &data.bookmarks))
        .or_else(|| {
            data.volumes
                .iter()
                .enumerate()
                .find(|(i, _)| row_key(Section::Devices, *i) == key)
                .map(|(_, v)| v.row.target.clone())
        })
        .or_else(|| {
            // Only a mounted phone leads somewhere.
            data.phones
                .iter()
                .enumerate()
                .find(|(i, _)| row_key(Section::Phone, *i) == key)
                .and_then(|(_, p)| p.mount.clone())
                .map(Location::Folder)
        })
}

pub(super) fn header(
    frame: &Frame<'_, '_>,
    section: Section,
    collapsed: bool,
    data: &SideData,
) -> View {
    let scale = &frame.cx.theme.type_scale;
    let key = section_key(section);
    let mut row = frame
        .middle(view::row(key))
        .radius(frame.cx.theme.metrics.radius.sm)
        .padding_xy(frame.cx.theme.spacing.md, 0.0)
        .gap(frame.cx.theme.spacing.sm);
    if section.collapsible() {
        row = row.plate(Plate::Control).interactive().child(
            view::icon(Key::named("siderita-side-chevron"), "chevron-down", ICON)
                .tint(Role::TextLo)
                .rotate(if collapsed { -90.0 } else { 0.0 }),
        );
    }
    // The suite's group label; the row's own padding is its inset.
    let mut label = group_label(
        frame.cx.theme,
        &format!("siderita-nav-group-{}", section as u64),
        &section.title().to_uppercase(),
    );
    // The label's own insets would put the text off the chevron's line: the
    // spacing around the label is the row's margin, on one centred line.
    label.style.padding = taffy::Rect {
        left: taffy::LengthPercentage::length(0.0),
        right: taffy::LengthPercentage::length(0.0),
        top: taffy::LengthPercentage::length(0.0),
        bottom: taffy::LengthPercentage::length(0.0),
    };
    label.style.size.height = taffy::Dimension::length((scale.mini * LINE_HEIGHT).ceil());
    row.style.margin.top = taffy::LengthPercentageAuto::length(control::NAV_GROUP_LABEL_ABOVE);
    row.style.margin.bottom = taffy::LengthPercentageAuto::length(control::NAV_GROUP_LABEL_BELOW);
    row = row.child(label);
    if section == Section::Devices && data.hidden_devices > 0 {
        row = row
            .child(view::col(Key::named("siderita-side-title-gap")).grow())
            .child(view::text(
                Key::named("siderita-side-hidden"),
                &copy::hidden_count(data.hidden_devices),
                TextStyle {
                    size: scale.mini,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextLo,
                },
            ));
    }
    row
}

struct RowLook {
    icon: &'static str,
    tone: Role,
    label: String,
    current: bool,
    opacity: f32,
    /// The label is an in-place name field this wide (a bookmark renamed).
    editing: Option<f32>,
}

/// The in-place name field of a bookmark (`Renombrar`, `F2`).
pub const BOOKMARK_FIELD: FieldId = FieldId(0x5344_0004);

pub fn rename_key() -> Key {
    Key::named("siderita-side-rename")
}

fn side_row(frame: &Frame<'_, '_>, key: Key, look: RowLook, trailing: Vec<View>) -> View {
    let body = frame.cx.theme.type_scale.body;
    let height = row_height(frame.cx.theme);
    let mut plate = frame
        .relative(frame.middle(view::row(key)))
        .height(height)
        .radius(frame.cx.theme.metrics.radius.sm)
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .padding_xy(frame.cx.theme.spacing.md, 0.0)
        .gap(10.0); // style: allow off the spacing ladder
    if look.current {
        // One key for every row: the mark travels to the row chosen.
        plate = plate.child(current_mark("siderita-side-mark", 8.0).slides().at_once());
    }
    let style = TextStyle {
        size: body,
        weight: Weight::Regular,
        tabular: false,
        role: if look.current {
            Role::AccentLink
        } else {
            Role::TextHi
        },
    };
    let label = match look.editing {
        Some(width) => view::field(rename_key(), BOOKMARK_FIELD, &look.label, style).width(width),
        None => view::text(Key::named("siderita-side-label"), &look.label, style).elide(),
    };
    plate = plate
        .child(
            view::icon(Key::named("siderita-side-icon"), look.icon, ICON).tint(if look.current {
                Role::Accent
            } else {
                look.tone
            }),
        )
        .child(
            view::col(Key::named("siderita-side-label-box"))
                .grow()
                .min_width(0.0)
                .child(label),
        )
        .children(trailing);
    view::col(Key::indexed("siderita-side-slot", key_hash(key)))
        .padding_xy(2.0, 0.0) // style: allow off the spacing ladder
        .opacity(look.opacity)
        .child(plate)
}

fn key_hash(key: Key) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// The panel in `rect`; `current` is the location in view.
pub fn panel(
    frame: &Frame<'_, '_>,
    data: &SideData,
    collapsed: &BTreeSet<Section>,
    current: &Location,
    scroll: &ScrollState,
    rect: Rect,
    renaming: Option<(Section, usize)>,
) -> View {
    // The row's padding, icon and gap leave this much to the label.
    let label_room = (rect.w - 16.0 - 4.0 - 24.0 - ICON - 10.0).max(60.0);
    let mut column = view::col(Key::named("siderita-side-column")).gap(frame.cx.theme.spacing.md);
    for section in Section::ALL.into_iter().filter(|s| data.shows(*s)) {
        let folded = section.collapsible() && collapsed.contains(&section);
        let mut block = view::col(Key::indexed("siderita-side-block", section as u64))
            .gap(ROW_SPACE)
            .child(header(frame, section, folded, data));
        if !folded {
            // Keyed apart from the header: unfolding fades the rows in as one,
            // while a row arriving in an open section appears at once.
            let rows = view::col(Key::indexed("siderita-side-rows", section as u64))
                .gap(ROW_SPACE)
                .fades_in();
            let plain = |rows: &[SideRow], tone: Role, block: View| {
                rows.iter().enumerate().fold(block, |block, (i, row)| {
                    let editing = (renaming == Some((section, i))).then_some(label_room);
                    block.child(side_row(
                        frame,
                        row_key(section, i),
                        RowLook {
                            icon: row.icon,
                            tone,
                            label: row.label.clone(),
                            current: row.target == *current,
                            opacity: 1.0,
                            editing,
                        },
                        Vec::new(),
                    ))
                })
            };
            let rows = match section {
                Section::Places => plain(&data.places, Role::TextLo, rows),
                Section::Favorites => plain(&data.favorites, Role::GlyphAccentAmber, rows),
                Section::Bookmarks => plain(&data.bookmarks, Role::DangerFillInk, rows),
                Section::Devices => data.volumes.iter().enumerate().fold(rows, |block, (i, v)| {
                    let eject = (v.mounted && !data.no_eject).then(|| {
                        frame.ghost_button(
                            eject_key(i),
                            "unplug",
                            copy::eject(&v.row.label),
                            30.0,
                            false,
                        )
                    });
                    block.child(side_row(
                        frame,
                        row_key(section, i),
                        RowLook {
                            icon: v.row.icon,
                            tone: Role::GlyphDevice,
                            label: v.row.label.clone(),
                            current: v.mounted && v.row.target == *current,
                            opacity: 1.0,
                            editing: (renaming == Some((section, i))).then_some(label_room),
                        },
                        eject.into_iter().collect(),
                    ))
                }),
                Section::Phone => data.phones.iter().enumerate().fold(rows, |block, (i, p)| {
                    let dot = view::col(Key::named("siderita-side-dot"))
                        .size(DOT, DOT)
                        .radius(DOT / 2.0)
                        .fill(if p.connected {
                            Role::Success
                        } else {
                            Role::Danger
                        });
                    block.child(side_row(
                        frame,
                        row_key(section, i),
                        RowLook {
                            icon: "phone",
                            tone: Role::GlyphDevice,
                            label: p.label.clone(),
                            current: false,
                            opacity: if p.connected { 1.0 } else { 0.5 },
                            editing: None,
                        },
                        vec![dot],
                    ))
                }),
            };
            block = block.child(rows);
        }
        column = column.child(block);
    }
    frame
        .relative(view::col(panel_key()))
        .size(rect.w, rect.h)
        .fill(Role::Card)
        .glass_plate()
        .stroke(Role::HairlineCard)
        .radius(frame.cx.theme.radius_lg)
        .clip()
        .padding_xy(frame.cx.theme.spacing.sm, frame.cx.theme.spacing.sm)
        .absolute(rect.x, rect.y)
        .child(scroll_area(
            scroll_key(),
            scroll,
            (rect.h - 16.0).max(0.0),
            column,
        ))
}

/// The row a bookmark of a dropped folder shows.
pub fn bookmark_row(path: &Path) -> SideRow {
    SideRow {
        label: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        icon: "folder",
        target: Location::Folder(PathBuf::from(path)),
    }
}
