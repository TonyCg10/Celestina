//! The corner of minimized windows: the layer surface in the bottom-left of
//! each output.
//!
//! [`Corners`] holds one [`Corner`] per output with its surface, the output's
//! name and logical height (a restore's rect is in the output's coordinates)
//! and the regions last sent. It turns the app's news (the projection, the
//! duty, a niri move, a pointer event) into the surfaces to draw again, and
//! paints a corner's [`Picture`].

pub mod carousel;
pub mod geometry;
pub mod state;

use std::time::Instant;

use celestina_paint::{Color, IconKey, Painter, Rect, Role, TextStyle, Theme, Weight};
use celestina_shell::melibea::Window;
use celestina_ui::Reduced;
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputId, OutputInfo,
    SurfaceId,
};

use crate::{
    bubbles::{is_theme_name, Bubbles, Link},
    providers::{niri::NiriModel, niri_move::MoveEvent},
};
use geometry::{
    concave_scale, output_local, quarter_disc, regions, slot, CLOSE_RADIUS, REST, SIDE,
};
use state::{window_face, Corner, Drag, Effect, Face, Picture, Plate, PlateFill};

/// The corner's layer-shell namespace.
pub const NAMESPACE: &str = "celestina-corner";

/// The spec of the corner on `output`: a square in its bottom-left corner,
/// over every exclusive zone, with no keyboard.
#[must_use]
pub fn spec(output: OutputId) -> LayerSpec {
    LayerSpec {
        output,
        namespace: NAMESPACE,
        layer: Layer::Top,
        anchor: Anchoring::BottomLeft,
        size: (SIDE as u32, SIDE as u32),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
    }
}

/// The blur and input regions of a frame.
#[derive(Clone, Debug, Default, PartialEq)]
struct Regions {
    blur: Vec<Rect>,
    input: Vec<Rect>,
}

/// The regions of `picture`: the radial's quarter disc for the blur while it
/// shows, else the rest scale; the closing radius for the input while
/// `open`, else the scale while it shows. Nothing for an empty picture.
fn regions_for(picture: &Picture, open: bool) -> Regions {
    if picture.is_empty() {
        return Regions::default();
    }
    let scale = || regions(&concave_scale(REST));
    let blur = if picture.radius > 0.0 {
        regions(&quarter_disc(picture.radius))
    } else if picture.scale_alpha > 0.0 {
        scale()
    } else {
        Vec::new()
    };
    let input = if open {
        regions(&quarter_disc(CLOSE_RADIUS))
    } else if picture.scale_alpha > 0.0 {
        scale()
    } else {
        Vec::new()
    };
    Regions { blur, input }
}

/// One output's corner and its surface.
#[derive(Debug)]
struct Live {
    output: OutputId,
    /// The output's connector name, as niri's move events name it.
    name: String,
    /// The output's logical height: a plate's rect is moved by it into the
    /// output's coordinates.
    height: f32,
    surface: SurfaceId,
    corner: Corner,
    /// The regions last sent; `None` before the first frame.
    sent: Option<Regions>,
    /// Whether the last frame showed nothing, `None` before the first: the
    /// journal says which once per change, never per frame.
    blank: Option<bool>,
}

impl Live {
    /// The regions of `picture`, when they differ from the ones last sent
    /// (and are taken as sent).
    fn due_regions(&mut self, picture: &Picture) -> Option<Regions> {
        let regions = regions_for(picture, self.corner.is_open());
        if self.sent.as_ref() == Some(&regions) {
            return None;
        }
        self.sent = Some(regions.clone());
        Some(regions)
    }
}

/// The move niri reports now, on a known output.
#[derive(Clone, Debug)]
struct Moving {
    output: String,
    drag: Drag,
}

/// The corners by output.
#[derive(Debug, Default)]
pub struct Corners {
    live: Vec<Live>,
    /// The bubbles duty, as the last [`Corners::sync`] gave it.
    on: bool,
    moving: Option<Moving>,
    /// What the shown windows' plates showed at the last [`Corners::sync`].
    faces: Vec<(u64, Face)>,
}

/// The windows a corner shows: Melibea's, while the duty is on and the
/// bubbles have windows ([`Bubbles::has_windows`]); none otherwise.
fn shown(bubbles: &Bubbles, on: bool) -> &[Window] {
    if on && bubbles.has_windows() {
        &bubbles.windows
    } else {
        &[]
    }
}

fn shown_windows(bubbles: &Bubbles, on: bool) -> Vec<u64> {
    shown(bubbles, on).iter().map(|w| w.id).collect()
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

impl Corners {
    /// Whether `surface` is a corner.
    #[must_use]
    pub fn owns(&self, surface: SurfaceId) -> bool {
        self.live.iter().any(|l| l.surface == surface)
    }

    /// Whether `output` has a corner.
    #[must_use]
    pub fn has_output(&self, output: OutputId) -> bool {
        self.live.iter().any(|l| l.output == output)
    }

    /// Records the corner `surface` created on `info`'s output; it shows
    /// nothing until the next [`Corners::sync`].
    pub fn add(&mut self, info: &OutputInfo, surface: SurfaceId) {
        self.live.push(Live {
            output: info.id,
            name: info.name.clone(),
            height: info.logical_size.1 as f32,
            surface,
            corner: Corner::new(),
            sent: None,
            blank: None,
        });
        tracing::info!(output = %info.name, "corner: surface created");
    }

    /// `info`'s output changed: its corner takes the new name and height.
    /// The surface to draw again when either changed.
    pub fn output_changed(&mut self, info: &OutputInfo) -> Option<SurfaceId> {
        let live = self.live.iter_mut().find(|l| l.output == info.id)?;
        let height = info.logical_size.1 as f32;
        if live.name == info.name && live.height == height {
            return None;
        }
        live.name.clone_from(&info.name);
        live.height = height;
        Some(live.surface)
    }

    /// Forgets the corner of `output`, and a move over it; its surface.
    pub fn remove_output(&mut self, output: OutputId) -> Option<SurfaceId> {
        let at = self.live.iter().position(|l| l.output == output)?;
        let gone = self.live.remove(at);
        if self.moving.as_ref().is_some_and(|m| m.output == gone.name) {
            self.moving = None;
        }
        Some(gone.surface)
    }

    /// Forgets every corner; their surfaces, to destroy.
    pub fn take_all(&mut self) -> Vec<SurfaceId> {
        self.live.drain(..).map(|l| l.surface).collect()
    }

    /// The corners' surfaces, in creation order.
    #[cfg(test)]
    fn surfaces(&self) -> Vec<SurfaceId> {
        self.live.iter().map(|l| l.surface).collect()
    }

    /// The corners showing plates at `now`: what a new theme changes.
    #[must_use]
    pub fn with_plates(&self, now: Instant) -> Vec<SurfaceId> {
        self.live
            .iter()
            .filter(|l| !l.corner.picture(now).plates.is_empty())
            .map(|l| l.surface)
            .collect()
    }

    /// The projection, the duty or reduced motion changed: surfaces to
    /// redraw, among them every corner showing plates when a shown window's
    /// icon or initial changed. A duty that is off or a link that is not live
    /// ends any drag and any drop's hold.
    pub fn sync(
        &mut self,
        bubbles: &Bubbles,
        on: bool,
        now: Instant,
        reduced: Reduced,
    ) -> Vec<SurfaceId> {
        self.on = on;
        let windows = shown_windows(bubbles, on);
        let ends = !self.accepts(bubbles);
        if ends {
            self.moving = None;
        }
        let faces: Vec<(u64, Face)> = shown(bubbles, on)
            .iter()
            .map(|w| (w.id, window_face(w)))
            .collect();
        let refaced = faces != self.faces;
        self.faces = faces;
        self.live
            .iter_mut()
            .filter_map(|live| {
                let ended = ends && live.corner.set_drag(None, &windows, now, reduced);
                let changed = live.corner.set_windows(&windows, now, reduced);
                let faces = refaced && !live.corner.picture(now).plates.is_empty();
                (ended || changed || faces).then_some(live.surface)
            })
            .collect()
    }

    /// A move event: surfaces to redraw. A move over an output without a
    /// corner shows on none; every move is ignored while the duty is off or
    /// the link is not live. A move that ends with niri minimizing the window
    /// leaves the corner that showed it holding its radial open
    /// ([`Corner::dropped`]).
    pub fn moved(
        &mut self,
        event: &MoveEvent,
        model: Option<&NiriModel>,
        bubbles: &Bubbles,
        now: Instant,
        reduced: Reduced,
    ) -> Vec<SurfaceId> {
        if !self.accepts(bubbles) {
            return Vec::new();
        }
        self.moving = match event {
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
                // The model is coalesced and may not hold the window yet:
                // an icon known before is kept.
                let known = self
                    .moving
                    .take()
                    .filter(|m| m.drag.window == *window)
                    .and_then(|m| m.drag.icon);
                self.live.iter().any(|l| l.name == *output).then(|| Moving {
                    output: output.clone(),
                    drag: Drag {
                        window: *window,
                        in_zone: *in_zone,
                        icon: icon_of(model, *window).or(known),
                    },
                })
            }
            MoveEvent::Ended {
                minimized: true, ..
            } => {
                let dropped = self.moving.take().map(|m| m.output);
                return self.apply_move(dropped.as_deref(), bubbles, now, reduced);
            }
            MoveEvent::Ended { .. } | MoveEvent::Lost => None,
        };
        self.apply_move(None, bubbles, now, reduced)
    }

    /// A new niri model: when it is the first to know the icon of the
    /// window moved now, the ghost shows it. Surfaces to redraw.
    pub fn model_changed(
        &mut self,
        model: &NiriModel,
        bubbles: &Bubbles,
        now: Instant,
        reduced: Reduced,
    ) -> Vec<SurfaceId> {
        let Some(moving) = self.moving.as_mut().filter(|m| m.drag.icon.is_none()) else {
            return Vec::new();
        };
        let Some(icon) = icon_of(Some(model), moving.drag.window) else {
            return Vec::new();
        };
        moving.drag.icon = Some(icon);
        self.apply_move(None, bubbles, now, reduced)
    }

    /// A pointer event on the corner `surface`: whether to redraw it, and
    /// the window to restore with its output and the plate's rect in that
    /// output's coordinates.
    pub fn input(
        &mut self,
        surface: SurfaceId,
        ev: &InputEvent,
        bubbles: &Bubbles,
        now: Instant,
        reduced: Reduced,
    ) -> (bool, Option<(u64, String, Rect)>) {
        let windows = shown_windows(bubbles, self.on);
        let Some(live) = self.live.iter_mut().find(|l| l.surface == surface) else {
            return (false, None);
        };
        let (mut redraw, mut restore) = (false, None);
        for effect in live.corner.pointer(ev, &windows, now, reduced) {
            match effect {
                Effect::Redraw => redraw = true,
                Effect::Restore { window_id, plate } => {
                    restore = Some((
                        window_id,
                        live.name.clone(),
                        output_local(plate, live.height),
                    ));
                }
            }
        }
        (redraw, restore)
    }

    /// Paints the corner of `cx.surface` and sends its regions when they
    /// changed; asks for the next frame only while something moves, and for
    /// one when a drop's hold runs out.
    pub fn frame(
        &mut self,
        cx: &mut FrameCx<'_>,
        painter: &mut Painter,
        bubbles: &Bubbles,
        reduced: Reduced,
    ) {
        let windows = shown_windows(bubbles, self.on);
        let Some(live) = self.live.iter_mut().find(|l| l.surface == cx.surface) else {
            return;
        };
        live.corner.tick(&windows, cx.now, reduced);
        let picture = live.corner.picture(cx.now);
        let blank = picture.is_empty();
        if live.blank != Some(blank) {
            if blank {
                tracing::info!(output = %live.name, "corner: nothing to show");
            } else {
                tracing::info!(output = %live.name, "corner: showing");
            }
        }
        live.blank = Some(blank);
        let dpr = cx.scale as f32;
        painter.begin(cx.size, dpr, cx.blur_available);
        if !picture.is_empty() {
            let paint = Paint {
                corner: &live.corner,
                windows: &bubbles.windows,
                colours: Colours::of(painter.theme()),
                dpr,
            };
            paint.picture(painter, &picture, cx.blur_available);
        }
        painter.end();
        if let Some(regions) = live.due_regions(&picture) {
            cx.ctl.set_blur_region(&regions.blur);
            cx.ctl.set_input_region(&regions.input);
        }
        if live.corner.is_animating(cx.now) {
            cx.ctl.request_redraw();
        }
        // Nothing animates while a hold waits for the pointer: one frame at
        // its deadline ends it, and none is due once it ended otherwise.
        match live.corner.held_for(cx.now) {
            Some(wait) => cx.ctl.redraw_after_withdrawable(wait),
            None => cx.ctl.withdraw_redraw(),
        }
    }

    /// Whether a move is taken now: the duty on and the link live. Not
    /// [`Bubbles::has_windows`]: the first window minimized is dragged over
    /// an empty corner.
    fn accepts(&self, bubbles: &Bubbles) -> bool {
        self.on && bubbles.link == Link::Live
    }

    /// Gives every corner the move in force: the named output's corner its
    /// drag, every other none, and the corner of `dropped`'s output the
    /// drop. Surfaces to redraw.
    fn apply_move(
        &mut self,
        dropped: Option<&str>,
        bubbles: &Bubbles,
        now: Instant,
        reduced: Reduced,
    ) -> Vec<SurfaceId> {
        let windows = shown_windows(bubbles, self.on);
        let moving = self.moving.as_ref();
        self.live
            .iter_mut()
            .filter_map(|live| {
                let changed = if dropped == Some(live.name.as_str()) {
                    live.corner.dropped(&windows, now, reduced)
                } else {
                    let drag = moving
                        .filter(|m| m.output == live.name)
                        .map(|m| m.drag.clone());
                    live.corner.set_drag(drag, &windows, now, reduced)
                };
                changed.then_some(live.surface)
            })
            .collect()
    }
}

/// `from` moved towards `to` by `t` (clamped to 0..=1; NaN is 0), channel by
/// channel: a hover's fill between the two control roles.
fn mix(from: Color, to: Color, t: f32) -> Color {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    let channel = |a: u8, b: u8| {
        let (a, b) = (f32::from(a), f32::from(b));
        (a + (b - a) * t).round().clamp(0.0, 255.0) as u8
    };
    Color(
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
        from.3 + (to.3 - from.3) * t,
    )
}

/// The theme's colours and the initial's size a corner is painted with.
#[derive(Clone, Copy, Debug)]
struct Colours {
    fill: Color,
    hover: Color,
    pressed: Color,
    text: Color,
    body: f32,
}

impl Colours {
    fn of(theme: &Theme) -> Colours {
        Colours {
            fill: theme.color(Role::ControlFill),
            hover: theme.color(Role::ControlHover),
            pressed: theme.color(Role::ControlPressed),
            text: theme.color(Role::TextHi),
            body: theme.type_scale.body,
        }
    }

    /// A plate's fill: the control fill, lifted towards the hover fill as
    /// the toolkit's plates swap it, or the pressed fill.
    fn plate(&self, fill: PlateFill) -> Color {
        match fill {
            PlateFill::Rest => self.fill,
            PlateFill::Hover(v) => mix(self.fill, self.hover, v),
            PlateFill::Pressed => self.pressed,
        }
    }
}

/// What a corner's frame paints with.
struct Paint<'a> {
    corner: &'a Corner,
    windows: &'a [Window],
    colours: Colours,
    dpr: f32,
}

impl Paint<'_> {
    /// The rest scale, then the radial: the opaque fallback without the
    /// compositor's blur, and the plates.
    fn picture(&self, painter: &mut Painter, picture: &Picture, blur_available: bool) {
        if picture.scale_alpha > 0.0 {
            painter.push_state();
            painter.scale_about(0.0, SIDE, picture.scale_size);
            painter.opacity(picture.scale_alpha);
            painter.fill_path(&concave_scale(REST), self.colours.fill);
            painter.pop_state();
        }
        if picture.radius > 0.0 {
            if !blur_available {
                painter.haze_path(&quarter_disc(picture.radius));
            }
            for plate in &picture.plates {
                self.plate(painter, plate);
            }
        }
    }

    /// One plate: its disc, then its icon or its initial, at its opacity and
    /// recoil about its centre.
    fn plate(&self, painter: &mut Painter, plate: &Plate) {
        let rect = plate.rect;
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        painter.push_state();
        if plate.scale != 1.0 {
            painter.scale_about(x, y, plate.scale);
        }
        painter.opacity(plate.alpha);
        painter.fill_rounded(rect, rect.w / 2.0, self.colours.plate(plate.fill));
        match self.corner.face(plate.item, self.windows) {
            Face::Icon(name) => icon(painter, &name, plate.icon_rect),
            Face::Initial(initial) => {
                let style = TextStyle {
                    size: self.colours.body,
                    weight: Weight::Semibold,
                    tabular: false,
                    role: Role::TextHi,
                };
                let run = painter.text().layout(&initial, &style, None, self.dpr);
                let (w, h) = run.size();
                // Set at a side slot's size and below, shrunk with the
                // icon's square as the plate folds, as an icon is.
                let shrink = (plate.icon_rect.w / slot(1.0).icon).min(1.0);
                if shrink < 1.0 {
                    painter.scale_about(x, y, shrink);
                }
                painter.glyphs(&run, x - w / 2.0, y - h / 2.0, self.colours.text);
            }
        }
        painter.pop_state();
    }
}

/// The theme icon `name` in `rect`. It is rasterised at a side plate's icon
/// size or the main one's, whichever is not smaller than `rect`, and scaled
/// down to it: an icon growing along the arc is not rasterised again on
/// every frame, and it is sharp in its slots.
fn icon(painter: &mut Painter, name: &str, rect: Rect) {
    let (side, main) = (slot(1.0).icon, slot(0.0).icon);
    let raster = if rect.w <= side { side } else { main };
    let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
    let square = Rect {
        x: x - raster / 2.0,
        y: y - raster / 2.0,
        w: raster,
        h: raster,
    };
    painter.push_state();
    painter.scale_about(x, y, rect.w / raster);
    painter.icon(&IconKey::Theme(name.to_owned()), square, None);
    painter.pop_state();
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_shell::melibea::Window;
    use celestina_ui::BTN_LEFT;

    use super::carousel::Item;
    use super::geometry::{plate_rect, OPEN_RADIUS};
    use super::*;
    use crate::providers::niri::Window as NiriWindow;

    const SETTLED: Duration = Duration::from_secs(1);

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 0.2
    }

    fn info(id: u32, name: &str, height: u32) -> OutputInfo {
        OutputInfo {
            id: OutputId(id),
            name: name.to_owned(),
            logical_size: (2560, height),
            scale: 1.0,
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

    fn live(ids: &[u64]) -> Bubbles {
        Bubbles {
            windows: ids.iter().map(|&id| window(id, None)).collect(),
            link: Link::Live,
        }
    }

    fn surface(id: u32) -> SurfaceId {
        SurfaceId(100 + id)
    }

    /// Corners on `outputs` (id, name, height), the duty on, given `bubbles`.
    fn corners(outputs: &[(u32, &str, u32)], bubbles: &Bubbles, now: Instant) -> Corners {
        let mut corners = Corners::default();
        for &(id, name, height) in outputs {
            corners.add(&info(id, name, height), surface(id));
        }
        corners.sync(bubbles, true, now, Reduced::Opacity);
        corners
    }

    fn two(bubbles: &Bubbles, now: Instant) -> Corners {
        corners(&[(1, "DP-1", 1440), (2, "HDMI-A-1", 1080)], bubbles, now)
    }

    fn corner<'a>(corners: &'a Corners, name: &str) -> &'a Corner {
        &corners
            .live
            .iter()
            .find(|l| l.name == name)
            .expect("a corner")
            .corner
    }

    fn open_names(corners: &Corners) -> Vec<&str> {
        corners
            .live
            .iter()
            .filter(|l| l.corner.is_open())
            .map(|l| l.name.as_str())
            .collect()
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

    fn model(windows: &[(u64, Option<&str>)]) -> NiriModel {
        NiriModel {
            windows: windows
                .iter()
                .map(|&(id, icon)| NiriWindow {
                    id,
                    icon: icon.map(str::to_owned),
                    ..NiriWindow::default()
                })
                .collect(),
            ..NiriModel::default()
        }
    }

    fn motion(x: f32, y: f32) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    /// Opens `output`'s corner by the pointer through the scale.
    fn open(corners: &mut Corners, output: u32, bubbles: &Bubbles, now: Instant) {
        let (redraw, restore) = corners.input(
            surface(output),
            &motion(2.0, 218.0),
            bubbles,
            now,
            Reduced::Opacity,
        );
        assert!(redraw && restore.is_none());
    }

    /// A left click at (x, y) on `output`'s corner.
    fn click(
        corners: &mut Corners,
        output: u32,
        (x, y): (f32, f32),
        bubbles: &Bubbles,
        now: Instant,
    ) -> Option<(u64, String, Rect)> {
        let s = surface(output);
        let r = Reduced::Opacity;
        corners.input(s, &motion(x, y), bubbles, now, r);
        let press = InputEvent::PointerPress {
            x,
            y,
            button: BTN_LEFT,
            serial: 1,
        };
        corners.input(s, &press, bubbles, now, r);
        let release = InputEvent::PointerRelease {
            x,
            y,
            button: BTN_LEFT,
            serial: 2,
        };
        corners.input(s, &release, bubbles, now, r).1
    }

    fn main_centre() -> (f32, f32) {
        let rect = plate_rect(&slot(0.0));
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
    }

    #[test]
    fn the_spec_is_the_designs() {
        let spec = spec(OutputId(4));
        assert_eq!(spec.namespace, NAMESPACE);
        assert_eq!(NAMESPACE, "celestina-corner");
        assert_eq!(spec.output, OutputId(4));
        assert_eq!(spec.layer, Layer::Top);
        assert_eq!(spec.anchor, Anchoring::BottomLeft);
        assert_eq!(spec.size, (220, 220));
        assert_eq!(spec.exclusive_zone, -1);
        assert_eq!(spec.keyboard, KeyboardInteractivity::None);
    }

    #[test]
    fn a_restore_carries_output_local_coordinates() {
        let t0 = Instant::now();
        let bubbles = live(&[1, 2, 3]);
        let mut corners = corners(&[(1, "DP-1", 1440)], &bubbles, t0);
        open(&mut corners, 1, &bubbles, t0);
        let (id, output, rect) =
            click(&mut corners, 1, main_centre(), &bubbles, t0 + SETTLED).expect("a restore");
        // The last window is the main one on open.
        assert_eq!((id, output.as_str()), (3, "DP-1"));
        assert!(near(rect.x, 64.85) && near(rect.y, 1335.15), "{rect:?}");
        assert!(near(rect.w, 40.0) && near(rect.h, 40.0), "{rect:?}");
    }

    #[test]
    fn a_changed_output_moves_the_restore_anchor() {
        let t0 = Instant::now();
        let bubbles = live(&[1, 2, 3]);
        let mut corners = corners(&[(1, "DP-1", 1440)], &bubbles, t0);
        assert_eq!(corners.output_changed(&info(1, "DP-1", 1440)), None);
        assert_eq!(corners.output_changed(&info(9, "DP-9", 1440)), None);
        assert_eq!(
            corners.output_changed(&info(1, "DP-2", 1080)),
            Some(surface(1))
        );
        open(&mut corners, 1, &bubbles, t0);
        let (_, output, rect) =
            click(&mut corners, 1, main_centre(), &bubbles, t0 + SETTLED).expect("a restore");
        assert_eq!(output, "DP-2");
        assert!(near(rect.y, 975.15), "{rect:?}");
        // A move names the output by its new name.
        let t1 = t0 + SETTLED * 2;
        corners.input(
            surface(1),
            &InputEvent::PointerLeave,
            &bubbles,
            t1,
            Reduced::Opacity,
        );
        assert_eq!(
            corners.moved(&started(9, "DP-2"), None, &bubbles, t1, Reduced::Opacity),
            vec![surface(1)]
        );
    }

    #[test]
    fn a_move_opens_only_the_named_output() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        let draw = corners.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        assert_eq!(draw, vec![surface(1)]);
        assert_eq!(open_names(&corners), vec!["DP-1"]);
        let draw = corners.moved(&changed(9, "HDMI-A-1"), None, &bubbles, t0, r);
        assert_eq!(draw, vec![surface(1), surface(2)]);
        assert_eq!(open_names(&corners), vec!["HDMI-A-1"]);
        // The same event again changes nothing.
        assert!(corners
            .moved(&changed(9, "HDMI-A-1"), None, &bubbles, t0, r)
            .is_empty());
        // Released without a minimize: it closes.
        let ended = MoveEvent::Ended {
            window: 9,
            minimized: false,
        };
        assert_eq!(
            corners.moved(&ended, None, &bubbles, t0, r),
            vec![surface(2)]
        );
        assert!(open_names(&corners).is_empty());
        // A minimize holds only the corner that showed the move.
        corners.moved(&started(9, "HDMI-A-1"), None, &bubbles, t0, r);
        corners.moved(&ended_with(9, true), None, &bubbles, t0, r);
        assert_eq!(open_names(&corners), vec!["HDMI-A-1"]);
    }

    #[test]
    fn an_unknown_output_is_ignored() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        assert!(corners
            .moved(&started(9, "DP-9"), None, &bubbles, t0, r)
            .is_empty());
        assert!(open_names(&corners).is_empty());
        assert_eq!(corners.surfaces(), vec![surface(1), surface(2)]);
        // A Changed on a known output, with no Started, opens as one would.
        assert_eq!(
            corners.moved(&changed(9, "DP-1"), None, &bubbles, t0, r),
            vec![surface(1)]
        );
        let (redraw, restore) = corners.input(SurfaceId(7), &motion(2.0, 218.0), &bubbles, t0, r);
        assert!(!redraw && restore.is_none());
    }

    #[test]
    fn a_removed_output_forgets_its_corner() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(9, "HDMI-A-1"), None, &bubbles, t0, r);
        assert_eq!(corners.remove_output(OutputId(2)), Some(surface(2)));
        assert_eq!(corners.remove_output(OutputId(2)), None);
        assert!(!corners.owns(surface(2)) && corners.owns(surface(1)));
        assert!(!corners.has_output(OutputId(2)) && corners.has_output(OutputId(1)));
        assert_eq!(corners.surfaces(), vec![surface(1)]);
        assert!(corners
            .moved(&changed(9, "HDMI-A-1"), None, &bubbles, t0, r)
            .is_empty());
        assert!(open_names(&corners).is_empty());
        assert_eq!(corners.take_all(), vec![surface(1)]);
        assert!(corners.surfaces().is_empty());
    }

    #[test]
    fn the_duty_off_draws_nothing() {
        let t0 = Instant::now();
        let bubbles = live(&[1, 2]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        let t1 = t0 + SETTLED;
        assert!(
            !corner(&corners, "DP-1").picture(t1).is_empty(),
            "the scale"
        );
        corners.moved(&started(9, "DP-1"), None, &bubbles, t1, r);
        let draw = corners.sync(&bubbles, false, t1, r);
        assert_eq!(draw, vec![surface(1), surface(2)]);
        let t2 = t1 + SETTLED;
        for l in &corners.live {
            assert!(l.corner.picture(t2).is_empty(), "{}", l.name);
            assert!(!l.corner.is_open(), "{}", l.name);
        }
        assert!(corners
            .moved(&started(9, "DP-1"), None, &bubbles, t2, r)
            .is_empty());
        let (redraw, _) = corners.input(surface(1), &motion(2.0, 218.0), &bubbles, t2, r);
        assert!(!redraw);
        assert!(open_names(&corners).is_empty());
        // Nothing changed: nothing to draw.
        assert!(corners.sync(&bubbles, false, t2, r).is_empty());
    }

    #[test]
    fn a_link_that_is_not_live_ends_the_drag() {
        let t0 = Instant::now();
        let bubbles = live(&[]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        assert_eq!(open_names(&corners), vec!["DP-1"]);
        let lost = Bubbles {
            windows: Vec::new(),
            link: Link::Unavailable,
        };
        assert_eq!(corners.sync(&lost, true, t0, r), vec![surface(1)]);
        assert!(open_names(&corners).is_empty());
        assert!(corners
            .moved(&changed(9, "DP-1"), None, &lost, t0, r)
            .is_empty());
    }

    #[test]
    fn the_ghost_takes_its_icon_from_the_model() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        let niri = model(&[(7, Some("kitty")), (8, Some("/opt/app/icon.png"))]);
        corners.moved(&started(7, "DP-1"), Some(&niri), &bubbles, t0, r);
        let face = corner(&corners, "DP-1").face(Item::Ghost(7), &bubbles.windows);
        assert_eq!(face, Face::Icon("kitty".to_owned()));
        // A window the model does not hold, and an icon that is a path.
        for id in [6, 8] {
            corners.moved(&started(id, "DP-1"), Some(&niri), &bubbles, t0, r);
            let face = corner(&corners, "DP-1").face(Item::Ghost(id), &bubbles.windows);
            assert_eq!(face, Face::Initial("?".to_owned()), "window {id}");
        }
    }

    #[test]
    fn a_later_model_gives_the_ghost_its_icon() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(7, "DP-1"), None, &bubbles, t0, r);
        let face = || corner(&corners, "DP-1").face(Item::Ghost(7), &bubbles.windows);
        assert_eq!(face(), Face::Initial("?".to_owned()));
        // A model that does not know the icon yet draws nothing.
        assert!(corners
            .model_changed(&model(&[(7, None)]), &bubbles, t0, r)
            .is_empty());
        let draw = corners.model_changed(&model(&[(7, Some("kitty"))]), &bubbles, t0, r);
        assert_eq!(draw, vec![surface(1)]);
        let face = corner(&corners, "DP-1").face(Item::Ghost(7), &bubbles.windows);
        assert_eq!(face, Face::Icon("kitty".to_owned()));
        // Known once: the next models draw nothing, and a Changed without
        // the model keeps the icon.
        assert!(corners
            .model_changed(&model(&[(7, Some("other"))]), &bubbles, t0, r)
            .is_empty());
        corners.moved(&changed(7, "DP-1"), None, &bubbles, t0, r);
        let face = corner(&corners, "DP-1").face(Item::Ghost(7), &bubbles.windows);
        assert_eq!(face, Face::Icon("kitty".to_owned()));
        // With no move, a model draws nothing.
        corners.moved(&MoveEvent::Lost, None, &bubbles, t0, r);
        assert!(corners
            .model_changed(&model(&[(7, Some("kitty"))]), &bubbles, t0, r)
            .is_empty());
    }

    #[test]
    fn lost_clears_every_drag() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(9, "HDMI-A-1"), None, &bubbles, t0, r);
        assert_eq!(
            corners.moved(&MoveEvent::Lost, None, &bubbles, t0, r),
            vec![surface(2)]
        );
        assert!(open_names(&corners).is_empty());
        assert!(corners
            .moved(&MoveEvent::Lost, None, &bubbles, t0, r)
            .is_empty());
        // An Ended without a Started leaves nothing either.
        let ended = MoveEvent::Ended {
            window: 9,
            minimized: false,
        };
        assert!(corners.moved(&ended, None, &bubbles, t0, r).is_empty());
    }

    fn ended_with(window: u64, minimized: bool) -> MoveEvent {
        MoveEvent::Ended { window, minimized }
    }

    /// A point of the open radial inside 176, away from every plate.
    const INSIDE: (f32, f32) = (20.0, 200.0);

    #[test]
    fn a_drop_in_the_outer_ring_holds_the_radial_open() {
        // Scenario A: released 176–200 px from C, the pointer outside the
        // input region: no pointer event ever reaches the corner.
        let t0 = Instant::now();
        let bubbles = live(&[1, 2]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        corners.moved(&changed(9, "DP-1"), None, &bubbles, t0, r);
        assert!(!corners
            .moved(&ended_with(9, true), None, &bubbles, t0, r)
            .is_empty());
        assert_eq!(open_names(&corners), vec!["DP-1"]);
        // Melibea lists the dropped window: still open.
        let listed = live(&[1, 2, 9]);
        corners.sync(&listed, true, t0 + Duration::from_millis(100), r);
        assert_eq!(open_names(&corners), vec!["DP-1"]);
    }

    #[test]
    fn a_drop_with_the_pointer_inside_stays_open_in_either_order() {
        // Scenario B: the pointer's enter reaches the loop before niri's
        // `Ended`, or after it.
        let t0 = Instant::now();
        let r = Reduced::Opacity;
        let bubbles = live(&[1, 2]);
        let at = |c: &mut Corners| {
            c.input(surface(1), &motion(INSIDE.0, INSIDE.1), &bubbles, t0, r);
        };
        let mut enter_first = two(&bubbles, t0);
        enter_first.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        at(&mut enter_first);
        enter_first.moved(&ended_with(9, true), None, &bubbles, t0, r);
        assert_eq!(open_names(&enter_first), vec!["DP-1"]);
        let mut ended_first = two(&bubbles, t0);
        ended_first.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        ended_first.moved(&ended_with(9, true), None, &bubbles, t0, r);
        at(&mut ended_first);
        assert_eq!(open_names(&ended_first), vec!["DP-1"]);
    }

    #[test]
    fn a_cancelled_move_over_an_empty_corner_closes() {
        // Scenario C: no minimized window, a release that does not minimize
        // with a pointer sample inside 176.
        let t0 = Instant::now();
        let r = Reduced::Opacity;
        let bubbles = live(&[]);
        let mut corners = two(&bubbles, t0);
        corners.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        corners.input(surface(1), &motion(INSIDE.0, INSIDE.1), &bubbles, t0, r);
        corners.moved(&ended_with(9, false), None, &bubbles, t0, r);
        assert!(open_names(&corners).is_empty());
        assert!(corner(&corners, "DP-1").picture(t0 + SETTLED).is_empty());
    }

    #[test]
    fn a_move_onto_an_output_without_a_corner_closes_the_radial() {
        let t0 = Instant::now();
        let bubbles = live(&[1]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        corners.moved(&started(9, "DP-1"), None, &bubbles, t0, r);
        assert_eq!(open_names(&corners), vec!["DP-1"]);
        // The pointer crosses to an output with no corner: no corner shows
        // the move.
        assert_eq!(
            corners.moved(&changed(9, "DP-9"), None, &bubbles, t0, r),
            vec![surface(1)]
        );
        assert!(open_names(&corners).is_empty());
        // Back on a known output, it opens there again.
        corners.moved(&changed(9, "HDMI-A-1"), None, &bubbles, t0, r);
        assert_eq!(open_names(&corners), vec!["HDMI-A-1"]);
        // The output under the move goes away: the move is forgotten.
        corners.remove_output(OutputId(2));
        assert!(corners.moving.is_none());
    }

    #[test]
    fn an_open_corner_redraws_when_a_shown_face_changes() {
        let t0 = Instant::now();
        let bubbles = live(&[1, 2]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        open(&mut corners, 1, &bubbles, t0);
        let t1 = t0 + SETTLED;
        let mut retitled = bubbles.clone();
        retitled.windows[1].title = Some("bash".to_owned());
        // Only the open corner shows plates: the closed one draws the scale.
        assert_eq!(corners.sync(&retitled, true, t1, r), vec![surface(1)]);
        let mut iconed = retitled.clone();
        iconed.windows[0].icon_name = Some("kitty".to_owned());
        assert_eq!(corners.sync(&iconed, true, t1, r), vec![surface(1)]);
        assert!(corners.sync(&iconed, true, t1, r).is_empty());
    }

    #[test]
    fn regions_follow_the_picture() {
        let t0 = Instant::now();
        let none = live(&[]);
        let mut corners = corners(&[(1, "DP-1", 1440)], &none, t0);
        let due = |corners: &mut Corners, now: Instant| {
            let live = &mut corners.live[0];
            let picture = live.corner.picture(now);
            live.due_regions(&picture)
        };
        // The first configure sends the empty regions, once.
        assert_eq!(due(&mut corners, t0), Some(Regions::default()));
        assert_eq!(due(&mut corners, t0), None);

        let bubbles = live(&[1, 2]);
        corners.sync(&bubbles, true, t0, Reduced::Opacity);
        let scale = regions(&concave_scale(REST));
        let rest = Regions {
            blur: scale.clone(),
            input: scale,
        };
        assert_eq!(due(&mut corners, t0 + SETTLED), Some(rest));
        assert_eq!(due(&mut corners, t0 + SETTLED), None);

        let t1 = t0 + SETTLED;
        open(&mut corners, 1, &bubbles, t1);
        let open = Regions {
            blur: regions(&quarter_disc(OPEN_RADIUS)),
            input: regions(&quarter_disc(CLOSE_RADIUS)),
        };
        assert_eq!(due(&mut corners, t1 + SETTLED), Some(open));
        assert_eq!(due(&mut corners, t1 + SETTLED), None);
    }

    #[test]
    fn nothing_moves_at_rest() {
        let t0 = Instant::now();
        let bubbles = live(&[1, 2]);
        let mut corners = two(&bubbles, t0);
        let r = Reduced::Opacity;
        let t1 = t0 + SETTLED;
        // The same projection, the same duty, a new reduced motion: nothing
        // shown changes.
        assert!(corners.sync(&bubbles, true, t1, r).is_empty());
        assert!(corners
            .sync(&bubbles, true, t1, Reduced::Spatial)
            .is_empty());
        for l in &corners.live {
            assert!(!l.corner.is_animating(t1), "{}", l.name);
        }
        assert!(corners.with_plates(t1).is_empty());
        open(&mut corners, 1, &bubbles, t1);
        assert_eq!(corners.with_plates(t1 + SETTLED), vec![surface(1)]);
    }

    #[test]
    fn a_hover_mixes_the_fill_towards_the_hover_colour() {
        let (fill, hover) = (Color(255, 255, 255, 0.1), Color(255, 255, 255, 0.16));
        assert_eq!(mix(fill, hover, 0.0), fill);
        assert_eq!(mix(fill, hover, 1.0), hover);
        let half = mix(fill, hover, 0.5);
        assert!((half.3 - 0.13).abs() < 1e-6, "{half:?}");
        assert_eq!(mix(fill, hover, f32::NAN), fill);
        assert_eq!(
            mix(Color(0, 10, 20, 1.0), Color(10, 20, 40, 1.0), 2.0).2,
            40
        );
    }

    #[test]
    fn a_plate_fill_is_its_role() {
        let theme = Theme::dark();
        let colours = Colours::of(&theme);
        assert_eq!(
            colours.plate(PlateFill::Rest),
            theme.color(Role::ControlFill)
        );
        assert_eq!(
            colours.plate(PlateFill::Pressed),
            theme.color(Role::ControlPressed)
        );
        assert_eq!(
            colours.plate(PlateFill::Hover(1.0)),
            theme.color(Role::ControlHover)
        );
    }
}
