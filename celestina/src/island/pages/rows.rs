//! The action rows of the connectivity pages (network, Bluetooth, power):
//! one keyed [`Line`] per thing, with at most one action, the request's
//! state (pending, or the sentence of its failure) and an optional note
//! row beneath it. A page builds its lines once ([`fit`] bounds them to what
//! the surface can draw) and both its view ([`list`]) and its
//! `action_for` read that one list, so a node can only ask for what the page
//! drew for it.

use super::TILE_RADIUS;
use crate::{pieces::connecting, sheet::divider};
use celestina_app::{
    controls::{button, icon_button, ButtonKind, Label as IconLabel},
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::connectivity::{Action, Failure, Refusal};
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, Plate, Tile, View};
use taffy::{AlignItems, JustifyContent};

use super::NOTE_MAX_W;
use crate::{
    connectivity::state::RowStatus,
    copy,
    island::{
        header::{Round, RoundGlyph},
        view::{centred, chrome_height, text_style},
    },
};

/// A row's icon box, logical px.
pub const GLYPH: f32 = 24.0;
/// The signal bars' width and the gap between two.
const BAR_W: f32 = 3.0;
const BAR_GAP: f32 = 2.0;
/// How many bars a signal has.
const BARS: u8 = 4;

/// What a row draws as its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    /// A semantic icon.
    Icon(&'static str),
    /// Wi-Fi signal bars for a strength in percent.
    Bars(u8),
    /// Nothing, but the space is kept so titles line up.
    Blank,
}

/// What a row shows at its trailing edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trailing {
    Nothing,
    /// A state word.
    Text(String, Role),
}

/// One row of a connectivity page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The row's node. Its parts' keys derive from it.
    pub key: Key,
    /// What the parts' keys are derived from; unique per row of a page.
    pub tag: String,
    pub glyph: Glyph,
    pub tint: Role,
    pub title: String,
    pub title_role: Role,
    pub detail: Option<String>,
    pub trailing: Trailing,
    /// What a click or Enter on the row asks for; `None` for a row that is
    /// only shown (it is neither focusable nor interactive). A row that
    /// opens a step or a card is live through this field too: it holds the
    /// action the step would send, and the page's `action_for` does not
    /// return it.
    pub action: Option<Action>,
    /// The sentence of a failure, in its own row beneath this one.
    pub note: Option<(String, Role)>,
}

impl Line {
    /// A row that only says `title`, with nothing to do.
    #[must_use]
    pub fn text(tag: &str, title: &str, role: Role) -> Line {
        Line {
            key: Key::named(tag),
            tag: tag.to_owned(),
            glyph: Glyph::Blank,
            tint: role,
            title: title.to_owned(),
            title_role: role,
            detail: None,
            trailing: Trailing::Nothing,
            action: None,
            note: None,
        }
    }

    /// The rows of height this line takes: itself and its note.
    fn units(&self) -> usize {
        1 + usize::from(self.note.is_some())
    }
}

/// What a page draws that has a height of its own: [`fit`] and [`needed`]
/// bound any list of these to the surface.
pub trait Tall {
    /// The height this takes, logical px.
    fn height(&self, theme: &Theme) -> f32;

    /// Whether a divider goes over it when something is above it.
    fn opens_group(&self) -> bool {
        false
    }
}

impl Tall for Line {
    fn height(&self, _: &Theme) -> f32 {
        self.units() as f32 * ROW_H
    }
}

/// A section label's height: the preview's anatomy (28 px, its text on the
/// bottom edge).
pub const LABEL_H: f32 = 28.0;

/// The height of `label`: [`LABEL_H`], or [`ASIDE_LABEL_H`] when it has a
/// control at its edge or the word that replaces it while a scan runs (the
/// label does not jump).
fn label_height(label: &Label) -> f32 {
    match label.aside {
        Aside::Control { .. } | Aside::Text(_) => ASIDE_LABEL_H,
        _ => LABEL_H,
    }
}

/// What a section label shows at its trailing edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aside {
    Nothing,
    /// The word that says a search runs; it pulses.
    Text(String),
    /// A small icon control; drawn live only when it has an `action`.
    Control {
        key: Key,
        icon: &'static str,
        /// The name the control's label shows.
        label: &'static str,
        action: Option<Action>,
    },
}

/// A section label: its text in the body size, on no glass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    /// What the node keys derive from; unique per page.
    pub tag: String,
    pub text: String,
    pub aside: Aside,
}

/// A notice with one control: an accent-soft panel with an icon, two lines
/// and a filled button. The control asks the Island, not the domain, so it
/// carries no [`Action`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// What the node keys derive from; unique per page.
    pub tag: String,
    /// The control's node.
    pub key: Key,
    pub icon: &'static str,
    pub title: String,
    pub detail: String,
    pub button: String,
}

/// One thing a list page draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Row(Line),
    Label(Label),
    Notice(Notice),
}

impl Item {
    /// The action a click or Enter on `key` asks for, if this item draws it
    /// with one.
    #[must_use]
    pub fn action_of(&self, key: Key) -> Option<Action> {
        match self {
            Item::Row(line) => (line.key == key).then(|| line.action.clone()).flatten(),
            Item::Label(Label {
                aside: Aside::Control {
                    key: held, action, ..
                },
                ..
            }) => (*held == key).then(|| action.clone()).flatten(),
            Item::Label(_) | Item::Notice(_) => None,
        }
    }
}

impl Tall for Item {
    fn height(&self, theme: &Theme) -> f32 {
        match self {
            Item::Row(line) => line.height(theme),
            Item::Label(label) => label_height(label),
            Item::Notice(_) => notice_height(theme),
        }
    }

    fn opens_group(&self) -> bool {
        matches!(self, Item::Label(_))
    }
}

/// The notice's height: its control, its padding and the margin around it.
fn notice_height(theme: &Theme) -> f32 {
    control::CAPSULE_BUTTON_HEIGHT + 2.0 * theme.spacing.sm + 2.0 * theme.spacing.xs
}

/// How the request state of a row shows: a word at the trailing edge while
/// it waits, and a note once it failed.
pub fn apply_status(line: &mut Line, status: RowStatus) {
    match status {
        RowStatus::Idle => {}
        RowStatus::Pending => {
            line.trailing = Trailing::Text(copy::APPLYING.to_owned(), Role::TextLo);
            line.action = None;
        }
        RowStatus::Failed(failure) => {
            line.note = Some((failure_sentence(failure).to_owned(), Role::Danger));
        }
    }
}

/// A master switch of a connectivity page (the header's button, CEL-D-047):
/// what a click asks and why it cannot, or what became of the last request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switch {
    pub on: bool,
    /// What a click asks; `None` while the request is under way or refused.
    pub action: Option<Action>,
    /// The one line under the header: a failure, a request under way or why
    /// the switch is held.
    pub note: Option<(String, Role)>,
}

impl Switch {
    /// The switch showing `on`, asking `asked` if `allowed`, held for `why`,
    /// with its request's `status`.
    #[must_use]
    pub fn new(
        on: bool,
        asked: Action,
        allowed: bool,
        why: Option<&str>,
        status: RowStatus,
    ) -> Switch {
        let (action, note) = match status {
            RowStatus::Pending => (None, Some((copy::APPLYING.to_owned(), Role::TextLo))),
            RowStatus::Failed(failure) => (
                allowed.then_some(asked),
                Some((failure_sentence(failure).to_owned(), Role::Danger)),
            ),
            RowStatus::Idle => (
                allowed.then_some(asked),
                why.map(|why| (why.to_owned(), Role::TextLo)),
            ),
        };
        Switch { on, action, note }
    }

    /// The header button of this switch.
    #[must_use]
    pub fn button(&self, key: Key, name: &'static str, glyph: RoundGlyph) -> Round {
        Round {
            key,
            name,
            glyph,
            on: self.on,
            danger: false,
            enabled: self.action.is_some(),
        }
    }
}

/// The line under a header for its `switches`: a failure first, else the
/// first of what is under way or holds a switch.
#[must_use]
pub fn switch_note(switches: &[Switch]) -> Option<Item> {
    let notes = || switches.iter().filter_map(|s| s.note.as_ref());
    let (text, role) = notes()
        .find(|(_, role)| *role == Role::Danger)
        .or_else(|| notes().next())?;
    Some(Item::Row(Line::text("switch-note", text, *role)))
}

/// The sentence for a failure, by kind (never service text).
#[must_use]
pub fn failure_sentence(failure: Failure) -> &'static str {
    match failure {
        Failure::Timeout => copy::FAIL_TIMEOUT,
        Failure::NeedsSecret => copy::FAIL_NEEDS_SECRET,
        Failure::WrongSecret => copy::FAIL_WRONG_SECRET,
        Failure::Denied => copy::FAIL_DENIED,
        Failure::NotFound => copy::FAIL_NOT_FOUND,
        Failure::Unreachable => copy::FAIL_UNREACHABLE,
        Failure::Busy => copy::FAIL_BUSY,
        Failure::Refused(refusal) => refusal_sentence(refusal),
        Failure::Other => copy::FAIL_OTHER,
    }
}

fn refusal_sentence(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NoInventory(_) => copy::REFUSED_NO_INVENTORY,
        Refusal::UnknownId => copy::REFUSED_UNKNOWN,
        Refusal::NotKnown => copy::REFUSED_NOT_KNOWN,
        Refusal::KindNotAllowed => copy::REFUSED_KIND,
        Refusal::NeedsSecretClass => copy::REFUSED_SECRET_CLASS,
        Refusal::NotActive => copy::REFUSED_NOT_ACTIVE,
        Refusal::NotPaired => copy::REFUSED_NOT_PAIRED,
        Refusal::AlreadyPaired => copy::REFUSED_ALREADY_PAIRED,
        Refusal::WifiDisabled => copy::REFUSED_WIFI_OFF,
        Refusal::HardwareBlocked => copy::REFUSED_HARDWARE,
        Refusal::NotPowered => copy::REFUSED_NOT_POWERED,
        Refusal::NothingToScan => copy::REFUSED_NOTHING_TO_SCAN,
        Refusal::NoSuchProfile => copy::REFUSED_NO_PROFILE,
        Refusal::NothingToCycle => copy::REFUSED_NOTHING_TO_CYCLE,
    }
}

/// The room a row takes: its tile and the margin over and under it.
pub(super) const ROW_H: f32 = TILE_H + 2.0 * TILE_MARGIN;
/// A row's glass tile.
const TILE_H: f32 = 44.0;
const TILE_MARGIN: f32 = 3.0;
/// The round button at a section label's edge.
const ASIDE_BUTTON: f32 = 40.0;
/// The height of a label that holds that button or the word that replaces it.
const ASIDE_LABEL_H: f32 = 44.0;

/// How many rows of the page's content fit on a surface of `max_size`.
#[must_use]
pub fn room(theme: &Theme, max_size: (f32, f32)) -> usize {
    (free(theme, max_size) / ROW_H).floor() as usize
}

/// The height the page's content may take on a surface of `max_size`.
fn free(theme: &Theme, max_size: (f32, f32)) -> f32 {
    (max_size.1 - chrome_height(theme)).max(0.0)
}

/// The items a page draws on a surface of `max_size`: the `top` and
/// `bottom` items whenever they fit, and as many `body` items (with their
/// notes) as the room leaves. Nothing the surface cannot show is built, so
/// nothing invisible can be focused or clicked.
#[must_use]
pub fn fit<T: Tall>(
    theme: &Theme,
    max_size: (f32, f32),
    top: Vec<T>,
    body: Vec<T>,
    bottom: Vec<T>,
) -> Vec<T> {
    let free = free(theme, max_size);
    // What an item takes where it lands: its divider too, unless it is first.
    let cost = |item: &T, first: bool| {
        let line = if !first && item.opens_group() {
            divider::height(theme)
        } else {
            0.0
        };
        item.height(theme) + line
    };
    let fixed: f32 = top
        .iter()
        .chain(&bottom)
        .enumerate()
        .map(|(i, item)| cost(item, i == 0))
        .sum();
    let mut out = Vec::new();
    if fixed > free {
        let mut used = 0.0;
        for item in top.into_iter().chain(bottom) {
            used += cost(&item, out.is_empty());
            if used > free {
                break;
            }
            out.push(item);
        }
        return out;
    }
    let mut spare = free - fixed;
    out.extend(top);
    for item in body {
        let height = cost(&item, out.is_empty());
        if height > spare {
            break;
        }
        spare -= height;
        out.push(item);
    }
    out.extend(bottom);
    out
}

/// The height the items need, with the page's chrome.
#[must_use]
pub fn needed<T: Tall>(theme: &Theme, items: &[T]) -> f32 {
    let dividers = items
        .iter()
        .skip(1)
        .filter(|item| item.opens_group())
        .count();
    chrome_height(theme)
        + items.iter().map(|item| item.height(theme)).sum::<f32>()
        + dividers as f32 * divider::height(theme)
}

/// The line drawn for `key` that has an action, if any.
#[must_use]
pub fn action_of(lines: &[Line], key: Key) -> Option<Action> {
    lines
        .iter()
        .find(|line| line.key == key)
        .and_then(|line| line.action.clone())
}

fn sub(tag: &str, part: &str) -> Key {
    Key::named(&format!("{tag}:{part}"))
}

/// Wi-Fi signal bars `size` tall, `lit` of the four in `on` and the rest in
/// `off`: stepped heights, aligned at the bottom.
#[must_use]
pub fn signal_bars(tag: &str, signal: u8, size: f32, on: Role, off: Role) -> View {
    let lit = u16::from(signal.min(100)).div_ceil(25);
    let mut bars = view::row(sub(tag, "bars")).gap(BAR_GAP).size(
        f32::from(BARS) * BAR_W + f32::from(BARS - 1) * BAR_GAP,
        size,
    );
    bars.style.align_items = AlignItems::FLEX_END;
    bars.children((1..=u16::from(BARS)).map(|step| {
        let role = if step <= lit { on } else { off };
        let height = size * f32::from(step) / f32::from(BARS);
        view::row(sub(tag, &format!("bar-{step}")))
            .fill(role)
            .radius(BAR_W / 2.0)
            .size(BAR_W, height)
    }))
}

fn glyph_view(line: &Line) -> View {
    let mut box_ = centred(view::row(sub(&line.tag, "glyph"))).size(GLYPH, GLYPH);
    box_.style.justify_content = JustifyContent::CENTER;
    match line.glyph {
        Glyph::Icon(name) => {
            box_.child(view::icon(sub(&line.tag, "icon"), name, GLYPH * 0.75).tint(line.tint))
        }
        Glyph::Bars(signal) => box_.child(signal_bars(
            &line.tag,
            signal,
            GLYPH * 0.6,
            line.tint,
            Role::TextFaint,
        )),
        Glyph::Blank => box_,
    }
}

fn row_view(theme: &Theme, line: &Line, live: bool) -> View {
    let texts = view::col(sub(&line.tag, "texts"))
        .grow()
        .child(view::text(
            sub(&line.tag, "title"),
            &line.title,
            text_style(
                theme.type_scale.body,
                Weight::Regular,
                false,
                line.title_role,
            ),
        ))
        .children(line.detail.as_ref().map(|detail| {
            view::text(
                sub(&line.tag, "detail"),
                detail,
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
        }));
    let trailing = match &line.trailing {
        Trailing::Nothing => None,
        Trailing::Text(text, role) => Some(view::text(
            sub(&line.tag, "state"),
            text,
            text_style(theme.type_scale.caption, Weight::Regular, false, *role),
        )),
    };
    let lead = glyph_view(line);
    let mut row = centred(view::row(line.key))
        .height(TILE_H)
        .margin(TILE_MARGIN, 0.0, TILE_MARGIN, 0.0)
        .padding_xy(theme.spacing.lg, 0.0)
        .gap(theme.spacing.md)
        .radius(TILE_RADIUS)
        .tile(Tile::Plain {
            radius: TILE_RADIUS,
        })
        .child(lead)
        .child(texts)
        .children(trailing);
    if live {
        row = row.interactive().plate(Plate::Row).focusable();
    }
    row
}

fn note_view(theme: &Theme, line: &Line, text: &str, role: Role) -> View {
    centred(view::row(sub(&line.tag, "note")))
        .tile(Tile::Bare)
        .height(ROW_H)
        .padding_xy(theme.spacing.md + GLYPH + theme.spacing.md, 0.0)
        .child(
            view::text(
                sub(&line.tag, "note-text"),
                text,
                text_style(theme.type_scale.caption, Weight::Bare, false, role),
            )
            .max_width(NOTE_MAX_W - GLYPH - 2.0 * theme.spacing.md)
            .grow(),
        )
}

/// A row and, when it has one, the note beneath it. The row is live when it
/// has an action or `opens` a step.
fn line_views(
    theme: &Theme,
    line: &Line,
    opens: &dyn Fn(&Line) -> bool,
) -> impl Iterator<Item = View> {
    let note = line
        .note
        .as_ref()
        .map(|(text, role)| note_view(theme, line, text, *role));
    let live = line.action.is_some() || opens(line);
    std::iter::once(row_view(theme, line, live)).chain(note)
}

/// A section label of a list: `text`, with `aside` on its right.
#[must_use]
pub fn label(tag: &str, text: &str, aside: Aside) -> Item {
    Item::Label(Label {
        tag: tag.to_owned(),
        text: text.to_owned(),
        aside,
    })
}

/// The column of `lines`, each followed by its note.
#[must_use]
pub fn list(theme: &Theme, key: Key, lines: &[Line]) -> View {
    view::col(key).children(
        lines
            .iter()
            .flat_map(|line| line_views(theme, line, &|_| false)),
    )
}

/// [`list`] for rows that only show: no moving glyph and no capsule, so no
/// controls' context.
#[must_use]
pub fn static_list(theme: &Theme, key: Key, lines: &[Line]) -> View {
    view::col(key).children(
        lines
            .iter()
            .flat_map(|line| line_views(theme, line, &|_| false)),
    )
}

/// The column of `items`: rows with their notes, labels and notices.
#[must_use]
pub fn items_list(theme: &Theme, key: Key, cx: &ViewCx<'_>, items: &[Item]) -> View {
    items_list_opening(theme, key, cx, items, &|_| false)
}

/// [`items_list`] where a row without an action is still live when `opens`
/// says its click opens a step (a card): it asks nothing here, and the
/// Island answers the click by [`super::steps::opens`].
#[must_use]
pub fn items_list_opening(
    theme: &Theme,
    key: Key,
    cx: &ViewCx<'_>,
    items: &[Item],
    opens: &dyn Fn(&Line) -> bool,
) -> View {
    view::col(key).children(items.iter().enumerate().flat_map(|(i, item)| -> Vec<View> {
        match item {
            Item::Row(line) => line_views(theme, line, opens).collect(),
            Item::Label(label) => {
                // Sections stand apart by the room a divider takes; no
                // line is drawn between glass pieces.
                let line = (i > 0)
                    .then(|| view::row(sub(&label.tag, "divider")).height(divider::height(theme)));
                line.into_iter()
                    .chain([label_view(theme, cx, label)])
                    .collect()
            }
            Item::Notice(notice) => vec![notice_view(theme, cx, notice)],
        }
    }))
}

fn label_view(theme: &Theme, cx: &ViewCx<'_>, label: &Label) -> View {
    let mut row = view::row(sub(&label.tag, "label"))
        .height(label_height(label))
        .padding_sides(0.0, 0.0, theme.spacing.xs);
    row.style.padding.left = taffy::LengthPercentage::length(theme.spacing.md);
    row.style.align_items = AlignItems::CENTER;
    let aside = match &label.aside {
        Aside::Nothing => None,
        // The only word an aside says is that a search runs: it pulses.
        Aside::Text(text) => Some(
            view::text(
                sub(&label.tag, "aside"),
                text,
                text_style(
                    theme.type_scale.caption,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .opacity(connecting::pulse(cx)),
        ),
        Aside::Control {
            key,
            icon,
            label,
            action,
        } => Some(
            icon_button(*key, icon, IconLabel::new(label), action.is_some(), cx)
                .size(ASIDE_BUTTON, ASIDE_BUTTON)
                .radius(ASIDE_BUTTON / 2.0)
                .tile(Tile::Bubble),
        ),
    };
    row.child(
        view::text(
            sub(&label.tag, "text"),
            &label.text,
            text_style(theme.type_scale.body, Weight::Bare, false, Role::TextHi),
        )
        .tile(Tile::Bare)
        .grow(),
    )
    .children(aside)
}

fn notice_view(theme: &Theme, cx: &ViewCx<'_>, notice: &Notice) -> View {
    let tag = notice.tag.as_str();
    let texts = view::col(sub(tag, "texts"))
        .grow()
        .child(view::text(
            sub(tag, "title"),
            &notice.title,
            text_style(theme.type_scale.body, Weight::Regular, false, Role::TextHi),
        ))
        .child(view::text(
            sub(tag, "detail"),
            &notice.detail,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ));
    let panel = centred(view::row(sub(tag, "panel")))
        .height(control::CAPSULE_BUTTON_HEIGHT + 2.0 * theme.spacing.sm)
        .padding_sides(0.0, theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .fill(Role::AccentSoft)
        .stroke(Role::AccentSoftBorder)
        .child(view::icon(sub(tag, "icon"), notice.icon, GLYPH * 0.75).tint(Role::Accent))
        .child(texts)
        .child(button(
            notice.key,
            &notice.button,
            ButtonKind::Main,
            true,
            cx,
        ));
    view::col(sub(tag, "margin"))
        .padding_sides(theme.spacing.xs, 0.0, theme.spacing.xs)
        .child(panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(tag: &str, note: bool) -> Line {
        let mut line = Line::text(tag, tag, Role::TextHi);
        if note {
            line.note = Some(("x".to_owned(), Role::Danger));
        }
        line
    }

    fn tags(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.tag.as_str()).collect()
    }

    fn surface(rows: usize) -> (Theme, (f32, f32)) {
        let theme = Theme::dark();
        let h = chrome_height(&theme) + rows as f32 * ROW_H;
        (theme, (760.0, h))
    }

    #[test]
    fn fit_keeps_the_ends_and_cuts_the_body() {
        let (theme, size) = surface(4);
        let top = vec![line("top", false)];
        let body: Vec<Line> = (0..10).map(|n| line(&format!("b{n}"), false)).collect();
        let bottom = vec![line("bottom", false)];
        let out = fit(&theme, size, top, body, bottom);
        assert_eq!(tags(&out), ["top", "b0", "b1", "bottom"]);
    }

    #[test]
    fn a_note_counts_as_a_row_and_a_row_that_does_not_fit_with_it_is_cut() {
        let (theme, size) = surface(4);
        let body = vec![line("a", true), line("b", true), line("c", false)];
        let out = fit(&theme, size, vec![line("top", false)], body, Vec::new());
        // top (1) + a with its note (2) = 3; b needs 2 and only 1 is left.
        assert_eq!(tags(&out), ["top", "a"]);
    }

    #[test]
    fn when_even_the_ends_do_not_fit_the_top_goes_first() {
        let (theme, size) = surface(1);
        let out = fit(
            &theme,
            size,
            vec![line("top", false)],
            vec![line("b", false)],
            vec![line("bottom", false)],
        );
        assert_eq!(tags(&out), ["top"]);
        let (theme, size) = surface(0);
        assert!(fit(&theme, size, vec![line("t", false)], Vec::new(), Vec::new()).is_empty());
    }

    #[test]
    fn a_surface_shorter_than_the_chrome_has_no_room() {
        let theme = Theme::dark();
        assert_eq!(room(&theme, (760.0, 0.0)), 0);
        assert_eq!(room(&theme, (760.0, f32::NAN)), 0);
    }

    #[test]
    fn the_bars_light_one_per_quarter() {
        let lit = |signal: u8| {
            let v = signal_bars("n", signal, 12.0, Role::TextHi, Role::TextFaint);
            v.children
                .iter()
                .filter(|bar| {
                    matches!(
                        bar.kind,
                        celestina_ui::ViewKind::Box {
                            fill: Some(Role::TextHi),
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(
            [0, 1, 25, 26, 50, 75, 76, 100, 255].map(lit),
            [0, 1, 1, 2, 2, 3, 4, 4, 4]
        );
    }

    #[test]
    fn a_pending_row_is_not_actionable_and_a_failed_one_carries_its_note() {
        let mut pending = line("p", false);
        pending.action = Some(Action::CycleProfile);
        apply_status(&mut pending, RowStatus::Pending);
        assert!(pending.action.is_none());
        let mut failed = line("f", false);
        failed.action = Some(Action::CycleProfile);
        apply_status(&mut failed, RowStatus::Failed(Failure::Denied));
        assert!(failed.action.is_some(), "a failed row may be tried again");
        assert_eq!(
            failed.note.as_ref().map(|n| n.0.as_str()),
            Some(copy::FAIL_DENIED)
        );
        assert_eq!(failed.units(), 2);
    }

    #[test]
    fn every_failure_has_its_own_sentence() {
        use std::collections::HashSet;
        let kinds = [
            Failure::Timeout,
            Failure::NeedsSecret,
            Failure::WrongSecret,
            Failure::Denied,
            Failure::NotFound,
            Failure::Unreachable,
            Failure::Busy,
            Failure::Other,
        ];
        let sentences: HashSet<&str> = kinds.into_iter().map(failure_sentence).collect();
        assert_eq!(sentences.len(), kinds.len());
        let refusals = [
            Refusal::UnknownId,
            Refusal::NotKnown,
            Refusal::KindNotAllowed,
            Refusal::NeedsSecretClass,
            Refusal::NotActive,
            Refusal::NotPaired,
            Refusal::AlreadyPaired,
            Refusal::WifiDisabled,
            Refusal::HardwareBlocked,
            Refusal::NotPowered,
            Refusal::NothingToScan,
            Refusal::NoSuchProfile,
            Refusal::NothingToCycle,
        ];
        let refused: HashSet<&str> = refusals
            .into_iter()
            .map(|r| failure_sentence(Failure::Refused(r)))
            .collect();
        assert_eq!(refused.len(), refusals.len());
    }
}
