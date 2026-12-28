//! Which senders of live notifications are still on the bus: one
//! `NameOwnerChanged` subscription for all of them, and the check that covers
//! a sender gone before its `Notify` was handled.

use std::sync::{atomic::AtomicBool, Arc};

use zbus::blocking::{fdo::DBusProxy, Connection, MessageIterator};
use zbus::message::Type;
use zbus::names::BusName;
use zbus::MatchRule;

use crate::bus_signal::{name_owner_change, BUS_DRIVER};
use crate::providers::Worker;

/// The names released in one burst that wait for the reader. A full queue
/// holds the connection's socket back until it has read some.
const QUEUE: usize = 256;

/// Calls `gone` with each name that leaves the bus, on a thread of its own
/// that ends when `connection` is closed.
///
/// # Errors
///
/// The refused subscription, or the failure to start the thread.
pub fn watch(
    connection: &Connection,
    gone: impl Fn(&str) + Send + 'static,
) -> zbus::Result<Worker> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS_DRIVER)?
        .interface(BUS_DRIVER)?
        .member("NameOwnerChanged")?
        // The new owner: none.
        .arg(2, "")?
        .build();
    let messages = MessageIterator::for_match_rule(rule, connection, Some(QUEUE))?;
    let stop = Arc::new(AtomicBool::new(false));
    let worker = Worker::spawn("notification-owners", &stop, move || {
        for message in messages {
            let Ok(message) = message else { return };
            if let Some(change) = name_owner_change(&message).filter(|c| c.new_owner.is_empty()) {
                gone(&change.name);
            }
        }
    })?;
    Ok(worker)
}

/// Whether `name` is still on the bus. A bus that does not answer counts as a
/// yes: the subscription is what ends an activity.
pub fn is_on_bus(connection: &Connection, name: &str) -> bool {
    let Ok(name) = BusName::try_from(name) else {
        return false;
    };
    match DBusProxy::new(connection).and_then(|bus| Ok(bus.name_has_owner(name)?)) {
        Ok(owned) => owned,
        Err(err) => {
            tracing::debug!(%err, "asking the bus for the sender of a live notification");
            true
        }
    }
}
