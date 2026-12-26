//! The engine seam: what Berilo asks of a browser engine (views, navigation,
//! input, the closed set of DevTools calls) and what it hears back.

use std::path::PathBuf;

/// One browser view (a tab's page, a glance, DevTools). Never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ViewId(pub u64);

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
    /// The page started or stopped playing sound.
    Audio {
        view: ViewId,
        playing: bool,
    },
    Cursor {
        view: ViewId,
        cursor: Cursor,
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
    /// The top frame committed a document; `error` when its connection's
    /// certificate has an error the person passed. Chromium keeps that pass
    /// for the whole profile, so a second tab on the host reports it too
    /// without asking (5.4: no fill, the bar stays red).
    CertState {
        view: ViewId,
        error: bool,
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
    /// The image [`Engine::copy_image`] asked for, as the PNG CEF encoded
    /// from its own bitmap.
    ImagePng {
        view: ViewId,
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
    },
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

/// Who resolves names. A provider gets them over HTTPS, which also lets
/// Chromium hide the host in the handshake (ECH) on sites that publish a key.
/// It is the only resolver then: names only the local network knows fail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SecureDns {
    #[default]
    System,
    Cloudflare,
    Quad9,
    Mullvad,
}

impl SecureDns {
    /// The provider's RFC 8484 template, `None` for the system resolver.
    pub fn template(self) -> Option<&'static str> {
        match self {
            SecureDns::System => None,
            SecureDns::Cloudflare => Some("https://chrome.cloudflare-dns.com/dns-query"),
            SecureDns::Quad9 => Some("https://dns.quad9.net/dns-query"),
            SecureDns::Mullvad => Some("https://dns.mullvad.net/dns-query"),
        }
    }
}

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
    #[error("the address is not https")]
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
    /// The data session of the profile kept in `profile_dir`.
    fn data_session(&mut self, profile_dir: &std::path::Path) -> Result<DataSession, EngineError>;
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
    /// Starts a DevTools call; its result comes as [`EngineEvent::Cdp`] with
    /// the returned number.
    fn cdp(&mut self, view: ViewId, call: CdpCall) -> u32;
    fn answer(&mut self, request: RequestId, answer: Answer);
    /// Stops a running download; its `.crdownload` part is removed by the
    /// engine. The default does nothing (engines without downloads).
    fn cancel_download(&mut self, _id: DownloadId) {}
    /// Runs `command` on the view's focused frame.
    fn edit(&mut self, _view: ViewId, _command: EditCommand) {}
    /// Downloads `url` as the page's own save would; it comes back as a
    /// [`Request::Download`].
    fn save(&mut self, _view: ViewId, _url: &str) {}
    /// Fetches the image at `url` for the clipboard ([`EngineEvent::ImagePng`]).
    fn copy_image(&mut self, _view: ViewId, _url: &str) {}
    /// What happened since the last call, oldest first.
    fn drain(&mut self) -> Vec<EngineEvent>;
}

#[cfg(test)]
mod tests {
    use super::*;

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
