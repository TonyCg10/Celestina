//! `org.freedesktop.impl.portal.AppChooser` and its `Request` object: each
//! call becomes a [`Message::Choose`] and waits for the window's answer; only
//! the owner of `org.freedesktop.portal.Desktop` may call.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

use siderita_parts::{
    chooser::{bounded, valid_id, Choice, ChooseAnswer, ChooseRequest},
    pick::Answered,
};
use zbus::{
    message::Header,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

use crate::{
    app::Message,
    services::{deliver, Post},
};

const RESPONSE_SUCCESS: u32 = 0;
const RESPONSE_CANCELLED: u32 = 1;
/// The front-end whose calls are obeyed.
const PORTAL_FRONT_END: &str = "org.freedesktop.portal.Desktop";
/// Longest `uri` or `activation_token` kept, in bytes.
const MAX_URI_BYTES: usize = 2048;
const MAX_TOKEN_BYTES: usize = 256;

type Options = HashMap<String, OwnedValue>;
type Reply = (u32, Options);

/// The unique name that owns [`PORTAL_FRONT_END`], kept current off the loop.
#[derive(Clone, Default)]
pub struct OwnerWatch(Arc<Mutex<Option<String>>>);

impl OwnerWatch {
    /// An owner that is already known (tests).
    pub fn fixed(name: &str) -> OwnerWatch {
        OwnerWatch(Arc::new(Mutex::new(Some(name.to_owned()))))
    }

    fn set(&self, owner: Option<String>) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = owner;
        }
    }

    fn cached(&self) -> Option<String> {
        self.0.lock().ok().and_then(|slot| slot.clone())
    }

    /// Follows `NameOwnerChanged` on a thread of its own until the connection
    /// closes.
    pub fn follow(&self, connection: &zbus::blocking::Connection) {
        let (watch, connection) = (self.clone(), connection.clone());
        let spawned = std::thread::Builder::new()
            .name("appchooser-owner".to_owned())
            .spawn(move || watch.run(&connection));
        if spawned.is_err() {
            eprintln!("siderita: the portal owner watch did not start");
        }
    }

    fn run(&self, connection: &zbus::blocking::Connection) {
        let Ok(name) = zbus::names::BusName::try_from(PORTAL_FRONT_END) else {
            return;
        };
        let Ok(bus) = zbus::blocking::fdo::DBusProxy::new(connection) else {
            return;
        };
        // Subscribe first, then ask, so no change falls between the two.
        let Ok(changes) = bus.receive_name_owner_changed_with_args(&[(0, PORTAL_FRONT_END)]) else {
            return;
        };
        self.set(bus.get_name_owner(name).ok().map(|owner| owner.to_string()));
        for change in changes {
            if let Ok(args) = change.args() {
                self.set(args.new_owner().as_ref().map(ToString::to_string));
            }
        }
    }

    /// Whether `sender` is the owner. A sender the watch does not know yet
    /// (the bus activated this process for its call, or the front-end has just
    /// restarted and the signal is still on its way) is checked with the bus
    /// before it is refused.
    async fn allows(&self, sender: Option<&str>, connection: &zbus::Connection) -> bool {
        let Some(sender) = sender else {
            return false;
        };
        if self.cached().as_deref() == Some(sender) {
            return true;
        }
        let Ok(name) = zbus::names::BusName::try_from(PORTAL_FRONT_END) else {
            return false;
        };
        let Ok(bus) = zbus::fdo::DBusProxy::new(connection).await else {
            return false;
        };
        match bus.get_name_owner(name).await {
            Ok(owner) => {
                self.set(Some(owner.to_string()));
                owner.as_str() == sender
            }
            Err(_) => false,
        }
    }
}

fn denied() -> zbus::fdo::Error {
    zbus::fdo::Error::AccessDenied("only the portal front-end may call".to_owned())
}

/// The served chooser.
pub struct AppChooser {
    post: Post,
    owner: OwnerWatch,
    next: AtomicU64,
    /// Request handle → window token, for the calls that name only a handle.
    handles: Mutex<HashMap<String, String>>,
}

impl AppChooser {
    pub fn new(post: Post, owner: OwnerWatch) -> AppChooser {
        AppChooser {
            post,
            owner,
            next: AtomicU64::new(1),
            handles: Mutex::new(HashMap::new()),
        }
    }

    pub fn owner(&self) -> OwnerWatch {
        self.owner.clone()
    }

    fn token_of(&self, handle: &str) -> Option<String> {
        self.handles.lock().ok()?.get(handle).cloned()
    }

    fn forget(&self, handle: &str) {
        if let Ok(mut handles) = self.handles.lock() {
            handles.remove(handle);
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.AppChooser")]
impl AppChooser {
    async fn choose_application(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        _parent_window: String,
        choices: Vec<String>,
        options: Options,
    ) -> zbus::fdo::Result<Reply> {
        let sender = header.sender().map(ToString::to_string);
        if !self.owner.allows(sender.as_deref(), connection).await {
            return Err(denied());
        }
        let token = format!("c{}", self.next.fetch_add(1, Ordering::Relaxed));
        let incoming = token_option(&options, "activation_token");
        let answer: ChooseAnswer = Answered::default();
        let request = ChooseRequest {
            token: token.clone(),
            app_id: if valid_id(&app_id) {
                app_id
            } else {
                String::new()
            },
            choices: bounded(choices),
            last_choice: string_option(&options, "last_choice").filter(|id| valid_id(id)),
            content_type: string_option(&options, "content_type")
                .filter(|kind| siderita_model::apps::valid_content_type(kind))
                .unwrap_or_default(),
            filename: string_option(&options, "filename")
                .map(|name| name.rsplit('/').next().unwrap_or_default().to_owned()),
            uri: string_option(&options, "uri")
                .map(|uri| clean(&uri, MAX_URI_BYTES))
                .filter(|uri| !uri.is_empty()),
            activation_token: incoming.clone(),
            answer: answer.clone(),
        };
        let object = RequestObject {
            token: token.clone(),
            post: self.post.clone(),
            owner: self.owner.clone(),
            answer: answer.clone(),
        };
        if !server.at(&handle, object).await.unwrap_or(false) {
            return Ok((RESPONSE_CANCELLED, HashMap::new()));
        }
        let key = handle.as_str().to_owned();
        if let Ok(mut handles) = self.handles.lock() {
            handles.insert(key.clone(), token);
        }
        let chosen = if deliver(&self.post, Message::Choose(Box::new(request))) {
            answer.wait().await
        } else {
            None
        };
        self.forget(&key);
        let _ = server.remove::<RequestObject, _>(&handle).await;
        Ok(reply(chosen, incoming))
    }

    async fn update_choices(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        handle: OwnedObjectPath,
        choices: Vec<String>,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string);
        if !self.owner.allows(sender.as_deref(), connection).await {
            return Err(denied());
        }
        if let Some(token) = self.token_of(handle.as_str()) {
            let choices = bounded(choices);
            deliver(&self.post, Message::ChooseUpdate { token, choices });
        }
        Ok(())
    }
}

/// `(0, {choice, activation_token?})` for a choice, `(1, {})` otherwise. The
/// token is the window's own when it made one, else the caller's.
fn reply(chosen: Option<Choice>, incoming: Option<String>) -> Reply {
    let Some(choice) = chosen else {
        return (RESPONSE_CANCELLED, HashMap::new());
    };
    let mut results: Options = HashMap::new();
    if let Ok(value) = OwnedValue::try_from(Value::from(choice.id)) {
        results.insert("choice".to_owned(), value);
    }
    if let Some(token) = choice.activation_token.or(incoming) {
        if let Ok(value) = OwnedValue::try_from(Value::from(token)) {
            results.insert("activation_token".to_owned(), value);
        }
    }
    (RESPONSE_SUCCESS, results)
}

/// `org.freedesktop.impl.portal.Request`: `Close()` answers 1 and withdraws
/// the window.
struct RequestObject {
    token: String,
    post: Post,
    owner: OwnerWatch,
    answer: ChooseAnswer,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestObject {
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> zbus::fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string);
        if !self.owner.allows(sender.as_deref(), connection).await {
            return Err(denied());
        }
        self.answer.send(None);
        deliver(
            &self.post,
            Message::ChooseClose {
                token: self.token.clone(),
            },
        );
        Ok(())
    }
}

fn string_option(options: &Options, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
}

fn token_option(options: &Options, key: &str) -> Option<String> {
    string_option(options, key)
        .filter(|token| !token.is_empty() && token.len() <= MAX_TOKEN_BYTES)
        .filter(|token| !token.chars().any(char::is_control))
}

/// `text` without control characters, cut to `max` bytes at a character.
fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()) {
        if out.len() + c.len_utf8() > max {
            break;
        }
        out.push(c);
    }
    out
}
