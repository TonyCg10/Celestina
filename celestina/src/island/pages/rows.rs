//! The action rows of the connectivity pages (network, Bluetooth, power):
//! one keyed [`Line`] per thing, with at most one action, the request's
//! state (pending, or the sentence of its failure) and an optional note
//! row beneath it. A page builds its lines once ([`fit`] bounds them to what
//! the surface can draw) and both its view ([`list`]) and its
//! `action_for` read that one list, so a node can only ask for what the page
//! drew for it.

use celestina_app::{
    controls::{
        button, check_capsule_mark, icon_button, icon_toggle_glyph, ButtonKind, Label as IconLabel,
        ToggleGlyph,
    },
    ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_shell::connectivity::{Action, Failure, Refusal};
use celestina_tokens::generated::{control, icon, opacity};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent};

use super::NOTE_MAX_W;
use crate::{
    connectivity::state::RowStatus,
    copy,
    island::view::{centred, chrome_height, text_style},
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
    /// A check capsule showing `on`, dimmed when not `enabled`. It only
    /// draws: the row holding it is the control.
    Capsule {
        on: bool,
        enabled: bool,
    },
}

/// One row of a connectivity page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// The row's node. Its parts' keys derive from it.
    pub key: Key,
    /// What the parts' keys are derived from; unique per row of a page.
    pub tag: String,
    pub glyph: Glyph,
    /// The glyph that moves with the row's state and that state; when set
    /// it is drawn where `glyph` would be and replaces it. The row is the
    /// control: the glyph only draws.
    pub toggle: Option<(ToggleGlyph, bool)>,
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
            toggle: None,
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
}

impl Tall for Line {
    fn height(&self, theme: &Theme) -> f32 {
        self.units() as f32 * theme.row_height
    }
}

/// A section label's height: the preview's anatomy (28 px, its text on the
/// bottom edge).
pub const LABEL_H: f32 = 28.0;

/// The height of `label`: [`LABEL_H`], or the room for an icon button over
/// the bottom padding when it has a control at its edge, or the word that
/// replaces it while a scan runs (the label does not jump).
fn label_height(theme: &Theme, label: &Label) -> f32 {
    match label.aside {
        Aside::Control { .. } | Aside::Text(_) => {
            LABEL_H.max(control::ICON_BUTTON_SIZE + theme.spacing.xs)
        }
        _ => LABEL_H,
    }
}

/// What a section label shows at its trailing edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aside {
    Nothing,
    /// A word, such as "Searching...".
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

/// A section label: its text in the mini size, upper case and faint.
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
            Item::Label(label) => label_height(theme, label),
            Item::Notice(_) => notice_height(theme),
        }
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
            match line.trailing {
                Trailing::Capsule { .. } => line.detail = Some(copy::APPLYING.to_owned()),
                _ if line.toggle.is_some() => line.detail = Some(copy::APPLYING.to_owned()),
                _ => line.trailing = Trailing::Text(copy::APPLYING.to_owned(), Role::TextLo),
            }
            line.action = None;
        }
        RowStatus::Failed(failure) => {
            line.note = Some((failure_sentence(failure).to_owned(), Role::Danger));
        }
    }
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

/// How many rows of the page's content fit on a surface of `max_size`.
#[must_use]
pub fn room(theme: &Theme, max_size: (f32, f32)) -> usize {
    (free(theme, max_size) / theme.row_height).floor() as usize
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
    let fixed: f32 = top
        .iter()
        .chain(&bottom)
        .map(|item| item.height(theme))
        .sum();
    let mut out = Vec::new();
    if fixed > free {
        let mut used = 0.0;
        for item in top.into_iter().chain(bottom) {
            used += item.height(theme);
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
        let height = item.height(theme);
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
    chrome_height(theme) + items.iter().map(|item| item.height(theme)).sum::<f32>()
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

/// The glyph of `line` that moves with its state, in the icon box so the
/// titles line up. It sits dimmed while the row takes no input and waits for
/// nothing (`live` is false and no request is pending): held by the system.
/// Its own key derives from the row's.
fn toggle_view(line: &Line, glyph: ToggleGlyph, on: bool, live: bool, cx: &ViewCx<'_>) -> View {
    let pending = line.detail.as_deref() == Some(copy::APPLYING);
    glyph_slot(
        sub(&line.tag, "glyph-box"),
        sub(&line.tag, "glyph"),
        (glyph, on),
        live || pending,
        cx,
    )
}

/// The icon box of a row whose glyph moves with its state: `key` is the
/// glyph's node, `box_key` the box's. The glyph is dimmed when not `live`.
pub fn glyph_slot(
    box_key: Key,
    key: Key,
    (glyph, on): (ToggleGlyph, bool),
    live: bool,
    cx: &ViewCx<'_>,
) -> View {
    let moving = icon_toggle_glyph(key, glyph, on, icon::MD, cx);
    let moving = if live {
        moving
    } else {
        moving.opacity(opacity::DISABLED)
    };
    let mut box_ = centred(view::row(box_key)).size(GLYPH, GLYPH);
    box_.style.justify_content = JustifyContent::CENTER;
    box_.child(moving)
}

/// `cx` is the controls' context; a list drawn without one (a step's head)
/// has no moving glyph and no capsule, only what is static.
fn row_view(theme: &Theme, line: &Line, live: bool, cx: Option<&ViewCx<'_>>) -> View {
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
        Trailing::Capsule { on, enabled } => {
            cx.map(|cx| check_capsule_mark(line.key, sub(&line.tag, "capsule"), *on, *enabled, cx))
        }
    };
    let lead = match (line.toggle, cx) {
        (Some((glyph, on)), Some(cx)) => toggle_view(line, glyph, on, live, cx),
        _ => glyph_view(line),
    };
    let mut row = centred(view::row(line.key))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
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
        .height(theme.row_height)
        .padding_xy(theme.spacing.md + GLYPH + theme.spacing.md, 0.0)
        .child(
            view::text(
                sub(&line.tag, "note-text"),
                text,
                text_style(theme.type_scale.caption, Weight::Regular, false, role),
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
    cx: Option<&ViewCx<'_>>,
) -> impl Iterator<Item = View> {
    let note = line
        .note
        .as_ref()
        .map(|(text, role)| note_view(theme, line, text, *role));
    let live = line.action.is_some() || opens(line);
    std::iter::once(row_view(theme, line, live, cx)).chain(note)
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
pub fn list(theme: &Theme, key: Key, cx: &ViewCx<'_>, lines: &[Line]) -> View {
    view::col(key).children(
        lines
            .iter()
            .flat_map(|line| line_views(theme, line, &|_| false, Some(cx))),
    )
}

/// [`list`] for rows that only show: no moving glyph and no capsule, so no
/// controls' context.
#[must_use]
pub fn static_list(theme: &Theme, key: Key, lines: &[Line]) -> View {
    view::col(key).children(
        lines
            .iter()
            .flat_map(|line| line_views(theme, line, &|_| false, None)),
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
    view::col(key).children(items.iter().flat_map(|item| -> Vec<View> {
        match item {
            Item::Row(line) => line_views(theme, line, opens, Some(cx)).collect(),
            Item::Label(label) => vec![label_view(theme, cx, label)],
            Item::Notice(notice) => vec![notice_view(theme, cx, notice)],
        }
    }))
}

fn label_view(theme: &Theme, cx: &ViewCx<'_>, label: &Label) -> View {
    let mut row = view::row(sub(&label.tag, "label"))
        .height(label_height(theme, label))
        .padding_sides(0.0, theme.spacing.md, theme.spacing.xs);
    row.style.align_items = AlignItems::FLEX_END;
    let aside = match &label.aside {
        Aside::Nothing => None,
        Aside::Text(text) => Some(view::text(
            sub(&label.tag, "aside"),
            text,
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        )),
        Aside::Control {
            key,
            icon,
            label,
            action,
        } => Some(icon_button(
            *key,
            icon,
            IconLabel::new(label),
            action.is_some(),
            cx,
        )),
    };
    row.child(
        view::text(
            sub(&label.tag, "text"),
            &label.text.to_uppercase(),
            text_style(
                theme.type_scale.mini,
                Weight::Regular,
                false,
                Role::TextFaint,
            ),
        )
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
        let h = chrome_height(&theme) + rows as f32 * theme.row_height;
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

    use std::time::{Duration, Instant};

    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_ui::ViewKind;

    /// A row whose glyph moves, with nothing at its trailing edge.
    fn toggled(tag: &str, on: bool, action: Option<Action>) -> Line {
        Line {
            toggle: Some((ToggleGlyph::Wifi, on)),
            glyph: Glyph::Icon("wifi"),
            action,
            ..Line::text(tag, tag, Role::TextHi)
        }
    }

    /// A row that ends with a check capsule.
    fn capsuled(tag: &str, on: bool, enabled: bool, action: Option<Action>) -> Line {
        Line {
            trailing: Trailing::Capsule { on, enabled },
            action,
            ..Line::text(tag, tag, Role::TextHi)
        }
    }

    fn drawn(lines: &[Line]) -> View {
        let theme = Theme::dark();
        crate::island::pages::at_rest(&theme, |cx| list(&theme, Key::named("rows"), cx, lines))
    }

    fn all(v: &View) -> Vec<&View> {
        let mut out = Vec::new();
        let mut stack = vec![v];
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(n.children.iter().rev());
        }
        out
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        all(v).into_iter().find(|n| n.key == key)
    }

    #[test]
    fn wifi_bluetooth_and_dnd_rows_lead_with_a_moving_glyph_and_no_trailing_switch() {
        let theme = Theme::dark();
        let v = drawn(&[toggled("t", true, Some(Action::SetWifiEnabled(false)))]);
        let row = &v.children[0];
        assert_eq!(row.key, Key::named("t"));
        let lead = &row.children[0];
        assert_eq!(lead.key, sub("t", "glyph-box"));
        assert_eq!(lead.children[0].key, sub("t", "glyph"));
        assert!(matches!(lead.children[0].kind, ViewKind::Draw { .. }));
        assert_eq!(
            (
                lead.children[0].style.size.width,
                lead.children[0].style.size.height
            ),
            (
                taffy::Dimension::length(icon::MD),
                taffy::Dimension::length(icon::MD)
            ),
            "the glyph is 20 px"
        );
        assert_eq!(
            row.children.len(),
            2,
            "a glyph and the texts, nothing at the end"
        );
        assert!(find(&v, sub("t", "switch")).is_none());
        assert!(find(&v, sub("t", "capsule")).is_none());
        assert!(
            find(&v, sub("t", "icon")).is_none(),
            "the static icon is replaced"
        );
        assert_eq!(
            row.style.size.height,
            taffy::Dimension::length(theme.row_height)
        );
    }

    #[test]
    fn airplane_and_vpn_rows_end_with_a_check_capsule() {
        let theme = Theme::dark();
        for tag in ["net-airplane", "net:vpn"] {
            let v = drawn(&[capsuled(tag, true, true, Some(Action::SetAirplane(false)))]);
            let row = &v.children[0];
            let last = row.children.last().expect("a trailing capsule");
            assert_eq!(last.key, sub(tag, "capsule"), "{tag}");
            assert_eq!(
                (last.style.size.width, last.style.size.height),
                (
                    taffy::Dimension::length(
                        celestina_tokens::generated::control::CHECK_CAPSULE_WIDTH
                    ),
                    taffy::Dimension::length(
                        celestina_tokens::generated::control::CHECK_CAPSULE_HEIGHT
                    )
                ),
                "44 by 28"
            );
            assert!(!last.interactive && !last.focusable, "it only draws");
            assert!(find(&v, sub(tag, "switch")).is_none());
            assert_eq!(
                row.style.size.height,
                taffy::Dimension::length(theme.row_height)
            );
        }
    }

    #[test]
    fn a_held_row_takes_no_click_and_no_focus_and_dims_its_glyph() {
        let held = drawn(&[toggled("t", false, None), capsuled("c", true, false, None)]);
        let (t, c) = (&held.children[0], &held.children[1]);
        assert!(!t.interactive && !t.focusable && !c.interactive && !c.focusable);
        let glyph = find(&held, sub("t", "glyph")).expect("glyph");
        assert_eq!(glyph.opacity, opacity::DISABLED);
        let capsule = find(&held, sub("c", "capsule")).expect("capsule");
        assert_eq!(capsule.opacity, opacity::DISABLED);
        let live = drawn(&[
            toggled("t", false, Some(Action::SetWifiEnabled(true))),
            capsuled("c", true, true, Some(Action::SetAirplane(false))),
        ]);
        assert_eq!(find(&live, sub("t", "glyph")).expect("glyph").opacity, 1.0);
        assert_eq!(
            find(&live, sub("c", "capsule")).expect("capsule").opacity,
            1.0
        );
    }

    #[test]
    fn a_pending_row_keeps_its_glyph_and_capsule_undimmed() {
        let mut glyph = toggled("t", true, Some(Action::SetWifiEnabled(false)));
        let mut capsule = capsuled("c", true, true, Some(Action::SetAirplane(false)));
        apply_status(&mut glyph, RowStatus::Pending);
        apply_status(&mut capsule, RowStatus::Pending);
        let v = drawn(&[glyph, capsule]);
        assert!(!v.children[0].interactive, "it takes no second click");
        assert_eq!(find(&v, sub("t", "glyph")).expect("glyph").opacity, 1.0);
        assert_eq!(find(&v, sub("c", "capsule")).expect("capsule").opacity, 1.0);
    }

    /// Builds `lines` over `surface` at `now`.
    fn build_on(
        surface: &ControlSurface,
        theme: &Theme,
        reduced: bool,
        lines: &[Line],
        now: Instant,
    ) -> View {
        let tree = celestina_ui::Tree::new(reduced, theme);
        let look = SurfaceLook {
            theme,
            size: crate::island::state::PAGE_SIZE,
            text_scale: 1.0,
            reduced_motion: reduced,
        };
        surface.build(&look, &tree, now, |cx| {
            list(theme, Key::named("rows"), cx, lines)
        })
    }

    #[test]
    fn the_glyph_on_off_follows_the_state_and_animates_on_a_change() {
        let theme = Theme::dark();
        let off = [toggled("t", false, Some(Action::SetWifiEnabled(true)))];
        let on = [toggled("t", true, Some(Action::SetWifiEnabled(false)))];
        let shape = |v: &View| find(v, sub("t", "glyph")).expect("glyph").kind.clone();
        for reduced in [true, false] {
            let surface = ControlSurface::new();
            let t0 = Instant::now();
            let at_off = build_on(&surface, &theme, reduced, &off, t0);
            let mut t = t0 + Duration::from_millis(16);
            let first_on = build_on(&surface, &theme, reduced, &on, t);
            if reduced {
                assert_ne!(shape(&at_off), shape(&first_on), "on at once");
            }
            assert_eq!(
                surface.is_animating(t),
                !reduced,
                "moving unless motion is reduced (reduced: {reduced})"
            );
            let mut landed = first_on;
            while t < t0 + Duration::from_millis(2_000) {
                t += Duration::from_millis(16);
                landed = build_on(&surface, &theme, reduced, &on, t);
            }
            assert!(!surface.is_animating(t), "landed (reduced: {reduced})");
            assert_ne!(shape(&at_off), shape(&landed), "the glyph follows on");
            let back = build_on(&surface, &theme, reduced, &off, t);
            assert_eq!(surface.is_animating(t), !reduced, "off again moves");
            if reduced {
                assert_ne!(shape(&landed), shape(&back), "and follows off again");
            }
        }
    }

    #[test]
    fn a_click_on_the_row_toggles_as_before() {
        let asked = Action::SetWifiEnabled(false);
        let lines = [
            toggled("t", true, Some(asked.clone())),
            capsuled("c", false, true, Some(Action::SetAirplane(true))),
        ];
        let v = drawn(&lines);
        for (row, line) in v.children.iter().zip(&lines) {
            assert_eq!(row.key, line.key, "the row keeps its key");
            assert!(row.interactive && row.focusable);
            assert_eq!(row.plate, Plate::Row);
            assert_eq!(action_of(&lines, row.key), line.action);
        }
        assert_eq!(action_of(&lines, Key::named("t")), Some(asked));
    }

    #[test]
    fn the_old_switch_knob_key_is_gone() {
        let knob = Key::named("switch-knob");
        let v = drawn(&[
            toggled("t", true, Some(Action::SetWifiEnabled(false))),
            capsuled("c", true, true, Some(Action::SetAirplane(false))),
        ]);
        assert!(find(&v, knob).is_none());
        let theme = Theme::dark();
        for state in [
            crate::island::menu::MenuState::default(),
            crate::island::menu::MenuState {
                do_not_disturb: true,
                dnd_held: false,
            },
        ] {
            let menu = crate::island::pages::at_rest(&theme, |cx| {
                crate::island::menu::view(&theme, state, cx)
            });
            assert!(find(&menu, knob).is_none());
        }
    }
}
