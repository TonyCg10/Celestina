//! Shared pieces of the pages: the page area, text styles, rows, notes, blank boards, scrolling and tables.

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
use celestina_app_kit::{page, selection};
use celestina_app_pieces::{chip, hint, row, state, Cut, Lead, RowSpec, State, Tone as ChipTone};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, Plate, TextFit, View, ViewKind};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

/// The window's height before the first frame says its own.
pub const FIRST_VIEWPORT: f32 = 400.0;
/// The room a row's leading word (a port number) takes.
const BADGE_WIDTH: f32 = 56.0;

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

/// The room of a page beside the side list, as the page frame gives it.
pub fn page_area(cx: &ViewCx<'_>) -> (f32, f32) {
    let theme = cx.theme;
    let width = cx.size.0
        - celestina_app::nav::width(celestina_app::nav::mode(cx.size.0))
        - page::inset(theme)
        - theme.metrics.window_margin;
    let height = cx.size.1 - theme.metrics.title_band - theme.metrics.window_margin;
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
    /// Views after the text, from the left.
    pub trailing: Vec<View>,
    /// A click on it means something (a pointer plate and a focus ring).
    pub interactive: bool,
    pub selected: bool,
}

/// The suite's list row for `spec`: the leading icon or word, one or two lines, what trails.
pub fn line(prefix: &'static str, spec: Line, cx: &ViewCx<'_>) -> View {
    let id = spec.id;
    let theme = cx.theme;
    let lead = match &spec.badge {
        Some(word) => {
            let ink = style(
                theme.type_scale.title,
                Weight::Semibold,
                true,
                spec.tone.role(),
            );
            let mut lead = view::row(part(prefix, id, 4))
                .width(BADGE_WIDTH)
                .child(view::text(part(prefix, id, 6), word, ink));
            lead.style.justify_content = JustifyContent::CENTER;
            lead
        }
        None => view::icon(part(prefix, id, 4), spec.icon, icon::MD).tint(spec.tone.role()),
    };
    let tall = spec.sub.is_some();
    let mut node = row(
        part(prefix, id, 0),
        RowSpec {
            lead: Lead::View(lead),
            title: &spec.title,
            detail: spec.sub.as_deref(),
            detail_cut: Cut::End,
            selected: spec.selected,
            enabled: true,
            trailing: spec.trailing,
        },
        cx,
    );
    node = node.padding_xy(theme.spacing.md, if tall { theme.spacing.xs } else { 0.0 });
    // A program's path is cut in the middle: its end is what tells it apart.
    if spec.title.starts_with('/') {
        cut_in_the_middle(&mut node, &spec.title);
    }
    if !spec.interactive {
        node.interactive = false;
        node.focusable = false;
    }
    node
}

fn cut_in_the_middle(node: &mut View, wanted: &str) {
    if let ViewKind::Text { text, fit, .. } = &mut node.kind {
        if text == wanted {
            *fit = TextFit::Middle;
        }
    }
    for child in &mut node.children {
        cut_in_the_middle(child, wanted);
    }
}

/// A faint note, inset as the rows' text is.
pub fn note(key: Key, icon_name: &'static str, text: &str, cx: &ViewCx<'_>) -> View {
    hint(key, icon_name, text, cx).padding_xy(cx.theme.spacing.lg, 0.0)
}

/// A capsule with a short word, toned by the colour that says what it is about.
pub fn tag(key: Key, text: &str, role: Role, cx: &ViewCx<'_>) -> View {
    let tone = match role {
        Role::AccentSoft | Role::BadgeAccentFill => ChipTone::Info,
        Role::Success => ChipTone::Good,
        Role::Warning => ChipTone::Warn,
        Role::DangerFill | Role::Danger => ChipTone::Danger,
        _ => ChipTone::Plain,
    };
    chip(key, text, tone, cx)
}

/// A section label.
pub fn label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    section_label(key, text, cx).height(cx.theme.metrics.control)
}

/// A card `width` wide around `rows`.
pub fn plate(key: Key, rows: Vec<View>, width: f32, cx: &ViewCx<'_>) -> View {
    card(key, rows, cx).width(width)
}

/// A board that says one thing, filling `area`: the suite's state, with what follows under it.
pub fn blank(
    prefix: &'static str,
    emblem: &'static str,
    title: &str,
    text: &str,
    extras: Vec<View>,
    area: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let action = (!extras.is_empty()).then(|| {
        let mut col = view::col(Key::indexed(prefix, 3))
            .gap(cx.theme.spacing.md)
            .children(extras);
        col.style.align_items = AlignItems::CENTER;
        col
    });
    let board = state(
        prefix,
        State {
            icon: emblem,
            busy: false,
            phrase: title,
            explanation: Some(text),
            action,
        },
        cx,
    );
    view::col(Key::indexed(prefix, 6))
        .size(area.0, area.1)
        .child(board)
}

/// The height a node had at the last layout, for what must reserve room around wrapped words.
#[derive(Debug, Default)]
pub struct Measured(f32);

impl Measured {
    /// The measured height; `before` until a layout gave one.
    pub fn or(&self, before: f32) -> f32 {
        if self.0 > 0.0 {
            self.0
        } else {
            before
        }
    }

    /// Takes the height of the node `key` from the last layout.
    pub fn take(&mut self, key: Key, cx: &mut TickCx<'_>) {
        if let Some(rect) = cx.rect_of(key) {
            if rect.h != self.0 {
                self.0 = rect.h;
                cx.redraw();
            }
        }
    }
}

/// A page that scrolls; the area takes its extent from the layout.
#[derive(Debug, Default)]
pub struct Scroller {
    state: ScrollState,
    /// The content's height, for a viewport that fits it.
    content: Measured,
}

impl Scroller {
    /// `content` in a scroll area `viewport` tall.
    pub fn view(&self, key: Key, content: View, viewport: f32) -> View {
        scroll_area(key, &self.state, viewport, content)
    }

    /// The content's height, at most `most`: `most` before the first layout.
    pub fn fitting(&self, most: f32) -> f32 {
        self.content.or(most).min(most)
    }

    /// Takes the height of the node `content` from the last layout.
    pub fn measure(&mut self, content: Key, cx: &mut TickCx<'_>) {
        self.content.take(content, cx);
    }

    /// The wheel; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent) -> bool {
        if let UiEvent::Scroll(_, _, dy) = ev {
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
        let theme = cx.theme;
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let widths = table::widths(spec.columns, inner);
        let head = table::head(
            spec.head,
            spec.columns,
            &widths,
            self.sort,
            table_row_height(theme),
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
                    .height(theme.metrics.window_row)
                    .padding_xy(theme.spacing.md, 0.0)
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

/// `node` as the selected row or item when `selected`: the accent wash and the leading bar.
pub fn chosen(mut node: View, selected: bool, theme: &Theme) -> View {
    if !selected {
        return node;
    }
    let key = Key::indexed("barita-row-mark", key_seed(node.key));
    let mut mark = selection::mark(key, theme.radius_md)
        .fill(Role::SelectedWash)
        .absolute(0.0, 0.0);
    mark.style.inset.right = LengthPercentageAuto::length(0.0);
    mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
    // Else the mark spans the window, not the row.
    node.style.position = Position::Relative;
    node.children.insert(0, mark);
    node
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
    let mut node = chosen(node, selected, theme);
    if !selected && cursor {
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
        theme,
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
pub fn view_cell(key: Key, width: f32, height: f32, children: Vec<View>, theme: &Theme) -> View {
    let mut cell = view::row(key)
        .size(width, height)
        .clip()
        .gap(theme.spacing.sm)
        .padding_xy(theme.spacing.sm, 0.0);
    cell.style.align_items = AlignItems::CENTER;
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
    let mut text = view::col(Key::indexed("barita-detail-text", key_seed(key)))
        .grow()
        .min_width(0.0);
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
        text = text.child(
            view::text(
                Key::indexed(
                    "barita-detail-line",
                    key_seed(key).wrapping_add(index as u64),
                ),
                line,
                ink,
            )
            .elide(),
        );
    }
    let mut row = view::row(Key::indexed("barita-detail-row", key_seed(key)))
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
        .child(text);
    row.style.align_items = AlignItems::CENTER;
    if let Some(extra) = trailing {
        row = row.child(extra.shrink(0.0));
    }
    card(key, vec![row], cx).width(width)
}

fn key_seed(key: Key) -> u64 {
    id_of(&format!("{key:?}"))
}

/// The room a table page's note or detail keeps under the table.
pub const FOOT_HEIGHT: f32 = 88.0;

/// A table row and its title row.
pub fn table_row_height(theme: &Theme) -> f32 {
    theme.metrics.field
}

/// A table page's list room in a page `height` tall: less the foot (`foot`), the gaps, the card's
/// inset and the titles.
pub fn list_viewport(height: f32, foot: f32, theme: &Theme) -> f32 {
    (height
        - foot
        - theme.spacing.sm
        - 2.0 * theme.metrics.plate_padding
        - table_row_height(theme)
        - 1.0)
        .max(0.0)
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
