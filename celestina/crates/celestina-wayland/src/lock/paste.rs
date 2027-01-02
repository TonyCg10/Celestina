//! Paste on the lock screen: reading the clipboard's text into the password
//! field. Read only: nothing here creates a source or sets a selection, so a
//! locked session offers nothing to anyone.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    io,
    os::fd::{AsFd, OwnedFd},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Instant,
};

use calloop::channel::Sender;
use smithay_client_toolkit::dispatch2::Dispatch2;
use wayland_client::{
    backend::ObjectData,
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::WlDataDeviceManager,
        wl_data_offer::{self, WlDataOffer},
        wl_seat::WlSeat,
    },
    Connection, Proxy, QueueHandle,
};

use super::{handlers::LockRuntime, LockShell};
use crate::paste_read::{read_bounded, text_of, PASTE_DEADLINE, TEXT_MIME};

/// The most bytes read: far more than the longest password the verifier takes,
/// so a longer clipboard is refused by the field instead of cut to fit.
const MAX_BYTES: usize = 4096;

/// The seat's data device, the current selection and the read in flight.
pub(crate) struct Paste {
    manager: Option<WlDataDeviceManager>,
    device: Option<WlDataDevice>,
    selection: Option<WlDataOffer>,
    reading: bool,
    done: Sender<Option<String>>,
}

impl Paste {
    pub(super) fn new(manager: Option<WlDataDeviceManager>, done: Sender<Option<String>>) -> Self {
        Self {
            manager,
            device: None,
            selection: None,
            reading: false,
            done,
        }
    }

    pub(super) fn seat_added<S: LockShell>(
        &mut self,
        seat: &WlSeat,
        qh: &QueueHandle<LockRuntime<S>>,
    ) {
        if let (Some(manager), None) = (&self.manager, &self.device) {
            self.device = Some(manager.get_data_device(seat, qh, DeviceTag));
        }
    }

    pub(super) fn seat_removed(&mut self) {
        self.device = None;
        self.replace(None);
    }

    fn replace(&mut self, offer: Option<WlDataOffer>) {
        if let Some(old) = std::mem::replace(&mut self.selection, offer) {
            old.destroy();
        }
    }

    /// Starts reading the selection's text on a worker, never on the loop.
    /// Nothing happens without one, or while a read is in flight.
    pub(super) fn read(&mut self, conn: &Connection) {
        if self.reading {
            return;
        }
        let Some(offer) = self.selection.as_ref().filter(|offer| {
            offer
                .data::<OfferTag>()
                .is_some_and(|tag| tag.text.load(Ordering::Relaxed))
        }) else {
            tracing::debug!("paste: no text on the clipboard");
            return;
        };
        let (reader, writer) = match io::pipe() {
            Ok(pipe) => pipe,
            Err(err) => {
                tracing::warn!(%err, "paste: cannot make the pipe");
                return;
            }
        };
        offer.receive(TEXT_MIME.to_owned(), writer.as_fd());
        // The owner only writes once the request reaches it, and our end of
        // the pipe must be closed for the read to end.
        if let Err(err) = conn.flush() {
            tracing::warn!(%err, "paste: cannot flush the receive request");
        }
        drop(writer);
        let mut file = File::from(OwnedFd::from(reader));
        let done = self.done.clone();
        let spawned = thread::Builder::new()
            .name("celestina-paste".into())
            .spawn(move || {
                let deadline = Instant::now() + PASTE_DEADLINE;
                let never = AtomicBool::new(false);
                let result = read_bounded(&mut file, MAX_BYTES, deadline, &never);
                // A loop that is gone has no field to paste into.
                let _ = done.send(text_of(result));
            });
        match spawned {
            Ok(_) => self.reading = true,
            Err(err) => tracing::warn!(%err, "paste: cannot start the reader"),
        }
    }

    pub(super) fn finished(&mut self) {
        self.reading = false;
    }
}

/// User data of the data device.
struct DeviceTag;

impl<S: LockShell> Dispatch2<WlDataDevice, LockRuntime<S>> for DeviceTag {
    fn event(
        &self,
        rt: &mut LockRuntime<S>,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &Connection,
        _: &QueueHandle<LockRuntime<S>>,
    ) {
        match event {
            wl_data_device::Event::Selection { id } => rt.paste_mut().replace(id),
            // A drag over the lock surface is nothing the lock takes.
            wl_data_device::Event::Enter { id: Some(id), .. } => id.destroy(),
            _ => {}
        }
    }

    fn event_created_child(_: u16, qh: &QueueHandle<LockRuntime<S>>) -> Arc<dyn ObjectData> {
        // `data_offer` is the only event of the device that creates an object.
        qh.make_data::<WlDataOffer, _>(OfferTag::default())
    }
}

/// User data of an offer: whether it names the text type.
#[derive(Default)]
struct OfferTag {
    text: AtomicBool,
}

impl<S: LockShell> Dispatch2<WlDataOffer, LockRuntime<S>> for OfferTag {
    fn event(
        &self,
        _: &mut LockRuntime<S>,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &Connection,
        _: &QueueHandle<LockRuntime<S>>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if mime_type == TEXT_MIME {
                self.text.store(true, Ordering::Relaxed);
            }
        }
    }
}
