//! The Island's side of the menu ink: when a menu or the page that opened
//! asks for its one capture, and who takes the answer.

use std::time::Instant;

use super::Island;
use crate::{
    capture::ink::{InkRegion, InkReply, InkRequest},
    sheet::{has_bare, ink::MenuInk},
};

impl Island {
    /// The frame's part between the layout and the painting: the first frame
    /// an opening has bare text laid out queues its request, from the place
    /// it will fill once grown.
    pub(super) fn ask_ink(&mut self, now: Instant) {
        if !self.page_out(now) {
            self.page_ink = MenuInk::default();
        }
        self.page_ink.expire(now);
        let page = self.state.is_open() && self.page_ink.is_unasked() && has_bare(&self.page, now);
        let asked = if page {
            let at = self.state.open_rect(self.size.0);
            Some((self.page_ink.ask(now), at))
        } else {
            self.sheet_anchor(now)
                .and_then(|anchor| self.sheets.ask_ink(&anchor, now))
        };
        let Some((opening, at)) = asked else {
            return;
        };
        // The surface hangs from the output's whole top edge: its
        // coordinates are the output's.
        let output_h = match self.output_h {
            0 => self.size.1,
            h => h as f32,
        };
        match InkRegion::clipped(at, (self.size.0, output_h)) {
            Some(region) => {
                self.ink_request = Some(InkRequest {
                    opening,
                    output: self.output.clone(),
                    region,
                    scale: f64::from(self.dpr),
                });
            }
            None => {
                self.menu_ink(
                    &InkReply {
                        opening,
                        grid: None,
                    },
                    0.0,
                );
            }
        }
    }

    /// The request queued by the last frame, if any.
    pub fn take_ink_request(&mut self) -> Option<InkRequest> {
        self.ink_request.take()
    }

    /// Takes `reply` if the page or the open menu awaits it; whether one did.
    pub fn menu_ink(&mut self, reply: &InkReply, shadow: f32) -> bool {
        let grid = reply.grid.as_ref();
        self.page_ink.answer(reply.opening, grid, shadow)
            || self.sheets.answer_ink(reply.opening, grid, shadow)
    }
}
