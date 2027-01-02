//! Keeping the clipboard after the application that copied closes: the bytes
//! of the live selection the shell offers again when its owner goes away.
//! Memory only, never persisted.

use celestina_shell::clipboard::{Content, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, PNG_MIME};

/// Types kept beside the one the history records, so a paste after the owner
/// closed still carries files, rich text and the picture.
const EXTRA: [&str; 4] = [
    "text/html",
    "text/uri-list",
    "x-special/gnome-copied-files",
    PNG_MIME,
];

/// The offered types to read besides `read`, each with its byte bound.
pub fn extras<'a>(mimes: &'a [String], read: Option<&str>) -> Vec<(&'a str, usize)> {
    EXTRA
        .iter()
        .filter_map(|wanted| {
            let offered = mimes
                .iter()
                .find(|mime| mime.eq_ignore_ascii_case(wanted))?;
            if read.is_some_and(|read| read.eq_ignore_ascii_case(offered)) {
                return None;
            }
            let bound = if *wanted == PNG_MIME {
                MAX_IMAGE_BYTES
            } else {
                MAX_TEXT_BYTES
            };
            Some((offered.as_str(), bound))
        })
        .collect()
}

/// One selection as the worker can offer it again. It prints nothing.
#[derive(Default)]
pub struct Snapshot {
    /// What the history records of it, when it records something.
    pub content: Option<Content>,
    /// The other types, as their owner spelled them.
    pub extras: Vec<(String, Vec<u8>)>,
    /// Whether the history held `content` when the snapshot was taken. Only
    /// then does it go once the content leaves the history; a text offered
    /// while paused was never an entry, and no change of the history ends it.
    pub held: bool,
}

impl Snapshot {
    pub fn is_empty(&self) -> bool {
        self.content.is_none() && self.extras.is_empty()
    }

    /// Every type it can answer.
    pub fn mimes(&self) -> Vec<&str> {
        let mut mimes: Vec<&str> = self
            .content
            .as_ref()
            .map(|content| content.mimes().to_vec())
            .unwrap_or_default();
        for (mime, _) in &self.extras {
            if !mimes.iter().any(|held| held.eq_ignore_ascii_case(mime)) {
                mimes.push(mime);
            }
        }
        mimes
    }

    /// The bytes it serves as `mime`.
    pub fn bytes(&self, mime: &str) -> Option<&[u8]> {
        if let Some((_, bytes)) = self
            .extras
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(mime))
        {
            return Some(bytes);
        }
        let content = self.content.as_ref()?;
        content
            .mimes()
            .iter()
            .any(|offered| offered.eq_ignore_ascii_case(mime))
            .then(|| {
                content
                    .as_text()
                    .map(str::as_bytes)
                    .or_else(|| content.as_png())
                    .unwrap_or_default()
            })
    }
}
