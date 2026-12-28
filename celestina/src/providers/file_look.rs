//! Looks at the files of the Island's tray off the loop (CEL-D-050): whether
//! each is there, whether it is a folder, and the thumbnail of a picture. Each
//! look is a thread of its own that ends with it: a file on a mount that does
//! not answer holds that thread and nothing else.

use std::{
    path::{Path, PathBuf},
    thread,
};

use celestina_image::{decode_thumbnail_file, EXTENSIONS};
use celestina_wayland::Sender;

use crate::{
    clipboard::thumb::{Thumb, THUMB_SIDE},
    message::Message,
};

/// What waits for a look before it is done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Send the files to the phone of this id.
    ToPhone(String),
    /// Scan them.
    Analyze,
}

/// What a look saw of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: u64,
    pub gone: bool,
    pub folder: bool,
}

/// What a look tells the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesEvent {
    Found {
        found: Vec<Found>,
        errand: Option<Errand>,
    },
    Thumb(u64, Thumb),
    /// The thumbnails of a look are done.
    Pictured,
}

fn find((id, path): &(u64, PathBuf)) -> Found {
    let seen = std::fs::metadata(path);
    Found {
        id: *id,
        gone: seen.is_err(),
        folder: seen.is_ok_and(|meta| meta.is_dir()),
    }
}

/// The thumbnail of the picture at `path`, with the bounded decoder; `None`
/// for any other file.
fn picture(path: &Path) -> Option<Thumb> {
    let extension = path.extension()?.to_str()?;
    if !EXTENSIONS
        .iter()
        .any(|ok| ok.eq_ignore_ascii_case(extension))
    {
        return None;
    }
    match decode_thumbnail_file(path, THUMB_SIDE) {
        Ok(decoded) => Thumb::new(decoded.width, decoded.height, decoded.rgba),
        Err(err) => {
            // Without the path: the journal is not the place for it.
            tracing::debug!(kind = ?std::mem::discriminant(&err), "files: no thumbnail");
            None
        }
    }
}

/// Runs `body` on a thread; whether it started.
fn spawned(name: &str, body: impl FnOnce() + Send + 'static) -> bool {
    let thread = thread::Builder::new().name(name.to_owned()).spawn(body);
    if let Err(err) = &thread {
        tracing::warn!(%err, "files: no thread to look at them");
    }
    thread.is_ok()
}

/// Looks for `files`, for `errand` when there is one; whether it started. One
/// [`FilesEvent::Found`] answers.
pub fn look(files: Vec<(u64, PathBuf)>, errand: Option<Errand>, sender: Sender<Message>) -> bool {
    spawned("files-look", move || {
        let found = files.iter().map(find).collect();
        let _ = sender.send(Message::Files(FilesEvent::Found { found, errand }));
    })
}

/// Makes the thumbnails of the pictures among `files`, one after another;
/// whether it started. [`FilesEvent::Pictured`] comes last.
pub fn picture_all(files: Vec<(u64, PathBuf)>, sender: Sender<Message>) -> bool {
    spawned("files-thumbs", move || {
        for (id, path) in files {
            let Some(thumb) = picture(&path) else {
                continue;
            };
            if sender
                .send(Message::Files(FilesEvent::Thumb(id, thumb)))
                .is_err()
            {
                return;
            }
        }
        let _ = sender.send(Message::Files(FilesEvent::Pictured));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_at_files_tells_the_gone_the_folders_and_the_pictures() {
        let dir = std::env::temp_dir().join(format!("celestina-look-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let png = dir.join("a.PNG");
        image::RgbaImage::from_pixel(640, 320, image::Rgba([9, 8, 7, 255]))
            .save_with_format(&png, image::ImageFormat::Png)
            .expect("a picture");
        let fake = dir.join("b.png");
        std::fs::write(&fake, b"not a picture").expect("a file");
        let seen = |path: &Path| {
            let found = find(&(1, path.to_owned()));
            (found.gone, found.folder)
        };
        assert_eq!(seen(&png), (false, false));
        assert_eq!(seen(&dir), (false, true));
        assert_eq!(seen(&dir.join("none")), (true, false));

        let thumb = picture(&png).expect("a thumbnail");
        assert_eq!((thumb.width(), thumb.height()), (THUMB_SIDE, 32));
        assert_eq!(picture(&fake), None);
        assert_eq!(picture(&dir), None);
        std::fs::remove_dir_all(&dir).expect("the folder goes");
    }
}
