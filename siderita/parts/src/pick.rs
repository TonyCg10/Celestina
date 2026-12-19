//! The portal file chooser's request, its filters and its one answer, with no
//! host: the service posts a [`Request`], the picker window answers it.

use std::{
    fmt,
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use siderita_model::copy;

/// Which portal method asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Open,
    Save,
    /// `SaveFiles`: the answer is one folder; the service composes the names.
    Saves,
}

/// A name filter: the patterns it matches file names with (none: every file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub name: String,
    pub patterns: Vec<String>,
}

impl Filter {
    /// The filter that is always first.
    pub fn all() -> Filter {
        Filter {
            name: copy::PICK_FILTER_ALL.to_owned(),
            patterns: Vec::new(),
        }
    }

    /// A caller's filter. Tabs and line breaks in the name become a space and
    /// a pattern that holds one (or `|`) widens to `*`, so the caller's text
    /// cannot shift the fields of [`Filter::wire_line`].
    pub fn new(name: &str, patterns: impl IntoIterator<Item = String>) -> Filter {
        Filter {
            name: name
                .chars()
                .map(|c| {
                    if matches!(c, '\t' | '\n' | '\r') {
                        ' '
                    } else {
                        c
                    }
                })
                .collect(),
            patterns: patterns
                .into_iter()
                .map(|p| {
                    if p.contains(['\t', '\n', '\r', '|']) {
                        "*".to_owned()
                    } else {
                        p
                    }
                })
                .collect(),
        }
    }

    /// `name\tpattern|pattern`, as the Qt chooser took it.
    pub fn wire_line(&self) -> String {
        format!("{}\t{}", self.name, self.patterns.join("|"))
    }

    /// Whether a file called `name` passes (case-insensitive globs).
    pub fn matches(&self, name: &str) -> bool {
        if self.patterns.is_empty() {
            return true;
        }
        let name: Vec<char> = name.to_lowercase().chars().collect();
        self.patterns.iter().any(|pattern| {
            let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
            glob(&pattern, &name)
        })
    }
}

/// `*` and `?` over chars, without recursion.
fn glob(pattern: &[char], name: &[char]) -> bool {
    let (mut p, mut n) = (0, 0);
    let mut resume: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                resume = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || *c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match resume {
                Some((star, at)) => {
                    resume = Some((star, at + 1));
                    p = star + 1;
                    n = at + 1;
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// The globs a MIME pattern stands for; an unknown type widens to `*`
/// rather than hiding files.
pub fn globs_for_mime(mime: &str) -> Vec<String> {
    let globs: &[&str] = match mime {
        "image/*" => &[
            "*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.bmp", "*.svg", "*.avif", "*.tif",
            "*.tiff", "*.ico", "*.heic",
        ],
        "video/*" => &[
            "*.mp4", "*.mkv", "*.webm", "*.mov", "*.avi", "*.m4v", "*.mpg", "*.mpeg", "*.wmv",
        ],
        "audio/*" => &[
            "*.mp3", "*.flac", "*.ogg", "*.opus", "*.wav", "*.m4a", "*.aac", "*.wma",
        ],
        "text/*" => &[
            "*.txt", "*.md", "*.csv", "*.log", "*.json", "*.xml", "*.yml", "*.yaml",
        ],
        "application/pdf" => &["*.pdf"],
        "image/png" => &["*.png"],
        "image/jpeg" => &["*.jpg", "*.jpeg"],
        "image/gif" => &["*.gif"],
        "image/webp" => &["*.webp"],
        "image/svg+xml" => &["*.svg"],
        "text/plain" => &["*.txt", "*.md", "*.log"],
        "text/csv" => &["*.csv"],
        "application/json" => &["*.json"],
        "application/zip" => &["*.zip"],
        _ => &["*"],
    };
    globs.iter().map(|glob| (*glob).to_owned()).collect()
}

/// The portal's `a(sa(us))` filter list: kind 0 is a glob, 1 a MIME type.
pub fn filters_from(list: Vec<(String, Vec<(u32, String)>)>) -> Vec<Filter> {
    list.into_iter()
        .map(|(name, patterns)| {
            Filter::new(
                &name,
                patterns.into_iter().flat_map(|(kind, pattern)| {
                    if kind == 1 {
                        globs_for_mime(&pattern)
                    } else {
                        vec![pattern]
                    }
                }),
            )
        })
        .collect()
}

#[derive(Default)]
struct Slot {
    value: Option<Option<Vec<PathBuf>>>,
    waker: Option<Waker>,
}

/// The one answer of a request: the chosen paths, or `None` for a cancel.
/// The first [`Answer::send`] wins; the service awaits it.
#[derive(Clone, Default)]
pub struct Answer(Arc<Mutex<Slot>>);

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Answer")
    }
}

impl Answer {
    /// Answers once; `false` when it was answered already.
    pub fn send(&self, paths: Option<Vec<PathBuf>>) -> bool {
        let Ok(mut slot) = self.0.lock() else {
            return false;
        };
        if slot.value.is_some() {
            return false;
        }
        slot.value = Some(paths);
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
        true
    }

    /// What was answered, if anything, without consuming it.
    pub fn peek(&self) -> Option<Option<Vec<PathBuf>>> {
        self.0.lock().ok().and_then(|slot| slot.value.clone())
    }

    /// Resolves with the answer.
    pub fn wait(&self) -> Wait {
        Wait(self.clone())
    }
}

/// [`Answer::wait`].
pub struct Wait(Answer);

impl Future for Wait {
    type Output = Option<Vec<PathBuf>>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Ok(mut slot) = (self.0).0.lock() else {
            return Poll::Ready(None);
        };
        match slot.value.take() {
            Some(value) => Poll::Ready(value),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// One `OpenFile`, `SaveFile` or `SaveFiles` call.
#[derive(Debug)]
pub struct Request {
    pub token: String,
    pub mode: Mode,
    pub app_id: String,
    /// `wayland:<handle>` or another window system's word, as given.
    pub parent_window: String,
    pub title: String,
    pub accept_label: String,
    pub multiple: bool,
    pub directory: bool,
    pub current_folder: Option<PathBuf>,
    pub current_name: String,
    pub filters: Vec<Filter>,
    pub answer: Answer,
}
