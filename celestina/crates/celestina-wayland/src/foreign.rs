//! xdg-foreign v2 export: the handle of a window, which the file chooser
//! portal takes as its parent (`wayland:<handle>`).
#![forbid(unsafe_code)]

use std::sync::{Arc, OnceLock};

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{
    globals::GlobalList, protocol::wl_surface::WlSurface, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2::{self, ZxdgExportedV2},
    zxdg_exporter_v2::ZxdgExporterV2,
};

use crate::surface::NoEvents;

/// The bound `zxdg_exporter_v2`.
pub(crate) struct Exporter(ZxdgExporterV2);

impl Exporter {
    /// `None` when the compositor has no `zxdg_exporter_v2`: windows have no
    /// handle then, and a dialog has no parent.
    pub(crate) fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>) -> Option<Self>
    where
        D: Dispatch<ZxdgExporterV2, NoEvents> + 'static,
    {
        globals
            .bind::<ZxdgExporterV2, _, _>(qh, 1..=1, NoEvents)
            .inspect_err(|err| tracing::info!(%err, "no zxdg_exporter_v2: dialogs have no parent"))
            .ok()
            .map(Self)
    }

    /// Exports the toplevel on `surface`; its handle arrives with the next
    /// dispatch.
    pub(crate) fn export<D>(&self, surface: &WlSurface, qh: &QueueHandle<D>) -> Exported
    where
        D: Dispatch<ZxdgExportedV2, ExportData> + 'static,
    {
        let slot = Arc::new(OnceLock::new());
        let proxy = self
            .0
            .export_toplevel(surface, qh, ExportData(Arc::clone(&slot)));
        Exported { proxy, slot }
    }
}

/// User data of an exported toplevel: where its handle is kept.
pub struct ExportData(Arc<OnceLock<String>>);

/// A window's export; dropping it revokes the handle.
pub(crate) struct Exported {
    proxy: ZxdgExportedV2,
    slot: Arc<OnceLock<String>>,
}

impl Exported {
    /// The handle, once the compositor has sent it.
    pub(crate) fn handle(&self) -> Option<&str> {
        self.slot.get().map(String::as_str)
    }
}

impl Drop for Exported {
    fn drop(&mut self) {
        self.proxy.destroy();
    }
}

impl<D> Dispatch2<ZxdgExportedV2, D> for ExportData {
    fn event(
        &self,
        _: &mut D,
        _: &ZxdgExportedV2,
        event: <ZxdgExportedV2 as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let zxdg_exported_v2::Event::Handle { handle } = event {
            // The protocol sends it once.
            let _ = self.0.set(handle);
        }
    }
}
