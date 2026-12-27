//! The app chooser service over a private peer pair: the owner filter, what a
//! call posts and how each answer, update and close is replied.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        mpsc::{self, Receiver},
        Arc, Mutex,
    },
    time::Duration,
};

use siderita_parts::chooser::{Choice, ChooseRequest};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::service::{AppChooser, OwnerWatch};
use crate::{app::Message, fakes, services::PORTAL_PATH};

const OWNER: &str = ":1.42";
const INTERFACE: &str = "org.freedesktop.impl.portal.AppChooser";
const REQUEST: &str = "org.freedesktop.impl.portal.Request";
const DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
const WAIT: Duration = Duration::from_secs(5);

type Fail = Box<dyn std::error::Error>;
type Options = HashMap<String, OwnedValue>;

/// A client whose messages carry a sender of the test's choosing (a private
/// pair has no bus to name one), and the replies it gets back.
struct Rig {
    /// Who the stand-in bus says owns the front-end's name.
    owner: Arc<Mutex<&'static str>>,
    client: zbus::blocking::Connection,
    _server: zbus::blocking::Connection,
    messages: Receiver<Message>,
    replies: Receiver<zbus::Message>,
    stash: RefCell<Vec<zbus::Message>>,
}

/// The one bus call the service makes, served on the client's side.
struct FakeBus(Arc<Mutex<&'static str>>);

#[zbus::interface(name = "org.freedesktop.DBus")]
impl FakeBus {
    fn get_name_owner(&self, name: &str) -> zbus::fdo::Result<String> {
        assert_eq!(name, "org.freedesktop.portal.Desktop");
        let owner = self.0.lock().map(|owner| (*owner).to_owned());
        owner.map_err(|_| zbus::fdo::Error::Failed("poisoned".to_owned()))
    }
}

fn rig() -> Result<Rig, Fail> {
    let (post, messages) = mpsc::channel::<Message>();
    let post: crate::services::Post = Arc::new(Mutex::new(Box::new(move |m| post.send(m).is_ok())));
    let owner = Arc::new(Mutex::new(OWNER));
    let bus = FakeBus(owner.clone());
    let (client, server) = fakes::peers_serving(
        move |builder| {
            builder.serve_at(PORTAL_PATH, AppChooser::new(post, OwnerWatch::fixed(OWNER)))
        },
        |builder| builder.serve_at("/org/freedesktop/DBus", bus),
    )?;
    let (to_test, replies) = mpsc::channel();
    let stream = zbus::blocking::MessageIterator::from(client.clone());
    std::thread::spawn(move || {
        for message in stream.flatten() {
            if to_test.send(message).is_err() {
                break;
            }
        }
    });
    Ok(Rig {
        owner,
        client,
        _server: server,
        messages,
        replies,
        stash: RefCell::new(Vec::new()),
    })
}

fn path(handle: &str) -> Result<ObjectPath<'_>, Fail> {
    Ok(ObjectPath::try_from(handle)?)
}

impl Rig {
    /// Sends a method call as `sender`; the serial to wait the reply with.
    fn send(
        &self,
        sender: Option<&str>,
        object: &str,
        interface: &'static str,
        member: &'static str,
        build: impl FnOnce(zbus::message::Builder<'_>) -> zbus::Result<zbus::Message>,
    ) -> Result<u32, Fail> {
        let mut builder = zbus::Message::method_call(object, member)?.interface(interface)?;
        if let Some(sender) = sender {
            builder = builder.sender(sender)?;
        }
        let message = build(builder)?;
        let serial = message.primary_header().serial_num().get();
        self.client.send(&message)?;
        Ok(serial)
    }

    fn choose(
        &self,
        sender: Option<&str>,
        handle: &str,
        choices: Vec<String>,
        options: Vec<(&'static str, Value<'static>)>,
    ) -> Result<u32, Fail> {
        let options: HashMap<&'static str, Value<'static>> = options.into_iter().collect();
        let body = (
            path(handle)?,
            "org.example.App",
            "wayland:abc",
            choices,
            options,
        );
        self.send(sender, PORTAL_PATH, INTERFACE, "ChooseApplication", |b| {
            b.build(&body)
        })
    }

    fn update(
        &self,
        sender: Option<&str>,
        handle: &str,
        choices: Vec<String>,
    ) -> Result<u32, Fail> {
        let body = (path(handle)?, choices);
        self.send(sender, PORTAL_PATH, INTERFACE, "UpdateChoices", |b| {
            b.build(&body)
        })
    }

    fn close(&self, sender: Option<&str>, handle: &str) -> Result<u32, Fail> {
        self.send(sender, handle, REQUEST, "Close", |b| b.build(&()))
    }

    /// The reply to the call with this serial.
    fn reply(&self, serial: u32) -> Result<zbus::Message, Fail> {
        let wanted = |m: &zbus::Message| m.header().reply_serial().map(|s| s.get()) == Some(serial);
        let mut stash = self.stash.borrow_mut();
        if let Some(at) = stash.iter().position(wanted) {
            return Ok(stash.remove(at));
        }
        loop {
            let message = self.replies.recv_timeout(WAIT)?;
            if wanted(&message) {
                return Ok(message);
            }
            stash.push(message);
        }
    }

    fn choose_message(&self) -> Result<ChooseRequest, Fail> {
        match self.messages.recv_timeout(WAIT)? {
            Message::Choose(request) => Ok(*request),
            _ => Err("a Choose message was expected".into()),
        }
    }

    fn quiet(&self) -> bool {
        self.messages
            .recv_timeout(Duration::from_millis(50))
            .is_err()
    }
}

fn answered(message: &zbus::Message) -> Result<(u32, Options), Fail> {
    if message.header().message_type() == zbus::message::Type::Error {
        return Err(format!("error reply: {:?}", message.header().error_name()).into());
    }
    Ok(message.body().deserialize()?)
}

fn error_of(message: &zbus::Message) -> Option<String> {
    message.header().error_name().map(|name| name.to_string())
}

fn text(options: &Options, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

const H1: &str = "/org/freedesktop/portal/desktop/request/t/1";
const H2: &str = "/org/freedesktop/portal/desktop/request/t/2";

#[test]
fn only_the_portal_may_call() -> Result<(), Fail> {
    let rig = rig()?;
    for sender in [Some(":1.99"), None] {
        let serial = rig.choose(sender, H1, ids(&["zen"]), Vec::new())?;
        assert_eq!(error_of(&rig.reply(serial)?).as_deref(), Some(DENIED));
        let serial = rig.update(sender, H1, ids(&["zen"]))?;
        assert_eq!(error_of(&rig.reply(serial)?).as_deref(), Some(DENIED));
    }
    assert!(rig.quiet());

    // The owner's call, the same way, does get through.
    let serial = rig.choose(Some(OWNER), H1, ids(&["zen"]), Vec::new())?;
    let request = rig.choose_message()?;
    // A stranger cannot close it either.
    let close = rig.close(Some(":1.99"), H1)?;
    assert_eq!(error_of(&rig.reply(close)?).as_deref(), Some(DENIED));
    assert!(rig.quiet());
    request.answer.send(None);
    assert_eq!(answered(&rig.reply(serial)?)?.0, 1);
    Ok(())
}

/// The front-end restarted and its first call beats the signal that names the
/// new owner: the bus is asked before the call is refused.
#[test]
fn a_restarted_portal_is_obeyed_at_once() -> Result<(), Fail> {
    let rig = rig()?;
    if let Ok(mut owner) = rig.owner.lock() {
        *owner = ":1.77";
    }
    let serial = rig.choose(Some(":1.77"), H1, ids(&["zen"]), Vec::new())?;
    rig.choose_message()?.answer.send(None);
    assert_eq!(answered(&rig.reply(serial)?)?.0, 1);
    let old = rig.choose(Some(OWNER), H1, ids(&["zen"]), Vec::new())?;
    assert_eq!(error_of(&rig.reply(old)?).as_deref(), Some(DENIED));
    Ok(())
}

#[test]
fn a_call_becomes_one_choose_message() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.choose(
        Some(OWNER),
        H1,
        ids(&["org.mozilla.firefox", "one.ablaze.floorp", "zen"]),
        vec![
            ("last_choice", Value::from("org.mozilla.firefox")),
            ("content_type", Value::from("x-scheme-handler/https")),
            ("uri", Value::from("https://example.org")),
            ("activation_token", Value::from("t1")),
        ],
    )?;
    let request = rig.choose_message()?;
    assert_eq!(
        request.choices,
        ["org.mozilla.firefox", "one.ablaze.floorp", "zen"]
    );
    assert_eq!(request.last_choice.as_deref(), Some("org.mozilla.firefox"));
    assert_eq!(request.content_type, "x-scheme-handler/https");
    assert_eq!(request.uri.as_deref(), Some("https://example.org"));
    assert_eq!(request.filename, None);
    assert_eq!(request.activation_token.as_deref(), Some("t1"));
    assert_eq!(request.app_id, "org.example.App");
    assert_eq!(request.parent_window, "wayland:abc");
    assert!(rig.quiet());
    request.answer.send(None);
    rig.reply(serial)?;
    Ok(())
}

#[test]
fn a_pick_answers_zero_with_the_choice() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.choose(
        Some(OWNER),
        H1,
        ids(&["zen"]),
        vec![("activation_token", Value::from("t1"))],
    )?;
    rig.choose_message()?.answer.send(Some(Choice {
        id: "zen".to_owned(),
        activation_token: None,
    }));
    let (code, results) = answered(&rig.reply(serial)?)?;
    assert_eq!(code, 0);
    assert_eq!(text(&results, "choice").as_deref(), Some("zen"));
    assert_eq!(text(&results, "activation_token").as_deref(), Some("t1"));
    Ok(())
}

#[test]
fn the_choices_own_token_wins_and_none_leaves_the_key_out() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.choose(
        Some(OWNER),
        H1,
        ids(&["zen"]),
        vec![("activation_token", Value::from("t1"))],
    )?;
    rig.choose_message()?.answer.send(Some(Choice {
        id: "zen".to_owned(),
        activation_token: Some("fresh".to_owned()),
    }));
    let (_, results) = answered(&rig.reply(serial)?)?;
    assert_eq!(text(&results, "activation_token").as_deref(), Some("fresh"));

    let serial = rig.choose(Some(OWNER), H2, ids(&["zen"]), Vec::new())?;
    rig.choose_message()?.answer.send(Some(Choice {
        id: "zen".to_owned(),
        activation_token: None,
    }));
    let (code, results) = answered(&rig.reply(serial)?)?;
    assert_eq!(code, 0);
    assert!(!results.contains_key("activation_token"));
    Ok(())
}

#[test]
fn cancel_answers_one() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.choose(Some(OWNER), H1, ids(&["zen"]), Vec::new())?;
    rig.choose_message()?.answer.send(None);
    let (code, results) = answered(&rig.reply(serial)?)?;
    assert_eq!(code, 1);
    assert!(results.is_empty());
    Ok(())
}

#[test]
fn close_answers_one_and_posts_choose_close() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.choose(Some(OWNER), H1, ids(&["zen"]), Vec::new())?;
    let request = rig.choose_message()?;
    let close = rig.close(Some(OWNER), H1)?;
    rig.reply(close)?;
    let Message::ChooseClose { token } = rig.messages.recv_timeout(WAIT)? else {
        return Err("a ChooseClose message was expected".into());
    };
    assert_eq!(token, request.token);
    let (code, results) = answered(&rig.reply(serial)?)?;
    assert_eq!(code, 1);
    assert!(results.is_empty());
    Ok(())
}

#[test]
fn hostile_choices_are_bounded() -> Result<(), Fail> {
    let rig = rig()?;
    let mut many: Vec<String> = (0..600).map(|i| format!("app{i}")).collect();
    many.insert(3, "a/b".to_owned());
    many.insert(4, "x".repeat(300));
    let serial = rig.choose(
        Some(OWNER),
        H1,
        many,
        vec![
            ("last_choice", Value::from("../etc")),
            ("content_type", Value::from("text/plain\n; rm")),
            ("filename", Value::from("/etc/notas.txt")),
        ],
    )?;
    let request = rig.choose_message()?;
    assert_eq!(request.choices.len(), 512);
    assert!(request
        .choices
        .iter()
        .all(|id| !id.contains('/') && id.len() < 255));
    assert_eq!(request.last_choice, None);
    assert_eq!(request.content_type, "");
    assert_eq!(request.filename.as_deref(), Some("notas.txt"));
    request.answer.send(None);
    rig.reply(serial)?;
    Ok(())
}

#[test]
fn two_requests_answer_their_own_handles() -> Result<(), Fail> {
    let rig = rig()?;
    let first = rig.choose(Some(OWNER), H1, ids(&["a", "b"]), Vec::new())?;
    let one = rig.choose_message()?;
    let second = rig.choose(Some(OWNER), H2, ids(&["a", "b"]), Vec::new())?;
    let two = rig.choose_message()?;
    assert_ne!(one.token, two.token);
    let pick = |id: &str| {
        Some(Choice {
            id: id.to_owned(),
            activation_token: None,
        })
    };
    two.answer.send(pick("b"));
    one.answer.send(pick("a"));
    let (_, results) = answered(&rig.reply(second)?)?;
    assert_eq!(text(&results, "choice").as_deref(), Some("b"));
    let (_, results) = answered(&rig.reply(first)?)?;
    assert_eq!(text(&results, "choice").as_deref(), Some("a"));
    Ok(())
}

#[test]
fn updates_for_unknown_handles_are_ignored() -> Result<(), Fail> {
    let rig = rig()?;
    let serial = rig.update(Some(OWNER), H2, ids(&["a"]))?;
    assert_ne!(
        rig.reply(serial)?.header().message_type(),
        zbus::message::Type::Error
    );
    assert!(rig.quiet());
    // A handle that was answered is unknown again.
    let call = rig.choose(Some(OWNER), H1, ids(&["a"]), Vec::new())?;
    rig.choose_message()?.answer.send(None);
    rig.reply(call)?;
    let serial = rig.update(Some(OWNER), H1, ids(&["a"]))?;
    rig.reply(serial)?;
    assert!(rig.quiet());
    Ok(())
}

#[test]
fn update_choices_posts_choose_update() -> Result<(), Fail> {
    let rig = rig()?;
    let call = rig.choose(Some(OWNER), H1, ids(&["a"]), Vec::new())?;
    let request = rig.choose_message()?;
    let mut many: Vec<String> = (0..600).map(|i| format!("app{i}")).collect();
    many.push("a/b".to_owned());
    let serial = rig.update(Some(OWNER), H1, many)?;
    rig.reply(serial)?;
    let Message::ChooseUpdate { token, choices } = rig.messages.recv_timeout(WAIT)? else {
        return Err("a ChooseUpdate message was expected".into());
    };
    assert_eq!(token, request.token);
    assert_eq!(choices.len(), 512);
    request.answer.send(None);
    rig.reply(call)?;
    Ok(())
}

#[test]
fn a_vanished_caller_closes_the_window() -> Result<(), Fail> {
    let rig = rig()?;
    let call = rig.choose(Some(OWNER), H1, ids(&["a"]), Vec::new())?;
    let request = rig.choose_message()?;
    // The caller left: xdp calls Close on the request.
    let close = rig.close(Some(OWNER), H1)?;
    rig.reply(close)?;
    let Message::ChooseClose { token } = rig.messages.recv_timeout(WAIT)? else {
        return Err("a ChooseClose message was expected".into());
    };
    assert_eq!(token, request.token);
    let (code, _) = answered(&rig.reply(call)?)?;
    assert_eq!(code, 1);
    // A late press of the window answers nothing twice.
    request.answer.send(Some(Choice {
        id: "a".to_owned(),
        activation_token: None,
    }));
    assert!(rig.quiet());
    assert!(rig
        .replies
        .recv_timeout(Duration::from_millis(100))
        .is_err());
    Ok(())
}
