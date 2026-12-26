//! The shelf's pure state: what one output's shelf of minimized windows shows
//! and how it moves.
//!
//! The column of thumbnails shows while its strip of the output is free,
//! while a pointer that reached the notches stays within [`PEEK_STRIP`] of
//! the left edge (a peek), while niri moves a window over this output (a gap
//! on top keeps the window's place) and for [`HOLD`] after a window entered
//! the list here (its landing: the gap first, then its thumbnail). Otherwise
//! the scale stands for it. While a menu of the bar is open on the output
//! neither shows and the pointer is not heard: the state goes on underneath.
//! The wheel moves the centre of a long list; a click
//! on a thumbnail restores its window. No Wayland and no painting:
//! [`Shelf::picture`] is what to paint at a moment.
//!
//! Every thumbnail is a track that animates its flat box, its turn, its size
//! and its opacity towards where [`layout::slots`] puts it.

use std::{
    borrow::Cow,
    fmt,
    time::{Duration, Instant},
};

use celestina_paint::{MotionMs, Rect, Theme};
use celestina_shell::melibea::Window;
use celestina_ui::{Animated, Motion, Reduced, BTN_LEFT, LINEAR, ONE_UI};
use celestina_wayland::InputEvent;
use unicode_segmentation::UnicodeSegmentation;

use super::{
    layout::{self, Entry, Face, Key, Slot},
    scale::{self, NEAR_SIZE},
};
use crate::{
    copy, island::pages::activity::truncate_title, pieces::MAX_WHEEL_STEPS,
    tray::model::scroll_steps,
};

/// A peek keeps the column while the pointer is this near the left edge.
pub const PEEK_STRIP: f32 = 215.0;
/// How far to the left of its place the hidden column is.
pub const SLIDE: f32 = 230.0;
/// How long the gap keeps its place once the list holds its window: the
/// compositor's travel to it.
pub const GAP_HOLD: Duration = Duration::from_millis(450);
/// How long the column stays for a window that entered the list, and the
/// longest a gap waits for its window.
pub const HOLD: Duration = Duration::from_millis(1200);
/// A thumbnail's turn about its left edge, in degrees.
pub const TURN: f32 = 22.0;
/// The turn of the thumbnail under the pointer.
pub const TURN_HOVER: f32 = 8.0;
/// The size of the thumbnail under the pointer.
pub const SIZE_HOVER: f32 = 1.06;

/// The opacity of the gap's icon outside the drop zone, and inside it.
const GAP_ICON: (f32, f32) = (0.45, 0.85);
/// The notches' width factor while they are not shown.
const SCALE_HIDDEN: f32 = 0.0;
/// The mark of a window with neither an icon nor a printable title.
pub(super) const NO_INITIAL: &str = "?";

/// What one output's shelf is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// No minimized window and none on its way in: nothing is drawn.
    Nothing,
    /// The strip is free: the column.
    Shown,
    /// A window covers the strip: the notches.
    Hidden,
    /// The column over a covered strip, kept by the pointer.
    Peek,
    /// niri moves a window over this output: the column with a gap on top.
    Drag,
    /// A window is landing, or landed less than [`HOLD`] ago: the column.
    Hold,
}

/// A minimized window as the shelf lists it; lists are newest first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed {
    pub id: u64,
    /// The window's (width, height), as [`layout::fit`] takes it.
    pub proportion: (f32, f32),
    /// Whether its picture is there; a box stands for it otherwise.
    pub pictured: bool,
}

/// A window on its way in: dragged over this output, or asked to minimize.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub window: u64,
    /// The window's (width, height): its gap's proportion.
    pub proportion: (f32, f32),
    /// Its icon name, when the shell's niri model knows the window.
    pub icon: Option<String>,
    /// Whether a release now would minimize it.
    pub in_zone: bool,
    /// Whether its picture has arrived.
    pub pictured: bool,
    /// Whether it comes from a drag: only then, in the zone, does the gap show the picture. The
    /// bind's window is still travelling to its gap.
    pub dragged: bool,
}

/// What an input asks of the shelf's owner.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Something shown changed: paint a frame.
    Redraw,
    /// Restore `window_id` from `rect`, its thumbnail's flat rectangle now.
    Restore { window_id: u64, rect: Rect },
}

/// One thumbnail to paint.
#[derive(Clone, Debug, PartialEq)]
pub struct Thumb {
    pub key: Key,
    pub face: Face,
    /// The flat box, before the turn and the hover size.
    pub rect: Rect,
    /// The (width, height) the flat box is going to: what a shadow is made
    /// for, so that a size on its way makes none.
    pub settled: (f32, f32),
    /// The turn about the left edge, in degrees.
    pub turn: f32,
    /// The hover and press factor, about the middle of the left edge.
    pub size: f32,
    /// The falloff's size factor it is going to.
    pub factor: f32,
    /// Above 0: a thumbnail at 0 is not in the picture.
    pub alpha: f32,
    /// The blur's radius.
    pub blur: f32,
    /// The hover veil, 0..=1.
    pub veil: f32,
    /// The opacity of the gap's icon; 1 for a window's.
    pub icon_alpha: f32,
}

/// What the shelf shows at a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// The notches' opacity; 0 when they are not drawn.
    pub scale_alpha: f32,
    /// The notches' width as a factor of [`scale::NOTCH`].
    pub scale_size: f32,
    /// How many windows the notches stand for, and the column's centre.
    pub notches: (usize, f32),
    /// How far to the left of its place the column is, 0..=[`SLIDE`].
    pub slide: f32,
    /// The column's opacity.
    pub fade: f32,
    /// The thumbnails, top to bottom; empty while `fade` is 0.
    pub thumbs: Vec<Thumb>,
}

impl Picture {
    /// Nothing to paint.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scale_alpha <= 0.0 && self.thumbs.is_empty()
    }
}

/// One thumbnail and its motion.
#[derive(Clone, Debug)]
struct Track {
    key: Key,
    face: Face,
    y: Animated,
    w: Animated,
    h: Animated,
    turn: Animated,
    size: Animated,
    alpha: Animated,
    blur: Animated,
    icon_alpha: Animated,
    veil: Animated,
    /// The falloff's size factor of its slot.
    factor: f32,
    /// Its slot is no longer drawn: it fades out where it is, then goes.
    leaving: bool,
}

impl Track {
    /// A thumbnail that appears in `slot`: in its place, at no opacity.
    fn new(slot: &Slot, gap_icon: f32) -> Track {
        let (turn, icon_alpha) = match slot.key {
            Key::Gap(_) => (0.0, gap_icon),
            Key::Window(_) => (TURN, 1.0),
        };
        Track {
            key: slot.key,
            face: slot.face,
            y: Animated::new(slot.rect.y),
            w: Animated::new(slot.rect.w),
            h: Animated::new(slot.rect.h),
            turn: Animated::new(turn),
            size: Animated::new(1.0),
            alpha: Animated::new(0.0),
            blur: Animated::new(slot.fall.blur),
            icon_alpha: Animated::new(icon_alpha),
            veil: Animated::new(0.0),
            factor: slot.fall.size,
            leaving: false,
        }
    }

    fn window(&self) -> u64 {
        window_of(self.key)
    }

    /// Whether it is the thumbnail of the listed window `id`, there to stay.
    fn shows(&self, id: u64) -> bool {
        !self.leaving && self.key == Key::Window(id)
    }

    fn motions(&self) -> [&Animated; 9] {
        [
            &self.y,
            &self.w,
            &self.h,
            &self.turn,
            &self.size,
            &self.alpha,
            &self.blur,
            &self.icon_alpha,
            &self.veil,
        ]
    }

    fn rect(&self, at: impl Fn(&Animated) -> f32) -> Rect {
        Rect {
            x: layout::X0,
            y: at(&self.y),
            w: at(&self.w),
            h: at(&self.h),
        }
    }

    /// The flat box where it is going.
    fn going(&self) -> Rect {
        self.rect(Animated::target)
    }

    /// Ends every flight at its target.
    fn settle(&mut self) {
        let motions = [
            &mut self.y,
            &mut self.w,
            &mut self.h,
            &mut self.turn,
            &mut self.size,
            &mut self.alpha,
            &mut self.blur,
            &mut self.icon_alpha,
            &mut self.veil,
        ];
        for motion in motions {
            motion.set(motion.target());
        }
    }

    /// What to paint of it at `now`; nothing at no opacity.
    fn thumb(&self, now: Instant) -> Option<Thumb> {
        let alpha = self.alpha.value(now);
        (alpha > 0.0).then(|| Thumb {
            key: self.key,
            face: self.face,
            rect: self.rect(|motion| motion.value(now)),
            settled: (self.w.target(), self.h.target()),
            turn: self.turn.value(now),
            size: self.size.value(now),
            factor: self.factor,
            alpha,
            blur: self.blur.value(now),
            veil: self.veil.value(now),
            icon_alpha: self.icon_alpha.value(now),
        })
    }
}

/// The smallest rectangle that holds both.
fn union(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
    }
}

/// Whether two rectangles share an area above zero.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The gap kept for a window on its way into the list.
#[derive(Clone, Debug, PartialEq)]
struct Landing {
    window: Incoming,
    /// Whether the list has held the window.
    listed: bool,
    /// Until the list holds the window, how long the gap waits for it; from
    /// then on, when the gap gives its place to the thumbnail.
    until: Instant,
}

/// Every target the shelf animates towards: two equal snapshots show the same
/// thing once settled, so an update that keeps them needs no frame.
#[derive(Debug, PartialEq)]
struct Targets {
    mode: Mode,
    /// Whether a menu keeps the pointer away: the input region follows.
    muted: bool,
    incoming: Option<Incoming>,
    hovered: Option<u64>,
    pressed: Option<u64>,
    column: [f32; 4],
    /// The thumbnails that stay; one that leaves shows nothing once settled.
    tracks: Vec<(Key, Face, f32, [f32; 9])>,
}

/// One output's shelf: what is shown and how it moves. No Wayland, no paint.
///
/// Every method takes the list as it is now, newest first, empty unless the
/// link is live and the duty on.
#[derive(Debug)]
pub struct Shelf {
    /// The output's (width, height); the surface is as tall and starts at its
    /// top-left corner.
    output: (f32, f32),
    /// The bar's exclusive zone: the column is centred below it.
    bar_top: f32,
    /// Whether a window covers the strip. True until the compositor says
    /// otherwise.
    covered: bool,
    /// Kept by the pointer over a covered strip. Never with an empty list.
    peek: bool,
    drag: Option<Incoming>,
    landing: Option<Landing>,
    /// After a window entered the list here: the column stays until then.
    hold: Option<Instant>,
    /// The last pointer position on the surface, forgotten when a move
    /// starts: a sample from before the grab says nothing of where the
    /// pointer is when the move ends.
    pointer: Option<(f32, f32)>,
    /// The window whose thumbnail is under the pointer.
    hovered: Option<u64>,
    /// The window whose thumbnail a left press armed.
    pressed: Option<u64>,
    /// Where the open menus of the bar end on this output, while there is one: no thumbnail
    /// takes the pointer then.
    menu: Option<Vec<Rect>>,
    /// Whether one of those rects lies over the column, which then leaves.
    over: bool,
    /// The union of the windows' places: where the column is, or where it would come back.
    area: Option<Rect>,
    /// The windows a click restored and the list still holds: they are not
    /// drawn until the list drops them, or until then when it never does.
    restored: Vec<(u64, Instant)>,
    /// How many windows down the list the wheel moved the centre.
    scroll: usize,
    /// Wheel px short of a whole step, kept for the next scroll.
    wheel_rest: i32,
    /// How many windows the last update listed.
    count: usize,
    /// Whether the last update showed the column.
    shown: bool,
    slide: Animated,
    fade: Animated,
    scale_alpha: Animated,
    scale_size: Animated,
    /// The thumbnails that stay, top to bottom, then the ones that leave.
    tracks: Vec<Track>,
    ladder: MotionMs,
    press_scale: f32,
}

impl Shelf {
    /// Nothing to show; the strip counts as covered.
    #[must_use]
    pub fn new(output: (f32, f32), bar_top: f32) -> Shelf {
        let theme = Theme::dark();
        Shelf {
            output,
            bar_top,
            covered: true,
            peek: false,
            drag: None,
            landing: None,
            hold: None,
            pointer: None,
            hovered: None,
            pressed: None,
            menu: None,
            over: false,
            area: None,
            restored: Vec::new(),
            scroll: 0,
            wheel_rest: 0,
            count: 0,
            shown: false,
            slide: Animated::new(SLIDE),
            fade: Animated::new(0.0),
            scale_alpha: Animated::new(0.0),
            scale_size: Animated::new(SCALE_HIDDEN),
            tracks: Vec::new(),
            ladder: theme.motion,
            press_scale: theme.press_scale,
        }
    }

    /// A shelf made while menus of the bar are open on its output, where
    /// `menu` says. Nothing is listed yet, so nothing moves.
    #[must_use]
    pub fn with_menu(mut self, menu: Option<&[Rect]>) -> Shelf {
        self.menu = menu.map(<[Rect]>::to_vec);
        self
    }

    /// Where the open menus of the bar end on this output changed: `None`
    /// once the last one closed. True when something shown, or whether the
    /// pointer is taken, changed. Under any menu no thumbnail takes the
    /// pointer: a peek ends and the pointer sample, the hover and the press
    /// are forgotten. Only a menu that lies over the column hides it and the
    /// notches, as in any hide. A move, a landing and its hold go on
    /// underneath with their gap and their times.
    pub fn set_menu(
        &mut self,
        menu: Option<&[Rect]>,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        self.change(list, now, reduced, |shelf, _| {
            shelf.menu = menu.map(<[Rect]>::to_vec);
            if shelf.menu.is_some() {
                shelf.peek = false;
                shelf.pointer = None;
                shelf.hovered = None;
                shelf.pressed = None;
            }
        })
    }

    /// The menus [`Shelf::set_menu`] last heard.
    #[must_use]
    pub fn menu(&self) -> Option<&[Rect]> {
        self.menu.as_deref()
    }

    /// Whether a menu of the bar lies over the column, which has left for it.
    #[must_use]
    pub fn yields(&self) -> bool {
        self.over
    }

    /// Whether a menu of the bar is open on the output: the pointer is not
    /// the shelf's.
    #[must_use]
    pub fn muted(&self) -> bool {
        self.menu.is_some()
    }

    /// The union of the flat rectangles, where they are going, of the windows'
    /// thumbnails, shown or not; the gap is not one. `None` with no window.
    /// Hidden, it is where the column would come back: with the wheel's place
    /// forgotten.
    #[must_use]
    pub fn area(&self) -> Option<Rect> {
        self.area
    }

    fn windows_area(&self, list: &[Listed], scroll: usize) -> Option<Rect> {
        layout::slots(&self.entries(list), scroll, self.output, self.bar_top)
            .iter()
            .filter(|slot| matches!(slot.key, Key::Window(_)))
            .map(|slot| slot.rect)
            .reduce(union)
    }

    /// Whether a menu lies over where `list` puts the column, a gap included.
    /// From the layout and not the tracks: it decides what the tracks do.
    fn under(&self, list: &[Listed]) -> bool {
        let Some(menu) = self.menu.as_deref() else {
            return false;
        };
        self.slots(list)
            .iter()
            .map(|slot| slot.rect)
            .reduce(union)
            .is_some_and(|area| menu.iter().any(|&rect| overlaps(rect, area)))
    }

    /// Where the bar ends: its exclusive zone.
    #[must_use]
    pub fn bar_top(&self) -> f32 {
        self.bar_top
    }

    /// The output's size or the bar's zone changed: every thumbnail is in its
    /// new place at once. True when something shown changed.
    pub fn set_output(&mut self, output: (f32, f32), bar_top: f32, list: &[Listed]) -> bool {
        let before = self.targets();
        self.output = output;
        self.bar_top = bar_top;
        let present = self.unrestored(list);
        self.over = self.under(&present);
        let scroll = if self.shows() { self.scroll } else { 0 };
        self.area = self.windows_area(&present, scroll);
        for slot in self.slots(&self.unrestored(list)) {
            let staying = |track: &&mut Track| !track.leaving && track.key == slot.key;
            if let Some(track) = self.tracks.iter_mut().find(staying) {
                track.y.set(slot.rect.y);
                track.w.set(slot.rect.w);
                track.h.set(slot.rect.h);
            }
        }
        before != self.targets()
    }

    /// The projection, the duty or a picture changed. True when something
    /// shown changed. An empty list closes a peek and, with no window on its
    /// way in, shows nothing; a landing's gap waits for its window (the first
    /// window minimized has no list yet). The hover follows the thumbnails
    /// under a resting pointer.
    pub fn set_list(&mut self, list: &[Listed], now: Instant, reduced: Reduced) -> bool {
        self.change(list, now, reduced, |_, _| {})
    }

    /// The picture of `window` arrived: a gap held for it takes it and its
    /// proportion. True when something shown changed.
    pub fn picture_arrived(
        &mut self,
        window: u64,
        proportion: (f32, f32),
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        self.change(list, now, reduced, |shelf, _| {
            let landing = shelf.landing.as_mut().map(|landing| &mut landing.window);
            for incoming in shelf.drag.iter_mut().chain(landing) {
                if incoming.window == window {
                    incoming.pictured = true;
                    incoming.proportion = proportion;
                }
            }
        })
    }

    /// The compositor says whether a window covers the strip. True when
    /// something shown changed. A pointer on the strip keeps a column that
    /// becomes covered, as a peek.
    pub fn set_covered(
        &mut self,
        covered: bool,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        self.change(list, now, reduced, |shelf, list| {
            let was = std::mem::replace(&mut shelf.covered, covered);
            if covered && !was {
                shelf.keep_by_pointer(list);
            }
        })
    }

    /// A move over this output (`Some`), or over another one, ended or lost
    /// (`None`). True when something shown changed. A new move takes the gap:
    /// it forgets the wheel's place, the pointer sample, any landing and its
    /// hold. `None` ends the move, any landing and its hold; when it ended
    /// one of them, a pointer known on the strip keeps the column as a peek.
    pub fn set_drag(
        &mut self,
        drag: Option<Incoming>,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        self.change(list, now, reduced, |shelf, list| match drag {
            Some(drag) => {
                if shelf.drag.as_ref().map(|d| d.window) != Some(drag.window) {
                    shelf.forget_scroll();
                    shelf.hovered = None;
                    shelf.pressed = None;
                    shelf.pointer = None;
                    shelf.hold = None;
                    shelf.landing = None;
                }
                shelf.drag = Some(drag);
            }
            None => {
                let moved = shelf.drag.take().is_some();
                let landing = shelf.landing.take().is_some();
                let held = shelf.hold.take().is_some();
                if moved || landing || held {
                    shelf.keep_by_pointer(list);
                }
            }
        })
    }

    /// A window is on its way into the list here: the dragged one niri
    /// minimized, or the bind's. True when something shown changed. The
    /// column shows with the window's gap on top, which waits up to [`HOLD`]
    /// for the list to hold the window; from that moment the gap stays
    /// [`GAP_HOLD`] and the column [`HOLD`]. It takes the gap of a landing
    /// before it, whose thumbnail shows at once, and of the window's own
    /// move; while another window is moved here that move keeps the gap, and
    /// this window fades in when the list holds it.
    pub fn land(
        &mut self,
        window: Incoming,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        // Minimized again before the list dropped it: it is drawn again.
        self.restored.retain(|&(id, _)| id != window.window);
        self.change(list, now, reduced, |shelf, _| {
            if shelf
                .drag
                .as_ref()
                .is_some_and(|d| d.window != window.window)
            {
                return;
            }
            shelf.drag = None;
            shelf.forget_scroll();
            shelf.landing = Some(Landing {
                window,
                listed: false,
                until: now + HOLD,
            });
            shelf.hold = Some(now + HOLD);
        })
    }

    /// The request that announced `window` was refused: its gap and its hold
    /// go. True when something shown changed. A pointer known on the strip
    /// keeps the column as a peek.
    pub fn cancel_landing(
        &mut self,
        window: u64,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        self.change(list, now, reduced, |shelf, list| {
            let ours = |landing: &Landing| landing.window.window == window;
            if shelf.landing.as_ref().is_some_and(ours) {
                shelf.landing = None;
                shelf.hold = None;
                shelf.keep_by_pointer(list);
            }
        })
    }

    /// A pointer event on the shelf's surface, in surface coordinates, which
    /// are the output's. Not heard under a menu of the bar: an event sent
    /// before the empty input region applied opens no peek and arms no click.
    pub fn pointer(
        &mut self,
        ev: &InputEvent,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
    ) -> Vec<Effect> {
        let Some(at) = sample(ev).filter(|_| self.menu.is_none()) else {
            return Vec::new();
        };
        let before = self.targets();
        let mut list = self.present(list, now);
        // The sample first: a hold that ran out without a frame is decided
        // by where the pointer is now.
        self.pointer = at;
        self.lapse(&list, now);
        self.take_stock(&list, now);
        let mut restore = None;
        match *ev {
            InputEvent::PointerMotion { x, y } => {
                let centre = scale::centre(self.output.1, self.bar_top);
                let hidden = self.mode() == Mode::Hidden;
                if !on_strip(x) {
                    self.peek = false;
                } else if hidden && scale::hit(self.count, centre).is_some_and(|r| r.contains(x, y))
                {
                    self.peek = true;
                }
            }
            InputEvent::PointerLeave => {
                self.peek = false;
                self.hovered = None;
                self.pressed = None;
            }
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => {
                self.hovered = self.hit(x, y);
                self.pressed = self.hovered;
            }
            InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => {
                let armed = self.pressed.take();
                self.hovered = self.hit(x, y);
                if let Some(id) = armed.filter(|_| armed == self.hovered) {
                    restore = self.restore(id, now);
                    if restore.is_some() {
                        list.to_mut().retain(|w| w.id != id);
                    }
                }
            }
            // The wheel moves the centre of a long column that shows, not a
            // drag's or a landing's, over the strip only: one window per whole
            // step of px (one notch), at most `MAX_WHEEL_STEPS` per event.
            InputEvent::Axis { x, vertical, .. }
                if self.scrolls(list.len()) && on_strip(x) && vertical.is_finite() =>
            {
                let steps = scroll_steps(vertical.round() as i32, &mut self.wheel_rest);
                let count = steps.unsigned_abs().min(u32::from(MAX_WHEEL_STEPS)) as usize;
                self.scroll = if steps > 0 {
                    (self.scroll + count).min(layout::max_scroll(list.len()))
                } else {
                    self.scroll.saturating_sub(count)
                };
            }
            _ => {}
        }
        self.update(&list, now, reduced);
        self.follow_pointer(now, reduced);
        let redraw = (before != self.targets()).then_some(Effect::Redraw);
        redraw.into_iter().chain(restore).collect()
    }

    /// A frame at `now`: deadlines that passed take effect, faded-out tracks
    /// go. True when something shown changed; a track that goes was not seen
    /// any more.
    pub fn tick(&mut self, list: &[Listed], now: Instant, reduced: Reduced) -> bool {
        let due = self.deadlines().any(|until| now >= until);
        let faded = |track: &Track| track.leaving && track.alpha.value(now) <= 0.0;
        if !due && !self.tracks.iter().any(faded) {
            return false;
        }
        self.change(list, now, reduced, |_, _| {})
    }

    /// How long the next deadline (gap, hold, a pending landing, a restore
    /// that has not happened) still waits: the owner asks for a frame then,
    /// since nothing animates meanwhile.
    #[must_use]
    pub fn due(&self, now: Instant) -> Option<Duration> {
        self.deadlines()
            .min()
            .map(|until| until.saturating_duration_since(now))
    }

    /// What to paint at `now`.
    #[must_use]
    pub fn picture(&self, now: Instant) -> Picture {
        let fade = self.fade.value(now);
        let mut thumbs: Vec<Thumb> = if fade > 0.0 {
            self.tracks.iter().filter_map(|t| t.thumb(now)).collect()
        } else {
            Vec::new()
        };
        thumbs.sort_by(|a, b| a.rect.y.total_cmp(&b.rect.y));
        Picture {
            scale_alpha: self.scale_alpha.value(now),
            scale_size: self.scale_size.value(now),
            notches: (self.count, scale::centre(self.output.1, self.bar_top)),
            slide: self.slide.value(now),
            fade,
            thumbs,
        }
    }

    /// What the shelf is doing. The column shows in every mode but
    /// [`Mode::Nothing`] and [`Mode::Hidden`]; the scale shows in the latter.
    /// Under a menu of the bar ([`Shelf::yields`]) the mode is the one that
    /// goes on underneath, and neither shows.
    #[must_use]
    pub fn mode(&self) -> Mode {
        if self.count == 0 && self.drag.is_none() && self.landing.is_none() {
            Mode::Nothing
        } else if self.drag.is_some() {
            Mode::Drag
        } else if self.landing.is_some() || self.hold.is_some() {
            Mode::Hold
        } else if !self.covered {
            Mode::Shown
        } else if self.peek {
            Mode::Peek
        } else {
            Mode::Hidden
        }
    }

    /// Whether a window covers the strip, as far as the compositor said.
    #[must_use]
    pub fn covered(&self) -> bool {
        self.covered
    }

    /// The gap's flat rectangle where it is going, while there is one.
    #[must_use]
    pub fn gap_rect(&self) -> Option<Rect> {
        let gap = Key::Gap(self.incoming()?.window);
        self.tracks
            .iter()
            .find(|track| !track.leaving && track.key == gap)
            .map(Track::going)
    }

    /// The flat rectangles, where they are going, of the thumbnails that take
    /// the pointer: every window's while the column shows, never the gap's.
    #[must_use]
    pub fn hit_rects(&self) -> Vec<Rect> {
        if !self.shows() {
            return Vec::new();
        }
        self.tracks
            .iter()
            .filter(|track| !track.leaving && matches!(track.key, Key::Window(_)))
            .map(Track::going)
            .collect()
    }

    /// Whether anything shown is still moving at `now`.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        [&self.slide, &self.fade, &self.scale_alpha, &self.scale_size]
            .into_iter()
            .chain(self.tracks.iter().flat_map(Track::motions))
            .any(|motion| motion.is_animating(now))
    }

    /// "Restaurar {title}" ("Restore {title}") for a listed window: the
    /// accessible name of its thumbnail. `None` for the gap and for a window
    /// `windows` does not hold.
    ///
    /// No accessibility tree reads it yet: the toolkit exposes no surface to
    /// AT-SPI. It stays because the design asks for an accessible name on every
    /// thumbnail, and the tree, when it comes, names them from here.
    #[must_use]
    pub fn label(&self, key: Key, windows: &[Window]) -> Option<String> {
        let Key::Window(id) = key else {
            return None;
        };
        windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| copy::bubble_restore(&title(w)))
    }

    /// One change of what the shelf knows, at `now`: the deadlines that
    /// passed take effect, `decide` applies the change to the list as it is
    /// drawn, every motion is retargeted and the hover follows the
    /// thumbnails. True when something shown changed.
    fn change(
        &mut self,
        list: &[Listed],
        now: Instant,
        reduced: Reduced,
        decide: impl FnOnce(&mut Shelf, &[Listed]),
    ) -> bool {
        let before = self.targets();
        let list = self.present(list, now);
        self.lapse(&list, now);
        decide(self, &list);
        self.update(&list, now, reduced);
        self.follow_pointer(now, reduced);
        before != self.targets()
    }

    /// The list as it is drawn at `now`: without the windows a click restored
    /// that it still holds. A restored window is forgotten once the list
    /// drops it, and drawn again when the list still holds it [`HOLD`] later
    /// (the restore did not happen).
    fn present<'a>(&mut self, list: &'a [Listed], now: Instant) -> Cow<'a, [Listed]> {
        self.restored
            .retain(|&(id, until)| now < until && list.iter().any(|w| w.id == id));
        self.unrestored(list)
    }

    /// `list` without the windows a click restored.
    fn unrestored<'a>(&self, list: &'a [Listed]) -> Cow<'a, [Listed]> {
        if self.restored.is_empty() {
            return Cow::Borrowed(list);
        }
        let stays = |w: &&Listed| !self.restored.iter().any(|&(id, _)| id == w.id);
        Cow::Owned(list.iter().filter(stays).copied().collect())
    }

    /// The window on its way in whose gap is drawn: the one moved now, else
    /// the one landing.
    fn incoming(&self) -> Option<&Incoming> {
        self.drag
            .as_ref()
            .or(self.landing.as_ref().map(|landing| &landing.window))
    }

    /// Whether the column shows: never under a menu of the bar that lies over it.
    fn shows(&self) -> bool {
        !self.over
            && matches!(
                self.mode(),
                Mode::Shown | Mode::Peek | Mode::Drag | Mode::Hold
            )
    }

    /// Whether the wheel moves the centre of a list of `n` windows now.
    fn scrolls(&self, n: usize) -> bool {
        self.shows() && self.drag.is_none() && self.landing.is_none() && n > layout::FULL
    }

    fn forget_scroll(&mut self) {
        self.scroll = 0;
        self.wheel_rest = 0;
    }

    /// The reason the column showed ended: it stays, as a peek, only with a
    /// pointer known on the strip and a list.
    fn keep_by_pointer(&mut self, list: &[Listed]) {
        self.peek = !list.is_empty() && self.pointer.is_some_and(|(x, _)| on_strip(x));
    }

    /// The deadlines of the hold, of the landing's gap and of the windows a
    /// click restored.
    fn deadlines(&self) -> impl Iterator<Item = Instant> + '_ {
        self.hold
            .into_iter()
            .chain(self.landing.as_ref().map(|landing| landing.until))
            .chain(self.restored.iter().map(|&(_, until)| until))
    }

    /// Ends what a deadline that passed ends: the gap of a landing (its
    /// window's thumbnail takes its place, or it never came) and the hold.
    fn lapse(&mut self, list: &[Listed], now: Instant) {
        if self.landing.as_ref().is_some_and(|l| now >= l.until) {
            self.landing = None;
        }
        if self.hold.is_some_and(|until| now >= until) {
            self.hold = None;
            self.keep_by_pointer(list);
        }
    }

    /// What the list settles before anything is retargeted: a landing whose
    /// window it holds for the first time starts the gap's and the hold's
    /// times; one whose window it held and lost is dropped with its tracks;
    /// with no window a peek ends, and with nothing at all to show so do the
    /// hold and the pointer sample (the surface takes no pointer then).
    fn take_stock(&mut self, list: &[Listed], now: Instant) {
        if let Some(landing) = &mut self.landing {
            let id = landing.window.window;
            let listed = list.iter().any(|w| w.id == id);
            if listed && !landing.listed {
                landing.listed = true;
                landing.until = now + GAP_HOLD;
                self.hold = Some(now + HOLD);
            } else if landing.listed && !listed {
                self.landing = None;
                self.tracks.retain(|track| track.window() != id);
            }
        }
        self.count = list.len();
        if list.is_empty() {
            self.peek = false;
        }
        if self.mode() == Mode::Nothing {
            self.hold = None;
            self.pointer = None;
        }
    }

    /// The column's places, newest first: the list, each window a picture or
    /// a box; the gap of the window on its way in, first of all until the
    /// list holds that window and in the window's own place from then on.
    fn entries(&self, list: &[Listed]) -> Vec<Entry> {
        let incoming = self.incoming();
        let gap = |incoming: &Incoming| Entry {
            key: Key::Gap(incoming.window),
            proportion: incoming.proportion,
            face: if incoming.dragged && incoming.in_zone && incoming.pictured {
                Face::Picture
            } else {
                Face::Gap
            },
        };
        let ahead = incoming.filter(|i| !list.iter().any(|w| w.id == i.window));
        let listed = list.iter().map(|w| match incoming {
            Some(incoming) if incoming.window == w.id => gap(incoming),
            _ => Entry {
                key: Key::Window(w.id),
                proportion: w.proportion,
                face: if w.pictured { Face::Picture } else { Face::Box },
            },
        });
        ahead.map(&gap).into_iter().chain(listed).collect()
    }

    fn slots(&self, list: &[Listed]) -> Vec<Slot> {
        layout::slots(&self.entries(list), self.scroll, self.output, self.bar_top)
    }

    fn duration(&self, motion: Motion) -> Duration {
        motion.duration(&self.ladder)
    }

    /// Retargets every motion to the state: the thumbnails and their places,
    /// the column, the scale, the hover and the press.
    fn update(&mut self, list: &[Listed], now: Instant, reduced: Reduced) {
        self.take_stock(list, now);
        self.over = self.under(list);
        let shows = self.shows();
        // The wheel's place is forgotten by a hide; the column takes its
        // first places again as it comes back, not as it goes.
        if shows && !self.shown {
            self.forget_scroll();
        }
        self.scroll = self.scroll.min(layout::max_scroll(list.len()));
        if !shows {
            self.hovered = None;
            self.pressed = None;
        }
        self.area = self.windows_area(list, if shows { self.scroll } else { 0 });
        // Out of sight, nothing travels: the column comes back in place.
        let unseen = self.fade.target() == 0.0 && self.fade.value(now) == 0.0;
        self.place(list, now, reduced);
        let staying = |id: &u64| self.tracks.iter().any(|track| track.shows(*id));
        let (hovered, pressed) = (self.hovered.filter(staying), self.pressed.filter(staying));
        (self.hovered, self.pressed) = (hovered, pressed);
        self.mark(now, reduced);
        if unseen {
            self.tracks.retain(|track| !track.leaving);
            self.tracks.iter_mut().for_each(Track::settle);
        }

        let normal = self.duration(Motion::Normal);
        let slow = self.duration(Motion::Slow);
        let (slide, fade) = if shows { (0.0, 1.0) } else { (SLIDE, 0.0) };
        self.slide.animate_to(slide, slow, ONE_UI, now, reduced);
        self.fade
            .animate_to(fade, slow, LINEAR, now, Reduced::Opacity);
        // The pointer sample is forgotten on a leave, a menu and a move.
        let centre = scale::centre(self.output.1, self.bar_top);
        let near = self
            .pointer
            .is_some_and(|(x, y)| scale::near(self.count, centre, x, y));
        let (alpha, size) = if self.mode() == Mode::Hidden && !self.over {
            (1.0, if near { NEAR_SIZE } else { 1.0 })
        } else {
            (0.0, SCALE_HIDDEN)
        };
        self.scale_alpha
            .animate_to(alpha, normal, LINEAR, now, Reduced::Opacity);
        self.scale_size.animate_to(size, slow, ONE_UI, now, reduced);
        self.shown = shows;
    }

    /// Gives every drawn slot its track. A window keeps its track when its
    /// place becomes the gap or the gap becomes its thumbnail; a new track
    /// fades in where it is; one whose slot is no longer drawn fades out
    /// where it is and goes once it cannot be seen.
    fn place(&mut self, list: &[Listed], now: Instant, reduced: Reduced) {
        let normal = self.duration(Motion::Normal);
        let exit = self.duration(Motion::Exit);
        let gap_icon = self.gap_icon();
        let mut old = std::mem::take(&mut self.tracks);
        for slot in self.slots(list) {
            let window = window_of(slot.key);
            let mut track = match old.iter().position(|track| track.window() == window) {
                Some(at) => old.remove(at),
                None => Track::new(&slot, gap_icon),
            };
            let entering = track.leaving || track.alpha.target() == 0.0;
            track.key = slot.key;
            track.face = slot.face;
            track.factor = slot.fall.size;
            track.leaving = false;
            for (motion, to) in [
                (&mut track.y, slot.rect.y),
                (&mut track.w, slot.rect.w),
                (&mut track.h, slot.rect.h),
            ] {
                motion.animate_to(to, normal, ONE_UI, now, reduced);
            }
            let fade = if entering { exit } else { normal };
            track
                .alpha
                .animate_to(slot.fall.opacity, fade, LINEAR, now, Reduced::Opacity);
            track
                .blur
                .animate_to(slot.fall.blur, normal, LINEAR, now, Reduced::Opacity);
            self.tracks.push(track);
        }
        for mut track in old {
            if !track.leaving {
                track.leaving = true;
                track
                    .alpha
                    .animate_to(0.0, exit, LINEAR, now, Reduced::Opacity);
            }
            if track.alpha.value(now) > 0.0 {
                self.tracks.push(track);
            }
        }
    }

    /// Retargets every thumbnail's turn, hover size, press recoil, veil and
    /// icon: the gap is flat and takes no pointer.
    fn mark(&mut self, now: Instant, reduced: Reduced) {
        let fast = self.duration(Motion::Fast);
        let normal = self.duration(Motion::Normal);
        let (hovered, pressed, recoil) = (self.hovered, self.pressed, self.press_scale);
        let gap_icon = self.gap_icon();
        for track in &mut self.tracks {
            let over = hovered.is_some_and(|id| track.shows(id));
            let (turn, icon) = match track.key {
                Key::Gap(_) => (0.0, gap_icon),
                Key::Window(_) if over => (TURN_HOVER, 1.0),
                Key::Window(_) => (TURN, 1.0),
            };
            let size = if !over {
                1.0
            } else if pressed == hovered {
                recoil
            } else {
                SIZE_HOVER
            };
            let veil = if over { 1.0 } else { 0.0 };
            track.turn.animate_to(turn, normal, ONE_UI, now, reduced);
            track.size.animate_to(size, normal, ONE_UI, now, reduced);
            track
                .veil
                .animate_to(veil, fast, LINEAR, now, Reduced::Opacity);
            // A gap that leaves keeps the icon it had: its window is gone.
            if !track.leaving {
                track
                    .icon_alpha
                    .animate_to(icon, normal, LINEAR, now, Reduced::Opacity);
            }
        }
    }

    /// The opacity of the gap's icon.
    fn gap_icon(&self) -> f32 {
        if self.incoming().is_some_and(|incoming| incoming.in_zone) {
            GAP_ICON.1
        } else {
            GAP_ICON.0
        }
    }

    /// The thumbnails moved under a resting pointer: hover what will be there.
    fn follow_pointer(&mut self, now: Instant, reduced: Reduced) {
        if let Some((x, y)) = self.pointer {
            self.hovered = self.hit(x, y);
            self.mark(now, reduced);
        }
    }

    /// The window of the topmost thumbnail whose flat rectangle, where it is
    /// going, holds the point, while the column shows.
    fn hit(&self, x: f32, y: f32) -> Option<u64> {
        if !self.shows() {
            return None;
        }
        self.tracks.iter().rev().find_map(|track| match track.key {
            Key::Window(id) if !track.leaving && track.going().contains(x, y) => Some(id),
            _ => None,
        })
    }

    /// A click on the thumbnail of window `id`: the thumbnail goes at once,
    /// and the compositor's travel starts from its flat rectangle at `now`.
    fn restore(&mut self, id: u64, now: Instant) -> Option<Effect> {
        let at = self.tracks.iter().position(|track| track.shows(id))?;
        let track = self.tracks.remove(at);
        self.restored.push((id, now + HOLD));
        self.hovered = None;
        Some(Effect::Restore {
            window_id: id,
            rect: track.rect(|motion| motion.value(now)),
        })
    }

    fn targets(&self) -> Targets {
        Targets {
            mode: self.mode(),
            muted: self.muted(),
            incoming: self.incoming().cloned(),
            hovered: self.hovered,
            pressed: self.pressed,
            column: [
                self.slide.target(),
                self.fade.target(),
                self.scale_alpha.target(),
                self.scale_size.target(),
            ],
            tracks: self
                .tracks
                .iter()
                .filter(|track| !track.leaving)
                .map(|track| {
                    let motions = track.motions().map(Animated::target);
                    (track.key, track.face, track.factor, motions)
                })
                .collect(),
        }
    }
}

/// Where a pointer event puts the pointer: `Some(None)` when it leaves,
/// `None` for an event that is not the pointer's.
fn sample(ev: &InputEvent) -> Option<Option<(f32, f32)>> {
    match *ev {
        InputEvent::PointerMotion { x, y }
        | InputEvent::PointerPress { x, y, .. }
        | InputEvent::PointerRelease { x, y, .. }
        | InputEvent::Axis { x, y, .. } => Some(Some((x, y))),
        InputEvent::PointerLeave => Some(None),
        _ => None,
    }
}

/// Whether a pointer at `x` is on the strip a peek keeps the column for.
fn on_strip(x: f32) -> bool {
    x <= PEEK_STRIP
}

/// The window a key is of.
fn window_of(key: Key) -> u64 {
    match key {
        Key::Window(id) | Key::Gap(id) => id,
    }
}

/// What a window's badge or box shows: its theme icon, else (a box only) its
/// initial. `Debug` prints which of the two: an initial is a letter of a
/// title.
#[derive(Clone, PartialEq, Eq)]
pub enum Mark {
    /// A theme icon by name.
    Icon(String),
    /// The window's initial, as text.
    Initial(String),
}

impl fmt::Debug for Mark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Mark::Icon(_) => "Icon(..)",
            Mark::Initial(_) => "Initial(..)",
        })
    }
}

/// What a listed window's badge or box shows: its icon, else its initial.
pub(super) fn window_mark(window: &Window) -> Mark {
    match window.icon_name.as_deref().filter(|name| !name.is_empty()) {
        Some(name) => Mark::Icon(name.to_owned()),
        None => Mark::Initial(initial(window)),
    }
}

/// The first visible character of the window's title (its application id
/// when it has none), upper-cased, for a box without an icon; "?" when there
/// is nothing printable.
pub(crate) fn initial(window: &Window) -> String {
    [window.title.as_deref(), window.app_id.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|text| {
            text.graphemes(true)
                .find(|g| g.chars().any(|c| !c.is_whitespace() && !c.is_control()))
        })
        .map_or_else(|| NO_INITIAL.to_owned(), str::to_uppercase)
}

/// The window's title as its thumbnail names it, bounded.
fn title(window: &Window) -> String {
    truncate_title(
        window
            .title
            .as_deref()
            .filter(|t| !t.is_empty())
            .or(window.app_id.as_deref())
            .unwrap_or(""),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_ui::BTN_LEFT;

    use super::*;

    const FULL: Reduced = Reduced::Opacity;

    const LW: (f32, f32) = (1100.0, 888.0);
    const VS: (f32, f32) = (840.0, 888.0);
    const ST: (f32, f32) = (1280.0, 800.0);
    const SL: (f32, f32) = (560.0, 888.0);
    const SI: (f32, f32) = (840.0, 520.0);
    const BO: (f32, f32) = (700.0, 600.0);
    const KI: (f32, f32) = (426.0, 888.0);

    /// The preview's stage, so the layout's numbers apply as they are.
    const OUTPUT: (f32, f32) = (1100.0, 960.0);
    const BAR: f32 = 40.0;
    /// The right button, which arms nothing.
    const BTN_RIGHT: u32 = 0x111;
    /// A point of the notches' reach.
    const IN_SCALE: (f32, f32) = (4.0, 500.0);
    /// A point of the strip no thumbnail reaches.
    const BESIDE: (f32, f32) = (200.0, 500.0);
    /// One mouse wheel notch: the compositor's 15 px (libinput's 15° notch).
    const NOTCH: f32 = 15.0;
    /// The window on its way in.
    const KITTY: u64 = 99;

    impl Shelf {
        fn scroll(&self) -> usize {
            self.scroll
        }
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn motion((x, y): (f32, f32)) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    fn press((x, y): (f32, f32), button: u32) -> InputEvent {
        InputEvent::PointerPress {
            x,
            y,
            button,
            serial: 1,
        }
    }

    fn release((x, y): (f32, f32), button: u32) -> InputEvent {
        InputEvent::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        }
    }

    fn wheel((x, y): (f32, f32), vertical: f32) -> InputEvent {
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical,
            notches: 0.0,
        }
    }

    /// A menu that lies over any column.
    const EVERYWHERE: &[Rect] = &[Rect {
        x: 0.0,
        y: 0.0,
        w: 3000.0,
        h: 2000.0,
    }];

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn middle(rect: Rect) -> (f32, f32) {
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
    }

    /// The first `n` windows of the preview's list, newest first, ids from 1.
    fn list(n: usize) -> Vec<Listed> {
        [LW, VS, ST, SL, SI, BO, LW, SI, VS]
            .into_iter()
            .cycle()
            .take(n)
            .zip(1..)
            .map(|(proportion, id)| Listed {
                id,
                proportion,
                pictured: true,
            })
            .collect()
    }

    /// [`list`] under `window`, the newest, of proportion [`KI`].
    fn under(window: u64, n: usize) -> Vec<Listed> {
        let newest = Listed {
            id: window,
            proportion: KI,
            pictured: true,
        };
        std::iter::once(newest).chain(list(n)).collect()
    }

    fn incoming(window: u64, in_zone: bool) -> Incoming {
        Incoming {
            window,
            proportion: KI,
            icon: Some("kitty".to_owned()),
            in_zone,
            pictured: false,
            dragged: true,
        }
    }

    fn window(id: u64, title: Option<&str>, app_id: Option<&str>, icon: Option<&str>) -> Window {
        Window {
            id,
            app_id: app_id.map(str::to_owned),
            title: title.map(str::to_owned),
            icon_name: icon.map(str::to_owned),
        }
    }

    /// A shelf over the first `n` windows at `t0`, its strip covered.
    fn hidden(n: usize, t0: Instant) -> (Shelf, Vec<Listed>) {
        let windows = list(n);
        let mut shelf = Shelf::new(OUTPUT, BAR);
        shelf.set_list(&windows, t0, FULL);
        assert_eq!(shelf.mode(), Mode::Hidden);
        (shelf, windows)
    }

    /// A shelf over the first `n` windows at `t0`, its strip free.
    fn shown(n: usize, t0: Instant) -> (Shelf, Vec<Listed>) {
        let (mut shelf, windows) = hidden(n, t0);
        shelf.set_covered(false, &windows, t0, FULL);
        assert_eq!(shelf.mode(), Mode::Shown);
        (shelf, windows)
    }

    /// A covered shelf over the first `n` windows that peeks at `t0`, the
    /// pointer on the strip beside the column.
    fn peeking(n: usize, t0: Instant) -> (Shelf, Vec<Listed>) {
        let (mut shelf, windows) = hidden(n, t0);
        shelf.pointer(&motion(IN_SCALE), &windows, t0, FULL);
        shelf.pointer(&motion(BESIDE), &windows, t0, FULL);
        assert_eq!(shelf.mode(), Mode::Peek);
        (shelf, windows)
    }

    #[test]
    fn a_thumb_carries_the_size_it_is_going_to() {
        let t0 = Instant::now();
        let (mut shelf, mut windows) = shown(1, t0);
        let t1 = ms(t0, 1000);
        let at = |shelf: &Shelf, now: Instant| {
            let picture = shelf.picture(now);
            let thumb = thumb(&picture, Key::Window(1)).expect("a thumbnail");
            ((thumb.rect.w, thumb.rect.h), thumb.settled)
        };
        assert_eq!(at(&shelf, t1), ((134.0, 108.0), (134.0, 108.0)));
        // Its picture arrives with another proportion: the box travels, the
        // settled size is the new one at once.
        windows[0].proportion = VS;
        assert!(shelf.set_list(&windows, t1, FULL));
        let (flying, settled) = at(&shelf, ms(t1, 50));
        assert!(flying.0 < 134.0 && flying.0 > 102.0, "{flying:?}");
        assert_eq!(settled, (102.0, 108.0));
        assert_eq!(at(&shelf, ms(t1, 1000)), ((102.0, 108.0), (102.0, 108.0)));
    }

    fn thumb(picture: &Picture, key: Key) -> Option<&Thumb> {
        picture.thumbs.iter().find(|t| t.key == key)
    }

    fn place(picture: &Picture, key: Key) -> Option<Rect> {
        thumb(picture, key).map(|t| t.rect)
    }

    /// The thumbnails of `window` in the picture, of either kind.
    fn of(picture: &Picture, window: u64) -> Vec<Key> {
        picture
            .thumbs
            .iter()
            .map(|t| t.key)
            .filter(|key| [Key::Window(window), Key::Gap(window)].contains(key))
            .collect()
    }

    fn rects(picture: &Picture) -> Vec<Rect> {
        picture.thumbs.iter().map(|t| t.rect).collect()
    }

    fn restores(effects: &[Effect]) -> Vec<(u64, Rect)> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Restore { window_id, rect } => Some((*window_id, *rect)),
                Effect::Redraw => None,
            })
            .collect()
    }

    /// Where the layout puts the thumbnails of `windows` at `scroll`.
    fn laid(windows: &[Listed], scroll: usize) -> Vec<Rect> {
        let entries: Vec<Entry> = windows
            .iter()
            .map(|w| Entry {
                key: Key::Window(w.id),
                proportion: w.proportion,
                face: Face::Picture,
            })
            .collect();
        layout::slots(&entries, scroll, OUTPUT, BAR)
            .iter()
            .map(|slot| slot.rect)
            .collect()
    }

    fn between(value: f32, a: f32, b: f32) -> bool {
        value > a.min(b) && value < a.max(b)
    }

    #[test]
    fn until_the_first_event_the_strip_counts_as_covered() {
        let t0 = Instant::now();
        let windows = list(1);
        let mut s = Shelf::new(OUTPUT, BAR);
        assert!(s.covered());
        assert!(s.set_list(&windows, t0, FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        assert!(s.covered());
        let settled = s.picture(ms(t0, 350));
        assert_eq!((settled.scale_alpha, settled.scale_size), (1.0, 1.0));
        assert!(settled.thumbs.is_empty());
        assert!(!settled.is_empty());
        assert!(s.hit_rects().is_empty(), "a hidden column takes no pointer");
    }

    #[test]
    fn nothing_shows_without_windows_or_a_drag() {
        let t0 = Instant::now();
        let mut s = Shelf::new(OUTPUT, BAR);
        assert!(!s.set_list(&[], t0, FULL));
        assert_eq!(s.mode(), Mode::Nothing);
        assert!(s.picture(t0).is_empty());
        assert!(s.pointer(&motion(IN_SCALE), &[], t0, FULL).is_empty());
        assert!(s.pointer(&wheel(IN_SCALE, NOTCH), &[], t0, FULL).is_empty());
        assert_eq!(s.mode(), Mode::Nothing);
        assert_eq!(s.due(t0), None);
        assert!(!s.is_animating(t0));
        assert_eq!(s.gap_rect(), None);
        assert!(s.hit_rects().is_empty());
        // A free strip with nothing to put on it shows nothing either.
        assert!(!s.set_covered(false, &[], t0, FULL));
        assert_eq!(s.mode(), Mode::Nothing);
        assert!(s.picture(ms(t0, 350)).is_empty());
    }

    #[test]
    fn a_free_strip_shows_the_column_and_a_covered_one_the_scale() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(1, t0);
        assert!(s.set_covered(false, &windows, t0, FULL));
        assert_eq!(s.mode(), Mode::Shown);
        assert!(!s.covered());
        let p = s.picture(ms(t0, 350));
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        assert_eq!(p.thumbs.len(), 1);
        let t = &p.thumbs[0];
        assert_eq!((t.key, t.face), (Key::Window(1), Face::Picture));
        assert_eq!(t.rect, rect(20.0, 437.0, 134.0, 108.0));
        assert_eq!((t.turn, t.size, t.factor), (22.0, 1.0, 1.0));
        assert_eq!(
            (t.alpha, t.blur, t.veil, t.icon_alpha),
            (1.0, 0.0, 0.0, 1.0)
        );
        assert_eq!(s.hit_rects(), [rect(20.0, 437.0, 134.0, 108.0)]);
        assert!(!s.set_covered(false, &windows, ms(t0, 350), FULL), "again");

        let t1 = ms(t0, 400);
        assert!(s.set_covered(true, &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        let p = s.picture(ms(t1, 350));
        assert!(p.thumbs.is_empty());
        assert_eq!((p.slide, p.fade), (230.0, 0.0));
        assert_eq!((p.scale_alpha, p.scale_size), (1.0, 1.0));
    }

    #[test]
    fn show_and_hide_take_350_ms() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(1, t0);
        let p = s.picture(ms(t0, 175));
        assert!(between(p.slide, 0.0, 230.0), "{}", p.slide);
        assert!(between(p.fade, 0.0, 1.0), "{}", p.fade);
        assert_eq!(p.thumbs.len(), 1, "the column is drawn as it comes");
        assert!(s.is_animating(ms(t0, 349)));
        assert!(!s.is_animating(ms(t0, 350)));

        let t1 = ms(t0, 400);
        s.set_covered(true, &windows, t1, FULL);
        let p = s.picture(ms(t1, 175));
        assert!(between(p.slide, 0.0, 230.0), "{}", p.slide);
        assert!(between(p.fade, 0.0, 1.0), "{}", p.fade);
        assert_eq!(p.thumbs.len(), 1, "and as it goes");
        // The notches come back: opacity in 200 ms, width from 0 in 350.
        assert!(between(p.scale_alpha, 0.0, 1.0), "{}", p.scale_alpha);
        let p = s.picture(ms(t1, 200));
        assert_eq!(p.scale_alpha, 1.0);
        assert!(between(p.scale_size, 0.0, 1.0), "{}", p.scale_size);
        assert!(s.is_animating(ms(t1, 349)));
        assert!(!s.is_animating(ms(t1, 350)));
    }

    #[test]
    fn motion_in_the_scale_peeks_and_leaving_215_px_hides() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        // Near the notches but past their reach: hidden still, and they widen.
        s.pointer(&motion((30.0, 500.0)), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        assert_eq!(s.picture(ms(t0, 350)).scale_size, NEAR_SIZE);
        // A menu forgets the pointer: they are back to rest once it closes.
        s.set_menu(Some(EVERYWHERE), &windows, t0, FULL);
        s.set_menu(None, &windows, t0, FULL);
        assert_eq!(s.picture(ms(t0, 700)).scale_size, 1.0);
        s.pointer(&motion((30.0, 500.0)), &windows, t0, FULL);
        let effects = s.pointer(&motion(IN_SCALE), &windows, t0, FULL);
        assert_eq!(effects, [Effect::Redraw]);
        assert_eq!(s.mode(), Mode::Peek);
        assert!(s
            .pointer(&motion((215.0, 500.0)), &windows, t0, FULL)
            .is_empty());
        assert_eq!(s.mode(), Mode::Peek);
        let effects = s.pointer(&motion((216.0, 500.0)), &windows, t0, FULL);
        assert_eq!(effects, [Effect::Redraw]);
        assert_eq!(s.mode(), Mode::Hidden);
        // Back on the strip, but not through the scale: hidden still.
        s.pointer(&motion(BESIDE), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        s.pointer(&motion(IN_SCALE), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Peek);
        s.pointer(&InputEvent::PointerLeave, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        // A peek shows the column and hides the scale.
        s.pointer(&motion(IN_SCALE), &windows, t0, FULL);
        let p = s.picture(ms(t0, 350));
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        assert_eq!(rects(&p), laid(&windows, 0));
    }

    #[test]
    fn the_list_emptying_closes_a_peek_without_a_leave() {
        let t0 = Instant::now();
        let (mut s, windows) = peeking(3, t0);
        assert!(s.set_list(&[], t0, FULL));
        assert_eq!(s.mode(), Mode::Nothing);
        assert!(s.set_list(&list(1), t0, FULL));
        assert_eq!(s.mode(), Mode::Hidden, "not a peek");
        // Nor does the sample from before come back when the strip changes.
        s.set_covered(false, &windows, t0, FULL);
        s.set_covered(true, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        assert!(s.picture(ms(t0, 2000)).thumbs.is_empty());
    }

    #[test]
    fn a_pointer_on_the_shelf_keeps_it_as_a_peek_when_its_strip_is_covered() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        let t1 = ms(t0, 400);
        let on = middle(rect(20.0, 441.0, 102.0, 108.0));
        s.pointer(&motion(on), &windows, t1, FULL);
        assert!(s.set_covered(true, &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Peek);
        assert_eq!(s.picture(ms(t1, 350)).fade, 1.0);
        s.pointer(&InputEvent::PointerLeave, &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        // With no pointer on it, it hides.
        let (mut s, windows) = shown(3, t0);
        s.set_covered(true, &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
    }

    #[test]
    fn a_hold_that_runs_out_under_the_pointer_becomes_a_peek() {
        let t0 = Instant::now();
        let (mut s, windows) = peeking(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hold);
        let listed = under(KITTY, 3);
        s.set_list(&listed, t0, FULL);
        s.tick(&listed, ms(t0, 450), FULL);
        assert_eq!(s.mode(), Mode::Hold);
        assert!(s.tick(&listed, ms(t0, 1200), FULL));
        assert_eq!(s.mode(), Mode::Peek, "the column stays");
        assert_eq!(s.picture(ms(t0, 1200)).fade, 1.0);
        s.pointer(&InputEvent::PointerLeave, &listed, ms(t0, 1300), FULL);
        assert_eq!(s.mode(), Mode::Hidden);
    }

    #[test]
    fn hover_turns_to_8_degrees_and_grows_in_200_ms() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(1, t0);
        let t1 = ms(t0, 400);
        let on = middle(rect(20.0, 437.0, 134.0, 108.0));
        let effects = s.pointer(&motion(on), &windows, t1, FULL);
        assert_eq!(effects, [Effect::Redraw]);
        let at = |s: &Shelf, now| {
            let p = s.picture(now);
            thumb(&p, Key::Window(1)).map(|t| (t.turn, t.size, t.veil))
        };
        let (turn, size, veil) = at(&s, ms(t1, 100)).unwrap_or_default();
        assert!(between(turn, 8.0, 22.0), "{turn}");
        assert!(between(size, 1.0, 1.06), "{size}");
        assert_eq!(veil, 1.0, "the veil takes 100 ms");
        assert_eq!(at(&s, ms(t1, 200)), Some((8.0, 1.06, 1.0)));
        // The flat rectangle does not change, nor what takes the pointer.
        let p = s.picture(ms(t1, 200));
        assert_eq!(rects(&p), [rect(20.0, 437.0, 134.0, 108.0)]);
        // Moving inside the same thumbnail changes nothing.
        let t2 = ms(t1, 300);
        assert!(s
            .pointer(&motion((on.0 + 2.0, on.1)), &windows, t2, FULL)
            .is_empty());
        // Leaving it: back to 22 degrees and its size.
        let effects = s.pointer(&motion(BESIDE), &windows, t2, FULL);
        assert_eq!(effects, [Effect::Redraw]);
        assert_eq!(at(&s, ms(t2, 200)), Some((22.0, 1.0, 0.0)));
        assert!(!s.is_animating(ms(t2, 200)));
    }

    #[test]
    fn a_press_shrinks_to_0_96() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(1, t0);
        let t1 = ms(t0, 400);
        let on = middle(rect(20.0, 437.0, 134.0, 108.0));
        s.pointer(&motion(on), &windows, t1, FULL);
        let t2 = ms(t1, 300);
        let effects = s.pointer(&press(on, BTN_LEFT), &windows, t2, FULL);
        assert_eq!(effects, [Effect::Redraw]);
        let at = |s: &Shelf, now| {
            let p = s.picture(now);
            thumb(&p, Key::Window(1)).map(|t| (t.turn, t.size))
        };
        let (_, size) = at(&s, ms(t2, 100)).unwrap_or_default();
        assert!(between(size, 0.96, 1.06), "{size}");
        assert_eq!(at(&s, ms(t2, 200)), Some((8.0, 0.96)));
        // Off the thumbnail while held: it takes its size back.
        let t3 = ms(t2, 300);
        s.pointer(&motion(BESIDE), &windows, t3, FULL);
        assert_eq!(at(&s, ms(t3, 200)), Some((22.0, 1.0)));
        // Back on it, still held: pressed again, and the release restores.
        let t4 = ms(t3, 300);
        s.pointer(&motion(on), &windows, t4, FULL);
        assert_eq!(at(&s, ms(t4, 200)), Some((8.0, 0.96)));
        let done = restores(&s.pointer(&release(on, BTN_LEFT), &windows, ms(t4, 200), FULL));
        assert_eq!(done, [(1, rect(20.0, 437.0, 134.0, 108.0))]);
    }

    #[test]
    fn a_click_restores_with_the_flat_rect_and_the_thumbnail_leaves_at_once() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        let t1 = ms(t0, 400);
        let second = rect(20.0, 441.0, 102.0, 108.0);
        let down = s.pointer(&press(middle(second), BTN_LEFT), &windows, t1, FULL);
        assert!(restores(&down).is_empty());
        let up = s.pointer(&release(middle(second), BTN_LEFT), &windows, t1, FULL);
        let restore = Effect::Restore {
            window_id: 2,
            rect: second,
        };
        assert_eq!(up, [Effect::Redraw, restore]);
        // The list still holds it: no thumbnail of it at any opacity, now or
        // after another event, and the others close the place it left.
        for n in [0, 75, 150, 400] {
            assert!(of(&s.picture(ms(t1, n)), 2).is_empty(), "+{n} ms");
        }
        s.pointer(&motion(BESIDE), &windows, ms(t1, 20), FULL);
        assert!(of(&s.picture(ms(t1, 20)), 2).is_empty());
        assert_eq!(s.hit_rects().len(), 2);
        let settled = s.picture(ms(t1, 220));
        assert_eq!(
            rects(&settled),
            [
                rect(20.0, 378.0, 134.0, 108.0),
                rect(20.0, 504.0, 160.0, 100.0)
            ]
        );
        // The list without it changes nothing more.
        let left = [windows[0], windows[2]];
        assert!(!s.set_list(&left, ms(t1, 220), FULL));
        assert_eq!(s.due(ms(t1, 220)), None);
    }

    #[test]
    fn a_restore_that_does_not_happen_brings_the_thumbnail_back() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        let t1 = ms(t0, 400);
        let second = middle(rect(20.0, 441.0, 102.0, 108.0));
        s.pointer(&press(second, BTN_LEFT), &windows, t1, FULL);
        s.pointer(&release(second, BTN_LEFT), &windows, t1, FULL);
        s.pointer(&InputEvent::PointerLeave, &windows, t1, FULL);
        // The list keeps the window: after the hold's time it is back.
        assert_eq!(s.due(t1), Some(HOLD));
        assert!(!s.tick(&windows, ms(t1, 1199), FULL));
        assert!(of(&s.picture(ms(t1, 1199)), 2).is_empty());
        assert!(s.tick(&windows, ms(t1, 1200), FULL));
        assert_eq!(s.due(ms(t1, 1200)), None);
        let back = s.picture(ms(t1, 1400));
        assert_eq!(rects(&back), laid(&windows, 0));
        assert_eq!(thumb(&back, Key::Window(2)).map(|t| t.alpha), Some(1.0));
        // The only window clicked away: nothing shows meanwhile.
        let (mut s, windows) = shown(1, t0);
        let only = middle(rect(20.0, 437.0, 134.0, 108.0));
        s.pointer(&press(only, BTN_LEFT), &windows, t1, FULL);
        s.pointer(&release(only, BTN_LEFT), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Nothing);
        // Minimized again before the list ever dropped it: it lands.
        s.land(incoming(1, true), &windows, ms(t1, 100), FULL);
        assert_eq!(s.mode(), Mode::Hold);
        assert_eq!(of(&s.picture(ms(t1, 500)), 1), [Key::Gap(1)]);
    }

    #[test]
    fn a_press_on_one_thumbnail_released_on_another_restores_nothing() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        let t1 = ms(t0, 400);
        let first = middle(rect(20.0, 315.0, 134.0, 108.0));
        let second = middle(rect(20.0, 441.0, 102.0, 108.0));
        let mut send = |ev: InputEvent| restores(&s.pointer(&ev, &windows, t1, FULL));
        send(press(first, BTN_LEFT));
        send(motion(second));
        assert!(send(release(second, BTN_LEFT)).is_empty());
        // That release disarmed the press: a second one restores nothing.
        assert!(send(release(first, BTN_LEFT)).is_empty());
        // A release away from every thumbnail disarms too.
        send(press(second, BTN_LEFT));
        send(release(BESIDE, BTN_LEFT));
        assert!(send(release(second, BTN_LEFT)).is_empty());
        // Another button does nothing.
        send(press(second, BTN_RIGHT));
        assert!(send(release(second, BTN_RIGHT)).is_empty());
        // A leave disarms.
        send(press(second, BTN_LEFT));
        send(InputEvent::PointerLeave);
        assert!(send(release(second, BTN_LEFT)).is_empty());
        // Pressed and released on the same one: its own window.
        send(press(first, BTN_LEFT));
        let done = send(release(first, BTN_LEFT));
        assert_eq!(done, [(1, rect(20.0, 315.0, 134.0, 108.0))]);
    }

    #[test]
    fn a_faded_thumbnail_restores_from_its_small_rect() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(9, t0);
        let t1 = ms(t0, 400);
        let seventh = rect(20.0, 823.0, 60.0, 49.0);
        let far = s.picture(t1);
        let look = thumb(&far, Key::Window(7)).map(|t| (t.rect, t.alpha, t.blur, t.factor));
        assert_eq!(look, Some((seventh, 0.25, 4.0, 0.45)));
        s.pointer(&press(middle(seventh), BTN_LEFT), &windows, t1, FULL);
        let done = restores(&s.pointer(&release(middle(seventh), BTN_LEFT), &windows, t1, FULL));
        assert_eq!(done, [(7, seventh)]);
    }

    #[test]
    fn the_gap_takes_no_pointer() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, true)), &windows, t0, FULL);
        let t1 = ms(t0, 400);
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        assert_eq!(s.gap_rect(), Some(gap));
        assert_eq!(s.hit_rects().len(), 3);
        assert!(!s.hit_rects().contains(&gap));
        let mut send = |ev: InputEvent| s.pointer(&ev, &windows, t1, FULL);
        assert!(send(motion(middle(gap))).is_empty());
        assert!(send(press(middle(gap), BTN_LEFT)).is_empty());
        assert!(send(release(middle(gap), BTN_LEFT)).is_empty());
        let p = s.picture(ms(t1, 200));
        let look = thumb(&p, Key::Gap(KITTY)).map(|t| (t.turn, t.size, t.veil));
        assert_eq!(look, Some((0.0, 1.0, 0.0)));
        // Nor the place of a window that is landing.
        s.land(incoming(KITTY, true), &windows, t1, FULL);
        let listed = under(KITTY, 3);
        s.set_list(&listed, t1, FULL);
        assert_eq!(s.hit_rects().len(), 3);
        let t2 = ms(t1, 100);
        s.pointer(&press(middle(gap), BTN_LEFT), &listed, t2, FULL);
        let up = s.pointer(&release(middle(gap), BTN_LEFT), &listed, t2, FULL);
        assert!(up.is_empty(), "{up:?}");
        // Once it is a thumbnail it does.
        s.tick(&listed, ms(t1, 450), FULL);
        assert_eq!(s.hit_rects().len(), 4);
        assert!(s.hit_rects().contains(&gap));
    }

    #[test]
    fn the_wheel_moves_the_centre_between_the_third_from_each_end() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(9, t0);
        assert_eq!(s.hit_rects(), laid(&windows, 0));
        for step in 1..=4 {
            let now = ms(t0, 400 * step);
            let effects = s.pointer(&wheel(BESIDE, NOTCH), &windows, now, FULL);
            assert_eq!(effects, [Effect::Redraw], "step {step}");
            assert_eq!(s.scroll(), step as usize);
        }
        let t1 = ms(t0, 2000);
        assert_eq!(s.hit_rects(), laid(&windows, 4));
        assert_eq!(rects(&s.picture(t1)), laid(&windows, 4));
        // The third from the bottom is the last centre.
        assert!(s
            .pointer(&wheel(BESIDE, NOTCH), &windows, t1, FULL)
            .is_empty());
        assert_eq!(s.scroll(), 4);
        for step in 1..=4 {
            let effects = s.pointer(&wheel(BESIDE, -NOTCH), &windows, t1, FULL);
            assert_eq!(effects, [Effect::Redraw], "step {step}");
        }
        assert_eq!(s.scroll(), 0);
        assert!(s
            .pointer(&wheel(BESIDE, -NOTCH), &windows, t1, FULL)
            .is_empty());
        assert_eq!(s.hit_rects(), laid(&windows, 0));
        // A list that shrinks under a scrolled column keeps it in range.
        s.pointer(&wheel(BESIDE, 4.0 * NOTCH), &windows, t1, FULL);
        let fewer = list(7);
        s.set_list(&fewer, t1, FULL);
        assert_eq!(s.scroll(), 2);
        assert_eq!(s.hit_rects(), laid(&fewer, 2));
    }

    #[test]
    fn the_wheel_is_ignored_with_five_windows_outside_215_px_during_a_drag_and_while_hidden() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(5, t0);
        assert!(s
            .pointer(&wheel(BESIDE, NOTCH), &windows, t0, FULL)
            .is_empty());
        assert_eq!(s.scroll(), 0);

        let (mut s, windows) = shown(9, t0);
        assert!(s
            .pointer(&wheel((216.0, 500.0), NOTCH), &windows, t0, FULL)
            .is_empty());
        assert_eq!(s.scroll(), 0);
        // A horizontal scroll is no step.
        let sideways = InputEvent::Axis {
            x: BESIDE.0,
            y: BESIDE.1,
            horizontal: 30.0,
            vertical: 0.0,
            notches: 0.0,
        };
        assert!(s.pointer(&sideways, &windows, t0, FULL).is_empty());
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        assert!(s
            .pointer(&wheel(BESIDE, NOTCH), &windows, t0, FULL)
            .is_empty());
        assert_eq!(s.scroll(), 0);
        // Nor while a window lands.
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        assert!(s
            .pointer(&wheel(BESIDE, NOTCH), &windows, t0, FULL)
            .is_empty());
        assert_eq!(s.scroll(), 0);

        // A wheel on the notches only widens them.
        let (mut s, windows) = hidden(9, t0);
        s.pointer(&wheel(IN_SCALE, NOTCH), &windows, t0, FULL);
        assert_eq!((s.scroll(), s.mode()), (0, Mode::Hidden));
    }

    #[test]
    fn one_notch_is_one_step_and_a_flick_at_most_four() {
        assert_eq!(NOTCH as i32, crate::tray::model::SCROLL_PX_PER_STEP);
        let t0 = Instant::now();
        let (mut s, windows) = shown(12, t0);
        let mut roll = |vertical: f32| {
            let effects = s.pointer(&wheel(BESIDE, vertical), &windows, t0, FULL);
            (effects.contains(&Effect::Redraw), s.scroll())
        };
        assert_eq!(roll(NOTCH), (true, 1));
        assert_eq!(roll(-NOTCH), (true, 0));
        // A touchpad's small deltas: seven of 2 px are no step, the eighth is.
        for _ in 0..7 {
            assert_eq!(roll(2.0), (false, 0));
        }
        assert_eq!(roll(2.0), (true, 1));
        // Non-finite deltas do nothing and keep the rest (1 px): 14 more make a step.
        for hostile in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(roll(hostile), (false, 1), "{hostile}");
        }
        assert_eq!(roll(14.0), (true, 2));
        assert_eq!(roll(10.0 * NOTCH), (true, 6));
        assert_eq!(roll(-10.0 * NOTCH), (true, 2));
        assert_eq!(roll(1.0e30), (true, 6), "a huge delta is one flick");
    }

    #[test]
    fn a_slot_that_comes_into_view_fades_in_and_one_that_leaves_fades_out_in_150_ms() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(9, t0);
        let t1 = ms(t0, 400);
        assert!(of(&s.picture(t1), 8).is_empty(), "the eighth is not drawn");
        s.pointer(&wheel(BESIDE, NOTCH), &windows, t1, FULL);
        let eighth = laid(&windows, 1)[7];
        assert!(of(&s.picture(t1), 8).is_empty(), "it starts at nothing");
        let coming = s.picture(ms(t1, 75));
        let look = thumb(&coming, Key::Window(8)).map(|t| (t.rect, t.blur, t.factor));
        assert_eq!(
            look,
            Some((eighth, 4.0, 0.45)),
            "in its place from the start"
        );
        let alpha = thumb(&coming, Key::Window(8)).map_or(0.0, |t| t.alpha);
        assert!(between(alpha, 0.0, 0.25), "{alpha}");
        let there = s.picture(ms(t1, 150));
        assert_eq!(thumb(&there, Key::Window(8)).map(|t| t.alpha), Some(0.25));

        // Two more steps: the first window, at 60 %, is no longer drawn.
        let t2 = ms(t1, 400);
        let first = laid(&windows, 1)[0];
        assert_eq!(place(&s.picture(t2), Key::Window(1)), Some(first));
        s.pointer(&wheel(BESIDE, 2.0 * NOTCH), &windows, t2, FULL);
        assert!(!s.hit_rects().contains(&first), "it takes no pointer now");
        let going = s.picture(ms(t2, 75));
        assert_eq!(place(&going, Key::Window(1)), Some(first), "where it was");
        let alpha = thumb(&going, Key::Window(1)).map_or(0.0, |t| t.alpha);
        assert!(between(alpha, 0.0, 0.6), "{alpha}");
        assert!(of(&s.picture(ms(t2, 150)), 1).is_empty());
        assert!(
            !s.tick(&windows, ms(t2, 150), FULL),
            "its track goes unseen"
        );
        assert!(!s.is_animating(ms(t2, 200)));
        assert!(!s.tick(&windows, ms(t2, 200), FULL));
        assert_eq!(rects(&s.picture(ms(t2, 200))), laid(&windows, 3));
    }

    #[test]
    fn a_thumbnail_changes_place_and_size_in_200_ms() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(6, t0);
        let t1 = ms(t0, 400);
        s.pointer(&wheel(BESIDE, NOTCH), &windows, t1, FULL);
        let first = |s: &Shelf, n| {
            let p = s.picture(ms(t1, n));
            thumb(&p, Key::Window(1)).map(|t| (t.rect, t.alpha, t.blur, t.factor))
        };
        let (mid, alpha, blur, factor) =
            first(&s, 100).unwrap_or((rect(0.0, 0.0, 0.0, 0.0), 0.0, 0.0, 0.0));
        assert!(between(mid.h, 76.0, 108.0), "{mid:?}");
        assert!(between(mid.w, 94.0, 134.0), "{mid:?}");
        assert!(between(alpha, 0.6, 1.0), "{alpha}");
        assert!(between(blur, 0.0, 1.5), "{blur}");
        assert_eq!(factor, 0.7, "the factor is where it is going");
        let small = rect(20.0, 149.0, 94.0, 76.0);
        assert_eq!(first(&s, 200), Some((small, 0.6, 1.5, 0.7)));
        // The second moves up without changing size.
        let second = |n| place(&s.picture(ms(t1, n)), Key::Window(2)).map(|r| r.y);
        assert!(second(100).is_some_and(|y| between(y, 238.0, 275.0)));
        assert_eq!(second(200), Some(238.0));
        assert!(!s.is_animating(ms(t1, 200)));
    }

    #[test]
    fn a_window_that_leaves_the_list_fades_out_where_it_was() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        let t1 = ms(t0, 400);
        let left = [windows[0], windows[2]];
        assert!(s.set_list(&left, t1, FULL));
        let second = rect(20.0, 441.0, 102.0, 108.0);
        let going = s.picture(ms(t1, 75));
        assert_eq!(place(&going, Key::Window(2)), Some(second));
        let alpha = thumb(&going, Key::Window(2)).map_or(0.0, |t| t.alpha);
        assert!(between(alpha, 0.0, 1.0), "{alpha}");
        assert_eq!(s.hit_rects().len(), 2, "it takes no pointer as it goes");
        // The others close up meanwhile, in 200 ms.
        let third = |n| place(&s.picture(ms(t1, n)), Key::Window(3)).map(|r| r.y);
        assert!(third(100).is_some_and(|y| between(y, 504.0, 567.0)));
        assert_eq!(third(200), Some(504.0));
        assert!(of(&s.picture(ms(t1, 150)), 2).is_empty());
        assert!(!s.tick(&left, ms(t1, 150), FULL), "its track goes unseen");
        assert!(!s.is_animating(ms(t1, 200)));
        // It comes back while it fades: the same thumbnail, where it was.
        let (mut s, windows) = shown(3, t0);
        s.set_list(&left, t1, FULL);
        s.set_list(&windows, ms(t1, 75), FULL);
        let back = s.picture(ms(t1, 75));
        assert_eq!(place(&back, Key::Window(2)), Some(second));
        let settled = s.picture(ms(t1, 275));
        assert_eq!(rects(&settled), laid(&windows, 0));
        assert_eq!(thumb(&settled, Key::Window(2)).map(|t| t.alpha), Some(1.0));
    }

    #[test]
    fn a_drag_shows_the_column_with_a_flat_gap_on_top() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        assert!(s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL));
        assert_eq!(s.mode(), Mode::Drag);
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        assert_eq!(s.gap_rect(), Some(gap), "known before any frame");
        let t1 = ms(t0, 350);
        let p = s.picture(t1);
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        let top = &p.thumbs[0];
        assert_eq!(
            (top.key, top.face, top.rect),
            (Key::Gap(KITTY), Face::Gap, gap)
        );
        assert_eq!((top.turn, top.size, top.alpha), (0.0, 1.0, 1.0));
        assert_eq!(top.icon_alpha, 0.45);
        assert_eq!(
            rects(&p)[1..],
            [
                rect(20.0, 378.0, 134.0, 108.0),
                rect(20.0, 504.0, 102.0, 108.0),
                rect(20.0, 630.0, 160.0, 100.0)
            ]
        );
        assert!(p.thumbs[1..].iter().all(|t| t.turn == 22.0));
        // In the drop zone its icon brightens.
        assert!(s.set_drag(Some(incoming(KITTY, true)), &windows, t1, FULL));
        let icon = |n| thumb(&s.picture(ms(t1, n)), Key::Gap(KITTY)).map(|t| t.icon_alpha);
        assert!(icon(100).is_some_and(|a| between(a, 0.45, 0.85)));
        assert_eq!(icon(200), Some(0.85));
        assert_eq!(s.gap_rect(), Some(gap));
        // Asking again changes nothing; a new icon does.
        assert!(!s.set_drag(Some(incoming(KITTY, true)), &windows, ms(t1, 200), FULL));
        let renamed = Incoming {
            icon: None,
            ..incoming(KITTY, true)
        };
        assert!(s.set_drag(Some(renamed), &windows, ms(t1, 200), FULL));
    }

    #[test]
    fn a_drag_over_an_empty_shelf_shows_the_gap_alone() {
        let t0 = Instant::now();
        let mut s = Shelf::new(OUTPUT, BAR);
        assert!(s.set_drag(Some(incoming(KITTY, false)), &[], t0, FULL));
        assert_eq!(s.mode(), Mode::Drag);
        let gap = rect(20.0, 437.0, 52.0, 108.0);
        assert_eq!(s.gap_rect(), Some(gap));
        let p = s.picture(ms(t0, 350));
        assert_eq!(rects(&p), [gap]);
        assert_eq!(p.scale_alpha, 0.0);
        assert!(s.hit_rects().is_empty());
        // It ends without a minimize: nothing is left.
        let t1 = ms(t0, 400);
        assert!(s.set_drag(None, &[], t1, FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Nothing, None));
        assert!(s.picture(ms(t1, 350)).is_empty());
        s.tick(&[], ms(t1, 350), FULL);
        assert!(!s.is_animating(ms(t1, 350)));
    }

    #[test]
    fn a_drag_that_ends_hides_a_covered_shelf_and_forgets_an_old_pointer_sample() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        assert!(s.set_drag(None, &windows, t0, FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Hidden, None));
        // The pointer was on the strip before the move started, then nothing.
        let (mut s, windows) = peeking(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Drag);
        s.set_drag(None, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden, "the old sample decided nothing");
        // A sample taken during the move keeps the shelf as a peek.
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        s.pointer(&motion(BESIDE), &windows, t0, FULL);
        s.set_drag(None, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Peek);
        // A move that is not here changes nothing.
        assert!(!s.set_drag(None, &windows, t0, FULL));
        assert_eq!(s.mode(), Mode::Peek);
        s.pointer(&InputEvent::PointerLeave, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        // Over a free strip the column simply stays.
        let (mut s, windows) = shown(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        s.set_drag(None, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Shown);
    }

    #[test]
    fn a_dropped_window_lands_on_the_gap_then_turns() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, true)), &windows, t0, FULL);
        let t1 = ms(t0, 400);
        assert!(s.land(incoming(KITTY, true), &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert_eq!(s.due(t1), Some(HOLD));
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        let flat = |s: &Shelf, now| {
            let p = s.picture(now);
            thumb(&p, Key::Gap(KITTY)).map(|t| (t.rect, t.turn, t.alpha, t.icon_alpha))
        };
        assert_eq!(flat(&s, t1), Some((gap, 0.0, 1.0, 0.85)), "the drag's gap");
        // The list holds it 50 ms later: the gap stays 450 ms from then.
        let listed = under(KITTY, 3);
        let t2 = ms(t1, 50);
        s.set_list(&listed, t2, FULL);
        assert_eq!(s.due(t2), Some(GAP_HOLD));
        assert_eq!(s.gap_rect(), Some(gap));
        assert!(!s.tick(&listed, ms(t2, 449), FULL));
        assert_eq!(flat(&s, ms(t2, 449)), Some((gap, 0.0, 1.0, 0.85)));
        assert_eq!(of(&s.picture(ms(t2, 449)), KITTY), [Key::Gap(KITTY)]);
        // Then the thumbnail takes its place, flat, and turns.
        assert!(s.tick(&listed, ms(t2, 450), FULL));
        assert_eq!(s.gap_rect(), None);
        let p = s.picture(ms(t2, 450));
        assert_eq!(of(&p, KITTY), [Key::Window(KITTY)]);
        let look = thumb(&p, Key::Window(KITTY)).map(|t| (t.face, t.rect, t.turn, t.alpha));
        assert_eq!(look, Some((Face::Picture, gap, 0.0, 1.0)));
        let turn = |n| thumb(&s.picture(ms(t2, n)), Key::Window(KITTY)).map(|t| t.turn);
        assert!(turn(550).is_some_and(|a| between(a, 0.0, 22.0)));
        assert_eq!(turn(650), Some(22.0));
        let icon = thumb(&s.picture(ms(t2, 650)), Key::Window(KITTY)).map(|t| t.icon_alpha);
        assert_eq!(icon, Some(1.0));
        // The column stays 1200 ms from the list, then hides: its strip is covered.
        assert_eq!(s.mode(), Mode::Hold);
        assert_eq!(s.due(ms(t2, 450)), Some(Duration::from_millis(750)));
        assert!(!s.tick(&listed, ms(t2, 1199), FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert!(s.tick(&listed, ms(t2, 1200), FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        assert_eq!(s.due(ms(t2, 1200)), None);
        assert!(!s.is_animating(ms(t2, 1550)));
        assert!(!s.tick(&listed, ms(t2, 1550), FULL));
    }

    #[test]
    fn a_bind_minimize_shows_a_hidden_shelf_for_the_landing() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        let t1 = ms(t0, 400);
        assert!(s.land(incoming(KITTY, true), &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Hold);
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        assert_eq!(s.gap_rect(), Some(gap), "at once, before any frame");
        assert!(s.due(t1).is_some_and(|wait| wait <= HOLD));
        let p = s.picture(ms(t1, 350));
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        let look = thumb(&p, Key::Gap(KITTY)).map(|t| (t.rect, t.turn, t.alpha, t.icon_alpha));
        assert_eq!(look, Some((gap, 0.0, 1.0, 0.85)));
        // Over a free strip the mode says so too.
        let (mut s, windows) = shown(3, t0);
        s.land(incoming(KITTY, true), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hold);
        // The list that already holds the window starts the gap's time.
        let (mut s, _) = hidden(3, t0);
        let listed = under(KITTY, 3);
        s.land(incoming(KITTY, true), &listed, t1, FULL);
        assert_eq!(s.due(t1), Some(GAP_HOLD));
        assert_eq!(of(&s.picture(ms(t1, 350)), KITTY), [Key::Gap(KITTY)]);
    }

    #[test]
    fn a_landing_whose_window_never_comes_goes_after_1200_ms() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        assert!(!s.tick(&windows, ms(t0, 1199), FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert_eq!(s.due(ms(t0, 1199)), Some(Duration::from_millis(1)));
        assert!(s.tick(&windows, ms(t0, 1200), FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Hidden, None));
        assert_eq!(s.due(ms(t0, 1200)), None);
        assert!(of(&s.picture(ms(t0, 1350)), KITTY).is_empty());
        // The first window minimized that never comes: nothing is left.
        let mut s = Shelf::new(OUTPUT, BAR);
        assert!(s.land(incoming(KITTY, true), &[], t0, FULL));
        assert_eq!(s.mode(), Mode::Hold, "held with no list yet");
        assert_eq!(s.gap_rect(), Some(rect(20.0, 437.0, 52.0, 108.0)));
        // An empty list again (another sync) keeps it.
        assert!(!s.set_list(&[], ms(t0, 50), FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert!(s.tick(&[], ms(t0, 1200), FULL));
        assert_eq!(s.mode(), Mode::Nothing);
        assert!(s.picture(ms(t0, 1550)).is_empty());
    }

    #[test]
    fn a_refused_minimize_takes_its_gap_back() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        // Another window's refusal is not this one's.
        assert!(!s.cancel_landing(7, &windows, t0, FULL));
        assert_eq!(s.mode(), Mode::Hold);
        let t1 = ms(t0, 400);
        assert!(s.cancel_landing(KITTY, &windows, t1, FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Hidden, None));
        assert_eq!(s.due(t1), None);
        assert!(of(&s.picture(ms(t1, 150)), KITTY).is_empty());
        assert!(s.picture(ms(t1, 350)).thumbs.is_empty());
        // With the pointer on the shelf it stays as a peek.
        let (mut s, windows) = peeking(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        s.cancel_landing(KITTY, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Peek);
    }

    #[test]
    fn a_window_restored_during_its_landing_leaves_no_gap() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        let listed = under(KITTY, 3);
        s.set_list(&listed, ms(t0, 50), FULL);
        let t1 = ms(t0, 200);
        assert!(s.set_list(&windows, t1, FULL));
        assert_eq!(s.gap_rect(), None);
        for n in [0, 75, 300, 450, 1050, 2000] {
            let now = ms(t1, n);
            s.tick(&windows, now, FULL);
            assert!(of(&s.picture(now), KITTY).is_empty(), "+{n} ms");
        }
        assert_eq!(s.mode(), Mode::Hidden, "its hold ran out");
        assert_eq!(s.due(ms(t1, 2000)), None);
        // The only window: nothing at all.
        let mut s = Shelf::new(OUTPUT, BAR);
        s.land(incoming(KITTY, true), &[], t0, FULL);
        s.set_list(&under(KITTY, 0), ms(t0, 50), FULL);
        assert!(s.set_list(&[], t1, FULL));
        assert_eq!(s.mode(), Mode::Nothing);
        assert_eq!(s.due(t1), None);
        assert!(of(&s.picture(t1), KITTY).is_empty());
        assert!(s.picture(ms(t1, 350)).is_empty());
    }

    #[test]
    fn a_second_minimize_during_a_landing_takes_over_the_gap() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        let first = under(KITTY, 3);
        let t1 = ms(t0, 50);
        s.set_list(&first, t1, FULL);
        let t2 = ms(t1, 400);
        let other = Incoming {
            window: 98,
            proportion: SL,
            icon: None,
            in_zone: true,
            pictured: false,
            dragged: true,
        };
        assert!(s.land(other, &first, t2, FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert_eq!(s.gap_rect(), Some(rect(20.0, 189.0, 68.0, 108.0)));
        assert_eq!(s.due(t2), Some(HOLD), "the new one waits for its window");
        // The first window's thumbnail shows at once, flat, and turns.
        let p = s.picture(t2);
        assert_eq!(of(&p, KITTY), [Key::Window(KITTY)]);
        let look = thumb(&p, Key::Window(KITTY)).map(|t| (t.turn, t.alpha));
        assert_eq!(look, Some((0.0, 1.0)));
        let settled = s.picture(ms(t2, 200));
        let look = thumb(&settled, Key::Window(KITTY)).map(|t| (t.rect, t.turn));
        assert_eq!(look, Some((rect(20.0, 315.0, 52.0, 108.0), 22.0)));
        assert_eq!(of(&settled, 98), [Key::Gap(98)]);
        // The second one lands as any does.
        let both: Vec<Listed> = std::iter::once(Listed {
            id: 98,
            proportion: SL,
            pictured: false,
        })
        .chain(first.iter().copied())
        .collect();
        let t3 = ms(t2, 100);
        s.set_list(&both, t3, FULL);
        assert_eq!(s.due(t3), Some(GAP_HOLD));
        s.tick(&both, ms(t3, 450), FULL);
        let p = s.picture(ms(t3, 450));
        assert_eq!(thumb(&p, Key::Window(98)).map(|t| t.face), Some(Face::Box));
    }

    #[test]
    fn a_minimize_while_another_window_is_dragged_leaves_the_drag_its_gap() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        let gap = s.gap_rect();
        assert!(!s.land(incoming(98, true), &windows, t0, FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Drag, gap));
        assert_eq!(s.due(t0), None);
        let t1 = ms(t0, 400);
        assert!(of(&s.picture(t1), 98).is_empty());
        // Its window fades in under the gap when the list holds it.
        let listed = under(98, 3);
        s.set_list(&listed, t1, FULL);
        let p = s.picture(ms(t1, 200));
        assert_eq!(of(&p, 98), [Key::Window(98)]);
        assert_eq!(p.thumbs[0].key, Key::Gap(KITTY));
    }

    #[test]
    fn a_move_elsewhere_ends_a_landing_and_its_hold() {
        let t0 = Instant::now();
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        let listed = under(KITTY, 3);
        s.set_list(&listed, t0, FULL);
        let t1 = ms(t0, 400);
        // Another output's move, a link lost or a duty off.
        assert!(s.set_drag(None, &listed, t1, FULL));
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Hidden, None));
        assert_eq!(s.due(t1), None);
        assert_eq!(of(&s.picture(t1), KITTY), [Key::Window(KITTY)]);
        // A new move here takes the gap of a landing.
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        s.set_drag(Some(incoming(98, false)), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Drag);
        assert_eq!(s.due(t1), None);
        let p = s.picture(ms(t1, 150));
        assert!(of(&p, KITTY).is_empty());
        assert_eq!(of(&p, 98), [Key::Gap(98)]);
        s.set_drag(None, &windows, ms(t1, 150), FULL);
        assert_eq!(s.mode(), Mode::Hidden, "no hold is left behind");
    }

    #[test]
    fn a_window_already_listed_when_its_drag_starts_is_not_doubled() {
        let t0 = Instant::now();
        let listed = under(KITTY, 3);
        let mut s = Shelf::new(OUTPUT, BAR);
        s.set_list(&listed, t0, FULL);
        s.set_drag(Some(incoming(KITTY, true)), &listed, t0, FULL);
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        assert_eq!(s.gap_rect(), Some(gap));
        let p = s.picture(ms(t0, 350));
        assert_eq!(p.thumbs.len(), 4);
        assert_eq!(of(&p, KITTY), [Key::Gap(KITTY)], "its own place is the gap");
        // The list arriving before the move ended: the same gap, once.
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, true)), &windows, t0, FULL);
        let t1 = ms(t0, 400);
        assert!(!s.set_list(&listed, t1, FULL));
        assert_eq!(s.gap_rect(), Some(gap));
        assert_eq!(of(&s.picture(t1), KITTY), [Key::Gap(KITTY)]);
        assert_eq!(s.picture(t1).thumbs.len(), 4);
        // The move ends minimized: the gap goes on as the landing's.
        s.land(incoming(KITTY, true), &listed, t1, FULL);
        assert_eq!(s.due(t1), Some(GAP_HOLD));
        assert_eq!(of(&s.picture(ms(t1, 449)), KITTY), [Key::Gap(KITTY)]);
        s.tick(&listed, ms(t1, 450), FULL);
        let p = s.picture(ms(t1, 450));
        assert_eq!(of(&p, KITTY), [Key::Window(KITTY)]);
        assert_eq!(place(&p, Key::Window(KITTY)), Some(gap));
    }

    #[test]
    fn the_scroll_is_forgotten_by_a_drag_a_landing_and_a_hide() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(9, t0);
        let two = wheel(BESIDE, 2.0 * NOTCH);
        s.pointer(&two, &windows, t0, FULL);
        assert_eq!(s.scroll(), 2);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        assert_eq!(s.scroll(), 0);
        s.set_drag(None, &windows, t0, FULL);
        assert_eq!(s.hit_rects(), laid(&windows, 0));

        s.pointer(&two, &windows, t0, FULL);
        assert_eq!(s.scroll(), 2);
        s.land(incoming(KITTY, true), &windows, t0, FULL);
        assert_eq!(s.scroll(), 0);
        s.cancel_landing(KITTY, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Shown);

        s.pointer(&two, &windows, t0, FULL);
        assert_eq!(s.scroll(), 2);
        s.pointer(&InputEvent::PointerLeave, &windows, t0, FULL);
        s.set_covered(true, &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        s.set_covered(false, &windows, ms(t0, 400), FULL);
        assert_eq!(s.scroll(), 0);
        assert_eq!(s.hit_rects(), laid(&windows, 0));
        // The wheel's rest goes with it.
        let t1 = ms(t0, 800);
        s.pointer(&wheel(BESIDE, 10.0), &windows, t1, FULL);
        s.pointer(&InputEvent::PointerLeave, &windows, t1, FULL);
        s.set_covered(true, &windows, t1, FULL);
        s.set_covered(false, &windows, t1, FULL);
        s.pointer(&wheel(BESIDE, 10.0), &windows, t1, FULL);
        assert_eq!(s.scroll(), 0, "10 + 10 would have stepped");
        s.set_drag(Some(incoming(KITTY, false)), &windows, t1, FULL);
        s.set_drag(None, &windows, t1, FULL);
        s.pointer(&wheel(BESIDE, 10.0), &windows, t1, FULL);
        assert_eq!(s.scroll(), 0, "the drag forgot the 10 px");
        s.pointer(&wheel(BESIDE, 5.0), &windows, t1, FULL);
        assert_eq!(s.scroll(), 1);
    }

    #[test]
    fn reduced_motion_is_instant_but_fades_stay() {
        let t0 = Instant::now();
        let spatial = Reduced::Spatial;
        let windows = list(9);
        let mut s = Shelf::new(OUTPUT, BAR);
        s.set_list(&windows, t0, spatial);
        let rest = s.picture(ms(t0, 1));
        assert_eq!(rest.scale_size, 1.0);
        assert!(between(rest.scale_alpha, 0.0, 1.0));
        s.set_covered(false, &windows, t0, spatial);
        let first = s.picture(ms(t0, 1));
        assert_eq!((first.slide, first.scale_size), (0.0, 0.0));
        assert!(between(first.fade, 0.0, 1.0), "{}", first.fade);
        assert_eq!(rects(&first), laid(&windows, 0));
        assert!(first.thumbs.iter().all(|t| (t.turn, t.size) == (22.0, 1.0)));

        // A wheel step: every thumbnail is in its place at once; opacities fade.
        let t1 = ms(t0, 400);
        s.pointer(&wheel(BESIDE, NOTCH), &windows, t1, spatial);
        let early = s.picture(ms(t1, 1));
        assert_eq!(rects(&early), laid(&windows, 1));
        let alpha = |key| thumb(&early, key).map_or(0.0, |t| t.alpha);
        assert!(between(alpha(Key::Window(8)), 0.0, 0.25));
        assert!(between(alpha(Key::Window(1)), 0.6, 1.0));
        assert_eq!(rects(&s.picture(ms(t1, 200))), laid(&windows, 1));

        // Hover: the turn and the size at once; the veil fades.
        let t2 = ms(t1, 400);
        let fourth = laid(&windows, 1)[3];
        s.pointer(&motion(middle(fourth)), &windows, t2, spatial);
        let over = s.picture(ms(t2, 1));
        let look = thumb(&over, Key::Window(4)).map(|t| (t.turn, t.size));
        assert_eq!(look, Some((8.0, 1.06)));
        let veil = thumb(&over, Key::Window(4)).map_or(0.0, |t| t.veil);
        assert!(between(veil, 0.0, 1.0), "{veil}");

        // A landing: the thumbnail is turned as soon as it takes the gap.
        let t3 = ms(t2, 400);
        s.pointer(&InputEvent::PointerLeave, &windows, t3, spatial);
        s.land(incoming(KITTY, true), &windows, t3, spatial);
        let listed = under(KITTY, 9);
        s.set_list(&listed, t3, spatial);
        s.tick(&listed, ms(t3, 450), spatial);
        let landed = s.picture(ms(t3, 450));
        assert_eq!(
            thumb(&landed, Key::Window(KITTY)).map(|t| t.turn),
            Some(22.0)
        );
    }

    #[test]
    fn at_rest_nothing_animates_and_nothing_is_due() {
        let t0 = Instant::now();
        let quiet = |s: &mut Shelf, windows: &[Listed], now: Instant| {
            assert!(!s.is_animating(now), "{:?}", s.mode());
            assert_eq!(s.due(now), None, "{:?}", s.mode());
            assert!(!s.tick(windows, now, FULL), "{:?}", s.mode());
            assert!(!s.set_list(windows, now, FULL), "{:?}", s.mode());
            assert!(!s.is_animating(now), "{:?}", s.mode());
        };
        // Nothing.
        let mut s = Shelf::new(OUTPUT, BAR);
        quiet(&mut s, &[], t0);
        assert!(s.picture(t0).is_empty());
        // Hidden.
        let windows = list(3);
        assert!(s.set_list(&windows, t0, FULL));
        assert!(s.is_animating(ms(t0, 100)));
        let t1 = ms(t0, 350);
        quiet(&mut s, &windows, t1);
        assert_eq!(s.mode(), Mode::Hidden);
        // Shown.
        s.set_covered(false, &windows, t1, FULL);
        let t2 = ms(t1, 350);
        quiet(&mut s, &windows, t2);
        assert!(s.pointer(&motion(BESIDE), &windows, t2, FULL).is_empty());
        quiet(&mut s, &windows, t2);
        assert_eq!(s.mode(), Mode::Shown);
        // Peek.
        s.pointer(&InputEvent::PointerLeave, &windows, t2, FULL);
        s.set_covered(true, &windows, t2, FULL);
        let t3 = ms(t2, 350);
        s.pointer(&motion(IN_SCALE), &windows, t3, FULL);
        let t4 = ms(t3, 350);
        assert_eq!(s.mode(), Mode::Peek);
        quiet(&mut s, &windows, t4);
        assert!(s.pointer(&motion(BESIDE), &windows, t4, FULL).is_empty());
        quiet(&mut s, &windows, t4);
        // And nothing again.
        s.set_list(&[], t4, FULL);
        let t5 = ms(t4, 350);
        s.tick(&[], t5, FULL);
        quiet(&mut s, &[], t5);
        assert!(s.picture(t5).is_empty());
    }

    #[test]
    fn a_window_with_no_picture_shows_a_box_and_its_picture_replaces_it() {
        let t0 = Instant::now();
        let boxed = [Listed {
            id: 1,
            proportion: (160.0, 108.0),
            pictured: false,
        }];
        let mut s = Shelf::new(OUTPUT, BAR);
        s.set_list(&boxed, t0, FULL);
        s.set_covered(false, &boxed, t0, FULL);
        let t1 = ms(t0, 400);
        let p = s.picture(t1);
        let look = thumb(&p, Key::Window(1)).map(|t| (t.face, t.rect, t.turn));
        let whole = rect(20.0, 437.0, 160.0, 108.0);
        assert_eq!(look, Some((Face::Box, whole, 22.0)), "a box is turned");
        // Its picture arrives, of the window's own proportion.
        assert!(s.set_list(&list(1), t1, FULL));
        let p = s.picture(t1);
        let look = thumb(&p, Key::Window(1)).map(|t| (t.face, t.rect));
        assert_eq!(look, Some((Face::Picture, whole)), "the same thumbnail");
        let width = |n| place(&s.picture(ms(t1, n)), Key::Window(1)).map(|r| r.w);
        assert!(width(100).is_some_and(|w| between(w, 134.0, 160.0)));
        let fitted = rect(20.0, 437.0, 134.0, 108.0);
        assert_eq!(place(&s.picture(ms(t1, 200)), Key::Window(1)), Some(fitted));
        assert_eq!(s.hit_rects(), [fitted]);
    }

    #[test]
    fn a_window_with_no_picture_and_no_icon_shows_its_initial() {
        let kitty = window(1, Some("kitty"), Some("kitty"), None);
        assert_eq!(window_mark(&kitty), Mark::Initial("K".to_owned()));
        let nameless = window(2, None, None, None);
        assert_eq!(window_mark(&nameless), Mark::Initial("?".to_owned()));
        assert_eq!(
            window_mark(&window(3, Some("kitty"), None, Some("kitty"))),
            Mark::Icon("kitty".to_owned())
        );
    }

    #[test]
    fn labels_name_the_window_and_the_gap_has_none() {
        let windows = [
            window(1, Some("Terminal"), Some("kitty"), None),
            window(2, None, None, None),
        ];
        let s = Shelf::new(OUTPUT, BAR);
        assert_eq!(
            s.label(Key::Window(1), &windows),
            Some(copy::bubble_restore("Terminal"))
        );
        assert_eq!(
            s.label(Key::Window(2), &windows),
            Some(copy::bubble_restore(copy::WINDOW_UNTITLED))
        );
        assert_eq!(s.label(Key::Window(99), &windows), None);
        assert_eq!(s.label(Key::Gap(1), &windows), None);
    }

    #[test]
    fn an_output_that_changes_size_moves_the_column() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(1, t0);
        let t1 = ms(t0, 400);
        assert!(s.set_output((1100.0, 1440.0), 48.0, &windows));
        let moved = rect(20.0, 681.0, 134.0, 108.0);
        assert_eq!(rects(&s.picture(t1)), [moved], "at once");
        assert_eq!(s.hit_rects(), [moved]);
        assert!(!s.is_animating(t1));
        assert!(!s.set_output((1100.0, 1440.0), 48.0, &windows), "again");
        // The notches follow the new centre: a peek opens there.
        s.set_covered(true, &windows, t1, FULL);
        s.pointer(&motion(IN_SCALE), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        s.pointer(&motion((4.0, 744.0)), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Peek);
        // The gap moves with it.
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t0, FULL);
        assert!(s.set_output((1100.0, 1440.0), 48.0, &windows));
        assert_eq!(s.gap_rect(), Some(rect(20.0, 496.0, 52.0, 108.0)));
    }

    #[test]
    fn hostile_numbers_are_safe() {
        let t0 = Instant::now();
        let (mut s, windows) = shown(3, t0);
        for (x, y) in [(f32::NAN, 500.0), (100.0, f32::NAN), (f32::INFINITY, 1.0)] {
            s.pointer(&motion((x, y)), &windows, t0, FULL);
            s.pointer(&press((x, y), BTN_LEFT), &windows, t0, FULL);
            let up = s.pointer(&release((x, y), BTN_LEFT), &windows, t0, FULL);
            assert!(restores(&up).is_empty(), "{x},{y}");
        }
        // A keyboard event is not the pointer's.
        assert!(s
            .pointer(&InputEvent::FocusLost, &windows, t0, FULL)
            .is_empty());
        // An output with no height lays nothing out, and one that has it again does.
        s.set_output((1100.0, f32::NAN), BAR, &windows);
        s.set_list(&windows, t0, FULL);
        assert!(s.hit_rects().is_empty());
        s.set_output(OUTPUT, BAR, &windows);
        s.set_list(&windows, ms(t0, 400), FULL);
        assert_eq!(s.hit_rects(), laid(&windows, 0));
        // A hidden shelf under a NaN pointer stays hidden.
        let (mut s, windows) = hidden(3, t0);
        s.pointer(&motion((f32::NAN, f32::NAN)), &windows, t0, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
    }

    #[test]
    fn the_icon_comes_from_the_icon_name_else_the_initial() {
        let windows = [
            window(1, Some("Terminal"), Some("kitty"), Some("kitty-icon")),
            window(2, Some("firefox page"), Some("firefox"), None),
            window(3, None, Some("code"), None),
            window(4, Some("   "), None, None),
            window(5, Some("\u{1f600} party"), None, None),
            window(6, Some("empty icon"), None, Some("")),
        ];
        assert_eq!(
            window_mark(&windows[0]),
            Mark::Icon("kitty-icon".to_owned())
        );
        let letters: Vec<Mark> = windows[1..].iter().map(window_mark).collect();
        let want = ["F", "C", "?", "\u{1f600}", "E"].map(|s| Mark::Initial(s.to_owned()));
        assert_eq!(letters, want);
        assert_eq!(initial(&windows[1]), "F");
    }

    #[test]
    fn hostile_titles_stay_bounded() {
        let windows = [window(1, Some(&"\u{1f600}".repeat(10_000)), None, None)];
        let label = Shelf::new(OUTPUT, BAR)
            .label(Key::Window(1), &windows)
            .unwrap_or_default();
        assert!(label.chars().count() < 100, "{}", label.chars().count());
        assert!(label.starts_with("Restaurar "));
        assert!(title(&windows[0]).chars().count() < 100);
    }

    #[test]
    fn a_menu_of_the_bar_takes_the_column_and_the_scale_in_every_mode() {
        let t0 = Instant::now();
        let t1 = ms(t0, 1000);
        let gone = ms(t1, 1000);
        // Shown: the column leaves with its hide motion.
        let (mut s, windows) = shown(3, t0);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, t1, FULL));
        assert!(s.yields());
        assert_eq!(s.mode(), Mode::Shown, "the state underneath stays");
        assert!(s.hit_rects().is_empty(), "no thumbnail takes the pointer");
        let leaving = s.picture(ms(t1, 50));
        assert!(between(leaving.fade, 0.0, 1.0), "{}", leaving.fade);
        assert!(between(leaving.slide, 0.0, SLIDE), "{}", leaving.slide);
        assert_eq!(leaving.thumbs.len(), 3);
        assert_eq!(leaving.scale_alpha, 0.0, "no scale stands for it");
        assert!(s.picture(gone).is_empty());
        assert!(!s.is_animating(gone));
        assert_eq!(s.due(gone), None);
        assert!(!s.tick(&windows, gone, FULL));
        // The same menu again changes nothing.
        assert!(!s.set_menu(Some(EVERYWHERE), &windows, gone, FULL));

        // Reduced motion: the slide at once, the fade as ever.
        let (mut s, windows) = shown(3, t0);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, t1, Reduced::Spatial));
        let first = s.picture(ms(t1, 1));
        assert_eq!(first.slide, SLIDE);
        assert!(between(first.fade, 0.0, 1.0), "{}", first.fade);

        // Hidden: the scale fades out.
        let (mut s, windows) = hidden(3, t0);
        assert_eq!(s.picture(t1).scale_alpha, 1.0);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        let fading = s.picture(ms(t1, 50)).scale_alpha;
        assert!(between(fading, 0.0, 1.0), "{fading}");
        assert!(s.picture(gone).is_empty());

        // Peek: it ends, and nothing stands for it.
        let (mut s, windows) = peeking(3, t0);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        assert!(s.hit_rects().is_empty());
        assert!(s.picture(gone).is_empty());

        // Drag: the move goes on underneath, unseen.
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, true)), &windows, t0, FULL);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, t1, FULL));
        assert_eq!(s.mode(), Mode::Drag);
        assert!(s.hit_rects().is_empty());
        assert!(s.picture(gone).is_empty());

        // Hold: the landing too.
        let (mut s, windows) = hidden(3, t0);
        s.land(incoming(KITTY, true), &windows, t1, FULL);
        assert!(s.set_menu(Some(EVERYWHERE), &windows, ms(t1, 400), FULL));
        assert_eq!(s.mode(), Mode::Hold);
        assert!(s.hit_rects().is_empty());
        assert!(s.picture(ms(t1, 1100)).is_empty());

        // Nothing: nothing to take, nothing to draw.
        let mut s = Shelf::new(OUTPUT, BAR);
        assert!(s.set_menu(Some(EVERYWHERE), &[], t0, FULL), "no pointer");
        assert!(!s.yields());
        assert!(s.picture(t0).is_empty());
        // A shelf made under a menu yields from its first list.
        let mut s = Shelf::new(OUTPUT, BAR).with_menu(Some(EVERYWHERE));
        assert!(s.muted() && !s.yields());
        s.set_list(&list(3), t0, FULL);
        assert!(s.yields());
        s.set_covered(false, &list(3), t0, FULL);
        assert!(s.picture(t1).is_empty());
        assert!(!Shelf::new(OUTPUT, BAR).with_menu(None).yields());
    }

    #[test]
    fn no_peek_opens_or_stays_while_a_menu_is_open() {
        let t0 = Instant::now();
        let t1 = ms(t0, 1000);
        let (mut s, windows) = peeking(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        // Events that were on their way before the empty region applied.
        let late = [
            motion(IN_SCALE),
            motion(BESIDE),
            press(BESIDE, BTN_LEFT),
            release(BESIDE, BTN_LEFT),
            wheel(BESIDE, NOTCH),
            InputEvent::PointerLeave,
            motion(IN_SCALE),
        ];
        for event in late {
            assert!(
                s.pointer(&event, &windows, t1, FULL).is_empty(),
                "{event:?}"
            );
            assert_eq!(s.mode(), Mode::Hidden, "{event:?}");
        }
        // The sample is forgotten: a strip covered again keeps no column.
        s.set_covered(false, &windows, t1, FULL);
        s.set_covered(true, &windows, t1, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        // Nor does a hold that runs out under the menu.
        s.land(incoming(KITTY, true), &windows, t1, FULL);
        s.pointer(&motion(BESIDE), &windows, t1, FULL);
        assert!(s.tick(&windows, t1 + HOLD, FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        // The menu closes: no peek comes back by itself, the pointer opens one.
        let t2 = t1 + HOLD;
        s.set_menu(None, &windows, t2, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        s.pointer(&motion(IN_SCALE), &windows, t2, FULL);
        assert_eq!(s.mode(), Mode::Peek);

        // A click that was armed restores nothing under the menu.
        let (mut s, windows) = shown(3, t0);
        let first = middle(laid(&windows, 0)[0]);
        s.pointer(&motion(first), &windows, t1, FULL);
        s.pointer(&press(first, BTN_LEFT), &windows, t1, FULL);
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        let effects = s.pointer(&release(first, BTN_LEFT), &windows, t1, FULL);
        assert!(effects.is_empty(), "{effects:?}");
        // The hover and the press are forgotten: closed, nothing is veiled.
        s.set_menu(None, &windows, t1, FULL);
        let back = s.picture(ms(t1, 1000));
        assert_eq!(back.thumbs.len(), 3);
        assert!(back.thumbs.iter().all(|t| (t.veil, t.size) == (0.0, 1.0)));
    }

    #[test]
    fn the_shelf_is_what_its_state_says_when_the_menu_closes() {
        let t0 = Instant::now();
        let t1 = ms(t0, 1000);
        let t2 = ms(t1, 1000);
        let settled = ms(t2, 1000);
        // A free strip: the column.
        let (mut s, windows) = shown(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        assert!(s.set_menu(None, &windows, t2, FULL));
        assert!(!s.yields());
        let coming = s.picture(ms(t2, 50));
        assert!(between(coming.fade, 0.0, 1.0), "{}", coming.fade);
        let p = s.picture(settled);
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        assert_eq!(rects(&p), laid(&windows, 0));
        assert_eq!(s.hit_rects(), laid(&windows, 0));

        // A covered strip: the scale.
        let (mut s, windows) = hidden(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        assert!(s.set_menu(None, &windows, t2, FULL));
        let p = s.picture(settled);
        assert_eq!((p.fade, p.scale_alpha, p.scale_size), (0.0, 1.0, 1.0));

        // A strip that changed under the menu: what it is now.
        let (mut s, windows) = shown(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        s.set_covered(true, &windows, t1, FULL);
        assert!(s.picture(t2).is_empty());
        s.set_menu(None, &windows, t2, FULL);
        let p = s.picture(settled);
        assert_eq!((p.fade, p.scale_alpha), (0.0, 1.0));

        // A hold still in force: the column, until it runs out.
        let (mut s, _) = hidden(3, t0);
        s.set_menu(Some(EVERYWHERE), &list(3), t1, FULL);
        let listed = under(KITTY, 3);
        s.land(incoming(KITTY, true), &listed, t1, FULL);
        assert!(s.set_menu(None, &listed, ms(t1, 200), FULL));
        assert_eq!(s.mode(), Mode::Hold);
        s.tick(&listed, ms(t1, 700), FULL);
        let p = s.picture(ms(t1, 700));
        assert_eq!((p.slide, p.fade, p.scale_alpha), (0.0, 1.0, 0.0));
        assert_eq!(of(&p, KITTY), [Key::Window(KITTY)]);
        assert!(s.tick(&listed, t1 + HOLD, FULL));
        assert_eq!(s.mode(), Mode::Hidden);

        // A hold that ran out under the menu: the scale.
        let (mut s, _) = hidden(3, t0);
        s.land(incoming(KITTY, true), &listed, t1, FULL);
        s.set_menu(Some(EVERYWHERE), &listed, t1, FULL);
        s.tick(&listed, t1 + HOLD, FULL);
        assert_eq!(s.mode(), Mode::Hidden);
        s.set_menu(None, &listed, t1 + HOLD, FULL);
        let p = s.picture(t1 + HOLD + Duration::from_secs(1));
        assert_eq!((p.fade, p.scale_alpha), (0.0, 1.0));
    }

    #[test]
    fn the_gap_keeps_its_rectangle_and_its_clocks_under_a_menu() {
        let t0 = Instant::now();
        let t1 = ms(t0, 400);
        let gap = rect(20.0, 252.0, 52.0, 108.0);
        // A move that was on when the menu opened.
        let (mut s, windows) = hidden(3, t0);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t1, FULL);
        assert_eq!(s.gap_rect(), Some(gap));
        s.set_menu(Some(EVERYWHERE), &windows, t1, FULL);
        assert_eq!(s.gap_rect(), Some(gap));
        assert_eq!(s.gap_rect(), Some(gap), "and once it is out of sight");
        s.tick(&windows, ms(t1, 1000), FULL);
        assert_eq!(s.gap_rect(), Some(gap));
        // A move that starts under the menu.
        let (mut s, windows) = hidden(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t0, FULL);
        s.set_drag(Some(incoming(KITTY, false)), &windows, t1, FULL);
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Drag, Some(gap)));
        // The bind's landing under the menu: the gap at once, its times too.
        let (mut s, windows) = hidden(3, t0);
        s.set_menu(Some(EVERYWHERE), &windows, t0, FULL);
        s.land(incoming(KITTY, true), &windows, t1, FULL);
        assert_eq!((s.mode(), s.gap_rect()), (Mode::Hold, Some(gap)));
        assert_eq!(s.due(t1), Some(HOLD));
        let listed = under(KITTY, 3);
        s.set_list(&listed, ms(t1, 100), FULL);
        assert_eq!(s.due(ms(t1, 100)), Some(GAP_HOLD));
        assert_eq!(s.gap_rect(), Some(gap));
        assert!(s.tick(&listed, ms(t1, 550), FULL));
        assert_eq!(s.gap_rect(), None, "its thumbnail took the place");
        assert_eq!(s.mode(), Mode::Hold);
        assert!(s.tick(&listed, ms(t1, 1300), FULL));
        assert_eq!(s.mode(), Mode::Hidden);
        assert!(s.picture(ms(t1, 1300)).is_empty(), "all of it unseen");
    }
}
