//! The app's part of the windows kept in the Island (CEL-D-049): their list
//! and pictures, where a minimize flies to, and the menu of thumbnails.

use std::time::Instant;

use celestina_settings::shell_file::{Duty, Settings};
use celestina_shell::melibea::BubbleAnchor;
use celestina_wayland::{RuntimeCtl, SurfaceId};

use super::{drop_area::on_output, focused_output, App, Islands};
use crate::{
    capture,
    shelf::{self, body::Act, Kept},
};

impl App {
    /// The kept windows follow Melibea's list, the duty, the settings and the
    /// look in force.
    pub(super) fn kept_follow(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let outcome = self.sync_kept();
        self.apply_kept(outcome, ctl);
        self.refresh_live(ctl);
        self.follow_drop_areas();
    }

    pub(super) fn sync_kept(&mut self) -> shelf::Outcome {
        let on = self.settings.current().duties.bubbles == Duty::On;
        self.ask_kept(|kept, cx| kept.sync(on, cx))
    }

    /// What the kept windows ask for when the `island` section changed: the
    /// thumbnails take their size, margin and gap from it.
    pub(super) fn kept_resettled(
        &mut self,
        before: &Settings,
        after: &Settings,
    ) -> Option<shelf::Outcome> {
        (before.island != after.island).then(|| self.sync_kept())
    }

    /// Runs `call` with what the app holds now. A closure, so that the borrows
    /// are seen to be of separate fields.
    pub(super) fn ask_kept<T>(&mut self, call: impl FnOnce(&mut Kept, &shelf::Cx<'_>) -> T) -> T {
        self.with_kept(|kept, _, cx| call(kept, cx))
    }

    /// [`App::ask_kept`] with the Islands at hand.
    fn with_kept<T>(
        &mut self,
        call: impl FnOnce(&mut Kept, &mut Islands, &shelf::Cx<'_>) -> T,
    ) -> T {
        let theme = self.theme();
        let cx = shelf::Cx {
            bubbles: &self.bubbles_state,
            sizes: &self.tile_sizes,
            settings: &self.settings.current().island,
            theme: &theme,
            scale: self.outputs.iter().map(|o| o.scale).fold(1.0, f64::max),
            locked: self.session_locked,
            now: Instant::now(),
            reduced: self.appearance.reduced_motion,
        };
        call(&mut self.kept, &mut self.islands, &cx)
    }

    pub(super) fn apply_kept(&mut self, outcome: shelf::Outcome, ctl: &mut RuntimeCtl<'_>) {
        let close = outcome.close;
        let redraw = self.carry_out_kept(outcome);
        if close {
            self.close_kept(ctl);
        } else {
            Self::redraw_surfaces(ctl, &Vec::from_iter(redraw));
        }
    }

    /// Everything the kept windows asked for but the close and the frame: the
    /// Island to draw again, which the caller asks for.
    #[must_use]
    pub(super) fn carry_out_kept(&mut self, outcome: shelf::Outcome) -> Option<SurfaceId> {
        // Every field is named: a new one cannot be left out unnoticed.
        let shelf::Outcome {
            wishes,
            freed,
            due,
            drop_generation,
            redraw,
            close: _,
        } = outcome;
        // First: the wishes below belong to the generation that follows.
        if drop_generation {
            self.shots.drop_shelf();
        }
        self.dead_textures.extend(freed);
        self.free_dead_textures();
        if !wishes.is_empty() {
            match self.sender.get() {
                Some(sender) => {
                    let spawner = capture::windows::Live::new(sender.clone());
                    self.shots.ask_shelf(wishes, &spawner);
                }
                None => tracing::debug!(
                    wishes = wishes.len(),
                    "kept windows: the loop cannot be reached; the boxes stay"
                ),
            }
        }
        if let Some(due) = due {
            self.arm_shot_timer(due);
        }
        redraw.then(|| self.islands.kept_open()).flatten()
    }

    /// Where a window minimized now flies to: the stack on the Island of the
    /// output it is on.
    pub(super) fn minimize_anchor(&self) -> Option<BubbleAnchor> {
        let name = focused_output(self.model.as_ref())?;
        let island = self.islands.iter().find(|s| s.island.output() == name)?;
        let rect = island.island.kept_rect()?;
        on_output(name, rect)
    }

    /// The thumbnails open under the Island on `surface`; again closes them,
    /// and those open on another output move to this one.
    pub(super) fn open_kept(&mut self, surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let here = self.islands.kept_open() == Some(surface);
        self.close_kept(ctl);
        if here {
            return;
        }
        if self.session_locked || self.prompt_claims_keyboard() || self.kept.count() == 0 {
            tracing::info!("kept windows: not opened now");
            return;
        }
        let Some(mut at) = ctl.surface(surface) else {
            return;
        };
        let opened = self.with_kept(|kept, islands, cx| {
            islands
                .get_mut(surface)
                .is_some_and(|island| island.open_kept(|place| kept.body(place, cx), &mut at))
        });
        if opened {
            tracing::info!(windows = self.kept.count(), "kept windows: opened");
        }
    }

    pub(super) fn close_kept(&mut self, ctl: &mut RuntimeCtl<'_>) {
        for slot in &mut self.islands.slots {
            if let Some(mut surface) = ctl.surface(slot.surface) {
                slot.island.close_kept(&mut surface);
            }
        }
    }

    /// The frame's part before the Island on `surface` draws: its open
    /// thumbnails take what the windows are now.
    pub(super) fn fill_kept(&mut self, surface: SurfaceId) {
        if self.islands.kept_open() != Some(surface) {
            return;
        }
        let Some(shared) = self.painter.clone() else {
            return;
        };
        let Ok(mut painter) = shared.try_borrow_mut() else {
            return;
        };
        self.with_kept(|kept, islands, cx| {
            if let Some(island) = islands.get_mut(surface) {
                island.fill_kept(|body, place| kept.fill(body, place, &mut painter, cx));
            }
        });
    }

    /// A thumbnail was used on the output of the Island on `surface`.
    pub(super) fn kept_act(&mut self, act: Act, surface: SurfaceId) {
        match act {
            Act::Restore { window, from } => {
                let island = self.islands.iter().find(|s| s.surface == surface);
                let output = island.map_or_else(String::new, |s| s.island.output().to_owned());
                self.restore_window(window, &output, Some(from));
                self.kept.restored(window, Instant::now());
                self.settle_window_shots();
            }
            Act::CloseWindow(window) => self.close_window(window),
        }
    }
}
