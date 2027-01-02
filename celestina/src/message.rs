//! What reaches the event loop from the shell's workers.
//!
//! Every provider runs on its own thread and publishes typed values through
//! the loop's `celestina_wayland::Sender<Message>`; the loop is the only place
//! that touches a surface (design §5.1). A variant arrives with the piece that
//! owns its type: the command verbs came with the command surface
//! (`command.rs`) and the tray's news with the tray host (CEL-1-G);
//! notifications come with CEL-1-F and the desktop index with CEL-1-E. The
//! launcher's close and a banner's request for the Notifications page are the
//! messages the app sends itself (see [`Message::LauncherClosed`] and
//! [`Message::OpenNotificationsPage`]).

use celestina_core::desktop_entry::DesktopEntry;
use celestina_wayland::{OutputId, SurfaceId};

use crate::command::Verb;
use crate::launcher::{search::files::FilesNews, Switch};
use crate::providers::niri::{NiriModel, NiriRequest};
use crate::providers::niri_move::MoveEvent;
use crate::providers::notifications::NotificationsEvent;

/// One value a worker hands to the event loop.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// The compositor's reduced state, sent whole whenever it changed (at most
    /// once per coalescing window), and empty when the connection is lost.
    Niri(NiriModel),
    /// The active binding mode, from the author's niri, sent at once; `None`
    /// when there is none, also when the stream ended during one (CEL-D-033).
    NiriMode(Option<String>),
    /// A window is dragged, from the author's niri, sent at once (CEL-D-050).
    NiriMove(MoveEvent),
    /// Whether niri takes the drop areas: `false` from one that cannot read
    /// them (CEL-D-050).
    NiriDropAreas(bool),
    /// The suite's appearance file changed: reduced motion, text scale and
    /// the liquid material.
    /// Boxed: the material is the largest payload any message carries.
    Look(Box<celestina_settings::look::Look>),
    /// A compositor request was refused because the request queue was full or
    /// its worker had stopped; the loop shows the failure instead of queueing.
    NiriRequestRefused(NiriRequest),
    /// Melibea's answer to `VeilOut` (CEL-D-040): `true` if it handled it,
    /// `false` for a refusal, a niri without the veil, or no answer within
    /// the bound.
    VeilAnswered(bool),
    /// The wait for the veil before a power off, a reboot or a log out may be
    /// over (CEL-D-040): the energy handle's timer.
    PowerDue,
    /// A verb of `org.celestina.Shell1`, from the bus worker.
    Command(Verb),
    /// The session's applications the launcher offers, from the desktop
    /// index's worker, whenever they changed.
    DesktopIndex(Vec<DesktopEntry>),
    /// The launcher on `surface` of `output` closed during an input call,
    /// which cannot destroy a surface; the app posts this to itself and
    /// destroys it here, then runs the `switch` that was chosen, if any
    /// (opening an Island page needs the Island's surface, which an input
    /// call cannot reach either).
    LauncherClosed {
        surface: SurfaceId,
        output: OutputId,
        switch: Option<Switch>,
    },
    /// The files search's answer to a query of the open launcher, from its
    /// worker; the launcher keeps it only if it is the latest query's.
    LauncherFiles { search: u64, news: FilesNews },
    /// Who serves notifications, and the notification server's state.
    Notifications(NotificationsEvent),
    /// A banner on this output was clicked without a default action: its
    /// Island opens the Notifications page. Sent by the loop to itself.
    OpenNotificationsPage(OutputId),
    /// The panel drew the Island this notices surface holds: the surface
    /// draws it again. Sent by the loop to itself, as a frame controls only
    /// its own surface.
    NoticeRow(SurfaceId),
    /// An Island's page opened or closed: the notices look again (a surface
    /// yields to a page that opened; a card goes back to the surface when its
    /// page closes). Sent by the loop to itself.
    PagesChanged,
    /// The notices surface drew its first frame: the panel of its output
    /// lends its capsule. Posted by the loop to itself, because a frame
    /// controls only its own surface.
    NoticeLend(SurfaceId),
    /// The notices surface is back at rest: the panel takes its capsule
    /// back, then posts [`Message::NoticeRelease`].
    NoticeRest(SurfaceId),
    /// The turn after the capsule came back: the notices surface goes
    /// unless something arrived meanwhile.
    NoticeRelease(SurfaceId),
    /// The tray host's news: the watcher's owner, the items, an item's menu.
    Tray(crate::tray::TrayEvent),
    /// The shell's own entry (hide or show) was chosen in the menu of this
    /// tray item; the app writes `bar.tray_hidden`.
    TrayShellEntry(crate::tray::ItemId, crate::tray::menu::ShellEntry),
    /// The window of this surface still waits for the menu of this tray item,
    /// but another output asked for a menu first-come and took the one
    /// request the app keeps: the window gets the shell's entry alone, or
    /// closes. Sent by the loop to itself, as an action cannot reach another
    /// surface.
    TrayMenuStranded(SurfaceId, crate::tray::ItemId),
    /// The wallpaper worker's news: a decoded picture, a fallback, a failure,
    /// an output another client holds, the folder's names.
    Wallpaper(crate::providers::wallpaper::WallpaperEvent),
    /// `shell.json` changed on disk (another program, or the shell's own
    /// write coming back): the value now in it, read off the loop's thread.
    /// Boxed: the whole settings, bar layout included, would size every
    /// message.
    ShellSettings(Box<crate::providers::settings::ShellRead>),
    /// News from the energy workers: idle, caffeine, night light, session.
    Energy(crate::energy::EnergyEvent),
    /// The polkit agent's news (CEL-2-I): a request admitted or ended, the
    /// registration's state. Request ids and endings only: a cookie or a
    /// secret never travels in a `Message` (design N-2).
    Polkit(crate::providers::polkit::PolkitEvent),
    /// What request `id`'s helper conversation said: PAM's prompt or words,
    /// a wrong answer, or the end (CEL-2-I). PAM's text only: the answer
    /// travels the other way, moved into the helper's thread, never in a
    /// message.
    PolkitHelper {
        id: celestina_shell::polkit::RequestId,
        event: crate::providers::polkit::helper::HelperEvent,
    },
    /// Bring the `polkit` duty to what the settings in force say: the loop
    /// posts it to itself once the shell has started, when the duty is on at
    /// start (the launcher exists only inside the loop's setup).
    PolkitApply,
    /// A prompt ended during an input or frame call, which can neither
    /// destroy a surface nor map the next prompt; the app posts this to
    /// itself and finishes the work here (as for [`Message::LauncherClosed`]).
    PolkitSettle,
    /// The keyring prompter's news (CEL-I-047): a prompt to show or take
    /// down, where the worker stands with the prompter's name. Never a
    /// secret: the password travels the other way, moved into the worker,
    /// and the prompt's text is the daemon's, sanitised. `generation` names
    /// the worker's launch: a switched-off worker's news is dropped.
    Keyring {
        generation: u64,
        event: Box<crate::providers::keyring::KeyringEvent>,
    },
    /// Bring the `keyring` duty to what the settings in force say: the loop
    /// posts it to itself once the shell has started, when the duty is on at
    /// start. Never a secret.
    KeyringApply,
    /// A keyring prompt ended during an input or frame call, which can
    /// neither destroy a surface nor map the next prompt; the app posts this
    /// to itself and finishes the work here. Never a secret.
    KeyringSettle,
    /// The portal access backend's news (CEL-I-071): a request to show or
    /// take down, where the worker stands with its name. The request's text
    /// is the caller's, sanitised and bounded. `generation` names the
    /// worker's launch: a switched-off worker's news is dropped.
    Access {
        generation: u64,
        event: Box<crate::providers::access::AccessEvent>,
    },
    /// Bring the `access` duty to what the settings in force say: the loop
    /// posts it to itself once the shell has started, when the duty is on at
    /// start.
    AccessApply,
    /// An access card ended during an input or frame call, which can neither
    /// destroy a surface nor map the next card; the app posts this to itself
    /// and finishes the work here.
    AccessSettle,
    /// The NetworkManager secret agent's news (CEL-I-072): a request to show
    /// or withdraw, where the agent stands. The request's text is
    /// NetworkManager's, sanitised and bounded. `generation` names the
    /// worker's launch: a switched-off worker's news is dropped.
    NmAgent {
        generation: u64,
        event: Box<crate::providers::nm_agent::NmAgentEvent>,
    },
    /// Bring the `nm_secrets` duty to what the settings in force say: posted
    /// once the shell has started, when the duty is on at start.
    NmAgentApply,
    /// A NetworkManager secret card ended during an input or frame call,
    /// which can neither destroy a surface nor map the next card.
    NmAgentSettle,
    /// The system monitor's reading, or `None` once when its counters can no
    /// longer be read.
    Sysmon(Option<crate::providers::sysmon::SysReading>),
    /// The weather worker's reading, or `None` once when it is withdrawn (no
    /// location, or the last reading stopped being fresh).
    Weather(Option<crate::providers::weather::WeatherReading>),
    /// The updates worker's new snapshot of the pending updates, or that
    /// `checkupdates` is not there (CEL-I-043).
    Updates(crate::providers::updates::UpdatesEvent),
    /// Turmalina's devices as the peripherals worker last read them; empty
    /// while the daemon is absent (TUR-1).
    Peripherals(Vec<crate::peripherals::Peripheral>),
    /// The place search worker's answer to a search the Island asked for.
    Places(crate::providers::places::Answer),
    /// The place picked on the Island (or none: the place removed): the
    /// loop writes it to `shell.json` and the weather worker follows.
    PlaceChosen(Option<celestina_settings::shell_file::Location>),
    /// A live activity's button moved its kind to another place (CEL-D-049):
    /// the loop writes it to `shell.json`.
    LivePlace(celestina_shell::live::Kind, celestina_shell::live::Place),
    /// A job has run long enough to be a live activity: the loop reads the
    /// sources again.
    LiveDue,
    /// News from the restart worker (CEL-D-050): what can be offered, or a
    /// press it checked again.
    Restart(crate::providers::restart::RestartEvent),
    /// Calisto's link, scan or sensors changed (CEL-D-050): the loop reads
    /// them again.
    Calisto,
    /// What became of the scan the shell asked Calisto for of this path.
    ScanAsked(std::path::PathBuf, crate::providers::calisto::Asked),
    /// What a look at the files of the Island's tray saw (CEL-D-050).
    Files(crate::providers::file_look::FilesEvent),
    /// News from the clipboard worker: the latest rows (previews only), the
    /// pause state, a refusal. Tagged with the worker's generation.
    Clipboard(crate::clipboard::ClipboardMessage),
    /// News from the connectivity workers: network, Bluetooth, power, and
    /// what became of a request.
    Connectivity(crate::connectivity::ConnectivityEvent),
    /// A default audio device's level, from the audio worker; `None` is no
    /// reading, never 0 %.
    Audio(crate::providers::audio::AudioEvent),
    /// The applications recording an input device, when they change.
    AudioCaptures(Vec<celestina_shell::audio::Capture>),
    /// The audio graph (devices and playback streams) from the audio worker,
    /// published only while a consumer holds its gate and only when it
    /// changed.
    AudioGraph(celestina_shell::audio::AudioGraph),
    /// A monitor's brightness, from the brightness workers; `None` is
    /// unknown, never 0 %.
    Brightness(crate::providers::brightness::BrightnessEvent),
    /// The slider sheet opened or closed: the display shows nothing of the
    /// kinds it drives while it is open, nor the levels it asked for that
    /// arrive after it closed. Posted by the loop to itself, because an
    /// input call controls only its own surface.
    OsdSuppressed(crate::osd::Suppression),
    /// Close the level sheet of this surface's Island: another
    /// output opened its own, and an input call controls only its own
    /// surface.
    CloseLevelSheet(celestina_wayland::SurfaceId),
    /// One of the on-screen display's timers came due (posted by its
    /// calloop timer, which has no `RuntimeCtl`).
    Osd(crate::osd::OsdTick),
    /// Melibea's news (the minimised windows), stamped with the run of the
    /// worker that sent it. Boxed like the settings: it would size every
    /// message.
    Melibea(Box<crate::bubbles::BubblesNews>),
    /// Magnetita's news (the phone), stamped with the run of the worker that
    /// sent it.
    Phone(Box<crate::phone::PhoneNews>),
    /// The removable storage worker's news, stamped with its run (CEL-I-044).
    Storage(Box<crate::storage::StorageNews>),
    /// News from the media worker: the players, a cover, the bus lost.
    Media(crate::media::MediaEvent),
    /// What Selenita publishes of its recording changed (the recording
    /// capsule's watcher).
    Recording(crate::recording::Published),
    /// News for the session lock's policy: from the idle chain, or from the
    /// lock's workers stamped with their run.
    Lock(crate::lock::LockMessage),
    /// The capture worker's reply to one request, tagged with the overview's
    /// opening: the preview of the output the panel opens on (the whole
    /// output, shrunk), or why there is none (CEL-2-L).
    Captured(crate::capture::CaptureReply),
    /// How light the background under an opening menu is, or that it could
    /// not be known, tagged with the opening that asked (CEL-D-056).
    MenuInk(crate::capture::ink::InkReply),
    /// One window's picture for the mini mission control, from the
    /// window-shot worker, tagged with the menu's opening (CEL-D-023).
    WindowShot(crate::capture::windows::ShotReply),
    /// One baked picture of a minimized window, from the window-shot worker,
    /// tagged with the kept windows' generation (CEL-D-030).
    ShelfShot(crate::capture::windows::ShelfReply),
    /// A mini mission control holding window pictures has left the screen, or
    /// a kept window's thumbnail has faded, by now: the pictures are settled again
    /// (CEL-D-023, CEL-D-031), with or without a frame.
    WindowShotsDue,
    /// Frames asked for during a frame or an input call (the kept windows', the
    /// storage sheet's), which reaches only its own surface; the app posts
    /// this to itself.
    ShelfRedraw(Vec<SurfaceId>),
    /// The stack of the Island on this surface was pressed: the kept windows'
    /// thumbnails open, or close (CEL-D-049).
    KeptOpen(SurfaceId),
    /// The niri config's key bindings, read once as the Shortcuts mode opened,
    /// tagged with the overview's opening (CEL-2-L).
    KeybindsLoaded {
        generation: u64,
        keybinds: crate::providers::keybinds::Keybinds,
    },
    /// The niri config's key bindings, read for the keymap dot's `generation`
    /// as a binding mode started or changed (CEL-D-033).
    KeymapLoaded {
        generation: u64,
        keybinds: crate::providers::keybinds::Keybinds,
    },
    /// The keymap surface faded out during a frame, which cannot destroy its
    /// own surface; the app posts this to itself and destroys it here.
    KeymapGone(SurfaceId),
    /// The overview on `surface` closed during an input call, which cannot
    /// destroy a surface; the app posts this to itself and destroys it here.
    OverviewClosed { surface: SurfaceId },
    /// The timer of the numbered wait for the capture's reply fired: the
    /// panel opens with geometry only if it still waits.
    OverviewCaptureTimeout(u64),
    /// An Island started or stopped showing something (or a catcher's
    /// output went): the loop maps or destroys the catchers to match. An
    /// input or frame call cannot create a surface, so the app posts this to
    /// itself.
    SyncCatchers,
    /// A press on this catcher: the Island it serves closes what it shows.
    CatcherPress(SurfaceId),
    /// The force-close worker ended, refused or failed to end the process of
    /// the unresponsive notice `key` (CEL-I-045).
    ForceClosed {
        key: celestina_shell::unresponsive::HungKey,
        outcome: celestina_shell::unresponsive::ForceOutcome,
    },
}
