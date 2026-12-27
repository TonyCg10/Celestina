//! `org.freedesktop.impl.portal.FileChooser` and the `Request` object each
//! call exposes: every call becomes a [`Message::Pick`] for the window and
//! waits for its answer; answers shaped as the Qt backend's (`uris`,
//! `writable`).

use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

use siderita_parts::pick::{
    options::{
        bool_option, choices, compose_save_files, current_file, current_folder, file_names,
        filtering, label, picked_results, string_option, Options,
    },
    Answer, Answered, Mode, Picked, Request,
};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::{
    app::Message,
    services::{deliver, Post},
};

const RESPONSE_SUCCESS: u32 = 0;
const RESPONSE_CANCELLED: u32 = 1;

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
        let picked: Answered<Picked> = Answered::default();
        let filtering = filtering(options);
        let request = Request {
            token: token.clone(),
            mode: call.mode,
            app_id: call.app_id,
            parent_window: call.parent_window,
            title: call.title,
            accept_label: label(&string_option(options, "accept_label").unwrap_or_default()),
            multiple: bool_option(options, "multiple") && !saving_many,
            directory: bool_option(options, "directory") || saving_many,
            current_folder: current_folder(options),
            current_name: string_option(options, "current_name").unwrap_or_default(),
            filters: filtering.filters,
            current_filter: filtering.current,
            choices: choices(options),
            current_file: current_file(options),
            picked: picked.clone(),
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
                picked_results(
                    &mut results,
                    picked.peek().unwrap_or_default(),
                    filtering.wire,
                );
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
