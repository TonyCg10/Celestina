//! The editor's workers: measure a picture, decode its preview, save the
//! edit. Each runs on a thread of its own and posts one `EditPost`.

use std::{path::Path, thread};

use celestina_app::worker::Delivery;
use celestina_image::Decoded;
use fluorita_core::{EditCapabilities, MediaKind};
use fluorita_engine::edit_store;

use super::{
    desk::Work,
    save::{self, Prepared, SaveReport, SaveSeams},
    PREVIEW_PX,
};
use crate::toolbox::Tools;

/// What a worker tells the loop.
pub enum EditPost<T> {
    Opened {
        id: u64,
        result: Result<Prepared, String>,
    },
    Decoded {
        id: u64,
        ticket: u64,
        result: Result<Decoded, String>,
    },
    Saved {
        id: u64,
        report: SaveReport,
    },
    /// The save worker waits for a frame to draw the marks in.
    Wake,
    /// What a worker of the application's own tells the loop (a trim's).
    Other(T),
}

/// Starts `work` on a thread; one that will not start answers as a failure.
pub fn start<T: Send + 'static>(
    work: Work,
    tools: Tools,
    adopt: fn(&Path),
    post: Delivery<EditPost<T>>,
) {
    let name = match &work {
        Work::Prepare { .. } => "fluorita-edit-open",
        Work::Decode { .. } => "fluorita-edit-decode",
        Work::Save { .. } => "fluorita-edit-save",
    };
    let spawned = thread::Builder::new().name(name.to_owned()).spawn(move || {
        match work {
            Work::Prepare { id, path } => {
                let result = open(&path);
                post(EditPost::Opened { id, result });
            }
            Work::Decode { id, ticket, path } => {
                let result = celestina_image::decode_fitted_file(&path, PREVIEW_PX)
                    .map_err(|error| error.to_string());
                post(EditPost::Decoded { id, ticket, result });
            }
            Work::Save { id, job, cancel } => {
                let store = edit_store::default_path();
                let seams = SaveSeams {
                    bin: tools.bin.as_ref(),
                    store: store.as_deref(),
                    adopt: &adopt,
                };
                let report = save::land(&job, &seams, tools.raster.as_ref(), &cancel);
                post(EditPost::Saved { id, report });
            }
        };
    });
    if let Err(error) = spawned {
        eprintln!("fluorita-rust: the editor's worker did not start: {error}");
    }
}

fn open(path: &Path) -> Result<Prepared, String> {
    let capabilities = EditCapabilities::of(MediaKind::Image, path);
    let store = edit_store::default_path();
    save::prepare(path, capabilities, store.as_deref())
}
