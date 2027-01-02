//! The floating video window (`documentPictureInPicture`): its place, its size, the drags that move and stretch it, and the controls Berilo draws over the page's picture (6.13). State and view.

use std::time::Duration;

use berilo_bridge::FloatAct;
use berilo_copy as copy;
use berilo_engine::{bridge::FloatState, seam::ViewId, ViewSize};
use celestina_app::{
    controls::{button, spinner_of, ButtonKind, ImageHandle},
    Anchoring, CursorShape, Glide, LayerDrawn, LayerId, LayerOutput, LayerPlace, LayerSpec, Margin,
    ViewCx,
};
use celestina_paint::{Rect, Role, TextStyle, Weight};
use celestina_ui::{
    view, ButtonMask, Key, PointerButton, PointerEvent, PointerPhase, PointerSpec, UiEvent, View,
};

use crate::kit::{centred, glyph, spread, text_style};

/// The window's first size, its largest and its smallest (3.6); its shape
/// stays.
pub const SIZE: (f32, f32) = (480.0, 270.0);
pub const MAX_WIDTH: f32 = 960.0;
const MIN_WIDTH: f32 = 320.0;
const SHAPE: f32 = SIZE.0 / SIZE.1;
/// From the screen's right and bottom edges, at first.
const GAP: f32 = 16.0;
/// Frames a new place may take to come into force before a drag goes on
/// without it: a compositor may give another size than the one asked.
const PATIENCE: u8 = 4;
/// The approved preview's measures.
const FADE: Duration = Duration::from_millis(120);
const EDGE: f32 = 8.0;
const SMALL: f32 = 32.0;
const SKIP: f32 = 36.0;
const PLAY: f32 = 48.0;
const MUTE: f32 = 28.0;
const BETWEEN: f32 = 20.0;
const LINE: f32 = 4.0;
/// The corners that stretch it, and the mark in the lower right one.
const CORNER: f32 = 16.0;
const GRIP: f32 = 10.0;
const GRIP_IN: f32 = 4.0;
const GRIP_LINE: f32 = 2.0;
/// The time's room, for the longest one.
const TIME: f32 = 104.0;
const SPINNER: f32 = 40.0;
const HELD_GAP: f32 = 12.0;
const HELD_ICON: f32 = 28.0;

fn k_area() -> Key {
    Key::named("float-area")
}
pub fn k_back() -> Key {
    Key::named("float-back")
}
pub fn k_close() -> Key {
    Key::named("float-close")
}
pub fn k_play() -> Key {
    Key::named("float-play")
}
pub fn k_skip_back() -> Key {
    Key::named("float-skip-back")
}
pub fn k_skip_forward() -> Key {
    Key::named("float-skip-forward")
}
pub fn k_mute() -> Key {
    Key::named("float-mute")
}

/// Brings back the page that is itself in the window.
pub fn k_bring() -> Key {
    Key::named("float-bring")
}

/// Everything of the window the pointer can be over.
fn keys() -> [Key; 7] {
    [
        k_area(),
        k_back(),
        k_close(),
        k_play(),
        k_skip_back(),
        k_skip_forward(),
        k_mute(),
    ]
}

/// What a click or a drag on the window asks of Berilo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Back to the tab, and the window goes.
    Return,
    Close,
    Video(FloatAct),
    /// Draw it again.
    Draw,
}

/// Where it is: from the screen's right and bottom edges, and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    right: f32,
    bottom: f32,
    w: f32,
}

impl Place {
    fn h(self) -> f32 {
        (self.w / SHAPE).round()
    }

    /// A point of the window, from the screen's lower right corner.
    fn on_screen(self, (x, y): (f32, f32)) -> (f32, f32) {
        (x - self.right - self.w, y - self.bottom - self.h())
    }

    /// Whole on a screen of that size.
    fn inside(self, screen: (f32, f32)) -> Self {
        let fits = (screen.1 * SHAPE).min(screen.0).min(MAX_WIDTH);
        let w = self.w.clamp(MIN_WIDTH.min(fits), fits).round();
        let sized = Self { w, ..self };
        Self {
            right: self.right.clamp(0.0, (screen.0 - w).max(0.0)).round(),
            bottom: self
                .bottom
                .clamp(0.0, (screen.1 - sized.h()).max(0.0))
                .round(),
            w,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hold {
    Body,
    TopLeft,
    BottomRight,
}

/// A press still held: what it took, where, and the window's place then.
#[derive(Clone, Copy, Debug)]
struct Drag {
    hold: Hold,
    from: (f32, f32),
    was: Place,
}

/// How far a new place is from being where the window is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The pointer's positions count from `place`.
    Settled,
    /// The next frame asks for it.
    Asked,
    /// Asked, this many frames ago.
    Sent(u8),
}

pub struct Float {
    pub view: ViewId,
    /// The page the video is of.
    pub opener: ViewId,
    pub layer: LayerId,
    /// The name of the page's site, as Berilo read it.
    site: String,
    place: Place,
    step: Step,
    drag: Option<Drag>,
    screen: Option<(f32, f32)>,
    /// The size the page was last told.
    page: Option<ViewSize>,
    state: Option<FloatState>,
    /// Seconds each skip button jumps.
    skips: (u8, u8),
}

fn minutes(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

impl Float {
    const FIRST: Place = Place {
        right: GAP,
        bottom: GAP,
        w: SIZE.0,
    };

    /// The layer a floating window opens as.
    pub fn layer() -> LayerSpec {
        let place = Self::layer_place(Self::FIRST);
        LayerSpec {
            output: LayerOutput::Focused,
            anchors: Anchoring::BottomRight,
            margins: place.margins,
            size: place.size,
            blur: false,
        }
    }

    pub fn new(
        (view, opener): (ViewId, ViewId),
        layer: LayerId,
        site: String,
        skips: (u8, u8),
    ) -> Self {
        Self {
            view,
            opener,
            layer,
            site,
            place: Self::FIRST,
            step: Step::Settled,
            drag: None,
            screen: None,
            page: None,
            state: None,
            skips,
        }
    }

    fn layer_place(place: Place) -> LayerPlace {
        LayerPlace {
            margins: Margin {
                top: 0,
                left: 0,
                right: place.right as i32,
                bottom: place.bottom as i32,
            },
            size: (place.w as u32, place.h() as u32),
        }
    }

    /// Whether the window shows the tab's own view, filled by the video of an
    /// inner frame, and not a window the page opened.
    pub fn fills(&self) -> bool {
        self.view == self.opener
    }

    /// The page says what its video does; whether the controls change.
    pub fn told(&mut self, state: FloatState) -> bool {
        self.state.replace(state) != Some(state)
    }

    /// The size the page takes in this frame, when it is another.
    pub fn page(&mut self, drawn: LayerDrawn) -> Option<ViewSize> {
        let size = ViewSize {
            width: drawn.size.0.max(1.0).round() as u32,
            height: drawn.size.1.max(1.0).round() as u32,
            scale: drawn.scale,
        };
        (self.page.replace(size) != Some(size)).then_some(size)
    }

    /// A frame of the window begins: the place it asks for, if it is new.
    pub fn frame(&mut self, drawn: LayerDrawn) -> Option<LayerPlace> {
        self.screen = drawn.screen.map(|(w, h)| (w as f32, h as f32));
        match self.step {
            Step::Settled => None,
            Step::Asked => {
                self.step = Step::Sent(0);
                Some(Self::layer_place(self.place))
            }
            Step::Sent(n) => {
                let there = drawn.size == (self.place.w, self.place.h());
                self.step = if there || n + 1 >= PATIENCE {
                    Step::Settled
                } else {
                    Step::Sent(n + 1)
                };
                None
            }
        }
    }

    /// What `ev` on the window asks; `None` when it is not of the window.
    pub fn event(&mut self, ev: &UiEvent) -> Option<Act> {
        match ev {
            UiEvent::Click(key) => self.clicked(*key),
            UiEvent::HoverChanged(key, _) => keys().contains(key).then_some(Act::Draw),
            UiEvent::Pointer(key, ev) if *key == k_area() => {
                self.pointer(ev);
                Some(Act::Draw)
            }
            _ => None,
        }
    }

    fn clicked(&self, key: Key) -> Option<Act> {
        let (back, forward) = self.skips;
        Some(match key {
            k if k == k_back() => Act::Return,
            k if k == k_close() => Act::Close,
            k if k == k_play() => Act::Video(FloatAct::Play),
            k if k == k_mute() => Act::Video(FloatAct::Mute),
            k if k == k_skip_back() => Act::Video(FloatAct::Skip(-i32::from(back))),
            k if k == k_skip_forward() => Act::Video(FloatAct::Skip(i32::from(forward))),
            _ => return None,
        })
    }

    fn pointer(&mut self, ev: &PointerEvent) {
        match ev.phase {
            PointerPhase::Press if ev.button == Some(PointerButton::Left) => {
                let (w, h) = (self.place.w, self.place.h());
                let hold = if ev.pos.0 < CORNER && ev.pos.1 < CORNER {
                    Hold::TopLeft
                } else if ev.pos.0 >= w - CORNER && ev.pos.1 >= h - CORNER {
                    Hold::BottomRight
                } else {
                    Hold::Body
                };
                self.drag = (self.step == Step::Settled).then(|| Drag {
                    hold,
                    from: self.place.on_screen(ev.pos),
                    was: self.place,
                });
            }
            PointerPhase::Drag | PointerPhase::Release => {
                self.dragged(ev.pos);
                if ev.phase == PointerPhase::Release {
                    self.drag = None;
                }
            }
            PointerPhase::Cancel => {
                if let Some(drag) = self.drag.take() {
                    self.go(drag.was);
                }
            }
            _ => {}
        }
    }

    /// The pointer moved to `pos` with the press held. Ignored while a place
    /// is on its way: nobody knows yet which corner `pos` counts from. With
    /// no screen to keep to, it stays where it is.
    fn dragged(&mut self, pos: (f32, f32)) {
        let (Some(drag), Some(screen)) = (self.drag, self.screen) else {
            return;
        };
        if self.step != Step::Settled {
            return;
        }
        let at = self.place.on_screen(pos);
        let (dx, dy) = (at.0 - drag.from.0, at.1 - drag.from.1);
        let was = drag.was;
        // The side the pointer went farther along leads, in the shape.
        let wider = |dx: f32, dy: f32| {
            let by_height = dy * SHAPE;
            if dx.abs() > by_height.abs() {
                dx
            } else {
                by_height
            }
        };
        let place = match drag.hold {
            Hold::Body => Place {
                right: was.right - dx,
                bottom: was.bottom - dy,
                w: was.w,
            },
            // The lower right corner stays.
            Hold::TopLeft => {
                let room = (screen.0 - was.right).min((screen.1 - was.bottom) * SHAPE);
                let w = was.w + wider(-dx, -dy);
                Place {
                    w: w.min(room),
                    ..was
                }
            }
            // The upper left one does.
            Hold::BottomRight => {
                let room = was.right.min(was.bottom * SHAPE);
                let by = wider(dx, dy)
                    .min(room)
                    .clamp(MIN_WIDTH - was.w, MAX_WIDTH - was.w);
                let sized = Place {
                    w: (was.w + by).round(),
                    ..was
                };
                Place {
                    right: was.right + was.w - sized.w,
                    bottom: was.bottom + was.h() - sized.h(),
                    w: sized.w,
                }
            }
        };
        self.go(place.inside(screen));
    }

    fn go(&mut self, place: Place) {
        if self.place != place {
            self.place = place;
            self.step = Step::Asked;
        }
    }

    /// The window: the page's `picture`, and the controls while the pointer is over
    /// it or the video is paused. Without a picture, the ways out stay on show.
    pub fn view(&self, picture: Option<&ImageHandle>, cx: &ViewCx<'_>) -> View {
        let (w, h) = cx.size;
        let radius = cx.theme.radius_md;
        let corner = |x: f32, y: f32| Rect {
            x,
            y,
            w: CORNER,
            h: CORNER,
        };
        let area = PointerSpec {
            cursor: CursorShape::Grab,
            cursor_regions: vec![
                (corner(0.0, 0.0), CursorShape::EwResize),
                (corner(w - CORNER, h - CORNER), CursorShape::EwResize),
            ],
            drag_cursor: Some(CursorShape::Grabbing),
            ..PointerSpec::default()
        };
        let mut root = view::col(Key::named("float"))
            .size(w, h)
            .radius(radius)
            .fill(Role::Canvas)
            .clip();
        if let Some(image) = picture {
            let key = Key::named("float-picture");
            let shown = view::picture(key, image.id, image.size, radius);
            root = root.child(shown.size(w, h).absolute(0.0, 0.0));
        }
        root = root.child(
            view::pointer_area(k_area(), area)
                .size(w, h)
                .absolute(0.0, 0.0),
        );
        let over = keys().into_iter().any(|key| cx.lit(key).hovered);
        let paused = self.state.is_some_and(|s| s.paused);
        let waits = picture.is_none();
        let up = f32::from(u8::from(over || paused || waits));
        let at = cx.glide(Key::named("float-fade"), 0, up, Glide::standard(FADE));
        if waits {
            let spin = spinner_of(Key::named("float-wait"), SPINNER, Role::MediaScrimInk, cx);
            root = self
                .ways_out(root, (w, h), at, cx)
                .child(spin.absolute((w - SPINNER) / 2.0, (h - SPINNER) / 2.0));
        } else if at > 0.0 {
            root = self.controls(root, (w, h), at, cx);
        }
        let rim = view::col(Key::named("float-rim"))
            .size(w, h)
            .absolute(0.0, 0.0)
            .radius(radius)
            .stroke(Role::HairlineFloating);
        root.child(rim)
    }

    /// The veil, the site's name and what never depends on the page: back,
    /// close, move and stretch.
    fn ways_out(&self, root: View, (w, h): (f32, f32), at: f32, cx: &ViewCx<'_>) -> View {
        // A veil and what is on it, each its own child of the window: the
        // area under them still gets what no button takes.
        let veil = view::col(Key::named("float-veil"))
            .size(w, h)
            .absolute(0.0, 0.0)
            .radius(cx.theme.radius_md)
            .fill(Role::Scrim)
            .opacity_now(at);
        let line = cx.theme.type_scale.caption * 1.5;
        let name = over_video("float-site", &self.site, Weight::Semibold, at, cx)
            .elide()
            .width((w - 2.0 * (EDGE + SMALL + EDGE)).max(0.0))
            .absolute(EDGE + SMALL + EDGE, EDGE + (SMALL - line) / 2.0);
        root.child(veil)
            .child(name)
            .child(
                disc(
                    k_back(),
                    "external-link",
                    copy::FLOAT_RETURN.to_owned(),
                    SMALL,
                    at,
                )
                .absolute(EDGE, EDGE),
            )
            .child(
                disc(k_close(), "x", copy::FLOAT_CLOSE.to_owned(), SMALL, at)
                    .absolute(w - EDGE - SMALL, EDGE),
            )
            .child(grip((w, h), at))
    }

    fn controls(&self, root: View, (w, h): (f32, f32), at: f32, cx: &ViewCx<'_>) -> View {
        let root = self.ways_out(root, (w, h), at, cx);
        // Without a word from the page there is nothing to command.
        let Some(state) = self.state else {
            return root;
        };
        let line = cx.theme.type_scale.caption * 1.5;
        let (middle, play) = (h / 2.0, (w - PLAY) / 2.0);
        let (icon, says) = if state.paused {
            ("media-play-fill", copy::FLOAT_PLAY)
        } else {
            ("media-pause-fill", copy::FLOAT_PAUSE)
        };
        let (sound, hush) = if state.muted {
            ("media-volume-muted", copy::FLOAT_UNMUTE)
        } else {
            ("media-volume", copy::FLOAT_MUTE)
        };
        let floor = h - EDGE - MUTE;
        let from = EDGE + MUTE + EDGE;
        let track = (w - from - EDGE - TIME - BETWEEN).max(0.0);
        let mut time = minutes(state.at);
        let mut root = root
            .child(
                disc(
                    k_skip_back(),
                    "media-skip-back-fill",
                    copy::float_skip(false, self.skips.0),
                    SKIP,
                    at,
                )
                .absolute(play - BETWEEN - SKIP, middle - SKIP / 2.0),
            )
            .child(
                disc(k_play(), icon, says.to_owned(), PLAY, at).absolute(play, middle - PLAY / 2.0),
            )
            .child(
                disc(
                    k_skip_forward(),
                    "media-skip-forward-fill",
                    copy::float_skip(true, self.skips.1),
                    SKIP,
                    at,
                )
                .absolute(play + PLAY + BETWEEN, middle - SKIP / 2.0),
            )
            .child(disc(k_mute(), sound, hush.to_owned(), MUTE, at).absolute(EDGE, floor));
        if state.length > 0 {
            time = copy::float_time(&time, &minutes(state.length));
            let done = (state.at as f32 / state.length as f32).min(1.0) * track;
            let y = floor + (MUTE - LINE) / 2.0;
            for (key, width, role) in [
                ("float-track", track, Role::MediaProgressTrack),
                ("float-done", done, Role::Accent),
            ] {
                let bar = view::row(Key::named(key)).size(width, LINE);
                root = root.child(
                    bar.radius(LINE / 2.0)
                        .fill(role)
                        .opacity_now(at)
                        .absolute(from, y),
                );
            }
        }
        root.child(
            over_video("float-time", &time, Weight::Regular, at, cx)
                .width(TIME)
                .absolute(w - BETWEEN - TIME, floor + (MUTE - line) / 2.0),
        )
    }
}

/// A caption over the veil.
fn over_video(key: &'static str, words: &str, weight: Weight, at: f32, cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.caption,
        weight,
        tabular: true,
        role: Role::MediaScrimInk,
    };
    view::text(Key::named(key), words, style).opacity_now(at)
}

/// What stands in the page area while the page itself is in the window; no
/// pointer reaches the page under it.
pub fn held(cx: &ViewCx<'_>) -> View {
    let words = text_style(cx.theme.type_scale.body, Weight::Semibold, Role::TextHi);
    let catcher = PointerSpec {
        buttons: ButtonMask::NONE,
        ..PointerSpec::default()
    };
    let mut held = centred(view::col(Key::named("float-held")))
        .gap(HELD_GAP)
        .fill(Role::Canvas)
        .child(spread(view::pointer_area(
            Key::named("float-held-catcher"),
            catcher,
        )))
        .child(glyph(
            Key::named("float-held-icon"),
            "picture-in-picture-2",
            HELD_ICON,
            Role::TextHi,
        ))
        .child(view::text(
            Key::named("float-held-text"),
            copy::FLOAT_HELD,
            words,
        ))
        .child(button(
            k_bring(),
            copy::FLOAT_BRING_HERE,
            ButtonKind::Main,
            true,
            cx,
        ));
    held.style.justify_content = taffy::JustifyContent::CENTER;
    spread(held)
}

/// A round button over the picture.
fn disc(key: Key, icon: &'static str, says: String, side: f32, at: f32) -> View {
    let glyph = side / 2.0;
    let mut disc = view::row(key)
        .size(side, side)
        .radius(side / 2.0)
        .fill(Role::Scrim)
        .interactive()
        .label(says)
        .opacity_now(at)
        .child(view::icon(Key::named("icon"), icon, glyph).tint(Role::MediaScrimInk));
    disc.style.align_items = taffy::AlignItems::CENTER;
    disc.style.justify_content = taffy::JustifyContent::CENTER;
    disc
}

/// The mark of the corner that stretches the window.
fn grip((w, h): (f32, f32), at: f32) -> View {
    let mut mark = view::col(Key::named("float-grip"))
        .size(GRIP, GRIP)
        .absolute(w - GRIP - GRIP_IN, h - GRIP - GRIP_IN)
        .opacity_now(at);
    for (key, x, y, w, h) in [
        ("float-grip-right", GRIP - GRIP_LINE, 0.0, GRIP_LINE, GRIP),
        ("float-grip-bottom", 0.0, GRIP - GRIP_LINE, GRIP, GRIP_LINE),
    ] {
        let side = view::row(Key::named(key)).size(w, h).absolute(x, y);
        mark = mark.child(side.radius(GRIP_LINE / 2.0).fill(Role::MediaScrimInk));
    }
    mark
}

#[cfg(test)]
mod tests;
