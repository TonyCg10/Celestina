//! The card an app's menu unfolds as under its row (CEL-D-016, design §5.6):
//! the hidden-apps window's, and later the Tray page's. [`MenuCard`] holds the
//! item, the [`MenuPane`] once the app has answered and the card's own
//! [`Unfold`] (unfold on a spring with its content blurring in, fold,
//! retarget when a drill-in changes the height); [`RowBlurs`] holds how
//! blurred the other rows are while a card is open, and
//! [`paint_rows_and_card`] paints them so, with the card apart. The
//! workspaces list's unfolded row (CEL-D-027) shares the unfold and the
//! painting. The holder (the window, the page) owns the list and the rows'
//! looks; nothing here knows a window.

use std::time::{Duration, Instant};

use celestina_paint::{MotionMs, Painter, Rect, Theme};
use celestina_tokens::generated::motion;
use celestina_ui::{Easing, Key, Tree, ONE_UI};

use celestina_wayland::InputEvent;

use super::{
    menu::{ShellEntry, XKB_KEY_ESCAPE},
    pane::{MenuOutcome, MenuPane, PaneFrame},
    ItemId, MenuTree,
};
use crate::sheet::translated;

/// The most the card's unfold spring overshoots: a stronger bounce would run
/// past the surface's slack.
const UNFOLD_OVERSHOOT: f32 = 1.15;
/// The blur of the card's content at the start of the unfold and the end of
/// the fold, in logical px.
const CONTENT_BLUR: f32 = 12.0;
/// The space above and below an open card (2 and 4 px).
pub(crate) const MARGINS: f32 = 6.0;

/// The blur of a row `distance` rows from the open one, in logical px: the
/// nearest row stays almost sharp and each further one blurs more, up to the
/// fourth (CEL-D-028).
#[must_use]
pub(crate) fn blur_level(distance: usize) -> f32 {
    match distance {
        0 => 0.0,
        1 => 0.3,
        2 => 1.3,
        3 => 3.3,
        _ => 6.0,
    }
}

/// The opacity of a row `distance` rows from the open one: it falls 12.5
/// points a row after the first, down to half.
#[must_use]
pub(crate) fn row_opacity(distance: usize) -> f32 {
    match distance {
        0 => 1.0,
        1 => 0.98,
        2 => 0.855,
        3 => 0.73,
        4 => 0.605,
        _ => 0.5,
    }
}

/// The room a card has in a window of at most `max_h` that also holds
/// `list_h` of rows, less the margins around the box. The Tray page passes
/// the rows above the card; the hidden-apps window, which scrolls, only the
/// card's own row and the room it keeps around the two.
#[must_use]
pub(crate) fn card_cap(max_h: f32, list_h: f32) -> f32 {
    (max_h - list_h - MARGINS).max(0.0)
}

/// How one row of a list is blurred: its sigma in logical px and its opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RowBlur {
    sigma: f32,
    opacity: f32,
}

impl RowBlur {
    const SHARP: RowBlur = RowBlur {
        sigma: 0.0,
        opacity: 1.0,
    };

    fn at_distance(distance: usize) -> RowBlur {
        RowBlur {
            sigma: blur_level(distance),
            opacity: row_opacity(distance),
        }
    }
}

/// How blurred and faded each row of a list is, moving over the menu's rows
/// step from where it is.
#[derive(Clone, Debug, Default)]
pub(crate) struct RowBlurs {
    from: Vec<RowBlur>,
    to: Vec<RowBlur>,
    start: Option<Instant>,
    /// How long the move under way takes.
    time: Duration,
}

impl RowBlurs {
    /// The look of row `index` while it moves.
    fn moving(&self, index: usize, now: Instant) -> RowBlur {
        let to = self.to.get(index).copied().unwrap_or(RowBlur::SHARP);
        let Some(start) = self.start else {
            return to;
        };
        let from = self.from.get(index).copied().unwrap_or(RowBlur::SHARP);
        let t = now.saturating_duration_since(start).as_secs_f32() / self.time.as_secs_f32();
        let k = if self.time.is_zero() {
            1.0
        } else {
            ONE_UI.eval(t)
        };
        RowBlur {
            sigma: from.sigma + (to.sigma - from.sigma) * k,
            opacity: from.opacity + (to.opacity - from.opacity) * k,
        }
    }

    /// Blurs and fades the `count` rows by their distance from the row
    /// `open` (none when `None`: all sharp), from the look each has at `now`.
    /// Under `reduced` motion they change at once.
    pub(crate) fn set_open(
        &mut self,
        open: Option<usize>,
        count: usize,
        reduced: bool,
        ladder: &MotionMs,
        now: Instant,
    ) {
        let to: Vec<RowBlur> = (0..count)
            .map(|i| open.map_or(RowBlur::SHARP, |o| RowBlur::at_distance(i.abs_diff(o))))
            .collect();
        if to == self.to {
            return;
        }
        self.from = (0..count).map(|i| self.moving(i, now)).collect();
        self.to = to;
        self.time = ladder.ms(motion::MENU_ROWS_MS);
        self.start = (!reduced).then_some(now);
    }

    /// The blur and the opacity of row `index` at `now`.
    #[must_use]
    pub(crate) fn look(&self, index: usize, now: Instant) -> (f32, f32) {
        let look = self.moving(index, now);
        (look.sigma, look.opacity)
    }

    /// Whether the rows are still moving.
    #[must_use]
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|s| now.saturating_duration_since(s) < self.time)
    }
}

/// A length moving from `from` to `to`.
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    to: f32,
    start: Instant,
    dur: Duration,
    ease: Easing,
}

impl Glide {
    fn at(h: f32) -> Glide {
        Glide {
            from: h,
            to: h,
            start: Instant::now(),
            dur: Duration::ZERO,
            ease: Easing::Bezier(ONE_UI),
        }
    }

    fn progress(&self, now: Instant) -> f32 {
        if self.dur.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f32() / self.dur.as_secs_f32())
            .clamp(0.0, 1.0)
    }

    fn value(&self, now: Instant) -> f32 {
        self.from + (self.to - self.from) * self.ease.eval(self.progress(now))
    }

    /// Whether it is still on its way (the instant it arrives counts).
    fn moving(&self, now: Instant) -> bool {
        !self.dur.is_zero() && now <= self.start + self.dur
    }
}

/// Where an unfold is in its motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fold {
    /// Nothing to show: never opened, or folded away.
    Closed,
    /// Unfolding since this instant, then at rest.
    Open(Instant),
    /// Folding since this instant.
    Folding(Instant),
}

/// A card's pane-free motion: its box unfolds on the open spring with its
/// content blurring in, retargets on `ONE_UI` and folds on `ONE_UI` with the
/// content blurring out. The tray's [`MenuCard`] and the workspaces list's
/// unfolded row (CEL-D-027) each hold one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unfold {
    fold: Fold,
    height: Glide,
    reduced: bool,
    /// How long an unfold and a fold take.
    time: Duration,
}

impl Unfold {
    /// An unfold that shows nothing.
    #[must_use]
    pub(crate) fn closed() -> Unfold {
        Unfold {
            fold: Fold::Closed,
            height: Glide::at(0.0),
            reduced: false,
            time: Duration::ZERO,
        }
    }

    /// Unfolds from 0 to `to` over the slow step, overshooting by `bounce`
    /// up to [`UNFOLD_OVERSHOOT`]; at once under `reduced` motion.
    pub(crate) fn open(
        &mut self,
        to: f32,
        reduced: bool,
        ladder: &MotionMs,
        bounce: f32,
        now: Instant,
    ) {
        self.reduced = reduced;
        self.time = ladder.slow_time();
        self.fold = Fold::Open(now);
        self.height = if reduced {
            Glide::at(to)
        } else {
            Glide {
                from: 0.0,
                to,
                start: now,
                dur: self.time,
                ease: Easing::OutBack(bounce.min(UNFOLD_OVERSHOOT)),
            }
        };
    }

    /// Moves an open unfold's height to `to` on `ONE_UI` over `dur` from
    /// where it is; at once under reduced motion. Nothing when not open.
    pub(crate) fn retarget(&mut self, to: f32, dur: Duration, now: Instant) {
        if !self.is_open() {
            return;
        }
        self.height = if self.reduced {
            Glide::at(to)
        } else {
            Glide {
                from: self.height.value(now),
                to,
                start: now,
                dur,
                ease: Easing::Bezier(ONE_UI),
            }
        };
    }

    /// Folds: the height goes to 0 on `ONE_UI` over the slow step with the content
    /// blurring out. Under reduced motion, or when not open, at once.
    pub(crate) fn fold(&mut self, now: Instant) {
        match self.fold {
            Fold::Open(_) if !self.reduced => {
                self.height = Glide {
                    from: self.height.value(now),
                    to: 0.0,
                    start: now,
                    dur: self.time,
                    ease: Easing::Bezier(ONE_UI),
                };
                self.fold = Fold::Folding(now);
            }
            Fold::Open(_) => self.fold = Fold::Closed,
            Fold::Folding(_) | Fold::Closed => {}
        }
    }

    /// The box height at `now`.
    #[must_use]
    pub(crate) fn height(&self, now: Instant) -> f32 {
        match self.fold {
            Fold::Closed => 0.0,
            Fold::Open(_) | Fold::Folding(_) => self.height.value(now).max(0.0),
        }
    }

    /// The content's opacity and blur at `now`.
    #[must_use]
    pub(crate) fn content(&self, now: Instant) -> (f32, f32) {
        let t = |start: Instant| {
            if self.time.is_zero() {
                return 1.0;
            }
            (now.saturating_duration_since(start).as_secs_f32() / self.time.as_secs_f32())
                .clamp(0.0, 1.0)
        };
        match self.fold {
            Fold::Closed => (0.0, 0.0),
            Fold::Open(_) if self.reduced => (1.0, 0.0),
            Fold::Open(start) => {
                let t = t(start);
                let blur = if t >= 1.0 {
                    0.0
                } else {
                    CONTENT_BLUR * (1.0 - ONE_UI.eval(t))
                };
                (((t - 0.12) / 0.5).clamp(0.0, 1.0), blur)
            }
            Fold::Folding(start) => {
                let t = t(start);
                ((1.0 - t / 0.6).clamp(0.0, 1.0), CONTENT_BLUR * t)
            }
        }
    }

    /// Whether it is open (not folding, not closed).
    #[must_use]
    pub(crate) fn is_open(&self) -> bool {
        matches!(self.fold, Fold::Open(_))
    }

    /// Whether it is folding.
    fn is_folding(&self) -> bool {
        matches!(self.fold, Fold::Folding(_))
    }

    /// Whether nothing is left of it at `now`.
    #[must_use]
    pub(crate) fn gone(&self, now: Instant) -> bool {
        match self.fold {
            Fold::Closed => true,
            Fold::Folding(start) => now.saturating_duration_since(start) >= self.time,
            Fold::Open(_) => false,
        }
    }

    /// Whether its height is moving at `now` (the instant it arrives counts).
    #[must_use]
    pub(crate) fn moving(&self, now: Instant) -> bool {
        !matches!(self.fold, Fold::Closed) && self.height.moving(now)
    }

    /// Whether it is open and at rest at `now`.
    #[must_use]
    pub(crate) fn landed(&self, now: Instant) -> bool {
        self.is_open() && !self.moving(now)
    }

    /// How long it has been unfolding at `now`: `None` when it is not open
    /// or opened at once.
    fn since_open(&self, now: Instant) -> Option<Duration> {
        match self.fold {
            Fold::Open(start) if !self.reduced => Some(now.saturating_duration_since(start)),
            Fold::Open(_) | Fold::Folding(_) | Fold::Closed => None,
        }
    }
}

/// One app's menu under its row.
pub(crate) struct MenuCard {
    /// The app's place in the list the row is of.
    row: usize,
    item: ItemId,
    keyboard: bool,
    pane: Option<MenuPane>,
    /// The app has not answered: no pane, no height.
    waiting: bool,
    unfold: Unfold,
    /// The height the pane wants (the unfold's target while open).
    wanted: f32,
    /// The tallest the card gets: the pane scrolls past it.
    cap: f32,
    /// How long a drill-in takes to retarget the height.
    retarget: Duration,
}

impl std::fmt::Debug for MenuCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuCard")
            .field("row", &self.row)
            .field("item", &self.item)
            .field("waiting", &self.waiting)
            .field("unfold", &self.unfold)
            .finish_non_exhaustive()
    }
}

impl MenuCard {
    /// The card of `item`, the app of row `row`, while the app has not
    /// answered. `keyboard` asks for the first entry focused on arrival.
    #[must_use]
    pub(crate) fn waiting(row: usize, item: ItemId, keyboard: bool) -> MenuCard {
        MenuCard {
            row,
            item,
            keyboard,
            pane: None,
            waiting: true,
            unfold: Unfold::closed(),
            wanted: 0.0,
            cap: 0.0,
            retarget: Duration::ZERO,
        }
    }

    /// Takes in the app's menu: unfolds the card to the pane's height (at
    /// most `cap`) when it was waiting, and shows the republish in place
    /// when it is open. A folding or gone card takes nothing. Whether the
    /// look changed.
    pub(crate) fn arrive(
        &mut self,
        theme: &Theme,
        tree: MenuTree,
        shell: Option<ShellEntry>,
        frame: PaneFrame,
        cap: f32,
        reduced: bool,
        now: Instant,
    ) -> bool {
        if self.waiting {
            self.waiting = false;
            self.retarget = celestina_ui::Motion::Normal.duration(&theme.motion);
            let mut pane = MenuPane::new(theme, tree, shell, frame, cap, reduced, now);
            if self.keyboard {
                pane.focus_first();
            }
            self.cap = cap;
            self.wanted = pane.size().1;
            self.pane = Some(pane);
            self.unfold
                .open(self.wanted, reduced, &theme.motion, theme.overshoot, now);
            return true;
        }
        if !self.unfold.is_open() {
            return false;
        }
        self.set_cap(cap, now);
        let changed = self
            .pane
            .as_mut()
            .is_some_and(|pane| pane.replace(tree, shell, now));
        self.sync_target(now);
        changed
    }

    /// Follows the pane's height (a drill-in or a republish changed it): the
    /// card's height retargets on `ONE_UI` over 200 ms from where it is.
    pub(crate) fn sync_target(&mut self, now: Instant) {
        if !self.unfold.is_open() {
            return;
        }
        let Some(want) = self
            .pane
            .as_ref()
            .map(|pane| pane.content_h().min(self.cap))
        else {
            return;
        };
        if (want - self.wanted).abs() <= 0.01 {
            return;
        }
        self.wanted = want;
        self.unfold.retarget(want, self.retarget, now);
    }

    /// Folds the card: its height goes to 0 on `ONE_UI` over 350 ms with the
    /// content blurring out. A card that is not open yet, or under reduced
    /// motion, goes at once.
    pub(crate) fn fold(&mut self, now: Instant) {
        if self.waiting {
            self.waiting = false;
        } else {
            self.unfold.fold(now);
        }
    }

    /// Whether nothing is left of the card at `now`.
    #[must_use]
    pub(crate) fn gone(&self, now: Instant) -> bool {
        !self.waiting && self.unfold.gone(now)
    }

    /// The card's box height at `now`, the margins not included.
    #[must_use]
    pub(crate) fn box_height(&self, now: Instant) -> f32 {
        self.unfold.height(now)
    }

    /// The content's opacity and blur at `now`.
    #[must_use]
    pub(crate) fn content(&self, now: Instant) -> (f32, f32) {
        self.unfold.content(now)
    }

    /// The pane while the card is open and takes input.
    pub(crate) fn pane_mut(&mut self) -> Option<&mut MenuPane> {
        if self.unfold.is_open() {
            self.pane.as_mut()
        } else {
            None
        }
    }

    /// The pane while the card is open.
    #[must_use]
    pub(crate) fn pane_ref(&self) -> Option<&MenuPane> {
        if self.unfold.is_open() {
            self.pane.as_ref()
        } else {
            None
        }
    }

    /// The pane while it is on screen (open or folding).
    pub(crate) fn pane_shown(&self) -> Option<&MenuPane> {
        if self.shown() {
            self.pane.as_ref()
        } else {
            None
        }
    }

    /// The pane while it is on screen (open or folding): what is laid out
    /// and painted.
    pub(crate) fn pane_shown_mut(&mut self) -> Option<&mut MenuPane> {
        if self.shown() {
            self.pane.as_mut()
        } else {
            None
        }
    }

    /// The item whose menu this is.
    #[must_use]
    pub(crate) fn item(&self) -> &ItemId {
        &self.item
    }

    /// The row the card hangs from.
    #[must_use]
    pub(crate) fn row(&self) -> usize {
        self.row
    }

    /// Moves the card to `row`: its app's place in the list changed.
    pub(crate) fn set_row(&mut self, row: usize) {
        self.row = row;
    }

    /// Takes the room the list leaves now: the pane scrolls past it, and an
    /// open card's height glides to it when the menu is taller. A waiting
    /// card keeps it for the answer.
    pub(crate) fn set_cap(&mut self, cap: f32, now: Instant) {
        let cap = if cap.is_finite() { cap.max(0.0) } else { 0.0 };
        if (cap - self.cap).abs() <= 0.01 {
            return;
        }
        self.cap = cap;
        if let Some(pane) = self.pane.as_mut() {
            pane.set_max_h(cap);
        }
        self.sync_target(now);
    }

    /// The height the card's box is heading to: its menu's, at most the cap.
    #[must_use]
    pub(crate) fn target_height(&self) -> f32 {
        self.wanted
    }

    /// Whether the room the list leaves can show a box at all: a card
    /// without it takes no key.
    #[must_use]
    pub(crate) fn has_room(&self) -> bool {
        self.cap > 1.0
    }

    /// Whether the card is in its first unfold at `now` (the instant it ends
    /// counts): its box grows from 0 to the pane's height.
    #[must_use]
    pub(crate) fn unfolding(&self, now: Instant) -> bool {
        self.unfold
            .since_open(now)
            .is_some_and(|d| d <= self.unfold.time)
    }

    /// Whether the app has not answered yet.
    #[must_use]
    pub(crate) fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// Whether the card is open (answered, not folding): what the Island
    /// holds the item for.
    #[must_use]
    pub(crate) fn is_open(&self) -> bool {
        self.unfold.is_open()
    }

    /// Whether the pane is on screen: open or folding.
    fn shown(&self) -> bool {
        self.unfold.is_open() || self.unfold.is_folding()
    }

    /// Whether the card holds its item's menu: waiting or open.
    #[must_use]
    pub(crate) fn held(&self) -> bool {
        self.is_waiting() || self.is_open()
    }

    /// Whether the card's height is moving at `now` (the window's glass
    /// follows it frame by frame, with no resize morph).
    #[must_use]
    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.unfold.moving(now)
    }

    /// Whether a frame is due: the height moves, the content blurs or the
    /// pane animates.
    #[must_use]
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        let content = self.unfold.is_folding()
            || self
                .unfold
                .since_open(now)
                .is_some_and(|d| d < self.unfold.time);
        self.moving(now)
            || content
            || (self.shown()
                && self
                    .pane
                    .as_ref()
                    .is_some_and(|pane| pane.is_animating(now)))
    }
}

/// The least blur of a card's content worth an offscreen layer, logical px.
const MIN_CARD_BLUR_PX: f32 = 0.05;

/// Paints the open card's content in its `rect` (the box the holder's tree
/// laid out, at its painted place): clipped to the box's corners `radius`,
/// under the card's opacity and blur at `now`. Nothing for a card with no
/// pane on screen or no height.
pub(crate) fn paint_card_content(
    painter: &mut Painter,
    card: &mut MenuCard,
    rect: Rect,
    radius: f32,
    now: Instant,
) {
    let (alpha, blur) = card.content(now);
    let Some(pane) = card.pane_shown_mut() else {
        return;
    };
    if alpha <= 0.0 || rect.h <= 1.0 {
        return;
    }
    painter.push_clip(rect, radius);
    painter.push_state();
    painter.opacity(alpha);
    let mut draw = |p: &mut Painter| {
        p.push_state();
        p.translate(rect.x, rect.y);
        pane.paint(p, now);
        p.pop_state();
    };
    if blur > MIN_CARD_BLUR_PX {
        painter.blurred(grown(rect, 3.0 * blur), blur, &mut draw);
    } else {
        draw(painter);
    }
    painter.pop_state();
    painter.pop_clip();
}

/// An unfolded card painted apart from its holder's tree: its node `key`
/// alone, clipped to `clip` with corners `radius`, at `opacity`, blurred by
/// `blur` logical px.
pub(crate) struct CardPaint {
    pub key: Key,
    pub clip: Rect,
    pub radius: f32,
    pub opacity: f32,
    pub blur: f32,
}

/// Whether a row `(key, sigma, opacity)` has a blur or a fade, so it is
/// painted apart from the tree.
fn painted_apart((_, sigma, opacity): (Key, f32, f32)) -> bool {
    sigma > 0.0 || opacity < 1.0
}

/// The keys the tree pass leaves out: the rows with a blur or a fade, then
/// the card's.
fn hidden_keys(rows: &[(Key, f32, f32)], card: Option<&CardPaint>) -> Vec<Key> {
    rows.iter()
        .filter(|&&row| painted_apart(row))
        .map(|r| r.0)
        .chain(card.map(|c| c.key))
        .collect()
}

/// Paints `tree` with the rows `rows` blurred and the `card` apart: each row
/// is `(row key, sigma, opacity)`. The tree is painted without the blurred
/// rows and the card; each such row is painted alone through
/// [`Painter::blurred`] over its rect grown by 3 sigma, at its opacity (a
/// row with no blur and full opacity is painted with the rest); then the
/// card's node alone, clipped to its corners, at its opacity, blurred over
/// its clip grown by 3 blur when the blur is worth a layer. Nothing of a
/// card with no opacity or a clip 1 px tall or less.
pub(crate) fn paint_rows_and_card(
    tree: &mut Tree,
    painter: &mut Painter,
    now: Instant,
    rows: &[(Key, f32, f32)],
    card: Option<CardPaint>,
) {
    let hidden = hidden_keys(rows, card.as_ref());
    tree.paint_hiding(painter, now, &hidden);
    for &(key, sigma, opacity) in rows.iter().filter(|&&row| painted_apart(row)) {
        let Some(id) = tree.node_by_key(key) else {
            continue;
        };
        let rect = tree.painted_rect(id, now);
        painter.push_state();
        painter.opacity(opacity.clamp(0.0, 1.0));
        painter.blurred(grown(rect, 3.0 * sigma), sigma, &mut |p| {
            tree.paint_node(p, now, key);
        });
        painter.pop_state();
    }
    let Some(card) = card else {
        return;
    };
    if card.opacity <= 0.0 || card.clip.h <= 1.0 {
        return;
    }
    painter.push_clip(card.clip, card.radius);
    painter.push_state();
    painter.opacity(card.opacity.clamp(0.0, 1.0));
    if card.blur > MIN_CARD_BLUR_PX {
        painter.blurred(grown(card.clip, 3.0 * card.blur), card.blur, &mut |p| {
            tree.paint_node(p, now, card.key);
        });
    } else {
        tree.paint_node(painter, now, card.key);
    }
    painter.pop_state();
    painter.pop_clip();
}

/// Paints `tree` with the rows `rows` blurred: [`paint_rows_and_card`]
/// with no card.
pub(crate) fn paint_with_row_blur(
    tree: &mut Tree,
    painter: &mut Painter,
    now: Instant,
    rows: &[(Key, f32, f32)],
) {
    paint_rows_and_card(tree, painter, now, rows, None);
}

/// `rect` grown by `by` on every side.
fn grown(rect: Rect, by: f32) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        w: rect.w + 2.0 * by,
        h: rect.h + 2.0 * by,
    }
}

/// The card a list shows under the row of the app at `index`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardView {
    /// The app's place in the tray's list: its row's key carries it.
    pub index: usize,
    /// Whether the card holds its app's menu (waiting or open): the row
    /// shows its grey. A folding card does not.
    pub held: bool,
    /// Whether the app has answered and the card is open: the row then shows
    /// its title in semibold.
    pub answered: bool,
    /// The box's height now; a box of 1 px or less is not shown.
    pub box_h: f32,
    /// The box's width: its menu's, which grows for a label its first
    /// width cuts; 0 while the app has not answered.
    pub w: f32,
    /// The most rows the list draws while the box shows (`usize::MAX`: all
    /// of them). A list that cannot hold the rows under the box and the box
    /// leaves the last ones out.
    pub rows: usize,
}

impl CardView {
    /// Whether the holder has the box in it.
    pub(crate) fn shown(&self) -> bool {
        self.box_h > 1.0
    }
}

/// What toggling an app's card did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardToggle {
    /// A waiting card hangs from the row now: the app is to be asked for
    /// its menu.
    Asked,
    /// The row's card was open (or waiting) and folds.
    Folded,
}

/// What the card did with an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum CardInput {
    /// The event is the list's.
    List,
    /// The card took it (a waiting card folded on Escape).
    Taken,
    /// The open card's pane took it and said this; a `Close` has folded the
    /// card already.
    Pane(MenuOutcome),
}

/// The app menu card of a list of app rows (the hidden-apps window, the Tray
/// page), with the other rows' blur and whether the pointer is over its
/// pane. The holder owns the rows, the tree and what an outcome means.
#[derive(Debug, Default)]
pub(crate) struct CardSlot {
    card: Option<MenuCard>,
    blurs: RowBlurs,
    /// The pointer is over the card's pane.
    hot: bool,
}

impl CardSlot {
    /// The card, whatever phase it is in.
    #[must_use]
    pub(crate) fn card(&self) -> Option<&MenuCard> {
        self.card.as_ref()
    }

    #[must_use]
    pub(crate) fn card_mut(&mut self) -> Option<&mut MenuCard> {
        self.card.as_mut()
    }

    /// The card while it holds its app's menu (waiting or open).
    #[must_use]
    pub(crate) fn held(&self) -> Option<&MenuCard> {
        self.card.as_ref().filter(|card| card.held())
    }

    /// The row of the card while it is open (the app answered): the rows
    /// blur by their distance from it. A waiting card keeps its press fill
    /// and a folding one lets the rows sharpen.
    #[must_use]
    pub(crate) fn open_row(&self) -> Option<usize> {
        self.card
            .as_ref()
            .filter(|card| card.is_open())
            .map(MenuCard::row)
    }

    /// Keeps the card on its app: `row_of` says where the list has the
    /// app's row now. The card moves there; an app with no row takes the card
    /// at once. Whether a card remains.
    pub(crate) fn follow(&mut self, row_of: impl FnOnce(&ItemId) -> Option<usize>) -> bool {
        let Some(card) = self.card.as_mut() else {
            return false;
        };
        match row_of(card.item()) {
            Some(row) => {
                card.set_row(row);
                true
            }
            None => {
                self.drop_card();
                false
            }
        }
    }

    /// The card as the list shows it at `now`, its box no taller than `cap`.
    #[must_use]
    pub(crate) fn view(&self, now: Instant, cap: f32) -> Option<CardView> {
        self.card.as_ref().map(|card| CardView {
            index: card.row(),
            held: card.held(),
            answered: card.is_open(),
            box_h: card.box_height(now).min(cap),
            // A folding card keeps its width until it is gone.
            w: card.pane_shown().map_or(0.0, |pane| pane.size().0),
            rows: usize::MAX,
        })
    }

    /// Hangs a waiting card from the row of the app at `index`, or folds the
    /// card that hangs there. Another app's card (waiting, open or folding)
    /// is removed at once.
    pub(crate) fn toggle(
        &mut self,
        index: usize,
        item: ItemId,
        keyboard: bool,
        now: Instant,
    ) -> CardToggle {
        if let Some(card) = self.card.as_mut() {
            if card.row() == index && card.held() {
                card.fold(now);
                return CardToggle::Folded;
            }
        }
        self.card = Some(MenuCard::waiting(index, item, keyboard));
        self.hot = false;
        CardToggle::Asked
    }

    /// Removes the card at once; whether there was one.
    pub(crate) fn drop_card(&mut self) -> bool {
        self.hot = false;
        self.card.take().is_some()
    }

    /// Blurs the rows by their distance from the held card's, at `open` of
    /// `count` rows (`None`: every row goes sharp).
    pub(crate) fn blur_rows(
        &mut self,
        open: Option<usize>,
        count: usize,
        reduced: bool,
        ladder: &MotionMs,
        now: Instant,
    ) {
        self.blurs.set_open(open, count, reduced, ladder, now);
    }

    /// The blur and opacity of the row at place `index` at `now` (tests).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn look(&self, index: usize, now: Instant) -> (f32, f32) {
        self.blurs.look(index, now)
    }

    /// Whether the card, its pane or the rows' blur need a frame at `now`.
    #[must_use]
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        self.blurs.is_animating(now) || self.card.as_ref().is_some_and(|c| c.is_animating(now))
    }

    /// Gives `ev` to the card: a waiting card folds on Escape; an open card
    /// takes every key, and the pointer and the wheel over `rect` (its box
    /// in the list's coordinates). `leave` ends the list's hover when the
    /// pointer enters the box.
    pub(crate) fn input(
        &mut self,
        ev: &InputEvent,
        rect: Option<Rect>,
        now: Instant,
        leave: &mut dyn FnMut(),
    ) -> CardInput {
        let Some(card) = self.card.as_mut() else {
            return CardInput::List;
        };
        if card.is_waiting() {
            if matches!(
                ev,
                InputEvent::Key { keysym, pressed: true, .. } if *keysym == XKB_KEY_ESCAPE
            ) {
                card.fold(now);
                return CardInput::Taken;
            }
            return CardInput::List;
        }
        if !card.is_open() || !card.has_room() {
            return CardInput::List;
        }
        match *ev {
            InputEvent::Key { .. } | InputEvent::KeyRepeat { .. } => {
                return CardInput::Pane(self.pane_event(ev, now));
            }
            InputEvent::Axis { x, y, .. }
            | InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. } => {
                if let Some(r) = rect.filter(|r| r.contains(x, y)) {
                    if !std::mem::replace(&mut self.hot, true) {
                        leave();
                    }
                    return CardInput::Pane(self.pane_event(&translated(ev, r.x, r.y), now));
                }
            }
            _ => {}
        }
        if std::mem::take(&mut self.hot) {
            self.pane_event(&InputEvent::PointerLeave, now);
        }
        CardInput::List
    }

    /// Gives `ev` (in the pane's coordinates) to the open card's pane; a
    /// `Close` (Escape at its root) folds the card.
    fn pane_event(&mut self, ev: &InputEvent, now: Instant) -> MenuOutcome {
        let Some(card) = self.card.as_mut() else {
            return MenuOutcome::Keep { changed: false };
        };
        let Some(outcome) = card.pane_mut().map(|pane| pane.input(ev, now)) else {
            return MenuOutcome::Keep { changed: false };
        };
        card.sync_target(now);
        if outcome == MenuOutcome::Close {
            card.fold(now);
        }
        outcome
    }

    /// Paints `tree` with its rows `rows` (each `(key, place)`) blurred by
    /// their distance from the card, then the card's content in the box
    /// keyed `card_key`, with corners of `radius`.
    pub(crate) fn paint(
        &mut self,
        tree: &mut Tree,
        painter: &mut Painter,
        now: Instant,
        rows: impl Iterator<Item = Key>,
        card_key: Key,
        radius: f32,
    ) {
        let looks: Vec<(Key, f32, f32)> = rows
            .enumerate()
            .map(|(pos, key)| {
                let (sigma, opacity) = self.blurs.look(pos, now);
                (key, sigma, opacity)
            })
            .collect();
        paint_with_row_blur(tree, painter, now, &looks);
        let (Some(id), Some(card)) = (tree.node_by_key(card_key), self.card.as_mut()) else {
            return;
        };
        let rect = tree.painted_rect(id, now);
        paint_card_content(painter, card, rect, radius, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::MenuEntry;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn item() -> ItemId {
        ItemId {
            bus_name: ":1.7".to_owned(),
            path: "/StatusNotifierItem".to_owned(),
        }
    }

    fn menu(n: i32) -> MenuTree {
        MenuTree {
            id: 0,
            entries: (1..=n)
                .map(|i| MenuEntry {
                    id: i,
                    label: format!("Entry {i}"),
                    enabled: true,
                    ..MenuEntry::default()
                })
                .collect(),
        }
    }

    fn open_card(n: i32, cap: f32, reduced: bool, now: Instant) -> MenuCard {
        let mut card = MenuCard::waiting(2, item(), false);
        assert!(card.is_waiting());
        assert_eq!(card.box_height(now), 0.0);
        assert!(card.arrive(
            &Theme::dark(),
            menu(n),
            None,
            PaneFrame::card(264.0),
            cap,
            reduced,
            now
        ));
        card
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn rows_blur_by_distance_with_their_opacity() {
        let levels: Vec<f32> = (0..7).map(blur_level).collect();
        assert_eq!(levels, [0.0, 0.3, 1.3, 3.3, 6.0, 6.0, 6.0]);
        let opacities: Vec<f32> = (0..7).map(row_opacity).collect();
        assert_eq!(opacities, [1.0, 0.98, 0.855, 0.73, 0.605, 0.5, 0.5]);
        // Row 1 of 7 open: distances 1, 0, 1, 2, 3, 4, 5.
        let t0 = Instant::now();
        let mut rows = RowBlurs::default();
        rows.set_open(Some(1), 7, true, &Theme::dark().motion, t0);
        let sigmas: Vec<f32> = (0..7).map(|i| rows.look(i, t0).0).collect();
        assert_eq!(sigmas, [0.3, 0.0, 0.3, 1.3, 3.3, 6.0, 6.0]);
        // The opacity follows the distance, not the blur: the last two rows
        // share a blur and differ in opacity.
        assert!(near(rows.look(5, t0).1, 0.605));
        assert!(near(rows.look(6, t0).1, 0.5));
        assert!(!rows.is_animating(t0), "reduced motion is at once");
    }

    #[test]
    fn row_blur_moves_over_160_ms_and_clears_on_fold() {
        let t0 = Instant::now();
        let mut rows = RowBlurs::default();
        rows.set_open(Some(0), 3, false, &Theme::dark().motion, t0);
        assert_eq!(rows.look(2, t0), (0.0, 1.0), "starts from sharp");
        assert!(rows.is_animating(t0 + ms(63)));
        let (sigma, opacity) = rows.look(2, t0 + ms(80));
        let k = ONE_UI.eval(0.5);
        assert!(near(sigma, 1.3 * k), "{sigma}");
        assert!(near(opacity, 1.0 - 0.145 * k), "{opacity}");
        assert!(near(rows.look(2, t0 + ms(160)).0, 1.3));
        assert!(!rows.is_animating(t0 + ms(160)));
        // The fold sharpens them from where they are, with the same curve.
        let t1 = t0 + ms(400);
        rows.set_open(None, 3, false, &Theme::dark().motion, t1);
        assert!(near(rows.look(2, t1).0, 1.3));
        let mid = rows.look(2, t1 + ms(80)).0;
        assert!(near(mid, 1.3 * (1.0 - k)), "{mid}");
        assert!(near(rows.look(2, t1 + ms(160)).0, 0.0));
        assert!(near(rows.look(2, t1 + ms(160)).1, 1.0));
        // Changing the target mid-way starts from the look it has.
        let mut rows = RowBlurs::default();
        rows.set_open(Some(0), 3, false, &Theme::dark().motion, t0);
        let here = rows.look(2, t0 + ms(80));
        rows.set_open(None, 3, false, &Theme::dark().motion, t0 + ms(80));
        let (sigma, opacity) = rows.look(2, t0 + ms(80));
        assert!(near(sigma, here.0) && near(opacity, here.1));
    }

    #[test]
    fn the_card_unfolds_on_the_spring_with_its_content_blurred_in() {
        let t0 = Instant::now();
        let card = open_card(3, 260.0, false, t0);
        // 3 rows of 40 and 4 px of padding over and under.
        let want = 3.0 * 40.0 + 8.0;
        let spring = Easing::OutBack(1.15);
        for n in [0u64, 31, 63, 110, 157, 220] {
            let t = n as f32 / 220.0;
            let h = card.box_height(t0 + ms(n));
            assert!(near(h, want * spring.eval(t)), "{n} ms: {h}");
        }
        assert!(card.box_height(t0 + ms(157)) > want, "it overshoots");
        let (op0, blur0) = card.content(t0);
        assert_eq!((op0, blur0), (0.0, 12.0));
        assert_eq!(card.content(t0 + ms(26)).0, 0.0, "opacity 0 up to t = 0.12");
        assert!(near(card.content(t0 + ms(220)).1, 0.0));
        assert_eq!(card.content(t0 + ms(220)).0, 1.0);
        assert_eq!(card.content(t0 + ms(137)).0, 1.0, "full by t = 0.62");
        assert!(card.content(t0 + ms(63)).0 > 0.0 && card.content(t0 + ms(63)).0 < 1.0);
        let mid = card.content(t0 + ms(110)).1;
        assert!(near(mid, 12.0 * (1.0 - ONE_UI.eval(0.5))), "{mid}");
        assert!(card.is_animating(t0 + ms(189)));
        assert!(!card.is_animating(t0 + ms(221)), "at rest asks for nothing");
        assert_eq!(card.content(t0 + ms(900)), (1.0, 0.0));
        assert!(near(card.box_height(t0 + ms(900)), want));
    }

    #[test]
    fn the_card_folds_in_220_ms() {
        let t0 = Instant::now();
        let mut card = open_card(3, 260.0, false, t0);
        let t1 = t0 + ms(1000);
        let h = card.box_height(t1);
        card.fold(t1);
        assert!(!card.is_open() && !card.held() && !card.gone(t1));
        assert!(card.pane_mut().is_none(), "a folding card takes no input");
        assert!(card.pane_shown_mut().is_some(), "but it is still drawn");
        for n in [0u64, 63, 126, 219] {
            let want = h * (1.0 - ONE_UI.eval(n as f32 / 220.0));
            assert!(near(card.box_height(t1 + ms(n)), want), "{n} ms");
        }
        let (op, blur) = card.content(t1 + ms(66));
        assert!(near(blur, 12.0 * 0.3), "{blur}");
        assert!(near(op, 1.0 - 0.3 / 0.6), "{op}");
        assert!(
            near(card.content(t1 + ms(132)).0, 0.0),
            "opacity 0 by 132 ms"
        );
        assert!(!card.gone(t1 + ms(219)));
        assert!(card.gone(t1 + ms(220)));
        assert!(card.is_animating(t1 + ms(126)));
        // A folding card takes no menu.
        assert!(!card.arrive(
            &Theme::dark(),
            menu(1),
            None,
            PaneFrame::card(264.0),
            260.0,
            false,
            t1
        ));
    }

    #[test]
    fn the_card_is_capped_by_the_room_the_list_leaves() {
        // A list of 230 px on the 560 surface (496 for windows): 260 left.
        assert_eq!(card_cap(496.0, 230.0), 260.0);
        assert_eq!(card_cap(100.0, 230.0), 0.0);
        let t0 = Instant::now();
        let mut card = open_card(30, card_cap(496.0, 230.0), false, t0);
        let t1 = t0 + ms(1000);
        assert!(near(card.box_height(t1), 260.0), "{}", card.box_height(t1));
        let pane = card.pane_mut().expect("the pane");
        assert!(pane.can_scroll(), "past the cap the pane scrolls");
        assert_eq!(pane.size(), (264.0, 260.0));
        assert!(pane.content_h() > 600.0 - 100.0);
    }

    #[test]
    fn a_drill_in_retargets_the_height_on_120_ms() {
        let t0 = Instant::now();
        let mut card = open_card(1, 260.0, false, t0);
        let t1 = t0 + ms(1000);
        let before = card.box_height(t1);
        // The republish brings more entries: the height glides to them.
        assert!(card.arrive(
            &Theme::dark(),
            menu(4),
            None,
            PaneFrame::card(264.0),
            260.0,
            false,
            t1
        ));
        let want = 4.0 * 40.0 + 8.0;
        assert!(near(card.box_height(t1), before));
        let mid = card.box_height(t1 + ms(60));
        assert!(
            near(mid, before + (want - before) * ONE_UI.eval(0.5)),
            "{mid}"
        );
        assert!(near(card.box_height(t1 + ms(120)), want));
        assert!(card.moving(t1 + ms(90)));
        assert!(!card.moving(t1 + ms(121)));
        // Its content does not blur for a drill-in.
        assert_eq!(card.content(t1 + ms(30)), (1.0, 0.0));
    }

    #[test]
    fn a_slot_follows_its_app_to_a_new_row_and_goes_when_the_app_has_none() {
        let t0 = Instant::now();
        let mut slot = CardSlot::default();
        assert!(!slot.follow(|_| Some(0)), "no card, nothing follows");
        slot.toggle(5, item(), false, t0);
        assert!(slot.follow(|i| (*i == item()).then_some(3)));
        assert_eq!(slot.card().map(MenuCard::row), Some(3));
        assert_eq!(slot.view(t0, 100.0).map(|v| v.index), Some(3));
        assert!(!slot.follow(|_| None));
        assert!(slot.card().is_none(), "an app with no row takes its card");
    }

    #[test]
    fn a_grown_card_keeps_its_width_while_it_folds() {
        let t0 = Instant::now();
        let mut slot = CardSlot::default();
        slot.toggle(1, item(), false, t0);
        let long = MenuTree {
            id: 0,
            entries: vec![MenuEntry {
                id: 1,
                label: "x".repeat(60),
                enabled: true,
                ..MenuEntry::default()
            }],
        };
        let frame = PaneFrame::card_growing(264.0, 360.0);
        let card = slot.card_mut().expect("a card");
        assert!(card.arrive(&Theme::dark(), long, None, frame, 400.0, false, t0));
        let mut measure = |s: &str, _: &celestina_paint::TextStyle, _: Option<f32>| {
            (7.0 * s.chars().count() as f32, 16.0)
        };
        let pane = card.pane_shown_mut().expect("the pane");
        assert!(pane.fit_labels(&mut measure, t0));
        let open = slot.view(t0 + ms(400), 400.0).expect("open");
        assert_eq!(open.w, 360.0, "grown to its limit");
        // Folding: the box shrinks, its width stays until the card is gone.
        slot.toggle(1, item(), false, t0 + ms(400));
        let folding = slot.view(t0 + ms(500), 400.0).expect("folding");
        assert_eq!(folding.w, 360.0);
        assert!(slot
            .view(t0 + ms(800), 400.0)
            .is_none_or(|v| v.box_h <= 1.0));
    }

    #[test]
    fn the_open_row_is_the_answered_cards() {
        let t0 = Instant::now();
        let mut slot = CardSlot::default();
        assert_eq!(slot.open_row(), None);
        slot.toggle(2, item(), false, t0);
        assert_eq!(slot.open_row(), None, "waiting: no blur yet");
        if let Some(c) = slot.card_mut() {
            c.arrive(
                &Theme::dark(),
                menu(2),
                None,
                PaneFrame::card(264.0),
                260.0,
                false,
                t0,
            );
        }
        assert_eq!(slot.open_row(), Some(2));
        if let Some(c) = slot.card_mut() {
            c.fold(t0 + ms(1000));
        }
        assert_eq!(slot.open_row(), None, "a folding card sharpens the rows");
    }

    #[test]
    fn an_open_card_takes_the_cap_it_is_given_and_a_card_with_none_takes_no_keys() {
        let t0 = Instant::now();
        let mut card = open_card(30, 260.0, false, t0);
        let t1 = t0 + ms(1000);
        assert!(near(card.box_height(t1), 260.0));
        // The room shrinks: the card's height glides to it.
        card.set_cap(120.0, t1);
        assert!(near(card.box_height(t1), 260.0));
        assert!(near(card.box_height(t1 + ms(200)), 120.0));
        assert_eq!(card.pane_ref().map(|p| p.size().1), Some(120.0));
        // And grows back.
        card.set_cap(200.0, t1 + ms(300));
        assert!(near(card.box_height(t1 + ms(600)), 200.0));
        // A card with no room takes no key.
        let mut slot = CardSlot::default();
        slot.toggle(0, item(), false, t0);
        if let Some(c) = slot.card_mut() {
            c.arrive(
                &Theme::dark(),
                menu(3),
                None,
                PaneFrame::card(264.0),
                0.0,
                false,
                t0,
            );
        }
        let down = InputEvent::Key {
            keysym: 0xff54,
            code: 0,
            utf8: None,
            modifiers: celestina_wayland::Modifiers::default(),
            pressed: true,
            serial: 0,
        };
        let mut leave = || {};
        assert_eq!(slot.input(&down, None, t1, &mut leave), CardInput::List);
        if let Some(c) = slot.card_mut() {
            c.set_cap(100.0, t1);
        }
        assert!(matches!(
            slot.input(&down, None, t1, &mut leave),
            CardInput::Pane(_)
        ));
    }

    #[test]
    fn reduced_motion_unfolds_and_folds_at_once() {
        let t0 = Instant::now();
        let mut card = open_card(3, 260.0, true, t0);
        let want = 3.0 * 40.0 + 8.0;
        assert!(near(card.box_height(t0), want));
        assert_eq!(card.content(t0), (1.0, 0.0));
        assert!(!card.is_animating(t0));
        assert!(!card.moving(t0));
        card.fold(t0 + ms(10));
        assert!(card.gone(t0 + ms(10)));
        assert_eq!(card.box_height(t0 + ms(10)), 0.0);
        // A waiting card has nothing to fold: it is gone.
        let mut waiting = MenuCard::waiting(0, item(), true);
        waiting.fold(t0);
        assert!(waiting.gone(t0));
    }

    #[test]
    fn an_unfold_springs_open_and_folds_on_one_ui() {
        let t0 = Instant::now();
        let mut unfold = Unfold::closed();
        assert!(!unfold.is_open() && unfold.gone(t0));
        unfold.open(330.0, false, &Theme::dark().motion, UNFOLD_OVERSHOOT, t0);
        assert!(unfold.is_open() && !unfold.gone(t0));
        assert_eq!(unfold.height(t0), 0.0);
        assert!(unfold.moving(t0 + ms(100)) && !unfold.landed(t0 + ms(100)));
        assert!(
            (63..220)
                .step_by(5)
                .any(|n| unfold.height(t0 + ms(n)) > 330.0),
            "it overshoots"
        );
        assert!(near(unfold.height(t0 + ms(220)), 330.0));
        assert_eq!(unfold.content(t0), (0.0, 12.0));
        assert_eq!(unfold.content(t0 + ms(220)), (1.0, 0.0));
        assert!(unfold.landed(t0 + ms(221)));
        // A retarget glides on ONE_UI from where it is.
        let t1 = t0 + ms(1000);
        unfold.retarget(200.0, ms(200), t1);
        let want = 330.0 - 130.0 * ONE_UI.eval(0.5);
        assert!(near(unfold.height(t1 + ms(100)), want));
        unfold.retarget(330.0, ms(200), t1 + ms(200));
        let t2 = t1 + ms(1000);
        unfold.fold(t2);
        assert!(!unfold.is_open() && !unfold.gone(t2));
        let mid = unfold.height(t2 + ms(110));
        assert!(near(mid, 330.0 * (1.0 - ONE_UI.eval(0.5))), "{mid}");
        assert!(!unfold.gone(t2 + ms(219)));
        assert!(unfold.gone(t2 + ms(220)));
        assert_eq!(unfold.height(t2 + ms(220)), 0.0);
    }

    #[test]
    fn an_unfold_under_reduced_motion_is_at_once() {
        let t0 = Instant::now();
        let mut unfold = Unfold::closed();
        unfold.open(330.0, true, &Theme::dark().motion, UNFOLD_OVERSHOOT, t0);
        assert_eq!(unfold.height(t0), 330.0);
        assert_eq!(unfold.content(t0), (1.0, 0.0));
        assert!(!unfold.moving(t0));
        assert!(unfold.landed(t0));
        unfold.fold(t0 + ms(10));
        assert!(unfold.gone(t0 + ms(10)));
        assert_eq!(unfold.height(t0 + ms(10)), 0.0);
        // A closed unfold has nothing to fold.
        let mut closed = Unfold::closed();
        closed.fold(t0);
        assert!(closed.gone(t0) && !closed.is_open());
    }

    #[test]
    fn the_overshoot_stays_within_fifty_px() {
        let t0 = Instant::now();
        let mut unfold = Unfold::closed();
        unfold.open(330.0, false, &Theme::dark().motion, UNFOLD_OVERSHOOT, t0);
        let top = (0..=350)
            .step_by(5)
            .map(|n| unfold.height(t0 + ms(n)))
            .fold(0.0f32, f32::max);
        assert!(top > 330.0 && top <= 380.0, "{top}");
    }

    #[test]
    fn a_card_painted_alone_is_hidden_from_the_tree_pass() {
        let (a, b, c) = (Key::named("a"), Key::named("b"), Key::named("c"));
        let rows = [(a, 0.0, 1.0), (b, 1.3, 0.855)];
        let card = CardPaint {
            key: c,
            clip: Rect {
                x: 0.0,
                y: 40.0,
                w: 764.0,
                h: 330.0,
            },
            radius: 12.0,
            opacity: 1.0,
            blur: 0.0,
        };
        assert_eq!(hidden_keys(&rows, Some(&card)), [b, c]);
        assert_eq!(hidden_keys(&rows, None), [b]);
        // A faded but sharp row is hidden too; a sharp opaque one never.
        let faded = [(a, 0.0, 0.98), (b, 0.0, 1.0)];
        assert_eq!(hidden_keys(&faded, None), [a]);
    }
}
