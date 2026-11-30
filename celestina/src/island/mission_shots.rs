//! The life of the window pictures on one Island (CEL-D-023): what to ask
//! the window-shot worker for, the replies to take, the textures uploaded
//! for them and when they go. Any sheet body that draws pictures holds them
//! through [`ShotHolder`]: the mini mission control (CEL-D-022) and the
//! workspaces list's unfolded row (CEL-D-027).
//!
//! - One opening of the menu (a [`ShotHolder::opening`]) is tracked at a
//!   time: the open menu's, while it is not closing. When it closes or
//!   travels away the opening ends ([`ShotOrder::End`]) and a reply for it is
//!   dropped.
//! - Nothing is asked until the motion that brought the menu in has ended
//!   and the menu wants pictures ([`ShotHolder::ready`]); then every tile
//!   not yet asked for, in the order shown, as one
//!   [`ShotOrder::Shoot`], at most [`MAX_SHOTS`] per opening. A window that
//!   appears later is asked for once; a change of its title, focus or size
//!   asks nothing. A window whose picture was refused, or went with its
//!   tile, is asked again if a tile shows it later.
//! - [`Island::settle_window_shots`] needs no painter and no frame: the app
//!   runs it after every input and message, so a menu that closes or
//!   travels away ends its opening at once even when its surface gets no
//!   frame (covered, its output off).
//! - A texture stays while a body of its opening is on screen (closing, or
//!   left by a travel), so the tiles never flash back to their icons, and is
//!   released once that body has gone: by the next frame, or by the settle
//!   the app runs at [`ShotSettle::due`]. A window that leaves the open menu
//!   gives its texture back once its tile has faded out.
//! - [`Island::drop_window_shots`] (a lock, the output going) forgets every
//!   picture at once, hands the textures to the caller and blocks the
//!   opening: nothing more is asked or taken for it.
//!
//! Nothing here logs a pixel or a title.

use std::collections::HashSet;
use std::time::Instant;

use celestina_paint::{Painter, PixmapId};
use celestina_shell::thumbnail::Thumb;

use super::Island;
use crate::{
    capture::windows::{ShotReply, ShotWish, MAX_SHOTS},
    sheet::{mission::Shot, shots::ShotHolder},
};

/// Where the pictures' textures live: the painter, or a test's stand-in.
pub trait ShotTextures {
    /// Uploads `picture`; `None` when it cannot (the tile keeps its icon).
    fn upload(&mut self, picture: &Thumb) -> Option<PixmapId>;
    /// Frees an uploaded texture.
    fn release(&mut self, id: PixmapId);
}

impl ShotTextures for Painter {
    fn upload(&mut self, picture: &Thumb) -> Option<PixmapId> {
        match self.upload_rgba(&picture.rgba, picture.width, picture.height) {
            Ok(id) => Some(id),
            Err(err) => {
                tracing::debug!(%err, "capture: a window picture could not be uploaded");
                None
            }
        }
    }

    fn release(&mut self, id: PixmapId) {
        self.release_pixmap(id);
    }
}

/// What the Island asks of the window-shot worker.
#[derive(Clone, Debug, PartialEq)]
pub enum ShotOrder {
    /// Capture `wishes`, in order, for `opening`.
    Shoot { opening: u64, wishes: Vec<ShotWish> },
    /// `opening` has ended: capture nothing more for it.
    End { opening: u64 },
}

/// What [`Island::settle_window_shots`] leaves the caller.
#[derive(Debug, Default, PartialEq)]
pub struct ShotSettle {
    /// Textures of menus that have gone, for the caller to free.
    pub freed: Vec<PixmapId>,
    /// When to settle again: a menu that holds textures is still leaving.
    pub due: Option<Instant>,
}

/// A texture uploaded for one window of one opening.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Texture {
    opening: u64,
    window: u64,
    id: PixmapId,
}

/// The Island's side of the window pictures.
#[derive(Debug, Default)]
pub(super) struct MissionShots {
    /// The opening pictures are taken for.
    tracked: Option<u64>,
    /// The opening a lock or the output's removal stopped: never tracked.
    blocked: Option<u64>,
    /// The windows the tracked opening has asked for.
    asked: HashSet<u64>,
    /// Replies of the tracked opening not uploaded yet.
    pending: Vec<ShotReply>,
    /// Every texture uploaded and not yet released.
    textures: Vec<Texture>,
    /// What waits for the app to carry it out.
    orders: Vec<ShotOrder>,
}

impl MissionShots {
    /// Ends the tracked opening, if any: its pending replies and what it
    /// asked go.
    fn end(&mut self) {
        if let Some(opening) = self.tracked.take() {
            self.orders.push(ShotOrder::End { opening });
        }
        self.asked.clear();
        self.pending.clear();
    }

    /// Whether a texture of `opening` already shows `window`.
    fn has(&self, opening: u64, window: u64) -> bool {
        self.textures
            .iter()
            .any(|t| t.opening == opening && t.window == window)
    }
}

impl Island {
    /// The opening pictures may be taken for: the open menu's, while it is
    /// not closing, unless it was blocked.
    fn shot_opening(&self) -> Option<u64> {
        self.sheets
            .shots_open()
            .map(ShotHolder::opening)
            .filter(|&opening| self.window_shots.blocked != Some(opening))
    }

    /// The part of the pictures that needs no painter, run after every input
    /// or message that may close the menu or send it to the list, and by
    /// every frame: the opening a menu left ends at once (the worker hears of
    /// it without waiting for a frame), and the textures of menus that have
    /// gone come back for the caller to free.
    pub fn settle_window_shots(&mut self, now: Instant) -> ShotSettle {
        self.follow_shot_opening();
        let freed = self.take_gone_textures(now);
        // A menu still leaving keeps its textures until it has gone.
        let leaving = self
            .window_shots
            .textures
            .iter()
            .any(|t| Some(t.opening) != self.window_shots.tracked);
        let due = leaving
            .then(|| self.sheets.shots_leaving_until())
            .flatten()
            .filter(|&due| due > now);
        ShotSettle { freed, due }
    }

    /// Follows the open menu's opening: a menu that closed or travelled
    /// away ends its opening.
    fn follow_shot_opening(&mut self) {
        let current = self.shot_opening();
        if self.window_shots.tracked != current {
            self.window_shots.end();
            self.window_shots.tracked = current;
        }
    }

    /// Takes the textures nothing draws any more: those of menus that have
    /// left the screen, and those of windows whose tile has left the open
    /// menu. A body that still holds one of them forgets it.
    fn take_gone_textures(&mut self, now: Instant) -> Vec<PixmapId> {
        // Most calls hold no picture: nothing to look up.
        if self.window_shots.textures.is_empty() {
            return Vec::new();
        }
        let tracked = self.window_shots.tracked;
        let left: Vec<u64> = match self.sheets.shots_body_mut() {
            Some(body) if Some(body.opening()) == tracked => body.take_gone_shots(now),
            _ => Vec::new(),
        };
        // A window whose picture went is asked again if a tile shows it
        // later (it came back, or moved to another row of the list).
        for window in &left {
            self.window_shots.asked.remove(window);
        }
        let shown = self.sheets.shot_openings(now);
        let mut freed = Vec::new();
        let mut gone = Vec::new();
        self.window_shots.textures.retain(|t| {
            let on_screen = shown.contains(&t.opening);
            let keep = on_screen && !(Some(t.opening) == tracked && left.contains(&t.window));
            if !keep {
                freed.push(t.id);
                if !on_screen && !gone.contains(&t.opening) {
                    gone.push(t.opening);
                }
            }
            keep
        });
        // A body off screen may still be held (until a frame drops it):
        // it must not keep an id that is freed.
        for body in self.sheets.shot_holders_mut() {
            if gone.contains(&body.opening()) {
                body.clear_shots(now);
            }
        }
        freed
    }

    /// The frame's part for the pictures, before the layout: follows the
    /// open menu's opening, uploads the replies that came for it, releases
    /// the textures nothing draws any more and asks for the tiles of a menu
    /// that has landed.
    pub(super) fn sync_window_shots(&mut self, textures: &mut dyn ShotTextures, now: Instant) {
        self.follow_shot_opening();
        let current = self.window_shots.tracked;
        if let Some(opening) = current {
            for reply in std::mem::take(&mut self.window_shots.pending) {
                if reply.opening != opening || self.window_shots.has(opening, reply.window) {
                    continue;
                }
                let Some(id) = textures.upload(&reply.picture) else {
                    continue;
                };
                let shot = Shot {
                    id,
                    size: (reply.picture.width, reply.picture.height),
                };
                let shown = self
                    .sheets
                    .shots_body_mut()
                    .is_some_and(|body| body.set_shot(reply.window, shot, now));
                if shown {
                    self.window_shots.textures.push(Texture {
                        opening,
                        window: reply.window,
                        id,
                    });
                } else {
                    // Refused: a body that shows it later asks again.
                    self.window_shots.asked.remove(&reply.window);
                    textures.release(id);
                }
            }
        }
        for id in self.take_gone_textures(now) {
            textures.release(id);
        }
        let Some(body) = self.sheets.shots_landed(now) else {
            return;
        };
        let opening = body.opening();
        if current != Some(opening) {
            return;
        }
        let shots = &mut self.window_shots;
        let room = MAX_SHOTS.saturating_sub(shots.asked.len());
        let wishes: Vec<ShotWish> = body
            .wishes(self.dpr)
            .into_iter()
            .filter(|wish| !shots.asked.contains(&wish.window))
            .take(room)
            .collect();
        if wishes.is_empty() {
            return;
        }
        shots.asked.extend(wishes.iter().map(|wish| wish.window));
        shots.orders.push(ShotOrder::Shoot { opening, wishes });
    }

    /// What the window-shot worker is to do, in order, since the last call.
    pub fn take_shot_orders(&mut self) -> Vec<ShotOrder> {
        std::mem::take(&mut self.window_shots.orders)
    }

    /// Whether a reply for `opening` is taken: it is this Island's open
    /// menu's, not closing and not blocked.
    #[must_use]
    pub fn wants_shot(&self, opening: u64) -> bool {
        self.shot_opening() == Some(opening)
    }

    /// Takes `reply` if its opening is this Island's open menu; `true` asks
    /// for a frame, which uploads and draws it.
    pub fn window_shot(&mut self, reply: ShotReply) -> bool {
        let shots = &self.window_shots;
        let taken = self.wants_shot(reply.opening)
            && shots.pending.len() < MAX_SHOTS
            && !shots.pending.iter().any(|p| p.window == reply.window)
            && !shots.has(reply.opening, reply.window);
        if taken {
            self.window_shots.pending.push(reply);
        }
        taken
    }

    /// A lock or the output's removal: forgets every picture now, ends and
    /// blocks the opening and returns the textures for the caller to free
    /// (a locked surface may get no frame to free them in).
    pub fn drop_window_shots(&mut self, now: Instant) -> Vec<PixmapId> {
        for body in self.sheets.shot_holders_mut() {
            body.clear_shots(now);
        }
        let open = self.sheets.shots_open().map(ShotHolder::opening);
        let shots = &mut self.window_shots;
        shots.end();
        shots.blocked = open.or(shots.blocked);
        shots.textures.drain(..).map(|t| t.id).collect()
    }
}
