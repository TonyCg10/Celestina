//! xdg-foreign v2: export (the handle of a window, which the file chooser
//! portal takes as its parent, `wayland:<handle>`) and import (parenting a
//! window to another app's window by its handle).
#![forbid(unsafe_code)]

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};

use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{
    globals::GlobalList, protocol::wl_surface::WlSurface, Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::xdg::foreign::zv2::client::{
    zxdg_exported_v2::{self, ZxdgExportedV2},
    zxdg_exporter_v2::ZxdgExporterV2,
    zxdg_imported_v2::{self, ZxdgImportedV2},
    zxdg_importer_v2::ZxdgImporterV2,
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

/// Makes one `zxdg_imported_v2`, typed on the runtime that dispatches it.
type MakeImport = dyn Fn(&ZxdgImporterV2, &str, Arc<AtomicBool>) -> ZxdgImportedV2 + Send + Sync;

/// The bound `zxdg_importer_v2`.
#[derive(Clone)]
pub(crate) struct Importer {
    proxy: ZxdgImporterV2,
    make: Arc<MakeImport>,
}

impl Importer {
    /// `None` when the compositor has no `zxdg_importer_v2`: a window cannot
    /// be parented to another app's window then.
    pub(crate) fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>) -> Option<Self>
    where
        D: Dispatch<ZxdgImporterV2, NoEvents> + Dispatch<ZxdgImportedV2, ImportData> + 'static,
    {
        let qh = qh.clone();
        globals
            .bind::<ZxdgImporterV2, _, _>(&qh, 1..=1, NoEvents)
            .inspect_err(|err| tracing::info!(%err, "no zxdg_importer_v2: no foreign parent"))
            .ok()
            .map(|proxy| Self {
                proxy,
                make: Arc::new(move |importer, handle, dead| {
                    importer.import_toplevel(handle.to_owned(), &qh, ImportData(dead))
                }),
            })
    }
}

/// User data of an imported toplevel: set when the compositor says the
/// handle is dead (the exporter went away or it never was valid).
pub struct ImportData(Arc<AtomicBool>);

impl<D> Dispatch2<ZxdgImportedV2, D> for ImportData {
    fn event(
        &self,
        _: &mut D,
        _: &ZxdgImportedV2,
        event: <ZxdgImportedV2 as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let zxdg_imported_v2::Event::Destroyed = event {
            self.0.store(true, Ordering::Release);
        }
    }
}

/// One live import and how to drop it; dropping it unparents the child.
struct Held {
    dead: Arc<AtomicBool>,
    release: Option<Box<dyn FnOnce()>>,
}

impl Held {
    fn new(dead: Arc<AtomicBool>, release: impl FnOnce() + 'static) -> Self {
        Self {
            dead,
            release: Some(Box::new(release)),
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(release) = self.release.take() {
            release();
        }
    }
}

/// A window's foreign parent: kept for the window's life, replaced by the
/// next one, dropped once the compositor calls the handle dead.
#[derive(Default)]
pub(crate) struct ParentLink {
    importer: Option<Importer>,
    held: Option<Held>,
}

impl ParentLink {
    pub(crate) fn new(importer: Option<Importer>) -> Self {
        Self {
            importer,
            held: None,
        }
    }

    /// Imports `handle` and parents `child` to it; `false` without the
    /// global. A handle the compositor has already called dead (seen on a
    /// dispatch before this call) is dropped, not kept.
    pub(crate) fn set(&mut self, handle: &str, child: &WlSurface) -> bool {
        self.prune();
        let Some(importer) = &self.importer else {
            return false;
        };
        let dead = Arc::new(AtomicBool::new(false));
        let imported = (importer.make)(&importer.proxy, handle, Arc::clone(&dead));
        imported.set_parent_of(child);
        self.replace(Held::new(dead, move || imported.destroy()));
        true
    }

    fn replace(&mut self, held: Held) {
        self.held = Some(held);
    }

    /// Drops the import when the compositor called its handle dead.
    pub(crate) fn prune(&mut self) {
        if self
            .held
            .as_ref()
            .is_some_and(|held| held.dead.load(Ordering::Acquire))
        {
            self.held = None;
        }
    }

    /// Whether a live import is held.
    #[cfg(test)]
    fn is_linked(&mut self) -> bool {
        self.prune();
        self.held.is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use super::*;

    fn held(dead: &Arc<AtomicBool>, released: &Rc<Cell<u32>>) -> Held {
        let released = Rc::clone(released);
        Held::new(Arc::clone(dead), move || released.set(released.get() + 1))
    }

    #[test]
    fn import_without_global_is_false() {
        let mut link = ParentLink::new(None);
        assert!(!link.is_linked());
        assert!(link.importer.is_none() && link.held.is_none());
    }

    #[test]
    fn a_dead_handle_is_dropped() {
        let (dead, released) = (Arc::new(AtomicBool::new(false)), Rc::new(Cell::new(0)));
        let mut link = ParentLink::default();
        link.replace(held(&dead, &released));
        assert!(link.is_linked());
        dead.store(true, Ordering::Release);
        assert!(!link.is_linked());
        assert_eq!(released.get(), 1);
    }

    #[test]
    fn parent_lives_with_the_window() {
        let (dead, released) = (Arc::new(AtomicBool::new(false)), Rc::new(Cell::new(0)));
        let mut link = ParentLink::default();
        link.replace(held(&dead, &released));
        assert!(link.is_linked() && link.is_linked());
        assert_eq!(released.get(), 0);
        let next = Rc::new(Cell::new(0));
        link.replace(held(&dead, &next));
        assert_eq!(released.get(), 1, "a new parent releases the old one");
        drop(link);
        assert_eq!(next.get(), 1, "dropping the window releases its parent");
        assert_eq!(released.get(), 1);
    }
}
