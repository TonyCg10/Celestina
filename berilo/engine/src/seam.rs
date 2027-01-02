//! The engine seam: what Berilo asks of a browser engine (views, navigation,
//! input, the closed set of DevTools calls) and what it hears back.

use std::{collections::BTreeMap, path::PathBuf};

use berilo_translate::{Batch, BatchId, Kind, Model, Route, Told};

use crate::policy::Policy;

pub use berilo_zoom::{Look, Sample, Unseen};

/// One browser view (a tab's page, a glance, DevTools). Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ViewId(pub u64);

/// The most characters of a hovered address and of a tooltip taken from a page.
pub const STATUS_MAX: usize = 2048;
pub const TOOLTIP_MAX: usize = 1024;

/// The longest address [`Engine::resolve`] takes or answers, in bytes, and
/// the most addresses of one answer.
pub const RESOLVE_URL_MAX: usize = 4096;
pub const RESOLVED_MAX: usize = 16;

/// The samples taken at once, in every window: two of the zoom's searches.
pub const SAMPLES_MAX: usize = 10;

/// The files of a translation model, as `berilo_translate::store::load` reads
/// and checks them.
pub type ModelFiles = Vec<(Kind, Vec<u8>)>;

/// `text` cut to `max` characters; `None` when empty.
pub fn page_text(text: &str, max: usize) -> Option<String> {
    (!text.is_empty()).then(|| text.chars().take(max).collect())
}

/// The longest side of a page's drag picture, in its pixels and on screen.
pub const DRAG_IMAGE_MAX: u32 = 512;

/// The picture a page's drag shows, as straight RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DragImage {
    pub rgba: Vec<u8>,
    /// The size of `rgba`.
    pub pixels: (u32, u32),
    /// The size it is drawn at, in logical px.
    pub size: (u32, u32),
    /// Where in `size` the pointer holds it.
    pub hotspot: (i32, i32),
}

/// `rgba` of `pixels` as a drag picture of logical `size`, both sides of each
/// bounded to [`DRAG_IMAGE_MAX`]: more pixels are sampled down and a larger
/// picture is drawn smaller. `None` unless `rgba` holds exactly `pixels`.
pub fn drag_image(
    rgba: Vec<u8>,
    (width, height): (u32, u32),
    size: (u32, u32),
    hotspot: (i32, i32),
) -> Option<DragImage> {
    let bytes = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if bytes == 0 || rgba.len() != bytes || size.0 == 0 || size.1 == 0 {
        return None;
    }
    let step = width.max(height).div_ceil(DRAG_IMAGE_MAX) as usize;
    let pixels = (width.div_ceil(step as u32), height.div_ceil(step as u32));
    let rgba = if step == 1 {
        rgba
    } else {
        rgba.chunks_exact(width as usize * 4)
            .step_by(step)
            .flat_map(|row| row.chunks_exact(4).step_by(step).flatten().copied())
            .collect()
    };
    let shrink = (f64::from(DRAG_IMAGE_MAX) / f64::from(size.0.max(size.1))).min(1.0);
    let side = |px: u32| ((f64::from(px) * shrink) as u32).max(1);
    let size = (side(size.0), side(size.1));
    let held = |at: i32, side: u32| ((f64::from(at) * shrink) as i32).clamp(0, side as i32);
    Some(DragImage {
        rgba,
        pixels,
        size,
        hotspot: (held(hotspot.0, size.0), held(hotspot.1, size.1)),
    })
}

/// What a drop would do where a page's drag is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragOp {
    /// Nothing there takes it.
    None,
    Copy,
    Move,
    Link,
}

/// The most files one drop from another app names.
pub const DRAG_FILES_MAX: usize = 256;

/// A step of a view's drag ([`Engine::drag`]), in the view's logical px: one
/// the page started (`Move`, `Drop`), or files from another app (`FilesOver`,
/// `Files`). `Cancel` ends either.
#[derive(Clone, Debug, PartialEq)]
pub enum DragStep {
    /// The pointer moved; outside the view this cancels.
    Move {
        x: f32,
        y: f32,
        mods: Mods,
    },
    /// The button was released; outside the view this cancels.
    Drop {
        x: f32,
        y: f32,
        mods: Mods,
    },
    /// Files are being dragged over the view: the page learns that, and
    /// nothing about them.
    FilesOver {
        x: f32,
        y: f32,
    },
    /// The person dropped `paths`: the page gets them as a copy, at most
    /// [`DRAG_FILES_MAX`]. Only from a drop the person made.
    Files {
        paths: Vec<PathBuf>,
        x: f32,
        y: f32,
    },
    Cancel,
}

/// The largest favicon side Berilo takes, in pixels (threat model 4.4).
pub const FAVICON_MAX: u32 = 256;

/// `data` as a favicon of `width` × `height` RGBA pixels: `None` unless
/// each side is 1 to [`FAVICON_MAX`] and `data` holds exactly those pixels.
pub fn favicon_pixels(width: i32, height: i32, data: Vec<u8>) -> Option<(Vec<u8>, (u32, u32))> {
    let side = |px: i32| {
        u32::try_from(px)
            .ok()
            .filter(|px| (1..=FAVICON_MAX).contains(px))
    };
    let (w, h) = (side(width)?, side(height)?);
    (data.len() == w as usize * h as usize * 4).then_some((data, (w, h)))
}

/// One profile's data: cookies, storage, cache and permissions live under
/// its folder, and no view of another profile sees them (threat model 4.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataSession {
    pub(crate) index: usize,
    pub(crate) dir: PathBuf,
}

impl DataSession {
    /// A session no engine backs, for tests of code written against [`Engine`].
    #[cfg(feature = "fake-session")]
    pub fn fake(dir: PathBuf) -> Self {
        Self { index: 0, dir }
    }

    /// The profile folder the engine keeps this session's data in.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }
}

/// A view's size in logical px and the scale its buffer is drawn at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewSize {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// Modifier keys held during an input event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

/// A pointer button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

impl Button {
    /// The button a Linux input code names (`BTN_LEFT` …), if a page can get it.
    pub fn from_linux(code: u32) -> Option<Self> {
        match code {
            0x110 => Some(Self::Left),
            0x111 => Some(Self::Right),
            0x112 => Some(Self::Middle),
            0x113 | 0x116 => Some(Self::Back),
            0x114 | 0x115 => Some(Self::Forward),
            _ => None,
        }
    }
}

/// Real input from the seat that Berilo forwards to a view, in the view's
/// logical px. Only Berilo builds these; a page never does.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    PointerMove {
        x: f32,
        y: f32,
        mods: Mods,
    },
    PointerLeave {
        mods: Mods,
    },
    PointerButton {
        x: f32,
        y: f32,
        button: Button,
        pressed: bool,
        /// 1 for a single click, 2 for a double click …
        clicks: u8,
        mods: Mods,
    },
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        mods: Mods,
    },
    /// A key press, repeat or release. `text` is what the keyboard produced
    /// after composition (U+00E1 after a dead acute and `a`); `None` for a
    /// dead key, a modifier or a key that types nothing.
    Key {
        keysym: u32,
        /// The XKB keycode (evdev code + 8) the page's `KeyboardEvent.code`
        /// comes from; 0 when unknown.
        native: u32,
        text: Option<String>,
        mods: Mods,
        pressed: bool,
        repeat: bool,
    },
    /// The view gained or lost the keyboard.
    Focus(bool),
}

/// The DevTools protocol calls Berilo may make (threat model 4.4). Adding
/// one is a change to a sensitive file.
#[derive(Clone, Debug, PartialEq)]
pub enum CdpCall {
    /// `Emulation.setEmulatedMedia` with `prefers-color-scheme` dark or
    /// cleared.
    EmulatedColorScheme { dark: bool },
    /// `Emulation.setAutoDarkModeOverride`: `Some(true)` forces Chromium's
    /// automatic dark mode, `None` clears the override.
    AutoDarkMode { enabled: Option<bool> },
    /// `Page.printToPDF` with Chromium's defaults and the page's backgrounds.
    PrintToPdf,
    /// `Storage.clearDataForOrigin`, all storage types, for an origin of
    /// Berilo's own list.
    ClearOrigin { origin: String },
}

/// Why a DevTools call gave no result.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CdpError {
    #[error("the view is gone")]
    NoView,
    #[error("the engine refused the call")]
    Refused,
    #[error("the call failed: {0}")]
    Failed(String),
}

/// The pointer shape a page asks for, mapped to the compositor's names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Wait,
    Progress,
    Crosshair,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    Help,
    ResizeEw,
    ResizeNs,
    ResizeNesw,
    ResizeNwse,
    ResizeCol,
    ResizeRow,
    ZoomIn,
    ZoomOut,
    None,
}

/// A request the engine waits on until Berilo answers it
/// ([`Engine::answer`]). Every kind is denied when its answer never comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(pub u64);

/// Something a view reports. URLs are the engine's committed URLs, never text
/// a page supplied.
#[derive(Clone, Debug, PartialEq)]
pub enum EngineEvent {
    /// A new picture of the page (or of its popup) is ready.
    Frame {
        view: ViewId,
        popup: bool,
    },
    /// The page's select or date popup opened at this rect (logical px of
    /// the view) or closed.
    Popup {
        view: ViewId,
        rect: Option<(i32, i32, u32, u32)>,
    },
    Title {
        view: ViewId,
        title: String,
    },
    /// The page's icon, as straight RGBA pixels of `size` (each side 1 to
    /// [`FAVICON_MAX`]): a bitmap CEF decoded, never the page's file (4.4).
    Favicon {
        view: ViewId,
        rgba: Vec<u8>,
        size: (u32, u32),
    },
    /// The page in front declares no icon Berilo fetches: the last one goes.
    FaviconGone {
        view: ViewId,
    },
    /// The top frame's committed URL.
    Url {
        view: ViewId,
        url: String,
    },
    Loading {
        view: ViewId,
        loading: bool,
        can_back: bool,
        can_forward: bool,
    },
    /// How much of the page has loaded, 0 to 1.
    Progress {
        view: ViewId,
        value: f32,
    },
    /// The page started or stopped playing sound.
    Audio {
        view: ViewId,
        playing: bool,
    },
    Cursor {
        view: ViewId,
        cursor: Cursor,
    },
    /// The address of the link under the pointer or with the keyboard focus;
    /// `None` once there is none. Page data, at most [`STATUS_MAX`] characters.
    Status {
        view: ViewId,
        url: Option<String>,
    },
    /// The page's tooltip for what the pointer is on, or `None`. Page data,
    /// at most [`TOOLTIP_MAX`] characters.
    Tooltip {
        view: ViewId,
        text: Option<String>,
    },
    /// The text now selected in the page, or empty. A click that collapses a
    /// selection is not always reported. Page data, at
    /// most [`MENU_TEXT_MAX`] characters; never logged.
    Selection {
        view: ViewId,
        text: String,
    },
    /// The person began to drag something of the page. It can be dropped only
    /// in this view, and ends with [`EngineEvent::DragEnded`].
    DragStarted {
        view: ViewId,
        image: Option<DragImage>,
    },
    DragCursor {
        view: ViewId,
        op: DragOp,
    },
    /// The drag was dropped or cancelled; once per [`EngineEvent::DragStarted`].
    DragEnded {
        view: ViewId,
    },
    /// The page asked to fill the screen, or stopped (HTML fullscreen).
    Fullscreen {
        view: ViewId,
        on: bool,
    },
    /// The renderer died; the view shows nothing until reloaded.
    Crashed {
        view: ViewId,
    },
    /// A DevTools call ended.
    Cdp {
        view: ViewId,
        call: u32,
        result: Result<Vec<u8>, CdpError>,
    },
    /// The screenshot of [`Engine::capture`] ended.
    Captured {
        view: ViewId,
        result: Result<berilo_world::Captured, berilo_world::CaptureError>,
    },
    /// Something only Berilo may decide; see [`Request`].
    Request {
        view: ViewId,
        id: RequestId,
        request: Request,
    },
    /// A view Berilo closed is gone in the engine too.
    Closed {
        view: ViewId,
    },
    /// A download Berilo allowed moved on.
    Download {
        view: ViewId,
        id: DownloadId,
        received: u64,
        total: Option<u64>,
        state: DownloadState,
    },
    /// A data fetch ended.
    Fetched {
        id: FetchId,
        result: Result<Vec<u8>, FetchError>,
    },
    /// A model's fetch (`CefEngine::fetch_model`) has this many bytes so far.
    FetchProgress {
        id: FetchId,
        received: u64,
    },
    /// A site icon asked with `fetch_icon` ended: its RGBA pixels within the
    /// favicon bounds, or `None`.
    Icon {
        id: FetchId,
        picture: Option<(Vec<u8>, (u32, u32))>,
    },
    /// What [`Engine::resolve`] found: addresses that may hold a larger copy
    /// of the picture, best first, at most [`RESOLVED_MAX`]; empty when there
    /// is none or the resolver failed. Third-party rules made them out of an
    /// address a page chose: of any scheme and host, never to be trusted.
    Resolved {
        id: u32,
        urls: Vec<String>,
    },
    /// What [`Engine::sample`] saw. The picture, or what stands for it, is a
    /// stranger's: the size agrees with its header, the greys are its word.
    Sampled {
        id: u32,
        look: Look,
    },
    /// The translator needs this model's files: answered with
    /// [`Engine::hand_model`], within 30 s. It comes again each time the
    /// translator opens.
    ModelWanted(&'static Model),
    /// What came back of an [`Engine::translate`].
    Translated(Told),
    /// A page bridge message (a hint; see `bridge`), from the frame CEF
    /// attributes it to.
    Bridge {
        view: ViewId,
        frame: crate::bridge::FrameRef,
        message: crate::bridge::BridgeMessage,
    },
    /// A frame's bridge script is ready for Berilo's `config`.
    FrameReady {
        view: ViewId,
        frame: crate::bridge::FrameRef,
    },
    /// A script of Berilo's isolated world said something
    /// ([`Engine::world`]): a hint, read against that feature's closed set.
    World {
        view: ViewId,
        said: berilo_world::Said,
    },
    /// The answer to [`Engine::read_consent`]: what the cookies say, none of
    /// them.
    Consent {
        view: ViewId,
        id: u32,
        stored: berilo_consent::Stored,
    },
    /// The top frame committed a document; `error` when its connection's
    /// certificate has an error the person passed. Chromium keeps that pass
    /// for the whole profile, so a second tab on the host reports it too
    /// without asking (5.4: no fill, the bar stays red).
    CertState {
        view: ViewId,
        error: bool,
    },
    /// What the page records now; both false when it stopped.
    Capturing {
        view: ViewId,
        camera: bool,
        microphone: bool,
    },
    /// A frame (not the top one) navigated to a listed phishing or malware
    /// host and was cancelled without a sheet (5.5); only the host.
    FrameBlocked {
        view: ViewId,
        host: String,
    },
    /// A right click on the page: what lies under it, for Berilo's own menu
    /// (the engine shows none).
    ContextMenu {
        view: ViewId,
        menu: PageMenu,
    },
    /// A download of `url` that the malware filter stopped before Berilo was
    /// asked: no [`Request::Download`] comes for it.
    DownloadRefused {
        view: ViewId,
        url: String,
    },
    /// The picture [`Engine::thumbnail`] asked for, as RGBA and its size.
    Thumbnail {
        view: ViewId,
        id: u32,
        picture: Option<(Vec<u8>, (u32, u32))>,
    },
    /// The image [`Engine::copy_image`] asked for, as the PNG CEF encoded
    /// from its own bitmap.
    ImagePng {
        view: ViewId,
        /// The number the request carried.
        id: u32,
        png: Vec<u8>,
    },
    /// A renderer runs unconfined (4.1 step 6): every view was closed and no
    /// new one opens. Berilo shows the start error window.
    SandboxFailed {
        reason: String,
    },
}

/// What a page asks that needs Berilo's decision. Chunk 9 and 10 answer
/// them; until an answer comes each is held, and a closed view denies it.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// A page wants a new window or tab for `url`; `gesture` is whether the
    /// browser saw real user input behind it. Already refused in the engine:
    /// Berilo opens the tab itself if it allows it.
    /// `background` is a middle or Ctrl click: the tab in front stays.
    NewWindow {
        url: String,
        gesture: bool,
        background: bool,
        /// The page opened it, by script or by a link's target; false for a
        /// link the person opened in a tab.
        popup: bool,
    },
    /// The page's `documentPictureInPicture.requestWindow`: the window is
    /// made and waits in [`Engine::take_float`]. The size it asked for is
    /// not told.
    Float,
    /// Permissions Berilo may ask about (5.3); every other kind was denied
    /// in the engine without asking. `Allow` grants all of `kinds`.
    Permission {
        origin: String,
        kinds: Vec<PermissionKind>,
    },
    /// A certificate error on a top-level load. `Allow` continues, and only
    /// a passable error on a local host may be allowed (D3); a `Final` error
    /// was cancelled in the engine.
    Certificate {
        url: String,
        error: CertError,
        /// SHA-256 of the leaf certificate, for the exception's key.
        fingerprint: Option<[u8; 32]>,
    },
    /// `alert`, `confirm` or `prompt`. `Allow` is OK, `Text` answers a prompt.
    Dialog {
        origin: String,
        kind: DialogKind,
        message: String,
        default: String,
    },
    /// The page asks to stay. `Allow` leaves, `Deny` stays.
    BeforeUnload { reload: bool },
    /// HTTP or proxy authentication; `Credentials` answers.
    Auth {
        origin: String,
        host: String,
        realm: String,
        proxy: bool,
    },
    /// A top frame's link to an external scheme (`mailto:`, `magnet:` …).
    /// Already refused in the engine, and one from any other frame never
    /// comes (5.6): Berilo asks and runs `xdg-open` itself. `scheme` is the
    /// parsed URL's, lower case.
    ExternalProtocol { url: String, scheme: String },
    /// A download wants a file (5.6). Only `Answer::SaveTo` writes; anything
    /// else cancels it before a byte reaches the disk.
    Download {
        id: DownloadId,
        url: String,
        /// The first URL of the redirect chain.
        original_url: String,
        suggested_name: String,
        mime: String,
        total: Option<u64>,
    },
    /// A file input or a save dialog; answered with `Answer::Files`.
    FileChooser {
        mode: ChooserMode,
        title: String,
        default_name: String,
        /// MIME types and extensions the page accepts (hints only).
        accept: Vec<String>,
    },
    /// A top-level navigation to a listed phishing or malware host was
    /// stopped (5.7). `Allow` passes that host for this view and loads it.
    Phishing { url: String },
    /// A top-level `http:` navigation was stopped, a redirect to one too
    /// (5.2 rule 8). `Allow` lets that host through until the view leaves it
    /// and loads the page. `refused`: the policy lets none through, nothing
    /// is held.
    Http { url: String, refused: bool },
}

/// What lies under a right click. All of it comes from the page's renderer:
/// Berilo checks each address before it opens or saves it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageMenu {
    /// The link's address, http(s) or not.
    pub link: Option<String>,
    /// The address of a loaded image.
    pub image: Option<String>,
    /// The selected text, at most [`MENU_TEXT_MAX`] characters.
    pub selection: String,
    /// The field's state, `None` outside a text field.
    pub edit: Option<EditState>,
}

/// Which edits a text field takes now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditState {
    pub cut: bool,
    pub copy: bool,
    pub select_all: bool,
}

/// An edit Berilo runs on the focused frame, picked from its own menu. Paste
/// is not here: it goes through Berilo's clipboard (6.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditCommand {
    Cut,
    Copy,
    SelectAll,
}

/// Characters of a selection a [`PageMenu`] carries.
pub const MENU_TEXT_MAX: usize = 1024;

/// A permission a page may be asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PermissionKind {
    Camera,
    Microphone,
    Notifications,
    PointerLock,
}

/// What a certificate error allows (5.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertError {
    Date,
    Name,
    Authority,
    /// Revoked, pinned key, weak signature and the rest: never passable;
    /// the net error code.
    Final(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
}

/// Berilo's answer to a [`Request`].
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Deny,
    Allow,
    /// A prompt dialog's text.
    Text(String),
    Credentials {
        user: String,
        password: String,
    },
    /// Where a [`Request::Download`] is written: a file Berilo reserved.
    SaveTo(std::path::PathBuf),
    /// What a [`Request::FileChooser`] picked; empty cancels.
    Files(Vec<std::path::PathBuf>),
}

/// A download, numbered by the engine for this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DownloadId(pub u32);

/// Where a download stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    /// Written whole at this path.
    Done(std::path::PathBuf),
    Cancelled,
    Failed,
}

/// What a subresource request is, for the blocker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Document,
    Subdocument,
    Stylesheet,
    Script,
    Image,
    Font,
    Media,
    Xhr,
    Ping,
    Other,
}

/// A data fetch outside any page (`CefEngine::fetch`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FetchId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FetchError {
    #[error("the fetch failed")]
    Failed,
    #[error("the server answered {0}")]
    Status(u16),
    #[error("the answer was larger than allowed")]
    TooLarge,
    #[error("the address is not one this fetch may go to")]
    NotHttps,
    #[error("the fetch took too long")]
    TimedOut,
}

/// A request the blocker decides on (from CEF's IO thread).
#[derive(Clone, Copy, Debug)]
pub struct ResourceQuery<'a> {
    pub view: Option<ViewId>,
    pub url: &'a str,
    /// The top frame's URL the request is made for.
    pub first_party: &'a str,
    pub kind: ResourceKind,
}

/// What the blocker does with a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceVerdict {
    Allow,
    Block,
    /// Load this URL instead (same scheme, host and path; fewer parameters).
    Rewrite(String),
}

/// What a page's file input asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChooserMode {
    Open,
    OpenMany,
    OpenFolder,
    Save,
}

/// Why the engine refused to start or to open a view.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(
        "CEF {system} is installed, Berilo was built for {expected}: the engine's interface \
         changed"
    )]
    Mismatch { expected: String, system: String },
    #[error("the sandbox cannot start: {0}")]
    Sandbox(String),
    #[error("CEF refused to start ({0})")]
    Start(String),
    #[error("the profile folder cannot be used: {0}")]
    Profile(String),
    #[error("CEF refused the preference {0}")]
    Preference(String),
    #[error("the view cannot be created")]
    View,
}

/// A browser engine as Berilo drives it. Calls for a view that is gone do
/// nothing.
pub trait Engine {
    /// The domain of each cookie the profile keeps, with how many; `None`
    /// when they could not be read.
    fn cookie_domains(&mut self, _session: &DataSession) -> Option<Vec<(String, u32)>> {
        None
    }
    /// Deletes the cookies of `hosts` and the storage of `origins` in the
    /// profile; whether all of it was done.
    fn clear_site(
        &mut self,
        _session: &DataSession,
        _hosts: &[String],
        _origins: &[String],
    ) -> bool {
        false
    }
    /// The data session of the profile kept in `profile_dir`.
    fn data_session(&mut self, profile_dir: &std::path::Path) -> Result<DataSession, EngineError>;
    /// The pop-up `opener`'s page just made, still joined to it, for the tab
    /// that shows it. `None` when the engine made none.
    fn take_popup(&mut self, _opener: ViewId, _url: &str) -> Option<ViewId> {
        None
    }
    /// The floating window `opener`'s page just made, still joined to it.
    fn take_float(&mut self, _opener: ViewId) -> Option<ViewId> {
        None
    }
    /// Closes every pop-up and floating window nobody took: Berilo refused it.
    fn close_unclaimed_popups(&mut self) {}
    /// Whether a click may make a joined pop-up at all (the settings).
    fn set_popups(&mut self, _allowed: bool) {}
    /// A new view of `session` loading `url`.
    fn create_view(
        &mut self,
        session: &DataSession,
        url: &str,
        size: ViewSize,
    ) -> Result<ViewId, EngineError>;
    fn close(&mut self, view: ViewId);
    fn navigate(&mut self, view: ViewId, url: &str);
    fn back(&mut self, view: ViewId);
    fn forward(&mut self, view: ViewId);
    fn reload(&mut self, view: ViewId);
    fn stop(&mut self, view: ViewId);
    fn resize(&mut self, view: ViewId, size: ViewSize);
    /// A hidden view draws no frames and its timers slow down.
    fn set_hidden(&mut self, view: ViewId, hidden: bool);
    fn send(&mut self, view: ViewId, event: InputEvent);
    /// Moves, drops or cancels the drag `view` has under way. While there is
    /// one, [`Engine::send`] takes pointer moves, the release and Escape for
    /// it by itself.
    fn drag(&mut self, _view: ViewId, _step: DragStep) {}
    /// Starts a DevTools call; its result comes as [`EngineEvent::Cdp`] with
    /// the returned number.
    fn cdp(&mut self, view: ViewId, call: CdpCall) -> u32;
    fn answer(&mut self, request: RequestId, answer: Answer);
    /// Takes the person's policy for every profile, open or not yet. When
    /// the engine refuses it the old one stays whole.
    fn set_policy(&mut self, _policy: &Policy) -> Result<(), EngineError> {
        Ok(())
    }
    /// The zoom of `session`'s sites that have one of their own (a domain as
    /// `berilo_core::site::domain_of` names it, percent), open pages
    /// included. The rest take the policy's.
    fn set_zooms(&mut self, _session: &DataSession, _zooms: &BTreeMap<String, u32>) {}
    /// Stops a running download; its `.crdownload` part is removed by the
    /// engine. The default does nothing (engines without downloads).
    fn cancel_download(&mut self, _id: DownloadId) {}
    /// Takes the view's page out of HTML fullscreen.
    fn exit_fullscreen(&mut self, _view: ViewId) {}
    /// Runs `command` on the view's focused frame.
    fn edit(&mut self, _view: ViewId, _command: EditCommand) {}
    /// Downloads `url` as the page's own save would; it comes back as a
    /// [`Request::Download`].
    fn save(&mut self, _view: ViewId, _url: &str) {}
    /// Fetches the image at `url` for the clipboard ([`EngineEvent::ImagePng`]).
    fn copy_image(&mut self, _view: ViewId, _url: &str, _id: u32) {}
    /// The same without cookies, for an address the page named itself: a
    /// signed-in picture of another site must not reach the clipboard.
    fn copy_picture(&mut self, _view: ViewId, _url: &str, _id: u32) {}
    /// A small decode of the image at `url` by the view's renderer, without
    /// cookies; the answer comes as [`EngineEvent::Thumbnail`] with `id`.
    fn thumbnail(&mut self, _view: ViewId, _url: &str, _id: u32) {}
    /// Asks the resolver for the originals of the picture at `url`; the
    /// answer comes as one [`EngineEvent::Resolved`] with the returned number.
    /// It always comes, but from a resolver that hangs or cannot open only
    /// after 5 to 20 s: a caller in a hurry keeps its own clock. 0 is no
    /// question: nothing will come (an engine without a resolver).
    fn resolve(&mut self, _url: &str) -> u32 {
        0
    }
    /// Fetches the picture at `url`, which a page may have chosen, and has a
    /// confined renderer decode it: `https` and public hosts only, redirects
    /// too, without cookies. The answer comes as one
    /// [`EngineEvent::Sampled`] with the returned number, `within` the time
    /// given while the engine is drained. 0: nothing will come (an engine
    /// that samples nothing).
    fn sample(&mut self, _url: &str, _within: std::time::Duration) -> u32 {
        0
    }
    /// Stops sample `id`, which then gives no event.
    fn forget_sample(&mut self, _id: u32) {}
    /// Runs `script` in Berilo's isolated world of the view's pages from now
    /// on, the one it shows included. Once per feature; also for a view that
    /// has no page yet.
    fn world(&mut self, _view: ViewId, _script: &berilo_world::Script) {}
    /// Takes a PNG of the view's whole page, what is outside the view
    /// included, up to [`berilo_world::HEIGHT_MAX`] pixels; it comes as one
    /// [`EngineEvent::Captured`].
    ///
    /// # Errors
    ///
    /// Nothing will come: [`berilo_world::CaptureError::Busy`] while another
    /// one is under way, in any window.
    fn capture(&mut self, _view: ViewId) -> Result<(), berilo_world::CaptureError> {
        Err(berilo_world::CaptureError::Failed)
    }
    /// Nothing comes of the screenshot under way.
    fn cancel_capture(&mut self, _view: ViewId) {}
    /// Ends [`Engine::world`] for a feature: no later document runs its
    /// script and nothing of it is heard. Where it runs it is not stopped.
    fn world_off(&mut self, _view: ViewId, _feature: berilo_world::Feature) {}
    /// Sends a text to a feature's script in the document `frame` of a
    /// [`EngineEvent::World`], waiting there while it navigates; `false` when
    /// that document is gone or has no more room for what waits. Never a
    /// secret: a page might read it (threat model 6.7).
    fn world_send(
        &mut self,
        _view: ViewId,
        _frame: berilo_world::FrameId,
        _feature: berilo_world::Feature,
        _text: &str,
    ) -> bool {
        false
    }
    /// [`Engine::world_send`], in the place of what of that feature still
    /// waits in the document.
    fn world_send_anew(
        &mut self,
        _view: ViewId,
        _frame: berilo_world::FrameId,
        _feature: berilo_world::Feature,
        _text: &str,
    ) -> bool {
        false
    }
    /// The person pressed Berilo's own control to float the video of `frame`, a
    /// document whose [`berilo_world::Feature::Float`] script spoke: its page
    /// is lent that press, for this one call. Never for anything else a page
    /// or a script says (threat model 6.13).
    fn world_float(
        &mut self,
        _view: ViewId,
        _frame: berilo_world::FrameId,
    ) -> berilo_world::Pressed {
        berilo_world::Pressed::Gone
    }
    /// Reads what the site of the view's top page stored about consent; the
    /// answer comes as one [`EngineEvent::Consent`] with `id`.
    fn read_consent(&mut self, _view: ViewId, _id: u32) {}
    /// Translates `batch` by `route`, on this machine, in a confined view
    /// without network. Batches go one after another, each block coming back as
    /// it is ready ([`EngineEvent::Translated`]) until the batch's end, which
    /// always comes unless it is stopped. The models are asked for with
    /// [`EngineEvent::ModelWanted`]. Batch 0: nothing will come (an engine that
    /// translates nothing).
    fn translate(&mut self, _route: Route, _batch: Batch) -> BatchId {
        BatchId(0)
    }
    /// Nobody waits for `batch` any more: it gives no more events.
    fn stop_translating(&mut self, _batch: BatchId) {}
    /// The files of a model the translator asked for; `None` when they cannot
    /// be read, which ends every batch that needs it. Dropped when it waits for
    /// none or another.
    fn hand_model(&mut self, _model: &'static Model, _files: Option<ModelFiles>) {}
    /// What happened since the last call, oldest first.
    fn drain(&mut self) -> Vec<EngineEvent>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_picture_is_bounded_in_pixels_and_on_screen() {
        let px = |w: u32, h: u32| vec![7; (w * h * 4) as usize];
        let small = drag_image(px(20, 10), (20, 10), (10, 5), (4, 2));
        assert_eq!(
            small.map(|i| (i.pixels, i.size, i.hotspot, i.rgba.len())),
            Some(((20, 10), (10, 5), (4, 2), 800))
        );
        let big = drag_image(px(1600, 300), (1600, 300), (800, 150), (400, 900));
        assert_eq!(
            big.map(|i| (i.pixels, i.size, i.hotspot, i.rgba.len())),
            Some(((400, 75), (512, 96), (256, 96), 400 * 75 * 4))
        );
        assert!(drag_image(px(2, 2), (2, 3), (2, 2), (0, 0)).is_none());
        assert!(drag_image(Vec::new(), (0, 0), (1, 1), (0, 0)).is_none());
        assert!(drag_image(px(2, 2), (2, 2), (0, 2), (0, 0)).is_none());
    }

    #[test]
    fn a_favicon_is_taken_only_within_its_bounds() {
        let px = |w: usize, h: usize| vec![0; w * h * 4];
        assert_eq!(
            favicon_pixels(16, 16, px(16, 16)).map(|f| f.1),
            Some((16, 16))
        );
        assert_eq!(
            favicon_pixels(256, 1, px(256, 1)).map(|f| f.1),
            Some((256, 1))
        );
        assert!(favicon_pixels(257, 1, px(257, 1)).is_none());
        assert!(favicon_pixels(0, 16, Vec::new()).is_none());
        assert!(favicon_pixels(-1, 16, px(1, 16)).is_none());
        assert!(favicon_pixels(16, 16, px(16, 15)).is_none());
    }
}
