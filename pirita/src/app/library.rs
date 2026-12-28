//! The library: what the grid lists for a scope, filter and search, and the
//! tiles (cover, badge, hover Jugar) and the bar over them.

use celestina_app::{
    controls::{button_with_icon, segmented, tool_button, ButtonKind, Label},
    scroll_area, ScrollState, ViewCx,
};
use celestina_app_kit::grid::GridLayout;
use celestina_app_pieces::{state, State};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, icon};
use celestina_ui::{view, FieldId, Key, View};
use pirita_core::ProgramId;
use pirita_io::library::{Library, ProgramRef};
use taffy::{FlexWrap, LengthPercentage};

use super::{
    covers::Covers,
    nav::Page,
    state::{card_state, Activity, Badge},
    ui,
};
use crate::copy;

/// The library's cells: a cover 2:3 between 160 and 220 px, the tile's name
/// line below it. Token candidate.
pub const GRID: GridLayout = GridLayout {
    min_cell: 160.0,
    max_cell: 220.0,
    gap: 12.0,
    aspect: 2.0 / 3.0,
};
/// The gap between the grid's rows. Token candidate.
const ROW_GAP: f32 = 16.0;
/// The room a tile's hover fill has around its cover and words: it reaches
/// into the gaps and the page's margins, so the covers stay on the title's line.
const TILE_PAD: f32 = GRID.gap / 2.0;
/// The round Jugar button over a hovered cover. Token candidate.
const PLAY_SIZE: f32 = 48.0;
/// The tile's corner. Token candidate.
const TILE_RADIUS: f32 = 14.0;
/// The badge's height. Token candidate.
const BADGE_HEIGHT: f32 = 24.0;
/// The glyph in a badge. Token candidate.
const BADGE_ICON: f32 = 14.0;
/// The narrowest content area (window minus side list) whose bar holds the
/// filter beside the search field at text scale 1; below it the filter leaves
/// the bar.
pub const FILTER_MIN_AREA: f32 = 800.0;

pub const SEARCH_FIELD: FieldId = FieldId(0x5049_5202);

/// What the segmented control over the grid picks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Recent,
    MostPlayed,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::All, Filter::Recent, Filter::MostPlayed];

    pub fn index(self) -> usize {
        Filter::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    pub fn at(index: usize) -> Filter {
        Filter::ALL.get(index).copied().unwrap_or_default()
    }
}

/// Which programs a grid draws before filtering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Loose,
}

/// The programs of `scope` that pass `filter` and `query`, in the order the grid shows.
pub fn visible<'a>(
    library: &'a Library,
    scope: &Scope,
    activity: &Activity,
    filter: Filter,
    query: &str,
) -> Vec<ProgramRef<'a>> {
    let query = query.trim().to_lowercase();
    let mut found: Vec<ProgramRef<'a>> = match scope {
        Scope::Everything => library.programs(),
        Scope::Loose => library.loose_programs(),
    }
    .into_iter()
    .filter(|p| query.is_empty() || p.program.name.to_lowercase().contains(&query))
    .collect();
    match filter {
        Filter::All => found.sort_by_key(|p| p.program.name.to_lowercase()),
        Filter::Recent => {
            found.retain(|p| activity.totals_of(&p.program.id).last_unix.is_some());
            found.sort_by_key(|p| std::cmp::Reverse(activity.totals_of(&p.program.id).last_unix));
        }
        Filter::MostPlayed => {
            found.retain(|p| activity.totals_of(&p.program.id).total_secs > 0);
            found.sort_by_key(|p| std::cmp::Reverse(activity.totals_of(&p.program.id).total_secs));
        }
    }
    found
}

pub fn tile_key(index: usize) -> Key {
    Key::indexed("pirita-tile", index as u64)
}

pub fn tile_play_key(index: usize) -> Key {
    Key::indexed("pirita-tile-play", index as u64)
}

pub fn grid_key() -> Key {
    Key::named("pirita-grid")
}

pub fn filter_key() -> Key {
    Key::named("pirita-filter")
}

pub fn filter_menu_key() -> Key {
    Key::named("pirita-filter-menu")
}

/// The filters the narrow bar's menu offers, in order, with their labels.
pub fn filter_options() -> Vec<(Filter, &'static str)> {
    vec![
        (Filter::All, copy::FILTER_ALL),
        (Filter::Recent, copy::FILTER_RECENT),
        (Filter::MostPlayed, copy::FILTER_MOST_PLAYED),
    ]
}

pub fn search_key() -> Key {
    Key::named("pirita-search")
}

pub fn add_key() -> Key {
    Key::named("pirita-add")
}

pub fn console_key() -> Key {
    Key::named("pirita-console")
}

pub fn import_key() -> Key {
    Key::named("pirita-import")
}

pub fn empty_add_key() -> Key {
    Key::named("pirita-empty-add")
}

/// What a click on `key` asks of the grid's tiles: the tile's program and whether it was Jugar.
pub fn tile_of(key: Key, shown: &[ProgramId]) -> Option<(ProgramId, bool)> {
    shown.iter().enumerate().find_map(|(index, id)| {
        if tile_key(index) == key {
            Some((id.clone(), false))
        } else if tile_play_key(index) == key {
            Some((id.clone(), true))
        } else {
            None
        }
    })
}

fn badge(index: usize, badge: Badge, cx: &ViewCx<'_>) -> View {
    let (glyph, words, tint) = match badge {
        Badge::Starting => ("circle", copy::STARTING, Role::TextHi),
        Badge::Paused => ("media-pause", copy::PAUSED, Role::TextHi),
        Badge::Running => ("circle", copy::PLAYING, Role::Success),
        Badge::Failed => ("circle-alert", copy::NOT_STARTED, Role::Warning),
        Badge::Linux => ("terminal", copy::LINUX_BADGE, Role::TextHi),
    };
    ui::middle(
        view::row(Key::indexed("pirita-tile-badge", index as u64))
            .height(BADGE_HEIGHT)
            .radius(BADGE_HEIGHT / 2.0)
            .fill(Role::GlassTint)
            .padding_xy(cx.theme.spacing.sm, 0.0)
            .gap(cx.theme.spacing.xs)
            .absolute(cx.theme.spacing.sm, cx.theme.spacing.sm)
            .child(
                view::icon(
                    Key::indexed("pirita-tile-badge-icon", index as u64),
                    glyph,
                    BADGE_ICON,
                )
                .tint(tint),
            )
            .child(ui::text(
                Key::indexed("pirita-tile-badge-text", index as u64),
                words,
                cx.theme.type_scale.caption,
                Weight::Regular,
                Role::TextHi,
            )),
    )
}

fn tile(
    cx: &ViewCx<'_>,
    index: usize,
    program: &ProgramRef<'_>,
    activity: &Activity,
    now: u64,
    covers: &Covers,
    cover_size: (f32, f32),
) -> View {
    let key = tile_key(index);
    let card = card_state(activity, &program.program.id, now);
    let lit = cx.lit(key);
    let play = cx.lit(tile_play_key(index));
    let mut cover = ui::cover(
        Key::indexed("pirita-tile-cover", index as u64),
        cover_size,
        cx.theme.metrics.radius.md,
        cx.scale,
        covers.of(program.program, cover_size, cx.scale),
    );
    let native = program.program.native.then_some(Badge::Linux);
    if let Some(state) = card.badge.or(native) {
        cover = cover.child(badge(index, state, cx));
    }
    let starting = card.badge == Some(Badge::Starting);
    if starting {
        cover = cover.child(
            view::col(Key::indexed("pirita-tile-opening", index as u64))
                .size(cover_size.0, cover_size.1)
                .radius(cx.theme.metrics.radius.md)
                .stroke(Role::Accent)
                .stroke_width(border::FOCUS)
                .absolute(0.0, 0.0),
        );
    }
    // While it opens the button stays, turning, and cancels.
    if starting || lit.hovered || lit.focused || play.hovered || play.focused {
        let mut button = ui::centred(
            view::col(tile_play_key(index))
                .size(PLAY_SIZE, PLAY_SIZE)
                .radius(PLAY_SIZE / 2.0)
                .fill(Role::TextHi)
                .ring_outside(border::FOCUS)
                .absolute(
                    (cover_size.0 - PLAY_SIZE) / 2.0,
                    (cover_size.1 - PLAY_SIZE) / 2.0,
                )
                .label(if starting { copy::CANCEL } else { copy::PLAY })
                .interactive()
                .focusable(),
        )
        .child(if starting {
            pirita_console::ui::busy_ring(
                Key::indexed("pirita-tile-opening-ring", index as u64),
                cx,
                icon::SM,
                border::FOCUS,
                Role::Canvas,
            )
        } else {
            view::icon(
                Key::indexed("pirita-tile-play-icon", index as u64),
                "media-play-fill",
                icon::SM,
            )
            .tint(Role::Canvas)
        });
        button.style.align_items = taffy::AlignItems::CENTER;
        cover = cover.child(button);
    }
    let scale = &cx.theme.type_scale;
    view::col(key)
        .width(cover_size.0 + 2.0 * TILE_PAD)
        .padding(TILE_PAD)
        .gap(cx.theme.spacing.xs)
        .radius(TILE_RADIUS)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(cover)
        .child(
            ui::text(
                Key::indexed("pirita-tile-name", index as u64),
                &program.program.name,
                scale.body,
                Weight::Regular,
                Role::TextHi,
            )
            .elide(),
        )
        .child(ui::text(
            Key::indexed("pirita-tile-sub", index as u64),
            &card.subtitle,
            scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ))
}

/// What the grid draws.
pub struct GridData<'a> {
    pub shown: &'a [ProgramRef<'a>],
    pub activity: &'a Activity,
    pub now: u64,
    pub scroll: &'a ScrollState,
    pub viewport_height: f32,
    pub covers: &'a Covers,
    /// The library has no programs at all (as opposed to none matching).
    pub nothing: bool,
}

/// The grid, or the empty plate.
pub fn grid(cx: &ViewCx<'_>, data: &GridData<'_>) -> View {
    if data.shown.is_empty() {
        let actions = data.nothing.then(|| {
            view::row(Key::named("pirita-library-empty-actions"))
                .gap(cx.theme.spacing.sm)
                .child(button_with_icon(
                    import_key(),
                    "archive-extract",
                    copy::IMPORT_BOTTLES,
                    ButtonKind::Normal,
                    true,
                    cx,
                ))
                .child(button_with_icon(
                    empty_add_key(),
                    "plus",
                    copy::ADD_PROGRAM,
                    ButtonKind::Main,
                    true,
                    cx,
                ))
        });
        let spec = State {
            icon: "gamepad-2",
            busy: false,
            phrase: if data.nothing {
                copy::EMPTY_TITLE
            } else {
                copy::NO_MATCHES
            },
            explanation: data.nothing.then_some(copy::EMPTY_LEAD),
            action: actions,
        };
        let box_key = Key::named("pirita-library-empty-box");
        return view::col(box_key)
            .size(ui::content_width(cx), data.viewport_height)
            .child(state("pirita-library-empty", spec, cx));
    }
    let content = ui::content_width(cx);
    let cover_size = GRID.cell_size(content);
    let tiles: Vec<View> = data
        .shown
        .iter()
        .enumerate()
        .map(|(index, program)| {
            let tile = tile(
                cx,
                index,
                program,
                data.activity,
                data.now,
                data.covers,
                cover_size,
            );
            ui::context(ui::menu_key("tile", index), tile)
        })
        .collect();
    // The tiles' padding and focus ring hang outside the page's content.
    let out = TILE_PAD + border::FOCUS;
    let top = (cx.theme.spacing.sm - TILE_PAD).max(border::FOCUS);
    let mut wrap = view::row(grid_key())
        .padding_sides(top, border::FOCUS, top)
        .children(tiles);
    wrap.style.flex_wrap = FlexWrap::Wrap;
    wrap.style.gap = taffy::Size {
        width: LengthPercentage::length(GRID.gap - 2.0 * TILE_PAD),
        height: LengthPercentage::length(ROW_GAP - 2.0 * TILE_PAD),
    };
    let mut area = scroll_area(
        ui::page_scroll_key(),
        data.scroll,
        data.viewport_height,
        celestina_app::page::band("pirita-library", content + 2.0 * out, wrap),
    )
    .width(content + 2.0 * out);
    area.style.margin.left = taffy::LengthPercentageAuto::length(-out);
    area
}

/// The library's bar: the filter, the search field and the two icon buttons.
pub fn bar_controls(cx: &ViewCx<'_>, filter: Filter, with_filter: bool) -> Vec<View> {
    let mut controls = Vec::new();
    if with_filter {
        controls.push(segmented(
            filter_key(),
            &[
                copy::FILTER_ALL,
                copy::FILTER_RECENT,
                copy::FILTER_MOST_PLAYED,
            ],
            filter.index(),
            cx,
        ));
    }
    if !with_filter {
        controls.push(tool_button(
            filter_menu_key(),
            "view-sort-descending",
            Label::new(copy::FILTER),
            true,
            true,
            cx,
        ));
    }
    controls.push(tool_button(
        add_key(),
        "plus",
        Label::new(copy::ADD_PROGRAM),
        true,
        true,
        cx,
    ));
    controls.push(tool_button(
        console_key(),
        "gamepad-2",
        Label::new(copy::CONSOLE_MODE),
        true,
        true,
        cx,
    ));
    controls
}

/// Whether `page` is drawn by the grid.
pub fn is_grid(page: &Page) -> bool {
    matches!(page, Page::Library | Page::Loose)
}
