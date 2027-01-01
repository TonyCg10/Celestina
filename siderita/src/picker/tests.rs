//! The portal chooser: answers over a private pair, the picker's rules on a
//! temporary folder, and what the pickers ask of the host.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_app::{
    controls::testing::texts, ControlSurface, Key, SurfaceLook, UiEvent, View, ViewCx, WindowId,
};
use celestina_paint::Theme;
use celestina_ui::{KeyMods, Tree};
use siderita_parts::pick::{Answer, Filter, Mode, Request};
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::{
    rows,
    service::FileChooser,
    window::{self, Fx},
    Ask, Pickers,
};
use crate::{
    app::Message,
    copy, fakes,
    services::{FileManager1, PORTAL_NAME, PORTAL_PATH},
    window::{
        side::SideData,
        views::{entry_key, ViewMode},
    },
};

const CHOOSER: &str = "org.freedesktop.impl.portal.FileChooser";

fn temp(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    let dir = std::env::temp_dir().join(format!(
        "siderita-pick-{label}-{}-{nanos}",
        std::process::id()
    ));
    assert!(fs::create_dir_all(&dir).is_ok());
    dir
}

fn touch(dir: &Path, names: &[&str]) {
    for name in names {
        assert!(fs::write(dir.join(name), b"x").is_ok());
    }
}

fn request(mode: Mode, dir: &Path) -> Request {
    Request {
        token: "p1".to_owned(),
        mode,
        app_id: "org.example.App".to_owned(),
        parent_window: String::new(),
        title: String::new(),
        accept_label: String::new(),
        multiple: false,
        directory: false,
        current_folder: Some(dir.to_path_buf()),
        current_name: String::new(),
        filters: Vec::new(),
        current_filter: None,
        choices: Vec::new(),
        current_file: None,
        picked: Default::default(),
        answer: Answer::default(),
    }
}

/// Pickers with inline scans and no host.
struct Rig {
    pickers: Pickers,
    home: PathBuf,
}

impl Rig {
    fn new(home: &Path) -> Rig {
        Rig {
            pickers: Pickers::default(),
            home: home.to_path_buf(),
        }
    }

    /// Opens `request` and reads its folder; the window is number `n`.
    fn open(&mut self, request: Request, n: u64) -> (WindowId, Answer) {
        let (token, answer) = (request.token.clone(), request.answer.clone());
        let side = SideData::catalogue(&self.home);
        self.pickers
            .request(request, side, &self.home, false, Instant::now());
        let id = WindowId(n);
        self.pickers.bound(&token, id);
        self.pump();
        (id, answer)
    }

    fn pump(&mut self) {
        loop {
            let now = Instant::now();
            if let Some((tab, result)) = self.pickers.io.scans.take_inline() {
                self.pickers.scanned(tab, result, now);
            } else if let Some(message) = self.pickers.io.inbox.pop_front() {
                match message {
                    Message::PickListed(token, generation, read) => {
                        self.pickers.listed(&token, generation, read);
                    }
                    Message::PickSearched(token, generation, outcome) => {
                        self.pickers.searched(&token, generation, &outcome);
                    }
                    _ => {}
                }
            } else {
                break;
            }
        }
    }

    fn event(&mut self, id: WindowId, ev: UiEvent) -> Fx {
        let fx = self
            .pickers
            .event(id, |p, io| p.event(&ev, io, Instant::now()));
        self.pump();
        fx.unwrap_or_default()
    }

    fn click(&mut self, id: WindowId, key: Key) -> Fx {
        self.event(id, UiEvent::Click(key))
    }

    fn click_entry(&mut self, id: WindowId, path: &Path, mods: KeyMods) -> Fx {
        if let Some(p) = self.pickers.get_mut(id) {
            p.held = mods;
        }
        // A pause between clicks, so two are never read as a double click.
        std::thread::sleep(Duration::from_millis(5));
        self.event(id, UiEvent::Click(entry_key(path)))
    }
}

fn build(picker: &window::Picker, size: (f32, f32)) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        picker.view(cx)
    })
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

// ----- D-Bus

type Served = (
    zbus::blocking::Connection,
    zbus::blocking::Connection,
    Receiver<Message>,
);

fn served() -> Result<Served, Box<dyn std::error::Error>> {
    let (post, messages) = mpsc::channel::<Message>();
    let post: crate::services::Post =
        std::sync::Arc::new(std::sync::Mutex::new(Box::new(move |m| {
            post.send(m).is_ok()
        })));
    let (client, server) = fakes::peers(move |builder| {
        builder
            .serve_at(PORTAL_PATH, FileChooser::new(std::sync::Arc::clone(&post)))?
            .serve_at(
                crate::services::FILE_MANAGER_PATH,
                FileManager1::shared(post),
            )
    })?;
    Ok((client, server, messages))
}

type Reply = (u32, HashMap<String, OwnedValue>);

/// Calls `method` on a thread (the answer waits for the window) and gives
/// the request the window got.
fn call(
    client: &zbus::blocking::Connection,
    messages: &Receiver<Message>,
    method: &'static str,
    options: Vec<(&'static str, Value<'static>)>,
    answer: impl FnOnce(&Request) -> Option<Vec<PathBuf>>,
) -> Result<(Reply, Request), Box<dyn std::error::Error>> {
    let client = client.clone();
    let options: HashMap<&'static str, Value<'static>> = options.into_iter().collect();
    let caller = std::thread::spawn(move || -> Result<Reply, zbus::Error> {
        let proxy = zbus::blocking::Proxy::new(&client, PORTAL_NAME, PORTAL_PATH, CHOOSER)?;
        let handle = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/t/1")?;
        proxy.call::<_, _, Reply>(
            method,
            &(handle, "org.example.App", "wayland:abc", "Pick", options),
        )
    });
    let Ok(Message::Pick(request)) = messages.recv_timeout(Duration::from_secs(5)) else {
        return Err(format!("{method} posted no Pick").into());
    };
    let chosen = answer(&request);
    request.answer.send(chosen);
    let reply = caller.join().map_err(|_| "the caller thread panicked")??;
    Ok((reply, *request))
}

fn uris(reply: &Reply) -> Vec<String> {
    reply
        .1
        .get("uris")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default()
}

fn writable(reply: &Reply) -> Option<bool> {
    reply.1.get("writable").and_then(|v| bool::try_from(v).ok())
}

fn uri_of(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    Ok(celestina_core::file_uri::from_path(path).ok_or("a uri")?)
}

#[test]
fn portal_answers_match_the_qt_backend() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("portal");
    touch(&dir, &["informe.pdf"]);
    let (client, _server, messages) = served()?;

    // Open: URIs, read-only unless asked, the options reach the window.
    let target = dir.join("informe.pdf");
    let wanted = target.clone();
    let (reply, request) = call(
        &client,
        &messages,
        "OpenFile",
        vec![
            ("accept_label", Value::from("Upload")),
            ("current_name", Value::from("x.txt")),
        ],
        move |_| Some(vec![wanted]),
    )?;
    assert_eq!(reply.0, 0);
    assert_eq!(uris(&reply), [uri_of(&target)?]);
    assert_eq!(writable(&reply), Some(false));
    assert_eq!(request.mode, Mode::Open);
    assert_eq!(request.app_id, "org.example.App");
    assert_eq!(request.parent_window, "wayland:abc");
    assert_eq!(request.title, "Pick");
    assert_eq!(request.accept_label, "Upload");

    // Asked for write access: granted as the caller said.
    let wanted = target.clone();
    let (reply, _) = call(
        &client,
        &messages,
        "OpenFile",
        vec![("writable", Value::from(true))],
        move |_| Some(vec![wanted]),
    )?;
    assert_eq!(writable(&reply), Some(true));

    // A chosen folder is a place to work in: writable though nobody asked,
    // since the portal gives applications no way to ask.
    let wanted = dir.clone();
    let (reply, request) = call(
        &client,
        &messages,
        "OpenFile",
        vec![("directory", Value::from(true))],
        move |_| Some(vec![wanted]),
    )?;
    assert_eq!(writable(&reply), Some(true));
    assert!(request.directory);

    // Save is always writable.
    let wanted = dir.join("nuevo.txt");
    let expected = wanted.clone();
    let (reply, request) = call(
        &client,
        &messages,
        "SaveFile",
        vec![("current_name", Value::from("nuevo.txt"))],
        move |_| Some(vec![wanted]),
    )?;
    assert_eq!(uris(&reply), [uri_of(&expected)?]);
    assert_eq!(writable(&reply), Some(true));
    assert_eq!(
        (request.mode, request.current_name.as_str()),
        (Mode::Save, "nuevo.txt")
    );

    // SaveFiles: a folder, several files; names composed beside what exists.
    let wanted = dir.clone();
    let (reply, request) = call(
        &client,
        &messages,
        "SaveFiles",
        vec![
            ("multiple", Value::from(true)),
            (
                "files",
                Value::from(vec![
                    b"informe.pdf\0".to_vec(),
                    b"../../.bashrc\0".to_vec(),
                    b"informe.pdf\0".to_vec(),
                ]),
            ),
        ],
        move |_| Some(vec![wanted]),
    )?;
    assert_eq!(
        uris(&reply),
        [
            uri_of(&dir.join("informe (2).pdf"))?,
            uri_of(&dir.join(".bashrc"))?,
            uri_of(&dir.join("informe (3).pdf"))?,
        ]
    );
    assert_eq!(writable(&reply), Some(true));
    assert!(request.directory && !request.multiple);

    // Cancelled: code 1, nothing else.
    let (reply, _) = call(&client, &messages, "OpenFile", Vec::new(), |_| None)?;
    assert_eq!(reply.0, 1);
    assert!(reply.1.is_empty());
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

// ----- the picker's rules

#[test]
fn open_multiple_returns_every_choice() {
    let dir = temp("multi");
    touch(&dir, &["a.txt", "b.txt", "c.txt", "d.txt"]);
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Open, &dir);
    asked.multiple = true;
    let (id, answer) = rig.open(asked, 1);
    let none = KeyMods::default();
    let ctrl = KeyMods {
        shift: false,
        ctrl: true,
    };
    let shift = KeyMods {
        shift: true,
        ctrl: false,
    };

    // Nothing chosen: nothing to accept.
    assert!(rig.pickers.get(id).is_some_and(|p| !p.can_accept()));
    let picked = rig.click_entry(id, &dir.join("a.txt"), none);
    assert_eq!(
        picked.focus,
        Some(crate::window::views::list_key()),
        "the keys follow the click, from the side panel too"
    );
    rig.click_entry(id, &dir.join("c.txt"), ctrl);
    assert_eq!(
        rig.pickers.get(id).map(|p| p.selected.len()),
        Some(2),
        "ctrl adds"
    );
    // A range from the anchor: b to d.
    rig.click_entry(id, &dir.join("b.txt"), none);
    rig.click_entry(id, &dir.join("d.txt"), shift);
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![
            dir.join("b.txt"),
            dir.join("c.txt"),
            dir.join("d.txt")
        ])
    );
    // A folder is not a choice in a file request: it only clears.
    rig.click_entry(id, &dir.join("sub"), none);
    assert!(rig.pickers.get(id).is_some_and(|p| p.selected.is_empty()));
    rig.click_entry(id, &dir.join("a.txt"), none);
    rig.click_entry(id, &dir.join("c.txt"), ctrl);
    let fx = rig.click(id, window::accept_key());
    assert!(fx.closes);
    assert_eq!(
        answer.peek(),
        Some(Some(vec![dir.join("a.txt"), dir.join("c.txt")]))
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn folder_mode_dims_files_and_answers_the_folder() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("folder");
    touch(&dir, &["a.txt"]);
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Open, &dir);
    asked.directory = true;
    let (id, answer) = rig.open(asked, 1);

    let (file, folder) = {
        let picker = rig.pickers.get(id).ok_or("picker")?;
        let listed = picker.listed();
        let file = listed.iter().find(|e| !e.is_folder()).copied().cloned();
        let folder = listed.iter().find(|e| e.is_folder()).copied().cloned();
        (file.ok_or("file")?, folder.ok_or("folder")?)
    };
    assert!(rows::dimmed(
        &rig.pickers.get(id).ok_or("picker")?.request,
        &file
    ));
    assert!(!rows::dimmed(
        &rig.pickers.get(id).ok_or("picker")?.request,
        &folder
    ));
    // The file's row is drawn at the dim opacity, the folder's at full.
    let view = build(rig.pickers.get(id).ok_or("picker")?, (780.0, 560.0));
    let slot =
        |path: &Path| find(&view, crate::window::views::slot_key(path)).map(|node| node.opacity);
    assert_eq!(
        slot(&file.path),
        Some(celestina_tokens::generated::opacity::UNAVAILABLE_CONTENT)
    );
    assert_eq!(slot(&folder.path), Some(1.0));
    // A file cannot be chosen; a folder can.
    rig.click_entry(id, &file.path, KeyMods::default());
    assert!(rig.pickers.get(id).is_some_and(|p| p.selected.is_empty()));
    rig.click_entry(id, &folder.path, KeyMods::default());
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![dir.join("sub")])
    );
    // Nothing chosen: accept answers the folder on screen, always enabled.
    rig.click(id, crate::window::card::card_key());
    assert!(rig.pickers.get(id).is_some_and(|p| p.can_accept()));
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![dir.clone()])
    );
    let fx = rig.click(id, window::accept_key());
    assert!(fx.closes);
    assert_eq!(answer.peek(), Some(Some(vec![dir.clone()])));
    // The button reads «Elegir carpeta».
    let (id2, _) = {
        let mut asked = request(Mode::Open, &dir);
        asked.directory = true;
        asked.token = "p2".to_owned();
        rig.open(asked, 2)
    };
    assert_eq!(
        rig.pickers.get(id2).map(|p| p.accept_label().to_owned()),
        Some(copy::PICK_ACCEPT_FOLDER.to_owned())
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn save_over_an_existing_name_asks() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("save");
    touch(&dir, &["nota.txt"]);
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Save, &dir);
    asked.current_name = "nota.txt".to_owned();
    let (id, answer) = rig.open(asked, 1);
    assert_eq!(
        rig.pickers.get(id).map(|p| p.name_pending.clone()),
        Some(Some("nota.txt".to_owned()))
    );

    let fx = rig.click(id, window::accept_key());
    assert!(!fx.closes, "an existing name asks first");
    assert_eq!(answer.peek(), None);
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (780.0, 560.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let modal = ControlSurface::new().build(&look, &tree, Instant::now(), |cx: &ViewCx<'_>| {
        rig.pickers
            .get(id)
            .and_then(|p| p.modal(cx))
            .unwrap_or_else(|| celestina_ui::view::col(Key::named("none")))
    });
    let mut said = Vec::new();
    texts(&modal, &mut said);
    assert!(said.contains(&copy::CONFLICT_TITLE.to_owned()), "{said:?}");
    assert!(
        said.contains(&copy::pick_exists_body("nota.txt")),
        "{said:?}"
    );

    // Cancelar keeps the picker, answers nothing.
    let fx = rig.click(id, window::overwrite_cancel_key());
    assert!(!fx.closes && answer.peek().is_none());
    assert!(rig.pickers.get(id).is_some_and(|p| p.overwrite.is_none()));
    // Escape on the question closes only the question.
    rig.click(id, window::accept_key());
    rig.event(id, UiEvent::Escape);
    assert!(answer.peek().is_none());
    assert!(rig.pickers.get(id).is_some_and(|p| p.overwrite.is_none()));
    // Reemplazar answers the path.
    rig.click(id, window::accept_key());
    let fx = rig.click(id, window::overwrite_confirm_key());
    assert!(fx.closes);
    assert_eq!(answer.peek(), Some(Some(vec![dir.join("nota.txt")])));

    // A name that is a folder here is nothing to save over.
    std::fs::create_dir_all(dir.join("Fotos"))?;
    let mut asked = request(Mode::Save, &dir);
    asked.token = "p3".to_owned();
    asked.current_name = "Fotos".to_owned();
    let (id3, _) = rig.open(asked, 3);
    if let Some(picker) = rig.pickers.get_mut(id3) {
        picker.set_name("Fotos");
    }
    assert!(rig.pickers.get(id3).is_some_and(|p| !p.can_accept()));

    // A new name answers at once; an invalid one cannot be accepted.
    let mut asked = request(Mode::Save, &dir);
    asked.token = "p2".to_owned();
    let (id2, answer2) = rig.open(asked, 2);
    assert!(rig.pickers.get(id2).is_some_and(|p| !p.can_accept()));
    for bad in ["", "  ", ".", "..", "a/b"] {
        rig.pickers.get_mut(id2).ok_or("picker")?.set_name(bad);
        assert!(
            !rig.pickers.get(id2).ok_or("picker")?.can_accept(),
            "{bad:?}"
        );
    }
    rig.pickers
        .get_mut(id2)
        .ok_or("picker")?
        .set_name("nueva.txt");
    assert!(rig.click(id2, window::accept_key()).closes);
    assert_eq!(answer2.peek(), Some(Some(vec![dir.join("nueva.txt")])));
    // Clicking an existing file puts its name in the field.
    let mut asked = request(Mode::Save, &dir);
    asked.token = "p3".to_owned();
    let (id3, _) = rig.open(asked, 3);
    rig.click_entry(id3, &dir.join("nota.txt"), KeyMods::default());
    assert_eq!(
        rig.pickers.get(id3).map(|p| p.name.clone()),
        Some("nota.txt".to_owned())
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn filters_apply_and_todos_comes_first() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("filters");
    touch(&dir, &["a.png", "B.PNG", "c.txt", "d.jpg", "e.bin"]);
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Open, &dir);
    asked.filters = vec![
        Filter::new("Images", ["*.png".to_owned(), "*.jpg".to_owned()]),
        Filter::new("Text", ["*.txt".to_owned()]),
    ];
    let (id, _) = rig.open(asked, 1);
    let names = |rig: &Rig| -> Vec<String> {
        rig.pickers
            .get(id)
            .map(|p| p.listed().iter().map(|e| e.name()).collect())
            .unwrap_or_default()
    };
    let picker = rig.pickers.get(id).ok_or("picker")?;
    assert_eq!(picker.filters[0].name, copy::PICK_FILTER_ALL);
    assert_eq!(picker.filters.len(), 3);
    // The first caller filter is on at the start; folders always show.
    assert_eq!(picker.filter, 1);
    assert_eq!(names(&rig), ["sub", "a.png", "B.PNG", "d.jpg"]);
    // The button opens a menu with «Todos los archivos» first.
    let fx = rig.click(id, window::filter_key());
    let Some((anchor, items)) = fx.menu else {
        return Err("the filter button opened no menu".into());
    };
    assert_eq!(anchor, window::filter_key());
    assert_eq!(items[0].label, copy::PICK_FILTER_ALL);
    assert_eq!(items.len(), 3);
    rig.pickers.event(id, |p, _| p.menu_picked(0));
    assert_eq!(names(&rig).len(), 6);
    rig.pickers.event(id, |p, _| p.menu_picked(2));
    assert_eq!(names(&rig), ["sub", "c.txt"]);
    // With no caller filter there is no button and «Todos» is on.
    let (id2, _) = {
        let mut asked = request(Mode::Open, &dir);
        asked.token = "p2".to_owned();
        rig.open(asked, 2)
    };
    let plain = rig.pickers.get(id2).ok_or("picker")?;
    assert_eq!((plain.filters.len(), plain.filter), (1, 0));
    // The wire line is what the Qt chooser took.
    assert_eq!(
        Filter::new("Pic\ttures", ["*.png".to_owned(), "*.a|b".to_owned()]).wire_line(),
        "Pic tures\t*.png|*"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn close_withdraws_the_window() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("close");
    let (client, _server, messages) = served()?;
    // The portal's Close() reaches the window as a withdrawal of its token.
    let caller = {
        let client = client.clone();
        std::thread::spawn(move || -> Result<Reply, zbus::Error> {
            let proxy = zbus::blocking::Proxy::new(&client, PORTAL_NAME, PORTAL_PATH, CHOOSER)?;
            let handle = ObjectPath::try_from("/org/freedesktop/portal/desktop/request/t/9")?;
            let none: HashMap<&str, Value<'_>> = HashMap::new();
            proxy.call::<_, _, Reply>("OpenFile", &(handle, "org.example.App", "", "", none))
        })
    };
    let Ok(Message::Pick(request)) = messages.recv_timeout(Duration::from_secs(5)) else {
        return Err("no Pick".into());
    };
    let closer = zbus::blocking::Proxy::new(
        &client,
        PORTAL_NAME,
        "/org/freedesktop/portal/desktop/request/t/9",
        "org.freedesktop.impl.portal.Request",
    )?;
    closer.call::<_, _, ()>("Close", &())?;
    let Ok(Message::PickWithdrawn(token)) = messages.recv_timeout(Duration::from_secs(5)) else {
        return Err("Close posted no withdrawal".into());
    };
    assert_eq!(token, request.token);

    // The window side: the request is withdrawn, its window asked closed,
    // and the call that waits is answered as cancelled.
    let mut rig = Rig::new(&dir);
    let mut asked = *request;
    asked.current_folder = Some(dir.clone());
    let (id, _) = rig.open(asked, 4);
    rig.pickers.take_asks();
    rig.pickers.withdraw(&token);
    assert_eq!(rig.pickers.take_asks(), [Ask::Close(token.clone())]);
    assert_eq!(rig.pickers.unbind(&token), Some(id));
    assert!(rig.pickers.is_empty());
    let reply = caller.join().map_err(|_| "the caller thread panicked")??;
    assert_eq!(reply.0, 1);

    // The person closing the window cancels too, once.
    let mut asked = request_for(&dir, "p7");
    let answer = asked.answer.clone();
    asked.current_folder = Some(dir.clone());
    let (id, _) = rig.open(asked, 5);
    rig.pickers.closed(id);
    assert_eq!(answer.peek(), Some(None));
    assert!(rig.pickers.is_empty());
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

fn request_for(dir: &Path, token: &str) -> Request {
    let mut asked = request(Mode::Open, dir);
    asked.token = token.to_owned();
    asked
}

#[test]
fn the_parent_handle_is_imported() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("parent");
    let mut rig = Rig::new(&dir);
    let mut asked = request_for(&dir, "p1");
    asked.parent_window = "wayland:abc123".to_owned();
    asked.title = "Upload photo".to_owned();
    let side = SideData::catalogue(&dir);
    rig.pickers
        .request(asked, side, &dir, false, Instant::now());
    let asks = rig.pickers.take_asks();
    let [Ask::Open {
        token,
        spec,
        parent,
    }] = &asks[..]
    else {
        return Err(format!("one window asked: {asks:?}").into());
    };
    assert_eq!(token, "p1");
    // The host's `set_window_parent` takes the word as the portal gave it.
    assert_eq!(parent.as_deref(), Some("wayland:abc123"));
    assert_eq!(spec.title, "Upload photo");
    assert_eq!(spec.size, (780, 560));
    assert_eq!(spec.min_size, Some((520, 380)));
    assert_eq!(spec.input, celestina_app::WindowInput::Controls);
    // Another window system's handle, or none, is a plain window; the
    // default title names the mode.
    for word in ["x11:1234", "", "wayland:"] {
        let mut asked = request_for(&dir, "p2");
        asked.parent_window = word.to_owned();
        let side = SideData::catalogue(&dir);
        rig.pickers
            .request(asked, side, &dir, false, Instant::now());
        let asks = rig.pickers.take_asks();
        let [Ask::Open { parent, spec, .. }] = &asks[..] else {
            return Err("one window asked".into());
        };
        assert_eq!(*parent, None, "{word:?}");
        assert_eq!(spec.title, copy::PICK_TITLE_OPEN);
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn view_choice_is_kept_per_app() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("views");
    let config = temp("views-config");
    touch(&dir, &["a.txt"]);
    let mut rig = Rig::new(&dir);
    let first = request_for(&dir, "p1");
    let (id, _) = rig.open(first, 1);
    assert_eq!(rig.pickers.get(id).map(|p| p.mode), Some(ViewMode::List));
    let fx = rig.click(id, window::view_key());
    assert!(fx.view_changed);
    assert_eq!(rig.pickers.get(id).map(|p| p.mode), Some(ViewMode::Grid));
    rig.pickers.remember(&config, "org.example.App");
    rig.click(id, window::cancel_key());

    // The same app opens as it left it; another app opens as a list.
    let (id2, _) = rig.open(request_for(&dir, "p2"), 2);
    assert_eq!(rig.pickers.get(id2).map(|p| p.mode), Some(ViewMode::Grid));
    let mut other = request_for(&dir, "p3");
    other.app_id = "org.example.Other".to_owned();
    let (id3, _) = rig.open(other, 3);
    assert_eq!(rig.pickers.get(id3).map(|p| p.mode), Some(ViewMode::List));
    // The grid shows its cells in the view.
    let view = build(rig.pickers.get(id2).ok_or("picker")?, (780.0, 560.0));
    assert!(find(&view, crate::window::views::list_key()).is_some());

    // A later run reads it back from the settings file.
    let stored = crate::settings::load_from(&crate::settings::file_in(&config));
    let mut later = Pickers::default();
    later.load_views(&stored.picker_views);
    assert_eq!(later.view_of("org.example.App"), ViewMode::Grid);
    assert_eq!(later.view_of("org.example.Other"), ViewMode::List);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&config);
    Ok(())
}

// ----- fix round 1

/// Records what the pickers watch.
#[derive(Clone, Default)]
struct Spy(Arc<Mutex<Vec<String>>>);

impl siderita_parts::watch::Backend for Spy {
    fn watch(&mut self, folder: &Path) -> bool {
        if let Ok(mut log) = self.0.lock() {
            log.push(format!("watch {}", folder.display()));
        }
        true
    }
    fn unwatch(&mut self, folder: &Path) {
        if let Ok(mut log) = self.0.lock() {
            log.push(format!("unwatch {}", folder.display()));
        }
    }
}

fn listed_names(rig: &Rig, id: WindowId) -> Vec<String> {
    rig.pickers
        .get(id)
        .map(|p| p.listed().iter().map(|e| e.name()).collect())
        .unwrap_or_default()
}

#[test]
fn side_panel_opens_recent_and_trash_and_has_no_eject() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("side");
    touch(&dir, &["seen.txt"]);
    let mut rig = Rig::new(&dir);
    rig.pickers.io.trash = Arc::new(|| Ok(Vec::new()));
    let seen = dir.join("seen.txt");
    rig.pickers.io.recent = Arc::new(move || {
        vec![crate::recent::RecentItem {
            path: seen.clone(),
            name: "seen.txt".to_owned(),
            stamp: String::new(),
        }]
    });
    let mut side = SideData::catalogue(&dir);
    side.volumes.push(crate::window::side::Volume {
        row: crate::window::side::SideRow {
            label: "Stick".to_owned(),
            icon: "hard-drive",
            target: crate::window::Location::Folder(dir.clone()),
        },
        mounted: true,
        device: "/dev/sdb1".to_owned(),
        system: false,
        can_label: false,
    });
    let (token, answer) = ("p1".to_owned(), Answer::default());
    let mut asked = request(Mode::Open, &dir);
    asked.answer = answer;
    rig.pickers
        .request(asked, side, &dir, false, Instant::now());
    let id = WindowId(1);
    rig.pickers.bound(&token, id);
    rig.pump();

    let picker = rig.pickers.get(id).ok_or("picker")?;
    let view = build(picker, (780.0, 560.0));
    let places = &picker.side_places();
    assert!(places.contains(&crate::window::Location::Recent));
    assert!(places.contains(&crate::window::Location::Trash));
    // The volume row is there; its eject button is not.
    assert!(find(
        &view,
        crate::window::side::row_key(crate::window::side::Section::Devices, 0)
    )
    .is_some());
    assert!(find(&view, crate::window::side::eject_key(0)).is_none());

    let recent = crate::window::side::row_key(crate::window::side::Section::Places, 7);
    let target = picker.side_target(recent);
    assert_eq!(target, Some(crate::window::Location::Recent));
    rig.click(id, recent);
    assert_eq!(listed_names(&rig, id), ["seen.txt"]);
    assert!(rig
        .pickers
        .get(id)
        .is_some_and(|p| p.place() == crate::window::Location::Recent));
    // The recent row can be chosen and answers its path.
    let path = dir.join("seen.txt");
    rig.click_entry(id, &path, KeyMods::default());
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![path])
    );
    let trash = crate::window::side::row_key(crate::window::side::Section::Places, 8);
    rig.click(id, trash);
    assert!(listed_names(&rig, id).is_empty());
    assert!(rig
        .pickers
        .get(id)
        .is_some_and(|p| p.place() == crate::window::Location::Trash));
    // A mounted volume opens its folder.
    rig.click(
        id,
        crate::window::side::row_key(crate::window::side::Section::Devices, 0),
    );
    assert!(rig
        .pickers
        .get(id)
        .is_some_and(|p| p.place() == crate::window::Location::Folder(dir.clone())));
    Ok(())
}

#[test]
fn grid_wants_thumbnails_for_images_only() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("thumbs");
    touch(&dir, &["a.png", "b.mp4", "c.mp3", "d.txt"]);
    let mut rig = Rig::new(&dir);
    let (id, _) = rig.open(request(Mode::Open, &dir), 1);
    rig.click(id, window::view_key());
    let picker = rig.pickers.get(id).ok_or("picker")?;
    assert_eq!(picker.mode, ViewMode::Grid);
    let _ = build(picker, (780.0, 560.0));
    let wants: Vec<String> = picker
        .wants()
        .iter()
        .filter_map(|w| w.path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    assert_eq!(wants, ["a.png"]);
    Ok(())
}

#[test]
fn top_bar_searches_edits_the_path_and_obeys_shortcuts() -> Result<(), Box<dyn std::error::Error>> {
    use siderita_parts::navigation as nav;
    let dir = temp("bar");
    touch(&dir, &["note.txt", ".hid"]);
    assert!(fs::create_dir_all(dir.join("sub")).is_ok());
    touch(&dir.join("sub"), &["note2.txt", "other.txt"]);
    let mut rig = Rig::new(&dir);
    let (id, _) = rig.open(request(Mode::Open, &dir), 1);
    let at = |rig: &mut Rig,
              f: &dyn Fn(&mut window::Picker) -> Fx|
     -> Result<Fx, Box<dyn std::error::Error>> {
        let fx = rig.pickers.event(id, |p, _| f(p)).ok_or("fx")?;
        rig.pump();
        Ok(fx)
    };

    // Ctrl+F opens the pill and asks for its field; Ctrl+H shows hidden.
    let fx = at(&mut rig, &|p| p.shortcut(nav::PICK_SEARCH))?;
    assert_eq!(fx.focus, Some(crate::window::bar::search_field_key()));
    let view = build(rig.pickers.get(id).ok_or("picker")?, (780.0, 560.0));
    assert!(find(&view, crate::window::bar::search_field_key()).is_some());
    assert!(!listed_names(&rig, id).contains(&".hid".to_owned()));
    at(&mut rig, &|p| p.shortcut(nav::PICK_HIDDEN))?;
    assert!(listed_names(&rig, id).contains(&".hid".to_owned()));
    // Ctrl+L edits the path and asks for its field.
    let fx = at(&mut rig, &|p| p.shortcut(nav::EDIT_PATH))?;
    assert_eq!(fx.focus, Some(crate::window::bar::path_field_key()));
    assert!(rig.pickers.get(id).is_some_and(|p| p.editing_path));

    // A typed path navigates.
    let target = dir.join("sub");
    let text = target.to_string_lossy().into_owned();
    let fx = rig
        .pickers
        .event(id, |p, io| p.typed(&text, io, Instant::now()))
        .ok_or("fx")?;
    assert!(fx.redraw);
    rig.pump();
    assert!(listed_names(&rig, id).contains(&"other.txt".to_owned()));
    let back = dir.to_string_lossy().into_owned();
    rig.pickers
        .event(id, |p, io| p.typed(&back, io, Instant::now()));
    rig.pump();

    // The search walks below the folder; hits under it are listed.
    rig.pickers.event(id, |p, io| {
        p.start_search("note".to_owned(), io);
        Fx::default()
    });
    rig.pump();
    let mut found = listed_names(&rig, id);
    found.sort();
    assert_eq!(found, ["note.txt", "note2.txt"]);
    // Clearing the text returns to the folder.
    at(&mut rig, &|p| {
        p.search_edited(String::new(), Instant::now());
        Fx::default()
    })?;
    assert!(!listed_names(&rig, id).contains(&"other.txt".to_owned()));
    assert!(listed_names(&rig, id).contains(&"sub".to_owned()));

    // None of the keys act while the question is up.
    let fresh = temp("bar-ask");
    touch(&fresh, &["exists.txt"]);
    let mut rig = Rig::new(&fresh);
    let mut save = request(Mode::Save, &fresh);
    save.current_name = "exists.txt".to_owned();
    let (id, _) = rig.open(save, 1);
    rig.click(id, window::accept_key());
    assert!(rig.pickers.get(id).is_some_and(|p| p.overwrite.is_some()));
    let fx = rig
        .pickers
        .event(id, |p, _| p.shortcut(nav::PICK_HIDDEN))
        .ok_or("fx")?;
    assert!(!fx.redraw);
    assert!(rig.pickers.get(id).is_some_and(|p| !p.show_hidden));
    Ok(())
}

#[test]
fn the_folder_on_screen_is_watched_and_follows_changes() {
    let dir = temp("watch");
    touch(&dir, &["one.txt"]);
    let spy = Spy::default();
    let mut rig = Rig::new(&dir);
    rig.pickers.io.watches.set_backend(Box::new(spy.clone()));
    let (id, _) = rig.open(request(Mode::Open, &dir), 1);
    let log = || spy.0.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(log(), [format!("watch {}", dir.display())]);
    assert_eq!(listed_names(&rig, id), ["one.txt"]);

    touch(&dir, &["two.txt"]);
    rig.pickers.changed(Some(dir.clone()), Instant::now());
    rig.pump();
    let mut names = listed_names(&rig, id);
    names.sort();
    assert_eq!(names, ["one.txt", "two.txt"]);

    rig.pickers.closed(id);
    assert_eq!(
        log().last().cloned(),
        Some(format!("unwatch {}", dir.display()))
    );
}

#[test]
fn dimmed_rows_fade_without_the_cut_italic() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("look");
    touch(&dir, &["a.txt"]);
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Open, &dir);
    asked.directory = true;
    let (id, _) = rig.open(asked, 1);
    let entry = rig
        .pickers
        .get(id)
        .and_then(|p| p.listed().first().copied().cloned())
        .ok_or("entry")?;
    let dim = crate::window::views::look_of(&entry, false, true);
    let cut = crate::window::views::look_of(&entry, true, false);
    assert_eq!((dim.opacity, dim.italic), (cut.opacity, false));
    assert!(cut.italic);
    Ok(())
}

#[test]
fn a_latin_1_file_name_answers_with_percent_encoded_bytes() -> Result<(), Box<dyn std::error::Error>>
{
    use std::os::unix::ffi::OsStrExt;
    let dir = temp("latin");
    let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
    let path = dir.join(name);
    assert!(fs::write(&path, b"x").is_ok());
    let (client, _server, messages) = served()?;
    let wanted = path.clone();
    let (reply, _) = call(&client, &messages, "OpenFile", Vec::new(), move |_| {
        Some(vec![wanted])
    })?;
    let uri = uris(&reply).pop().ok_or("a uri")?;
    assert!(uri.starts_with("file:///"), "{uri}");
    assert!(uri.ends_with("/caf%E9.txt"), "{uri}");
    assert_eq!(uri, uri_of(&path)?);
    // The picker itself lists and chooses the raw name.
    let mut rig = Rig::new(&dir);
    let (id, _) = rig.open(request(Mode::Open, &dir), 1);
    rig.click_entry(id, &path, KeyMods::default());
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![path])
    );
    Ok(())
}

#[test]
fn choices_come_back_with_the_answer() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp("choices");
    touch(&dir, &["a.png"]);
    let (client, _server, messages) = served()?;
    let png = ("Png".to_owned(), vec![(0u32, "*.png".to_owned())]);
    let options = vec![
        (
            "choices",
            Value::from(vec![(
                "ro".to_owned(),
                "_Read only".to_owned(),
                Vec::<(String, String)>::new(),
                "false".to_owned(),
            )]),
        ),
        ("filters", Value::from(vec![png.clone()])),
        ("accept_label", Value::from("_Send")),
    ];
    let wanted = dir.join("a.png");
    let folder = dir.clone();
    let (reply, request) = call(&client, &messages, "OpenFile", options, move |asked| {
        // The window toggles the box and accepts, as a person would.
        let mut asked_here = request_for(&folder, "p1");
        asked_here.choices = asked.choices.clone();
        asked_here.filters = asked.filters.clone();
        asked_here.picked = asked.picked.clone();
        let mut rig = Rig::new(&folder);
        let (id, _) = rig.open(asked_here, 1);
        let toggle = siderita_parts::pick::choices::choice_key(0);
        let small = rig.pickers.get(id).map(|p| build(p, (520.0, 380.0)));
        assert!(small.is_some_and(|view| find(&view, toggle).is_some()));
        rig.click(id, toggle);
        rig.click_entry(id, &wanted, KeyMods::default());
        rig.click(id, window::accept_key());
        Some(vec![wanted])
    })?;
    assert_eq!(request.accept_label, "Send");
    assert_eq!(request.choices[0].label, "Read only");
    let got = |key: &str| reply.1.get(key).and_then(|v| v.try_clone().ok());
    assert_eq!(
        got("choices").and_then(|v| Vec::<(String, String)>::try_from(v).ok()),
        Some(vec![("ro".to_owned(), "true".to_owned())])
    );
    assert_eq!(
        got("current_filter").and_then(|v| <(String, Vec<(u32, String)>)>::try_from(v).ok()),
        Some(png)
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn the_current_filter_opens_selected() {
    let dir = temp("current-filter");
    touch(&dir, &["a.png", "c.txt"]);
    let mut rig = Rig::new(&dir);
    let text = Filter::new("Text", ["*.txt".to_owned()]);
    let mut asked = request(Mode::Open, &dir);
    asked.filters = vec![Filter::new("Png", ["*.png".to_owned()]), text.clone()];
    asked.current_filter = Some(text);
    let (id, _) = rig.open(asked, 1);
    assert_eq!(rig.pickers.get(id).map(|p| p.filter), Some(2));
    assert_eq!(listed_names(&rig, id), ["c.txt"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_current_file_sets_folder_and_name() {
    let dir = temp("current-file");
    let sub = dir.join("sub");
    assert!(fs::create_dir_all(&sub).is_ok());
    touch(&sub, &["informe.md"]);
    let mut rig = Rig::new(&dir);
    let mut asked = request(Mode::Save, &dir);
    asked.current_name = "other.md".to_owned();
    asked.current_file = Some(sub.join("informe.md"));
    let (id, _) = rig.open(asked, 1);
    let picker = rig.pickers.get(id);
    assert_eq!(picker.and_then(|p| p.location()), Some(sub.as_path()));
    assert_eq!(picker.map(|p| p.name.as_str()), Some("informe.md"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn typing_on_the_picker_goes_to_the_name() {
    let dir = temp("typed");
    touch(&dir, &["alfa.txt", "beta.txt", "br a.txt", "br b.txt"]);
    let mut rig = Rig::new(&dir);
    let (id, _answer) = rig.open(request(Mode::Open, &dir), 1);
    let list = crate::window::views::list_key();
    // The space is part of the name, not the answer.
    for c in ['b', 'r', ' ', 'b'] {
        let none = KeyMods::default();
        rig.event(id, UiEvent::Key(list, celestina_ui::ListKey::Char(c), none));
    }
    assert_eq!(
        rig.pickers.get(id).map(|p| p.answer_paths()),
        Some(vec![dir.join("br b.txt")])
    );
}
