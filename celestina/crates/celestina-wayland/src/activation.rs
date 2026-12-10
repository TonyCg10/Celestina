//! Window activation through `xdg_activation_v1`, which is optional: a
//! window asks the compositor for a token (with the seat and the serial of
//! the last key or button press when there is one, its surface and its
//! application id) and, when the token arrives, activates its own surface
//! with it. Whether the compositor then focuses the window or only marks it
//! urgent is the compositor's decision. Without the global nothing is sent.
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

use crate::runtime::{Core, Runtime, Shell, SurfaceId};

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

    /// Asks for a token for window `id` on `surface`. The token comes back
    /// through [`ActivationHandler::new_token`] with `id`.
    fn request<D>(
        &self,
        qh: &QueueHandle<D>,
        id: SurfaceId,
        surface: &WlSurface,
        app_id: &str,
        seat_and_serial: Option<(WlSeat, u32)>,
    ) where
        D: ActivationHandler<RequestUdata = SurfaceId>
            + Dispatch<XdgActivationTokenV1, RequestData<SurfaceId>>
            + 'static,
    {
        let Some(state) = &self.state else {
            tracing::debug!(
                surface = id.0,
                "activation: no xdg_activation_v1, nothing sent"
            );
            return;
        };
        tracing::info!(
            surface = id.0,
            with_serial = seat_and_serial.is_some(),
            "activation: token requested"
        );
        state.request_token(
            qh,
            RequestData {
                app_id: Some(app_id.to_owned()),
                seat_and_serial,
                surface: Some(surface.clone()),
                udata: id,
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
        let seat_and_serial = match (&self.seat, self.focused_serial()) {
            (Some(seat), Some(serial)) => Some((seat.clone(), serial)),
            _ => None,
        };
        self.activation
            .request(&self.qh, id, surface.wl_surface(), app_id, seat_and_serial);
    }
}

impl<S: Shell> ActivationHandler for Runtime<S> {
    type RequestUdata = SurfaceId;

    /// The token for a window: it activates the window's own surface, if
    /// the window is still there; a window destroyed meanwhile gets nothing.
    fn new_token(&mut self, token: String, data: &RequestData<SurfaceId>) {
        let id = data.udata;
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
