//! Column widths and the title row of a table (Hematita's processes, Barita's
//! vulnerabilities, ports and startup units): fixed and flexible columns, a
//! sortable header cell with its arrow, and the cut cell a row is made of.
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage};

/// How wide a glyph is, as a share of its type size, when a text is cut to
/// its cell: the toolkit's views have no measure.
const GLYPH_SHARE: f32 = 0.58;

/// How a column takes its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Width {
    /// Exactly this many logical px.
    Fixed(f32),
    /// What the fixed columns leave, shared by the flexible ones; never less
    /// than this floor.
    Flex(f32),
}

/// Where a column's text sits in its cell; numbers read from the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

/// One column of a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// Names the column in keys and in [`Sort`]: its place among every
    /// column of the table, shown or not.
    pub id: u64,
    pub title: &'static str,
    pub width: Width,
    pub align: Align,
    /// The title is a button that sorts by this column.
    pub sortable: bool,
}

/// The column the rows are sorted by, and the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: u64,
    pub ascending: bool,
}

impl Sort {
    /// What a click on `column` does to the sort `current`: the same column
    /// turns the way round, another starts `ascending_first` or descending.
    pub fn toggled(current: Option<Sort>, column: u64, ascending_first: bool) -> Sort {
        match current {
            Some(sort) if sort.column == column => Sort {
                column,
                ascending: !sort.ascending,
            },
            _ => Sort {
                column,
                ascending: ascending_first,
            },
        }
    }
}

/// The widths of `columns` in a row `inner` px wide: fixed ones as given,
/// the flexible ones sharing the rest, each at least its floor.
pub fn widths(columns: &[Column], inner: f32) -> Vec<f32> {
    let fixed: f32 = columns
        .iter()
        .filter_map(|column| match column.width {
            Width::Fixed(width) => Some(width),
            Width::Flex(_) => None,
        })
        .sum();
    let flexible = columns
        .iter()
        .filter(|column| matches!(column.width, Width::Flex(_)))
        .count();
    let share = if flexible == 0 {
        0.0
    } else {
        (inner - fixed) / flexible as f32
    };
    columns
        .iter()
        .map(|column| match column.width {
            Width::Fixed(width) => width,
            Width::Flex(floor) => share.max(floor),
        })
        .collect()
}

/// The key families of a title row, which the table's page owns.
#[derive(Clone, Copy, Debug)]
pub struct HeadKeys {
    pub row: Key,
    /// Indexed by the column's id: its button.
    pub header: &'static str,
    /// Indexed by `1_000_000 + id` (the arrow) and `2_000_000 + id` (the
    /// title).
    pub cell: &'static str,
}

/// The title row: each column a button with its title and, on the sorted
/// one, the arrow of the way.
pub fn head(
    keys: HeadKeys,
    columns: &[Column],
    widths: &[f32],
    sort: Option<Sort>,
    height: f32,
    theme: &Theme,
) -> View {
    let mut row = view::row(keys.row).height(height);
    for (column, width) in columns.iter().zip(widths) {
        let active = sort.is_some_and(|sort| sort.column == column.id);
        let ascending = sort.is_some_and(|sort| sort.ascending);
        let end = column.align == Align::End;
        let ink = if active {
            Role::TextHi
        } else {
            Role::TextFaint
        };
        let mut arrow = view::icon(
            Key::indexed(keys.cell, 1_000_000 + column.id),
            if ascending {
                "view-sort-ascending"
            } else {
                "view-sort-descending"
            },
            icon::SM,
        )
        .tint(Role::AccentLink);
        if !active {
            arrow = arrow.opacity(0.0);
        }
        let label = view::text(
            Key::indexed(keys.cell, 2_000_000 + column.id),
            column.title,
            TextStyle {
                size: theme.type_scale.caption,
                weight: Weight::Semibold,
                tabular: false,
                role: ink,
            },
        );
        let mut cell = view::row(Key::indexed(keys.header, column.id))
            .width(*width)
            .height(height)
            .radius(theme.radius_md)
            .plate(Plate::Piece)
            .gap(spacing::XS)
            .clip();
        if column.sortable {
            cell = cell.interactive().focusable();
        }
        cell.style.align_items = AlignItems::CENTER;
        cell.style.justify_content = if end {
            JustifyContent::FLEX_END
        } else {
            JustifyContent::FLEX_START
        };
        cell.style.padding.left = LengthPercentage::length(spacing::SM);
        cell.style.padding.right = LengthPercentage::length(spacing::SM);
        row = row.child(match (column.sortable, end) {
            (false, _) => cell.child(label),
            (true, true) => cell.child(arrow).child(label),
            (true, false) => cell.child(label).child(arrow),
        });
    }
    row
}

/// `text` cut with an ellipsis to fit `room` logical px at type size `size`.
pub fn cut_to_width(text: &str, size: f32, room: f32) -> String {
    celestina_ui::fit_end(text, room.max(0.0), |shown| {
        shown.chars().count() as f32 * size * GLYPH_SHARE
    })
}

/// A row's cell `width` by `height` px: `text` cut to it between the cell's
/// padding, on the side `align` says.
pub fn cell(
    key: Key,
    text_key: Key,
    text: &str,
    width: f32,
    height: f32,
    align: Align,
    style: TextStyle,
) -> View {
    let cut = cut_to_width(text, style.size, width - 2.0 * spacing::SM);
    let mut cell = view::row(key).size(width, height).clip();
    cell.style.align_items = AlignItems::CENTER;
    if align == Align::End {
        cell.style.justify_content = JustifyContent::FLEX_END;
    }
    cell.style.padding.left = LengthPercentage::length(spacing::SM);
    cell.style.padding.right = LengthPercentage::length(spacing::SM);
    cell.child(view::text(text_key, &cut, style))
}

#[cfg(test)]
mod tests;
