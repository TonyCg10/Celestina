//! The Apariencia page as the approved preview draws it: a card for the
//! wallpaper (the board of outputs, the grid of pictures, the fit and the
//! folder), one for the tint, one for the text size and reduced motion.
//!
//! Built from the base controls only. The one thing that is not the
//! preview's: the folder is a field in its row, not a button that opens a
//! dialog (the preview's accepted call: the folder as a typed path), and the
//! tint row has no swatch of the wallpaper's tone (no role of the theme names
//! it).

use celestina_app::{
    controls::{
        button, card, check_capsule, section_label, segmented, spinner, text_field, thumbnail,
        thumbnail_height, ButtonKind, ImageHandle, ThumbState,
    },
    Glide, Key, Rect, View, ViewCx,
};
use std::time::Duration;

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, radius, size, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use taffy::{
    AlignItems, FlexWrap, JustifyContent, LengthPercentage, LengthPercentageAuto, Position,
};

use super::{
    fit_key, folder_key, grid_retry_key, motion_key, output_key, retry_key, scale_key, tile_key,
    tint_key,
    wallpaper::{Shown, Slot},
    Page, FITS, FOLDER_FIELD, SCALES,
};
use crate::copy;
use celestina_app::nav;

/// The gap between tiles and the padding of the grid: at least the 3 px a
/// tile's ring and hairline draw outside its box.
/// The selection ring fades over this long, as every lighting does.
const RING_GLIDE: Duration = Duration::from_millis(100);

const GRID_GAP: f32 = spacing::SM;

/// The columns of the grid in a wide card; fewer in a narrow one. The
/// preview's grid has four.
const COLUMNS: usize = 4;

/// The narrowest tile the grid lets a column become, px.
const MIN_TILE_WIDTH: f32 = 96.0;

/// The board's tile: the preview's 132 px, 16:9. Token candidate: none names it.
const BOARD_TILE_WIDTH: f32 = 132.0;

/// The room the folder's field takes at most, px. Token candidate: none
/// names it.
const FOLDER_FIELD_MAX_WIDTH: f32 = 420.0;

/// The gap between a board tile and its name: the preview's 6 px. Token
/// candidate: none names it.
const BOARD_NAME_GAP: f32 = 6.0;

/// The gap between the segments' card and the edge: none, the row's padding.
fn text_style(size: f32, role: Role, weight: Weight) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

fn title_style(cx: &ViewCx<'_>) -> TextStyle {
    text_style(cx.theme.type_scale.row_title, Role::TextHi, Weight::Regular)
}

fn detail_style(cx: &ViewCx<'_>) -> TextStyle {
    text_style(
        cx.theme.type_scale.row_secondary,
        Role::TextLo,
        Weight::Regular,
    )
}

fn hash_of(key: Key) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// A row that holds controls and takes no pointer itself, at least a list
/// row tall; `separated` draws the divider over it.
fn plain_row(key: Key, separated: bool, children: Vec<View>) -> View {
    let mut node = view::row(key)
        .radius(radius::MD)
        .padding_xy(spacing::SM, 0.0)
        .gap(spacing::MD)
        .children(children);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    if separated {
        // The divider is placed against this row's edges.
        node.style.position = Position::Relative;
        node = node.child(divider(key));
    }
    node
}

/// The hairline over a row's top edge, inside its side padding.
fn divider(of: Key) -> View {
    let mut line = view::draw(
        Key::indexed("cuprita-appearance-divider", hash_of(of)),
        vec![DrawPart {
            shape: DrawShape::Plate { radius: 0.0 },
            ink: Ink::of(Role::Divider),
        }],
    )
    .height(border::HAIRLINE)
    .still();
    line.style.position = Position::Absolute;
    line.style.inset.left = LengthPercentageAuto::length(spacing::SM);
    line.style.inset.right = LengthPercentageAuto::length(spacing::SM);
    line.style.inset.top = LengthPercentageAuto::length(0.0);
    line
}

/// A label over a card.
fn section(index: u64, title: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    view::col(Key::indexed("cuprita-appearance-section", index))
        .gap(spacing::SM)
        .child(section_label(
            Key::indexed("cuprita-appearance-label", index),
            title,
            cx,
        ))
        .child(card(
            Key::indexed("cuprita-appearance-card", index),
            rows,
            cx,
        ))
}

/// A line inside a card: a spinner and its words, or just words.
fn line(key: Key, spin: bool, text: &str, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key).gap(spacing::SM);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    node.style.justify_content = if spin {
        JustifyContent::CENTER
    } else {
        JustifyContent::FLEX_START
    };
    if !spin {
        node = node.padding_xy(spacing::SM, 0.0);
    }
    if spin {
        node = node.child(
            spinner(Key::indexed("cuprita-appearance-spinner", hash_of(key)), cx).fades_in(),
        );
    }
    node.child(view::text(
        Key::indexed("cuprita-appearance-line-text", hash_of(key)),
        text,
        text_style(cx.theme.type_scale.row_title, Role::TextLo, Weight::Regular),
    ))
}

/// A failure inside a card: its icon, what failed, what it was about, and
/// a button to try again.
fn failure_line(key: Key, title: &str, detail: Option<&str>, retry: Key, cx: &ViewCx<'_>) -> View {
    let mut text = view::col(Key::indexed(
        "cuprita-appearance-failure-text",
        hash_of(key),
    ))
    .grow();
    text = text.child(view::text(
        Key::indexed("cuprita-appearance-failure-title", hash_of(key)),
        title,
        title_style(cx),
    ));
    if let Some(detail) = detail {
        text = text.child(view::text(
            Key::indexed("cuprita-appearance-failure-detail", hash_of(key)),
            detail,
            detail_style(cx),
        ));
    }
    let mut node = view::row(key)
        .gap(spacing::MD)
        .padding_xy(spacing::SM, 0.0)
        .children(vec![
            view::icon(
                Key::indexed("cuprita-appearance-failure-icon", hash_of(key)),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Danger),
            text,
            button(retry, copy::RETRY, ButtonKind::Normal, true, cx),
        ]);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    node
}

/// A row's title with an optional line of detail under it.
fn titled(key: Key, title: &str, detail: Option<&str>, cx: &ViewCx<'_>) -> View {
    let mut node = view::col(key).grow();
    node = node.child(view::text(
        Key::indexed("cuprita-appearance-title", hash_of(key)),
        title,
        title_style(cx),
    ));
    if let Some(detail) = detail {
        node = node.child(view::text(
            Key::indexed("cuprita-appearance-detail", hash_of(key)),
            detail,
            detail_style(cx),
        ));
    }
    node
}

/// How wide the card's content is: the column's room less the card's inset.
fn card_content_width(cx: &ViewCx<'_>) -> f32 {
    let main = cx.size.0 - nav::width(nav::mode(cx.size.0));
    let column = (main - spacing::SM - size::WINDOW_MARGIN).min(control::CONTENT_COLUMN_MAX);
    (column - 2.0 * spacing::CARD_INSET).max(0.0)
}

/// How many columns the grid has and how wide a tile is, for a card
/// `content` px wide.
fn grid_columns(content: f32) -> (usize, f32) {
    let room = (content - 2.0 * GRID_GAP).max(0.0);
    for columns in (2..=COLUMNS).rev() {
        let gaps = GRID_GAP * (columns - 1) as f32;
        let tile = ((room - gaps) / columns as f32).floor();
        if tile >= MIN_TILE_WIDTH || columns == 2 {
            return (columns, tile.max(1.0));
        }
    }
    (2, 1.0)
}

/// The tiles in rows of `columns`, each `tile` wide.
fn grid(key: Key, tiles: Vec<View>, columns: usize) -> View {
    let mut rows: Vec<View> = Vec::new();
    let mut current: Vec<View> = Vec::new();
    for tile in tiles {
        current.push(tile);
        if current.len() == columns {
            let row = view::row(Key::indexed(
                "cuprita-appearance-grid-row",
                rows.len() as u64,
            ))
            .gap(GRID_GAP)
            .children(std::mem::take(&mut current));
            rows.push(row);
        }
    }
    if !current.is_empty() {
        rows.push(
            view::row(Key::indexed(
                "cuprita-appearance-grid-row",
                rows.len() as u64,
            ))
            .gap(GRID_GAP)
            .children(current),
        );
    }
    view::col(key)
        .gap(GRID_GAP)
        .padding(GRID_GAP)
        .children(rows)
}

/// An output of the board: its picture in a 16:9 tile with the accent ring
/// when it is the one being chosen for, and its name.
fn output_item(
    index: usize,
    name: &str,
    picture: Option<ImageHandle>,
    selected: bool,
    cx: &ViewCx<'_>,
) -> View {
    let round = radius::SM;
    let ring = 1.0 + border::FOCUS;
    let tile = (BOARD_TILE_WIDTH, thumbnail_height(BOARD_TILE_WIDTH));
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink: Ink::of(Role::ControlFill),
    }];
    let lit = cx.glide(
        output_key(index),
        0,
        if selected { 1.0 } else { 0.0 },
        Glide::linear(RING_GLIDE),
    );
    if lit > 0.0 {
        parts.push(DrawPart {
            shape: DrawShape::Edge {
                rect: Rect {
                    x: -ring,
                    y: -ring,
                    w: tile.0 + 2.0 * ring,
                    h: tile.1 + 2.0 * ring,
                },
                radius: round + ring,
                width: border::FOCUS,
            },
            ink: Ink::of(Role::Accent).alpha(lit),
        });
    }
    let mut node = view::draw(output_key(index), parts)
        .size(tile.0, tile.1)
        .radius(round)
        .ring_outside(ring)
        .interactive()
        .focusable();
    if let Some(handle) = picture {
        node = node.child(
            view::picture(Key::named("picture"), handle.id, handle.size, round)
                .size(tile.0, tile.1)
                .at_once()
                .absolute(0.0, 0.0),
        );
    }
    let label = if selected {
        text_style(
            cx.theme.type_scale.row_secondary,
            Role::TextHi,
            Weight::Semibold,
        )
    } else {
        text_style(
            cx.theme.type_scale.row_secondary,
            Role::TextLo,
            Weight::Regular,
        )
    };
    view::col(Key::indexed("cuprita-appearance-output-item", index as u64))
        .gap(BOARD_NAME_GAP)
        .child(node)
        .child(view::text(
            Key::indexed("cuprita-appearance-output-name", index as u64),
            name,
            label,
        ))
}

/// The outputs, side by side, each with the picture it shows.
fn board(page: &Page, cx: &ViewCx<'_>) -> View {
    let outputs = page.state.outputs();
    let current = page.current_output();
    let items: Vec<View> = outputs
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let picture = page
                .picture_of(name)
                .and_then(|file| page.grid.thumb_of(&file))
                .and_then(|thumb| match thumb {
                    ThumbState::Ready(handle) => Some(handle),
                    ThumbState::Loading | ThumbState::Failed => None,
                });
            output_item(index, name, picture, current.as_deref() == Some(name), cx)
        })
        .collect();
    let mut node = view::row(Key::named("cuprita-appearance-board"))
        .gap(spacing::MD)
        .padding(GRID_GAP)
        .children(items);
    node.style.flex_wrap = FlexWrap::Wrap;
    node
}

/// The grid's body for what the scan has made of the folder.
fn grid_body(page: &Page, cx: &ViewCx<'_>) -> View {
    let (columns, width) = grid_columns(card_content_width(cx));
    let tile = (width, thumbnail_height(width));
    let chosen = page
        .current_output()
        .and_then(|output| page.picture_of(&output));
    match page.grid.view() {
        Shown::Idle => line(
            Key::named("cuprita-appearance-no-folder"),
            false,
            copy::NO_FOLDER,
            cx,
        ),
        Shown::Listing => grid(
            Key::named("cuprita-appearance-grid"),
            (0..columns)
                .map(|index| {
                    thumbnail(
                        Key::indexed("cuprita-appearance-loading-tile", index as u64),
                        ThumbState::Loading,
                        false,
                        tile,
                        cx,
                    )
                })
                .collect(),
            columns,
        ),
        Shown::Failed(_) => failure_line(
            Key::named("cuprita-appearance-folder-failure"),
            copy::FOLDER_UNREADABLE,
            page.state
                .folder()
                .map(|f| f.to_string_lossy().into_owned())
                .as_deref(),
            grid_retry_key(),
            cx,
        ),
        Shown::Ready { entries, .. } if entries.iter().all(|e| e.slot == Slot::Failed) => line(
            Key::named("cuprita-appearance-empty-folder"),
            false,
            copy::EMPTY_FOLDER,
            cx,
        ),
        Shown::Ready { entries, truncated } => {
            // A file no decoder reads has no tile. The key keeps the entry's
            // own index so `pick_tile` finds the entry the tile stands for.
            let tiles = entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.slot != Slot::Failed)
                .map(|(index, entry)| {
                    thumbnail(
                        tile_key(index),
                        super::wallpaper::thumb(&entry.slot),
                        chosen.as_deref() == Some(entry.name.as_str())
                            && matches!(entry.slot, Slot::Ready(_)),
                        tile,
                        cx,
                    )
                })
                .collect();
            let mut node = view::col(Key::named("cuprita-appearance-grid-and-note")).child(grid(
                Key::named("cuprita-appearance-grid"),
                tiles,
                columns,
            ));
            if *truncated {
                node = node.child(line(
                    Key::named("cuprita-appearance-truncated"),
                    false,
                    &copy::first_pictures(super::wallpaper::MAX_TILES),
                    cx,
                ));
            }
            node
        }
    }
}

/// The folder's row: its name, and the path as a field.
fn folder_row(page: &Page, enabled: bool, cx: &ViewCx<'_>) -> View {
    let error = page.field.error.map(copy::folder_error);
    let mut field = text_field(
        folder_key(),
        FOLDER_FIELD,
        copy::FOLDER_PLACEHOLDER,
        error,
        enabled,
        cx,
    )
    .grow();
    field.style.max_size.width = LengthPercentageAuto::length(FOLDER_FIELD_MAX_WIDTH);
    field.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut title = view::text(
        Key::named("cuprita-appearance-folder-title"),
        copy::FOLDER,
        title_style(cx),
    );
    title.style.flex_shrink = 0.0;
    let mut row = plain_row(
        Key::named("cuprita-appearance-folder-row"),
        true,
        vec![title, field],
    );
    row.style.justify_content = JustifyContent::SPACE_BETWEEN;
    row.style.padding.top = LengthPercentage::length(spacing::XS);
    row.style.padding.bottom = LengthPercentage::length(spacing::XS);
    row
}

fn fit_row(page: &Page, cx: &ViewCx<'_>) -> View {
    let current = page
        .state
        .wallpaper()
        .and_then(Result::ok)
        .map_or(0, |wallpaper| {
            FITS.iter()
                .position(|mode| *mode == wallpaper.mode)
                .unwrap_or(0)
        });
    plain_row(
        Key::named("cuprita-appearance-fit-row"),
        true,
        vec![
            titled(
                Key::named("cuprita-appearance-fit-text"),
                copy::FIT,
                None,
                cx,
            ),
            segmented(fit_key(), &copy::FIT_OPTIONS, current, cx),
        ],
    )
}

fn wallpaper_section(page: &Page, cx: &ViewCx<'_>) -> View {
    let rows = match page.state.wallpaper() {
        None => vec![
            line(
                Key::named("cuprita-appearance-loading-wallpaper"),
                true,
                copy::READING_APPEARANCE,
                cx,
            ),
            folder_row(page, false, cx),
        ],
        Some(Err(failure)) => vec![failure_line(
            Key::named("cuprita-appearance-wallpaper-failure"),
            copy::appearance_failure(&failure),
            None,
            retry_key(),
            cx,
        )],
        Some(Ok(_)) => {
            let mut rows = Vec::new();
            if page.state.outputs().is_empty() {
                rows.push(line(
                    Key::named("cuprita-appearance-no-outputs"),
                    false,
                    copy::NO_OUTPUTS,
                    cx,
                ));
            } else {
                rows.push(board(page, cx));
            }
            rows.push(grid_body(page, cx));
            rows.push(fit_row(page, cx));
            rows.push(folder_row(page, true, cx));
            rows
        }
    };
    section(0, copy::WALLPAPER, rows, cx)
}

fn tint_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let appearance = page.state.appearance()?;
    let row = plain_row(
        Key::named("cuprita-appearance-tint-row"),
        false,
        vec![
            titled(
                Key::named("cuprita-appearance-tint-text"),
                copy::TINT_TITLE,
                Some(copy::TINT_DETAIL),
                cx,
            ),
            check_capsule(tint_key(), appearance.wallpaper_tint, true, cx),
        ],
    );
    Some(section(1, copy::COLOR, vec![row], cx))
}

fn text_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let appearance = page.state.appearance()?;
    let forced = page.state.forced();
    let current = SCALES
        .iter()
        .position(|scale| *scale == appearance.text_scale)
        .unwrap_or(1);
    let mut size_row = plain_row(
        Key::named("cuprita-appearance-scale-row"),
        false,
        vec![
            titled(
                Key::named("cuprita-appearance-scale-text"),
                copy::TEXT_SIZE,
                None,
                cx,
            ),
            segmented(scale_key(), &copy::TEXT_SIZE_OPTIONS, current, cx),
        ],
    );
    // At the window's narrowest the four sizes do not fit beside the label:
    // the control goes under it instead of leaving the card.
    size_row.style.flex_wrap = FlexWrap::Wrap;
    size_row.style.padding.top = LengthPercentage::length(spacing::XS);
    size_row.style.padding.bottom = LengthPercentage::length(spacing::XS);
    let motion_row = plain_row(
        Key::named("cuprita-appearance-motion-row"),
        true,
        vec![
            titled(
                Key::named("cuprita-appearance-motion-text"),
                copy::REDUCE_MOTION,
                forced.then_some(copy::MOTION_FORCED),
                cx,
            ),
            // The environment's setting is on and cannot be turned off here.
            check_capsule(
                motion_key(),
                forced || appearance.reduced_motion,
                !forced,
                cx,
            ),
        ],
    );
    Some(section(
        2,
        copy::TEXT_AND_MOTION,
        vec![size_row, motion_row],
        cx,
    ))
}

/// The page while nothing has been read: each card says so.
fn loading_page(page: &Page, cx: &ViewCx<'_>) -> Vec<View> {
    vec![
        wallpaper_section(page, cx),
        section(
            2,
            copy::TEXT_AND_MOTION,
            vec![line(
                Key::named("cuprita-appearance-loading-text"),
                true,
                copy::READING_APPEARANCE,
                cx,
            )],
            cx,
        ),
    ]
}

/// The page when the section cannot work: what it is, and a button to try
/// again.
fn error_page(failure: &super::Failure, cx: &ViewCx<'_>) -> Vec<View> {
    let (title, detail) = copy::appearance_page_failure(failure);
    vec![section(
        0,
        copy::APPEARANCE,
        vec![failure_line(
            Key::named("cuprita-appearance-error"),
            title,
            Some(detail),
            retry_key(),
            cx,
        )],
        cx,
    )]
}

/// The whole page for `page`.
pub fn page(page: &Page, cx: &ViewCx<'_>) -> View {
    let sections = if let Some(failure) = page.state.error() {
        error_page(failure, cx)
    } else if page.state.loading() {
        loading_page(page, cx)
    } else {
        let mut sections = vec![wallpaper_section(page, cx)];
        sections.extend(tint_section(page, cx));
        sections.extend(text_section(page, cx));
        sections
    };
    view::col(Key::named("cuprita-appearance"))
        .gap(spacing::CARD_GAP)
        .children(sections)
}
