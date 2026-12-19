//! The sctk handler impls of `Runtime`: compositor, output, layer shell,
//! xdg popup, xdg window, seat, keyboard, pointer, background effect and registry. They
//! translate protocol events into runtime calls and end each with a flush.
#![forbid(unsafe_code)]

use std::{rc::Rc, time::Instant};

use smithay_client_toolkit::{
    background_effect::{BackgroundEffectHandler, BackgroundEffectState},
    compositor::CompositorHandler,
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers as SctkModifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        xdg::{
            popup::{Popup, PopupConfigure, PopupHandler},
            window::{Window, WindowConfigure, WindowHandler},
        },
        WaylandSurface,
    },
};
use wayland_client::{
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    Connection, QueueHandle,
};

use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3;

use crate::{
    input::{key_input, key_repeat_input, pointer_input, FocusTarget, InputEvent, Modifiers},
    runtime::{OutputEvent, OutputId, Runtime, Shell, SurfaceId, Target},
    surface::{OutputRef, PreferredScaleSink},
    text_input::TextInputSink,
};

impl<S: Shell> PreferredScaleSink for Runtime<S> {
    fn preferred_scale(&mut self, id: SurfaceId, preferred: u32) {
        if let Some(surface) = self.core.surface_mut(id) {
            surface.set_preferred_scale(preferred);
        }
        self.flush();
    }
}

impl<S: Shell> CompositorHandler for Runtime<S> {
    /// Integer output scale: ignored, `wp_fractional_scale_v1` (required)
    /// drives the scale.
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        done_ms: u32,
    ) {
        let Some(target) = self.core.target_by_wl(surface) else {
            return;
        };
        let id = self.core.surface_at(target).id;
        if let Some(metrics) = &mut self.core.metrics {
            metrics.on_callback(id, std::time::Instant::now(), done_ms);
        }
        if self.core.surface_at(target).pacing_mut().frame_done() {
            self.draw(target);
        } else {
            tracing::trace!(
                surface = id.0,
                "frame callback without redraw request: sleeping"
            );
        }
    }

    /// A window follows the outputs it enters (its name for the product;
    /// the scale comes from `wp_fractional_scale_v1`). The other roles keep
    /// the output they were created on.
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
    ) {
        let name = self.core.output_state.info(output).and_then(|i| i.name);
        tracing::debug!(output = ?name, "surface entered output");
        let Some(info) = self.core.output_info(output) else {
            return;
        };
        if let Some(idx) = self.core.surface_index_by_wl(surface) {
            self.core.surfaces[idx].output_entered(OutputRef {
                id: info.id,
                name: Rc::from(info.name.as_str()),
            });
        }
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
    ) {
        // An output already gone was forgotten by `output_destroyed`.
        let Some(info) = self.core.output_state.info(output) else {
            return;
        };
        if let Some(idx) = self.core.surface_index_by_wl(surface) {
            self.core.surfaces[idx].output_left(OutputId(info.id));
        }
    }
}

impl<S: Shell> OutputHandler for Runtime<S> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.core.output_state
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if let Some(info) = self.core.output_info(&output) {
            tracing::info!(output = %info.name, id = info.id.0, size = ?info.logical_size, scale = info.scale, refresh_mhz = info.refresh_mhz, "output added");
            self.output_event(OutputEvent::Added(info));
        }
    }

    fn update_output(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if let Some(info) = self.core.output_info(&output) {
            tracing::info!(output = %info.name, size = ?info.logical_size, scale = info.scale, refresh_mhz = info.refresh_mhz, "output changed");
            self.output_event(OutputEvent::Changed(info));
        }
    }

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        if let Some(info) = self.core.output_info(&output) {
            tracing::info!(output = %info.name, "output removed");
            self.output_destroyed(info.id);
        }
    }
}

impl<S: Shell> LayerShellHandler for Runtime<S> {
    /// The compositor closed the surface (its output is going away, or it
    /// chose to): the product gets `InputEvent::LayerClosed` on it, then its
    /// popups and the surface are destroyed. When the output is going,
    /// `OutputEvent::Removed` follows.
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if let Some(idx) = self.core.surface_index_by_wl(layer.wl_surface()) {
            let id = self.core.surfaces[idx].id;
            tracing::warn!(surface = id.0, "layer surface closed by the compositor");
            self.core.pending_events.push((id, InputEvent::LayerClosed));
            self.flush();
            self.core.close_popups_of(id);
            self.core.destroy_layer_surface(id);
        }
        self.flush();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        serial: u32,
    ) {
        let Some(idx) = self.core.surface_index_by_wl(layer.wl_surface()) else {
            return;
        };
        tracing::debug!(surface = self.core.surfaces[idx].id.0, size = ?configure.new_size, serial, "configure");
        match self.core.surfaces[idx].configure(configure.new_size, &self.core.egl) {
            Ok(true) => self.draw(Target::Layer(idx)),
            Ok(false) => self.flush(),
            Err(err) => {
                tracing::error!(%err, "cannot create the EGL window, exiting");
                self.core.signal.stop();
            }
        }
    }
}

impl<S: Shell> PopupHandler for Runtime<S> {
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        popup: &Popup,
        config: PopupConfigure,
    ) {
        self.popup_configure(popup, config);
    }

    fn done(&mut self, _: &Connection, _: &QueueHandle<Self>, popup: &Popup) {
        tracing::info!("popup: popup_done from the compositor");
        self.popup_done(popup);
    }
}

impl<S: Shell> WindowHandler for Runtime<S> {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, window: &Window) {
        self.window_close_requested(window);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        window: &Window,
        configure: WindowConfigure,
        _serial: u32,
    ) {
        self.window_configure(window, &configure);
    }
}

impl<S: Shell> SeatHandler for Runtime<S> {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.core.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.core.keyboard.is_none() => {
                // Repeat goes through the toolkit with the compositor's
                // `repeat_info`; it calls this callback, not `repeat_key`.
                let handle = self.core.handle.clone();
                let on_repeat = Box::new(
                    |rt: &mut Runtime<S>, kbd: &wl_keyboard::WlKeyboard, event| {
                        // The timer outlives `release()` (its closure holds
                        // the keyboard): a released keyboard repeats nothing.
                        if rt.core.keyboard.as_ref() == Some(kbd) {
                            rt.key_repeat(event);
                        }
                    },
                );
                match self
                    .core
                    .seat_state
                    .get_keyboard_with_repeat(qh, &seat, None, handle, on_repeat)
                {
                    Ok(keyboard) => self.core.keyboard = Some(keyboard),
                    Err(err) => tracing::warn!(%err, "cannot create the keyboard"),
                }
                // Text input and the selection follow the keyboard focus.
                self.core.text_input.seat_added(&seat, qh);
                self.core.clipboard.seat_added(&seat, qh);
            }
            Capability::Pointer if self.core.pointer.is_none() => {
                match self.core.seat_state.get_pointer(qh, &seat) {
                    Ok(pointer) => {
                        self.core.pointer_added(pointer);
                        // The popup grab goes to the seat whose pointer
                        // pressed.
                        self.core.seat = Some(seat);
                    }
                    Err(err) => tracing::warn!(%err, "cannot create the pointer"),
                }
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => {
                if let Some(keyboard) = self.core.keyboard.take() {
                    keyboard.release();
                }
                self.core.clipboard.seat_removed();
                let events = self.core.text_input.seat_removed();
                self.core.pending_events.extend(events);
                self.flush();
            }
            Capability::Pointer => self.core.pointer_removed(),
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl<S: Shell> KeyboardHandler for Runtime<S> {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        serial: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        let target = self.focus_target(surface);
        let event = self
            .core
            .keyboard_focus
            .enter(target, serial, Instant::now());
        tracing::debug!(focus = ?self.core.keyboard_focus.surface(), "keyboard entered");
        if let (Some(FocusTarget::Layer(id)), Some(event)) = (target, event) {
            self.dispatch_input(id, event);
        }
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        let Some(target) = self.focus_target(surface) else {
            return;
        };
        let popup_grab = matches!(target, FocusTarget::Layer(id) if self.core.has_popup(id));
        if popup_grab {
            // The popup grab moves the keyboard into our own popup: not a
            // focus loss for the page.
            tracing::debug!("keyboard moved into the popup");
        }
        if let (FocusTarget::Layer(id), Some(event)) =
            (target, self.core.keyboard_focus.leave(target, popup_grab))
        {
            self.dispatch_input(id, event);
        }
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        serial: u32,
        event: KeyEvent,
    ) {
        // Before dispatch: Enter on a menu button opens the menu inside this
        // call, grabbing with this serial.
        self.core.grab_serial.key_press(serial);
        self.key_event(event, true, serial);
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        // On a `wl_seat` v10 compositor-side repeat the toolkit calls this;
        // otherwise the repeat reaches the callback given to
        // `get_keyboard_with_repeat`. Both end in `key_repeat`.
        self.key_repeat(event);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        serial: u32,
        event: KeyEvent,
    ) {
        self.key_event(event, false, serial);
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: SctkModifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.core.modifiers = Modifiers::from(&modifiers);
        self.drop_modifiers_changed();
        // The focused surface hears it too: a click reads the held Shift or
        // Ctrl from it (a range or a toggle), and no key event comes with a
        // click.
        self.route_key(InputEvent::Modifiers(self.core.modifiers));
    }
}

impl<S: Shell> Runtime<S> {
    /// The surface a keyboard enter or leave names, if it is one of ours (a
    /// window is told like a layer surface).
    fn focus_target(&self, surface: &wl_surface::WlSurface) -> Option<FocusTarget> {
        match self.core.target_by_wl(surface)? {
            Target::Layer(idx) => Some(FocusTarget::Layer(self.core.surfaces[idx].id)),
            Target::Popup(idx) => Some(FocusTarget::Popup(self.core.popups[idx].surface.id)),
        }
    }

    /// A repeat of the held key: the last press's serial (the toolkit gives
    /// the repeat none) and no new grab serial (the compositor sent no
    /// press). It is its own event, so only code that wants repeats acts.
    fn key_repeat(&mut self, event: KeyEvent) {
        let serial = self.core.grab_serial.key().unwrap_or(0);
        let ev = key_repeat_input(event, self.core.modifiers, serial);
        self.route_key(ev);
    }

    fn key_event(&mut self, event: KeyEvent, pressed: bool, serial: u32) {
        let ev = key_input(event, self.core.modifiers, pressed, serial);
        self.route_key(ev);
    }

    /// Keys go to the open popup first (whether the keyboard is on the
    /// popup or still on its parent), else to the focused surface.
    fn route_key(&mut self, ev: InputEvent) {
        let Some(id) = self.core.keyboard_focus.surface() else {
            return;
        };
        match self.core.popup_for_focus(id) {
            Some(idx) => self.dispatch_popup_input(idx, ev),
            None => self.dispatch_input(id, ev),
        }
    }
}

impl<S: Shell> PointerHandler for Runtime<S> {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if let PointerEventKind::Press { serial, .. } = event.kind {
                self.core.grab_serial.pointer_press(serial);
            }
            let Some(target) = self.core.target_by_wl(&event.surface) else {
                continue;
            };
            if matches!(event.kind, PointerEventKind::Enter { .. }) {
                self.core.pointer_entered();
            }
            let Some(ev) = pointer_input(&event.kind, event.position) else {
                continue;
            };
            match target {
                Target::Layer(idx) => {
                    let id = self.core.surfaces[idx].id;
                    self.dispatch_input(id, ev);
                }
                Target::Popup(idx) => self.dispatch_popup_input(idx, ev),
            }
        }
    }
}

impl<S: Shell> TextInputSink for Runtime<S> {
    fn text_input_event(&mut self, event: zwp_text_input_v3::Event) {
        let surface = match &event {
            zwp_text_input_v3::Event::Enter { surface }
            | zwp_text_input_v3::Event::Leave { surface } => self
                .core
                .target_by_wl(surface)
                .map(|target| self.core.surface_at(target).id),
            _ => None,
        };
        let events = self.core.text_input.event(event, surface);
        self.core.pending_events.extend(events);
        self.flush();
    }
}

impl<S: Shell> BackgroundEffectHandler for Runtime<S> {
    fn background_effect_state(&mut self) -> &mut BackgroundEffectState {
        self.core.blur.state_mut()
    }

    fn update_capabilities(&mut self) {
        tracing::debug!(capabilities = ?self.core.blur.state_mut().capabilities(), "ext_background_effect_v1 capabilities");
    }
}

impl<S: Shell> ProvidesRegistryState for Runtime<S> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.core.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(@<S: Shell> Runtime<S>);
smithay_client_toolkit::delegate_dispatch2!(@<S: Shell> Runtime<S>);
