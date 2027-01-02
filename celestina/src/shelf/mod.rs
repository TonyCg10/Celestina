//! The windows kept minimized in the Island (CEL-D-049): one still picture of
//! each, and the thumbnails its stack opens ([`body`]), a menu of the Island.
//!
//! [`Kept`] is pure of the compositor: the app hands it the news and carries
//! out the [`Outcome`]. Nothing here logs or prints a title or a pixel.
#![forbid(unsafe_code)]

pub mod body;
pub mod pictures;
pub mod shadow;

use std::{fmt, time::Instant};

use celestina_paint::{Painter, PixmapId, Theme};
use celestina_settings::island::IslandSettings;
use celestina_ui::Motion;

use self::{
    body::{KeptBody, Place, Tile},
    pictures::Pictures,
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
    /// What the thumbnails show changed: they are drawn again where open.
    pub redraw: bool,
    /// The thumbnails have nothing to show any more, or may not.
    pub close: bool,
}

/// The kept windows' pictures and their shadows.
#[derive(Default)]
pub struct Kept {
    /// Newest first; empty while the duty is off or the link is not live.
    ids: Vec<u64>,
    /// The thumbnail's box the pictures were asked for.
    thumb: (u32, u32),
    pictures: Pictures,
    shadows: Shadows,
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Kept")
            .field("windows", &self.ids.len())
            .field("pictures", &self.pictures.len())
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
        out.redraw = true;
        out.close = self.ids.is_empty() || cx.locked;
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
        let out = Outcome {
            redraw: self.pictures.take(reply),
            ..Outcome::default()
        };
        self.finish(now, out)
    }

    /// The session locks: no picture of a window stays, nor its thumbnail.
    pub fn locked(&mut self) -> Outcome {
        let mut out = Outcome {
            drop_generation: true,
            close: true,
            ..Outcome::default()
        };
        self.forget(&mut out);
        out
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.ids.len()
    }

    /// The thumbnails at `place`, for the Island to open.
    #[must_use]
    pub fn body(&self, place: &Place, cx: &Cx<'_>) -> KeptBody {
        let tiles = self.tiles(cx);
        KeptBody::new(tiles, place, cx.settings, cx.theme, cx.reduced, cx.now)
    }

    /// Hands the open thumbnails what the windows are now, before the frame
    /// that draws them.
    pub fn fill(&mut self, body: &mut KeptBody, place: &Place, painter: &mut Painter, cx: &Cx<'_>) {
        self.pictures.upload(painter);
        let tiles = self.tiles(cx);
        let (shadows, radius) = (&mut self.shadows, cx.theme.radius_md.round() as u32);
        body.show(tiles, place, cx.settings, cx.reduced, cx.now, |size| {
            shadows.get(size, radius, painter)
        });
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

    /// A click brought `window` back: its picture goes.
    pub fn restored(&mut self, window: u64, now: Instant) {
        self.pictures.release(window, now);
    }
}

/// The thumbnails of `windows`, none with its picture yet.
#[cfg(test)]
pub(crate) fn test_body(
    windows: &[celestina_shell::melibea::Window],
    place: &Place,
    settings: &IslandSettings,
    now: Instant,
) -> KeptBody {
    let screen = (1920.0, 1080.0);
    let tiles = windows.iter().map(|w| Tile::new(w, screen, None)).collect();
    KeptBody::new(tiles, place, settings, &Theme::dark(), false, now)
}

#[cfg(test)]
mod tests;
