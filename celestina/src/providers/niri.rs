//! The compositor: niri's event stream reduced to a [`NiriModel`], and the
//! focus requests the Island sends back.
//!
//! Started from the spike's `isla-spike/src/niri.rs` (outside this
//! repository) and extended: the model carries windows, outputs and each
//! workspace's column count, text from the compositor is bounded, bursts are
//! coalesced, the worker stops on the shell's shutdown flag, reconnection is
//! logged once per state change, and requests go through a bounded queue to a
//! second worker (design §5.6).
//!
//! Two workers, both started by [`spawn`]:
//!
//! - **stream** — opens `$NIRI_SOCKET`, sends `EventStream` and reads lines.
//!   Each line is parsed on its own ([`parse_event`]) rather than through
//!   `niri_ipc::socket::Socket::read_events`, because the author's patched
//!   niri emits events newer than niri-ipc 26.4.0 (`MinimizedWindowsChanged`,
//!   the interactive move events, the shelf event, the binding mode event). A
//!   variant unknown to niri-ipc is first tried as a move event
//!   ([`parse_move_event`]), then as the shelf event ([`parse_shelf_event`]),
//!   then as the binding mode event ([`parse_mode_event`]): one that reads is
//!   published at once as [`StreamNews::Move`], [`StreamNews::Shelf`] or
//!   [`StreamNews::Mode`], none coalesced nor logged.
//!   Any other unknown variant, a malformed line of those three included, is logged
//!   once per name and skipped, and the stream continues. The fork's
//!   `is_unresponsive` field of a window, which niri-ipc 26.4.0 drops, is read
//!   from the raw `WindowsChanged` and `WindowOpenedOrChanged` lines
//!   ([`parse_unresponsive`]), as the fork's other fields are, and marked on
//!   the model after [`reduce`]. A line that is
//!   complete JSON but does not decode is logged once per name and skipped
//!   too. Only a closed connection (which is also what a truncated line
//!   means) or a failure to connect ends the session; the worker then
//!   publishes [`MoveEvent::Lost`] if a move was in flight,
//!   [`ShelfEvent::Lost`] if a shelf event was seen, "no mode" if a binding
//!   mode was active and an empty model, so the Island shows its fallback,
//!   and reconnects after one second.
//! - **requests** — takes [`NiriRequest`]s from a queue of [`REQUEST_QUEUE`]
//!   and writes each as one hand-built line over a short-lived socket of its
//!   own, then reads one bounded reply line ([`exchange`]). A typed request is
//!   the line `niri_ipc` would write; the drop-anchor and shelf-area actions
//!   of the author's niri, which niri-ipc 26.4.0 lacks, are written by hand,
//!   and so are Melibea's veil actions (CEL-D-040). A niri that cannot read
//!   one of those three families answers once and is not asked for that
//!   family again ([`ForkActions`]). The answer to `VeilOut` goes back
//!   to the loop as [`Message::VeilAnswered`], within
//!   [`celestina_shell::veil::VEIL_CAP`] whatever niri does. A full queue
//!   refuses at once ([`NiriProvider::request`]), never building a backlog.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use celestina_core::desktop_entry::{self, DesktopEntry, Locale};
use celestina_shell::bounded::{bounded, MAX_TEXT_UNITS};
use celestina_shell::coalesce::Coalescer;
use celestina_shell::melibea::BubbleAnchor;
use celestina_shell::veil::VEIL_CAP;
use celestina_shell::workspace_groups::MAX_NAME_CHARS;
use celestina_shell::workspace_map::MAX_APP_ID_CHARS;
use celestina_wayland::Sender;
use niri_ipc::socket::SOCKET_PATH_ENV;
use niri_ipc::state::{EventStreamState, EventStreamStatePart};
use niri_ipc::{Action, Event, Reply, Request, Response, WorkspaceReferenceArg};

use crate::message::Message;
use crate::providers::niri_mode::parse_mode_event;
use crate::providers::niri_move::{parse_move_event, MoveEvent};
use crate::providers::niri_shelf::{parse_shelf_event, ShelfEvent};
use crate::providers::niri_unresponsive::{mark_unresponsive, parse_unresponsive, FlagUpdate};
use crate::providers::Worker;

/// How many focus requests may wait for the request worker. A person cannot
/// click faster than niri answers; a full queue is a stuck compositor, and
/// the request is refused visibly rather than queued behind it.
pub const REQUEST_QUEUE: usize = 32;
/// How long the stream worker waits before it connects again.
pub const RECONNECT_DELAY: Duration = Duration::from_secs(1);
/// The longest line the stream worker reads. A `WindowsChanged` for a few
/// hundred windows is tens of kilobytes; a line past this is a broken peer.
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;
/// How many workspaces the model carries, after sorting.
pub const MAX_WORKSPACES: usize = 256;
/// How many windows the model carries, after sorting.
pub const MAX_WINDOWS: usize = 1024;
/// How many distinct skipped variant names are remembered for the
/// once-per-name log. Past this, further new names are not logged.
pub const MAX_SKIPPED_NAMES: usize = 64;
/// The longest variant name [`variant_name`] reports.
const MAX_VARIANT_NAME: usize = 64;
/// How often a blocked worker looks at the shutdown flag.
const POLL: Duration = Duration::from_millis(250);

/// One workspace, as the Island shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspace {
    pub id: u64,
    /// Its index on its output, from 1.
    pub idx: u8,
    pub name: Option<String>,
    /// The output it is on now.
    pub output: Option<String>,
    /// Whether it is the active workspace of its output.
    pub is_active: bool,
    /// Whether it is the focused workspace of the session.
    pub is_focused: bool,
    /// How many columns of the scrolling layout hold its tiled windows.
    pub columns: u16,
}

/// One window, as the Island shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window {
    pub id: u64,
    pub title: Option<String>,
    pub app_id: Option<String>,
    pub workspace_id: Option<u64>,
    pub is_focused: bool,
    /// The icon name of the window's `.desktop` entry (see [`AppIcons`]);
    /// `None` out of [`reduce`], which is pure, and for an application
    /// without an entry or icon.
    pub icon: Option<String>,
    /// The tile's size including decorations, in whole logical pixels. Only
    /// the layout numbers the overview draws are kept, so a change that only
    /// scrolls the view (niri's on-screen tile position) publishes nothing.
    pub tile_size: (i32, i32),
    /// The 1-based column of a tiled window in the scrolling layout, as niri
    /// numbers it; `None` for a floating window.
    pub column: Option<u16>,
    /// The 1-based tile index within its column; `None` for a floating window.
    pub row: Option<u16>,
    /// The process id of the window's client as niri reports it; `None` when
    /// niri has none or it is 0 or 1, which no client has.
    pub pid: Option<i32>,
    /// The localized `Name` of the window's `.desktop` entry (see
    /// [`AppIcons`]); `None` out of [`reduce`] and for an application without
    /// an entry.
    pub app_name: Option<String>,
    /// Whether Melibea reports the window's client as not answering its
    /// pings; `false` out of [`reduce`] (see [`mark_unresponsive`]) and on a
    /// stock niri.
    pub is_unresponsive: bool,
}

/// Rounds a compositor pixel value to whole pixels, saturating at the `i32`
/// range, so the model keeps its `Eq` derive.
fn whole_px(value: f64) -> i32 {
    value
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// The compositor's state, reduced to what the shell draws.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NiriModel {
    /// Sorted by output, then index, then id.
    pub workspaces: Vec<Workspace>,
    /// Sorted by workspace, then id.
    pub windows: Vec<Window>,
    /// The outputs that hold a workspace, sorted. niri-ipc's
    /// `EventStreamState` carries no output list of its own, and every
    /// connected output holds at least one workspace.
    pub outputs: Vec<String>,
    /// The active window of the session's focused workspace. It is niri's
    /// layout state, so it stays while a layer surface holds the keyboard and
    /// no window [`Window::is_focused`]: the keyboard goes back to it.
    pub focused_workspace_window: Option<u64>,
}

/// How many application ids [`AppIcons`] remembers. A session has tens of
/// distinct ones; past this the memory is dropped whole and rebuilt as the
/// windows ask again.
pub const MAX_ICON_CACHE: usize = 512;

/// The application id → icon name and name lookup of the Activity page's
/// rows and the unresponsive notice: the `Icon` and the localized `Name` of
/// the `.desktop` entry whose id is the window's `app_id`, found through
/// [`celestina_core::desktop_entry::find`] in the XDG application
/// directories. Each id is read at most once while remembered (a miss too),
/// and the stream worker owns it, so the UI thread only ever reads
/// [`Window::icon`] and [`Window::app_name`]: it never touches the
/// filesystem.
#[derive(Debug)]
pub struct AppIcons {
    dirs: Vec<PathBuf>,
    locale: Option<Locale>,
    cache: HashMap<String, (Option<String>, Option<String>)>,
}

impl AppIcons {
    /// A lookup over the session's XDG application directories, naming
    /// applications in the session's locale.
    #[must_use]
    pub fn new() -> Self {
        Self {
            locale: Locale::from_env(),
            ..Self::with_dirs(desktop_entry::application_search_dirs())
        }
    }

    /// A lookup over `dirs`, most specific first, naming applications by the
    /// entries' unlocalized `Name`.
    #[must_use]
    pub fn with_dirs(dirs: Vec<PathBuf>) -> Self {
        Self {
            dirs,
            locale: None,
            cache: HashMap::new(),
        }
    }

    /// The `Icon=` value for `app_id`, a theme name or an absolute path, or
    /// `None` when no entry names one.
    pub fn icon_name(&mut self, app_id: &str) -> Option<String> {
        self.known(app_id).0
    }

    /// The entry's `Name` for `app_id` in the lookup's locale, or `None` when
    /// no entry names one.
    pub fn app_name(&mut self, app_id: &str) -> Option<String> {
        self.known(app_id).1
    }

    fn known(&mut self, app_id: &str) -> (Option<String>, Option<String>) {
        if let Some(known) = self.cache.get(app_id) {
            return known.clone();
        }
        if self.cache.len() >= MAX_ICON_CACHE {
            self.cache.clear();
        }
        let found = self.lookup(app_id);
        self.cache.insert(app_id.to_owned(), found.clone());
        found
    }

    fn lookup(&self, app_id: &str) -> (Option<String>, Option<String>) {
        let Some(entry) = app_entry(&self.dirs, app_id) else {
            return (None, None);
        };
        let name = self
            .locale
            .as_ref()
            .and_then(|locale| entry.localized_name(locale))
            .unwrap_or(&entry.name);
        let name = (!name.is_empty()).then(|| bounded(name, MAX_TEXT_UNITS));
        ((!entry.icon.is_empty()).then_some(entry.icon), name)
    }

    /// Sets the icon and the name of every window of `model` that has an
    /// `app_id`.
    pub fn fill(&mut self, model: &mut NiriModel) {
        for window in &mut model.windows {
            let (icon, name) = window
                .app_id
                .as_deref()
                .map_or((None, None), |app_id| self.known(app_id));
            window.icon = icon;
            window.app_name = name;
        }
    }
}

/// The desktop entry of an `app_id`: `<app_id>.desktop`, then its lowercase.
pub(crate) fn app_entry(dirs: &[PathBuf], app_id: &str) -> Option<DesktopEntry> {
    desktop_entry::find(dirs, &format!("{app_id}.desktop"))
        .or_else(|| desktop_entry::find(dirs, &format!("{}.desktop", app_id.to_lowercase())))
}

impl Default for AppIcons {
    fn default() -> Self {
        Self::new()
    }
}

/// What the shell may ask the compositor to do.
#[derive(Clone, Debug, PartialEq)]
pub enum NiriRequest {
    FocusWorkspace(u64),
    FocusWindow(u64),
    /// Close one window, as its own close button would (CEL-I-073).
    CloseWindow(u64),
    /// Send a window to a workspace without focusing it (the session
    /// restore, CEL-I-046).
    MoveWindowToWorkspace {
        window_id: u64,
        workspace_id: u64,
    },
    /// Turn every monitor off (DPMS); the idle chain's first step.
    PowerOffMonitors,
    /// Leave niri (`session log-out`), with niri's own confirmation prompt
    /// unless `skip_confirmation`: only after Melibea's veil was handled,
    /// which would hide the prompt, and the session menu's danger card had
    /// asked already (CEL-D-040).
    Quit {
        skip_confirmation: bool,
    },
    /// The author's niri fork: a window dropped in the minimize zone of the
    /// anchor's output travels to this rectangle (output-local logical px).
    SetMinimizeDropAnchor {
        anchor: BubbleAnchor,
    },
    /// The author's niri fork: drops on `output` travel to the configured anchor again.
    ClearMinimizeDropAnchor {
        output: String,
    },
    /// The author's niri fork: the column of the minimize shelf takes this
    /// rectangle of `area`'s output, and only what overlaps it covers it.
    SetMinimizeShelfArea {
        area: BubbleAnchor,
    },
    /// The author's niri fork: `output`'s shelf has no column; its strip
    /// decides again.
    ClearMinimizeShelfArea {
        output: String,
    },
    /// Melibea (U07): fade every output to black and stay black. The answer
    /// is reported as [`Message::VeilAnswered`].
    VeilOut,
    /// Melibea (U07): the shell is ready, or fade the black veil in now.
    VeilIn,
}

impl NiriRequest {
    /// The typed niri action, or `None` for an action of the fork that niri-ipc 26.4.0 lacks.
    #[must_use]
    pub fn action(&self) -> Option<Action> {
        match self {
            Self::FocusWorkspace(id) => Some(Action::FocusWorkspace {
                reference: WorkspaceReferenceArg::Id(*id),
            }),
            Self::FocusWindow(id) => Some(Action::FocusWindow { id: *id }),
            Self::CloseWindow(id) => Some(Action::CloseWindow { id: Some(*id) }),
            Self::MoveWindowToWorkspace {
                window_id,
                workspace_id,
            } => Some(Action::MoveWindowToWorkspace {
                window_id: Some(*window_id),
                reference: WorkspaceReferenceArg::Id(*workspace_id),
                focus: false,
            }),
            Self::PowerOffMonitors => Some(Action::PowerOffMonitors {}),
            Self::Quit { skip_confirmation } => Some(Action::Quit {
                skip_confirmation: *skip_confirmation,
            }),
            Self::SetMinimizeDropAnchor { .. }
            | Self::ClearMinimizeDropAnchor { .. }
            | Self::SetMinimizeShelfArea { .. }
            | Self::ClearMinimizeShelfArea { .. }
            | Self::VeilOut
            | Self::VeilIn => None,
        }
    }

    /// The fork action's name, or `None` for a typed one.
    #[must_use]
    pub fn fork_name(&self) -> Option<&'static str> {
        match self {
            Self::SetMinimizeDropAnchor { .. } => Some("SetMinimizeDropAnchor"),
            Self::ClearMinimizeDropAnchor { .. } => Some("ClearMinimizeDropAnchor"),
            Self::SetMinimizeShelfArea { .. } => Some("SetMinimizeShelfArea"),
            Self::ClearMinimizeShelfArea { .. } => Some("ClearMinimizeShelfArea"),
            Self::VeilOut => Some(VEIL_OUT),
            Self::VeilIn => Some(VEIL_IN),
            _ => None,
        }
    }

    /// The request as the one line niri reads, without the newline.
    ///
    /// The fork's lines are set into fixed text because `serde_json::Value`
    /// sorts keys; the anchor keeps its field order and the output name is
    /// escaped by the encoder.
    ///
    /// # Errors
    ///
    /// The encoder's failure.
    pub fn line(&self) -> serde_json::Result<String> {
        match self {
            Self::SetMinimizeDropAnchor { anchor } => {
                let anchor = serde_json::to_string(anchor)?;
                Ok(format!(
                    r#"{{"Action":{{"SetMinimizeDropAnchor":{{"anchor":{anchor}}}}}}}"#
                ))
            }
            Self::ClearMinimizeDropAnchor { output } => {
                let output = serde_json::to_string(output)?;
                Ok(format!(
                    r#"{{"Action":{{"ClearMinimizeDropAnchor":{{"output":{output}}}}}}}"#
                ))
            }
            Self::SetMinimizeShelfArea { area } => {
                let area = serde_json::to_string(area)?;
                Ok(format!(
                    r#"{{"Action":{{"SetMinimizeShelfArea":{{"area":{area}}}}}}}"#
                ))
            }
            Self::ClearMinimizeShelfArea { output } => {
                let output = serde_json::to_string(output)?;
                Ok(format!(
                    r#"{{"Action":{{"ClearMinimizeShelfArea":{{"output":{output}}}}}}}"#
                ))
            }
            Self::VeilOut => Ok(r#"{"Action":{"VeilOut":{}}}"#.to_owned()),
            Self::VeilIn => Ok(r#"{"Action":{"VeilIn":{}}}"#.to_owned()),
            // The typed ones; `action` is `Some` for each, and a `None` would
            // encode as JSON `null`, which niri refuses.
            typed => serde_json::to_string(&typed.action().map(Request::Action)),
        }
    }
}

/// The fork action names of Melibea's veil.
const VEIL_OUT: &str = "VeilOut";
const VEIL_IN: &str = "VeilIn";

/// What the request worker knows about the fork's actions on this compositor.
///
/// The drop-anchor actions and the veil are two families: a Melibea older
/// than the veil reads the first and not the second, so each family is found
/// absent on its own.
#[derive(Debug, Default)]
pub struct ForkActions {
    /// niri could not read a drop-anchor action: none is sent again.
    absent: bool,
    /// niri could not read a veil action: none is sent again.
    veil_absent: bool,
    /// niri could not read a shelf-area action: none is sent again.
    area_absent: bool,
    /// Names whose other refusal was already reported.
    reported: HashSet<&'static str>,
}

impl ForkActions {
    /// The compositor answered that it cannot read a drop-anchor action: none
    /// is sent again.
    #[must_use]
    pub fn absent(&self) -> bool {
        self.absent
    }

    /// Whether the family of the fork action `name` is known to be absent.
    #[must_use]
    pub fn absent_for(&self, name: &str) -> bool {
        if is_veil(name) {
            self.veil_absent
        } else if is_area(name) {
            self.area_absent
        } else {
            self.absent
        }
    }

    /// Records niri's refusal `message` of the fork action `name`; whether to
    /// log it (the first time its family is found absent, and the first other
    /// refusal of each name).
    pub fn refused(&mut self, name: &'static str, message: &str) -> bool {
        if message.starts_with(UNREADABLE_REQUEST) {
            let flag = if is_veil(name) {
                &mut self.veil_absent
            } else if is_area(name) {
                &mut self.area_absent
            } else {
                &mut self.absent
            };
            !std::mem::replace(flag, true)
        } else {
            self.reported.insert(name)
        }
    }
}

fn is_veil(name: &str) -> bool {
    name == VEIL_OUT || name == VEIL_IN
}

/// A niri with the drop anchors may lack the shelf's area: its own family.
fn is_area(name: &str) -> bool {
    name.ends_with("MinimizeShelfArea")
}

/// What niri's IPC server puts before every request it cannot decode
/// (`src/ipc/server.rs`).
const UNREADABLE_REQUEST: &str = "error parsing request";
/// How long a reply line may be.
const MAX_REPLY_BYTES: u64 = 64 * 1024;

/// The loop's handle on the compositor: the bounded request queue.
#[derive(Debug)]
pub struct NiriProvider {
    pub requests: SyncSender<NiriRequest>,
}

impl NiriProvider {
    /// Queues a request for the request worker.
    ///
    /// # Errors
    ///
    /// [`Message::NiriRequestRefused`] when [`REQUEST_QUEUE`] requests are
    /// already waiting or the worker has stopped; the caller handles it as it
    /// handles any message, by showing the failure.
    pub fn request(&self, request: NiriRequest) -> Result<(), Message> {
        match self.requests.try_send(request) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(refused) | TrySendError::Disconnected(refused)) => {
                Err(Message::NiriRequestRefused(refused))
            }
        }
    }
}

/// Why one line of the event stream did not become an event.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// The line ends before its JSON value does: the peer closed the
    /// connection mid-line. A protocol error that ends the session.
    #[error("the line ends before its JSON value does")]
    Truncated(#[source] serde_json::Error),
    /// The line is not a niri-ipc 26.4.0 event although it is complete: a
    /// known variant whose body changed shape, or not JSON at all. Logged once
    /// per name and skipped.
    #[error("the {} event does not decode", .variant.as_deref().unwrap_or("unnamed"))]
    Invalid {
        variant: Option<String>,
        #[source]
        source: serde_json::Error,
    },
}

impl ParseError {
    /// The line's outer key, when it had one worth logging.
    #[must_use]
    pub fn variant(&self) -> Option<&str> {
        match self {
            Self::Truncated(_) => None,
            Self::Invalid { variant, .. } => variant.as_deref(),
        }
    }
}

/// Parses one line of the event stream.
///
/// `Ok(None)` is an event this niri-ipc does not know (its name is the
/// line's outer key, [`variant_name`], logged once per name by the caller).
///
/// # Errors
///
/// [`ParseError::Truncated`] for a line that ends inside its JSON value, and
/// [`ParseError::Invalid`] for anything else that does not decode.
pub fn parse_event(line: &str) -> Result<Option<Event>, ParseError> {
    match serde_json::from_str(line) {
        Ok(event) => Ok(Some(event)),
        Err(error) if error.is_eof() => Err(ParseError::Truncated(error)),
        Err(error) => {
            let variant = variant_name(line);
            let unknown = error.is_data()
                && variant.as_deref().is_some_and(|name| {
                    error
                        .to_string()
                        .starts_with(&format!("unknown variant `{name}`"))
                });
            if unknown {
                Ok(None)
            } else {
                Err(ParseError::Invalid {
                    variant,
                    source: error,
                })
            }
        }
    }
}

/// The variant a line names: the outer key of `{"Name":…}`, or the string of
/// a unit variant `"Name"`. Only a plain identifier of at most 64 characters
/// counts, so a hostile line cannot put anything else in a log.
#[must_use]
pub fn variant_name(line: &str) -> Option<String> {
    let line = line.trim_start();
    let quoted = match line.strip_prefix('{') {
        Some(object) => object.trim_start(),
        None => line,
    };
    let rest = quoted.strip_prefix('"')?;
    let name = &rest[..rest.find('"')?];
    let plain = !name.is_empty()
        && name.len() <= MAX_VARIANT_NAME
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    plain.then(|| name.to_owned())
}

/// Reduces niri's own event-stream state to the shell's model.
#[must_use]
pub fn reduce(state: &EventStreamState) -> NiriModel {
    let mut columns: HashMap<u64, BTreeSet<usize>> = HashMap::new();
    for window in state.windows.windows.values() {
        if let (Some(workspace), Some((column, _))) =
            (window.workspace_id, window.layout.pos_in_scrolling_layout)
        {
            columns.entry(workspace).or_default().insert(column);
        }
    }

    let mut workspaces: Vec<Workspace> = state
        .workspaces
        .workspaces
        .values()
        .map(|workspace| Workspace {
            id: workspace.id,
            idx: workspace.idx,
            name: workspace
                .name
                .as_deref()
                .map(|name| bounded(name, MAX_NAME_CHARS)),
            output: workspace
                .output
                .as_deref()
                .map(|output| bounded(output, MAX_NAME_CHARS)),
            is_active: workspace.is_active,
            is_focused: workspace.is_focused,
            columns: columns
                .get(&workspace.id)
                .map_or(0, |set| u16::try_from(set.len()).unwrap_or(u16::MAX)),
        })
        .collect();
    workspaces.sort_by(|a, b| {
        a.output
            .cmp(&b.output)
            .then(a.idx.cmp(&b.idx))
            .then(a.id.cmp(&b.id))
    });
    workspaces.truncate(MAX_WORKSPACES);

    let mut windows: Vec<Window> = state
        .windows
        .windows
        .values()
        .map(|window| Window {
            id: window.id,
            title: window
                .title
                .as_deref()
                .map(|title| bounded(title, MAX_TEXT_UNITS)),
            app_id: window
                .app_id
                .as_deref()
                .map(|app_id| bounded(app_id, MAX_APP_ID_CHARS)),
            workspace_id: window.workspace_id,
            is_focused: window.is_focused,
            icon: None,
            tile_size: (
                whole_px(window.layout.tile_size.0),
                whole_px(window.layout.tile_size.1),
            ),
            column: window
                .layout
                .pos_in_scrolling_layout
                .and_then(|(column, _)| u16::try_from(column).ok()),
            row: window
                .layout
                .pos_in_scrolling_layout
                .and_then(|(_, row)| u16::try_from(row).ok()),
            pid: window.pid.filter(|pid| *pid > 1),
            app_name: None,
            is_unresponsive: false,
        })
        .collect();
    windows.sort_by(|a, b| a.workspace_id.cmp(&b.workspace_id).then(a.id.cmp(&b.id)));
    windows.truncate(MAX_WINDOWS);

    let mut outputs: Vec<String> = workspaces
        .iter()
        .filter_map(|workspace| workspace.output.clone())
        .collect();
    outputs.dedup();

    NiriModel {
        workspaces,
        windows,
        outputs,
        focused_workspace_window: state
            .workspaces
            .workspaces
            .values()
            .find(|workspace| workspace.is_focused)
            .and_then(|workspace| workspace.active_window_id),
    }
}

/// Whether a connection failure is worth a log line: the first failure after
/// a success (or at start) is, a retry once a second that fails the same way
/// is not, and the recovery is once more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectionLog {
    failing: bool,
}

impl ConnectionLog {
    #[must_use]
    pub const fn new() -> Self {
        Self { failing: false }
    }

    /// A connection attempt or session failed. Returns whether to log it.
    pub fn failed(&mut self) -> bool {
        !std::mem::replace(&mut self.failing, true)
    }

    /// A session started. Returns whether to log the recovery.
    pub fn connected(&mut self) -> bool {
        std::mem::replace(&mut self.failing, false)
    }
}

/// The names of the variants already logged as skipped, bounded.
#[derive(Debug, Default)]
pub struct SkipLog {
    names: HashSet<String>,
}

impl SkipLog {
    /// Whether `name` is skipped for the first time (and should be logged).
    /// Once [`MAX_SKIPPED_NAMES`] are remembered, a new name is not logged.
    pub fn first(&mut self, name: &str) -> bool {
        if self.names.contains(name) || self.names.len() >= MAX_SKIPPED_NAMES {
            return false;
        }
        self.names.insert(name.to_owned())
    }

    /// How many names are remembered.
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether no name was skipped yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// Why a stream session ended.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("NIRI_SOCKET is not set")]
    NoSocket,
    #[error("cannot connect to niri")]
    Connect(#[source] io::Error),
    #[error("the niri connection failed")]
    Io(#[source] io::Error),
    #[error("niri closed the connection")]
    Closed,
    #[error("a line from niri is longer than the 4 MiB bound")]
    LineTooLong,
    #[error("niri refused the event stream: {0}")]
    Refused(String),
    #[error("niri answered the event stream request with {0}")]
    Unexpected(String),
    #[error("the event stream request could not be encoded")]
    Encode(#[source] serde_json::Error),
    #[error("niri's reply to the event stream request does not decode")]
    Reply(#[source] serde_json::Error),
    #[error("a line from niri is not UTF-8")]
    NotText,
    #[error("a protocol error in the event stream")]
    Protocol(#[source] ParseError),
    /// An event names a workspace, window, cast or keyboard layout the stream
    /// never announced. niri-ipc's reducer would panic on it; the session is
    /// ended instead, and the next one starts from niri's full replay.
    #[error("the {0} event refers to an id the event stream never announced")]
    UnknownId(&'static str),
    /// The session panicked: a backstop for a reducer panic this module does
    /// not yet guard against. The worker survives it and reconnects.
    #[error("the event stream session panicked")]
    Panicked,
}

/// Refuses an event that niri-ipc 26.4.0's `EventStreamState::apply` would
/// `expect` on: one that names a workspace, window or cast the state does not
/// hold, or switches a keyboard layout before any was announced.
///
/// # Errors
///
/// [`SessionError::UnknownId`] naming the event.
pub fn check_applicable(state: &EventStreamState, event: &Event) -> Result<(), SessionError> {
    let workspaces = &state.workspaces.workspaces;
    let windows = &state.windows.windows;
    let unknown = match event {
        Event::WorkspaceActivated { id, .. } => {
            (!workspaces.contains_key(id)).then_some("WorkspaceActivated")
        }
        Event::WorkspaceActiveWindowChanged { workspace_id, .. } => {
            (!workspaces.contains_key(workspace_id)).then_some("WorkspaceActiveWindowChanged")
        }
        Event::WindowClosed { id } => (!windows.contains_key(id)).then_some("WindowClosed"),
        Event::WindowLayoutsChanged { changes } => changes
            .iter()
            .any(|(id, _)| !windows.contains_key(id))
            .then_some("WindowLayoutsChanged"),
        Event::KeyboardLayoutSwitched { .. } => state
            .keyboard_layouts
            .keyboard_layouts
            .is_none()
            .then_some("KeyboardLayoutSwitched"),
        Event::CastStopped { stream_id } => {
            (!state.casts.casts.contains_key(stream_id)).then_some("CastStopped")
        }
        _ => None,
    };
    unknown.map_or(Ok(()), |name| Err(SessionError::UnknownId(name)))
}

/// The name of a cast event about a stream the state never held: one whose
/// `CastStartedOrChanged` did not decode (a cast kind newer than niri-ipc
/// 26.4.0) and was skipped. The shell reads nothing of casts, so the event is
/// skipped rather than refused by [`check_applicable`].
fn cast_never_read(state: &EventStreamState, event: &Event) -> Option<&'static str> {
    match event {
        Event::CastStopped { stream_id } if !state.casts.casts.contains_key(stream_id) => {
            Some("CastStopped")
        }
        _ => None,
    }
}

/// What one bounded read produced.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LineRead {
    /// `line` holds one whole line, newline included.
    Line,
    /// The read timed out; whatever arrived is kept in `line` for the next
    /// read to complete.
    Pending,
    /// The peer closed the connection; `line` holds any partial line.
    Closed,
}

/// Reads at most up to the next newline into `line`, never letting it grow
/// past [`MAX_LINE_BYTES`] + 1 bytes. A timeout keeps the partial line.
pub(super) fn read_line_bounded(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
) -> Result<LineRead, SessionError> {
    let room = (MAX_LINE_BYTES + 1).saturating_sub(line.len());
    let room = u64::try_from(room).unwrap_or(u64::MAX);
    match reader.by_ref().take(room).read_until(b'\n', line) {
        Ok(_) if line.ends_with(b"\n") => Ok(LineRead::Line),
        Ok(_) if line.len() > MAX_LINE_BYTES => Err(SessionError::LineTooLong),
        Ok(_) => Ok(LineRead::Closed),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Ok(LineRead::Pending)
        }
        Err(error) => Err(SessionError::Io(error)),
    }
}

/// Starts the stream worker and the request worker.
///
/// The stream worker publishes [`Message::Niri`], [`Message::NiriMove`],
/// [`Message::NiriShelf`] and [`Message::NiriMode`] through `sender`; the returned [`NiriProvider`] queues requests for the
/// request worker. When `shutdown` is raised the stream worker stops within a
/// quarter second and the request worker once its current request (if any)
/// has returned; the stream worker also stops when the loop stops receiving,
/// and the request worker when the provider is dropped.
///
/// # Errors
///
/// The failure to start either thread.
pub fn spawn(
    sender: Sender<Message>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(NiriProvider, Worker, Worker)> {
    let stream_shutdown = Arc::clone(shutdown);
    let path = std::env::var_os(SOCKET_PATH_ENV).map(PathBuf::from);
    let request_path = path.clone();
    let answers = sender.clone();
    let stream = Worker::spawn("niri-stream", shutdown, move || {
        let mut publish = |news: StreamNews| {
            let message = match news {
                StreamNews::Model(model) => Message::Niri(model),
                StreamNews::Move(event) => Message::NiriMove(event),
                StreamNews::Shelf(event) => Message::NiriShelf(event),
                StreamNews::Mode(mode) => Message::NiriMode(mode),
            };
            sender.send(message).is_ok()
        };
        stream_worker(path.as_deref(), &mut publish, &stream_shutdown);
    })?;
    let (requests, queue) = mpsc::sync_channel(REQUEST_QUEUE);
    let request_shutdown = Arc::clone(shutdown);
    let request = Worker::spawn("niri-requests", shutdown, move || {
        let answer = |handled| {
            if answers.send(Message::VeilAnswered(handled)).is_err() {
                tracing::debug!("niri: the loop is gone; the veil's answer is dropped");
            }
        };
        request_worker(request_path.as_deref(), &queue, &request_shutdown, &answer);
    })?;
    Ok((NiriProvider { requests }, stream, request))
}

/// What the stream worker hands its sink: the reduced state, coalesced, or
/// one interactive move event, shelf event or binding mode of the author's
/// niri, at once.
#[derive(Clone, Debug, PartialEq)]
pub enum StreamNews {
    Model(NiriModel),
    Move(MoveEvent),
    Shelf(ShelfEvent),
    /// The active binding mode; `None` when there is none.
    Mode(Option<String>),
}

/// What a session had in flight when it ended.
#[derive(Debug, Default)]
struct InFlight {
    /// A move started and has not ended.
    moving: bool,
    /// A shelf event was published.
    shelf: bool,
    /// The last binding mode published was one, not "none".
    mode: bool,
}

/// Why a session ended without an error.
#[derive(Debug)]
enum Ended {
    Shutdown,
    RuntimeGone,
}

/// Runs sessions against the socket at `path` until shutdown or until the
/// loop is gone, withdrawing the model whenever a session that published one
/// ends (after [`MoveEvent::Lost`] when it ended mid-move, [`ShelfEvent::Lost`]
/// when it had published a shelf event and "no mode" when it ended during a
/// binding mode), and reconnecting after [`RECONNECT_DELAY`].
///
/// A panic inside a session (a reducer `expect` not caught by
/// [`check_applicable`]) is caught here and handled as a failed session, so
/// the thread never dies with a stale model on screen.
fn stream_worker(
    path: Option<&Path>,
    publish: &mut dyn FnMut(StreamNews) -> bool,
    shutdown: &AtomicBool,
) {
    let mut log = ConnectionLog::new();
    let mut skipped = SkipLog::default();
    while !shutdown.load(Ordering::Acquire) {
        let mut published = false;
        let mut in_flight = InFlight::default();
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
            session(
                path,
                &mut *publish,
                shutdown,
                &mut log,
                &mut skipped,
                &mut published,
                &mut in_flight,
            )
        }))
        .unwrap_or(Err(SessionError::Panicked));
        match outcome {
            Ok(Ended::Shutdown | Ended::RuntimeGone) => return,
            Err(error) => {
                if log.failed() {
                    tracing::warn!(
                        "niri: {}; reconnecting every {} s",
                        report(&error),
                        RECONNECT_DELAY.as_secs()
                    );
                }
            }
        }
        // A move in flight cannot end on a stream that is gone, and the last
        // model is no longer the compositor's state.
        if in_flight.moving && !publish(StreamNews::Move(MoveEvent::Lost)) {
            return;
        }
        if in_flight.shelf && !publish(StreamNews::Shelf(ShelfEvent::Lost)) {
            return;
        }
        if in_flight.mode && !publish(StreamNews::Mode(None)) {
            return;
        }
        if published && !publish(StreamNews::Model(NiriModel::default())) {
            return;
        }
        if !sleep_unless_shutdown(RECONNECT_DELAY, shutdown) {
            return;
        }
    }
}

/// An error with its sources, on one line.
fn report(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// Sleeps `total` in [`POLL`] slices; `false` when shutdown was raised.
fn sleep_unless_shutdown(total: Duration, shutdown: &AtomicBool) -> bool {
    let deadline = Instant::now() + total;
    loop {
        if shutdown.load(Ordering::Acquire) {
            return false;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(POLL));
    }
}

/// Milliseconds since `start`, for the coalescer.
fn millis_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// One connection to the socket at `path`, from the handshake until it ends.
///
/// Every changed model, move event, shelf event and binding mode goes to
/// `publish`, which answers `false` once the loop is gone; `published` records
/// whether a model went out and `in_flight` what else is owed (a move not
/// ended, a shelf event seen, a binding mode not left), so the caller can
/// withdraw all when the connection is lost.
fn session(
    path: Option<&Path>,
    publish: &mut dyn FnMut(StreamNews) -> bool,
    shutdown: &AtomicBool,
    log: &mut ConnectionLog,
    skipped: &mut SkipLog,
    published: &mut bool,
    in_flight: &mut InFlight,
) -> Result<Ended, SessionError> {
    let path = path.ok_or(SessionError::NoSocket)?;
    let stream = UnixStream::connect(path).map_err(SessionError::Connect)?;
    stream
        .set_write_timeout(Some(RECONNECT_DELAY))
        .map_err(SessionError::Io)?;
    let mut reader = BufReader::new(stream);

    let mut request = serde_json::to_vec(&Request::EventStream).map_err(SessionError::Encode)?;
    request.push(b'\n');
    reader
        .get_mut()
        .write_all(&request)
        .map_err(SessionError::Io)?;

    let mut line = Vec::new();
    if !next_line(&mut reader, &mut line, shutdown, None)? {
        return Ok(Ended::Shutdown);
    }
    let reply: Reply = serde_json::from_slice(&line).map_err(SessionError::Reply)?;
    match reply {
        Ok(Response::Handled) => {}
        Ok(other) => return Err(SessionError::Unexpected(format!("{other:?}"))),
        Err(message) => return Err(SessionError::Refused(bounded(&message, MAX_TEXT_UNITS))),
    }
    if log.connected() {
        tracing::info!("niri: connected again");
    }

    let start = Instant::now();
    let mut coalescer = Coalescer::default();
    let mut state = EventStreamState::default();
    let mut dirty = false;
    // niri opens the stream with `WorkspacesChanged` and then
    // `WindowsChanged` (always, even with no windows). A model published
    // between the two would show the workspaces with no windows, and a
    // consumer that reads the first model as the session's state (the session
    // restore) would take every open window for missing. So no model goes
    // out on this connection until the window list has arrived.
    let mut windows_known = false;
    let mut last: Option<NiriModel> = None;
    let mut icons = AppIcons::new();
    let mut unresponsive: HashSet<u64> = HashSet::new();
    loop {
        let owed = dirty && windows_known;
        if owed && coalescer.due(millis_since(start)) {
            let model = published_model(&state, &mut icons, &mut unresponsive);
            if last.as_ref() != Some(&model) {
                if !publish(StreamNews::Model(model.clone())) {
                    return Ok(Ended::RuntimeGone);
                }
                *published = true;
                last = Some(model);
            }
            coalescer.emitted(millis_since(start));
            dirty = false;
        }

        // While a model is owed, wake when it falls due; otherwise only to
        // look at the shutdown flag.
        let wait = if owed {
            coalescer
                .wait_ms(millis_since(start))
                .map_or(POLL, |ms| Duration::from_millis(ms.max(1)).min(POLL))
        } else {
            POLL
        };
        line.clear();
        if !next_line(&mut reader, &mut line, shutdown, Some(wait))? {
            return Ok(Ended::Shutdown);
        }
        if line.is_empty() {
            // The wait for a due model elapsed with nothing new.
            continue;
        }

        let text = std::str::from_utf8(&line).map_err(|_| SessionError::NotText)?;
        match parse_event(text) {
            Ok(Some(event)) => {
                if let Some(name) = cast_never_read(&state, &event) {
                    // Its start was a cast kind niri-ipc 26.4.0 cannot read
                    // (the fork's `ExtImageCopyCapture`), skipped above; its
                    // stop is skipped too, not a reason to reconnect.
                    if skipped.first(name) {
                        tracing::info!("niri: skipping the {name} of a cast that never decoded");
                    }
                    continue;
                }
                check_applicable(&state, &event)?;
                let window_list = matches!(event, Event::WindowsChanged { .. });
                match parse_unresponsive(text) {
                    Some(FlagUpdate::All(ids)) => unresponsive = ids.into_iter().collect(),
                    Some(FlagUpdate::One {
                        id,
                        unresponsive: hung,
                    }) => {
                        if hung {
                            unresponsive.insert(id);
                        } else {
                            unresponsive.remove(&id);
                        }
                    }
                    None => {}
                }
                if state.apply(event).is_none() {
                    windows_known |= window_list;
                    dirty = true;
                    coalescer.mark();
                }
            }
            Ok(None) => {
                if let Some(event) = parse_move_event(text) {
                    in_flight.moving = !matches!(event, MoveEvent::Ended { .. });
                    if !publish(StreamNews::Move(event)) {
                        return Ok(Ended::RuntimeGone);
                    }
                } else if let Some(event) = parse_shelf_event(text) {
                    in_flight.shelf = true;
                    if !publish(StreamNews::Shelf(event)) {
                        return Ok(Ended::RuntimeGone);
                    }
                } else if let Some(mode) = parse_mode_event(text) {
                    in_flight.mode = mode.is_some();
                    if !publish(StreamNews::Mode(mode)) {
                        return Ok(Ended::RuntimeGone);
                    }
                } else if let Some(name) = variant_name(text) {
                    if skipped.first(&name) {
                        tracing::info!(
                            "niri: skipping the {name} event, unknown to niri-ipc 26.4.0"
                        );
                    }
                }
            }
            Err(error @ ParseError::Truncated(_)) => return Err(SessionError::Protocol(error)),
            Err(error) => {
                let name = error.variant().unwrap_or("unnamed").to_owned();
                if skipped.first(&name) {
                    tracing::warn!(
                        "niri: skipping a line: {}",
                        bounded(&report(&error), MAX_TEXT_UNITS)
                    );
                }
            }
        }
    }
}

/// The model the stream state publishes: reduced, with each window's icon
/// and name, and flagged as Melibea last said. `unresponsive` keeps only the
/// ids of windows still in `state`, so a closed window's flag does not
/// outlive it.
fn published_model(
    state: &EventStreamState,
    icons: &mut AppIcons,
    unresponsive: &mut HashSet<u64>,
) -> NiriModel {
    let mut model = reduce(state);
    icons.fill(&mut model);
    unresponsive.retain(|id| state.windows.windows.contains_key(id));
    mark_unresponsive(&mut model, unresponsive);
    model
}

/// Appends one whole line to `line`, reading in [`POLL`] slices so the
/// shutdown flag is seen at least that often.
///
/// Returns `Ok(false)` when shutdown was raised and `Ok(true)` when `line`
/// holds a whole line. With `wait`, it also returns `Ok(true)` with `line`
/// still empty once `wait` has passed and nothing has arrived; once part of a
/// line has arrived it waits for the rest, so a line is never split.
fn next_line(
    reader: &mut BufReader<UnixStream>,
    line: &mut Vec<u8>,
    shutdown: &AtomicBool,
    wait: Option<Duration>,
) -> Result<bool, SessionError> {
    let deadline = wait.map(|wait| Instant::now() + wait);
    loop {
        if shutdown.load(Ordering::Acquire) {
            return Ok(false);
        }
        // Once part of a line has arrived the deadline no longer applies (a
        // line is never split), so the read waits a whole slice for the rest.
        let timeout = match deadline {
            Some(deadline) if line.is_empty() => deadline
                .saturating_duration_since(Instant::now())
                .clamp(Duration::from_millis(1), POLL),
            _ => POLL,
        };
        reader
            .get_ref()
            .set_read_timeout(Some(timeout))
            .map_err(SessionError::Io)?;
        match read_line_bounded(reader, line)? {
            LineRead::Line => return Ok(true),
            LineRead::Closed if line.is_empty() => return Err(SessionError::Closed),
            LineRead::Closed => {
                // A line cut off by the end of the stream: report it as the
                // protocol error it is when it does not parse.
                let text = String::from_utf8_lossy(line);
                return match parse_event(&text) {
                    Err(error @ ParseError::Truncated(_)) => Err(SessionError::Protocol(error)),
                    _ => Err(SessionError::Closed),
                };
            }
            LineRead::Pending => {
                if deadline.is_some_and(|deadline| Instant::now() >= deadline) && line.is_empty() {
                    return Ok(true);
                }
            }
        }
    }
}

/// Sends each queued request; the answer to a `VeilOut` goes to `answer`.
fn request_worker(
    path: Option<&Path>,
    queue: &Receiver<NiriRequest>,
    shutdown: &AtomicBool,
    answer: &dyn Fn(bool),
) {
    let mut fork = ForkActions::default();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        match queue.recv_timeout(POLL) {
            Ok(request) => {
                let handled = perform(path, &request, &mut fork);
                if request == NiriRequest::VeilOut {
                    answer(handled);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Writes `line` to the socket at `path` and reads niri's one-line reply, as
/// `niri_ipc::socket::Socket::send` does. No time-outs unless `limit` gives
/// one, as niri-ipc has none; the reply is hostile input, read at most
/// [`MAX_REPLY_BYTES`].
fn exchange(path: &Path, line: &str, limit: Option<Duration>) -> io::Result<Reply> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(limit)?;
    stream.set_write_timeout(limit)?;
    stream.write_all(line.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut reply = Vec::new();
    BufReader::new(stream)
        .take(MAX_REPLY_BYTES)
        .read_until(b'\n', &mut reply)?;
    if reply.last() != Some(&b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the reply is not one whole line within the bound",
        ));
    }
    serde_json::from_slice(&reply).map_err(io::Error::from)
}

/// Sends one request once over a socket of its own and logs what came back;
/// whether niri handled it. A veil action waits at most [`VEIL_CAP`] for the
/// answer, so a silent niri never holds the worker past the shell's own bound.
fn perform(path: Option<&Path>, request: &NiriRequest, fork: &mut ForkActions) -> bool {
    let fork_name = request.fork_name();
    if fork_name.is_some_and(|name| fork.absent_for(name)) {
        return false;
    }
    let limit = fork_name.filter(|name| is_veil(name)).map(|_| VEIL_CAP);
    let reply = path
        .ok_or_else(|| {
            // The words niri-ipc's own `Socket::connect` has for it.
            io::Error::new(
                io::ErrorKind::NotFound,
                "NIRI_SOCKET is not set, are you running this within niri?",
            )
        })
        .and_then(|path| {
            let line = request.line().map_err(io::Error::from)?;
            exchange(path, &line, limit)
        });
    let handled = matches!(reply, Ok(Ok(Response::Handled)));
    match (reply, fork_name) {
        (Ok(Ok(Response::Handled)), _) => {}
        (Ok(Ok(other)), None) => tracing::warn!("niri: {request:?} answered with {other:?}"),
        (Ok(Ok(_)), Some(name)) => tracing::debug!("niri: {name} answered with another reply"),
        (Ok(Err(message)), None) => tracing::warn!(
            "niri: {request:?} refused: {}",
            bounded(&message, MAX_TEXT_UNITS)
        ),
        (Ok(Err(message)), Some(name)) => {
            if fork.refused(name, &message) {
                tracing::debug!(
                    "niri: {name} refused: {}",
                    bounded(&message, MAX_TEXT_UNITS)
                );
            }
        }
        (Err(error), None) => tracing::warn!("niri: {request:?} not sent: {error}"),
        (Err(error), Some(name)) => tracing::debug!("niri: {name} not sent: {error}"),
    }
    handled
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::sync::mpsc::sync_channel;

    fn ws(
        id: u64,
        idx: u8,
        name: Option<&str>,
        out: &str,
        active: bool,
        focused: bool,
    ) -> niri_ipc::Workspace {
        niri_ipc::Workspace {
            id,
            idx,
            name: name.map(str::to_owned),
            output: Some(out.to_owned()),
            is_urgent: false,
            is_active: active,
            is_focused: focused,
            active_window_id: None,
        }
    }

    fn window(
        id: u64,
        title: &str,
        workspace_id: Option<u64>,
        focused: bool,
        column: Option<usize>,
    ) -> niri_ipc::Window {
        niri_ipc::Window {
            id,
            title: Some(title.to_owned()),
            app_id: Some(format!("app.{id}")),
            pid: None,
            workspace_id,
            is_focused: focused,
            is_floating: column.is_none(),
            is_urgent: false,
            layout: niri_ipc::WindowLayout {
                pos_in_scrolling_layout: column.map(|column| (column, 1)),
                tile_size: (800.0, 600.0),
                window_size: (800, 600),
                tile_pos_in_workspace_view: None,
                window_offset_in_tile: (0.0, 0.0),
            },
            focus_timestamp: None,
        }
    }

    fn state() -> EventStreamState {
        let mut s = EventStreamState::default();
        s.apply(Event::WorkspacesChanged {
            workspaces: vec![
                ws(30, 2, None, "HDMI-A-1", false, false),
                ws(12, 2, Some("web"), "DP-1", false, false),
                ws(11, 1, None, "DP-1", true, true),
                ws(31, 1, None, "HDMI-A-1", true, false),
            ],
        });
        s
    }

    #[test]
    fn reduce_sorts_by_output_then_index_and_keeps_flags_and_names() {
        let m = reduce(&state());
        let order: Vec<u64> = m.workspaces.iter().map(|w| w.id).collect();
        assert_eq!(order, vec![11, 12, 31, 30]);
        assert_eq!(m.workspaces[0].output.as_deref(), Some("DP-1"));
        assert!(m.workspaces[0].is_active && m.workspaces[0].is_focused);
        assert_eq!(m.workspaces[1].name.as_deref(), Some("web"));
        assert!(m.workspaces[2].is_active && !m.workspaces[2].is_focused);
        assert!(m.windows.is_empty());
        assert_eq!(m.outputs, ["DP-1", "HDMI-A-1"]);
    }

    #[test]
    fn unknown_events_are_skipped_not_fatal() {
        assert!(parse_event(r#"{"MinimizedWindowsChanged":{"ids":[]}}"#)
            .unwrap()
            .is_none());
        assert!(
            parse_event(r#"{"WorkspaceActivated":{"id":1,"focused":true}}"#)
                .unwrap()
                .is_some()
        );
        assert!(parse_event(r#"{"WorkspaceActivated":{"id":"x"}}"#).is_err());
        assert!(parse_event("not json").is_err());
    }

    #[test]
    fn workspace_activated_moves_the_active_flag_on_its_output_only() {
        let mut s = state();
        s.apply(Event::WorkspaceActivated {
            id: 12,
            focused: true,
        });
        let m = reduce(&s);
        let flags: Vec<(u64, bool, bool)> = m
            .workspaces
            .iter()
            .map(|w| (w.id, w.is_active, w.is_focused))
            .collect();
        assert_eq!(
            flags,
            vec![
                (11, false, false),
                (12, true, true),
                (31, true, false),
                (30, false, false)
            ]
        );
    }

    #[test]
    fn reduce_lists_windows_with_their_workspace_and_focus() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![
                window(7, "editor", Some(11), true, Some(2)),
                window(5, "terminal", Some(11), false, Some(1)),
                window(9, "player", Some(31), false, None),
                window(8, "browser", Some(11), false, Some(2)),
            ],
        });

        let m = reduce(&s);

        let windows: Vec<(u64, Option<u64>, bool)> = m
            .windows
            .iter()
            .map(|w| (w.id, w.workspace_id, w.is_focused))
            .collect();
        assert_eq!(
            windows,
            vec![
                (5, Some(11), false),
                (7, Some(11), true),
                (8, Some(11), false),
                (9, Some(31), false)
            ]
        );
        assert_eq!(m.windows[1].title.as_deref(), Some("editor"));
        assert_eq!(m.windows[1].app_id.as_deref(), Some("app.7"));
        // Two columns hold the three tiled windows of workspace 11; the
        // floating window on 31 holds none.
        let columns: Vec<(u64, u16)> = m.workspaces.iter().map(|w| (w.id, w.columns)).collect();
        assert_eq!(columns, vec![(11, 2), (12, 0), (31, 0), (30, 0)]);
    }

    /// Applies `event` as a session does: only if the state can take it.
    fn feed(s: &mut EventStreamState, event: Event) {
        check_applicable(s, &event).unwrap();
        assert!(s.apply(event).is_none());
    }

    #[test]
    fn the_focused_workspaces_active_window_outlives_the_keyboard_focus() {
        let mut s = state();
        feed(
            &mut s,
            Event::WindowsChanged {
                windows: vec![
                    window(7, "editor", Some(11), true, Some(1)),
                    window(5, "terminal", Some(11), false, Some(2)),
                    window(9, "player", Some(31), false, Some(1)),
                ],
            },
        );
        for (workspace_id, id) in [(11, 7), (31, 9)] {
            feed(
                &mut s,
                Event::WorkspaceActiveWindowChanged {
                    workspace_id,
                    active_window_id: Some(id),
                },
            );
        }
        assert_eq!(reduce(&s).focused_workspace_window, Some(7));

        // A layer surface takes the keyboard.
        feed(&mut s, Event::WindowFocusChanged { id: None });
        let m = reduce(&s);
        assert!(m.windows.iter().all(|w| !w.is_focused));
        assert_eq!(m.focused_workspace_window, Some(7));

        // The focus moves to the other output, then to an empty workspace.
        for (id, expected) in [(31, Some(9)), (12, None)] {
            feed(&mut s, Event::WorkspaceActivated { id, focused: true });
            assert_eq!(reduce(&s).focused_workspace_window, expected, "{id}");
        }
    }

    #[test]
    fn reduce_bounds_text_from_the_compositor() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![window(1, &"t".repeat(10_000), Some(11), false, Some(1))],
        });

        let m = reduce(&s);

        assert_eq!(
            m.windows[0].title.as_deref().map(str::len),
            Some(celestina_shell::bounded::MAX_TEXT_UNITS)
        );
    }

    #[test]
    fn a_truncated_line_is_a_protocol_error_not_a_skip() {
        let half = r#"{"WorkspaceActivated":{"id":1,"#;

        assert!(matches!(parse_event(half), Err(ParseError::Truncated(_))));
    }

    #[test]
    fn unknown_variant_name_is_taken_from_the_outer_key() {
        assert_eq!(
            variant_name(r#"{"MinimizedWindowsChanged":{"ids":[1,2]}}"#).as_deref(),
            Some("MinimizedWindowsChanged")
        );
        assert_eq!(
            variant_name(" { \"WorkspaceActivated\" :{}}").as_deref(),
            Some("WorkspaceActivated")
        );
        // A unit variant is a bare string.
        assert_eq!(variant_name(r#""Ping""#).as_deref(), Some("Ping"));
        // Nothing that is not a plain identifier is ever a name to log.
        assert_eq!(variant_name("not json"), None);
        assert_eq!(variant_name(r#"{"bad\"name":1}"#), None);
        assert_eq!(
            variant_name(&format!(r#"{{"{}":1}}"#, "N".repeat(500))),
            None
        );
        // A known variant whose body does not decode keeps its name for the
        // log line that reports it.
        match parse_event(r#"{"WorkspaceActivated":{"id":"x"}}"#) {
            Err(error) => assert_eq!(error.variant(), Some("WorkspaceActivated")),
            Ok(event) => panic!("decoded {event:?}"),
        }
    }

    #[test]
    fn request_queue_refuses_the_33rd_pending_request() {
        let (requests, _worker_side) = sync_channel(REQUEST_QUEUE);
        let provider = NiriProvider { requests };

        for id in 0..32 {
            assert_eq!(provider.request(NiriRequest::FocusWorkspace(id)), Ok(()));
        }
        assert_eq!(
            provider.request(NiriRequest::FocusWindow(33)),
            Err(Message::NiriRequestRefused(NiriRequest::FocusWindow(33)))
        );
    }

    #[test]
    fn a_stopped_request_worker_refuses_too() {
        let (requests, worker_side) = sync_channel(REQUEST_QUEUE);
        drop(worker_side);
        let provider = NiriProvider { requests };

        assert_eq!(
            provider.request(NiriRequest::FocusWorkspace(1)),
            Err(Message::NiriRequestRefused(NiriRequest::FocusWorkspace(1)))
        );
    }

    #[test]
    fn requests_are_the_typed_niri_actions() {
        assert!(matches!(
            NiriRequest::FocusWorkspace(4).action(),
            Some(Action::FocusWorkspace {
                reference: WorkspaceReferenceArg::Id(4)
            })
        ));
        assert!(matches!(
            NiriRequest::FocusWindow(9).action(),
            Some(Action::FocusWindow { id: 9 })
        ));
        assert!(matches!(
            NiriRequest::PowerOffMonitors.action(),
            Some(Action::PowerOffMonitors {})
        ));
        assert!(matches!(
            NiriRequest::Quit {
                skip_confirmation: false
            }
            .action(),
            Some(Action::Quit {
                skip_confirmation: false
            })
        ));
        let anchor = BubbleAnchor::new("DP-1", 20., 400., 160., 108.).expect("an anchor");
        assert!(NiriRequest::SetMinimizeDropAnchor { anchor }
            .action()
            .is_none());
        assert!(NiriRequest::ClearMinimizeDropAnchor {
            output: "DP-1".to_owned()
        }
        .action()
        .is_none());
    }

    #[test]
    fn the_drop_anchor_actions_are_written_by_hand() {
        let anchor = BubbleAnchor::new("DP-1", 20., 400., 160., 108.).expect("an anchor");
        assert_eq!(
            NiriRequest::SetMinimizeDropAnchor { anchor }
                .line()
                .ok()
                .as_deref(),
            Some(
                r#"{"Action":{"SetMinimizeDropAnchor":{"anchor":{"output":"DP-1","x":20.0,"y":400.0,"width":160.0,"height":108.0}}}}"#
            )
        );
        assert_eq!(
            NiriRequest::ClearMinimizeDropAnchor {
                output: "DP-1".to_owned()
            }
            .line()
            .ok()
            .as_deref(),
            Some(r#"{"Action":{"ClearMinimizeDropAnchor":{"output":"DP-1"}}}"#)
        );
        assert_eq!(
            NiriRequest::ClearMinimizeDropAnchor {
                output: "a\"b".to_owned()
            }
            .line()
            .ok()
            .as_deref(),
            Some(r#"{"Action":{"ClearMinimizeDropAnchor":{"output":"a\"b"}}}"#)
        );
    }

    #[test]
    fn move_window_to_workspace_line_is_the_typed_action() {
        let request = NiriRequest::MoveWindowToWorkspace {
            window_id: 42,
            workspace_id: 7,
        };
        let line = request.line().expect("the typed line");
        let parsed: Request = serde_json::from_str(&line).expect("niri reads it");
        assert!(matches!(
            parsed,
            Request::Action(Action::MoveWindowToWorkspace {
                window_id: Some(42),
                reference: WorkspaceReferenceArg::Id(7),
                focus: false,
            })
        ));
        assert_eq!(request.fork_name(), None);
    }

    #[test]
    fn a_typed_request_is_written_as_niri_ipc_writes_it() {
        let expected = serde_json::to_string(&Request::Action(Action::FocusWindow { id: 9 }))
            .expect("niri-ipc's own line");
        assert_eq!(
            NiriRequest::FocusWindow(9).line().ok().as_deref(),
            Some(expected.as_str())
        );

        let (path, server) = fake_niri_requests("typed-line", vec![r#"{"Ok":"Handled"}"#]);
        let mut fork = ForkActions::default();
        perform(Some(&path), &NiriRequest::FocusWindow(9), &mut fork);
        assert_eq!(server.join().expect("the fake ends"), vec![expected]);
    }

    #[test]
    fn only_an_unreadable_request_marks_the_fork_absent() {
        let mut fork = ForkActions::default();
        assert!(!fork.absent());
        assert!(fork.refused(
            "SetMinimizeDropAnchor",
            "error parsing request: unknown variant `SetMinimizeDropAnchor`"
        ));
        assert!(fork.absent());
        assert!(!fork.refused("SetMinimizeDropAnchor", "error parsing request: again"));

        let mut other = ForkActions::default();
        assert!(other.refused("SetMinimizeDropAnchor", "no such output"));
        assert!(!other.absent());
        assert!(!other.refused("SetMinimizeDropAnchor", "no such output"));
        assert!(other.refused("ClearMinimizeDropAnchor", "no such output"));
    }

    #[test]
    fn the_shelf_area_actions_are_written_by_hand() {
        let area = BubbleAnchor::new("DP-1", 20., 681., 160., 108.).expect("an area");
        let set = NiriRequest::SetMinimizeShelfArea { area };
        assert_eq!(
            set.line().ok().as_deref(),
            Some(
                r#"{"Action":{"SetMinimizeShelfArea":{"area":{"output":"DP-1","x":20.0,"y":681.0,"width":160.0,"height":108.0}}}}"#
            )
        );
        let clear = NiriRequest::ClearMinimizeShelfArea {
            output: "DP-1".to_owned(),
        };
        assert_eq!(
            clear.line().ok().as_deref(),
            Some(r#"{"Action":{"ClearMinimizeShelfArea":{"output":"DP-1"}}}"#)
        );

        // A niri without the area still gets the drop anchors.
        let mut fork = ForkActions::default();
        assert!(fork.refused(
            "SetMinimizeShelfArea",
            "error parsing request: unknown variant `SetMinimizeShelfArea`"
        ));
        assert!(fork.absent_for("ClearMinimizeShelfArea"));
        assert!(!fork.absent_for("SetMinimizeDropAnchor"));
    }

    #[test]
    fn a_niri_without_the_fork_is_asked_once() {
        let (path, server) = fake_niri_requests(
            "fork-absent",
            vec![r#"{"Err":"error parsing request: unknown variant `SetMinimizeDropAnchor`"}"#],
        );
        let mut fork = ForkActions::default();
        let anchor = BubbleAnchor::new("DP-1", 20., 400., 160., 108.).expect("an anchor");
        let set = NiriRequest::SetMinimizeDropAnchor { anchor };
        let clear = NiriRequest::ClearMinimizeDropAnchor {
            output: "DP-1".to_owned(),
        };
        perform(Some(&path), &set, &mut fork);
        perform(Some(&path), &clear, &mut fork);
        perform(Some(&path), &set, &mut fork);
        assert!(fork.absent());
        assert_eq!(server.join().expect("the fake ends").len(), 1);

        let (path, server) = fake_niri_requests("typed-after", vec![r#"{"Ok":"Handled"}"#]);
        perform(Some(&path), &NiriRequest::FocusWindow(1), &mut fork);
        assert_eq!(server.join().expect("the fake ends").len(), 1);
    }

    #[test]
    fn another_refusal_does_not_mark_the_fork_absent() {
        let (path, server) = fake_niri_requests(
            "fork-other",
            vec![r#"{"Err":"no such output"}"#, r#"{"Ok":"Handled"}"#],
        );
        let mut fork = ForkActions::default();
        let clear = NiriRequest::ClearMinimizeDropAnchor {
            output: "DP-1".to_owned(),
        };
        perform(Some(&path), &clear, &mut fork);
        assert!(!fork.absent());
        perform(Some(&path), &clear, &mut fork);
        assert_eq!(server.join().expect("the fake ends").len(), 2);
    }

    #[test]
    fn veil_lines_are_exact() {
        // The lines Melibea U07 reads (`niri-ipc/src/lib.rs` of the fork).
        assert_eq!(
            NiriRequest::VeilOut.line().ok().as_deref(),
            Some(r#"{"Action":{"VeilOut":{}}}"#)
        );
        assert_eq!(
            NiriRequest::VeilIn.line().ok().as_deref(),
            Some(r#"{"Action":{"VeilIn":{}}}"#)
        );
        assert!(NiriRequest::VeilOut.action().is_none());
        assert!(NiriRequest::VeilIn.action().is_none());
    }

    #[test]
    fn the_veil_out_answer_is_whether_niri_handled_it() {
        let (path, server) = fake_niri_requests(
            "veil-answer",
            vec![
                r#"{"Ok":"Handled"}"#,
                r#"{"Err":"error parsing request: unknown variant `VeilOut`"}"#,
            ],
        );
        let mut fork = ForkActions::default();
        assert!(perform(Some(&path), &NiriRequest::VeilOut, &mut fork));
        assert!(!perform(Some(&path), &NiriRequest::VeilOut, &mut fork));
        // A niri without the veil is not asked again, and answers "no" at once.
        assert!(!perform(Some(&path), &NiriRequest::VeilOut, &mut fork));
        assert_eq!(server.join().expect("the fake ends").len(), 2);
        // No socket: no.
        assert!(!perform(None, &NiriRequest::VeilOut, &mut fork));
    }

    #[test]
    fn a_niri_without_the_veil_still_gets_the_drop_anchors() {
        // The installed Melibea may predate the veil (U07): its refusal must
        // not stop the drop-anchor actions it reads.
        let (path, server) = fake_niri_requests(
            "veil-absent-anchor-present",
            vec![
                r#"{"Err":"error parsing request: unknown variant `VeilIn`"}"#,
                r#"{"Ok":"Handled"}"#,
            ],
        );
        let mut fork = ForkActions::default();
        perform(Some(&path), &NiriRequest::VeilIn, &mut fork);
        let clear = NiriRequest::ClearMinimizeDropAnchor {
            output: "DP-1".to_owned(),
        };
        assert!(perform(Some(&path), &clear, &mut fork));
        assert_eq!(server.join().expect("the fake ends").len(), 2);
    }

    #[test]
    fn a_veil_out_that_is_never_answered_frees_the_worker() {
        use std::os::unix::net::UnixListener;

        let directory =
            std::env::temp_dir().join(format!("celestina-niri-veil-silent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a test directory");
        let path = directory.join("niri.sock");
        let listener = UnixListener::bind(&path).expect("a test socket");
        // Accepts and never answers.
        let server = thread::spawn(move || {
            let held = listener.accept().expect("the shell connects");
            thread::sleep(Duration::from_secs(3));
            drop(held);
        });
        let mut fork = ForkActions::default();
        let started = Instant::now();
        assert!(!perform(Some(&path), &NiriRequest::VeilOut, &mut fork));
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        server.join().expect("the fake ends");
        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn a_reply_past_the_bound_or_no_socket_is_an_error_not_a_panic() {
        use std::os::unix::net::UnixListener;

        let directory =
            std::env::temp_dir().join(format!("celestina-niri-long-reply-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a test directory");
        let path = directory.join("niri.sock");
        let listener = UnixListener::bind(&path).expect("a test socket");
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("the shell connects");
            let mut reader = BufReader::new(stream);
            let mut request = String::new();
            reader.read_line(&mut request).expect("a request line");
            // The peer may close once the bound is reached; a failed write is its end.
            let _ = reader.get_mut().write_all(&vec![b'x'; 100 * 1024]);
        });
        assert!(exchange(&path, "\"x\"", None).is_err());
        server.join().expect("the fake ends");
        let _ = std::fs::remove_dir_all(&directory);

        let mut fork = ForkActions::default();
        perform(
            None,
            &NiriRequest::Quit {
                skip_confirmation: false,
            },
            &mut fork,
        );
        perform(
            None,
            &NiriRequest::ClearMinimizeDropAnchor {
                output: "DP-1".to_owned(),
            },
            &mut fork,
        );
        assert!(!fork.absent());
    }

    #[test]
    fn reconnect_backoff_logs_once_per_state_change() {
        let mut log = ConnectionLog::new();

        // The first failure is news; a minute of retries once a second is not.
        assert!(log.failed());
        for _ in 0..60 {
            assert!(!log.failed());
        }
        // Coming back is news once, and a later failure is news again.
        assert!(log.connected());
        assert!(!log.connected());
        assert!(log.failed());
        assert!(!log.failed());
    }

    #[test]
    fn a_line_is_read_whole_or_reported_as_the_end() {
        let mut reader = Cursor::new(b"{\"A\":1}\n{\"B\":".to_vec());
        let mut line = Vec::new();

        assert!(matches!(
            read_line_bounded(&mut reader, &mut line),
            Ok(LineRead::Line)
        ));
        assert_eq!(line, b"{\"A\":1}\n");

        line.clear();
        // The second line ends with the stream: the connection closed mid-line.
        assert!(matches!(
            read_line_bounded(&mut reader, &mut line),
            Ok(LineRead::Closed)
        ));
    }

    #[test]
    fn a_line_past_the_bound_is_refused_before_it_is_kept() {
        let mut reader = Cursor::new(vec![b'x'; MAX_LINE_BYTES + 10]);
        let mut line = Vec::new();

        assert!(matches!(
            read_line_bounded(&mut reader, &mut line),
            Err(SessionError::LineTooLong)
        ));
        assert!(line.len() <= MAX_LINE_BYTES + 1);
    }

    #[test]
    fn skipped_variants_are_logged_once_per_name_and_the_memory_is_bounded() {
        let mut skipped = SkipLog::default();

        assert!(skipped.first("MinimizedWindowsChanged"));
        assert!(!skipped.first("MinimizedWindowsChanged"));
        for index in 0..MAX_SKIPPED_NAMES * 2 {
            skipped.first(&format!("Name{index}"));
        }
        assert!(skipped.len() <= MAX_SKIPPED_NAMES);
    }

    /// A stand-in for niri on a socket in a fresh directory: it checks the
    /// request, answers it, writes `lines` (each a whole line unless it lacks
    /// its newline), waits `linger`, and closes.
    fn fake_niri(
        name: &str,
        lines: Vec<String>,
        linger: Duration,
    ) -> (PathBuf, thread::JoinHandle<()>) {
        fake_niri_sessions(name, vec![lines], linger)
    }

    /// [`fake_niri`] for several connections in turn, one list of lines each.
    fn fake_niri_sessions(
        name: &str,
        sessions: Vec<Vec<String>>,
        linger: Duration,
    ) -> (PathBuf, thread::JoinHandle<()>) {
        use std::os::unix::net::UnixListener;

        let directory =
            std::env::temp_dir().join(format!("celestina-niri-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a test directory");
        let path = directory.join("niri.sock");
        let listener = UnixListener::bind(&path).expect("a test socket");
        let server = thread::spawn(move || {
            for lines in sessions {
                let (stream, _) = listener.accept().expect("the shell connects");
                let mut reader = BufReader::new(stream);
                let mut request = String::new();
                reader.read_line(&mut request).expect("a request line");
                assert_eq!(request, "\"EventStream\"\n");
                let stream = reader.get_mut();
                stream
                    .write_all(b"{\"Ok\":\"Handled\"}\n")
                    .expect("the reply is written");
                for line in lines {
                    if line.is_empty() {
                        // A pause past the coalescing interval, so the
                        // lines on either side publish apart.
                        thread::sleep(Duration::from_millis(300));
                    }
                    stream
                        .write_all(line.as_bytes())
                        .expect("a line is written");
                }
                thread::sleep(linger);
            }
            drop(listener);
            let _ = std::fs::remove_dir_all(&directory);
        });
        (path, server)
    }

    /// A stand-in for niri's request socket in a fresh directory: it accepts
    /// one connection per reply, reads one request line, writes the reply and
    /// returns the lines it read (without the newline).
    fn fake_niri_requests(
        name: &str,
        replies: Vec<&'static str>,
    ) -> (PathBuf, thread::JoinHandle<Vec<String>>) {
        use std::os::unix::net::UnixListener;

        let directory = std::env::temp_dir().join(format!(
            "celestina-niri-requests-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("a test directory");
        let path = directory.join("niri.sock");
        let listener = UnixListener::bind(&path).expect("a test socket");
        let server = thread::spawn(move || {
            let mut read = Vec::new();
            for reply in replies {
                let (stream, _) = listener.accept().expect("the shell connects");
                let mut reader = BufReader::new(stream);
                let mut request = String::new();
                reader.read_line(&mut request).expect("a request line");
                assert!(request.ends_with('\n'));
                read.push(request.trim_end_matches('\n').to_owned());
                reader
                    .get_mut()
                    .write_all(format!("{reply}\n").as_bytes())
                    .expect("the reply is written");
            }
            drop(listener);
            let _ = std::fs::remove_dir_all(&directory);
            read
        });
        (path, server)
    }

    /// One session against `path`: how it ended, everything it published,
    /// the names it logged, and what it had in flight.
    fn run_session_flight(
        path: &Path,
    ) -> (
        Result<Ended, SessionError>,
        Vec<StreamNews>,
        SkipLog,
        InFlight,
    ) {
        let shutdown = AtomicBool::new(false);
        let mut news = Vec::new();
        let mut publish = |item: StreamNews| {
            news.push(item);
            true
        };
        let mut log = ConnectionLog::new();
        let mut skipped = SkipLog::default();
        let mut published = false;
        let mut in_flight = InFlight::default();
        let ended = session(
            Some(path),
            &mut publish,
            &shutdown,
            &mut log,
            &mut skipped,
            &mut published,
            &mut in_flight,
        );
        let models = news
            .iter()
            .filter(|item| matches!(item, StreamNews::Model(_)))
            .count();
        assert_eq!(published, models > 0);
        (ended, news, skipped, in_flight)
    }

    /// [`run_session_flight`] with the move flag alone.
    fn run_session_news(
        path: &Path,
    ) -> (Result<Ended, SessionError>, Vec<StreamNews>, SkipLog, bool) {
        let (ended, news, skipped, in_flight) = run_session_flight(path);
        (ended, news, skipped, in_flight.moving)
    }

    /// [`run_session_news`] for the models alone.
    fn run_session(path: &Path) -> (Result<Ended, SessionError>, Vec<NiriModel>, SkipLog) {
        let (ended, news, skipped, _) = run_session_news(path);
        let models = news
            .into_iter()
            .filter_map(|item| match item {
                StreamNews::Model(model) => Some(model),
                StreamNews::Move(_) | StreamNews::Shelf(_) | StreamNews::Mode(_) => None,
            })
            .collect();
        (ended, models, skipped)
    }

    /// `event` as one stream line.
    fn event_line(event: &Event) -> String {
        let mut line = serde_json::to_string(event).expect("an event encodes");
        line.push('\n');
        line
    }

    fn workspaces_only_line() -> String {
        event_line(&Event::WorkspacesChanged {
            workspaces: vec![
                ws(1, 1, None, "DP-1", true, true),
                ws(2, 2, None, "DP-1", false, false),
            ],
        })
    }

    /// How niri opens a stream: the workspaces, then the window list (here
    /// empty), as two lines in one write.
    fn workspaces_line() -> String {
        workspaces_only_line() + &event_line(&Event::WindowsChanged { windows: vec![] })
    }

    #[test]
    fn the_first_model_waits_for_the_window_list() {
        let (path, server) = fake_niri(
            "opening",
            vec![
                workspaces_only_line(),
                event_line(&Event::WindowsChanged {
                    windows: vec![window(7, "w", Some(1), true, Some(1))],
                }),
            ],
            Duration::from_millis(300),
        );

        let (ended, models, _) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(models.len(), 1, "{models:?}");
        assert_eq!(models[0].workspaces.len(), 2);
        assert_eq!(models[0].windows.len(), 1, "{models:?}");
    }

    #[test]
    fn workspaces_without_a_window_list_publish_no_model() {
        let (path, server) = fake_niri(
            "no-window-list",
            vec![workspaces_only_line()],
            Duration::from_millis(300),
        );

        let (ended, models, _) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert!(models.is_empty(), "{models:?}");
    }

    #[test]
    fn a_session_skips_unknown_events_and_flushes_the_last_burst() {
        let (path, server) = fake_niri(
            "burst",
            vec![
                workspaces_line(),
                "{\"MinimizedWindowsChanged\":{\"ids\":[]}}\n".to_owned(),
                "{\"WorkspaceActivated\":{\"id\":2,\"focused\":true}}\n".to_owned(),
            ],
            Duration::from_millis(400),
        );

        let (ended, models, mut skipped) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        // The first model goes out at once; the activation, inside the same
        // coalescing window, goes out when the window closes.
        assert_eq!(models.len(), 2, "{models:?}");
        assert!(models[0].workspaces[0].is_focused);
        assert!(models[1].workspaces[1].is_focused);
        assert!(!skipped.first("MinimizedWindowsChanged"));
    }

    #[test]
    fn a_cast_of_a_kind_niri_ipc_cannot_read_does_not_end_the_session() {
        // The fork's portal capture: the start does not decode, so the stop
        // names a stream the state never held. The session goes on.
        let start = "{\"CastStartedOrChanged\":{\"cast\":{\"stream_id\":5,\"session_id\":1,\"kind\":\"ExtImageCopyCapture\",\"target\":{\"Output\":{\"name\":\"DP-1\"}},\"is_dynamic_target\":false,\"is_active\":true,\"pid\":null}}}\n";
        let (path, server) = fake_niri(
            "cast-kind",
            vec![
                workspaces_line(),
                start.to_owned(),
                "{\"CastStopped\":{\"stream_id\":5}}\n".to_owned(),
                "{\"WorkspaceActivated\":{\"id\":2,\"focused\":true}}\n".to_owned(),
            ],
            Duration::from_millis(400),
        );

        let (ended, models, mut skipped) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert!(
            models.last().is_some_and(|m| m.workspaces[1].is_focused),
            "the event after the cast still applies: {models:?}"
        );
        assert!(!skipped.first("CastStopped"));
    }

    #[test]
    fn a_session_publishes_move_events_in_order_and_does_not_log_them() {
        let (path, server) = fake_niri(
            "moves",
            vec![
                "{\"InteractiveMoveStarted\":{\"window\":7,\"output\":\"DP-1\",\"in_zone\":false}}\n"
                    .to_owned(),
                "{\"InteractiveMoveChanged\":{\"window\":7,\"output\":\"DP-1\",\"in_zone\":true}}\n"
                    .to_owned(),
                "{\"InteractiveMoveEnded\":{\"window\":7,\"minimized\":true}}\n".to_owned(),
            ],
            Duration::from_millis(100),
        );

        let (ended, news, skipped, moving) = run_session_news(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(
            news,
            vec![
                StreamNews::Move(MoveEvent::Started {
                    window: 7,
                    output: "DP-1".to_owned(),
                    in_zone: false,
                }),
                StreamNews::Move(MoveEvent::Changed {
                    window: 7,
                    output: "DP-1".to_owned(),
                    in_zone: true,
                }),
                StreamNews::Move(MoveEvent::Ended {
                    window: 7,
                    minimized: true,
                }),
            ]
        );
        assert!(skipped.is_empty());
        assert!(!moving);
    }

    #[test]
    fn a_hostile_move_line_is_skipped_like_an_unknown_event() {
        let (path, server) = fake_niri(
            "hostile-move",
            vec![
                "{\"InteractiveMoveStarted\":{\"window\":\"7\",\"output\":\"DP-1\"}}\n".to_owned(),
                workspaces_line(),
            ],
            Duration::from_millis(100),
        );

        let (ended, news, mut skipped, moving) = run_session_news(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(news.len(), 1, "{news:?}");
        assert!(matches!(news[0], StreamNews::Model(_)));
        assert!(!skipped.first("InteractiveMoveStarted"));
        assert!(!moving);
    }

    #[test]
    fn a_session_that_ends_mid_move_publishes_lost() {
        let (path, server) = fake_niri(
            "lost",
            vec![
                workspaces_line(),
                "{\"InteractiveMoveStarted\":{\"window\":7,\"output\":\"DP-1\",\"in_zone\":false}}\n"
                    .to_owned(),
            ],
            Duration::from_millis(100),
        );

        let shutdown = AtomicBool::new(false);
        let mut news = Vec::new();
        let mut publish = |item: StreamNews| {
            // The withdrawn model is the last thing the lost session owes.
            if item == StreamNews::Model(NiriModel::default()) {
                shutdown.store(true, Ordering::Release);
            }
            news.push(item);
            true
        };
        stream_worker(Some(&path), &mut publish, &shutdown);
        server.join().expect("the fake niri ends");

        assert_eq!(news.len(), 4, "{news:?}");
        assert!(matches!(&news[0], StreamNews::Model(model) if model.workspaces.len() == 2));
        assert!(matches!(
            news[1],
            StreamNews::Move(MoveEvent::Started { window: 7, .. })
        ));
        assert_eq!(news[2], StreamNews::Move(MoveEvent::Lost));
        assert_eq!(news[3], StreamNews::Model(NiriModel::default()));
    }

    #[test]
    fn a_session_publishes_shelf_events_at_once_and_does_not_log_them() {
        let (path, server) = fake_niri(
            "shelf",
            vec![
                "{\"MinimizeShelfChanged\":{\"output\":\"DP-1\",\"covered\":true}}\n".to_owned(),
                "{\"MinimizeShelfChanged\":{\"output\":\"DP-2\",\"covered\":false}}\n".to_owned(),
            ],
            Duration::from_millis(100),
        );

        let (ended, news, skipped, in_flight) = run_session_flight(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(
            news,
            vec![
                StreamNews::Shelf(ShelfEvent::MinimizeShelfChanged {
                    output: "DP-1".to_owned(),
                    covered: true,
                }),
                StreamNews::Shelf(ShelfEvent::MinimizeShelfChanged {
                    output: "DP-2".to_owned(),
                    covered: false,
                }),
            ]
        );
        assert!(skipped.is_empty());
        assert!(in_flight.shelf);
        assert!(!in_flight.moving);
    }

    #[test]
    fn a_hostile_shelf_line_is_skipped_like_an_unknown_event() {
        let (path, server) = fake_niri(
            "hostile-shelf",
            vec![
                "{\"MinimizeShelfChanged\":{\"output\":7}}\n".to_owned(),
                workspaces_line(),
            ],
            Duration::from_millis(100),
        );

        let (ended, news, mut skipped, in_flight) = run_session_flight(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(news.len(), 1, "{news:?}");
        assert!(matches!(news[0], StreamNews::Model(_)));
        assert!(!skipped.first("MinimizeShelfChanged"));
        assert!(!in_flight.shelf);
    }

    #[test]
    fn a_stream_that_ends_after_a_shelf_event_publishes_lost() {
        let (path, server) = fake_niri(
            "shelf-lost",
            vec![
                workspaces_line(),
                "{\"InteractiveMoveStarted\":{\"window\":7,\"output\":\"DP-1\",\"in_zone\":false}}\n"
                    .to_owned(),
                "{\"MinimizeShelfChanged\":{\"output\":\"DP-1\",\"covered\":true}}\n".to_owned(),
            ],
            Duration::from_millis(100),
        );

        let shutdown = AtomicBool::new(false);
        let mut news = Vec::new();
        let mut publish = |item: StreamNews| {
            if item == StreamNews::Model(NiriModel::default()) {
                shutdown.store(true, Ordering::Release);
            }
            news.push(item);
            true
        };
        stream_worker(Some(&path), &mut publish, &shutdown);
        server.join().expect("the fake niri ends");

        assert_eq!(news.len(), 6, "{news:?}");
        assert!(matches!(
            news[2],
            StreamNews::Shelf(ShelfEvent::MinimizeShelfChanged { covered: true, .. })
        ));
        assert_eq!(news[3], StreamNews::Move(MoveEvent::Lost));
        assert_eq!(news[4], StreamNews::Shelf(ShelfEvent::Lost));
        assert_eq!(news[5], StreamNews::Model(NiriModel::default()));
    }

    fn mode_line(mode: &str) -> String {
        format!("{{\"BindingModeChanged\":{{\"mode\":{mode}}}}}\n")
    }

    /// Everything the stream worker publishes for one session of `lines`, up
    /// to and including the withdrawn model, which ends the worker.
    fn run_lost_session(name: &str, lines: Vec<String>) -> Vec<StreamNews> {
        let (path, server) = fake_niri(name, lines, Duration::from_millis(100));
        let shutdown = AtomicBool::new(false);
        let mut news = Vec::new();
        let mut publish = |item: StreamNews| {
            if item == StreamNews::Model(NiriModel::default()) {
                shutdown.store(true, Ordering::Release);
            }
            news.push(item);
            true
        };
        stream_worker(Some(&path), &mut publish, &shutdown);
        server.join().expect("the fake niri ends");
        news
    }

    #[test]
    fn a_session_publishes_mode_events_at_once_and_does_not_log_them() {
        let (path, server) = fake_niri(
            "mode",
            vec![
                mode_line("null"),
                mode_line("\"tools\""),
                mode_line("\"zoom\""),
            ],
            Duration::from_millis(100),
        );

        let (ended, news, skipped, in_flight) = run_session_flight(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(
            news,
            vec![
                StreamNews::Mode(None),
                StreamNews::Mode(Some("tools".to_owned())),
                StreamNews::Mode(Some("zoom".to_owned())),
            ]
        );
        assert!(skipped.is_empty());
        assert!(in_flight.mode);
        assert!(!in_flight.moving);
        assert!(!in_flight.shelf);
    }

    #[test]
    fn a_hostile_mode_line_is_skipped_like_an_unknown_event() {
        let (path, server) = fake_niri(
            "hostile-mode",
            vec![mode_line("7"), workspaces_line()],
            Duration::from_millis(100),
        );

        let (ended, news, mut skipped, in_flight) = run_session_flight(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        assert_eq!(news.len(), 1, "{news:?}");
        assert!(matches!(news[0], StreamNews::Model(_)));
        assert!(!skipped.first("BindingModeChanged"));
        assert!(!in_flight.mode);
    }

    #[test]
    fn a_stream_that_ends_during_a_mode_publishes_no_mode() {
        let news = run_lost_session("mode-lost", vec![workspaces_line(), mode_line("\"tools\"")]);

        assert_eq!(news.len(), 4, "{news:?}");
        assert!(matches!(news[0], StreamNews::Model(_)));
        assert_eq!(news[1], StreamNews::Mode(Some("tools".to_owned())));
        assert_eq!(news[2], StreamNews::Mode(None));
        assert_eq!(news[3], StreamNews::Model(NiriModel::default()));
    }

    #[test]
    fn a_stream_that_ends_outside_a_mode_owes_no_mode() {
        let news = run_lost_session(
            "mode-over",
            vec![workspaces_line(), mode_line("\"tools\""), mode_line("null")],
        );

        assert_eq!(news.len(), 4, "{news:?}");
        assert_eq!(news[1], StreamNews::Mode(Some("tools".to_owned())));
        assert_eq!(news[2], StreamNews::Mode(None));
        assert_eq!(news[3], StreamNews::Model(NiriModel::default()));
    }

    #[test]
    fn a_session_cut_mid_line_ends_with_a_protocol_error() {
        let (path, server) = fake_niri(
            "cut",
            vec!["{\"WorkspaceActivated\":{\"id\":1,".to_owned()],
            Duration::ZERO,
        );

        let (ended, models, _) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(
            matches!(ended, Err(SessionError::Protocol(ParseError::Truncated(_)))),
            "{ended:?}"
        );
        assert!(models.is_empty());
    }

    #[test]
    fn no_socket_is_a_session_error_not_a_panic() {
        let shutdown = AtomicBool::new(false);
        let mut publish = |_: StreamNews| true;
        let ended = session(
            None,
            &mut publish,
            &shutdown,
            &mut ConnectionLog::new(),
            &mut SkipLog::default(),
            &mut false,
            &mut InFlight::default(),
        );
        assert!(matches!(ended, Err(SessionError::NoSocket)));
    }

    #[test]
    fn events_for_ids_the_stream_never_announced_are_refused() {
        let s = state();
        let refused = |event: Event| match check_applicable(&s, &event) {
            Err(SessionError::UnknownId(name)) => name,
            other => panic!("{event:?} was not refused: {other:?}"),
        };

        assert_eq!(
            refused(Event::WorkspaceActivated {
                id: 99,
                focused: true
            }),
            "WorkspaceActivated"
        );
        assert_eq!(
            refused(Event::WorkspaceActiveWindowChanged {
                workspace_id: 99,
                active_window_id: None
            }),
            "WorkspaceActiveWindowChanged"
        );
        assert_eq!(refused(Event::WindowClosed { id: 7 }), "WindowClosed");
        assert_eq!(
            refused(Event::WindowLayoutsChanged {
                changes: vec![(7, window(7, "w", Some(11), false, Some(1)).layout)]
            }),
            "WindowLayoutsChanged"
        );
        assert_eq!(
            refused(Event::KeyboardLayoutSwitched { idx: 1 }),
            "KeyboardLayoutSwitched"
        );
        assert_eq!(refused(Event::CastStopped { stream_id: 3 }), "CastStopped");

        // The same events for ids the state holds are applied as usual.
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![window(7, "w", Some(11), false, Some(1))],
        });
        for event in [
            Event::WorkspaceActivated {
                id: 12,
                focused: false,
            },
            Event::WindowLayoutsChanged {
                changes: vec![(7, window(7, "w", Some(11), false, Some(2)).layout)],
            },
            Event::WindowClosed { id: 7 },
        ] {
            assert!(check_applicable(&s, &event).is_ok(), "{event:?}");
            s.apply(event);
        }
    }

    #[test]
    fn an_event_for_an_id_the_stream_never_saw_ends_the_session_not_the_thread() {
        let unknown_close = "{\"WindowClosed\":{\"id\":999999}}\n".to_owned();
        let (path, server) = fake_niri_sessions(
            "unknown-id",
            vec![
                vec![workspaces_line(), unknown_close],
                vec![workspaces_line()],
            ],
            Duration::from_millis(300),
        );

        let shutdown = AtomicBool::new(false);
        let mut models = Vec::new();
        let mut publish = |news: StreamNews| {
            let StreamNews::Model(model) = news else {
                return true;
            };
            models.push(model);
            // The model, its withdrawal, and the model again after the
            // reconnection: then the test has seen enough.
            if models.len() == 3 {
                shutdown.store(true, Ordering::Release);
            }
            true
        };
        stream_worker(Some(&path), &mut publish, &shutdown);
        server.join().expect("the fake niri ends");

        assert_eq!(models.len(), 3, "{models:?}");
        assert_eq!(models[0].workspaces.len(), 2);
        assert_eq!(models[1], NiriModel::default());
        assert_eq!(models[2], models[0]);
    }

    #[test]
    fn a_panicking_session_is_a_failed_session_not_a_dead_thread() {
        let (path, server) = fake_niri_sessions(
            "panic",
            vec![vec![workspaces_line()], vec![workspaces_line()]],
            Duration::from_millis(300),
        );

        let shutdown = AtomicBool::new(false);
        let mut calls = 0;
        let mut models = Vec::new();
        // The first publication panics inside the session, standing in for a
        // reducer `expect` that `check_applicable` does not know about.
        let mut publish = |news: StreamNews| {
            let StreamNews::Model(model) = news else {
                return true;
            };
            calls += 1;
            assert!(calls > 1, "a panic inside the session, on purpose");
            models.push(model);
            shutdown.store(true, Ordering::Release);
            true
        };
        stream_worker(Some(&path), &mut publish, &shutdown);
        server.join().expect("the fake niri ends");

        // The worker survived the panic, reconnected and published again.
        assert_eq!(calls, 2);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].workspaces.len(), 2);
    }

    fn desktop_dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("celestina-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a test directory");
        for (file, content) in files {
            std::fs::write(dir.join(file), content).expect("a test entry");
        }
        dir
    }

    fn entry(icon: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName=App\nExec=app\nIcon={icon}\n")
    }

    #[test]
    fn app_icons_resolve_the_desktop_entry_of_the_app_id_once() {
        let dir = desktop_dir(
            "resolve",
            &[
                ("firefox.desktop", &entry("firefox-icon")),
                ("org.Example.Term.desktop", &entry("term")),
                ("pathy.desktop", &entry("/opt/pathy.png")),
                (
                    "bare.desktop",
                    "[Desktop Entry]\nType=Application\nName=B\nExec=b\n",
                ),
            ],
        );
        let mut icons = AppIcons::with_dirs(vec![dir.clone()]);
        assert_eq!(icons.icon_name("firefox").as_deref(), Some("firefox-icon"));
        // Case differs from the file name: the lowercase id is tried too.
        assert_eq!(icons.icon_name("Firefox").as_deref(), Some("firefox-icon"));
        assert_eq!(icons.icon_name("org.Example.Term").as_deref(), Some("term"));
        assert_eq!(
            icons.icon_name("pathy").as_deref(),
            Some("/opt/pathy.png"),
            "an absolute Icon= comes through"
        );
        assert_eq!(icons.icon_name("bare"), None);
        assert_eq!(icons.icon_name("ghost"), None);
        // A remembered answer survives the file going away.
        std::fs::remove_dir_all(&dir).expect("the directory is removed");
        assert_eq!(icons.icon_name("firefox").as_deref(), Some("firefox-icon"));
        assert_eq!(icons.icon_name("ghost"), None);
    }

    #[test]
    fn app_icons_fill_every_window_and_stay_bounded() {
        let dir = desktop_dir("fill", &[("kitty.desktop", &entry("kitty"))]);
        let mut icons = AppIcons::with_dirs(vec![dir]);
        let mut model = NiriModel {
            windows: (0..3)
                .map(|id| Window {
                    id,
                    title: None,
                    app_id: (id != 2).then(|| "kitty".to_owned()),
                    workspace_id: Some(1),
                    is_focused: false,
                    icon: None,
                    ..Window::default()
                })
                .collect(),
            ..NiriModel::default()
        };
        icons.fill(&mut model);
        let names: Vec<Option<&str>> = model.windows.iter().map(|w| w.icon.as_deref()).collect();
        assert_eq!(names, [Some("kitty"), Some("kitty"), None]);
        for n in 0..(MAX_ICON_CACHE + 10) {
            icons.icon_name(&format!("app{n}"));
        }
        assert!(icons.cache.len() <= MAX_ICON_CACHE);
    }

    #[test]
    fn reduce_keeps_the_pid() {
        let mut s = state();
        let with_pid = |id: u64, pid: Option<i32>| {
            let mut w = window(id, "t", Some(11), false, Some(1));
            w.pid = pid;
            w
        };
        s.apply(Event::WindowsChanged {
            windows: vec![
                with_pid(1, Some(4242)),
                with_pid(2, Some(1)),
                with_pid(3, Some(0)),
                with_pid(4, None),
            ],
        });
        let m = reduce(&s);
        let pids: Vec<Option<i32>> = m.windows.iter().map(|w| w.pid).collect();
        assert_eq!(pids, [Some(4242), None, None, None]);
        assert!(m.windows.iter().all(|w| !w.is_unresponsive));
    }

    fn changed_line(id: u64, flagged: Option<bool>) -> String {
        let event = Event::WindowOpenedOrChanged {
            window: window(id, "editor", Some(1), false, Some(1)),
        };
        let mut value = serde_json::to_value(&event).expect("an event encodes");
        if let Some(flag) = flagged {
            value["WindowOpenedOrChanged"]["window"]["is_unresponsive"] = flag.into();
        }
        format!("{value}\n")
    }

    #[test]
    fn session_publishes_a_flag_change_alone() {
        let (path, server) = fake_niri(
            "flag",
            vec![
                workspaces_line(),
                changed_line(7, None),
                String::new(),
                changed_line(7, Some(true)),
            ],
            Duration::from_millis(400),
        );

        let (ended, models, _) = run_session(&path);
        server.join().expect("the fake niri ends");

        assert!(matches!(ended, Err(SessionError::Closed)), "{ended:?}");
        // Workspaces, then the window, then the flag and nothing else.
        assert_eq!(models.len(), 3, "{models:?}");
        assert!(!models[1].windows[0].is_unresponsive);
        let mut flagged = models[1].clone();
        flagged.windows[0].is_unresponsive = true;
        assert_eq!(models[2], flagged, "the flag is the only change");
    }

    #[test]
    fn closed_window_drops_its_flag() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![
                window(1, "a", Some(11), false, Some(1)),
                window(2, "b", Some(11), false, Some(2)),
            ],
        });
        let mut icons = AppIcons::with_dirs(Vec::new());
        let mut flags: HashSet<u64> = HashSet::from([1, 2]);
        let model = published_model(&s, &mut icons, &mut flags);
        assert!(model.windows.iter().all(|w| w.is_unresponsive));

        s.apply(Event::WindowClosed { id: 1 });
        let model = published_model(&s, &mut icons, &mut flags);
        assert_eq!(flags, HashSet::from([2]));
        assert_eq!(model.windows.len(), 1);
        assert!(model.windows[0].is_unresponsive);
    }

    #[test]
    fn app_icons_fill_the_localized_name() {
        let dir = desktop_dir(
            "names",
            &[(
                "firefox.desktop",
                "[Desktop Entry]\nType=Application\nName=Firefox\nName[es]=Firefox ES\nExec=ff\nIcon=ff\n",
            )],
        );
        let model_for = |icons: &mut AppIcons| {
            let mut model = NiriModel {
                windows: vec![
                    Window {
                        id: 1,
                        app_id: Some("firefox".to_owned()),
                        ..Window::default()
                    },
                    Window {
                        id: 2,
                        app_id: Some("ghost".to_owned()),
                        ..Window::default()
                    },
                ],
                ..NiriModel::default()
            };
            icons.fill(&mut model);
            model
        };

        let mut plain = AppIcons::with_dirs(vec![dir.clone()]);
        let model = model_for(&mut plain);
        assert_eq!(model.windows[0].app_name.as_deref(), Some("Firefox"));
        assert_eq!(model.windows[0].icon.as_deref(), Some("ff"));
        assert_eq!(model.windows[1].app_name, None);

        let mut spanish = AppIcons::with_dirs(vec![dir]);
        spanish.locale = Locale::parse("es_ES.UTF-8");
        let model = model_for(&mut spanish);
        assert_eq!(model.windows[0].app_name.as_deref(), Some("Firefox ES"));
        assert_eq!(model.windows[1].app_name, None);
    }

    fn with_layout(
        mut window: niri_ipc::Window,
        pos: Option<(usize, usize)>,
        tile_pos: Option<(f64, f64)>,
        tile_size: (f64, f64),
    ) -> niri_ipc::Window {
        window.layout.pos_in_scrolling_layout = pos;
        window.layout.tile_pos_in_workspace_view = tile_pos;
        window.layout.tile_size = tile_size;
        window.layout.window_size = (790, 590);
        window
    }

    #[test]
    fn reduce_keeps_the_layout_numbers() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![with_layout(
                window(7, "editor", Some(11), true, Some(3)),
                Some((3, 2)),
                Some((12.4, 30.6)),
                (800.4, 599.5),
            )],
        });
        let m = reduce(&s);
        let w = &m.windows[0];
        assert_eq!(w.column, Some(3));
        assert_eq!(w.row, Some(2));
        assert_eq!(w.tile_size, (800, 600));
    }

    #[test]
    fn a_layout_change_that_only_moves_the_view_publishes_nothing_new() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![with_layout(
                window(7, "editor", Some(11), true, Some(1)),
                Some((1, 1)),
                Some((0.0, 0.0)),
                (800.0, 600.0),
            )],
        });
        let before = reduce(&s);
        let scrolled = with_layout(
            window(7, "editor", Some(11), true, Some(1)),
            Some((1, 1)),
            Some((-640.0, 0.0)),
            (800.0, 600.0),
        );
        s.apply(Event::WindowLayoutsChanged {
            changes: vec![(7, scrolled.layout)],
        });
        assert_eq!(reduce(&s), before);
    }

    #[test]
    fn a_layout_change_updates_only_that_window() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![
                window(7, "editor", Some(11), true, Some(1)),
                window(8, "browser", Some(11), false, Some(2)),
            ],
        });
        let before = reduce(&s);
        let other_before = before.windows.iter().find(|w| w.id == 8).cloned();

        let moved = with_layout(
            window(7, "editor", Some(11), true, Some(4)),
            Some((4, 1)),
            Some((1600.0, 0.0)),
            (800.0, 600.0),
        );
        s.apply(Event::WindowLayoutsChanged {
            changes: vec![(7, moved.layout)],
        });
        let after = reduce(&s);

        let changed = after.windows.iter().find(|w| w.id == 7);
        assert_eq!(changed.and_then(|w| w.column), Some(4));
        let other_after = after.windows.iter().find(|w| w.id == 8).cloned();
        assert_eq!(other_after, other_before);
        assert_eq!(other_after.and_then(|w| w.column), Some(2));
    }

    #[test]
    fn a_floating_window_has_no_column_or_row() {
        let mut s = state();
        s.apply(Event::WindowsChanged {
            windows: vec![with_layout(
                window(9, "player", Some(31), false, None),
                None,
                None,
                (640.0, 360.0),
            )],
        });
        let m = reduce(&s);
        let w = &m.windows[0];
        assert_eq!(w.column, None);
        assert_eq!(w.row, None);
        assert_eq!(w.tile_size, (640, 360));
    }
}
