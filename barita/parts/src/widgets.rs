//! Shared pieces of the pages: the page area, text styles, rows, chips, hints, blank boards, scrolling and tables.

use std::{
    cell::Cell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use celestina_app::{
    controls::{card, section_label},
    list::{list, ListOutcome, ListState, Rows},
    scroll_area,
    table::{self, Align, Column, HeadKeys, Sort},
    ScrollState, TickCx, UiEvent, ViewCx,
};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{icon, radius, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

/// The height of a section label row. Token candidate: none names it.
pub const LABEL_HEIGHT: f32 = 28.0;
/// The room between two blocks of a scrolling page.
pub const BLOCK_GAP: f32 = spacing::SM;
/// The window's height before the first frame says its own.
pub const FIRST_VIEWPORT: f32 = 400.0;
/// The room a row's leading word (a port number) takes.
const BADGE_WIDTH: f32 = 56.0;
/// A row of two lines.
pub const TALL_ROW: f32 = size::ROW_HEIGHT_LG;
/// A table row and its title row.
pub const TABLE_ROW: f32 = size::CONTROL_HEIGHT_SM;
/// The line a note or a hint takes at most (two lines of the caption).
const NOTE_LINES: f32 = 2.0;
/// How wide a glyph is as a share of its type size, to guess where a text wraps.
pub const GLYPH_SHARE: f32 = 0.58;

/// The tone of a row's leading icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// Something to look at (amber).
    Warn,
    /// In use now (blue).
    Live,
    /// Dimmed: a row about nobody in particular (a port of the system).
    Muted,
}

impl Tone {
    fn role(self) -> Role {
        match self {
            Tone::Plain => Role::TextLo,
            Tone::Warn => Role::Warning,
            Tone::Live => Role::AccentLink,
            Tone::Muted => Role::TextFaint,
        }
    }
}

pub fn style(size: f32, weight: Weight, tabular: bool, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular,
        role,
    }
}

/// The room of a page beside the side list: the window less the list, the bar and the margin.
pub fn page_area(window: (f32, f32)) -> (f32, f32) {
    let width = window.0
        - celestina_app::nav::width(celestina_app::nav::mode(window.0))
        - spacing::SM
        - size::WINDOW_MARGIN;
    let height = window.1 - spacing::TOP_BAR_HEIGHT - size::WINDOW_MARGIN;
    (width.max(0.0), height.max(0.0))
}

/// A column page's measure: the content column's widest.
pub fn column_width(width: f32) -> f32 {
    width.min(celestina_tokens::generated::control::CONTENT_COLUMN_MAX)
}

/// A stable id for an item, to key its row.
pub fn id_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The key of the row `id` that [`line`] builds under `prefix`.
pub fn row_key(prefix: &'static str, id: u64) -> Key {
    part(prefix, id, 0)
}

fn part(prefix: &'static str, id: u64, n: u64) -> Key {
    Key::indexed(prefix, id.wrapping_mul(16).wrapping_add(n))
}

/// What a row of a card says.
pub struct Line {
    pub id: u64,
    pub icon: &'static str,
    /// A word in the icon's place (a port number).
    pub badge: Option<String>,
    pub tone: Tone,
    pub title: String,
    pub sub: Option<String>,
    /// Views after the text, from the left; `trail` px wide together.
    pub trailing: Vec<View>,
    pub trail: f32,
    /// A click on it means something (a pointer plate and a focus ring).
    pub interactive: bool,
    pub selected: bool,
}

/// The row of a card `width` wide: the leading icon, one or two lines, what trails.
pub fn line(prefix: &'static str, spec: Line, width: f32, theme: &Theme) -> View {
    let id = spec.id;
    let tall = spec.sub.is_some();
    let height = if tall { TALL_ROW } else { spacing::ROW_HEIGHT };
    let lead_width = if spec.badge.is_some() {
        BADGE_WIDTH
    } else {
        icon::MD
    };
    let room = (width - 3.0 * spacing::MD - lead_width - spec.trail - 2.0 * spacing::SM).max(0.0);
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        if spec.tone == Tone::Muted {
            Role::TextFaint
        } else {
            Role::TextHi
        },
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let mut labels = view::col(part(prefix, id, 1)).width(room).clip();
    labels.style.justify_content = JustifyContent::CENTER;
    labels = labels.child(view::text(
        part(prefix, id, 2),
        &table::cut_to_width(&spec.title, first.size, room),
        first,
    ));
    if let Some(sub) = &spec.sub {
        labels = labels.child(view::text(
            part(prefix, id, 3),
            &table::cut_to_width(sub, second.size, room),
            second,
        ));
    }
    let lead = match &spec.badge {
        Some(word) => {
            let mut lead = view::row(part(prefix, id, 4))
                .width(BADGE_WIDTH)
                .child(view::text(
                    part(prefix, id, 6),
                    word,
                    style(
                        theme.type_scale.title,
                        Weight::Semibold,
                        true,
                        spec.tone.role(),
                    ),
                ));
            lead.style.justify_content = JustifyContent::CENTER;
            lead
        }
        None => view::icon(part(prefix, id, 4), spec.icon, icon::MD).tint(spec.tone.role()),
    };
    let mut spacer = view::row(part(prefix, id, 5)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut node = view::row(part(prefix, id, 0))
        .width(width)
        .height(height)
        .radius(theme.radius_md)
        .gap(spacing::MD)
        .clip()
        .child(lead)
        .child(labels)
        .child(spacer)
        .children(spec.trailing);
    node.style.align_items = AlignItems::CENTER;
    node.style.padding.left = LengthPercentage::length(spacing::MD);
    node.style.padding.right = LengthPercentage::length(spacing::MD);
    if spec.interactive {
        node = node.plate(Plate::Row).interactive().focusable();
    }
    if spec.selected {
        node = node.fill(Role::SurfaceSelected);
    }
    node
}

/// The pill with a short word.
pub fn chip(key: Key, text_key: Key, text: &str, role: Role, theme: &Theme) -> View {
    tinted_chip(key, text_key, text, role, Role::TextHi, theme)
}

/// A pill whose ink says what its word is about.
pub fn tinted_chip(
    key: Key,
    text_key: Key,
    text: &str,
    fill: Role,
    ink: Role,
    theme: &Theme,
) -> View {
    let ink = style(theme.type_scale.caption, Weight::Regular, false, ink);
    let mut chip = view::row(key)
        .radius(radius::PILL)
        .fill(fill)
        .child(view::text(text_key, text, ink));
    chip.style.align_items = AlignItems::CENTER;
    chip.style.padding.left = LengthPercentage::length(spacing::SM);
    chip.style.padding.right = LengthPercentage::length(spacing::SM);
    chip.style.padding.top = LengthPercentage::length(2.0);
    chip.style.padding.bottom = LengthPercentage::length(2.0);
    chip
}

/// The width a chip with `text` takes.
pub fn chip_width(text: &str, theme: &Theme) -> f32 {
    text.chars().count() as f32 * theme.type_scale.caption * GLYPH_SHARE + 2.0 * spacing::SM
}

/// How tall a wrapped note of `text` is in `width` px.
pub fn note_height(text: &str, width: f32, theme: &Theme) -> f32 {
    let line = theme.type_scale.caption * 1.45;
    let room = (width - icon::SM - spacing::SM).max(1.0);
    let chars = text.chars().count() as f32 * theme.type_scale.caption * GLYPH_SHARE;
    (chars / room).ceil().clamp(1.0, NOTE_LINES + 1.0) * line
}

/// A note with its icon, wrapped in `width`: the preview's `.hint` and `.status`.
pub fn hint(key: Key, icon_name: &'static str, text: &str, width: f32, theme: &Theme) -> View {
    let room = (width - icon::SM - spacing::SM).max(1.0);
    let mut row = view::row(key)
        .width(width)
        .height(note_height(text, width, theme))
        .gap(spacing::SM)
        .child(
            view::icon(
                Key::indexed("barita-hint-icon", key_seed(key)),
                icon_name,
                icon::SM,
            )
            .tint(Role::TextFaint),
        )
        .child(
            view::text(
                Key::indexed("barita-hint-text", key_seed(key)),
                text,
                style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .max_width(room),
        );
    row.style.align_items = AlignItems::FLEX_START;
    row.style.padding.left = LengthPercentage::length(spacing::LG);
    row
}

fn key_seed(key: Key) -> u64 {
    id_of(&format!("{key:?}"))
}

/// A section label with its room reserved.
pub fn label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    section_label(key, text, cx).height(LABEL_HEIGHT)
}

/// A card of `rows` rows of `row_height`: what it takes in a scrolling page.
pub fn card_height(rows: usize, row_height: f32) -> f32 {
    rows as f32 * row_height + 2.0 * spacing::CARD_INSET
}

/// A card `width` wide around `rows`.
pub fn plate(key: Key, rows: Vec<View>, width: f32, cx: &ViewCx<'_>) -> View {
    card(key, rows, cx).width(width)
}

/// A board that says one thing: an emblem, a title, a text and what follows (the preview's `.blank`).
pub fn blank(
    prefix: &'static str,
    emblem: &'static str,
    title: &str,
    text: &str,
    extras: Vec<View>,
    area: (f32, f32),
    theme: &Theme,
) -> View {
    let k = |n: u64| Key::indexed(prefix, n);
    let mut emblem_box = view::row(k(1))
        .size(size::GLYPH_TILE_LG, size::GLYPH_TILE_LG)
        .radius(theme.radius_lg)
        .fill(Role::ControlFill)
        .child(view::icon(k(2), emblem, icon::LG).tint(Role::TextLo));
    emblem_box.style.align_items = AlignItems::CENTER;
    emblem_box.style.justify_content = JustifyContent::CENTER;
    let room = (area.0 - 2.0 * spacing::XXL).clamp(120.0, 440.0);
    let mut col = view::col(k(3))
        .width(room)
        .gap(spacing::MD)
        .child(emblem_box)
        .child(
            view::text(
                k(4),
                title,
                style(
                    theme.type_scale.title,
                    Weight::Semibold,
                    false,
                    Role::TextHi,
                ),
            )
            .max_width(room),
        )
        .child(
            view::text(
                k(5),
                text,
                style(theme.type_scale.body, Weight::Regular, false, Role::TextLo),
            )
            .max_width(room),
        )
        .children(extras);
    col.style.align_items = AlignItems::CENTER;
    let mut page = view::col(k(6)).size(area.0, area.1).child(col);
    page.style.align_items = AlignItems::CENTER;
    page.style.justify_content = JustifyContent::CENTER;
    page
}

/// A page that scrolls: its state, and the sizes the last frame saw.
#[derive(Debug, Default)]
pub struct Scroller {
    state: ScrollState,
    content: Cell<f32>,
    viewport: Cell<f32>,
}

impl Scroller {
    /// `content` in a scroll area `viewport` tall.
    pub fn view(&self, key: Key, content: View, content_height: f32, viewport: f32) -> View {
        self.content.set(content_height);
        self.viewport.set(viewport);
        scroll_area(key, &self.state, viewport, content)
    }

    /// The wheel; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent) -> bool {
        if let UiEvent::Scroll(_, _, dy) = ev {
            self.state
                .set_extent(self.content.get(), self.viewport.get());
            self.state.wheel(*dy);
            return true;
        }
        false
    }

    pub fn tick(&mut self, key: Key, cx: &mut TickCx<'_>) {
        self.state.follow(key, cx);
    }

    /// Brings the span from `top` to `bottom` of the content into view, moving the least; only
    /// after [`Scroller::tick`] measured the area.
    pub fn show(&mut self, top: f32, bottom: f32) {
        self.state.scroll_to_show(top, bottom);
    }
}

/// What a table's event did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridEvent {
    /// Not the table's.
    No,
    /// The table took it and changed.
    Changed,
    /// The cursor moved to this row.
    Cursor(usize),
}

/// The list of a table with its columns, sort and keys.
#[derive(Debug)]
pub struct Grid {
    pub list: ListState,
    pub sort: Option<Sort>,
    viewport: Cell<f32>,
}

/// What a table's page tells the grid about itself each frame.
pub struct GridSpec<'a> {
    pub list_key: Key,
    pub head: HeadKeys,
    pub columns: &'a [Column],
    pub row_height: f32,
    /// The card's panel key.
    pub panel: Key,
}

impl Grid {
    pub fn new(sort: Option<Sort>) -> Grid {
        Grid {
            list: ListState::new(),
            sort,
            viewport: Cell::new(FIRST_VIEWPORT),
        }
    }

    /// The panel: titles, a rule and the virtual list of `count` rows, whose room is `viewport`.
    pub fn view(
        &self,
        spec: &GridSpec<'_>,
        count: usize,
        (width, viewport): (f32, f32),
        empty: Option<&str>,
        cx: &ViewCx<'_>,
        mut build_row: impl FnMut(usize, &[f32]) -> View,
    ) -> View {
        self.viewport.set(viewport);
        let inner = width - 2.0 * spacing::CARD_INSET;
        let widths = table::widths(spec.columns, inner);
        let head = table::head(
            spec.head,
            spec.columns,
            &widths,
            self.sort,
            TABLE_ROW,
            cx.theme,
        )
        .width(inner);
        let rule = view::col(Key::indexed("barita-table-rule", key_seed(spec.panel)))
            .height(1.0)
            .fill(Role::Divider);
        let rows = Rows::Uniform {
            count,
            height: spec.row_height,
        };
        let body = match empty {
            Some(text) if count == 0 => {
                view::row(Key::indexed("barita-table-empty", key_seed(spec.panel)))
                    .height(spacing::ROW_HEIGHT)
                    .padding_xy(spacing::MD, 0.0)
                    .child(view::text(
                        Key::indexed("barita-table-empty-text", key_seed(spec.panel)),
                        text,
                        style(
                            cx.theme.type_scale.body,
                            Weight::Regular,
                            false,
                            Role::TextLo,
                        ),
                    ))
            }
            _ => list(spec.list_key, &self.list, rows, viewport, |at| {
                build_row(at, &widths)
            }),
        };
        card(spec.panel, vec![head, rule, body], cx).width(width)
    }

    /// The wheel, the list keys and the titles' clicks.
    pub fn event(&mut self, ev: &UiEvent, spec: &GridSpec<'_>, count: usize) -> GridEvent {
        match ev {
            UiEvent::Scroll(_, _, dy) => {
                self.list.scroll_mut().wheel(*dy);
                GridEvent::Changed
            }
            UiEvent::Key(key, listkey, mods) if *key == spec.list_key => {
                let rows = Rows::Uniform {
                    count,
                    height: spec.row_height,
                };
                match self.list.key(*listkey, *mods, rows, self.viewport.get()) {
                    ListOutcome::Moved => self
                        .list
                        .cursor()
                        .map_or(GridEvent::Changed, GridEvent::Cursor),
                    ListOutcome::Unused => GridEvent::Changed,
                }
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let hit = spec.columns.iter().find(|column| {
                    column.sortable && Key::indexed(spec.head.header, column.id) == *key
                });
                match hit {
                    Some(column) => {
                        self.sort = Some(Sort::toggled(self.sort, column.id, true));
                        GridEvent::Changed
                    }
                    None => GridEvent::No,
                }
            }
            _ => GridEvent::No,
        }
    }

    pub fn tick(&mut self, key: Key, cx: &mut TickCx<'_>) {
        self.list.scroll_mut().follow(key, cx);
    }
}

/// A table row `width` wide made of `cells`, with the selection and the cursor.
pub fn table_row(
    key: Key,
    width: f32,
    height: f32,
    cells: Vec<View>,
    selected: bool,
    cursor: bool,
    theme: &Theme,
) -> View {
    let mut node = view::row(key)
        .width(width)
        .height(height)
        .radius(theme.radius_md)
        .plate(Plate::Row)
        .interactive()
        .clip()
        .children(cells);
    node.style.align_items = AlignItems::CENTER;
    if selected {
        node = node.fill(Role::SurfaceSelected);
    } else if cursor {
        node = node.fill(Role::SurfaceHover);
    }
    node
}

/// A text cell of a table row.
pub fn text_cell(
    (prefix, id, column): (&'static str, u64, u64),
    text: &str,
    (width, height): (f32, f32),
    align: Align,
    role: Role,
    mono: bool,
    theme: &Theme,
) -> View {
    table::cell(
        part(prefix, id, column * 2),
        part(prefix, id, column * 2 + 1),
        text,
        width,
        height,
        align,
        style(theme.type_scale.row_secondary, Weight::Regular, mono, role),
    )
}

/// A cell holding views, `width` wide.
pub fn view_cell(key: Key, width: f32, height: f32, children: Vec<View>) -> View {
    let mut cell = view::row(key).size(width, height).clip().gap(spacing::SM);
    cell.style.align_items = AlignItems::CENTER;
    cell.style.padding.left = LengthPercentage::length(spacing::SM);
    cell.style.padding.right = LengthPercentage::length(spacing::SM);
    cell.children(children)
}

/// The key a cell of column `column` of the row `id` takes.
pub fn cell_key(prefix: &'static str, id: u64, column: u64) -> Key {
    part(prefix, id, column * 2)
}

/// The card of the item a table has selected: bold first line, then the rest.
pub fn detail(
    key: Key,
    lines: &[String],
    width: f32,
    trailing: Option<View>,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let room = (width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD).max(0.0)
        - trailing.as_ref().map_or(0.0, |_| 160.0);
    let mut text =
        view::col(Key::indexed("barita-detail-text", key_seed(key))).width(room.max(0.0));
    for (index, line) in lines.iter().enumerate() {
        let first = index == 0;
        let ink = style(
            theme.type_scale.caption,
            if first {
                Weight::Semibold
            } else {
                Weight::Regular
            },
            false,
            if first { Role::TextHi } else { Role::TextLo },
        );
        text = text.child(view::text(
            Key::indexed(
                "barita-detail-line",
                key_seed(key).wrapping_add(index as u64),
            ),
            &table::cut_to_width(line, ink.size, room),
            ink,
        ));
    }
    let mut row = view::row(Key::indexed("barita-detail-row", key_seed(key)))
        .gap(spacing::MD)
        .padding_xy(spacing::MD, spacing::SM)
        .child(text);
    row.style.align_items = AlignItems::CENTER;
    if let Some(extra) = trailing {
        row = row.child(extra);
    }
    card(key, vec![row], cx).width(width)
}

/// The room a table page's note or detail keeps under the table.
pub const FOOT_HEIGHT: f32 = 88.0;

/// A table page's list room in a page `height` tall: less the bar, the foot, the gaps, the card's
/// inset and the titles.
pub fn list_viewport(height: f32, bar: f32) -> f32 {
    list_viewport_with(height, bar, FOOT_HEIGHT)
}

/// [`list_viewport`] for a foot `foot` tall.
pub fn list_viewport_with(height: f32, bar: f32, foot: f32) -> f32 {
    (height - bar - foot - 2.0 * spacing::SM - 2.0 * spacing::CARD_INSET - TABLE_ROW - 1.0).max(0.0)
}

/// `text` as it can be drawn on one line: control characters, those that turn the reading
/// direction and those that draw nothing become a mark, so a file cannot show itself under another name.
pub fn visible(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{00ad}'
            | '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{3164}'
            | '\u{feff}' => '\u{fffd}',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
}

/// `text` in at most `most` characters: the middle goes, the end with its extension stays.
pub fn shorten(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let end = most / 2;
    let start = most.saturating_sub(end + 1);
    let head: String = text.chars().take(start).collect();
    let tail: String = text.chars().skip(count - end).collect();
    format!("{head}…{tail}")
}

/// A path under a home directory written from `~`.
pub fn tilde(path: &str) -> String {
    let Some(rest) = path.strip_prefix("/home/") else {
        return path.to_owned();
    };
    match rest.split_once('/') {
        Some((_, rest)) => format!("~/{rest}"),
        None => "~".to_owned(),
    }
}

/// `path` from `~` only when it is under `home`, the person's own: another account's folder
/// must not read as theirs. In full when `home` is unknown.
pub fn tilde_under(path: &str, home: Option<&str>) -> String {
    match home.and_then(|home| path.strip_prefix(home)) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}
