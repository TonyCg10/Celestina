//! The message the window's loop receives from outside its own events: second
//! launches, scan answers, watch changes and every worker's report.

use std::path::PathBuf;

use siderita_core::ScanResult;

use crate::folder::TabId;

/// What reaches the loop from outside the window's own events.
pub enum Message {
    /// A process the bus started has nothing to serve: leave.
    Quit,
    /// A second launch with no paths: raise the window.
    Activate,
    /// A second launch (or the first) with paths to open.
    Open(Vec<PathBuf>),
    /// The loop runs: read the marks and settings, open the first folders.
    Start,
    /// A tab's scan answered.
    Scanned(TabId, Box<ScanResult>),
    /// The double-click time after a click on the only selected entry passed
    /// (the serial the click was given): rename it unless an event came since.
    RenameDue(u64),
    /// A tab's loading-notice delay passed.
    Reading(TabId),
    /// A watched folder changed; `None` when the watch lost events.
    Changed(Option<PathBuf>),
    /// The local UTC offset, read off the loop.
    UtcOffset(i64),
    /// A program a menu started could not run; the text is for the person.
    LaunchFailed(String),
    /// The applications «Abrir con…» offers for a file, read off the loop.
    Choices(PathBuf, Option<crate::apps::Choices>),
    /// The properties of the entry a dialog shows, read off the loop.
    Properties(Box<crate::dialogs::properties::Properties>),
    /// The embedded editor's worker finished a job.
    Editor(grafita_core::Completion),
    /// The hand-off of a folder to Hematita failed.
    HematitaFailed,
    /// A file operation reported (`ops`).
    Op(Box<crate::ops::OpEvent>),
    /// UDisks2's volumes, listed again.
    Volumes(Result<Vec<crate::volumes::Volume>, String>),
    /// Magnetita's phones, listed again.
    Phones(Vec<crate::devices::Device>),
    /// A thumbnail decoded or a poster was made: draw the next frame.
    PicturesReady,
    /// The poster pass made posters or covers: the unreadable ones are asked again.
    PostersMade,
    /// The quick look's player session reported.
    Player(crate::quicklook::media::PlayerEvent<fluorita_engine::Client>),
    /// `FileManager1` asked to show `folders`, selecting `select` in them.
    Show {
        folders: Vec<PathBuf>,
        select: Vec<PathBuf>,
    },
    /// The portal asked for a file chooser window.
    Pick(Box<crate::pick::Request>),
    /// The portal withdrew the request with this token (`Request.Close`).
    PickWithdrawn(String),
    /// The Trash or Recientes a picker asked for was read (token, generation).
    PickListed(
        String,
        u64,
        Result<Vec<siderita_model::entry::Entry>, String>,
    ),
    /// A picker's recursive search ended (token, generation).
    PickSearched(String, u64, Box<siderita_model::search::SearchOutcome>),
    /// A folder a picker watches changed; `None` when the watch lost events.
    PickChanged(Option<PathBuf>),
    /// The portal asked for an app chooser window.
    Choose(Box<crate::chooser::ChooseRequest>),
    /// The choices of the chooser with this token changed (`UpdateChoices`).
    ChooseUpdate { token: String, choices: Vec<String> },
    /// A worker read the rows of a chooser.
    ChooserLoaded(Box<crate::chooser::Loaded>),
    /// A chooser window is to close: its answer was sent from a frame.
    ChooserFlush,
    /// The portal withdrew the chooser with this token (`Request.Close`).
    ChooseClose { token: String },
}
