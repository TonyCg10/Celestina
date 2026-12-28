//! The chooser against a stand-in portal on a private peer-to-peer
//! connection (a socketpair: no bus daemon), as the greeter's power tests.

use std::{
    collections::HashMap,
    os::unix::net::UnixStream,
    sync::mpsc::{channel, Receiver, Sender},
    thread,
    time::Duration,
};

use zbus::{
    blocking::{connection::Builder, Connection as Blocking, MessageIterator},
    message::Type,
    zvariant::{ObjectPath, OwnedValue, Value},
};

use super::*;

const PATIENCE: Duration = Duration::from_secs(5);

/// A call the stand-in got.
#[derive(Debug)]
struct Call {
    member: String,
    parent: String,
    options: HashMap<String, OwnedValue>,
}

/// The stand-in: records each call, answers it with the request's path, then
/// emits `Response` with what `answers` gives, one per call. `listening` is
/// told once no call can be missed any more.
fn portal(
    server: Blocking,
    answers: Receiver<(u32, Vec<&'static str>)>,
    calls: Sender<Call>,
    listening: Sender<()>,
) {
    let incoming = MessageIterator::from(&server);
    let _ = listening.send(());
    thread::spawn(move || {
        for message in incoming {
            let Ok(message) = message else { break };
            let header = message.header();
            if header.message_type() != Type::MethodCall {
                continue;
            }
            let member = header.member().map(ToString::to_string).unwrap_or_default();
            let (parent, _title, options): (String, String, HashMap<String, OwnedValue>) =
                message.body().deserialize().unwrap();
            let token = String::try_from(options["handle_token"].try_clone().unwrap()).unwrap();
            let path = format!("/org/freedesktop/portal/desktop/request/p2p/{token}");
            let handle = ObjectPath::try_from(path.as_str()).unwrap();
            calls
                .send(Call {
                    member,
                    parent,
                    options,
                })
                .unwrap();
            server.reply(&header, &handle).unwrap();
            let Ok((code, uris)) = answers.recv_timeout(PATIENCE) else {
                continue;
            };
            let mut results: HashMap<&str, Value<'_>> = HashMap::new();
            if code == 0 {
                results.insert("uris", Value::from(uris));
            }
            server
                .emit_signal(
                    None::<&str>,
                    &handle,
                    "org.freedesktop.portal.Request",
                    "Response",
                    &(code, results),
                )
                .unwrap();
        }
    });
}

struct Rig {
    chooser: Chooser,
    client: Option<UnixStream>,
    /// Hears from the stand-in once it listens.
    listening: Option<Receiver<()>>,
    answers: Sender<(u32, Vec<&'static str>)>,
    calls: Receiver<Call>,
    server: thread::JoinHandle<Blocking>,
}

fn rig() -> Rig {
    let (to_server, to_client) = UnixStream::pair().unwrap();
    let guid = zbus::Guid::generate();
    let (answers, answered) = channel();
    let (record, calls) = channel();
    let (listens, listening) = channel();
    let server = thread::spawn(move || {
        let server = Builder::async_io_unix_stream(to_server)
            .server(guid)
            .unwrap()
            .p2p()
            .build()
            .unwrap();
        portal(server.clone(), answered, record, listens);
        server
    });
    Rig {
        chooser: Chooser::default(),
        client: Some(to_client),
        listening: Some(listening),
        answers,
        calls,
        server,
    }
}

impl Rig {
    /// Asks, answering on the returned receiver; `false` when refused.
    fn ask(&mut self, ask: Ask, parent: Option<&str>) -> (bool, Receiver<Vec<PathBuf>>) {
        let (post, posted) = channel();
        let stream = self.client.take();
        let listening = self.listening.take();
        let started = self.chooser.start(
            ask,
            parent,
            move || {
                let stream = stream.expect("one connection per rig");
                let connection = async_io::block_on(
                    zbus::connection::Builder::async_io_unix_stream(stream)
                        .p2p()
                        .method_timeout(PATIENCE)
                        .build(),
                );
                // The handshake needs both ends, so the stand-in can only
                // listen after it: the first call waits for that.
                let _ = listening.map(|l| l.recv_timeout(PATIENCE));
                connection
            },
            move |paths| {
                let _ = post.send(paths);
            },
        );
        (started, posted)
    }
}

#[test]
fn open_returns_local_paths() {
    let mut rig = rig();
    let (started, posted) = rig.ask(
        Ask::Open {
            multiple: true,
            filters: Vec::new(),
        },
        None,
    );
    assert!(started);
    let call = rig.calls.recv_timeout(PATIENCE).unwrap();
    assert_eq!(call.member, "OpenFile");
    assert_eq!(
        bool::try_from(call.options["multiple"].try_clone().unwrap()),
        Ok(true)
    );
    rig.answers
        .send((
            0,
            vec!["file:///home/u/a.txt", "file:///home/u/My%20Dir/b.txt"],
        ))
        .unwrap();
    assert_eq!(
        posted.recv_timeout(PATIENCE).unwrap(),
        [
            PathBuf::from("/home/u/a.txt"),
            PathBuf::from("/home/u/My Dir/b.txt")
        ]
    );
    drop(rig.server);
}

#[test]
fn dismiss_returns_nothing() {
    let mut rig = rig();
    let (_, posted) = rig.ask(
        Ask::Open {
            multiple: false,
            filters: Vec::new(),
        },
        None,
    );
    rig.calls.recv_timeout(PATIENCE).unwrap();
    rig.answers.send((1, Vec::new())).unwrap();
    assert!(posted.recv_timeout(PATIENCE).unwrap().is_empty());
}

#[test]
fn non_local_uris_are_dropped() {
    let mut rig = rig();
    let (_, posted) = rig.ask(
        Ask::Save {
            current_name: "note.txt".to_owned(),
            folder: Some(PathBuf::from("/home/u")),
        },
        None,
    );
    let call = rig.calls.recv_timeout(PATIENCE).unwrap();
    assert_eq!(call.member, "SaveFile");
    assert_eq!(
        String::try_from(call.options["current_name"].try_clone().unwrap()).unwrap(),
        "note.txt"
    );
    assert_eq!(
        Vec::<u8>::try_from(call.options["current_folder"].try_clone().unwrap()).unwrap(),
        b"/home/u\0"
    );
    rig.answers
        .send((
            0,
            vec![
                "file://otherhost/x",
                "https://example.org/y",
                "file:///home/u/ok.txt",
            ],
        ))
        .unwrap();
    assert_eq!(
        posted.recv_timeout(PATIENCE).unwrap(),
        [PathBuf::from("/home/u/ok.txt")]
    );
}

#[test]
fn a_second_request_is_refused() {
    let mut rig = rig();
    let (first, posted) = rig.ask(
        Ask::Open {
            multiple: false,
            filters: Vec::new(),
        },
        None,
    );
    assert!(first);
    rig.calls.recv_timeout(PATIENCE).unwrap();
    let (second, _) = rig.ask(
        Ask::Open {
            multiple: false,
            filters: Vec::new(),
        },
        None,
    );
    assert!(!second);
    rig.answers.send((0, vec!["file:///a"])).unwrap();
    assert_eq!(
        posted.recv_timeout(PATIENCE).unwrap(),
        [PathBuf::from("/a")]
    );
    rig.chooser.finished();
    assert!(rig.chooser.flight.is_none());
}

#[test]
fn the_parent_handle_is_sent_when_exported() {
    let mut rig = rig();
    let (_, posted) = rig.ask(
        Ask::Open {
            multiple: false,
            filters: Vec::new(),
        },
        Some("abc123"),
    );
    let call = rig.calls.recv_timeout(PATIENCE).unwrap();
    assert_eq!(call.parent, "wayland:abc123");
    rig.answers.send((1, Vec::new())).unwrap();
    posted.recv_timeout(PATIENCE).unwrap();
    rig.chooser.finished();

    let mut rig = self::rig();
    let (_, posted) = rig.ask(
        Ask::Open {
            multiple: false,
            filters: Vec::new(),
        },
        None,
    );
    assert_eq!(rig.calls.recv_timeout(PATIENCE).unwrap().parent, "");
    rig.answers.send((1, Vec::new())).unwrap();
    posted.recv_timeout(PATIENCE).unwrap();
}

#[test]
fn the_request_path_follows_the_portal_rule() {
    assert_eq!(
        request_path(Some(":1.42"), "tok"),
        "/org/freedesktop/portal/desktop/request/1_42/tok"
    );
}

#[test]
fn an_open_filter_is_sent_as_filters_and_current_filter() {
    let filter = FileFilter {
        name: "PDF".to_owned(),
        globs: vec!["*.pdf".to_owned()],
    };
    let ask = Ask::Open {
        multiple: false,
        filters: vec![filter.clone()],
    };
    let sent = super::options(&ask, "t");
    let wire = ("PDF".to_owned(), vec![(0u32, "*.pdf".to_owned())]);
    assert_eq!(filter.wire(), wire);
    assert!(sent.contains_key("filters") && sent.contains_key("current_filter"));
    let two = Ask::Open {
        multiple: false,
        filters: vec![filter.clone(), filter.clone()],
    };
    assert_eq!(
        format!("{:?}", super::options(&two, "t")["filters"])
            .matches(&filter.name)
            .count(),
        2
    );
    assert_eq!(sent["filters"].value_signature().to_string(), "a(sa(us))");
    assert_eq!(
        sent["current_filter"].value_signature().to_string(),
        "(sa(us))"
    );
    let plain = Ask::Open {
        multiple: false,
        filters: Vec::new(),
    };
    assert!(!super::options(&plain, "t").contains_key("filters"));
}

#[test]
fn a_folder_is_asked_as_one_directory() {
    let sent = super::options(&Ask::OpenFolder, "t");
    assert_eq!(
        bool::try_from(sent["directory"].try_clone().unwrap()),
        Ok(true)
    );
    assert_eq!(
        bool::try_from(sent["multiple"].try_clone().unwrap()),
        Ok(false)
    );
    assert!(!sent.contains_key("filters"));
}
