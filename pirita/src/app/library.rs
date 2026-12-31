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
use pirita_core::{ListSection, ProgramId};
use pirita_io::library::ProgramRef;
pub use pirita_io::listing::{hidden_count, visible, why_empty, Empty, Filter, Scope};
use taffy::{FlexWrap, LengthPercentage};

use super::{
    covers::Covers,
    nav::Page,
    state::closable,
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

/// The words and buttons of an empty list. `install` adds "Instalar", which
/// only an environment offers.
pub fn empty_state(
    cx: &ViewCx<'_>,
    prefix: &'static str,
    empty: Empty,
    install: bool,
    can_add: bool,
) -> View {
    let actions = |children: Vec<View>| {
        view::row(Key::named("pirita-library-empty-actions"))
            .gap(cx.theme.spacing.sm)
            .children(children)
    };
    let button = |key, glyph, words: &str, kind, enabled| {
        button_with_icon(key, glyph, words, kind, enabled, cx)
    };
    let (icon, phrase, explanation, action) = match empty {
        Empty::Library => (
            "gamepad-2",
            copy::EMPTY_TITLE,
            Some(copy::EMPTY_LEAD),
            Some(actions(vec![
                button(
                    import_key(),
                    "archive-extract",
                    copy::IMPORT_BOTTLES,
                    ButtonKind::Normal,
                    true,
                ),
                button(
                    empty_add_key(),
                    "plus",
                    copy::ADD_PROGRAM,
                    ButtonKind::Main,
                    true,
                ),
            ])),
        ),
        Empty::Scope => {
            let mut buttons = vec![button(
                empty_add_key(),
                "plus",
                copy::ADD_PROGRAM,
                ButtonKind::Normal,
                can_add,
            )];
            if install {
                buttons.push(button(
                    empty_install_key(),
                    "package",
                    copy::INSTALL,
                    ButtonKind::Normal,
                    can_add,
                ));
            }
            (
                "gamepad-2",
                copy::NO_PROGRAMS_TITLE,
                Some(if install {
                    copy::NO_PROGRAMS_LEAD
                } else {
                    copy::NO_LOOSE_LEAD
                }),
                Some(actions(buttons)),
            )
        }
        Empty::Hidden(count) => (
            "eye-off",
            copy::ALL_HIDDEN_TITLE,
            Some(copy::ALL_HIDDEN_LEAD),
            Some(actions(vec![button(
                show_hidden_key(),
                "eye",
                &copy::show_hidden(count),
                ButtonKind::Normal,
                true,
            )])),
        ),
        Empty::NoMatch => ("gamepad-2", copy::NO_MATCHES, None, None),
    };
    let spec = State {
        icon,
        busy: false,
        phrase,
        explanation,
        action,
    };
    state(prefix, spec, cx)
}

pub fn show_hidden_key() -> Key {
    Key::named("pirita-show-hidden")
}

pub fn empty_install_key() -> Key {
    Key::named("pirita-empty-install")
}

pub fn tile_key(index: usize) -> Key {
    Key::indexed("pirita-tile", index as u64)
}

pub fn tile_play_key(index: usize) -> Key {
    Key::indexed("pirita-tile-play", index as u64)
}

/// The tile's "Cerrar el juego", a key apart from "Jugar"'s.
pub fn tile_close_key(index: usize) -> Key {
    Key::indexed("pirita-tile-close", index as u64)
}

/// The program whose tile's close button `key` is.
pub fn close_of(key: Key, shown: &[ProgramId]) -> Option<ProgramId> {
    let at = (0..shown.len()).find(|index| tile_close_key(*index) == key)?;
    shown.get(at).cloned()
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

/// The filters a list of `scope` offers, with their labels: an
/// environment's page only tells apart its hidden programs, and offers
/// nothing while it has none.
pub fn filter_options(scope: &Scope, hidden: usize) -> Vec<(Filter, String)> {
    let mut options = match scope {
        Scope::Bottle(_) if hidden == 0 => Vec::new(),
        Scope::Bottle(_) => vec![(Filter::All, copy::FILTER_ALL.to_owned())],
        Scope::Everything | Scope::Loose => vec![
            (Filter::All, copy::FILTER_ALL.to_owned()),
            (Filter::Recent, copy::FILTER_RECENT.to_owned()),
            (Filter::MostPlayed, copy::FILTER_MOST_PLAYED.to_owned()),
        ],
    };
    if hidden > 0 {
        options.push((Filter::Hidden, copy::hidden_filter(hidden)));
    }
    options
}

/// The filter's control: segments, or the menu button where the bar is narrow.
pub fn filter_control(
    cx: &ViewCx<'_>,
    options: &[(Filter, String)],
    filter: Filter,
    segments: bool,
) -> View {
    if segments {
        let labels: Vec<&str> = options.iter().map(|(_, label)| label.as_str()).collect();
        let selected = options.iter().position(|(f, _)| *f == filter);
        segmented(filter_key(), &labels, selected.unwrap_or(0), cx)
    } else {
        tool_button(
            filter_menu_key(),
            "view-sort-descending",
            Label::new(copy::FILTER),
            true,
            true,
            cx,
        )
    }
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
    data: &GridData<'_>,
    cover_size: (f32, f32),
) -> View {
    let GridData {
        activity,
        now,
        covers,
        section,
        ..
    } = *data;
    let key = tile_key(index);
    let card = card_state(activity, &program.program.id, now);
    let lit = cx.lit(key);
    let play = cx.lit(tile_play_key(index));
    let mut cover = ui::dimmed(
        ui::cover(
            Key::indexed("pirita-tile-cover", index as u64),
            cover_size,
            cx.theme.metrics.radius.md,
            cx.scale,
            covers.of(program.program, cover_size, cx.scale),
        ),
        program.program.hidden_in.contains(&section),
    );
    let native = program.program.native.then_some(Badge::Linux);
    if let Some(state) = card.badge.or(native) {
        cover = cover.child(badge(index, state, cx));
    }
    let starting = card.badge == Some(Badge::Starting);
    let running = closable(activity, &program.program.id);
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
    let close = cx.lit(tile_close_key(index));
    let shown = starting
        || [lit, play, close]
            .iter()
            .any(|state| state.hovered || state.focused);
    if shown && running {
        cover = cover.child(
            ui::close_button(tile_close_key(index), PLAY_SIZE, icon::SM, cx).absolute(
                (cover_size.0 - PLAY_SIZE) / 2.0,
                (cover_size.1 - PLAY_SIZE) / 2.0,
            ),
        );
    } else if shown {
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
    /// Whose hidden tiles are dimmed.
    pub section: ListSection,
    /// What to say when `shown` is empty.
    pub empty: Empty,
    /// Programs can be added: there is a data folder.
    pub can_add: bool,
}

/// The grid, or the empty plate.
pub fn grid(cx: &ViewCx<'_>, data: &GridData<'_>) -> View {
    if data.shown.is_empty() {
        let box_key = Key::named("pirita-library-empty-box");
        return view::col(box_key)
            .size(ui::content_width(cx), data.viewport_height)
            .child(empty_state(
                cx,
                "pirita-library-empty",
                data.empty,
                false,
                data.can_add,
            ));
    }
    let content = ui::content_width(cx);
    let cover_size = GRID.cell_size(content);
    let tiles: Vec<View> = data
        .shown
        .iter()
        .enumerate()
        .map(|(index, program)| {
            let tile = tile(cx, index, program, data, cover_size);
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
pub fn bar_controls(
    cx: &ViewCx<'_>,
    options: &[(Filter, String)],
    filter: Filter,
    with_filter: bool,
) -> Vec<View> {
    let mut controls = vec![filter_control(cx, options, filter, with_filter)];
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
