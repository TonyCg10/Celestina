//! The shelf of minimized windows (CEL-D-031): the column of thumbnails on the
//! left edge of each output and the notches it hides behind.
//!
//! [`Shelves`] holds one [`state::Shelf`] per output with its layer surface,
//! and for all of them one set of window pictures and one of shadows, because
//! the process has one painter. It turns the app's news (Melibea's
//! projection, the duty, a niri move, the strip's occupancy, a pointer event,
//! a picture, a lock, a menu of the bar) into one [`Outcome`] the app carries out, and paints a
//! shelf's frame.
//!
//! niri alone minimizes. The shelves only tell it where the gap is: as the
//! drop anchor of the output a window is moved over, and as the rectangle the
//! minimize bind's request carries.
//!
//! No log line and no `Debug` here holds a window's title or a pixel.

pub mod layout;
pub mod paint;
pub mod pictures;
pub mod scale;
pub mod shadow;
pub mod state;

use std::{
    fmt,
    time::{Duration, Instant},
};

use celestina_paint::{Painter, PixmapId, Rect, Role, Theme};
use celestina_shell::melibea::BubbleAnchor;
use celestina_ui::{Motion, Reduced};
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputId, OutputInfo,
    SurfaceId,
};

use crate::{
    bubbles::{is_theme_name, window_output, Bubbles, Link},
    capture::windows::{ShelfReply, ShelfWish},
    providers::{
        niri::{NiriModel, NiriRequest},
        niri_move::MoveEvent,
        niri_shelf::ShelfEvent,
        tile_sizes::TileSizes,
    },
};
use paint::{Ink, Look};
use pictures::Pictures;
use scale::{notches, reach, NEAR_SIZE, NOTCH};
use shadow::Shadows;
use state::{window_mark, Effect, Incoming, Listed, Mark, Mode, Picture, Shelf, HOLD, PEEK_STRIP};

/// The shelf's layer-shell namespace.
pub const NAMESPACE: &str = "celestina-shelf";
/// The surface's width: room for the column, the peek's strip and the
/// scale's notches.
pub const WIDTH: u32 = 250;

/// An output a menu of the bar is open on, and where each of its menus ends.
pub type MenuOn = (OutputId, Vec<Rect>);

/// The menus of `output`, when one is open on it.
fn menu_on(menus: &[MenuOn], output: OutputId) -> Option<&[Rect]> {
    menus
        .iter()
        .find(|(on, _)| *on == output)
        .map(|(_, rects)| rects.as_slice())
}

/// How many outputs' strips are remembered by name.
const MAX_STRIPS: usize = 64;
/// How many windows on their way in have their icon remembered for the gap.
const MAX_GAP_ICONS: usize = 8;

/// The spec of the shelf on `output`: the whole left edge, [`WIDTH`] px
/// wide, over every exclusive zone, with no keyboard.
#[must_use]
pub fn spec(output: OutputId) -> LayerSpec {
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Top,
        anchor: Anchoring::LeftTall,
        size: (WIDTH, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
    }
}

/// What the app's news comes with.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub bubbles: &'a Bubbles,
    pub model: Option<&'a NiriModel>,
    pub sizes: &'a TileSizes,
    pub theme: &'a Theme,
    pub now: Instant,
    pub reduced: Reduced,
}

/// What the app must do after a call.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// The surfaces to draw again, in the order the shelves were added.
    pub redraw: Vec<SurfaceId>,
    /// The drop anchors to tell the compositor, in order.
    pub requests: Vec<NiriRequest>,
    /// The column areas to tell the compositor.
    pub areas: Vec<NiriRequest>,
    /// The pictures to ask the capture worker for.
    pub wishes: Vec<ShelfWish>,
    /// The textures to release, outside a frame.
    pub freed: Vec<PixmapId>,
    /// The window to restore, its output's name and its thumbnail's flat
    /// rectangle in that output.
    pub restore: Option<(u64, String, Rect)>,
    /// When to call [`Shelves::settle`] again.
    pub due: Option<Instant>,
    /// The pictures went with their asks: the capture link drops the shelf's
    /// generation (`ShotsLink::drop_shelf`).
    pub drop_generation: bool,
}

/// The blur and input regions of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
struct Regions {
    blur: Vec<Rect>,
    input: Vec<Rect>,
}

/// The regions of `shelf` showing `picture` on a surface of `size`.
///
/// - Under a menu of the bar that lies over the column: none, from the first
///   frame, whatever still fades. Under one that does not: the notches' blur
///   as ever, and no input.
/// - Nothing: no input.
/// - Hidden: the zone where the notches widen takes the pointer; they blur
///   while seen.
/// - Peek: the strip a peek lasts on takes the pointer, so a click beside a
///   thumbnail does not reach the window under it.
/// - Shown, Drag and Hold: each thumbnail takes the pointer.
///
/// Only the notches are blurred: the column asks for no blur behind it. The
/// peek's strip starts where the bar ends: the surface lies over the bar,
/// whose capsule it must not take the pointer from.
fn regions_for(picture: &Picture, shelf: &Shelf, size: (f32, f32)) -> Regions {
    if shelf.yields() {
        return Regions::default();
    }
    let mode = shelf.mode();
    let top = shelf.bar_top().max(0.0).min(size.1);
    let strip = |width: f32| Rect {
        x: 0.0,
        y: top,
        w: width.min(size.0),
        h: size.1 - top,
    };
    let mut blur = Vec::new();
    let input = match mode {
        // Under a menu a press belongs to the menu's catcher.
        _ if shelf.muted() => Vec::new(),
        Mode::Nothing => Vec::new(),
        Mode::Hidden => {
            let (count, centre) = picture.notches;
            if picture.scale_alpha > 0.0 {
                blur.extend(notches(count, centre, NOTCH * NEAR_SIZE));
            }
            reach(count, centre).into_iter().collect()
        }
        Mode::Peek => vec![strip(PEEK_STRIP)],
        Mode::Shown | Mode::Drag | Mode::Hold => shelf.hit_rects(),
    };
    Regions { blur, input }
}

/// The journal's name of what a shelf is doing; none while it has nothing.
fn state_name(mode: Mode) -> Option<&'static str> {
    match mode {
        Mode::Nothing => None,
        Mode::Shown => Some("shown"),
        Mode::Hidden => Some("hidden"),
        Mode::Peek => Some("peek"),
        Mode::Drag => Some("drag"),
        Mode::Hold => Some("hold"),
    }
}

/// The theme icon niri's model knows for `window`, under the bubbles' rule:
/// a theme name, never a path.
fn icon_of(model: Option<&NiriModel>, window: u64) -> Option<String> {
    model?
        .windows
        .iter()
        .find(|w| w.id == window)?
        .icon
        .clone()
        .filter(|name| is_theme_name(name))
}

/// How long a thumbnail that leaves keeps its picture: its fade.
fn exit(theme: &Theme) -> Duration {
    Motion::Exit.duration(&theme.motion)
}

/// What the shelves keep of the marks a frame cannot read from Melibea's
/// list: the icons of the windows on their way in, which a gap shows, and
/// the marks of the windows that left the list, which fade out with their
/// thumbnails. `Debug` prints how many: an initial is a letter of a title.
#[derive(Default)]
pub(crate) struct Marks {
    /// What the listed windows showed at the last sync: a change draws.
    faces: Vec<(u64, Mark)>,
    /// What the windows that left the list at its last change showed.
    left: Vec<(u64, Mark)>,
    /// The icon names of the last windows on their way in, oldest first.
    gaps: Vec<(u64, String)>,
}

impl Marks {
    /// The mark the window `window` had when it left the list.
    pub(crate) fn left(&self, window: u64) -> Option<&Mark> {
        self.left
            .iter()
            .find(|(id, _)| *id == window)
            .map(|(_, mark)| mark)
    }

    /// The icon of the window `window` on its way in.
    pub(crate) fn gap_icon(&self, window: u64) -> Option<&str> {
        self.gaps
            .iter()
            .find(|(id, _)| *id == window)
            .map(|(_, name)| name.as_str())
    }

    /// A window on its way in: its icon, when known, is the newest kept.
    pub(crate) fn gap_seen(&mut self, window: u64, icon: Option<&str>) {
        let Some(icon) = icon else {
            return;
        };
        self.gaps.retain(|(id, _)| *id != window);
        if self.gaps.len() >= MAX_GAP_ICONS {
            self.gaps.remove(0);
        }
        self.gaps.push((window, icon.to_owned()));
    }

    /// The listed windows show `faces` now. True when a mark changed. The
    /// windows that left keep theirs until the list changes again.
    fn listed(&mut self, faces: Vec<(u64, Mark)>) -> bool {
        if faces == self.faces {
            return false;
        }
        let stays = |id: u64| faces.iter().any(|(window, _)| *window == id);
        let before = std::mem::take(&mut self.faces);
        if before.iter().any(|(id, _)| !stays(*id)) {
            self.left = before.into_iter().filter(|(id, _)| !stays(*id)).collect();
        }
        self.faces = faces;
        true
    }
}

impl fmt::Debug for Marks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Marks")
            .field("faces", &self.faces.len())
            .field("left", &self.left.len())
            .field("gaps", &self.gaps.len())
            .finish()
    }
}

/// One output's shelf and its surface.
#[derive(Debug)]
struct Live {
    output: OutputId,
    /// The output's connector name, as niri's events name it.
    name: String,
    surface: SurfaceId,
    shelf: Shelf,
    /// The output's integer scale, used until a frame tells the real one.
    info_scale: f64,
    /// The scale of the last frame.
    frame_scale: Option<f64>,
    /// The regions last sent; `None` before the first frame.
    sent: Option<Regions>,
    /// What the journal last said of this shelf, `None` before the first
    /// frame: the state shown, or nothing to show.
    said: Option<Option<&'static str>>,
    /// The list changed with no moment to give it to the shelf (a lock): the
    /// next frame does.
    stale: bool,
}

impl Live {
    /// The scale a picture is baked for on this output.
    fn scale(&self) -> f64 {
        self.frame_scale.unwrap_or(self.info_scale)
    }

    /// The regions of `picture`, when they differ from the ones last sent
    /// (and are taken as sent).
    fn due_regions(&mut self, picture: &Picture, size: (f32, f32)) -> Option<Regions> {
        let regions = regions_for(picture, &self.shelf, size);
        if self.sent.as_ref() == Some(&regions) {
            return None;
        }
        self.sent = Some(regions.clone());
        Some(regions)
    }

    /// Says in the journal what the shelf shows, once per change. A column
    /// still fading out with nothing listed, and whatever still fades under a
    /// menu of the bar, says nothing until it is gone.
    fn journal(&mut self, picture: &Picture) {
        let state = if picture.is_empty() {
            None
        } else {
            match state_name(self.shelf.mode()) {
                Some(state) if !self.shelf.yields() => Some(state),
                _ => return,
            }
        };
        if self.said == Some(state) {
            return;
        }
        self.said = Some(state);
        match state {
            Some(state) => tracing::info!(output = %self.name, %state, "shelf: showing"),
            None => tracing::info!(output = %self.name, "shelf: nothing to show"),
        }
    }
}

/// The move niri reports now, over an output that has a shelf.
#[derive(Clone, Debug)]
struct Moving {
    output: String,
    incoming: Incoming,
}

/// A window whose landing a shelf already holds, until the list holds it.
#[derive(Clone, Debug)]
struct Expected {
    window: u64,
    output: String,
    /// The landing gives up then.
    until: Instant,
}

impl Expected {
    fn is(&self, window: u64, now: Instant) -> bool {
        self.window == window && now < self.until
    }
}

/// The shelves by output, and what they share.
#[derive(Default)]
pub struct Shelves {
    live: Vec<Live>,
    /// The bubbles duty, as the last [`Shelves::sync`] gave it.
    on: bool,
    /// Whether the last sync had a live list: a window new to such a list
    /// lands, the first projection of a link lands nothing.
    linked: bool,
    /// The listed windows at the last sync, newest first.
    ids: Vec<u64>,
    /// What every shelf lists: `ids` with their proportions and pictures.
    list: Vec<Listed>,
    moving: Option<Moving>,
    /// The move that just ended minimized.
    dropped: Option<Expected>,
    /// The minimize the bind asked for.
    asked: Option<Expected>,
    /// The drop anchor the compositor was last told: the output and the
    /// gap's rectangle.
    anchor: Option<(String, Rect)>,
    /// Whether each output's strip is covered, by name, as the compositor
    /// last said: kept with or without a shelf, since it says so only on a
    /// change.
    strips: Vec<(String, bool)>,
    /// The outputs a menu of the bar is open on and where each menu ends, as
    /// [`Shelves::menus`] last heard: kept with or without a shelf, for the
    /// one an output gets.
    menus: Vec<MenuOn>,
    /// The column's area the compositor was last told, per output.
    areas: Vec<(String, Rect)>,
    pictures: Pictures,
    shadows: Shadows,
    marks: Marks,
    /// The theme of the last sync: a new one draws again, and a settle with
    /// room for a picture asks with it.
    theme: Option<Theme>,
}

impl fmt::Debug for Shelves {
    /// Outputs, counts and sizes: no title, no initial and no pixel.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let outputs: Vec<&str> = self.live.iter().map(|l| l.name.as_str()).collect();
        f.debug_struct("Shelves")
            .field("outputs", &outputs)
            .field("on", &self.on)
            .field("linked", &self.linked)
            .field("listed", &self.ids.len())
            .field("moving", &self.moving.as_ref().map(|m| m.output.as_str()))
            .field("pictures", &self.pictures.len())
            .field("marks", &self.marks)
            .finish_non_exhaustive()
    }
}

impl Shelves {
    /// Whether `surface` is a shelf.
    #[must_use]
    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.live.iter().any(|l| l.surface == surface)
    }

    /// Whether `output` has a shelf.
    #[must_use]
    pub fn has_output(&self, output: OutputId) -> bool {
        self.live.iter().any(|l| l.output == output)
    }

    /// Records the shelf `surface` created on `info`'s output, whose bar ends
    /// at `bar_top`. It shows nothing, and takes the strip's recorded state,
    /// at the next [`Shelves::sync`]; under a menu of the bar it yields at
    /// once.
    pub fn add(&mut self, info: &OutputInfo, bar_top: f32, surface: SurfaceId) {
        let size = (info.logical_size.0 as f32, info.logical_size.1 as f32);
        self.live.push(Live {
            output: info.id,
            name: info.name.clone(),
            surface,
            shelf: Shelf::new(size, bar_top).with_menu(menu_on(&self.menus, info.id)),
            info_scale: info.scale,
            frame_scale: None,
            sent: None,
            said: None,
            stale: false,
        });
        tracing::info!(output = %info.name, "shelf: surface created");
    }

    /// The outputs a menu of the bar is open on now and where each menu
    /// ends: all of them, each time one opens, moves or the last of an output
    /// closes. A shelf takes no pointer under a menu of its output, and
    /// yields (no column, no scale, no peek and no regions) to one that lies
    /// over its column; the outputs are remembered for a shelf made later.
    /// Nothing to do when no shelf's menus changed.
    pub fn menus(&mut self, open: &[MenuOn], cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        self.menus.clear();
        self.menus.extend_from_slice(open);
        let mut changed = false;
        for live in &mut self.live {
            let menu = menu_on(open, live.output);
            if live.shelf.menu() == menu {
                continue;
            }
            changed = true;
            if live.shelf.set_menu(menu, &self.list, cx.now, cx.reduced) {
                out.redraw.push(live.surface);
            }
        }
        if !changed {
            return out;
        }
        self.finish(cx.now, out)
    }

    /// Whether `open` is not what [`Shelves::menus`] last heard. A menu can
    /// close with no catcher to take away (one that could not be made), and
    /// the shelf would stay yielded.
    #[must_use]
    pub fn menus_differ(&self, open: &[MenuOn]) -> bool {
        self.menus != open
    }

    /// `info`'s output or its bar changed: its shelf takes the new name, size
    /// and bar. A move over the old name is over: that output is gone, so
    /// nothing is sent for it.
    pub fn output_changed(&mut self, info: &OutputInfo, bar_top: f32, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let Some(live) = self.live.iter_mut().find(|l| l.output == info.id) else {
            return out;
        };
        let (now, reduced) = (cx.now, cx.reduced);
        live.info_scale = info.scale;
        if live.name != info.name {
            let old = std::mem::replace(&mut live.name, info.name.clone());
            if self.moving.as_ref().is_some_and(|m| m.output == old) {
                self.moving = None;
                live.shelf.set_drag(None, &self.list, now, reduced);
            }
            if self.anchor.as_ref().is_some_and(|(name, _)| *name == old) {
                self.anchor = None;
            }
            self.areas.retain(|(name, _)| *name != old);
            self.strips.retain(|(name, _)| *name != old);
            let covered = covered_in(&self.strips, &live.name);
            live.shelf.set_covered(covered, &self.list, now, reduced);
            out.redraw.push(live.surface);
        }
        let size = (info.logical_size.0 as f32, info.logical_size.1 as f32);
        if live.shelf.set_output(size, bar_top, &self.list) {
            out.redraw.push(live.surface);
        }
        self.finish(now, out)
    }

    /// The output went, its surface with it: its shelf, a move over it, the
    /// anchor it was told, its strip's record and its menu are forgotten, and
    /// nothing is sent for it. The last shelf takes the shadows with it.
    pub fn remove_output(&mut self, output: OutputId) -> Outcome {
        let mut out = Outcome::default();
        self.menus.retain(|(menu, _)| *menu != output);
        let Some(at) = self.live.iter().position(|l| l.output == output) else {
            return out;
        };
        let gone = self.live.remove(at);
        let here = |name: &str| name == gone.name;
        if self.moving.as_ref().is_some_and(|m| here(&m.output)) {
            self.moving = None;
        }
        if self.dropped.as_ref().is_some_and(|e| here(&e.output)) {
            self.dropped = None;
        }
        if self.asked.as_ref().is_some_and(|e| here(&e.output)) {
            self.asked = None;
        }
        if self.anchor.as_ref().is_some_and(|(name, _)| here(name)) {
            self.anchor = None;
        }
        self.strips.retain(|(name, _)| !here(name));
        self.areas.retain(|(name, _)| !here(name));
        if self.live.is_empty() {
            out.freed = self.shadows.clear();
        }
        out
    }

    /// The duty went off: the surfaces to destroy. Every picture and shadow
    /// goes, and the drop anchor and the told areas are cleared.
    pub fn take_all(&mut self) -> (Vec<SurfaceId>, Outcome) {
        let surfaces = self.live.drain(..).map(|l| l.surface).collect();
        let mut out = Outcome::default();
        self.forget_pictures(&mut out);
        out.freed.extend(self.shadows.clear());
        self.forget_list();
        if let Some((output, _)) = self.anchor.take() {
            out.requests
                .push(NiriRequest::ClearMinimizeDropAnchor { output });
        }
        for (output, _) in self.areas.drain(..) {
            out.areas
                .push(NiriRequest::ClearMinimizeShelfArea { output });
        }
        (surfaces, out)
    }

    /// The projection, the duty, the theme or reduced motion changed.
    ///
    /// While the duty is off or the link is not live every move and landing
    /// ends, the drop anchor is cleared and the pictures go. On a live list
    /// the windows new to it are asked for their picture, and a window new to
    /// a list that was already live lands: on the shelf its drop or its bind
    /// already holds, else on the one of the output niri's model still has
    /// for it. Every shelf showing something draws again for a new theme, and
    /// every one showing thumbnails for a new icon or initial.
    pub fn sync(&mut self, on: bool, cx: &Cx<'_>) -> Outcome {
        self.on = on;
        let mut out = Outcome::default();
        self.follow(cx, &mut out);
        self.finish(cx.now, out)
    }

    /// A move event. `Started` and `Changed` put the gap on the named
    /// output's shelf and take it from the one that had it; a move over an
    /// output without a shelf shows on none. A move that ends with niri
    /// minimizing the window leaves its shelf holding the landing; any other
    /// end takes the gap away. Ignored while the duty is off or the link is
    /// not live.
    pub fn moved(&mut self, event: &MoveEvent, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        if !self.accepts(cx.bubbles) {
            return out;
        }
        let (now, reduced) = (cx.now, cx.reduced);
        match event {
            MoveEvent::Started {
                window,
                output,
                in_zone,
            }
            | MoveEvent::Changed {
                window,
                output,
                in_zone,
            } => {
                let before = self.moving.take();
                // The model is coalesced and may not hold the window yet: an
                // icon known before is kept.
                let known = before
                    .as_ref()
                    .filter(|m| m.incoming.window == *window)
                    .and_then(|m| m.incoming.icon.clone());
                if let Some(elsewhere) = before.filter(|m| m.output != *output) {
                    self.end_drag(&elsewhere.output, cx, &mut out);
                }
                if let Some(live) = self.live.iter_mut().find(|l| l.name == *output) {
                    let incoming = Incoming {
                        window: *window,
                        proportion: pictures::proportion(*window, &self.pictures, cx.sizes),
                        icon: icon_of(cx.model, *window).or(known),
                        in_zone: *in_zone,
                        pictured: self.pictures.content(*window).is_some(),
                        dragged: true,
                    };
                    self.marks.gap_seen(*window, incoming.icon.as_deref());
                    let drag = Some(incoming.clone());
                    if live.shelf.set_drag(drag, &self.list, now, reduced) {
                        out.redraw.push(live.surface);
                    }
                    self.moving = Some(Moving {
                        output: output.clone(),
                        incoming,
                    });
                }
            }
            MoveEvent::Ended {
                minimized: true, ..
            } => {
                if let Some(moving) = self.moving.take() {
                    let incoming = Incoming {
                        in_zone: true,
                        ..moving.incoming
                    };
                    self.dropped = Some(Expected {
                        window: incoming.window,
                        output: moving.output.clone(),
                        until: now + HOLD,
                    });
                    self.land(&moving.output, incoming, cx, &mut out);
                }
            }
            MoveEvent::Ended { .. } | MoveEvent::Lost => {
                if let Some(moving) = self.moving.take() {
                    self.end_drag(&moving.output, cx, &mut out);
                }
            }
        }
        self.want(now, &mut out);
        self.finish(now, out)
    }

    /// A new niri model: when it is the first to know the icon of the window
    /// moved now, the gap shows it.
    pub fn model_changed(&mut self, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let Some(moving) = self.moving.as_mut().filter(|m| m.incoming.icon.is_none()) else {
            return out;
        };
        let Some(icon) = icon_of(cx.model, moving.incoming.window) else {
            return out;
        };
        self.marks.gap_seen(moving.incoming.window, Some(&icon));
        moving.incoming.icon = Some(icon);
        let drag = Some(moving.incoming.clone());
        if let Some(live) = self.live.iter_mut().find(|l| l.name == moving.output) {
            if live.shelf.set_drag(drag, &self.list, cx.now, cx.reduced) {
                out.redraw.push(live.surface);
            }
        }
        self.finish(cx.now, out)
    }

    /// Whether a window covers an output's strip. Fed always, with or
    /// without shelves and with the duty on or off: the value is kept by
    /// output name (a new name past [`MAX_STRIPS`] is dropped) for the shelf
    /// that output has or gets. A lost stream covers every strip again.
    pub fn strip(&mut self, event: &ShelfEvent, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let (now, reduced) = (cx.now, cx.reduced);
        match event {
            ShelfEvent::MinimizeShelfChanged { output, covered } => {
                let known = self.strips.iter().position(|(name, _)| name == output);
                match known {
                    Some(at) => self.strips[at].1 = *covered,
                    None if self.strips.len() < MAX_STRIPS => {
                        self.strips.push((output.clone(), *covered));
                    }
                    // Not kept, so not given either: a sync would take it back.
                    None => return out,
                }
                if let Some(live) = self.live.iter_mut().find(|l| l.name == *output) {
                    if live.shelf.set_covered(*covered, &self.list, now, reduced) {
                        out.redraw.push(live.surface);
                    }
                }
            }
            ShelfEvent::Lost => {
                self.strips.clear();
                for live in &mut self.live {
                    if live.shelf.set_covered(true, &self.list, now, reduced) {
                        out.redraw.push(live.surface);
                    }
                }
            }
        }
        self.finish(now, out)
    }

    /// The minimize bind: the gap of the focused window's output, and that
    /// shelf starts its landing. `None`, and no landing, unless the duty is
    /// on, the link is live, niri's model names the focused window and its
    /// output, that output has a shelf and no window is moved over it (the
    /// move has the gap).
    pub fn minimizing(&mut self, cx: &Cx<'_>) -> (Option<BubbleAnchor>, Outcome) {
        let mut out = Outcome::default();
        let Some((window, output)) = self.focused(cx) else {
            return (None, out);
        };
        let incoming = Incoming {
            window,
            proportion: pictures::proportion(window, &self.pictures, cx.sizes),
            icon: icon_of(cx.model, window),
            in_zone: true,
            pictured: false,
            dragged: false,
        };
        self.asked = Some(Expected {
            window,
            output: output.clone(),
            until: cx.now + HOLD,
        });
        self.land(&output, incoming, cx, &mut out);
        let gap = self
            .live
            .iter()
            .find(|l| l.name == output)
            .and_then(|live| anchor_of(&live.name, live.shelf.gap_rect()?));
        (gap, self.finish(cx.now, out))
    }

    /// The request the bind's gap went with was refused: the gap goes.
    pub fn minimize_refused(&mut self, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let Some(asked) = self.asked.take() else {
            return out;
        };
        if let Some(live) = self.live.iter_mut().find(|l| l.name == asked.output) {
            let window = asked.window;
            if live
                .shelf
                .cancel_landing(window, &self.list, cx.now, cx.reduced)
            {
                out.redraw.push(live.surface);
            }
        }
        self.finish(cx.now, out)
    }

    /// A pointer event on the shelf `surface`. A click on a thumbnail asks
    /// for its window's restore from the thumbnail's flat rectangle (surface
    /// coordinates are the output's), and its picture goes at once.
    pub fn input(&mut self, surface: SurfaceId, ev: &InputEvent, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let Some(live) = self.live.iter_mut().find(|l| l.surface == surface) else {
            return out;
        };
        let (now, reduced) = (cx.now, cx.reduced);
        for effect in live.shelf.pointer(ev, &self.list, now, reduced) {
            match effect {
                Effect::Redraw => out.redraw.push(live.surface),
                Effect::Restore { window_id, rect } => {
                    out.restore = Some((window_id, live.name.clone(), rect));
                }
            }
        }
        if let Some((window, ..)) = out.restore {
            // Every shelf listed it pictured: they draw its box, if at all.
            self.pictures.release(window, now);
            self.relist(cx.sizes);
            self.give_list(now, reduced, &mut out);
        }
        self.finish(now, out)
    }

    /// A picture the capture link took for the shelf (the app asks
    /// `ShotsLink::takes_shelf` first). When its window is listed, every
    /// shelf lists it pictured, with its picture's proportion, and every one
    /// showing thumbnails draws again: a replaced picture has a new texture.
    pub fn shot(&mut self, reply: ShelfReply, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        let window = reply.window;
        if !self.pictures.take(reply) {
            return out;
        }
        self.relist(cx.sizes);
        self.give_list(cx.now, cx.reduced, &mut out);
        let proportion = pictures::proportion(window, &self.pictures, cx.sizes);
        if let Some(moving) = self.moving.as_mut() {
            if moving.incoming.window == window {
                moving.incoming.pictured = true;
                moving.incoming.proportion = proportion;
            }
        }
        for live in &mut self.live {
            let (shelf, list) = (&mut live.shelf, &self.list);
            if shelf.picture_arrived(window, proportion, list, cx.now, cx.reduced) {
                out.redraw.push(live.surface);
            }
        }
        self.redraw_showing(cx.now, true, &mut out);
        self.finish(cx.now, out)
    }

    /// A lock status line (the app has just dropped the capture link's
    /// generation): every picture goes and every shelf lists boxes. Moves and
    /// landings stay.
    pub fn locked(&mut self) -> Outcome {
        let mut out = Outcome {
            freed: self.pictures.clear(),
            ..Outcome::default()
        };
        if !self.list.iter().any(|w| w.pictured) {
            return out;
        }
        for window in &mut self.list {
            window.pictured = false;
        }
        // No moment to give the shelves the list at: their next frame does.
        for live in &mut self.live {
            live.stale = true;
            out.redraw.push(live.surface);
        }
        out
    }

    /// The lock is over (the app calls this after [`Shelves::locked`], for the
    /// line that says the session is unlocked): as [`Shelves::sync`] with the
    /// duty in force, and the listed windows are asked for their pictures
    /// again. Named so, and not after that line, because the lock's source
    /// guard lets no function of the shell start with that word.
    pub fn lock_ended(&mut self, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome {
            freed: self.pictures.clear(),
            ..Outcome::default()
        };
        self.follow(cx, &mut out);
        self.finish(cx.now, out)
    }

    /// A fade or a restore's hold may have ended at `now`, and a frame may
    /// have emptied the shadow cache: the textures are freed, and a window
    /// that waited for a place among the pictures, or that its restore left
    /// listed, is asked.
    pub fn settle(&mut self, now: Instant) -> Outcome {
        let mut out = Outcome::default();
        // A frame can turn a gap into a thumbnail: the area follows it here.
        self.follow_areas(&mut out);
        self.settle_pictures(now, &mut out);
        out
    }

    /// Paints the shelf of `cx.surface` and sends its regions when they
    /// changed; asks for the next frame only while something moves, and for
    /// one at the shelf's next deadline.
    pub fn frame(
        &mut self,
        cx: &mut FrameCx<'_>,
        painter: &mut Painter,
        bubbles: &Bubbles,
        reduced: Reduced,
    ) {
        let Some(live) = self.live.iter_mut().find(|l| l.surface == cx.surface) else {
            return;
        };
        if std::mem::take(&mut live.stale) {
            live.shelf.set_list(&self.list, cx.now, reduced);
        } else {
            live.shelf.tick(&self.list, cx.now, reduced);
        }
        // Before any picture is looked up: a reply's texture is made here.
        self.pictures.upload(painter);
        let picture = live.shelf.picture(cx.now);
        live.frame_scale = Some(cx.scale);
        live.journal(&picture);
        let dpr = cx.scale as f32;
        painter.begin(cx.size, dpr, cx.blur_available);
        if !picture.is_empty() {
            let theme = painter.theme();
            let ink = Ink {
                fill: painter.color(Role::ControlFill),
                notch: painter.color(Role::ControlHover),
                notch_near: painter.color(Role::PiecePressed),
                text: painter.color(Role::TextHi),
                body: theme.type_scale.body,
                radius: theme.radius_sm,
                dpr,
            };
            let mut look = Look {
                ink,
                windows: &bubbles.windows,
                marks: &self.marks,
                pictures: &self.pictures,
                shadows: &mut self.shadows,
            };
            paint::paint(painter, &picture, &mut look);
        }
        painter.end();
        if let Some(regions) = live.due_regions(&picture, cx.size) {
            cx.ctl.set_blur_region(&regions.blur);
            cx.ctl.set_input_region(&regions.input);
        }
        if live.shelf.is_animating(cx.now) {
            cx.ctl.request_redraw();
        }
        // Nothing animates while a gap, a hold or a restore waits: one frame
        // at the deadline ends it, and none is due once it ended otherwise.
        match live.shelf.due(cx.now) {
            Some(wait) => cx.ctl.redraw_after_withdrawable(wait),
            None => cx.ctl.withdraw_redraw(),
        }
    }

    /// Whether a move or a minimize is taken now: the duty on and the link
    /// live. Not [`Bubbles::has_windows`]: the first window minimized comes
    /// to an empty shelf.
    fn accepts(&self, bubbles: &Bubbles) -> bool {
        self.on && bubbles.link == Link::Live
    }

    /// The scale a picture is baked for: the highest among the shelves.
    fn bake_scale(&self) -> f64 {
        self.live.iter().map(Live::scale).fold(1.0, f64::max)
    }

    /// The wishes for the pictures of `windows`.
    fn wishes(&self, windows: &[u64], theme: &Theme) -> Vec<ShelfWish> {
        let scale = self.bake_scale();
        let (within, style) = (pictures::within(scale), pictures::bake_style(theme, scale));
        let wish = |&window: &u64| ShelfWish {
            window,
            within,
            style,
        };
        windows.iter().map(wish).collect()
    }

    /// The window the bind minimizes and the output whose shelf lands it.
    fn focused(&self, cx: &Cx<'_>) -> Option<(u64, String)> {
        if !self.accepts(cx.bubbles) {
            return None;
        }
        let model = cx.model?;
        let window = model.focused_workspace_window?;
        let output = window_output(model, window)?;
        let moved_over = self.moving.as_ref().is_some_and(|m| m.output == output);
        let shelved = self.live.iter().any(|l| l.name == output);
        (shelved && !moved_over).then(|| (window, output.to_owned()))
    }

    /// Every picture and every ask goes; the capture link drops its
    /// generation when there was an ask to drop.
    fn forget_pictures(&mut self, out: &mut Outcome) {
        let held = !self.pictures.is_empty();
        out.freed.extend(self.pictures.clear());
        out.drop_generation = held || self.linked;
    }

    /// Nothing is listed, moved or landing any more.
    fn forget_list(&mut self) {
        self.linked = false;
        self.moving = None;
        self.dropped = None;
        self.asked = None;
        self.ids.clear();
        self.list.clear();
        self.marks.listed(Vec::new());
    }

    /// Every shelf follows the projection, the duty and the theme in force.
    fn follow(&mut self, cx: &Cx<'_>, out: &mut Outcome) {
        let (now, reduced) = (cx.now, cx.reduced);
        let themed = self.theme.as_ref() != Some(cx.theme);
        if themed {
            self.theme = Some(cx.theme.clone());
        }
        // The strips first, with the list the shelves have: a shelf made
        // since the last sync takes its output's recorded state.
        for live in &mut self.live {
            let covered = covered_in(&self.strips, &live.name);
            if live.shelf.covered() != covered
                && live.shelf.set_covered(covered, &self.list, now, reduced)
            {
                out.redraw.push(live.surface);
            }
        }
        if !self.accepts(cx.bubbles) {
            self.forget_pictures(out);
            self.forget_list();
            for live in &mut self.live {
                live.stale = false;
                // Every shelf: whichever holds a move or a landing ends it.
                let ended = live.shelf.set_drag(None, &[], now, reduced);
                let emptied = live.shelf.set_list(&[], now, reduced);
                if ended || emptied {
                    out.redraw.push(live.surface);
                }
            }
            return;
        }
        let windows: &[_] = if cx.bubbles.has_windows() {
            &cx.bubbles.windows
        } else {
            &[]
        };
        // Melibea lists oldest first; the shelf newest first.
        let ids: Vec<u64> = windows.iter().rev().map(|w| w.id).collect();
        let arrived: Vec<u64> = if self.linked {
            let known = |id: &u64| self.ids.contains(id);
            windows
                .iter()
                .map(|w| w.id)
                .filter(|id| !known(id))
                .collect()
        } else {
            Vec::new()
        };
        self.ids = ids;
        self.want(now, out);
        self.ask_again(&arrived, out);
        self.relist(cx.sizes);
        self.linked = true;
        let faces = windows.iter().map(|w| (w.id, window_mark(w))).collect();
        let refaced = self.marks.listed(faces);
        // Oldest first, so the newest ends with the gap; each before the
        // shelves take the list, so no thumbnail shows before its gap.
        for window in arrived {
            self.arrive(window, cx, out);
        }
        self.give_list(now, reduced, out);
        if themed || refaced {
            self.redraw_showing(now, !themed, out);
        }
    }

    /// A window entered a list that was live. The shelf of its drop or of
    /// its bind already holds its landing; a drop Melibea lists before niri
    /// says the move ended lands on the move's shelf; any other window lands
    /// on the shelf of the output niri's model still has for it, or on none.
    fn arrive(&mut self, window: u64, cx: &Cx<'_>, out: &mut Outcome) {
        let now = cx.now;
        for expected in [&mut self.dropped, &mut self.asked] {
            if expected.as_ref().is_some_and(|e| e.is(window, now)) {
                *expected = None;
                return;
            }
        }
        let (output, incoming) = match self.moving.take_if(|m| m.incoming.window == window) {
            Some(moving) => (
                moving.output,
                Incoming {
                    in_zone: true,
                    ..moving.incoming
                },
            ),
            None => {
                let Some(output) = cx.model.and_then(|model| window_output(model, window)) else {
                    return;
                };
                let incoming = Incoming {
                    window,
                    proportion: pictures::proportion(window, &self.pictures, cx.sizes),
                    icon: icon_of(cx.model, window),
                    in_zone: true,
                    pictured: false,
                    dragged: false,
                };
                (output.to_owned(), incoming)
            }
        };
        self.land(&output, incoming, cx, out);
    }

    /// The shelf of `output`, if it has one, lands `incoming`.
    fn land(&mut self, output: &str, incoming: Incoming, cx: &Cx<'_>, out: &mut Outcome) {
        let Some(live) = self.live.iter_mut().find(|l| l.name == output) else {
            return;
        };
        self.marks
            .gap_seen(incoming.window, incoming.icon.as_deref());
        if live.shelf.land(incoming, &self.list, cx.now, cx.reduced) {
            out.redraw.push(live.surface);
        }
    }

    /// The move over `output` ended: only the shelf that held it ends it, for
    /// that ends a landing and a hold too.
    fn end_drag(&mut self, output: &str, cx: &Cx<'_>, out: &mut Outcome) {
        let Some(live) = self.live.iter_mut().find(|l| l.name == output) else {
            return;
        };
        if live.shelf.set_drag(None, &self.list, cx.now, cx.reduced) {
            out.redraw.push(live.surface);
        }
    }

    /// What every shelf lists: the windows of the last sync, each with its
    /// picture's proportion, else its last tile's, and whether it is
    /// pictured.
    fn relist(&mut self, sizes: &TileSizes) {
        let pictures = &self.pictures;
        let listed = |&id: &u64| Listed {
            id,
            proportion: pictures::proportion(id, pictures, sizes),
            pictured: pictures.content(id).is_some(),
        };
        self.list = self.ids.iter().map(listed).collect();
    }

    /// Every shelf takes the list.
    fn give_list(&mut self, now: Instant, reduced: Reduced, out: &mut Outcome) {
        for live in &mut self.live {
            live.stale = false;
            if live.shelf.set_list(&self.list, now, reduced) {
                out.redraw.push(live.surface);
            }
        }
    }

    /// Every shelf that shows something at `now` draws again; with
    /// `thumbnails`, only the ones showing thumbnails.
    fn redraw_showing(&self, now: Instant, thumbnails: bool, out: &mut Outcome) {
        for live in &self.live {
            let picture = live.shelf.picture(now);
            let shows = if thumbnails {
                !picture.thumbs.is_empty()
            } else {
                !picture.is_empty()
            };
            if shows {
                out.redraw.push(live.surface);
            }
        }
    }

    /// What every call with a moment ends with: the drop anchor follows the
    /// gap, the pictures whose fade ended are freed, and the surfaces to draw
    /// are put in the shelves' order, each once.
    fn finish(&mut self, now: Instant, mut out: Outcome) -> Outcome {
        self.follow_gap(&mut out);
        self.follow_areas(&mut out);
        self.settle_pictures(now, &mut out);
        let place = |surface: &SurfaceId| self.live.iter().position(|l| l.surface == *surface);
        out.redraw.sort_by_key(place);
        out.redraw.dedup();
        out
    }

    /// Tells the compositor where a drop travels: the gap of the shelf the
    /// move is on, when the output or the rectangle differs from the pair
    /// last sent; and clears it when the move left that output or ended.
    fn follow_gap(&mut self, out: &mut Outcome) {
        let gap = self.moving.as_ref().and_then(|moving| {
            let live = self.live.iter().find(|l| l.name == moving.output)?;
            let rect = live.shelf.gap_rect()?;
            Some((rect, anchor_of(&live.name, rect)?))
        });
        let told = self.anchor.as_ref();
        let same = match (told, &gap) {
            (Some((output, rect)), Some((gap, anchor))) => *output == anchor.output && rect == gap,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let stays = |output: &str| gap.as_ref().is_some_and(|(_, a)| a.output == output);
        if let Some((output, _)) = self.anchor.take_if(|(output, _)| !stays(output)) {
            out.requests
                .push(NiriRequest::ClearMinimizeDropAnchor { output });
        }
        if let Some((rect, anchor)) = gap {
            self.anchor = Some((anchor.output.clone(), rect));
            out.requests
                .push(NiriRequest::SetMinimizeDropAnchor { anchor });
        }
    }

    /// Tells the compositor each shelf's column area when it differs from the
    /// one last sent for its output, and clears it when the column has no
    /// window left.
    fn follow_areas(&mut self, out: &mut Outcome) {
        for live in &self.live {
            let area = live
                .shelf
                .area()
                .and_then(|rect| Some((rect, anchor_of(&live.name, rect)?)));
            let at = self.areas.iter().position(|(name, _)| *name == live.name);
            match (at, area) {
                (Some(at), Some((rect, _))) if self.areas[at].1 == rect => {}
                (at, Some((rect, area))) => {
                    match at {
                        Some(at) => self.areas[at].1 = rect,
                        None => self.areas.push((live.name.clone(), rect)),
                    }
                    out.areas.push(NiriRequest::SetMinimizeShelfArea { area });
                }
                (Some(at), None) => {
                    let (output, _) = self.areas.remove(at);
                    out.areas
                        .push(NiriRequest::ClearMinimizeShelfArea { output });
                }
                (None, None) => {}
            }
        }
    }

    /// The pictures whose fade ended by `now` are freed, with the shadows of
    /// an emptied cache (no frame is under way), and the next end of a fade or
    /// of a restore's hold is due. A window forgotten here leaves a place: the
    /// listed window that waited for one is asked, and so is a window still
    /// listed after its restore's hold.
    fn settle_pictures(&mut self, now: Instant, out: &mut Outcome) {
        let held = self.pictures.len();
        let settled = self.pictures.settle(now);
        out.freed.extend(settled.freed);
        out.freed.extend(self.shadows.take_retired());
        out.due = settled.due;
        if self.pictures.len() != held {
            self.want(now, out);
        }
    }

    /// A dragged window's picture was taken as the drag began, maybe before it
    /// left fullscreen or maximized: entering the list asks for it once more.
    /// The old one shows until the new one comes.
    fn ask_again(&mut self, arrived: &[u64], out: &mut Outcome) {
        let Some(theme) = &self.theme else {
            return;
        };
        let dragged: Vec<u64> = self
            .moving
            .iter()
            .map(|moving| moving.incoming.window)
            .chain(self.dropped.iter().map(|expected| expected.window))
            .filter(|id| arrived.contains(id))
            .filter(|&id| !out.wishes.iter().any(|wish| wish.window == id))
            .collect();
        out.wishes.extend(self.wishes(&dragged, theme));
    }

    /// The windows whose picture is held: the ones on their way in, first so
    /// that a long list cannot crowd them out, then the listed ones.
    fn wanted(&self, now: Instant) -> Vec<u64> {
        let expected = self
            .dropped
            .iter()
            .filter(|expected| now < expected.until)
            .map(|expected| expected.window);
        let coming: Vec<u64> = self
            .moving
            .iter()
            .map(|moving| moving.incoming.window)
            .chain(expected)
            .filter(|id| !self.ids.contains(id))
            .collect();
        coming.into_iter().chain(self.ids.iter().copied()).collect()
    }

    /// Holds the pictures of [`Shelves::wanted`] and no other, and asks for
    /// the new ones.
    fn want(&mut self, now: Instant, out: &mut Outcome) {
        let Some(theme) = &self.theme else {
            return;
        };
        let asked = self.pictures.sync(&self.wanted(now), now, exit(theme));
        out.wishes.extend(self.wishes(&asked, theme));
    }
}

/// Whether the strip of the output `name` is covered, as far as `strips`
/// says: covered until the compositor says otherwise.
fn covered_in(strips: &[(String, bool)], name: &str) -> bool {
    strips
        .iter()
        .find(|(output, _)| output == name)
        .is_none_or(|&(_, covered)| covered)
}

/// The anchor of `rect` on `output`: a flat, unturned box in the output's
/// logical px. `None` for a rectangle the compositor would refuse, and one
/// refusal disables the fork's actions until it restarts.
fn anchor_of(output: &str, rect: Rect) -> Option<BubbleAnchor> {
    BubbleAnchor::new(
        output,
        rect.x.into(),
        rect.y.into(),
        rect.w.into(),
        rect.h.into(),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_paint::PixmapId;
    use celestina_shell::{melibea::Window, thumbnail::Baked};
    use celestina_ui::BTN_LEFT;

    use super::layout::{Face, Key, BOX};
    use super::scale::{centre, notches, reach, NEAR_SIZE, NOTCH};
    use super::state::{Incoming, Listed, Mark};
    use super::*;
    use crate::providers::niri::{Window as NiriWindow, Workspace};

    const SETTLED: Duration = Duration::from_secs(1);
    const FULL: Reduced = Reduced::Opacity;
    /// The Island's exclusive zone.
    const BAR: f32 = 48.0;
    /// A point of the notches' reach on an output 1440 px tall.
    const IN_SCALE: (f32, f32) = (4.0, 744.0);

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn info(id: u32, name: &str, height: u32, scale: f64) -> OutputInfo {
        OutputInfo {
            id: OutputId(id),
            name: name.to_owned(),
            logical_size: (2560, height),
            scale,
            refresh_mhz: 60_000,
        }
    }

    fn window(id: u64, icon: Option<&str>) -> Window {
        Window {
            id,
            app_id: None,
            title: Some(format!("Window {id}")),
            icon_name: icon.map(str::to_owned),
        }
    }

    /// Melibea's projection of `ids`, oldest first, on a live link.
    fn live(ids: &[u64]) -> Bubbles {
        Bubbles {
            windows: ids.iter().map(|&id| window(id, None)).collect(),
            link: Link::Live,
        }
    }

    /// A window as niri's model has it: its id, icon, tile size and output.
    type Seen<'a> = (u64, Option<&'a str>, (i32, i32), &'a str);

    /// A niri model of `windows`, each output with one workspace, and the
    /// focused workspace's window.
    fn model(windows: &[Seen<'_>], focused: Option<u64>) -> NiriModel {
        let mut outputs: Vec<&str> = windows.iter().map(|w| w.3).collect();
        outputs.sort_unstable();
        outputs.dedup();
        let workspace = |output: &str| {
            outputs
                .iter()
                .position(|o| *o == output)
                .map(|at| at as u64)
        };
        NiriModel {
            workspaces: outputs
                .iter()
                .zip(0..)
                .map(|(output, id)| Workspace {
                    id,
                    idx: 1,
                    name: None,
                    output: Some((*output).to_owned()),
                    is_active: true,
                    is_focused: false,
                    columns: 1,
                })
                .collect(),
            windows: windows
                .iter()
                .map(|&(id, icon, tile_size, output)| NiriWindow {
                    id,
                    icon: icon.map(str::to_owned),
                    tile_size,
                    workspace_id: workspace(output),
                    ..NiriWindow::default()
                })
                .collect(),
            outputs: outputs.iter().map(|o| (*o).to_owned()).collect(),
            focused_workspace_window: focused,
        }
    }

    /// What the app holds beside the shelves.
    struct World {
        bubbles: Bubbles,
        model: Option<NiriModel>,
        sizes: TileSizes,
        theme: Theme,
    }

    impl World {
        fn new(ids: &[u64]) -> World {
            World {
                bubbles: live(ids),
                model: None,
                sizes: TileSizes::default(),
                theme: Theme::dark(),
            }
        }

        fn cx(&self, now: Instant) -> Cx<'_> {
            Cx {
                bubbles: &self.bubbles,
                model: self.model.as_ref(),
                sizes: &self.sizes,
                theme: &self.theme,
                now,
                reduced: FULL,
            }
        }

        /// A new niri model, as the app takes one.
        fn see(&mut self, model: NiriModel) {
            self.sizes.record(&model);
            self.model = Some(model);
        }
    }

    fn surface(id: u32) -> SurfaceId {
        SurfaceId(100 + id)
    }

    /// Shelves on `outputs` (id, name, height, scale), the duty on.
    fn shelves(outputs: &[(u32, &str, u32, f64)], world: &World, now: Instant) -> Shelves {
        let mut shelves = Shelves::default();
        for &(id, name, height, scale) in outputs {
            shelves.add(&info(id, name, height, scale), BAR, surface(id));
        }
        shelves.sync(true, &world.cx(now));
        shelves
    }

    fn one(world: &World, now: Instant) -> Shelves {
        shelves(&[(1, "DP-1", 1440, 1.0)], world, now)
    }

    fn two(world: &World, now: Instant) -> Shelves {
        shelves(
            &[(1, "DP-1", 1440, 1.0), (2, "HDMI-A-1", 1080, 1.0)],
            world,
            now,
        )
    }

    fn shelf<'a>(shelves: &'a Shelves, name: &str) -> &'a Shelf {
        &shelves
            .live
            .iter()
            .find(|l| l.name == name)
            .expect("a shelf")
            .shelf
    }

    fn mode(shelves: &Shelves, name: &str) -> Mode {
        shelf(shelves, name).mode()
    }

    fn strip(output: &str, covered: bool) -> ShelfEvent {
        ShelfEvent::MinimizeShelfChanged {
            output: output.to_owned(),
            covered,
        }
    }

    fn started(window: u64, output: &str) -> MoveEvent {
        MoveEvent::Started {
            window,
            output: output.to_owned(),
            in_zone: false,
        }
    }

    fn changed(window: u64, output: &str) -> MoveEvent {
        MoveEvent::Changed {
            window,
            output: output.to_owned(),
            in_zone: true,
        }
    }

    fn ended(window: u64, minimized: bool) -> MoveEvent {
        MoveEvent::Ended { window, minimized }
    }

    /// A menu that lies over any column.
    const EVERYWHERE: &[Rect] = &[Rect {
        x: 0.0,
        y: 0.0,
        w: 3000.0,
        h: 2000.0,
    }];

    fn on(output: u32) -> MenuOn {
        (OutputId(output), EVERYWHERE.to_vec())
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn anchor(output: &str, (x, y, w, h): (f64, f64, f64, f64)) -> BubbleAnchor {
        BubbleAnchor::new(output, x, y, w, h).expect("an anchor")
    }

    fn set(output: &str, rect: (f64, f64, f64, f64)) -> NiriRequest {
        NiriRequest::SetMinimizeDropAnchor {
            anchor: anchor(output, rect),
        }
    }

    fn clear(output: &str) -> NiriRequest {
        NiriRequest::ClearMinimizeDropAnchor {
            output: output.to_owned(),
        }
    }

    /// A picture of `window`, 170 by 115 texels and its border.
    fn reply(window: u64) -> ShelfReply {
        ShelfReply {
            generation: 1,
            window,
            picture: Baked {
                width: 174,
                height: 119,
                rgba: vec![0; 174 * 119 * 4],
            },
        }
    }

    /// The texture a test's upload gives `window`.
    fn texture(window: u64) -> PixmapId {
        PixmapId(1000 + window as u32)
    }

    /// What a frame's upload does, without a painter.
    fn upload(shelves: &mut Shelves) {
        for (window, _bytes) in shelves.pictures.take_waiting() {
            shelves.pictures.uploaded(window, Some(texture(window)));
        }
    }

    /// Every window of `ids` pictured and uploaded.
    fn picture(shelves: &mut Shelves, ids: &[u64], world: &World, now: Instant) {
        for &id in ids {
            let out = shelves.shot(reply(id), &world.cx(now));
            assert!(!out.redraw.is_empty(), "window {id}");
        }
        upload(shelves);
    }

    fn motion((x, y): (f32, f32)) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    /// A left click at `at` on `output`'s shelf: what the release asked.
    fn click(
        shelves: &mut Shelves,
        output: u32,
        at: (f32, f32),
        world: &World,
        now: Instant,
    ) -> Outcome {
        let (x, y) = at;
        let s = surface(output);
        shelves.input(s, &motion(at), &world.cx(now));
        let press = InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        };
        shelves.input(s, &press, &world.cx(now));
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        };
        shelves.input(s, &release, &world.cx(now))
    }

    fn sorted(mut ids: Vec<PixmapId>) -> Vec<PixmapId> {
        ids.sort_by_key(|id| id.0);
        ids
    }

    #[test]
    fn the_spec_is_the_designs() {
        let spec = spec(OutputId(4));
        assert_eq!(spec.namespace, NAMESPACE);
        assert_eq!(NAMESPACE, "celestina-shelf");
        assert_eq!(spec.output, Some(OutputId(4)));
        assert_eq!(spec.layer, Layer::Top);
        assert_eq!(spec.anchor, Anchoring::LeftTall);
        assert_eq!(spec.size, (250, 0));
        assert_eq!(WIDTH, 250);
        assert_eq!(spec.exclusive_zone, -1);
        assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    }

    #[test]
    fn regions_follow_the_table() {
        let t0 = Instant::now();
        let size = (250.0, 1440.0);
        let marks = notches(2, centre(1440.0, BAR), NOTCH * NEAR_SIZE);
        let reach: Vec<Rect> = reach(2, centre(1440.0, BAR)).into_iter().collect();
        assert!(!marks.is_empty() && !reach.is_empty());
        let list: Vec<Listed> = [1, 2]
            .into_iter()
            .map(|id| Listed {
                id,
                proportion: BOX,
                pictured: false,
            })
            .collect();
        let kitty = || Incoming {
            window: 9,
            proportion: BOX,
            icon: None,
            in_zone: false,
            pictured: false,
            dragged: true,
        };
        let at = |shelf: &Shelf, now: Instant| regions_for(&shelf.picture(now), shelf, size);

        // Nothing.
        let mut shelf = Shelf::new((2560.0, 1440.0), BAR);
        assert_eq!(at(&shelf, t0), Regions::default());

        // Hidden: the notches' reach takes the pointer, the notches the blur.
        shelf.set_list(&list, t0, FULL);
        let t1 = t0 + SETTLED;
        assert_eq!(shelf.mode(), Mode::Hidden);
        let hidden = Regions {
            blur: marks.clone(),
            input: reach.clone(),
        };
        assert_eq!(at(&shelf, t1), hidden);

        // Peek: the strip, from where the bar ends, takes the pointer; no blur.
        shelf.pointer(&motion(IN_SCALE), &list, t1, FULL);
        assert_eq!(shelf.mode(), Mode::Peek);
        let t2 = t1 + SETTLED;
        let peek = Regions {
            blur: Vec::new(),
            input: vec![rect(0.0, BAR, 215.0, 1440.0 - BAR)],
        };
        assert_eq!(at(&shelf, t2), peek);

        // Hidden again: the notches blur while the column fades out.
        shelf.pointer(&InputEvent::PointerLeave, &list, t2, FULL);
        assert_eq!(shelf.mode(), Mode::Hidden);
        let fading = at(&shelf, ms(t2, 100));
        assert_eq!(fading.input, reach);
        assert_eq!(fading.blur, marks);
        let t3 = t2 + SETTLED;
        assert_eq!(at(&shelf, t3), hidden);

        // Shown: each thumbnail takes the pointer.
        shelf.set_covered(false, &list, t3, FULL);
        assert_eq!(shelf.mode(), Mode::Shown);
        let t4 = t3 + SETTLED;
        let shown = at(&shelf, t4);
        assert_eq!(shown.input, shelf.hit_rects());
        assert_eq!(shown.input.len(), 2);
        assert!(shown.blur.is_empty());

        // Drag over a free strip, then over a covered one: no blur either way.
        shelf.set_drag(Some(kitty()), &list, t4, FULL);
        assert_eq!(shelf.mode(), Mode::Drag);
        let t5 = t4 + SETTLED;
        let drag = at(&shelf, t5);
        assert_eq!(drag.input, shelf.hit_rects());
        assert_eq!(drag.input.len(), 2, "the gap takes no pointer");
        assert!(drag.blur.is_empty());
        shelf.set_covered(true, &list, t5, FULL);
        assert_eq!(shelf.mode(), Mode::Drag);
        let covered = at(&shelf, t5);
        assert_eq!(covered.input, shelf.hit_rects());
        assert!(covered.blur.is_empty());

        // Hold: the same.
        shelf.land(kitty(), &list, t5, FULL);
        assert_eq!(shelf.mode(), Mode::Hold);
        let hold = at(&shelf, ms(t5, 100));
        assert_eq!(hold.input, shelf.hit_rects());
        assert!(hold.blur.is_empty());
    }

    #[test]
    fn regions_are_sent_only_when_they_change() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = one(&world, t0);
        let size = (250.0, 1440.0);
        let due = |shelves: &mut Shelves, now: Instant| {
            let live = &mut shelves.live[0];
            let picture = live.shelf.picture(now);
            live.due_regions(&picture, size)
        };
        // The first frame sends the empty regions, once.
        assert_eq!(due(&mut shelves, t0), Some(Regions::default()));
        assert_eq!(due(&mut shelves, t0), None);

        world.bubbles = live(&[1, 2]);
        shelves.sync(true, &world.cx(t0));
        let rest = Regions {
            blur: notches(2, centre(1440.0, BAR), NOTCH * NEAR_SIZE),
            input: reach(2, centre(1440.0, BAR)).into_iter().collect(),
        };
        assert_eq!(due(&mut shelves, t0 + SETTLED), Some(rest));
        assert_eq!(due(&mut shelves, t0 + SETTLED), None);
        assert_eq!(due(&mut shelves, t0 + SETTLED * 2), None);
    }

    #[test]
    fn a_restore_carries_the_output_name_and_the_flat_rect() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        picture(&mut shelves, &[1], &world, t0);
        let t1 = t0 + SETTLED;
        // A click beside the thumbnail restores nothing.
        let beside = click(&mut shelves, 1, (200.0, 735.0), &world, t1);
        assert_eq!(beside.restore, None);
        let out = click(&mut shelves, 1, (100.0, 735.0), &world, t1);
        // (1440 + 48) / 2 - (108 + 18) / 2 = 681: surface coordinates are
        // the output's.
        assert_eq!(
            out.restore,
            Some((1, "DP-1".to_owned(), rect(20.0, 681.0, 160.0, 108.0)))
        );
        // Its picture goes at once.
        assert_eq!(out.freed, vec![texture(1)]);
        assert!(shelves.list.iter().all(|w| !w.pictured));
        // An input on a surface that is no shelf does nothing.
        let stray = shelves.input(SurfaceId(7), &motion(IN_SCALE), &world.cx(t1));
        assert_eq!(stray, Outcome::default());
    }

    #[test]
    fn a_move_shows_only_the_named_output_and_sets_its_anchor() {
        let t0 = Instant::now();
        let world = World::new(&[]);
        let mut shelves = two(&world, t0);
        let out = shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 681.0, 160.0, 108.0))]);
        assert_eq!(
            (mode(&shelves, "DP-1"), mode(&shelves, "HDMI-A-1")),
            (Mode::Drag, Mode::Nothing)
        );

        let out = shelves.moved(&changed(9, "HDMI-A-1"), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert_eq!(
            out.requests,
            vec![clear("DP-1"), set("HDMI-A-1", (20.0, 501.0, 160.0, 108.0))]
        );
        assert_eq!(
            (mode(&shelves, "DP-1"), mode(&shelves, "HDMI-A-1")),
            (Mode::Nothing, Mode::Drag)
        );

        let out = shelves.moved(&ended(9, false), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(2)]);
        assert_eq!(out.requests, vec![clear("HDMI-A-1")]);
        for name in ["DP-1", "HDMI-A-1"] {
            assert_eq!(mode(&shelves, name), Mode::Nothing, "{name}");
        }
    }

    #[test]
    fn the_anchor_follows_the_gap_and_is_not_sent_twice() {
        let t0 = Instant::now();
        let mut world = World::new(&[1, 2]);
        let mut shelves = two(&world, t0);
        // The gap and two windows: 3 * 126 px about 744.
        let out = shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 555.0, 160.0, 108.0))]);
        // The bind restores a window during the move: the gap moves.
        world.bubbles = live(&[1]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 618.0, 160.0, 108.0))]);
        // Nothing new: nothing sent.
        let out = shelves.moved(&changed(9, "DP-1"), &world.cx(t0));
        assert!(out.requests.is_empty(), "{out:?}");
        let out = shelves.sync(true, &world.cx(t0));
        assert!(out.requests.is_empty(), "{out:?}");
        // A minimizing drop ends the move: the anchor is cleared once.
        let out = shelves.moved(&ended(9, true), &world.cx(t0));
        assert_eq!(out.requests, vec![clear("DP-1")]);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hold);
        let out = shelves.sync(true, &world.cx(t0));
        assert!(out.requests.is_empty(), "{out:?}");
    }

    #[test]
    fn lost_clears_every_drag_and_the_anchor() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "HDMI-A-1"), &world.cx(t0));
        let out = shelves.moved(&MoveEvent::Lost, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(2)]);
        assert_eq!(out.requests, vec![clear("HDMI-A-1")]);
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
        // Nothing is left to end.
        assert_eq!(
            shelves.moved(&MoveEvent::Lost, &world.cx(t0)),
            Outcome::default()
        );
        assert_eq!(
            shelves.moved(&ended(9, false), &world.cx(t0)),
            Outcome::default()
        );
        assert_eq!(
            shelves.moved(&ended(9, true), &world.cx(t0)),
            Outcome::default()
        );
    }

    #[test]
    fn a_link_that_is_not_live_ends_the_drag() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
        world.bubbles = Bubbles {
            windows: Vec::new(),
            link: Link::Unavailable,
        };
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(out.requests, vec![clear("DP-1")]);
        assert!(out.drop_generation);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Nothing);
        assert_eq!(
            shelves.moved(&changed(9, "DP-1"), &world.cx(t0)),
            Outcome::default()
        );
        assert_eq!(mode(&shelves, "DP-1"), Mode::Nothing);
        // Neither does the bind get a gap.
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(7)));
        assert_eq!(
            shelves.minimizing(&world.cx(t0)),
            (None, Outcome::default())
        );
    }

    #[test]
    fn an_unknown_output_is_ignored() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        assert_eq!(
            shelves.moved(&started(9, "DP-9"), &world.cx(t0)),
            Outcome::default()
        );
        assert_eq!(
            shelves.strip(&strip("DP-9", false), &world.cx(t0)),
            Outcome::default()
        );
        for name in ["DP-1", "HDMI-A-1"] {
            assert_eq!(mode(&shelves, name), Mode::Hidden, "{name}");
        }
        // A Changed on a known output, with no Started, shows as one would.
        let out = shelves.moved(&changed(9, "DP-1"), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        // The move crosses to an output with no shelf: no shelf shows it.
        let out = shelves.moved(&changed(9, "DP-9"), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(out.requests, vec![clear("DP-1")]);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hidden);
    }

    #[test]
    fn a_removed_output_forgets_its_shelf_and_its_move() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
        let out = shelves.remove_output(OutputId(1));
        assert_eq!(out, Outcome::default());
        assert!(!shelves.has_output(OutputId(1)) && shelves.has_output(OutputId(2)));
        assert!(!shelves.owns(surface(1)) && shelves.owns(surface(2)));
        assert_eq!(shelves.remove_output(OutputId(1)), Outcome::default());
        // Nothing is sent for the output that is gone.
        for event in [changed(9, "DP-1"), ended(9, true), MoveEvent::Lost] {
            let out = shelves.moved(&event, &world.cx(t0));
            assert!(out.requests.is_empty(), "{event:?}: {out:?}");
        }
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
        // Its strip is forgotten with it: the output comes back covered.
        shelves.strip(&strip("HDMI-A-1", false), &world.cx(t0));
        shelves.remove_output(OutputId(2));
        shelves.add(&info(2, "HDMI-A-1", 1080, 1.0), BAR, surface(2));
        shelves.sync(true, &world.cx(t0));
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
    }

    #[test]
    fn a_peek_without_a_leave_goes_with_its_output() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        let out = shelves.input(surface(2), &motion((4.0, 564.0)), &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(2)]);
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Peek);
        // The output goes with the pointer on it: no leave ever comes.
        assert_eq!(shelves.remove_output(OutputId(2)), Outcome::default());
        assert!(!shelves.owns(surface(2)));
        let late = shelves.input(surface(2), &InputEvent::PointerLeave, &world.cx(t0));
        assert_eq!(late, Outcome::default());
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hidden);
        let (surfaces, _) = shelves.take_all();
        assert_eq!(surfaces, vec![surface(1)]);
    }

    #[test]
    fn the_duty_off_draws_nothing_and_frees_everything() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = two(&world, t0);
        picture(&mut shelves, &[1, 2], &world, t0);
        let t1 = t0 + SETTLED;
        shelves.moved(&started(9, "DP-1"), &world.cx(t1));
        let out = shelves.sync(false, &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert!(out.drop_generation);
        assert_eq!(sorted(out.freed), vec![texture(1), texture(2)]);
        assert_eq!(out.requests, vec![clear("DP-1")]);
        assert!(out.wishes.is_empty());
        let t2 = t1 + SETTLED;
        for l in &shelves.live {
            assert_eq!(l.shelf.mode(), Mode::Nothing, "{}", l.name);
            assert!(l.shelf.picture(t2).is_empty(), "{}", l.name);
        }
        // Moves, the bind and the pointer do nothing.
        assert_eq!(
            shelves.moved(&started(9, "DP-1"), &world.cx(t2)),
            Outcome::default()
        );
        assert_eq!(
            shelves.input(surface(1), &motion(IN_SCALE), &world.cx(t2)),
            Outcome::default()
        );
        // A reply that still arrives is not kept.
        assert_eq!(shelves.shot(reply(1), &world.cx(t2)), Outcome::default());
        // Nothing changed: nothing to do.
        assert_eq!(shelves.sync(false, &world.cx(t2)), Outcome::default());
        // The surfaces go: nothing more to free.
        let (surfaces, out) = shelves.take_all();
        assert_eq!(surfaces, vec![surface(1), surface(2)]);
        assert_eq!(out, Outcome::default());
    }

    #[test]
    fn taking_every_shelf_frees_the_pictures_and_clears_the_anchor() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        picture(&mut shelves, &[1], &world, t0);
        shelves.moved(&started(9, "HDMI-A-1"), &world.cx(t0));
        let (surfaces, out) = shelves.take_all();
        assert_eq!(surfaces, vec![surface(1), surface(2)]);
        assert_eq!(out.freed, vec![texture(1)]);
        assert!(out.drop_generation);
        assert_eq!(out.requests, vec![clear("HDMI-A-1")]);
        assert!(out.redraw.is_empty());
        assert_eq!(shelves.sync(false, &world.cx(t0)), Outcome::default());
    }

    #[test]
    fn an_event_before_its_shelf_exists_is_kept_for_it() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = Shelves::default();
        assert_eq!(
            shelves.strip(&strip("DP-1", false), &world.cx(t0)),
            Outcome::default()
        );
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        shelves.add(&info(2, "HDMI-A-1", 1080, 1.0), BAR, surface(2));
        shelves.sync(true, &world.cx(t0));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Shown);
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
        // The last value wins, and at most 64 names are kept.
        let mut shelves = Shelves::default();
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        shelves.strip(&strip("DP-1", true), &world.cx(t0));
        for n in 0..80 {
            shelves.strip(&strip(&format!("X-{n}"), false), &world.cx(t0));
        }
        assert_eq!(shelves.strips.len(), 64);
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        shelves.add(&info(2, "X-79", 1080, 1.0), BAR, surface(2));
        shelves.sync(true, &world.cx(t0));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hidden);
        assert_eq!(mode(&shelves, "X-79"), Mode::Hidden, "a name past 64");
    }

    #[test]
    fn a_compositor_that_never_reports_keeps_the_shelf_hidden_with_boxes() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2, 3]);
        let mut shelves = one(&world, t0);
        let t1 = t0 + SETTLED;
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hidden);
        assert!(shelf(&shelves, "DP-1").picture(t1).thumbs.is_empty());
        let out = shelves.input(surface(1), &motion(IN_SCALE), &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Peek);
        let picture = shelf(&shelves, "DP-1").picture(t1 + SETTLED);
        assert_eq!(picture.thumbs.len(), 3);
        assert!(picture.thumbs.iter().all(|t| t.face == Face::Box));
        // Newest on top: Melibea lists oldest first.
        let keys: Vec<Key> = picture.thumbs.iter().map(|t| t.key).collect();
        assert_eq!(keys, [Key::Window(3), Key::Window(2), Key::Window(1)]);
    }

    #[test]
    fn a_lost_stream_covers_every_strip_again() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        for name in ["DP-1", "HDMI-A-1"] {
            let out = shelves.strip(&strip(name, false), &world.cx(t0));
            assert_eq!(out.redraw.len(), 1, "{name}");
            assert_eq!(mode(&shelves, name), Mode::Shown, "{name}");
        }
        // The same value again changes nothing.
        assert_eq!(
            shelves.strip(&strip("DP-1", false), &world.cx(t0)),
            Outcome::default()
        );
        let out = shelves.strip(&ShelfEvent::Lost, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        for name in ["DP-1", "HDMI-A-1"] {
            assert_eq!(mode(&shelves, name), Mode::Hidden, "{name}");
        }
        // The record went too: a shelf made now is covered.
        shelves.remove_output(OutputId(2));
        shelves.add(&info(2, "HDMI-A-1", 1080, 1.0), BAR, surface(2));
        shelves.sync(true, &world.cx(t0));
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
    }

    #[test]
    fn a_bind_minimize_gives_the_gap_of_the_focused_windows_output() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        world.see(model(&[(7, Some("kitty"), (1256, 1360), "DP-1")], Some(7)));
        let (gap, out) = shelves.minimizing(&world.cx(t0));
        assert_eq!(gap, Some(anchor("DP-1", (20.0, 681.0, 100.0, 108.0))));
        assert_eq!(out.redraw, vec![surface(1)]);
        // The gap travels with the request, not as a drop anchor.
        assert!(out.requests.is_empty());
        assert_eq!(
            (mode(&shelves, "DP-1"), mode(&shelves, "HDMI-A-1")),
            (Mode::Hold, Mode::Nothing)
        );
        assert_eq!(shelves.marks.gap_icon(7), Some("kitty"));
    }

    #[test]
    fn no_focused_window_or_output_gives_no_gap() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        let nothing = (None, Outcome::default());
        // No model.
        assert_eq!(shelves.minimizing(&world.cx(t0)), nothing);
        // No focused window.
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], None));
        assert_eq!(shelves.minimizing(&world.cx(t0)), nothing);
        // A focused window the model does not place.
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(8)));
        assert_eq!(shelves.minimizing(&world.cx(t0)), nothing);
        // An output with no shelf.
        world.see(model(&[(7, None, (1256, 1360), "DP-9")], Some(7)));
        assert_eq!(shelves.minimizing(&world.cx(t0)), nothing);
        // The duty off.
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(7)));
        shelves.sync(false, &world.cx(t0));
        assert_eq!(shelves.minimizing(&world.cx(t0)), nothing);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Nothing);
        // While another window is moved over that output.
        shelves.sync(true, &world.cx(t0));
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(shelves.minimizing(&world.cx(t0)).0, None);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
    }

    #[test]
    fn a_refused_minimize_takes_the_gap_back() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        // Nothing was asked: nothing to take back.
        assert_eq!(shelves.minimize_refused(&world.cx(t0)), Outcome::default());
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(7)));
        assert!(shelves.minimizing(&world.cx(t0)).0.is_some());
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hold);
        let out = shelves.minimize_refused(&world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Nothing);
        assert_eq!(shelves.minimize_refused(&world.cx(t0)), Outcome::default());
    }

    #[test]
    fn a_window_that_enters_the_list_holds_the_shelf_of_its_output() {
        let t0 = Instant::now();
        let modes = |shelves: &Shelves| (mode(shelves, "DP-1"), mode(shelves, "HDMI-A-1"));

        // Any other way in: the output niri's model still has for it.
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        world.see(model(&[(7, None, (1256, 1360), "HDMI-A-1")], None));
        world.bubbles = live(&[1, 7]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hold));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert!(shelf(&shelves, "HDMI-A-1").gap_rect().is_some());
        // A window the model does not place holds no shelf.
        world.bubbles = live(&[1, 7, 8]);
        shelves.sync(true, &world.cx(ms(t0, 2000)));
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hidden));

        // The bind: the output of the focused window when it was asked.
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(7)));
        assert!(shelves.minimizing(&world.cx(t0)).0.is_some());
        world.see(model(&[], None));
        world.bubbles = live(&[1, 7]);
        shelves.sync(true, &world.cx(ms(t0, 100)));
        assert_eq!(modes(&shelves), (Mode::Hold, Mode::Hidden));
        // The gap stays 450 ms from that moment, the shelf 1200 ms.
        shelves.sync(true, &world.cx(ms(t0, 500)));
        assert!(shelf(&shelves, "DP-1").gap_rect().is_some());
        shelves.sync(true, &world.cx(ms(t0, 600)));
        assert!(shelf(&shelves, "DP-1").gap_rect().is_none());
        shelves.sync(true, &world.cx(ms(t0, 1250)));
        assert_eq!(modes(&shelves), (Mode::Hold, Mode::Hidden));
        shelves.sync(true, &world.cx(ms(t0, 1300)));
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hidden));

        // A drop: the move's output, whatever the model says.
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        world.see(model(&[(9, None, (1256, 1360), "DP-1")], None));
        shelves.moved(&started(9, "HDMI-A-1"), &world.cx(t0));
        shelves.moved(&ended(9, true), &world.cx(t0));
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hold));
        world.bubbles = live(&[1, 9]);
        shelves.sync(true, &world.cx(ms(t0, 100)));
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hold));

        // A drop Melibea lists before niri says the move ended.
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "HDMI-A-1"), &world.cx(t0));
        world.bubbles = live(&[1, 9]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(out.requests, vec![clear("HDMI-A-1")]);
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hold));
        let late = shelves.moved(&ended(9, true), &world.cx(ms(t0, 20)));
        assert!(late.requests.is_empty());
        assert_eq!(modes(&shelves), (Mode::Hidden, Mode::Hold));
    }

    #[test]
    fn the_first_projection_lands_nothing() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        world.bubbles.link = Link::Absent;
        world.see(model(
            &[
                (1, None, (1256, 1360), "DP-1"),
                (2, None, (1256, 1360), "HDMI-A-1"),
            ],
            None,
        ));
        let mut shelves = two(&world, t0);
        world.bubbles = live(&[1, 2]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        for name in ["DP-1", "HDMI-A-1"] {
            assert_eq!(mode(&shelves, name), Mode::Hidden, "{name}");
        }
        // The first one after the link came back lands nothing either.
        world.bubbles = Bubbles {
            windows: Vec::new(),
            link: Link::Unavailable,
        };
        shelves.sync(true, &world.cx(t0));
        world.bubbles = live(&[1, 2]);
        shelves.sync(true, &world.cx(t0));
        for name in ["DP-1", "HDMI-A-1"] {
            assert_eq!(mode(&shelves, name), Mode::Hidden, "{name}");
        }
    }

    #[test]
    fn a_new_window_is_asked_at_the_highest_scale_of_the_outputs() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = shelves(
            &[(1, "DP-1", 1440, 1.5), (2, "HDMI-A-1", 1080, 1.0)],
            &world,
            t0,
        );
        world.bubbles = live(&[1, 2]);
        let out = shelves.sync(true, &world.cx(t0));
        let wish = |window: u64| ShelfWish {
            window,
            within: (255, 172),
            style: pictures::bake_style(&world.theme, 1.5),
        };
        // Newest first.
        assert_eq!(out.wishes, vec![wish(2), wish(1)]);
        // Asked once.
        assert!(shelves.sync(true, &world.cx(t0)).wishes.is_empty());
        // A frame's scale wins over the output's integer one.
        shelves.live[1].frame_scale = Some(2.0);
        world.bubbles = live(&[1, 2, 3]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(out.wishes.len(), 1);
        assert_eq!(out.wishes[0].within, pictures::within(2.0));
    }

    #[test]
    fn two_outputs_share_one_picture() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        for name in ["DP-1", "HDMI-A-1"] {
            shelves.strip(&strip(name, false), &world.cx(t0));
        }
        let t1 = t0 + SETTLED;
        let out = shelves.shot(reply(1), &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert!(out.freed.is_empty());
        upload(&mut shelves);
        assert_eq!(shelves.pictures.get(1), Some((texture(1), (170, 115))));
        assert_eq!(shelves.pictures.len(), 1);
        for name in ["DP-1", "HDMI-A-1"] {
            let picture = shelf(&shelves, name).picture(t1 + SETTLED);
            let faces: Vec<Face> = picture.thumbs.iter().map(|t| t.face).collect();
            assert_eq!(faces, [Face::Picture], "{name}");
        }
        // A second reply replaces the picture: the old texture is freed and
        // both shelves draw again, though nothing they aim at changed.
        let out = shelves.shot(reply(1), &world.cx(t1 + SETTLED));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert_eq!(out.freed, vec![texture(1)]);
        // A reply for a window that is not listed is dropped.
        assert_eq!(shelves.shot(reply(5), &world.cx(t1)), Outcome::default());
    }

    #[test]
    fn a_lock_during_a_drag_keeps_the_gap_and_frees_the_pictures() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = two(&world, t0);
        picture(&mut shelves, &[1, 2], &world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        let gap = shelf(&shelves, "DP-1").gap_rect();
        assert!(gap.is_some());

        let out = shelves.locked();
        assert_eq!(sorted(out.freed), vec![texture(1), texture(2)]);
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert!(out.requests.is_empty() && !out.drop_generation);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
        assert_eq!(shelf(&shelves, "DP-1").gap_rect(), gap);
        assert!(shelves.list.iter().all(|w| !w.pictured));
        assert!(shelves.pictures.is_empty());
        // A second lock line frees nothing more.
        assert!(shelves.locked().freed.is_empty());
        // A reply that still arrives is dropped.
        assert_eq!(shelves.shot(reply(1), &world.cx(t0)), Outcome::default());

        let out = shelves.lock_ended(&world.cx(t0));
        let asked: Vec<u64> = out.wishes.iter().map(|wish| wish.window).collect();
        assert_eq!(asked, [9, 2, 1], "the moved window's too");
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
        assert_eq!(shelf(&shelves, "DP-1").gap_rect(), gap);
    }

    #[test]
    fn the_gap_takes_its_icon_and_proportion_from_the_model() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        world.see(model(
            &[
                (7, Some("kitty"), (1256, 1360), "DP-1"),
                (8, Some("/opt/app/icon.png"), (1256, 1360), "DP-1"),
            ],
            None,
        ));
        shelves.moved(&started(7, "DP-1"), &world.cx(t0));
        assert_eq!(
            shelf(&shelves, "DP-1").gap_rect(),
            Some(rect(20.0, 681.0, 100.0, 108.0))
        );
        assert_eq!(shelves.marks.gap_icon(7), Some("kitty"));
        // An icon that is a path, and a window the model does not hold,
        // which takes the whole box: neither has an icon.
        shelves.moved(&started(8, "DP-1"), &world.cx(t0));
        assert_eq!(shelves.marks.gap_icon(8), None);
        shelves.moved(&started(6, "DP-1"), &world.cx(t0));
        assert_eq!(shelves.marks.gap_icon(6), None);
        assert_eq!(
            shelf(&shelves, "DP-1").gap_rect(),
            Some(rect(20.0, 681.0, 160.0, 108.0))
        );
    }

    #[test]
    fn a_later_model_gives_the_gap_its_icon() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(7, "DP-1"), &world.cx(t0));
        assert_eq!(shelves.marks.gap_icon(7), None);
        // A model that does not know the icon yet draws nothing.
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], None));
        assert_eq!(shelves.model_changed(&world.cx(t0)), Outcome::default());
        world.see(model(&[(7, Some("kitty"), (1256, 1360), "DP-1")], None));
        let out = shelves.model_changed(&world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(shelves.marks.gap_icon(7), Some("kitty"));
        // Known once: the next models draw nothing, and a Changed without
        // the model keeps the icon.
        world.see(model(&[(7, Some("other"), (1256, 1360), "DP-1")], None));
        assert_eq!(shelves.model_changed(&world.cx(t0)), Outcome::default());
        world.model = None;
        shelves.moved(&changed(7, "DP-1"), &world.cx(t0));
        assert_eq!(shelves.marks.gap_icon(7), Some("kitty"));
        let gap = shelf(&shelves, "DP-1").picture(t0 + SETTLED);
        assert_eq!(gap.thumbs[0].key, Key::Gap(7));
        // With no move, a model draws nothing.
        shelves.moved(&MoveEvent::Lost, &world.cx(t0));
        world.see(model(&[(7, Some("kitty"), (1256, 1360), "DP-1")], None));
        assert_eq!(shelves.model_changed(&world.cx(t0)), Outcome::default());
    }

    #[test]
    fn a_changed_output_moves_the_column_and_the_anchor() {
        let t0 = Instant::now();
        let world = World::new(&[]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        // Nothing changed: nothing to do.
        let same = shelves.output_changed(&info(1, "DP-1", 1440, 1.0), BAR, &world.cx(t0));
        assert_eq!(same, Outcome::default());
        let unknown = shelves.output_changed(&info(9, "DP-9", 1440, 1.0), BAR, &world.cx(t0));
        assert_eq!(unknown, Outcome::default());
        // A new height: the gap moves and the compositor is told.
        let out = shelves.output_changed(&info(1, "DP-1", 1080, 1.0), BAR, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 501.0, 160.0, 108.0))]);
        // A new bar.
        let out = shelves.output_changed(&info(1, "DP-1", 1080, 1.0), 0.0, &world.cx(t0));
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 477.0, 160.0, 108.0))]);
        // A new name: the move was over the old one, which is gone.
        let out = shelves.output_changed(&info(1, "DP-2", 1080, 1.0), 0.0, &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert!(out.requests.is_empty());
        assert_eq!(mode(&shelves, "DP-2"), Mode::Nothing);
        let out = shelves.moved(&started(9, "DP-2"), &world.cx(t0));
        assert_eq!(out.requests, vec![set("DP-2", (20.0, 477.0, 160.0, 108.0))]);
    }

    #[test]
    fn a_fade_that_ends_frees_its_picture_and_asks_the_window_that_waited() {
        let t0 = Instant::now();
        let ids: Vec<u64> = (1..=65).collect();
        let mut world = World::new(&ids);
        let mut shelves = one(&world, t0);
        // The first sync asked the 64 newest; window 1 waits.
        assert_eq!(shelves.pictures.len(), 64);
        picture(&mut shelves, &[65], &world, t0);
        world.bubbles = live(&ids[..64]);
        let out = shelves.sync(true, &world.cx(t0));
        // Its picture stays for the fade: still no room.
        assert!(out.wishes.is_empty() && out.freed.is_empty());
        assert_eq!(out.due, Some(ms(t0, 150)));
        let early = shelves.settle(ms(t0, 100));
        assert!(early.freed.is_empty() && early.wishes.is_empty());
        assert_eq!(early.due, Some(ms(t0, 150)));
        let out = shelves.settle(ms(t0, 150));
        assert_eq!(out.freed, vec![texture(65)]);
        let asked: Vec<u64> = out.wishes.iter().map(|wish| wish.window).collect();
        assert_eq!(asked, [1]);
        assert_eq!(out.wishes[0].within, (170, 115));
        assert_eq!(out.due, None);
        assert!(out.redraw.is_empty());
        assert_eq!(shelves.settle(ms(t0, 200)), Outcome::default());
    }

    #[test]
    fn a_new_theme_or_face_redraws_the_shelves_that_show() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        let t1 = t0 + SETTLED;
        world.theme.radius_sm += 2.0;
        let out = shelves.sync(true, &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1), surface(2)], "a theme");
        assert_eq!(shelves.sync(true, &world.cx(t1)), Outcome::default());
        // A new icon shows only where thumbnails do: the other is the scale.
        world.bubbles.windows[0].icon_name = Some("kitty".to_owned());
        let out = shelves.sync(true, &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1)], "a face");
        assert_eq!(shelves.marks.left(1), None);
        // A window that left keeps its mark for its fade.
        world.bubbles = live(&[]);
        shelves.sync(true, &world.cx(t1));
        assert_eq!(shelves.marks.left(1), Some(&Mark::Icon("kitty".to_owned())));
        assert_eq!(shelves.marks.left(2), None);
    }

    #[test]
    fn the_journal_names_each_state() {
        assert_eq!(state_name(Mode::Nothing), None);
        assert_eq!(state_name(Mode::Shown), Some("shown"));
        assert_eq!(state_name(Mode::Hidden), Some("hidden"));
        assert_eq!(state_name(Mode::Peek), Some("peek"));
        assert_eq!(state_name(Mode::Drag), Some("drag"));
        assert_eq!(state_name(Mode::Hold), Some("hold"));
    }

    #[test]
    fn the_last_shelf_takes_the_shadows_with_it() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = two(&world, t0);
        shelves.shadows.keep((160, 108), Some(PixmapId(7)));
        assert!(shelves.remove_output(OutputId(1)).freed.is_empty());
        assert_eq!(shelves.remove_output(OutputId(2)).freed, vec![PixmapId(7)]);
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        shelves.shadows.keep((160, 108), Some(PixmapId(8)));
        let (_, out) = shelves.take_all();
        assert_eq!(out.freed, vec![PixmapId(8)]);
    }

    #[test]
    fn a_settle_frees_the_shadows_an_emptied_cache_left() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        let ids = 0..shadow::MAX_SHADOWS as u32;
        for n in ids.clone() {
            shelves.shadows.keep((n + 1, 1), Some(PixmapId(n)));
        }
        // Inside a frame: a full cache is emptied for one more size.
        shelves.shadows.make_room();
        let out = shelves.settle(t0);
        assert_eq!(sorted(out.freed), ids.map(PixmapId).collect::<Vec<_>>());
        assert!(shelves.settle(t0).freed.is_empty(), "each is freed once");
    }

    /// The windows an outcome asks a picture of.
    fn asked(out: &Outcome) -> Vec<u64> {
        out.wishes.iter().map(|wish| wish.window).collect()
    }

    /// One output with window 1 pictured over a free strip, and the moment a
    /// click then restored it.
    fn restored_by_a_click(world: &World, t0: Instant) -> (Shelves, Instant, Outcome) {
        let mut shelves = one(world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        picture(&mut shelves, &[1], world, t0);
        let t1 = t0 + SETTLED;
        let out = click(&mut shelves, 1, (100.0, 735.0), world, t1);
        assert!(out.restore.is_some());
        (shelves, t1, out)
    }

    #[test]
    fn a_restore_that_never_happens_asks_for_the_picture_again_once() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let (mut shelves, t1, out) = restored_by_a_click(&world, t0);
        // Nothing is asked while the restore may still happen, and a settle
        // is due when its hold ends.
        assert!(out.wishes.is_empty());
        assert_eq!(out.due, Some(t1 + HOLD));
        assert!(asked(&shelves.sync(true, &world.cx(ms(t1, 600)))).is_empty());
        let early = shelves.settle(ms(t1, 1199));
        assert!(early.wishes.is_empty());
        assert_eq!(early.due, Some(t1 + HOLD));
        // The window is still listed: it is asked, once.
        let out = shelves.settle(t1 + HOLD);
        assert_eq!(asked(&out), [1]);
        assert_eq!(out.due, None);
        assert_eq!(shelves.settle(t1 + HOLD * 2), Outcome::default());
        assert!(asked(&shelves.sync(true, &world.cx(t1 + HOLD * 2))).is_empty());
        // The new picture is taken.
        let out = shelves.shot(reply(1), &world.cx(t1 + HOLD * 2));
        assert!(!out.redraw.is_empty());
        assert!(shelves.list.iter().all(|w| w.pictured));
    }

    #[test]
    fn a_list_taken_after_the_restores_hold_asks_for_the_picture_once() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let (mut shelves, t1, _) = restored_by_a_click(&world, t0);
        assert_eq!(asked(&shelves.sync(true, &world.cx(t1 + HOLD))), [1]);
        assert_eq!(shelves.settle(t1 + HOLD), Outcome::default());
    }

    #[test]
    fn a_restore_that_happens_asks_nothing() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let (mut shelves, t1, _) = restored_by_a_click(&world, t0);
        world.bubbles = live(&[]);
        let out = shelves.sync(true, &world.cx(ms(t1, 100)));
        assert!(out.wishes.is_empty());
        assert_eq!(out.due, None);
        assert_eq!(shelves.settle(t1 + HOLD), Outcome::default());
    }

    #[test]
    fn a_lock_after_a_restore_leaves_nothing_to_ask_again() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let (mut shelves, t1, _) = restored_by_a_click(&world, t0);
        shelves.locked();
        assert_eq!(shelves.settle(t1 + HOLD), Outcome::default());
    }

    #[test]
    fn debug_prints_no_title_and_no_initial() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        world.bubbles.windows[0].title = Some("Zebra crossing".to_owned());
        let shelves = one(&world, t0);
        let text = format!("{shelves:?}");
        assert!(!text.contains("Zebra") && !text.contains("\"Z\""), "{text}");
        assert!(text.contains("DP-1"), "{text}");
    }

    #[test]
    fn nothing_moves_at_rest() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = two(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        let t1 = t0 + SETTLED;
        // The same projection, the same duty: nothing to do.
        assert_eq!(shelves.sync(true, &world.cx(t1)), Outcome::default());
        // A new reduced motion: nothing shown changes.
        let mut cx = world.cx(t1);
        cx.reduced = Reduced::Spatial;
        assert_eq!(shelves.sync(true, &cx), Outcome::default());
        assert_eq!(shelves.settle(t1), Outcome::default());
        assert_eq!(shelves.model_changed(&world.cx(t1)), Outcome::default());
        for l in &shelves.live {
            assert!(!l.shelf.is_animating(t1), "{}", l.name);
            assert_eq!(l.shelf.due(t1), None, "{}", l.name);
        }
    }

    #[test]
    fn a_shelf_under_a_menu_has_no_regions_even_while_it_leaves() {
        let t0 = Instant::now();
        let t1 = t0 + SETTLED;
        let t2 = t1 + SETTLED;
        let size = (250.0, 1440.0);
        let list: Vec<Listed> = [1, 2]
            .into_iter()
            .map(|id| Listed {
                id,
                proportion: BOX,
                pictured: false,
            })
            .collect();
        let kitty = || Incoming {
            window: 9,
            proportion: BOX,
            icon: None,
            in_zone: true,
            pictured: false,
            dragged: true,
        };
        let at = |shelf: &Shelf, now: Instant| regions_for(&shelf.picture(now), shelf, size);
        // A covered shelf at rest at `t1`.
        let hidden = || {
            let mut shelf = Shelf::new((2560.0, 1440.0), BAR);
            shelf.set_list(&list, t0, FULL);
            shelf
        };
        let check = |mut shelf: Shelf, mode: Mode| {
            assert_eq!(shelf.mode(), mode);
            assert_ne!(at(&shelf, t2), Regions::default(), "{mode:?}");
            shelf.set_menu(Some(EVERYWHERE), &list, t2, FULL);
            // From the first frame, while the column or the scale still fades.
            for n in [0, 1, 50, 200, 1000] {
                let now = ms(t2, n);
                assert_eq!(at(&shelf, now), Regions::default(), "{mode:?} at {n} ms");
            }
            assert!(
                !shelf.picture(ms(t2, 50)).is_empty(),
                "{mode:?} still leaves"
            );
            // The menu closes: the regions are the state's again.
            shelf.set_menu(None, &list, t2 + SETTLED, FULL);
            assert_ne!(at(&shelf, t2 + SETTLED * 2), Regions::default());
        };

        check(hidden(), Mode::Hidden);

        let mut shelf = hidden();
        shelf.pointer(&motion(IN_SCALE), &list, t1, FULL);
        check(shelf, Mode::Peek);

        let mut shelf = hidden();
        shelf.set_covered(false, &list, t1, FULL);
        check(shelf, Mode::Shown);

        let mut shelf = hidden();
        shelf.set_drag(Some(kitty()), &list, t1, FULL);
        check(shelf, Mode::Drag);

        let mut shelf = hidden();
        shelf.land(kitty(), &list, t2, FULL);
        check(shelf, Mode::Hold);
    }

    #[test]
    fn a_menu_yields_only_the_shelf_of_its_output() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = two(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        let t1 = t0 + SETTLED;
        let yields = |shelves: &Shelves| {
            let of = |name| shelf(shelves, name).yields();
            (of("DP-1"), of("HDMI-A-1"))
        };
        let out = shelves.menus(&[on(2)], &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(2)]);
        assert_eq!(yields(&shelves), (false, true));
        assert_eq!(
            (mode(&shelves, "DP-1"), mode(&shelves, "HDMI-A-1")),
            (Mode::Shown, Mode::Hidden)
        );
        let t2 = t1 + SETTLED;
        assert!(shelf(&shelves, "HDMI-A-1").picture(t2).is_empty());
        assert_eq!(shelf(&shelves, "DP-1").picture(t2).thumbs.len(), 2);
        // Told the same again: nothing to do.
        assert_eq!(shelves.menus(&[on(2)], &world.cx(t2)), Outcome::default());
        // An output without a shelf is no news to the ones there are.
        assert_eq!(
            shelves.menus(&[on(2), on(7)], &world.cx(t2)),
            Outcome::default()
        );
        // The pointer cannot bring it out.
        let out = shelves.input(surface(2), &motion((4.0, 1076.0)), &world.cx(t2));
        assert_eq!(out, Outcome::default());
        assert_eq!(mode(&shelves, "HDMI-A-1"), Mode::Hidden);
        // The menu moves to the other output.
        let out = shelves.menus(&[on(1)], &world.cx(t2));
        assert_eq!(out.redraw, vec![surface(1), surface(2)]);
        assert_eq!(yields(&shelves), (true, false));
        // And closes.
        let out = shelves.menus(&[], &world.cx(t2));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(yields(&shelves), (false, false));
        assert_eq!(shelves.menus(&[], &world.cx(t2)), Outcome::default());
    }

    #[test]
    fn a_shelf_made_under_a_menu_yields_at_once_and_a_gone_output_is_forgotten() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = Shelves::default();
        // No shelf yet: remembered, with nothing to do.
        assert_eq!(shelves.menus(&[on(2)], &world.cx(t0)), Outcome::default());
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        shelves.add(&info(2, "HDMI-A-1", 1080, 1.0), BAR, surface(2));
        assert!(shelf(&shelves, "HDMI-A-1").muted(), "before any sync");
        assert!(!shelf(&shelves, "DP-1").muted());
        shelves.sync(true, &world.cx(t0));
        assert!(shelf(&shelves, "HDMI-A-1").yields());
        let t1 = t0 + SETTLED;
        assert!(shelf(&shelves, "HDMI-A-1").picture(t1).is_empty());
        assert_eq!(shelf(&shelves, "DP-1").picture(t1).scale_alpha, 1.0);
        let live = &mut shelves.live[1];
        let picture = live.shelf.picture(t0);
        assert_eq!(
            live.due_regions(&picture, (250.0, 1080.0)),
            Some(Regions::default())
        );
        // The output goes: the one that comes back has no menu.
        shelves.remove_output(OutputId(2));
        shelves.add(&info(2, "HDMI-A-1", 1080, 1.0), BAR, surface(2));
        assert!(!shelf(&shelves, "HDMI-A-1").muted());
        // An output that goes without a shelf is forgotten too.
        shelves.menus(&[on(5)], &world.cx(t1));
        shelves.remove_output(OutputId(5));
        shelves.add(&info(5, "DP-3", 1080, 1.0), BAR, surface(5));
        assert!(!shelf(&shelves, "DP-3").muted());
        // The duty off and on again under a menu: the new shelf yields.
        shelves.menus(&[on(1)], &world.cx(t1));
        let _ = shelves.take_all();
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        shelves.sync(true, &world.cx(t1));
        assert!(shelf(&shelves, "DP-1").yields());
    }

    fn areas(out: &Outcome) -> Vec<String> {
        out.areas
            .iter()
            .filter_map(|request| request.line().ok())
            .collect()
    }

    #[test]
    fn the_area_is_told_once_and_cleared_when_the_list_empties() {
        let t0 = Instant::now();
        let mut world = World::new(&[1, 2]);
        let mut shelves = Shelves::default();
        shelves.add(&info(1, "DP-1", 1440, 1.0), BAR, surface(1));
        let out = shelves.sync(true, &world.cx(t0));
        let area = shelf(&shelves, "DP-1").area().expect("two thumbnails");
        assert_eq!(areas(&out).len(), 1, "{out:?}");
        assert!(areas(&out)[0].contains("SetMinimizeShelfArea"));
        // The same list again sends nothing.
        assert!(areas(&shelves.sync(true, &world.cx(t0))).is_empty());
        // More windows: the area grows and is told again.
        world.bubbles = live(&[1, 2, 3, 4, 5, 6]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(areas(&out).len(), 1, "{out:?}");
        let grown = shelf(&shelves, "DP-1").area().expect("six windows");
        assert!(grown.h > area.h);
        // A covered or free strip does not move it.
        assert!(areas(&shelves.strip(&strip("DP-1", false), &world.cx(t0))).is_empty());
        assert!(areas(&shelves.strip(&strip("DP-1", true), &world.cx(t0))).is_empty());
        // The list empties.
        world.bubbles = live(&[]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(
            areas(&out),
            vec![r#"{"Action":{"ClearMinimizeShelfArea":{"output":"DP-1"}}}"#]
        );
    }

    /// The face of the gap on DP-1.
    fn gap_face(shelves: &Shelves, now: Instant) -> Option<layout::Face> {
        let thumbs = shelf(shelves, "DP-1").picture(now).thumbs;
        thumbs
            .iter()
            .find(|thumb| matches!(thumb.key, layout::Key::Gap(_)))
            .map(|thumb| thumb.face)
    }

    #[test]
    fn a_move_asks_for_the_moved_window_s_picture() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        let out = shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(asked(&out), vec![9]);
        // Asked once for the whole move.
        let out = shelves.moved(&changed(9, "DP-1"), &world.cx(t0));
        assert!(asked(&out).is_empty());
    }

    #[test]
    fn in_the_zone_the_gap_shows_the_picture() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        shelves.shot(reply(9), &world.cx(t0));
        let t1 = t0 + SETTLED;
        assert_eq!(gap_face(&shelves, t1), Some(layout::Face::Gap), "outside");
        shelves.moved(&changed(9, "DP-1"), &world.cx(t1));
        assert_eq!(gap_face(&shelves, t1), Some(layout::Face::Picture));
        shelves.moved(&started(9, "DP-1"), &world.cx(t1));
        assert_eq!(gap_face(&shelves, t1), Some(layout::Face::Gap));
    }

    #[test]
    fn an_unpictured_gap_keeps_its_icon_then_shows() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.moved(&changed(9, "DP-1"), &world.cx(t0));
        let t1 = t0 + SETTLED;
        assert_eq!(gap_face(&shelves, t1), Some(layout::Face::Gap));
        let out = shelves.shot(reply(9), &world.cx(t1));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert_eq!(gap_face(&shelves, t1), Some(layout::Face::Picture));
    }

    #[test]
    fn a_dragged_window_is_pictured_again_as_it_enters_the_list() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        shelves.shot(reply(9), &world.cx(t0));
        shelves.moved(&ended(9, true), &world.cx(t0));
        world.bubbles = live(&[1, 9]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(asked(&out), vec![9]);
    }

    #[test]
    fn the_bind_s_gap_keeps_its_icon_while_the_window_travels() {
        let t0 = Instant::now();
        let mut world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        world.see(model(&[(7, None, (1256, 1360), "DP-1")], Some(7)));
        let (_, out) = shelves.minimizing(&world.cx(t0));
        assert!(asked(&out).is_empty());
        world.bubbles = live(&[1, 7]);
        let out = shelves.sync(true, &world.cx(t0));
        assert_eq!(asked(&out), vec![7]);
        shelves.shot(reply(7), &world.cx(t0));
        assert_eq!(
            gap_face(&shelves, t0 + Duration::from_millis(200)),
            Some(layout::Face::Gap)
        );
    }

    #[test]
    fn the_area_takes_a_landed_window_at_the_frame_that_shows_it() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        shelves.moved(&ended(9, true), &world.cx(t0));
        world.bubbles = live(&[9]);
        let out = shelves.sync(true, &world.cx(t0));
        // The other output's shelf has the thumbnail already.
        let here = |out: &Outcome| {
            areas(out)
                .iter()
                .filter(|line| line.contains("DP-1"))
                .count()
        };
        assert_eq!(here(&out), 0, "still a gap: {out:?}");
        let later = t0 + SETTLED;
        let shelf = &mut shelves.live[0].shelf;
        let list = shelves.list.clone();
        shelf.set_list(&list, later, FULL);
        let out = shelves.settle(later);
        assert_eq!(here(&out), 1, "{out:?}");
    }

    #[test]
    fn a_move_that_ends_elsewhere_drops_the_picture() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        shelves.shot(reply(9), &world.cx(t0));
        shelves.moved(&ended(9, false), &world.cx(t0));
        shelves.settle(t0 + SETTLED);
        assert_eq!(shelves.pictures.content(9), None);
    }

    #[test]
    fn a_menu_across_the_screen_leaves_the_column() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = one(&world, t0);
        let far = vec![rect(900.0, 60.0, 360.0, 1200.0)];
        shelves.menus(&[(OutputId(1), far)], &world.cx(t0));
        let shelf = shelf(&shelves, "DP-1");
        assert!(!shelf.yields());
        assert_eq!(shelf.picture(t0 + SETTLED).scale_alpha, 1.0);
    }

    #[test]
    fn a_menu_over_the_column_hides_it() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = one(&world, t0);
        let area = shelf(&shelves, "DP-1").area().expect("two thumbnails");
        let beside = rect(area.x + area.w, area.y, 300.0, area.h);
        shelves.menus(&[(OutputId(1), vec![beside])], &world.cx(t0));
        assert!(!shelf(&shelves, "DP-1").yields(), "touching is not over");
        let over = rect(area.x + area.w - 1.0, area.y, 300.0, area.h);
        shelves.menus(&[(OutputId(1), vec![over])], &world.cx(t0));
        assert!(shelf(&shelves, "DP-1").yields());
    }

    #[test]
    fn under_any_menu_no_thumbnail_takes_the_pointer() {
        let t0 = Instant::now();
        let world = World::new(&[1, 2]);
        let mut shelves = one(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        let size = (250.0, 1440.0);
        let input = |shelves: &Shelves| {
            let shelf = shelf(shelves, "DP-1");
            regions_for(&shelf.picture(t0 + SETTLED), shelf, size).input
        };
        assert_eq!(input(&shelves).len(), 2);
        let far = vec![rect(900.0, 60.0, 360.0, 200.0)];
        let out = shelves.menus(&[(OutputId(1), far)], &world.cx(t0));
        assert_eq!(out.redraw, vec![surface(1)]);
        assert!(input(&shelves).is_empty());
        shelves.menus(&[], &world.cx(t0));
        assert_eq!(input(&shelves).len(), 2);
    }

    #[test]
    fn the_gap_is_told_as_ever_under_a_menu() {
        let t0 = Instant::now();
        let mut world = World::new(&[]);
        let mut shelves = two(&world, t0);
        shelves.menus(&[on(1)], &world.cx(t0));
        // The drop anchor of a move.
        let out = shelves.moved(&started(9, "DP-1"), &world.cx(t0));
        assert_eq!(out.requests, vec![set("DP-1", (20.0, 681.0, 160.0, 108.0))]);
        assert_eq!(mode(&shelves, "DP-1"), Mode::Drag);
        // Closing and opening the menu during the move sends nothing.
        let out = shelves.menus(&[], &world.cx(t0));
        assert!(out.requests.is_empty(), "{out:?}");
        let out = shelves.menus(&[on(1)], &world.cx(t0));
        assert!(out.requests.is_empty(), "{out:?}");
        let out = shelves.moved(&ended(9, false), &world.cx(t0));
        assert_eq!(out.requests, vec![clear("DP-1")]);
        // The bind's anchor.
        world.see(model(&[(7, Some("kitty"), (1256, 1360), "DP-1")], Some(7)));
        let (gap, _) = shelves.minimizing(&world.cx(t0));
        assert_eq!(gap, Some(anchor("DP-1", (20.0, 681.0, 100.0, 108.0))));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hold);
        assert!(shelf(&shelves, "DP-1").picture(t0 + SETTLED).is_empty());
    }

    #[test]
    fn a_yielded_shelf_says_nothing_until_it_is_gone() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        shelves.strip(&strip("DP-1", false), &world.cx(t0));
        let say = |shelves: &mut Shelves, now: Instant| {
            let live = &mut shelves.live[0];
            let picture = live.shelf.picture(now);
            live.journal(&picture);
            live.said
        };
        let t1 = t0 + SETTLED;
        assert_eq!(say(&mut shelves, t1), Some(Some("shown")));
        shelves.menus(&[on(1)], &world.cx(t1));
        // Its state changes underneath while it leaves: no line for that.
        shelves.strip(&strip("DP-1", true), &world.cx(ms(t1, 10)));
        assert_eq!(mode(&shelves, "DP-1"), Mode::Hidden);
        assert_eq!(say(&mut shelves, ms(t1, 50)), Some(Some("shown")));
        let t2 = t1 + SETTLED;
        assert_eq!(say(&mut shelves, t2), Some(None), "nothing to show");
        // The menu closes: the state it has now.
        shelves.menus(&[], &world.cx(t2));
        assert_eq!(say(&mut shelves, ms(t2, 50)), Some(Some("hidden")));
    }

    #[test]
    fn menus_not_yet_heard_are_told_apart() {
        let t0 = Instant::now();
        let world = World::new(&[1]);
        let mut shelves = one(&world, t0);
        assert!(!shelves.menus_differ(&[]));
        assert!(shelves.menus_differ(&[on(1)]));
        shelves.menus(&[on(1)], &world.cx(t0));
        assert!(!shelves.menus_differ(&[on(1)]));
        // The menu closed and nothing else said so.
        assert!(shelves.menus_differ(&[]));
    }
}
