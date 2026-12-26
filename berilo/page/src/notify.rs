//! Page notifications to the session's notification server
//! (`org.freedesktop.Notifications`), as plain text (threat model 5.6).
//! Blocking: call from a worker. No server means no notification.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use zbus::{
    blocking::{connection, Proxy},
    zvariant::Value,
};

const SERVICE: &str = "org.freedesktop.Notifications";
const OBJECT: &str = "/org/freedesktop/Notifications";
const APP: &str = "Berilo";
/// A server that does not answer a call within this ends the post.
const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Posts in flight at once; one past this cap is dropped, not queued.
const MAX_IN_FLIGHT: usize = 4;

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Releases its slot when the post ends, however it ends.
struct Slot;

impl Slot {
    fn take() -> Option<Self> {
        IN_FLIGHT
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_IN_FLIGHT).then_some(n + 1)
            })
            .ok()
            .map(|_| Self)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Posts one notification with `icon` on a thread of its own; dropped when
/// [`MAX_IN_FLIGHT`] posts are already waiting on the server.
pub fn post_detached(icon: &'static str, title: String, body: String) {
    let Some(slot) = Slot::take() else { return };
    let _ = std::thread::Builder::new()
        .name("berilo-notify".to_owned())
        .spawn(move || {
            let _slot = slot;
            post(icon, &title, &body)
        });
}

/// The body as a server that reads markup must get it to show the text
/// itself.
pub fn plain(body: &str, markup: bool) -> String {
    if !markup {
        return body.to_owned();
    }
    body.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Posts one notification; `false` when no server took it in time.
pub fn post(icon: &str, title: &str, body: &str) -> bool {
    let Ok(connection) = connection::Builder::session()
        .map(|b| b.method_timeout(CALL_TIMEOUT))
        .and_then(|b| b.build())
    else {
        return false;
    };
    let Ok(proxy) = Proxy::new(&connection, SERVICE, OBJECT, SERVICE) else {
        return false;
    };
    let markup = proxy
        .call::<_, _, Vec<String>>("GetCapabilities", &())
        .map(|caps| caps.iter().any(|c| c == "body-markup"))
        // Unknown: escape, so markup is never read.
        .unwrap_or(true);
    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Value> = HashMap::new();
    proxy
        .call::<_, _, u32>(
            "Notify",
            &(
                APP,
                0u32,
                icon,
                title,
                plain(body, markup),
                actions,
                hints,
                -1i32,
            ),
        )
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_escaped_for_servers_that_read_it() {
        assert_eq!(
            plain("<a href=x>&</a>", true),
            "&lt;a href=x&gt;&amp;&lt;/a&gt;"
        );
        assert_eq!(plain("<b>", false), "<b>");
    }

    #[test]
    fn posts_in_flight_are_capped() {
        let held: Vec<Slot> = std::iter::from_fn(Slot::take)
            .take(MAX_IN_FLIGHT + 1)
            .collect();
        assert!(held.len() <= MAX_IN_FLIGHT);
        assert!(Slot::take().is_none(), "full");
        drop(held);
        assert!(Slot::take().is_some(), "a slot freed");
    }
}
