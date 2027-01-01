//! The portal file chooser's windows inside the app: requests, the second
//! windows' events, and the asks of the pickers carried out on the host.

use std::time::Instant;

use celestina_app::{AppCx, Key, TickCx, UiEvent, View, ViewCx, WindowId};
use celestina_ui::ListKey;
use siderita_parts::{navigation, pick::Request};

use super::Siderita;
use crate::picker::{
    window::{self, Fx, NAME_FIELD},
    Ask,
};
use crate::window::bar;
use siderita_parts::ops::disk::DiskWork;

impl Siderita {
    /// A request arrived from the portal.
    pub(super) fn pick_requested(&mut self, request: Request, now: Instant) {
        self.pickers.io.offset = self.window.utc_offset;
        self.pickers.request(
            request,
            self.window.side.clone(),
            &self.home,
            self.window.show_hidden,
            now,
        );
    }

    pub(super) fn pick_withdrawn(&mut self, token: &str) {
        self.pickers.withdraw(token);
    }

    /// Carries out what the pickers asked for the host.
    pub(super) fn pick_flush(&mut self, cx: &mut AppCx<'_>) {
        for ask in self.pickers.take_asks() {
            match ask {
                Ask::Open {
                    token,
                    spec,
                    parent,
                } => {
                    let id = cx.open_window(spec);
                    if let Some(handle) = parent {
                        cx.set_window_parent(id, &handle);
                    }
                    self.pickers.bound(&token, id);
                }
                Ask::Close(token) => {
                    if let Some(id) = self.pickers.unbind(&token) {
                        cx.close_window(id);
                    }
                }
            }
        }
    }

    /// An effect of an event on window `id`, put to the host.
    fn pick_apply(&mut self, id: WindowId, fx: Fx, cx: &mut AppCx<'_>) {
        if let Some((anchor, items)) = fx.menu {
            cx.open_menu(anchor, items);
        }
        if fx.redraw {
            cx.redraw();
        }
        if let Some(key) = fx.focus {
            cx.focus(key);
        }
        if fx.clear_search {
            cx.set_field_text(bar::SEARCH_FIELD, "");
        }
        if let Some(device) = fx.mount {
            self.pick_mount(&device);
        }
        if fx.view_changed {
            if let (Some(dir), Some(app)) = (
                self.config.clone(),
                self.pickers.get(id).map(|p| p.request.app_id.clone()),
            ) {
                self.pickers.remember(&dir, &app);
            }
        }
        self.pick_flush(cx);
    }

    /// A volume the picker asked to mount: mounted, not opened in the main
    /// window; the picker follows once the panel shows it mounted.
    fn pick_mount(&mut self, device: &str) {
        if self.devices.busy {
            return;
        }
        let Some(volume) = super::devices::find_volume(&self.devices.volumes, device) else {
            return;
        };
        let path = volume.object_path.clone();
        self.run_disk(DiskWork::Mount { path, open: false });
    }

    /// A shortcut pressed in window `id`: the picker's own keys only; none
    /// while a field has the keys.
    pub(super) fn pick_shortcut(&mut self, id: WindowId, key: u16, cx: &mut AppCx<'_>) {
        if cx.field_focused() && key != navigation::EDIT_PATH {
            return;
        }
        let fx = self.pickers.get_mut(id).map(|picker| picker.shortcut(key));
        if let Some(fx) = fx {
            self.pick_apply(id, fx, cx);
        }
    }

    /// What the field and the focus of window `id` still have to take.
    fn pick_sync(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        let Some(picker) = self.pickers.get_mut(id) else {
            return;
        };
        if let Some(text) = picker.name_pending.clone() {
            if cx.set_field_text(NAME_FIELD, &text) {
                picker.name_pending = None;
            }
        }
        if picker.focus_pending {
            picker.focus_pending = false;
            cx.focus(first_focus(picker.request.mode));
        }
    }

    pub(super) fn pick_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.pickers.get(id).map(|picker| picker.view(cx))
    }

    pub(super) fn pick_modal(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.pickers.get(id).and_then(|picker| picker.modal(cx))
    }

    pub(super) fn pick_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        let held = cx.modifiers();
        if let UiEvent::FieldChanged(field) = &ev {
            if *field == NAME_FIELD {
                if let Some(text) = cx.field_text(NAME_FIELD).map(str::to_owned) {
                    if let Some(picker) = self.pickers.get_mut(id) {
                        picker.set_name(&text);
                    }
                }
                cx.redraw();
                return;
            }
        }
        if let UiEvent::FieldChanged(field) = &ev {
            if *field == bar::SEARCH_FIELD {
                let text = cx.field_text(bar::SEARCH_FIELD).unwrap_or("").to_owned();
                if let Some(picker) = self.pickers.get_mut(id) {
                    picker.search_edited(text, now);
                }
                cx.redraw();
                return;
            }
        }
        if let UiEvent::Activate(key) = &ev {
            if *key == bar::path_field_key() {
                let text = cx.field_text(bar::PATH_FIELD).unwrap_or("").to_owned();
                let fx = self
                    .pickers
                    .event(id, |picker, io| picker.typed(&text, io, now));
                if let Some(fx) = fx {
                    self.pick_apply(id, fx, cx);
                }
                self.pick_sync(id, cx);
                return;
            }
        }
        // The picker is told a Space apart from Enter: in the middle of a
        // name typed on the list it is a character, not the answer.
        let ev = match ev {
            UiEvent::Activate(key)
                if key == crate::window::views::list_key()
                    && cx.key_pressed().is_some_and(|(keysym, _)| keysym == 0x20) =>
            {
                UiEvent::Key(key, ListKey::Char(' '), Default::default())
            }
            other => other,
        };
        let fx = self.pickers.event(id, |picker, io| {
            picker.held = celestina_ui::KeyMods {
                shift: held.shift,
                ctrl: held.ctrl,
            };
            picker.event(&ev, io, now)
        });
        if let Some(fx) = fx {
            self.pick_apply(id, fx, cx);
        }
        self.pick_sync(id, cx);
    }

    pub(super) fn pick_menu(&mut self, id: WindowId, index: usize, cx: &mut AppCx<'_>) {
        let fx = self
            .pickers
            .event(id, |picker, _| picker.menu_picked(index));
        if let Some(fx) = fx {
            self.pick_apply(id, fx, cx);
        }
    }

    /// Escape or a click on the scrim over a question.
    pub(super) fn pick_dismissed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        let fx = self.pickers.event(id, |picker, _| picker.dismissed());
        if let Some(fx) = fx {
            self.pick_apply(id, fx, cx);
        }
    }

    /// The compositor asked to close window `id`: the request is cancelled.
    pub(super) fn pick_close_requested(&mut self, id: WindowId) -> bool {
        if let Some(picker) = self.pickers.get_mut(id) {
            picker.cancel();
        }
        true
    }

    pub(super) fn pick_closed(&mut self, id: WindowId) {
        self.pickers.closed(id);
    }

    pub(super) fn pick_tick(&mut self, id: WindowId, cx: &mut TickCx<'_>) {
        self.pickers.tick(id, cx);
    }
}

fn first_focus(mode: siderita_parts::pick::Mode) -> Key {
    if mode == siderita_parts::pick::Mode::Save {
        window::name_key()
    } else {
        crate::window::views::list_key()
    }
}
