//! The Apariencia page as the approved preview draws it: a card for the
//! wallpaper (the board of outputs, the grid of pictures, the fit, its
//! brightness and the folder), one for the screen's corners and others for the
//! shape, the text and motion and the scrolling.
//!
//! Built from the base controls only. The one thing that is not the
//! preview's: the folder is a field in its row, not a button that opens a
//! dialog (the preview's accepted call: the folder as a typed path).

use celestina_app::{
    controls::{
        check_capsule, segmented, slider, text_field, text_field_of, thumbnail, thumbnail_height,
        ImageHandle, SliderSpec, ThumbState,
    },
    Glide, Key, Rect, View, ViewCx,
};
use celestina_settings::{
    shell_file::BRIGHTNESS_MAX, AnimationSpeed, ContentChange, CornerRadius, EdgeHeight, Feel,
    ScrollEdgeMode, ShadeStrength,
};

use celestina_app_kit::grid::GridLayout;
use celestina_paint::{Color, Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use taffy::{FlexWrap, JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::{
    bounce_key, brightness_key, brightness_level, brightness_steps, content_change_key,
    corner_level, corner_radius_key, corners_fullscreen_key, density_key, edge_height_key,
    edge_key, fit_key, folder_key, grid_retry_key, height_level, level, motion_key, output_key,
    press_key, retry_key, roundness_key, scale_key, shade_key, shade_level, speed_key, tile_key,
    wallpaper::{Shown, Slot},
    Page, DENSITIES, FITS, FOLDER_FIELD, ROUNDNESSES, SCALES,
};
use crate::{
    cards::{control_row, failure_card, failure_row, line, plain_row, section, title_style},
    copy,
};

/// The wallpaper grid: 16:9 tiles that grow with the window to 260 px.
fn wallpapers(gap: f32) -> GridLayout {
    GridLayout {
        min_cell: 176.0,
        max_cell: 260.0,
        gap,
        aspect: 16.0 / 9.0,
    }
}

/// The board's tile: the preview's 132 px, 16:9. Token candidate: none names it.
const BOARD_TILE_WIDTH: f32 = 132.0;

/// The room the folder's field takes at most, px. Token candidate: none
/// names it.
const FOLDER_FIELD_MAX_WIDTH: f32 = 420.0;

/// The gap between a board tile and its name: the preview's 6 px. Token
/// candidate: none names it.
const BOARD_NAME_GAP: f32 = 6.0;

fn text_style(size: f32, role: Role, weight: Weight) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// The wallpaper grid's cell for a band `content` px wide, less the grid's
/// own padding: its columns and its (width, height).
fn grid_cells(content: f32, gap: f32) -> (usize, (f32, f32)) {
    let room = (content - 2.0 * gap).max(0.0);
    let wallpapers = wallpapers(gap);
    (wallpapers.columns(room), wallpapers.cell_size(room))
}

/// The tiles in rows of `columns`, each `tile` wide.
/// `gap` also pads the grid: at least the 3 px a tile's ring and hairline
/// draw outside its box.
fn grid(key: Key, tiles: Vec<View>, columns: usize, gap: f32) -> View {
    let mut rows: Vec<View> = Vec::new();
    let mut current: Vec<View> = Vec::new();
    for tile in tiles {
        current.push(tile);
        if current.len() == columns {
            let row = view::row(Key::indexed(
                "cuprita-appearance-grid-row",
                rows.len() as u64,
            ))
            .gap(gap)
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
            .gap(gap)
            .children(current),
        );
    }
    view::col(key).gap(gap).padding(gap).children(rows)
}

/// Black over a `tile` whose picture is shown at `percent` brightness.
fn shade_over(tile: (f32, f32), round: f32, percent: u8) -> View {
    let black = Ink {
        literal: Some(Color(0, 0, 0, 1.0)),
        ..Ink::of(Role::Canvas)
    };
    let alpha = 1.0 - f32::from(percent) / f32::from(BRIGHTNESS_MAX);
    view::draw(
        Key::named("shade"),
        vec![DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: black.alpha(alpha),
        }],
    )
    .size(tile.0, tile.1)
    .absolute(0.0, 0.0)
}

/// An output of the board: its picture in a 16:9 tile with the accent ring
/// when it is the one being chosen for, and its name.
fn output_item(
    index: usize,
    name: &str,
    picture: Option<ImageHandle>,
    brightness: u8,
    selected: bool,
    cx: &ViewCx<'_>,
) -> View {
    let round = cx.theme.metrics.radius.sm;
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
        Glide::linear(cx.theme.motion.fast_time()),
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
        if brightness < BRIGHTNESS_MAX {
            node = node.child(shade_over(tile, round, brightness));
        }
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
            let brightness = page.brightness_of(name);
            let selected = current.as_deref() == Some(name);
            output_item(index, name, picture, brightness, selected, cx)
        })
        .collect();
    let mut node = view::row(Key::named("cuprita-appearance-board"))
        .gap(cx.theme.spacing.md)
        .padding(cx.theme.spacing.sm)
        .children(items);
    node.style.flex_wrap = FlexWrap::Wrap;
    node
}

/// The grid's body for what the scan has made of the folder.
fn grid_body(page: &Page, cx: &ViewCx<'_>) -> View {
    let gap = cx.theme.spacing.sm;
    let (columns, tile) = grid_cells(crate::cards::content_width(cx.theme, cx.size.0), gap);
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
            gap,
        ),
        Shown::Failed(_) => failure_row(
            Key::named("cuprita-appearance-folder-failure"),
            copy::FOLDER_UNREADABLE,
            page.state
                .folder()
                .map(|f| f.to_string_lossy().into_owned())
                .as_deref(),
            (grid_retry_key(), copy::RETRY),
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
                gap,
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

/// The folder's row: its name, and the path as a field. While nothing has been
/// read (`enabled` off) it is the field's look alone: a text put in a real one
/// would go with the loading page.
fn folder_row(page: &Page, enabled: bool, cx: &ViewCx<'_>) -> View {
    let error = page.field.error.map(copy::folder_error);
    let placeholder = copy::FOLDER_PLACEHOLDER;
    let mut field = if enabled {
        text_field(folder_key(), FOLDER_FIELD, placeholder, error, true, cx)
    } else {
        let known = page.field.text.as_deref().unwrap_or_default();
        text_field_of(folder_key(), known, placeholder, error, false, cx)
    }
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
        cx,
    );
    row.style.justify_content = JustifyContent::SPACE_BETWEEN;
    row.style.padding.top = LengthPercentage::length(cx.theme.spacing.xs);
    row.style.padding.bottom = LengthPercentage::length(cx.theme.spacing.xs);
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
    control_row(
        Key::named("cuprita-appearance-fit-row"),
        true,
        copy::FIT,
        None,
        vec![segmented(fit_key(), &copy::FIT_OPTIONS, current, cx)],
        cx,
    )
}

/// The brightness of the picture of the output picked on the board; none
/// without an output.
fn brightness_row(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let percent = page.brightness_of(&page.current_output()?);
    Some(px_row(
        Key::named("cuprita-appearance-brightness-row"),
        true,
        copy::WALLPAPER_BRIGHTNESS,
        brightness_key(),
        brightness_level(percent),
        brightness_steps(),
        format!("{percent} %"),
        cx,
    ))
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
        Some(Err(failure)) => vec![failure_row(
            Key::named("cuprita-appearance-wallpaper-failure"),
            copy::appearance_failure(&failure),
            None,
            (retry_key(), copy::RETRY),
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
            rows.push(fit_row(page, cx));
            rows.extend(brightness_row(page, cx));
            rows.push(folder_row(page, true, cx));
            rows
        }
    };
    section(0, copy::WALLPAPER, rows, cx)
}

/// A label and its segmented control.
fn choice_row(
    key: Key,
    separated: bool,
    title: &str,
    control: Key,
    options: &[&str],
    current: usize,
    cx: &ViewCx<'_>,
) -> View {
    let control = segmented(control, options, current, cx);
    control_row(key, separated, title, None, vec![control], cx)
}

fn shape_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let appearance = page.state.appearance()?;
    let density = DENSITIES
        .iter()
        .position(|density| *density == appearance.density)
        .unwrap_or(1);
    let roundness = ROUNDNESSES
        .iter()
        .position(|roundness| *roundness == appearance.roundness)
        .unwrap_or(2);
    Some(section(
        1,
        copy::SHAPE_AND_SPACE,
        vec![
            choice_row(
                Key::named("cuprita-appearance-density-row"),
                false,
                copy::DENSITY,
                density_key(),
                &copy::DENSITY_OPTIONS,
                density,
                cx,
            ),
            choice_row(
                Key::named("cuprita-appearance-roundness-row"),
                true,
                copy::ROUNDNESS,
                roundness_key(),
                &copy::ROUNDNESS_OPTIONS,
                roundness,
                cx,
            ),
        ],
        cx,
    ))
}

fn text_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let appearance = page.state.appearance()?;
    let forced = page.state.forced();
    let current = SCALES
        .iter()
        .position(|scale| *scale == appearance.text_scale)
        .unwrap_or(1);
    let size_row = choice_row(
        Key::named("cuprita-appearance-scale-row"),
        false,
        copy::TEXT_SIZE,
        scale_key(),
        &copy::TEXT_SIZE_OPTIONS,
        current,
        cx,
    );
    // The environment's setting is on and cannot be turned off here.
    let motion = check_capsule(
        motion_key(),
        forced || appearance.reduced_motion,
        !forced,
        cx,
    );
    let motion_row = control_row(
        Key::named("cuprita-appearance-motion-row"),
        true,
        copy::REDUCE_MOTION,
        forced.then_some(copy::MOTION_FORCED),
        vec![motion],
        cx,
    );
    let speed = choice_row(
        Key::named("cuprita-appearance-speed-row"),
        true,
        copy::ANIMATION_SPEED,
        speed_key(),
        &copy::ANIMATION_SPEED_OPTIONS,
        position(AnimationSpeed::ALL, appearance.animation_speed),
        cx,
    );
    let change = choice_row(
        Key::named("cuprita-appearance-content-row"),
        true,
        copy::CONTENT_CHANGE,
        content_change_key(),
        &copy::CONTENT_CHANGE_OPTIONS,
        position(ContentChange::ALL, appearance.content_change),
        cx,
    );
    let press = choice_row(
        Key::named("cuprita-appearance-press-row"),
        true,
        copy::PRESS_RECOIL,
        press_key(),
        &copy::FEEL_OPTIONS,
        position(Feel::ALL, appearance.press),
        cx,
    );
    let bounce = choice_row(
        Key::named("cuprita-appearance-bounce-row"),
        true,
        copy::BOUNCE,
        bounce_key(),
        &copy::FEEL_OPTIONS,
        position(Feel::ALL, appearance.bounce),
        cx,
    );
    Some(section(
        2,
        copy::TEXT_AND_MOTION,
        vec![size_row, speed, change, press, bounce, motion_row],
        cx,
    ))
}

fn position<T: PartialEq>(all: &[T], chosen: T) -> usize {
    all.iter().position(|option| *option == chosen).unwrap_or(0)
}

/// A label, a slider from `min` in `step`s and the value it stands at.
#[allow(clippy::too_many_arguments)]
fn px_row(
    key: Key,
    separated: bool,
    title: &str,
    control: Key,
    at: u8,
    steps: u8,
    value: String,
    cx: &ViewCx<'_>,
) -> View {
    let spec = SliderSpec {
        level: at,
        max: steps,
        mark: None,
        glyph: None,
        muted: None,
    };
    let text = view::text(
        Key::indexed(
            "cuprita-appearance-slider-value",
            crate::cards::hash_of(key),
        ),
        &value,
        TextStyle {
            size: cx.theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: true,
            role: Role::TextLo,
        },
    );
    control_row(
        key,
        separated,
        title,
        None,
        vec![slider(control, &spec, true, cx), text],
        cx,
    )
}

fn scroll_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let appearance = page.state.appearance()?;
    let mut rows = vec![choice_row(
        Key::named("cuprita-appearance-edge-row"),
        false,
        copy::SCROLL_EDGE,
        edge_key(),
        &copy::SCROLL_EDGE_OPTIONS,
        position(ScrollEdgeMode::ALL, appearance.scroll_edge),
        cx,
    )];
    if appearance.scroll_edge != ScrollEdgeMode::None {
        rows.push(px_row(
            Key::named("cuprita-appearance-edge-height-row"),
            true,
            copy::SCROLL_EDGE_HEIGHT,
            edge_height_key(),
            height_level(appearance.scroll_edge_height),
            level(EdgeHeight::MAX, EdgeHeight::MIN, EdgeHeight::STEP),
            format!("{} px", appearance.scroll_edge_height.get()),
            cx,
        ));
    }
    if appearance.scroll_edge == ScrollEdgeMode::Shade {
        rows.push(px_row(
            Key::named("cuprita-appearance-shade-row"),
            true,
            copy::SCROLL_SHADE,
            shade_key(),
            shade_level(appearance.scroll_shade),
            level(ShadeStrength::MAX, ShadeStrength::MIN, ShadeStrength::STEP),
            format!("{} %", appearance.scroll_shade.get()),
            cx,
        ));
    }
    Some(section(3, copy::SCROLLING, rows, cx))
}

/// The screen's corners, one choice for every output.
fn screen_section(page: &Page, cx: &ViewCx<'_>) -> Option<View> {
    let corners = page.state.appearance()?.corners;
    let radius = corners.radius.get();
    let value = if radius == 0 {
        copy::CORNERS_STRAIGHT.to_owned()
    } else {
        format!("{radius} px")
    };
    let curve = px_row(
        Key::named("cuprita-appearance-corner-radius-row"),
        false,
        copy::CORNER_CURVE,
        corner_radius_key(),
        corner_level(corners.radius),
        level(CornerRadius::MAX, CornerRadius::MIN, CornerRadius::STEP),
        value,
        cx,
    );
    let switch = check_capsule(
        corners_fullscreen_key(),
        corners.over_fullscreen,
        radius > 0,
        cx,
    );
    let fullscreen = control_row(
        Key::named("cuprita-appearance-corners-fullscreen-row"),
        true,
        copy::CORNERS_FULLSCREEN,
        Some(copy::CORNERS_FULLSCREEN_DETAIL),
        vec![switch],
        cx,
    );
    Some(section(4, copy::SCREEN, vec![curve, fullscreen], cx))
}

/// The page while nothing has been read: each card says so.
fn loading_page(page: &Page, cx: &ViewCx<'_>) -> Vec<View> {
    vec![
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
        wallpaper_section(page, cx),
    ]
}

/// The page when the section cannot work: what it is, and a button to try
/// again.
fn error_page(failure: &super::Failure, cx: &ViewCx<'_>) -> Vec<View> {
    let (title, detail) = copy::appearance_page_failure(failure);
    vec![failure_card(
        title,
        detail,
        copy::APPEARANCE,
        (retry_key(), copy::RETRY),
        cx,
    )]
}

/// The whole page for `page`.
pub fn page(page: &Page, cx: &ViewCx<'_>) -> View {
    let mut shows_pictures = false;
    let sections = if let Some(failure) = page.state.error() {
        error_page(failure, cx)
    } else if page.state.loading() {
        loading_page(page, cx)
    } else {
        shows_pictures = matches!(page.state.wallpaper(), Some(Ok(_)));
        let mut sections: Vec<View> = shape_section(page, cx).into_iter().collect();
        sections.extend(text_section(page, cx));
        sections.extend(scroll_section(page, cx));
        sections.extend(screen_section(page, cx));
        // Last: its pictures follow the cards.
        sections.push(wallpaper_section(page, cx));
        sections
    };
    let cards = crate::cards::page(sections, cx);
    if !shows_pictures {
        return cards;
    }
    // The pictures take the room the window gives, not a card column's.
    let band = celestina_app::page::band(
        "cuprita-appearance-wallpapers",
        crate::cards::content_width(cx.theme, cx.size.0),
        grid_body(page, cx),
    );
    view::col(Key::named("cuprita-appearance-page"))
        .gap(control::SECTION_GAP)
        .child(cards)
        .child(band)
}
