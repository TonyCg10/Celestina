//! A document's worker thread: owns the `calcita_render::Document` and draws the
//! tiles asked, newest batch first, stale generations dropped; then page text,
//! links, the outline and search slices; edit work first, which may swap it.

use std::{
    collections::VecDeque,
    fmt, io,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use calcita_core::annot::{
    edit::{Base, EditSet},
    view_copy,
};
use calcita_render::{
    Document, Limits, Link, OpenError, OutlineItem, PageText, PxRect, Raster, RenderError,
};

use crate::{
    save::{self, Bin, SaveChoice, SaveError, Saved, Stamp},
    search::Hit,
};

/// A search slice gives the tiles their turn again after this long.
pub const SLICE: Duration = Duration::from_millis(2);

/// One tile to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub gen: u64,
    pub page: usize,
    pub scale: f32,
    pub region: PxRect,
}

/// Text-layer work, done while no tile waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    Text(usize),
    Links(usize),
    Outline,
}

/// Edit-mode work, done before any tile.
pub enum EditWork {
    /// Reads the file's annotations, page boxes and form, and its stamp.
    Begin { session: u64, path: PathBuf },
    /// Draws the view copy of `path` with `edits` (`None`: without edits)
    /// from now on.
    Render {
        revision: u64,
        path: PathBuf,
        edits: Option<EditSet>,
    },
    /// Saves `edits` as `choice` says, then draws the saved file.
    Save {
        path: PathBuf,
        stamp: Stamp,
        edits: EditSet,
        choice: SaveChoice,
        bin: Arc<dyn Bin>,
    },
}

impl fmt::Debug for EditWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditWork::Begin { session, .. } => write!(f, "Begin({session})"),
            EditWork::Render { revision, .. } => write!(f, "Render({revision})"),
            EditWork::Save { choice, .. } => write!(f, "Save({choice:?})"),
        }
    }
}

#[derive(Debug)]
pub enum Answer {
    /// The document opened, with each page's size in points; or why not.
    Opened(Result<Vec<(f32, f32)>, OpenError>),
    Tile {
        request: Request,
        raster: Result<Raster, RenderError>,
    },
    Text {
        page: usize,
        text: Arc<PageText>,
    },
    Links {
        page: usize,
        links: Vec<Link>,
    },
    Outline(Vec<OutlineItem>),
    /// One slice of search `id`: its hits in page order; `done` after the
    /// last page.
    Hits {
        id: u64,
        hits: Vec<Hit>,
        done: bool,
    },
    /// What edit session `session` begins on, or the words that refuse it.
    Began {
        session: u64,
        result: Result<(Base, Stamp), String>,
    },
    /// Revision `revision` is drawn from now on (its bytes, for a restart),
    /// or the words that say why not.
    Revised {
        revision: u64,
        result: Result<Arc<[u8]>, String>,
    },
    /// A save landed, and the saved file is drawn from now on when `bytes`
    /// holds it; or why it did not.
    Saved {
        result: Result<Saved, SaveError>,
        bytes: Option<Arc<[u8]>>,
    },
}

/// An answer of the worker started as `epoch`: a restarted worker's
/// answers carry a new one, so a stuck one's late tiles are told apart.
#[derive(Debug)]
pub struct Reply {
    pub epoch: u32,
    pub answer: Answer,
}

/// How replies reach the loop (the window's `Sender` in the app, a
/// channel in the tests).
pub type Post = Arc<dyn Fn(Reply) + Send + Sync>;

#[derive(Clone, Debug)]
struct SearchRun {
    id: u64,
    query: String,
    next: usize,
}

#[derive(Debug, Default)]
struct Inbox {
    pending: VecDeque<Request>,
    gen: u64,
    /// The request being drawn and since when, for the watchdog.
    busy: Option<(Request, Instant)>,
    jobs: VecDeque<Job>,
    edits: VecDeque<EditWork>,
    search: Option<SearchRun>,
    /// Since when a job or a search slice runs, for the watchdog.
    job_since: Option<Instant>,
    quit: bool,
}

enum Work {
    Edit(EditWork),
    Tile(Request),
    Job(Job),
    Search(SearchRun),
}

#[derive(Debug, Default)]
struct Shared {
    inbox: Mutex<Inbox>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inbox> {
        self.inbox.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The handle the loop keeps; dropping it stops the thread once its
/// current tile is drawn (a stuck one is left behind, never joined).
#[derive(Debug)]
pub struct Worker {
    epoch: u32,
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

/// Overwrites a password's bytes before they are freed.
pub fn wipe(secret: String) {
    let mut bytes = secret.into_bytes();
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
}

impl Worker {
    pub fn spawn(epoch: u32, bytes: Arc<[u8]>, password: String, post: Post) -> io::Result<Worker> {
        let shared = Arc::new(Shared::default());
        let inner = shared.clone();
        let thread = thread::Builder::new()
            .name("calcita-pages".to_owned())
            .spawn(move || run(epoch, bytes, password, &inner, &post))?;
        Ok(Worker {
            epoch,
            shared,
            thread,
        })
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    /// Replaces what is waiting with `batch`, first drawn first; requests of
    /// a generation below `gen` are dropped unless drawn already.
    pub fn ask(&self, gen: u64, batch: Vec<Request>) {
        let mut inbox = self.shared.lock();
        inbox.gen = gen;
        inbox.pending = batch.into();
        drop(inbox);
        self.shared.wake.notify_all();
    }

    /// The tile being drawn and since when.
    pub fn busy(&self) -> Option<(Request, Instant)> {
        self.shared.lock().busy
    }

    /// Queues `job` after those waiting, once.
    pub fn job(&self, job: Job) {
        let mut inbox = self.shared.lock();
        if !inbox.jobs.contains(&job) {
            inbox.jobs.push_back(job);
        }
        drop(inbox);
        self.shared.wake.notify_all();
    }

    /// Starts search `id` for `query` from the first page, or stops the
    /// one running (`None`).
    pub fn search(&self, run: Option<(u64, String)>) {
        self.shared.lock().search = run.map(|(id, query)| SearchRun { id, query, next: 0 });
        self.shared.wake.notify_all();
    }

    /// Queues edit work; a redraw replaces one still waiting.
    pub fn edit(&self, work: EditWork) {
        let mut inbox = self.shared.lock();
        if matches!(work, EditWork::Render { .. }) {
            inbox
                .edits
                .retain(|w| !matches!(w, EditWork::Render { .. }));
        }
        inbox.edits.push_back(work);
        drop(inbox);
        self.shared.wake.notify_all();
    }

    /// Since when a job or a search slice runs.
    pub fn job_since(&self) -> Option<Instant> {
        self.shared.lock().job_since
    }

    /// The thread is gone: it ended (a document that would not open) or
    /// was stopped.
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Stops the thread as a crash would, for the restart's tests.
    #[cfg(test)]
    pub fn kill(&self) {
        self.stop();
    }

    fn stop(&self) {
        self.shared.lock().quit = true;
        self.shared.wake.notify_all();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(epoch: u32, bytes: Arc<[u8]>, password: String, shared: &Shared, post: &Post) {
    let opened = Document::open(bytes, &password);
    wipe(password);
    let mut document = match opened {
        Ok(document) => document,
        Err(error) => {
            post(Reply {
                epoch,
                answer: Answer::Opened(Err(error)),
            });
            return;
        }
    };
    let sizes = (0..document.page_count())
        .map(|page| document.page_size(page))
        .collect();
    post(Reply {
        epoch,
        answer: Answer::Opened(Ok(sizes)),
    });
    while let Some(next) = serve(epoch, &document, shared, post) {
        document = next;
    }
}

/// Serves `document` until the thread stops (`None`) or edit work hands
/// over the document drawn from then on.
fn serve(epoch: u32, document: &Document, shared: &Shared, post: &Post) -> Option<Document> {
    let renderer = document.renderer();
    let limits = Limits::default();
    loop {
        let work = {
            let mut inbox = shared.lock();
            loop {
                if inbox.quit {
                    return None;
                }
                if let Some(work) = inbox.edits.pop_front() {
                    break Work::Edit(work);
                }
                match inbox.pending.pop_front() {
                    Some(request) if request.gen < inbox.gen => continue,
                    Some(request) => {
                        inbox.busy = Some((request, Instant::now()));
                        break Work::Tile(request);
                    }
                    None => {}
                }
                if let Some(job) = inbox.jobs.pop_front() {
                    inbox.job_since = Some(Instant::now());
                    break Work::Job(job);
                }
                if let Some(run) = inbox.search.clone() {
                    inbox.job_since = Some(Instant::now());
                    break Work::Search(run);
                }
                inbox = shared
                    .wake
                    .wait(inbox)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let answer = match work {
            Work::Edit(work) => {
                let (answer, next) = edit_answer(work);
                post(Reply { epoch, answer });
                if next.is_some() {
                    return next;
                }
                continue;
            }
            Work::Tile(request) => {
                let raster = renderer.render(request.page, request.scale, request.region, &limits);
                shared.lock().busy = None;
                Answer::Tile { request, raster }
            }
            Work::Job(job) => {
                let answer = match job {
                    Job::Text(page) => Answer::Text {
                        page,
                        text: document.page_text(page),
                    },
                    Job::Links(page) => Answer::Links {
                        page,
                        links: document.links(page),
                    },
                    Job::Outline => Answer::Outline(document.outline()),
                };
                shared.lock().job_since = None;
                answer
            }
            Work::Search(mut run) => {
                let (hits, done) = search_slice(document, &mut run);
                let mut inbox = shared.lock();
                inbox.job_since = None;
                if inbox.search.as_ref().is_some_and(|s| s.id == run.id) {
                    inbox.search = (!done).then(|| run.clone());
                }
                drop(inbox);
                if hits.is_empty() && !done {
                    continue;
                }
                Answer::Hits {
                    id: run.id,
                    hits,
                    done,
                }
            }
        };
        post(Reply { epoch, answer });
    }
}

/// The view copy of `path` (with `edits`) opened for drawing, and its bytes.
fn reopen(
    path: &std::path::Path,
    edits: Option<&EditSet>,
) -> Result<(Document, Arc<[u8]>), String> {
    let bytes: Arc<[u8]> = view_copy(path, edits)
        .map_err(|error| error.message_es())?
        .into();
    // An edited copy is never encrypted: edit mode refuses those.
    let document = Document::open(bytes.clone(), "").map_err(|error| error.to_string())?;
    Ok((document, bytes))
}

/// Does `work`: its answer, and the document to draw from then on when it
/// changed. The bench (a document without a worker) calls it in place.
pub fn edit_answer(work: EditWork) -> (Answer, Option<Document>) {
    match work {
        EditWork::Begin { session, path } => {
            let result = Stamp::of(&path)
                .map_err(|error| calcita_core::annot::AnnotError::Io(error).message_es())
                .and_then(|stamp| {
                    Base::read(&path)
                        .map(|base| (base, stamp))
                        .map_err(|error| error.message_es())
                });
            (Answer::Began { session, result }, None)
        }
        EditWork::Render {
            revision,
            path,
            edits,
        } => match reopen(&path, edits.as_ref()) {
            Ok((document, bytes)) => (
                Answer::Revised {
                    revision,
                    result: Ok(bytes),
                },
                Some(document),
            ),
            Err(why) => (
                Answer::Revised {
                    revision,
                    result: Err(why),
                },
                None,
            ),
        },
        EditWork::Save {
            path,
            stamp,
            edits,
            choice,
            bin,
        } => match save::save(&path, stamp, &edits, choice, bin.as_ref()) {
            Ok(saved) => match reopen(&saved.written, None) {
                Ok((document, bytes)) => (
                    Answer::Saved {
                        result: Ok(saved),
                        bytes: Some(bytes),
                    },
                    Some(document),
                ),
                Err(_) => (
                    Answer::Saved {
                        result: Ok(saved),
                        bytes: None,
                    },
                    None,
                ),
            },
            Err(error) => (
                Answer::Saved {
                    result: Err(error),
                    bytes: None,
                },
                None,
            ),
        },
    }
}

/// Searches pages from `run.next` until the slice is spent or the last page
/// is done; whether it is.
fn search_slice(document: &Document, run: &mut SearchRun) -> (Vec<Hit>, bool) {
    let until = Instant::now() + SLICE;
    let mut hits = Vec::new();
    while run.next < document.page_count() {
        let page = run.next;
        let text = document.page_text(page);
        hits.extend(text.find(&run.query).into_iter().map(|range| Hit {
            page,
            rects: text.rects(range),
        }));
        run.next += 1;
        if Instant::now() >= until {
            break;
        }
    }
    (hits, run.next >= document.page_count())
}
