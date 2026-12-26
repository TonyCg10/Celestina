//! `org.freedesktop.impl.portal.FileChooser` and the `Request` object each
//! call exposes: every call becomes a [`Message::Pick`] for the window and
//! waits for its answer; answers shaped as the Qt backend's (`uris`,
//! `writable`).

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use siderita_parts::pick::{filters_from, Answer, Filter, Mode, Request};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::{
    app::Message,
    services::{deliver, Post},
};

const RESPONSE_SUCCESS: u32 = 0;
const RESPONSE_CANCELLED: u32 = 1;

type Options = HashMap<String, OwnedValue>;
type Reply = (u32, Options);

/// What a method call carries besides the object server.
struct Call {
    handle: OwnedObjectPath,
    mode: Mode,
    app_id: String,
    parent_window: String,
    title: String,
    options: Options,
}

/// The served chooser.
pub struct FileChooser {
    post: Post,
    next: AtomicU64,
}

impl FileChooser {
    pub fn new(post: Post) -> FileChooser {
        FileChooser {
            post,
            next: AtomicU64::new(1),
        }
    }

    async fn run(&self, server: &zbus::ObjectServer, call: Call) -> Reply {
        let token = format!("p{}", self.next.fetch_add(1, Ordering::Relaxed));
        let options = &call.options;
        let saving_many = call.mode == Mode::Saves;
        let requested_names = if saving_many {
            file_names(options)
        } else {
            Vec::new()
        };
        let answer = Answer::default();
        let request = Request {
            token: token.clone(),
            mode: call.mode,
            app_id: call.app_id,
            parent_window: call.parent_window,
            title: call.title,
            accept_label: string_option(options, "accept_label").unwrap_or_default(),
            multiple: bool_option(options, "multiple") && !saving_many,
            directory: bool_option(options, "directory") || saving_many,
            current_folder: current_folder(options),
            current_name: string_option(options, "current_name").unwrap_or_default(),
            filters: filters(options),
            answer: answer.clone(),
        };
        let writable = writable(call.mode, options);
        let object = RequestObject {
            token,
            post: self.post.clone(),
        };
        let _ = server.at(&call.handle, object).await;
        let chosen = if deliver(&self.post, Message::Pick(Box::new(request))) {
            answer.wait().await
        } else {
            None
        };
        let _ = server.remove::<RequestObject, _>(&call.handle).await;
        match chosen {
            Some(paths) if !paths.is_empty() => {
                let paths = if saving_many {
                    compose_save_files(&paths[0], &requested_names)
                } else {
                    paths
                };
                let uris: Vec<String> = paths
                    .iter()
                    .filter_map(|path| celestina_core::file_uri::from_path(path))
                    .collect();
                if uris.is_empty() {
                    return (RESPONSE_CANCELLED, HashMap::new());
                }
                let mut results: Options = HashMap::new();
                if let Ok(value) = OwnedValue::try_from(Value::from(uris)) {
                    results.insert("uris".to_owned(), value);
                }
                if let Ok(value) = OwnedValue::try_from(Value::from(writable)) {
                    results.insert("writable".to_owned(), value);
                }
                (RESPONSE_SUCCESS, results)
            }
            _ => (RESPONSE_CANCELLED, HashMap::new()),
        }
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    async fn open_file(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> Reply {
        let call = Call {
            handle,
            mode: Mode::Open,
            app_id,
            parent_window,
            title,
            options,
        };
        self.run(server, call).await
    }

    async fn save_file(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> Reply {
        let call = Call {
            handle,
            mode: Mode::Save,
            app_id,
            parent_window,
            title,
            options,
        };
        self.run(server, call).await
    }

    async fn save_files(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        handle: OwnedObjectPath,
        app_id: String,
        parent_window: String,
        title: String,
        options: Options,
    ) -> Reply {
        let call = Call {
            handle,
            mode: Mode::Saves,
            app_id,
            parent_window,
            title,
            options,
        };
        self.run(server, call).await
    }
}

/// `org.freedesktop.impl.portal.Request`: `Close()` withdraws the window.
struct RequestObject {
    token: String,
    post: Post,
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestObject {
    fn close(&self) {
        deliver(&self.post, Message::PickWithdrawn(self.token.clone()));
    }
}

/// Whether the choice is granted write access: always when saving and for a
/// chosen folder, which is a place to work in. A file opened alone stays
/// read-only; the public portal has no `writable` option an application
/// could set, so only a direct caller can ask for more.
fn writable(mode: Mode, options: &Options) -> bool {
    match mode {
        Mode::Save | Mode::Saves => true,
        Mode::Open => bool_option(options, "directory") || bool_option(options, "writable"),
    }
}

fn bool_option(options: &Options, key: &str) -> bool {
    options
        .get(key)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

fn string_option(options: &Options, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
}

/// A NUL-terminated byte string option, cut at the NUL.
fn bytes_option(options: &Options, key: &str) -> Option<Vec<u8>> {
    let value = options.get(key)?;
    let bytes = Vec::<u8>::try_from(value.try_clone().ok()?).ok()?;
    Some(bytes.into_iter().take_while(|byte| *byte != 0).collect())
}

fn current_folder(options: &Options) -> Option<PathBuf> {
    let bytes = bytes_option(options, "current_folder").filter(|b| !b.is_empty())?;
    Some(celestina_core::percent::path_from_bytes(&bytes))
}

fn filters(options: &Options) -> Vec<Filter> {
    let Some(Ok(value)) = options.get("filters").map(OwnedValue::try_clone) else {
        return Vec::new();
    };
    match Vec::<(String, Vec<(u32, String)>)>::try_from(value) {
        Ok(list) => filters_from(list),
        Err(_) => Vec::new(),
    }
}

/// The names `SaveFiles` asked for, stripped of any directory.
fn file_names(options: &Options) -> Vec<OsString> {
    let Some(Ok(value)) = options.get("files").map(OwnedValue::try_clone) else {
        return Vec::new();
    };
    let Ok(raw) = Vec::<Vec<u8>>::try_from(value) else {
        return Vec::new();
    };
    raw.into_iter()
        .filter_map(|bytes| {
            let trimmed: Vec<u8> = bytes.into_iter().take_while(|byte| *byte != 0).collect();
            let name = celestina_core::percent::path_from_bytes(&trimmed);
            let name = name.file_name()?.to_os_string();
            (name != OsStr::new(".") && name != OsStr::new("..")).then_some(name)
        })
        .collect()
}

/// `names` inside `folder`, none over an existing file and no two alike:
/// a taken name gets ` (2)`, ` (3)` before its extension.
pub fn compose_save_files(folder: &Path, names: &[OsString]) -> Vec<PathBuf> {
    let mut taken: Vec<PathBuf> = Vec::with_capacity(names.len());
    for name in names {
        let mut candidate = folder.join(name);
        let mut attempt = 2u32;
        while taken.contains(&candidate) || std::fs::symlink_metadata(&candidate).is_ok() {
            candidate = folder.join(numbered(name, attempt));
            let Some(next) = attempt.checked_add(1) else {
                break;
            };
            attempt = next;
        }
        taken.push(candidate);
    }
    taken
}

fn numbered(name: &OsStr, attempt: u32) -> OsString {
    let as_path = Path::new(name);
    let stem = as_path.file_stem().unwrap_or(name);
    let mut out = OsString::from(stem);
    out.push(format!(" ({attempt})"));
    if let Some(extension) = as_path.extension() {
        out.push(".");
        out.push(extension);
    }
    out
}
