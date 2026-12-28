//! The app's part of the windows kept in the Island (CEL-D-049): their list
//! and pictures, where a minimize flies to, and the thumbnails' surface.

use std::time::Instant;

use celestina_settings::shell_file::{Duty, Settings};
use celestina_shell::melibea::BubbleAnchor;
use celestina_wayland::{InputEvent, Margin, OutputId, RuntimeCtl, SurfaceCtl, SurfaceId};

use super::{focused_output, App};
use crate::{
    capture, catcher,
    message::Message,
    shelf::{
        self,
        scrim::{self, Act, Place},
        Kept,
    },
};

impl App {
    /// The kept windows follow Melibea's list, the duty, the settings and the
    /// look in force.
    pub(super) fn kept_follow(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let outcome = self.sync_kept();
        self.apply_kept(outcome, ctl);
        self.refresh_live(ctl);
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
        call(&mut self.kept, &cx)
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
    /// surface to draw again, which the caller asks for.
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
        redraw
    }

    /// Where a window minimized now flies to: the stack on the Island of the
    /// output it is on.
    pub(super) fn minimize_anchor(&self) -> Option<BubbleAnchor> {
        let name = focused_output(self.model.as_ref())?;
        let island = self.islands.iter().find(|s| s.island.output() == name)?;
        let rect = island.island.kept_rect()?;
        BubbleAnchor::new(
            name,
            rect.x.into(),
            rect.y.into(),
            rect.w.into(),
            rect.h.into(),
        )
    }

    /// The thumbnails open under the Island on `island`; again closes them, and
    /// those open on another output move to this one.
    /// Whatever page the Island shows closes first: it holds the keyboard.
    pub(super) fn open_kept(&mut self, island: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let output = self.islands.output_of(island);
        let here = output.is_some_and(|output| self.kept.open_on(output));
        self.close_kept(ctl);
        if here {
            return;
        }
        if self.session_locked || self.prompt_claims_keyboard() || self.kept.count() == 0 {
            tracing::info!("kept windows: not opened now");
            return;
        }
        let Some(output) = output else {
            return;
        };
        if let (Some(slot), Some(mut surface)) = (
            self.islands.slots.iter_mut().find(|s| s.surface == island),
            ctl.surface(island),
        ) {
            if slot.island.anything_open() {
                slot.island
                    .command(&crate::command::Verb::IslandClose, &mut surface);
            }
        }
        let Some(place) = self.kept_place(output) else {
            return;
        };
        let name = self
            .outputs
            .iter()
            .find(|o| o.id == output)
            .map_or_else(String::new, |o| o.name.clone());
        // The catcher first: surfaces of a layer stack in the order made.
        let made = ctl
            .create_layer_surface(catcher::spec(output))
            .and_then(|under| {
                let size =
                    self.ask_kept(|kept, cx| place.grid(kept.count(), cx.settings, cx.theme).size);
                match ctl.create_layer_surface(scrim::spec(output, size)) {
                    Ok(surface) => Ok((surface, under)),
                    Err(err) => {
                        ctl.destroy_surface(under);
                        Err(err)
                    }
                }
            });
        let (surface, under) = match made {
            Ok(made) => made,
            Err(err) => {
                tracing::error!(output = %name, %err, "kept windows: no surface");
                return;
            }
        };
        if let Some(mut scrim) = ctl.surface(surface) {
            scrim.set_layer_margin(Margin {
                top: i32::try_from(place.top).unwrap_or(0),
                right: 0,
                bottom: 0,
                left: 0,
            });
        }
        tracing::info!(output = %name, windows = self.kept.count(), "kept windows: opened");
        self.ask_kept(|kept, cx| kept.open((output, name), surface, under, place, cx));
    }

    /// Whether the thumbnails were open.
    pub(super) fn close_kept(&mut self, ctl: &mut RuntimeCtl<'_>) -> bool {
        let Some(open) = self.kept.close() else {
            return false;
        };
        for surface in [open.surface, open.catcher] {
            // Those of an unplugged output went with it.
            if ctl.surface(surface).is_some() {
                ctl.destroy_surface(surface);
            }
        }
        tracing::info!(output = %open.output_name, "kept windows: closed");
        true
    }

    /// The thumbnails' place under the Island of `output` as it is now.
    fn kept_place(&self, output: OutputId) -> Option<Place> {
        let info = self.outputs.iter().find(|o| o.id == output)?;
        let rest = self.islands.island_of(output)?.rest_rect();
        let settings = &self.settings.current().island;
        Some(Place::under(rest.y + rest.h, info.logical_size, settings))
    }

    /// The Island of `output` drew: the thumbnails stay under it.
    pub(super) fn kept_under(&mut self, output: Option<OutputId>) {
        let Some(output) = output.filter(|_| self.kept.scrim().is_some()) else {
            return;
        };
        if let Some(place) = self.kept_place(output) {
            let moved = self.kept.follow(output, place);
            self.post_shelf_redraw(moved.into_iter().collect());
        }
    }

    /// An input on the thumbnails or on what lies under them; whether it was
    /// theirs.
    pub(super) fn kept_input(&mut self, ev: &InputEvent, ctl: &mut SurfaceCtl<'_>) -> bool {
        let Some(open) = self.kept.scrim() else {
            return false;
        };
        let surface = ctl.id();
        if open.catcher == surface {
            if catcher::closes(ev) {
                self.post(Message::KeptClose);
            }
            return true;
        }
        if open.surface != surface {
            return false;
        }
        let output = open.output_name.clone();
        match self.kept.input(ev, Instant::now()) {
            Some(Act::Restore { window, from }) => {
                self.restore_window(window, &output, Some(from));
                self.post(Message::KeptClose);
                self.settle_window_shots();
            }
            Some(Act::Dismiss) => self.post(Message::KeptClose),
            Some(Act::CloseWindow(window)) => {
                self.close_window(window);
                ctl.request_redraw();
            }
            None => ctl.request_redraw(),
        }
        true
    }
}
