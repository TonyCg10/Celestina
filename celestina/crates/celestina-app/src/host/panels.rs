//! The floating panels of a window ([`celestina_ui::View::own_surface`]): each a popup the host
//! opens over the node, draws from the window's own tree and closes as the node goes.

use std::{rc::Rc, time::Instant};

use celestina_app_contract::Effects;
use celestina_paint::Rect;
use celestina_ui::{NodeId, OwnSurface};
use celestina_wayland::{FrameCx, PanelFrame, PopupId};

use super::{glass_rects, Host};
use crate::{
    app::{App, HostMessage},
    menu::glass_blur_region,
};

/// The opacity a panel is at when the compositor's blur, which is all or
/// nothing, comes in under it.
const GLASS_FROM: f32 = 0.5;

/// A node and the popup it is painted on.
struct Panel {
    node: NodeId,
    /// `None` when it could not open or the compositor closed it: the node
    /// is painted in the window from then on.
    popup: Option<PopupId>,
    /// The popup's rect, logical px of the window.
    rect: Rect,
    /// The window painted the node until now and goes on until the popup has
    /// its first frame.
    waits: bool,
}

/// The panels of one window, in the order they opened.
#[derive(Default)]
pub(crate) struct Panels {
    open: Vec<Panel>,
    /// The nodes the window's last frame painted in place.
    in_place: Vec<NodeId>,
}

impl Panels {
    /// Opens, moves and closes popups so each of `nodes` has one, and asks
    /// each for a frame; the nodes the window leaves out of its own.
    fn sync(&mut self, nodes: &[OwnSurface], fx: &mut dyn Effects) -> Vec<NodeId> {
        self.open.retain(|panel| {
            let stays = nodes.iter().any(|own| own.id == panel.node);
            if let Some(id) = panel.popup.filter(|_| !stays) {
                fx.close_popup(id);
            }
            stays
        });
        for own in nodes {
            let Some(panel) = self.open.iter_mut().find(|panel| panel.node == own.id) else {
                self.open.push(Panel {
                    node: own.id,
                    popup: fx.open_panel(own.bounds),
                    rect: own.bounds,
                    waits: self.in_place.contains(&own.id),
                });
                continue;
            };
            let Some(id) = panel.popup else {
                continue;
            };
            if panel.rect != own.bounds {
                panel.rect = own.bounds;
                fx.move_panel(id, own.bounds);
            }
            fx.redraw_popup(id);
        }
        self.open
            .iter()
            .filter(|panel| panel.popup.is_some() && !panel.waits)
            .map(|panel| panel.node)
            .collect()
    }

    /// Whether a node of `nodes` has no popup yet.
    fn opens(&self, nodes: &[OwnSurface]) -> bool {
        nodes
            .iter()
            .any(|own| self.open.iter().all(|panel| panel.node != own.id))
    }

    /// The popup `id` is gone; whether it was a panel's.
    pub(super) fn closed(&mut self, id: PopupId) -> bool {
        let panel = self.open.iter_mut().find(|panel| panel.popup == Some(id));
        if let Some(panel) = panel {
            panel.popup = None;
            return true;
        }
        false
    }

    /// The window went, and its popups with it.
    pub(super) fn clear(&mut self) {
        *self = Panels::default();
    }

    #[cfg(test)]
    pub(crate) fn popups(&self) -> Vec<Option<PopupId>> {
        self.open.iter().map(|panel| panel.popup).collect()
    }
}

/// `rect` seen from `origin`.
fn seen_from(origin: (f32, f32), rect: Rect) -> Rect {
    Rect {
        x: rect.x - origin.0,
        y: rect.y - origin.1,
        ..rect
    }
}

impl<A: App> Host<A> {
    /// Brings the popups of the window's panels in line with its last layout.
    /// Under a dialog, and while one fades out, there are none: the blur and
    /// the scrim are the window's own, so it paints the panels itself.
    pub(super) fn sync_panels(&mut self, now: Instant, fx: &mut dyn Effects) {
        let left = self.left_modal.as_ref();
        let covered = self.modal.is_some() || left.is_some_and(|(_, exit)| exit.at(now).is_some());
        let content = match &mut self.modal {
            Some(open) => &mut open.beneath.tree,
            None => &mut self.layer.tree,
        };
        let shown = content.own_surfaces(now);
        let nodes: &[OwnSurface] = if covered { &[] } else { &shown };
        if self.panels.opens(nodes) {
            // A label kept for the next control would stay under the panel.
            self.labels.hide(now, fx);
        }
        let apart = self.panels.sync(nodes, fx);
        self.panels.in_place = shown
            .iter()
            .map(|own| own.id)
            .filter(|id| !apart.contains(id))
            .collect();
        content.set_apart(apart);
    }

    /// A frame of the panel `panel` of the window whose state is in: its
    /// node, painted from the window's tree as last laid out.
    pub(super) fn paint_panel(&mut self, panel: PanelFrame, cx: &mut FrameCx<'_>) {
        let open = &mut self.panels.open;
        let Some(entry) = open.iter_mut().find(|open| open.popup == Some(panel.id)) else {
            return;
        };
        let node = entry.node;
        let shared = Rc::clone(&self.painter);
        let Ok(mut slot) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; panel frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let now = cx.now;
        painter.begin(cx.size, cx.scale as f32, cx.blur_available);
        let tree = &mut self.layer.tree;
        let Some(own) = tree.own_surface(node, now) else {
            // It went since the window's last frame, which closes the popup.
            painter.end();
            return;
        };
        painter.set_ink(true);
        painter.push_state();
        painter.translate(-panel.origin.0, -panel.origin.1);
        tree.paint_apart(painter, now, node);
        painter.pop_state();
        painter.end();
        let card = seen_from(panel.origin, own.card);
        let glass = !own.leaving && own.opacity >= GLASS_FROM;
        if cx.blur_available {
            let region = if glass {
                glass_blur_region(card, own.radius)
            } else {
                Vec::new()
            };
            cx.ctl.set_blur_region(&region);
        }
        if cx.glass_available {
            let plates = if glass {
                tree.plates_apart(node, now)
            } else {
                Vec::new()
            };
            let seen = plates
                .into_iter()
                .map(|(rect, radius)| (seen_from(panel.origin, rect), radius))
                .collect();
            cx.ctl.set_plates(&glass_rects(seen));
        }
        let region = [card];
        cx.ctl
            .set_input_region(if own.leaving { &[] } else { &region });
        if std::mem::take(&mut entry.waits) {
            if let Some(wake) = &self.wake {
                // A loop that is gone has no window to redraw.
                let _ = wake.send(HostMessage::RedrawAll);
            }
        }
    }
}
