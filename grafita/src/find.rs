//! The find, replace and go-to-line cards over the text (spec "Find"): their
//! state, keys, view and the match marks in the editor.

use celestina_app::{
    controls::{icon_button, icon_switch, text_field, Label},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::border;
use celestina_ui::{view, FieldId, Key, Mark, MarkKind, TextEditor, View};
use grafita_core::Query;
use taffy::{AlignItems, LengthPercentageAuto, Position};

use crate::{copy, document::Document};

pub const PATTERN: FieldId = FieldId(0x6201);
pub const REPLACEMENT: FieldId = FieldId(0x6202);
pub const LINE: FieldId = FieldId(0x6203);

/// The find card's width and the go-to-line card's, and their inner padding.
/// Token candidates.
const FIND_WIDTH: f32 = 360.0;
const LINE_WIDTH: f32 = 236.0;
const PADDING: f32 = 6.0;
/// Past this many matches the rest go unmarked.
const MARK_CAP: usize = 5000;

pub fn card_key() -> Key {
    Key::named("grafita-find-card")
}
pub fn line_card_key() -> Key {
    Key::named("grafita-line-card")
}
pub fn pattern_key() -> Key {
    Key::named("grafita-find-field")
}
pub fn replacement_key() -> Key {
    Key::named("grafita-replace-field")
}
pub fn line_key() -> Key {
    Key::named("grafita-line-field")
}
pub fn case_key() -> Key {
    Key::named("grafita-find-case")
}
pub fn word_key() -> Key {
    Key::named("grafita-find-word")
}
pub fn previous_key() -> Key {
    Key::named("grafita-find-previous")
}
pub fn next_key() -> Key {
    Key::named("grafita-find-next")
}
pub fn toggle_replace_key() -> Key {
    Key::named("grafita-find-replace-toggle")
}
pub fn replace_one_key() -> Key {
    Key::named("grafita-replace-one")
}
pub fn replace_all_key() -> Key {
    Key::named("grafita-replace-all")
}
pub fn go_key() -> Key {
    Key::named("grafita-line-go")
}
/// A field of the cards: a click only focuses it, Enter asks.
pub fn is_field(key: Key) -> bool {
    [pattern_key(), replacement_key(), line_key()].contains(&key)
}
/// Any control of the cards: the focus is inside them.
pub fn in_card(key: Key) -> bool {
    is_field(key)
        || [
            case_key(),
            word_key(),
            previous_key(),
            next_key(),
            toggle_replace_key(),
            replace_one_key(),
            replace_all_key(),
            go_key(),
        ]
        .contains(&key)
}
pub fn tally_key() -> Key {
    Key::named("grafita-find-tally")
}

/// Which card floats over the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Card {
    #[default]
    Closed,
    Find,
    Line,
}

/// What the cards hold between frames; the fields' texts live in the tree.
#[derive(Debug, Default)]
pub struct Find {
    pub card: Card,
    pub replacing: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// What the pattern field holds, as of its last change.
    pub pattern: String,
    /// What the line field holds, as of its last change.
    pub line: String,
    /// The tab whose session holds the current search.
    pub tab: Option<u32>,
}

impl Find {
    pub const fn query(&self) -> Query {
        Query {
            ignore_case: !self.case_sensitive,
            whole_word: self.whole_word,
        }
    }
}

/// What a card asks of the active document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    Set(String),
    Next,
    Previous,
    Replace(String),
    ReplaceAll(String),
    GoToLine(usize),
    Clear,
}

/// Boxes every match of the document's search in the editor, the selected
/// one apart; the bracket boxes stay.
pub fn mark(doc: &Document, editor: &mut TextEditor) {
    let mut marks: Vec<Mark> = editor
        .marks()
        .iter()
        .filter(|mark| mark.kind == MarkKind::Bracket)
        .cloned()
        .collect();
    let current = doc.state().search_index;
    for (at, found) in doc.search_matches().iter().enumerate().take(MARK_CAP) {
        marks.push(Mark {
            line: found.line,
            range: found.start..found.end,
            kind: if Some(at) == current {
                MarkKind::CurrentMatch
            } else {
                MarkKind::Match
            },
        });
    }
    editor.set_marks(marks);
}

/// What the find card shows of the search: the tab's matches and the
/// selected one.
#[derive(Clone, Copy, Debug)]
pub struct Tally {
    pub matches: usize,
    pub index: Option<usize>,
}

fn small(cx: &ViewCx<'_>, role: Role) -> TextStyle {
    TextStyle {
        size: cx.theme.type_scale.caption,
        weight: Weight::Regular,
        tabular: true,
        role,
    }
}

/// A field that grows, with `over` laid on its end.
fn boxed(name: &'static str, field: View, over: Option<View>) -> View {
    let mut holder = view::row(Key::named(name)).grow().child(field.grow());
    holder.style.position = Position::Relative;
    holder.style.min_size.width = LengthPercentageAuto::length(0.0);
    match over {
        Some(over) => holder.child(over),
        None => holder,
    }
}

/// A card floating over the text: the floating material inside the
/// floating hairline. Nothing blurs the text under a node of the window, so
/// it takes the material's opaque fallback, as a menu does without blur.
fn floating(key: Key, rows: Vec<View>, width: f32, room: f32, cx: &ViewCx<'_>) -> View {
    let mut card = view::col(key)
        .fill(Role::CompositorGlassFallback)
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(cx.theme.radius_lg)
        .children(rows)
        .frosted()
        .fades_in()
        .padding(PADDING)
        .gap(cx.theme.spacing.xs)
        .width(width.min(room));
    card.style.position = Position::Absolute;
    card.style.inset.top = LengthPercentageAuto::length(cx.theme.spacing.sm);
    card.style.inset.right = LengthPercentageAuto::length(cx.theme.spacing.md);
    card
}

fn row(name: &'static str, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut row = view::row(Key::named(name))
        .gap(cx.theme.spacing.xs)
        .children(children);
    row.style.align_items = AlignItems::CENTER;
    row
}

/// The find card, with its replace row while `find.replacing`.
pub fn view(cx: &ViewCx<'_>, find: &Find, tally: Tally) -> View {
    let searching = !find.pattern.is_empty();
    let missing = searching && tally.matches == 0;
    let mut field = text_field(
        pattern_key(),
        PATTERN,
        copy::FIND_PLACEHOLDER,
        None,
        true,
        cx,
    );
    if missing {
        // The field's edge in the danger tone, without the error line.
        if !field.children.is_empty() {
            let plate = field.children.remove(0).stroke(Role::Danger);
            field.children.insert(0, plate);
        }
    }
    let words = match (searching, missing) {
        (false, _) => String::new(),
        (true, true) => copy::NO_MATCHES.to_owned(),
        (true, false) => copy::tally(tally.index, tally.matches),
    };
    let over = (!words.is_empty()).then(|| {
        let role = if missing { Role::Warning } else { Role::TextLo };
        let mut end = row(
            "grafita-find-tally-box",
            vec![view::text(tally_key(), &words, small(cx, role))],
            cx,
        )
        .height(cx.theme.metrics.field);
        end.style.position = Position::Absolute;
        end.style.inset.right = LengthPercentageAuto::length(cx.theme.spacing.sm);
        end.style.inset.top = LengthPercentageAuto::length(0.0);
        end.interactive = false;
        end
    });
    let stepping = tally.matches > 0;
    let first = row(
        "grafita-find-row",
        vec![
            boxed("grafita-find-box", field, over),
            icon_switch(
                case_key(),
                "case-sensitive",
                Label::new(copy::MATCH_CASE),
                find.case_sensitive,
                true,
                cx,
            ),
            icon_switch(
                word_key(),
                "whole-word",
                Label::new(copy::WHOLE_WORD),
                find.whole_word,
                true,
                cx,
            ),
            icon_button(
                previous_key(),
                "chevron-up",
                Label::new(copy::PREVIOUS).key(copy::KEY_PREVIOUS),
                stepping,
                cx,
            ),
            icon_button(
                next_key(),
                "chevron-down",
                Label::new(copy::NEXT).key(copy::KEY_NEXT),
                stepping,
                cx,
            ),
            icon_switch(
                toggle_replace_key(),
                "replace",
                Label::new(if find.replacing {
                    copy::HIDE_REPLACE
                } else {
                    copy::SHOW_REPLACE
                })
                .key(copy::KEY_REPLACE),
                find.replacing,
                true,
                cx,
            ),
        ],
        cx,
    );
    let mut rows = vec![first];
    if find.replacing {
        let field = text_field(
            replacement_key(),
            REPLACEMENT,
            copy::REPLACE_PLACEHOLDER,
            None,
            true,
            cx,
        );
        rows.push(row(
            "grafita-replace-row",
            vec![
                boxed("grafita-replace-box", field, None),
                icon_button(
                    replace_one_key(),
                    "replace",
                    Label::new(copy::REPLACE_ONE),
                    tally.index.is_some(),
                    cx,
                ),
                icon_button(
                    replace_all_key(),
                    "replace-all",
                    Label::new(copy::REPLACE_ALL),
                    stepping,
                    cx,
                ),
            ],
            cx,
        ));
    }
    floating(
        card_key(),
        rows,
        FIND_WIDTH,
        cx.size.0 - 2.0 * cx.theme.spacing.md,
        cx,
    )
}

/// The go-to-line card.
pub fn line_view(cx: &ViewCx<'_>, find: &Find) -> View {
    let field = text_field(line_key(), LINE, copy::LINE_PLACEHOLDER, None, true, cx);
    let line = row(
        "grafita-line-row",
        vec![
            boxed("grafita-line-box", field, None),
            icon_button(
                go_key(),
                "corner-down-left",
                Label::new(copy::GO_TO_LINE),
                !find.line.is_empty(),
                cx,
            ),
        ],
        cx,
    );
    floating(
        line_card_key(),
        vec![line],
        LINE_WIDTH,
        cx.size.0 - 2.0 * cx.theme.spacing.md,
        cx,
    )
}
