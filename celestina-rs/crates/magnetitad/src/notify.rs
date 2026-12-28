//! Posting the phone's notifications to the session's own notification server.
//!
//! The phone's `kdeconnect.notification` becomes an `org.freedesktop.Notifications`
//! notification — the same daemon every desktop app uses — so a phone alert looks
//! native and needs no bespoke UI. The server hands back an id; the daemon keeps
//! the phone-id→server-id map so a later update *replaces* and a cancel
//! *withdraws* the right one. Best-effort: no notification server just means no
//! mirror, never an error.
//!
//! The phone's text is shown as plain text (ADR 0001 §11) whatever the server:
//! a server that announces `body-markup` would read `<a>`, `<img>` or a stray
//! `&` in an SMS as markup, so for such a server the body is escaped first
//! ([`plain_body`]). The summary is never markup under the specification.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use celestina_core::live_hint;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const SERVICE: &str = "org.freedesktop.Notifications";
const OBJECT: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";

/// Post a notification (replacing `replaces_id` if non-zero) with buttons and, when the phone accepts one, an inline reply:
/// `buttons[i]` is offered under the action key `i`, so `ActionInvoked` hands
/// back the index the phone expects. The reply hint is KDE's extension; a
/// server without it shows the buttons and no field.
pub fn post_with(
    connection: &Connection,
    app_name: &str,
    replaces_id: u32,
    summary: &str,
    body: &str,
    buttons: &[String],
    replyable: bool,
) -> Option<u32> {
    let proxy = Proxy::new(connection, SERVICE, OBJECT, INTERFACE).ok()?;
    let keys: Vec<String> = (0..buttons.len()).map(|i| i.to_string()).collect();
    let mut actions: Vec<&str> = Vec::new();
    for (key, label) in keys.iter().zip(buttons) {
        actions.push(key);
        actions.push(label);
    }
    let mut hints: HashMap<&str, Value> = HashMap::new();
    if replyable {
        hints.insert("x-kde-reply-placeholder-text", Value::from("Responder"));
    }
    // Notify(app_name, replaces_id, app_icon, summary, body, actions, hints,
    //        expire_timeout) -> id. -1 timeout leaves it to the server's default.
    let id: u32 = proxy
        .call(
            "Notify",
            &(
                app_name,
                replaces_id,
                "phone",
                summary,
                body,
                actions,
                hints,
                -1i32,
            ),
        )
        .ok()?;
    Some(id)
}

/// `None` when the server does not take live notifications or cannot be
/// asked; otherwise whether it parses markup in bodies.
pub fn live_server(connection: &Connection) -> Option<Option<bool>> {
    let proxy = Proxy::new(connection, SERVICE, OBJECT, INTERFACE).ok()?;
    let capabilities: Vec<String> = proxy.call("GetCapabilities", &()).ok()?;
    let has = |name: &str| capabilities.iter().any(|c| c == name);
    Some(has(live_hint::CAPABILITY).then(|| has("body-markup")))
}

/// The unique name serving notifications now.
pub fn owner(connection: &Connection) -> Option<String> {
    let daemon = zbus::blocking::fdo::DBusProxy::new(connection).ok()?;
    let service = zbus::names::BusName::try_from(SERVICE).ok()?;
    daemon.get_name_owner(service).ok().map(|o| o.to_string())
}

/// Post or replace a live notification with its progress and a cancel button.
pub fn post_live(
    connection: &Connection,
    replaces_id: u32,
    summary: &str,
    body: &str,
    percent: u8,
) -> Option<u32> {
    let proxy = Proxy::new(connection, SERVICE, OBJECT, INTERFACE).ok()?;
    let actions = [live_hint::CANCEL, crate::link_wire::copy::CANCEL];
    let hints: HashMap<&str, Value> = HashMap::from([
        (live_hint::HINT, Value::from(true)),
        ("value", Value::from(i32::from(percent))),
        ("desktop-entry", Value::from("org.celestina.Magnetita")),
    ]);
    proxy
        .call(
            "Notify",
            &(
                crate::link_wire::copy::APP_NAME,
                replaces_id,
                "",
                summary,
                body,
                &actions[..],
                hints,
                0i32,
            ),
        )
        .ok()
}

/// Whether the server interprets markup in a notification's body: the
/// `body-markup` capability. `None` when the server could not be asked.
pub fn parses_body_markup(connection: &Connection) -> Option<bool> {
    let proxy = Proxy::new(connection, SERVICE, OBJECT, INTERFACE).ok()?;
    let capabilities: Vec<String> = proxy.call("GetCapabilities", &()).ok()?;
    Some(capabilities.iter().any(|c| c == "body-markup"))
}

/// `body` as a server that parses markup must receive it to show the text
/// itself: `&`, `<` and `>` escaped. A server without markup gets it as is.
pub fn plain_body(body: &str, server_parses_markup: bool) -> Cow<'_, str> {
    if !server_parses_markup || !body.contains(['&', '<', '>']) {
        return Cow::Borrowed(body);
    }
    let mut escaped = String::with_capacity(body.len() + 16);
    for character in body.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    Cow::Owned(escaped)
}

/// Withdraw a notification by the server id [`post`] returned.
pub fn close(connection: &Connection, id: u32) {
    if let Ok(proxy) = Proxy::new(connection, SERVICE, OBJECT, INTERFACE) {
        let _: Result<(), zbus::Error> = proxy.call("CloseNotification", &(id,));
    }
}

/// The phone-id→server-id map behind replace and withdraw.
///
/// Both halves of every key come from the peer, so this owns the bound and the
/// per-device cleanup rather than leaving them to whoever happens to insert.
#[derive(Default)]
pub struct Mirror {
    /// `<device-id>\0<phone-notification-id>` → freedesktop server id.
    tracked: Mutex<HashMap<String, u32>>,
}

impl Mirror {
    pub fn forget_device(&self, device_id: &str) {
        let prefix = key(device_id, "");
        self.lock().retain(|held, _| !held.starts_with(&prefix));
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, u32>> {
        match self.tracked.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// The key one device's notification is tracked under. The NUL cannot occur in
/// either part, so no pair of device and notification ids can collide.
fn key(device_id: &str, notification_id: &str) -> String {
    format!("{device_id}\u{0}{notification_id}")
}

#[cfg(test)]
mod tests {
    use super::plain_body;

    #[test]
    fn phone_text_reaches_a_markup_server_as_plain_text() {
        let text = "<b>50%</b> off & <a href=\"x\">more</a>";
        assert_eq!(
            plain_body(text, true),
            "&lt;b&gt;50%&lt;/b&gt; off &amp; &lt;a href=\"x\"&gt;more&lt;/a&gt;"
        );
        assert_eq!(
            plain_body(text, false),
            text,
            "a plain server shows it as is"
        );
        assert!(matches!(
            plain_body("nothing to escape", true),
            std::borrow::Cow::Borrowed(_)
        ));
    }
}
