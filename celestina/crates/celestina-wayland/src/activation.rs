//! Window activation through `xdg_activation_v1`, which is optional: a
//! window asks the compositor for a token (with the seat and the serial of
//! the last key or button press when there is one, its surface and its
//! application id) and, when the token arrives, activates its own surface
//! with it. Whether the compositor then focuses the window or only marks it
//! urgent is the compositor's decision. Without the global nothing is sent.
//! A surface may also ask for a launch token for another app it starts
//! (`XDG_ACTIVATION_TOKEN`, a portal's chosen app); that token comes back
//! to the surface as `InputEvent::LaunchToken`.
#![forbid(unsafe_code)]

use smithay_client_toolkit::{
    activation::{ActivationHandler, ActivationState, RequestData},
    globals::{GlobalData, ProvidesBoundGlobal},
};
use wayland_client::{
    globals::GlobalList,
    protocol::{wl_seat::WlSeat, wl_surface::WlSurface},
    Dispatch, QueueHandle,
};
use wayland_protocols::xdg::activation::v1::client::{
    xdg_activation_token_v1::XdgActivationTokenV1, xdg_activation_v1::XdgActivationV1,
};

use crate::{
    input::InputEvent,
    runtime::{Core, Runtime, Shell, SurfaceId},
};

/// What a token was asked for (`pub` only as the handler's request data;
/// the module is private).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenUse {
    /// To activate this window's own surface.
    Activate(SurfaceId),
    /// For another app, handed back to `surface` under `id`.
    Launch { surface: SurfaceId, id: u64 },
}

/// The bound `xdg_activation_v1`, when the compositor has one.
pub(crate) struct Activation {
    state: Option<ActivationState>,
}

impl Activation {
    /// Binds the global; without it every activation request is a no-op.
    pub(crate) fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>) -> Self
    where
        D: Dispatch<XdgActivationV1, GlobalData> + 'static,
    {
        let state = ActivationState::bind(globals, qh)
            .inspect_err(|err| {
                tracing::info!(%err, "no xdg_activation_v1: request_activation is a no-op");
            })
            .ok();
        Self { state }
    }

    /// The answer to a launch-token request `id` when there is no global
    /// to ask: no token, at once. `None` while the global is bound.
    pub(crate) fn unbound_launch_answer(&self, id: u64) -> Option<InputEvent> {
        self.state
            .is_none()
            .then_some(InputEvent::LaunchToken { id, token: None })
    }

    /// Asks for a token for `use_` on `surface`. The token comes back
    /// through [`ActivationHandler::new_token`] with `use_`.
    fn request<D>(
        &self,
        qh: &QueueHandle<D>,
        use_: TokenUse,
        surface: &WlSurface,
        app_id: &str,
        seat_and_serial: Option<(WlSeat, u32)>,
    ) where
        D: ActivationHandler<RequestUdata = TokenUse>
            + Dispatch<XdgActivationTokenV1, RequestData<TokenUse>>
            + 'static,
    {
        let Some(state) = &self.state else {
            tracing::debug!(?use_, "activation: no xdg_activation_v1, nothing sent");
            return;
        };
        tracing::info!(
            ?use_,
            with_serial = seat_and_serial.is_some(),
            "activation: token requested"
        );
        state.request_token(
            qh,
            RequestData {
                app_id: Some(app_id.to_owned()),
                seat_and_serial,
                surface: Some(surface.clone()),
                udata: use_,
            },
        );
    }

    /// Destroys the global at exit.
    pub(crate) fn destroy(&mut self) {
        if let Some(global) = self.state.take().and_then(|s| s.bound_global().ok()) {
            global.destroy();
        }
    }
}

impl<S: Shell> Core<S> {
    /// Applies an activation request of window `id`: a token is asked for
    /// with the seat and the newest key or button press serial while the
    /// client holds the keyboard ([`Core::focused_serial`]), else without.
    /// A surface that is gone or is not a window asks for nothing.
    pub(crate) fn request_activation(&self, id: SurfaceId) {
        let Some(surface) = self.surface_index(id).map(|idx| &self.surfaces[idx]) else {
            return;
        };
        let Some(app_id) = surface.app_id() else {
            return;
        };
        self.activation.request(
            &self.qh,
            TokenUse::Activate(id),
            surface.wl_surface(),
            app_id,
            self.seat_and_serial(),
        );
    }

    /// Applies the launch-token request `launch` of surface `id` for
    /// `app_id`, with the seat and serial as [`Core::request_activation`].
    /// Without the global, or when the surface is gone, the surface (if
    /// still there) gets its `InputEvent::LaunchToken` with no token.
    pub(crate) fn request_launch_token(&mut self, id: SurfaceId, launch: u64, app_id: &str) {
        if let Some(answer) = self.activation.unbound_launch_answer(launch) {
            self.pending_events.push((id, answer));
            return;
        }
        let Some(surface) = self.surface_index(id).map(|idx| &self.surfaces[idx]) else {
            return;
        };
        self.activation.request(
            &self.qh,
            TokenUse::Launch {
                surface: id,
                id: launch,
            },
            surface.wl_surface(),
            app_id,
            self.seat_and_serial(),
        );
    }

    fn seat_and_serial(&self) -> Option<(WlSeat, u32)> {
        match (&self.seat, self.focused_serial()) {
            (Some(seat), Some(serial)) => Some((seat.clone(), serial)),
            _ => None,
        }
    }
}

impl<S: Shell> ActivationHandler for Runtime<S> {
    type RequestUdata = TokenUse;

    /// The token for a window activates the window's own surface, if the
    /// window is still there; a window destroyed meanwhile gets nothing. A
    /// launch token goes to the surface that asked, as an event.
    fn new_token(&mut self, token: String, data: &RequestData<TokenUse>) {
        let id = match data.udata {
            TokenUse::Activate(id) => id,
            TokenUse::Launch { surface, id } => {
                tracing::info!(surface = surface.0, "activation: launch token arrived");
                let event = InputEvent::LaunchToken {
                    id,
                    token: Some(token),
                };
                self.dispatch_input(surface, event);
                return;
            }
        };
        let Some(surface) = self
            .core
            .surface_index(id)
            .map(|idx| &self.core.surfaces[idx])
            .filter(|surface| surface.is_window())
        else {
            tracing::info!(
                surface = id.0,
                "activation: token for a window that is gone"
            );
            return;
        };
        let Some(state) = &self.core.activation.state else {
            return;
        };
        tracing::info!(surface = id.0, "activation: token arrived, activating");
        state.activate::<Self>(surface.wl_surface(), token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_global_answers_none() {
        let activation = Activation { state: None };
        assert_eq!(
            activation.unbound_launch_answer(7),
            Some(InputEvent::LaunchToken { id: 7, token: None })
        );
    }

    #[test]
    fn a_launch_token_stays_out_of_logs() {
        let event = InputEvent::LaunchToken {
            id: 3,
            token: Some("secret-token-9".to_owned()),
        };
        let printed = format!("{event:?} {event:#?}");
        assert!(!printed.contains("secret-token-9"), "{printed}");
        assert!(printed.contains("<redacted>"), "{printed}");
    }
}
