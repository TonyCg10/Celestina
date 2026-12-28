//! Logitech receiver: kinds by product id, the slot scan request and the connection notice.
use crate::error::HidppError;
use crate::link::Link;
use crate::message::{self, Event, RECEIVER_SLOT, REPORT_LONG, REPORT_SHORT};
use crate::transport::Transport;

/// HID++ 1.0 register whose write makes the receiver announce every paired device.
/// Fact: Solaar, lib/logitech_receiver/receiver.py notify_devices (register `RECEIVER_CONNECTION`
/// 0x02, value 0x02).
const REG_CONNECTION: u8 = 0x02;
/// HID++ 1.0 notification flags: wireless notices (`0x000100`) and software present
/// (`0x000800`), high byte first. A receiver forgets them when it loses power, and
/// without them the slot scan announces nothing.
/// Facts: Solaar, lib/logitech_receiver/hidpp10_constants.py; Linux
/// `drivers/hid/hid-logitech-dj.c`, `logi_dj_recv_switch_to_dj_mode`.
const REG_NOTIFICATIONS: u8 = 0x00;
const NOTIFY_WIRELESS: [u8; 3] = [0x00, 0x09, 0x00];
/// Notice sub-ids. Fact: Solaar, lib/logitech_receiver/common.py Notification.
const NOTICE_UNPAIRED: u8 = 0x40;
const NOTICE_CONNECTION: u8 = 0x41;
/// Receivers pair up to six devices.
pub const SLOTS: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverKind {
    Bolt,
    Unifying,
}

impl ReceiverKind {
    /// Logitech receivers by USB product id: Bolt `c548`; Unifying `c52b`, `c532`.
    /// Fact: Solaar, lib/logitech_receiver/base_usb.py.
    pub fn from_product(product: u16) -> Option<ReceiverKind> {
        match product {
            0xc548 => Some(ReceiverKind::Bolt),
            0xc52b | 0xc532 => Some(ReceiverKind::Unifying),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiverEvent {
    /// A paired device's link is up; `wpid` is its wireless product id.
    SlotConnected { slot: u8, wpid: u16 },
    /// The device's link dropped, or it was unpaired.
    SlotGone(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receiver {
    kind: ReceiverKind,
}

impl Receiver {
    pub fn new(kind: ReceiverKind) -> Receiver {
        Receiver { kind }
    }

    pub fn kind(&self) -> ReceiverKind {
        self.kind
    }

    /// The short register write that asks for a connection notice per paired slot.
    pub fn ask_for_slots(&self) -> [u8; 7] {
        message::register_write(RECEIVER_SLOT, REG_CONNECTION, [0x02, 0, 0])
    }

    /// Switches the receiver's connection notices on, then asks for one per paired slot.
    pub fn request_slots<T: Transport>(&self, link: &mut Link<T>) -> Result<(), HidppError> {
        link.write_register(RECEIVER_SLOT, REG_NOTIFICATIONS, NOTIFY_WIRELESS)?;
        link.write_register(RECEIVER_SLOT, REG_CONNECTION, [0x02, 0, 0])
    }

    pub fn on_report(&self, report: &[u8]) -> Option<ReceiverEvent> {
        let event = Event::from_report(report)?;
        self.on_event(&event)
    }

    /// Connection notice `[id, slot, 0x41, protocol, flags, wpid low, wpid high]`: flag bit 0x40
    /// set means the link is not established. Notice `0x40` with protocol `0x02` is an unpair.
    /// Fact: Solaar, lib/logitech_receiver/notifications.py `_process_hidpp10_notification`
    /// (wpid is bytes 2 and 1 of the data, link flag `0x40` of byte 0).
    pub fn on_event(&self, event: &Event) -> Option<ReceiverEvent> {
        let r = event.raw();
        if (r[0] != REPORT_SHORT && r[0] != REPORT_LONG) || r.len() < 7 {
            return None;
        }
        let slot = r[1];
        if !(1..=SLOTS).contains(&slot) {
            return None;
        }
        match r[2] {
            NOTICE_CONNECTION if r[3] > 0 => {
                if r[4] & 0x40 != 0 {
                    Some(ReceiverEvent::SlotGone(slot))
                } else {
                    Some(ReceiverEvent::SlotConnected {
                        slot,
                        wpid: u16::from_be_bytes([r[6], r[5]]),
                    })
                }
            }
            NOTICE_UNPAIRED if r[3] == 0x02 => Some(ReceiverEvent::SlotGone(slot)),
            _ => None,
        }
    }
}
