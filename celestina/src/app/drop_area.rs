//! The app's part of dropping a window on the Island (CEL-D-050): the area
//! each output's Island takes, told to niri, and the slot niri's move events
//! open.

use std::collections::BTreeMap;

use celestina_paint::Rect;
use celestina_settings::shell_file::Duty;
use celestina_shell::melibea::BubbleAnchor;
use celestina_wayland::RuntimeCtl;

use super::App;
use crate::{
    bubbles::Link,
    island::live::slot::Slot,
    providers::{niri::NiriRequest, niri_move::MoveEvent},
};

/// What one output's Island takes.
#[derive(Clone, Debug, PartialEq)]
struct Area {
    area: BubbleAnchor,
    reach: f64,
    /// Where the dropped window flies to.
    anchor: Option<BubbleAnchor>,
}

/// The areas niri has been told, by output.
#[derive(Debug, Default)]
pub(super) struct DropAreas {
    /// `None` for one told to be cleared. An output that is not here has not
    /// been told: niri may still hold what an earlier shell said, so it is
    /// cleared at least. That also asks a niri that is told no area whether it
    /// knows them.
    told: BTreeMap<String, Option<Area>>,
    /// niri handled the last one: it is a Melibea with U16.
    accepted: bool,
}

impl DropAreas {
    /// Tells niri through `send` what changed: `wanted` has every output it
    /// knows, with the area of those that take a drop. What `send` could not
    /// queue is owed to the next call.
    fn follow(
        &mut self,
        wanted: Vec<(String, Option<Area>)>,
        mut send: impl FnMut(NiriRequest) -> bool,
    ) {
        self.told
            .retain(|output, _| wanted.iter().any(|(name, _)| name == output));
        for (output, area) in wanted {
            if self.told.get(&output) == Some(&area) {
                continue;
            }
            let request = match area.clone() {
                Some(Area {
                    area,
                    reach,
                    anchor,
                }) => NiriRequest::SetMinimizeDropArea {
                    area,
                    reach,
                    anchor,
                },
                None => NiriRequest::ClearMinimizeDropArea {
                    output: output.clone(),
                },
            };
            if send(request) {
                self.told.insert(output, area);
            }
        }
    }

    /// Whether the niri connected now handled a drop area request.
    pub(super) fn accepted(&self) -> bool {
        self.accepted
    }

    /// The connection to niri is gone: the next one may be an older niri.
    pub(super) fn lost(&mut self) {
        self.accepted = false;
    }

    /// Forgets what was told, so all of it is told again: niri drops an
    /// output's area with the output, and what it hears while locked.
    fn forget(&mut self) {
        self.told.clear();
    }

    /// [`DropAreas::forget`] for one output.
    pub(super) fn forget_output(&mut self, output: &str) {
        self.told.remove(output);
    }

    fn told_on(&self, output: &str) -> bool {
        matches!(self.told.get(output), Some(Some(_)))
    }

    /// The outputs to clear as the shell leaves.
    fn held(&self) -> impl Iterator<Item = &String> {
        self.told
            .iter()
            .filter_map(|(output, area)| area.as_ref().map(|_| output))
    }
}

/// How `event` leaves the slot of the Island on `output`. `told` is whether
/// that Island has told niri its area: without one, `near` is about a corner
/// of niri's own configuration.
fn slot_for(event: &MoveEvent, output: &str, told: bool) -> Slot {
    match event {
        MoveEvent::Started {
            output: over,
            in_zone,
            near,
            ..
        }
        | MoveEvent::Changed {
            output: over,
            in_zone,
            near,
            ..
        } if told && over == output && *near => {
            if *in_zone {
                Slot::Lit
            } else {
                Slot::Open
            }
        }
        _ => Slot::Closed,
    }
}

/// `rect` of an Island's surface as an anchor on `output`: the surface is as
/// wide as the output and starts at its top left corner, so the coordinates
/// are the output's.
pub(super) fn on_output(output: &str, rect: Rect) -> Option<BubbleAnchor> {
    BubbleAnchor::new(
        output,
        rect.x.into(),
        rect.y.into(),
        rect.w.into(),
        rect.h.into(),
    )
}

impl App {
    /// niri is told the area of every Island, if it changed.
    pub(super) fn follow_drop_areas(&mut self) {
        let known = self.model.as_ref().map_or(&[][..], |model| &model.outputs);
        let settings = self.settings.current();
        let on = settings.duties.bubbles == Duty::On
            && settings.island.drop_enabled
            && self.bubbles_state.link == Link::Live
            && !self.session_locked;
        let reach = f64::from(settings.island.drop_reach);
        let wanted = self
            .islands
            .iter()
            .filter(|slot| known.iter().any(|name| name == slot.island.output()))
            .map(|slot| {
                let output = slot.island.output();
                let area = slot
                    .island
                    .drop_area()
                    .filter(|_| on)
                    .and_then(|rect| on_output(output, rect))
                    .map(|area| Area {
                        area,
                        reach,
                        anchor: slot
                            .island
                            .kept_rect()
                            .and_then(|rect| on_output(output, rect)),
                    });
                (output.to_owned(), area)
            })
            .collect();
        let mut refused = None;
        if let Some(niri) = self.niri.get() {
            self.drop_areas.follow(wanted, |request| {
                niri.request(request.clone())
                    .inspect_err(|_| refused = Some(request))
                    .is_ok()
            });
        }
        if let Some(request) = refused {
            self.refused(request);
        }
    }

    /// Every area is told again, whatever niri heard before.
    pub(super) fn retell_drop_areas(&mut self) {
        self.drop_areas.forget();
        self.follow_drop_areas();
    }

    /// A window is dragged: the slot of the Island it is near opens.
    pub(super) fn window_dragged(&mut self, event: &MoveEvent, ctl: &mut RuntimeCtl<'_>) {
        for slot in self.islands.iter_mut() {
            let output = slot.island.output();
            let shown = slot_for(event, output, self.drop_areas.told_on(output));
            if slot.island.set_drop_slot(shown) {
                if let Some(mut surface) = ctl.surface(slot.surface) {
                    surface.request_redraw();
                }
            }
        }
    }

    /// niri answered whether it takes the areas.
    pub(super) fn drop_areas_answered(&mut self, accepted: bool, ctl: &mut RuntimeCtl<'_>) {
        if std::mem::replace(&mut self.drop_areas.accepted, accepted) != accepted {
            tracing::info!(accepted, "niri: drop areas");
            // Whether an image copy can be stopped follows it.
            self.refresh_live(ctl);
        }
    }

    /// The shell leaves: niri must not go on minimizing what is dropped where
    /// its Islands were.
    pub(super) fn clear_drop_areas(&self) {
        let Some(niri) = self.niri.get() else {
            return;
        };
        for output in self.drop_areas.held() {
            let request = NiriRequest::ClearMinimizeDropArea {
                output: output.clone(),
            };
            if niri.request(request).is_err() {
                tracing::debug!(%output, "the drop area is not cleared: niri's worker is gone");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f64) -> Option<Area> {
        Some(Area {
            area: BubbleAnchor::new("DP-1", x, 0.0, 252.0, 100.0)?,
            reach: 120.0,
            anchor: None,
        })
    }

    fn sent(areas: &mut DropAreas, wanted: Option<Area>) -> Vec<&'static str> {
        let mut names = Vec::new();
        areas.follow(vec![("DP-1".to_owned(), wanted)], |request| {
            names.extend(request.fork_name());
            true
        });
        names
    }

    const SET: &str = "SetMinimizeDropArea";
    const CLEAR: &str = "ClearMinimizeDropArea";

    #[test]
    fn the_area_is_sent_once_per_change() {
        let mut areas = DropAreas::default();
        assert_eq!(sent(&mut areas, area(1.0)), [SET]);
        assert!(sent(&mut areas, area(1.0)).is_empty());
        assert_eq!(sent(&mut areas, area(2.0)), [SET]);
        // Its output gone and back, or niri connected again: told again.
        areas.follow(Vec::new(), |_| unreachable!("no output to tell"));
        assert!(!areas.told_on("DP-1"));
        assert_eq!(sent(&mut areas, area(2.0)), [SET]);
        areas.forget();
        assert_eq!(sent(&mut areas, area(2.0)), [SET]);
        // What was not queued is still owed.
        areas.follow(vec![("DP-1".to_owned(), None)], |_| false);
        assert!(areas.told_on("DP-1"));
        assert_eq!(sent(&mut areas, None), [CLEAR]);
        assert!(sent(&mut areas, None).is_empty());
    }

    #[test]
    fn an_output_without_an_area_is_cleared_once() {
        let mut areas = DropAreas::default();
        assert_eq!(sent(&mut areas, None), [CLEAR]);
        assert!(sent(&mut areas, None).is_empty());
        assert_eq!(areas.held().count(), 0);
    }

    #[test]
    fn a_move_without_near_shows_no_slot() {
        let moved = |in_zone, near| MoveEvent::Changed {
            window: 7,
            output: "DP-1".to_owned(),
            in_zone,
            near,
        };
        // An old niri sends no `near`.
        assert_eq!(slot_for(&moved(true, false), "DP-1", true), Slot::Closed);
        assert_eq!(slot_for(&moved(false, true), "DP-1", true), Slot::Open);
        assert_eq!(slot_for(&moved(true, true), "DP-1", true), Slot::Lit);
        assert_eq!(slot_for(&moved(true, true), "DP-2", true), Slot::Closed);
        assert_eq!(slot_for(&moved(true, true), "DP-1", false), Slot::Closed);
        let ended = MoveEvent::Ended {
            window: 7,
            minimized: true,
        };
        for event in [ended, MoveEvent::Lost] {
            assert_eq!(slot_for(&event, "DP-1", true), Slot::Closed);
        }
    }
}
