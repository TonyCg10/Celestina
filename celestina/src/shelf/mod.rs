//! The windows kept minimized in the Island (CEL-D-049): one still picture of
//! each, and the thumbnails its stack opens ([`scrim`]).
//!
//! [`Kept`] is pure of the compositor: the app hands it the news and carries
//! out the [`Outcome`]. Nothing here logs or prints a title or a pixel.
#![forbid(unsafe_code)]

pub mod pictures;
pub mod scrim;
pub mod shadow;

use std::{fmt, time::Instant};

use celestina_paint::{Painter, PixmapId, Theme};
use celestina_settings::island::IslandSettings;
use celestina_ui::Motion;
use celestina_wayland::{FrameCx, InputEvent, OutputId, SurfaceId};

use self::{
    pictures::Pictures,
    scrim::{Act, Place, Scrim, Tile},
    shadow::Shadows,
};
use crate::{
    bubbles::{Bubbles, Link},
    capture::windows::{ShelfReply, ShelfWish},
    providers::tile_sizes::TileSizes,
};

/// What the app's news comes with.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub bubbles: &'a Bubbles,
    pub sizes: &'a TileSizes,
    pub settings: &'a IslandSettings,
    pub theme: &'a Theme,
    /// The highest scale among the outputs.
    pub scale: f64,
    /// The session is locked: no picture is asked and nothing opens.
    pub locked: bool,
    pub now: Instant,
    pub reduced: bool,
}

impl Cx<'_> {
    fn thumb(&self) -> (u32, u32) {
        (self.settings.windows_thumb_w, self.settings.windows_thumb_h)
    }
}

/// What the app must do after a call.
#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// The pictures to ask the capture worker for.
    pub wishes: Vec<ShelfWish>,
    /// The textures to release, outside a frame.
    pub freed: Vec<PixmapId>,
    /// When to call [`Kept::settle`] again.
    pub due: Option<Instant>,
    /// The pictures went with their asks: the capture link drops their
    /// generation, before the wishes are asked.
    pub drop_generation: bool,
    /// The surface to draw again.
    pub redraw: Option<SurfaceId>,
    /// The thumbnails have nothing to show any more.
    pub close: bool,
}

/// The kept windows' pictures, and their thumbnails while they are open.
#[derive(Default)]
pub struct Kept {
    /// Newest first; empty while the duty is off or the link is not live.
    ids: Vec<u64>,
    /// The thumbnail's box the pictures were asked for.
    thumb: (u32, u32),
    pictures: Pictures,
    shadows: Shadows,
    open: Option<Scrim>,
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("windows", &self.ids.len())
            .field("pictures", &self.pictures.len())
            .field("open", &self.open.as_ref().map(|open| open.output))
            .finish_non_exhaustive()
    }
}

impl Kept {
    /// The list, the duty `on`, the settings or the look changed.
    pub fn sync(&mut self, on: bool, cx: &Cx<'_>) -> Outcome {
        let mut out = Outcome::default();
        self.ids.clear();
        if on && cx.bubbles.link == Link::Live {
            // Melibea lists the oldest first.
            self.ids
                .extend(cx.bubbles.windows.iter().rev().map(|w| w.id));
        } else {
            self.forget(&mut out);
        }
        if self.thumb != cx.thumb() {
            self.thumb = cx.thumb();
            self.forget(&mut out);
        }
        self.ask(cx, &mut out);
        if let Some(open) = &mut self.open {
            open.set_look(cx.theme, cx.reduced);
            out.redraw = Some(open.surface);
            out.close = self.ids.is_empty() || cx.locked;
        }
        self.finish(cx.now, out)
    }

    /// Asks for the pictures of the listed windows that have none.
    fn ask(&mut self, cx: &Cx<'_>, out: &mut Outcome) {
        if cx.locked {
            return;
        }
        let fade = Motion::Exit.duration(&cx.theme.motion);
        let within = pictures::within(cx.thumb(), cx.scale);
        let style = pictures::bake_style(cx.theme, cx.scale);
        let asked = self.pictures.sync(&self.ids, cx.now, fade);
        out.wishes.extend(asked.into_iter().map(|window| ShelfWish {
            window,
            within,
            style,
        }));
    }

    fn forget(&mut self, out: &mut Outcome) {
        out.drop_generation |= !self.pictures.is_empty();
        out.freed.extend(self.pictures.clear());
        out.freed.extend(self.shadows.clear());
    }

    fn finish(&mut self, now: Instant, mut out: Outcome) -> Outcome {
        let settled = self.pictures.settle(now);
        out.freed.extend(settled.freed);
        out.freed.extend(self.shadows.take_retired());
        out.due = settled.due;
        out
    }

    /// Frees what has faded and asks again for a window a click did not
    /// restore.
    pub fn settle(&mut self, cx: &Cx<'_>) -> Outcome {
        let mut out = self.finish(cx.now, Outcome::default());
        self.ask(cx, &mut out);
        out
    }

    /// A picture came.
    pub fn shot(&mut self, reply: ShelfReply, now: Instant) -> Outcome {
        let mut out = Outcome::default();
        if self.pictures.take(reply) {
            out.redraw = self.open.as_ref().map(|open| open.surface);
        }
        self.finish(now, out)
    }

    /// The session locks: no picture of a window stays, nor its thumbnail.
    pub fn locked(&mut self) -> Outcome {
        let mut out = Outcome {
            drop_generation: true,
            close: self.open.is_some(),
            ..Outcome::default()
        };
        self.forget(&mut out);
        out
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.ids.len()
    }

    /// The thumbnails open on `surface`, over `catcher`.
    pub fn open(
        &mut self,
        output: (OutputId, String),
        surface: SurfaceId,
        catcher: SurfaceId,
        place: Place,
        cx: &Cx<'_>,
    ) {
        self.open = Some(Scrim::new(
            output, surface, catcher, place, cx.theme, cx.reduced,
        ));
    }

    /// The thumbnails close: the surfaces to destroy.
    pub fn close(&mut self) -> Option<Scrim> {
        self.open.take()
    }

    #[must_use]
    pub fn scrim(&self) -> Option<&Scrim> {
        self.open.as_ref()
    }

    /// Whether the thumbnails are open on `output`: only there does the stack
    /// close them, on another it brings them over.
    #[must_use]
    pub fn open_on(&self, output: OutputId) -> bool {
        self.open.as_ref().is_some_and(|open| open.output == output)
    }

    /// Where the thumbnails go now; the surface to draw when that changed.
    pub fn follow(&mut self, output: OutputId, place: Place) -> Option<SurfaceId> {
        let open = self.open.as_mut().filter(|open| open.output == output)?;
        (open.place != place).then(|| {
            open.place = place;
            open.surface
        })
    }

    /// Draws the thumbnails.
    pub fn frame(&mut self, frame: &mut FrameCx<'_>, painter: &mut Painter, cx: &Cx<'_>) {
        self.pictures.upload(painter);
        let tiles = self.tiles(cx);
        let Some(open) = &mut self.open else {
            return;
        };
        let (shadows, radius) = (&mut self.shadows, cx.theme.radius_sm.round() as u32);
        open.show(&tiles, cx.settings, cx.theme, cx.now, |size| {
            shadows.get(size, radius, painter)
        });
        open.paint(frame, painter);
    }

    fn tiles(&self, cx: &Cx<'_>) -> Vec<Tile> {
        self.ids
            .iter()
            .filter_map(|id| cx.bubbles.windows.iter().find(|w| w.id == *id))
            .map(|w| {
                let sides = pictures::proportion(w.id, &self.pictures, cx.sizes, cx.thumb());
                Tile::new(w, sides, self.pictures.get(w.id))
            })
            .collect()
    }

    /// An input on the thumbnails: what it asks, a restored window's picture
    /// released.
    pub fn input(&mut self, ev: &InputEvent, now: Instant) -> Option<Act> {
        let act = self.open.as_mut()?.input(ev, now)?;
        if let Act::Restore { window, .. } = act {
            self.pictures.release(window, now);
        }
        Some(act)
    }
}

#[cfg(test)]
mod tests;
