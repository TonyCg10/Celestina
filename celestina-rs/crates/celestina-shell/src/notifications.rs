// Copied from `celestina-rs/crates/celestina-shell-core/src/notifications.rs`
// at 7175df087e4f2c7dda33e6ca3dfc05d0e3926ce9, adapted: `bounded` and
// `MAX_TEXT_UNITS` come from `crate::bounded` (the `snapshot` envelope is not
// copied), and the prose about the Qt host's frame is restated for the
// in-process shell.

//! What the session's applications are trying to tell the person, and for how
//! long.
//!
//! This is the whole freedesktop notification server except the bus: identity
//! and replacement, when something stops being shown, which actions exist, what
//! the server admits it can do, and how much of any of it is kept. A server
//! around this only marshals a method call into [`Incoming`] and a decision back
//! out.
//!
//! Two things shape every rule here.
//!
//! A notification is **untrusted input from any application on the session**.
//! Text arrives from a program that may be broken or hostile, so summary, body,
//! action labels, icon and application names are bounded before anything can
//! show them, and an image hint is a *description to be checked* rather than
//! bytes to be believed. Nothing here decodes an image.
//!
//! And a notification is **a claim about time**. The specification lets a
//! producer ask for a timeout, ask for the server's default, or ask to stay
//! forever; a person needs the last of those to be rare and the critical ones to
//! survive. Time arrives as a millisecond stamp, so every expiry rule is
//! testable without a clock.

use crate::{
    bounded::{bounded, MAX_TEXT_UNITS},
    media::cover_url_path,
    notification_picture::Pixels,
};
use celestina_core::live_hint;

/// How many notifications may be live at once. The stack shows edges at rest
/// and, hovered, as many as fit the output and a count of the rest, so this
/// only bounds memory.
pub const MAX_VISIBLE: usize = 50;
/// How many are remembered after they stop being shown. History is a
/// convenience, not an archive: this shell does not persist it across sessions.
pub const MAX_HISTORY: usize = 50;
pub const MAX_APP_NAME_CHARS: usize = 64;
pub const MAX_SUMMARY_CHARS: usize = 120;
/// A body is free text from another process, so it is bounded by the one
/// field bound every such text obeys. Deriving it from that bound, rather than
/// choosing a second number, is what keeps a body from ever being the one field
/// longer than the rest of the shell expects.
pub const MAX_BODY_CHARS: usize = MAX_TEXT_UNITS;
pub const MAX_ICON_CHARS: usize = 256;
/// Actions are buttons on a toast. More than this is a menu nobody asked for.
pub const MAX_ACTIONS: usize = 4;
pub const MAX_ACTION_KEY_CHARS: usize = 64;
pub const MAX_ACTION_LABEL_CHARS: usize = 48;

/// How long a notification stays when its producer asked for the server's
/// default. Critical is not in this list on purpose: see [`Urgency`].
const DEFAULT_LOW_MS: u64 = 5_000;
const DEFAULT_NORMAL_MS: u64 = 10_000;
/// The longest a producer may pin something on screen. A program asking for an
/// hour is either broken or helping itself to the session's attention; it gets
/// a long time, not an unbounded one.
pub const MAX_TIMEOUT_MS: u64 = 60_000;

/// The buttons a live activity shows.
pub const MAX_LIVE_BUTTONS: usize = 2;
pub const MAX_LIVE_LABEL_CHARS: usize = 24;
/// The action a click on the notice itself stands for; it is no button.
const DEFAULT_ACTION: &str = "default";
/// How long a progress that no sender vouches for lasts after its last update,
/// until [`Notifications::set_progress_idle`] says otherwise.
const DEFAULT_PROGRESS_IDLE_MS: u64 = 120_000;

/// How much the person is expected to care, as the producer sees it.
///
/// Critical never expires on its own. That is the specification's convention and
/// the only part of urgency this server treats as a rule rather than a hint: a
/// critical notification is dismissed by a person or by the program that raised
/// it, never by a timer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    Low,
    // A producer that says nothing usable about urgency means this one.
    #[default]
    Normal,
    Critical,
}

impl Urgency {
    /// Reads the `urgency` hint's byte. Anything that is not 0, 1 or 2 is
    /// normal: an unreadable hint is not a reason to shout or to whisper.
    #[must_use]
    pub fn from_hint(value: u8) -> Self {
        match value {
            0 => Self::Low,
            2 => Self::Critical,
            _ => Self::Normal,
        }
    }

    fn default_timeout_ms(self) -> Option<u64> {
        match self {
            Self::Low => Some(DEFAULT_LOW_MS),
            Self::Normal => Some(DEFAULT_NORMAL_MS),
            Self::Critical => None,
        }
    }
}

/// Where a notification's picture would come from, once somebody has checked it.
///
/// The producer's references are a bounded name or path, or pixels the layer
/// with the bytes in its hands already checked and scaled. `None` is the
/// honest answer for anything unrecognized. The last two variants are never
/// read from a producer: the drawing layer answers with them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Image {
    /// A themed icon name, as `app_icon` or the `image-path` hint gives it.
    Name(String),
    /// An absolute path or `file:` URI the producer pointed at.
    Path(String),
    /// The producer's picture, decoded.
    Pixels(Pixels),
    /// The drawing layer's uploaded texture of a picture, by its number.
    Texture(u32),
    /// The icon file an installed application's desktop entry names.
    File(std::path::PathBuf),
}

impl Image {
    /// Reads one image reference, or nothing when it cannot be one.
    ///
    /// A relative path is refused: a server resolving one would be resolving it
    /// against its own working directory, which is not where the producer meant.
    #[must_use]
    pub fn read(reference: &str) -> Option<Self> {
        let reference = reference.trim();
        if reference.starts_with("file://") {
            // Percent-encoding spends up to three characters on a byte.
            if reference.len() > MAX_ICON_CHARS * 4 {
                return None;
            }
            let path = cover_url_path(reference)?
                .into_os_string()
                .into_string()
                .ok()?;
            return (path.chars().count() <= MAX_ICON_CHARS).then_some(Self::Path(path));
        }
        if reference.is_empty() || reference.chars().count() > MAX_ICON_CHARS {
            return None;
        }
        if reference.starts_with('/') {
            return Some(Self::Path(reference.to_owned()));
        }
        // An icon name is a name: no separators, no traversal, nothing that
        // could be read as a path by whoever resolves it later.
        let usable = reference
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !reference.contains("..");
        usable.then(|| Self::Name(reference.to_owned()))
    }
}

/// Which part of the shell raised a notice of its own.
///
/// One variant per producer; later units add more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeSource {
    Polkit,
    /// Removable storage (CEL-I-044): one notice per drive.
    Storage,
    /// A window that stopped answering the compositor (CEL-I-045).
    Unresponsive,
    /// What the Bluetooth agents refused while the session was locked and
    /// the files received (BT-1).
    Bluetooth,
}

/// The tone of a shell notice's icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconRole {
    Warning,
    Danger,
}

/// The identity of a shell notice: its producer and a slot that tells two
/// notices of one producer apart (a device, a window).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ShellOrigin {
    pub source: NoticeSource,
    pub slot: u64,
}

/// Who posted a notification: a client over the bus, or the shell itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Origin {
    /// A `Notify` call from the bus.
    #[default]
    Bus,
    /// A producer inside the shell, answered through events, not the bus.
    Shell(ShellOrigin),
}

/// How a button is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionStyle {
    #[default]
    Neutral,
    Danger,
}

/// One button a producer offered. The key is what is sent back when it is
/// pressed; the label is what a person reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub key: String,
    pub label: String,
    /// Drawn as danger only for a shell notice that asked for it.
    pub style: ActionStyle,
}

/// A `Notify` call, before any of it is believed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Incoming {
    pub app_name: String,
    /// The id to replace, or 0 for a new notification.
    pub replaces_id: u32,
    pub app_icon: String,
    pub summary: String,
    pub body: String,
    /// The flat `[key, label, key, label, ...]` list the bus carries.
    pub actions: Vec<String>,
    pub urgency: Urgency,
    /// The `image-path` hint, when there was one.
    pub image: Option<String>,
    /// The `image-data` pixels, or the decoded `image-path` file.
    pub picture: Option<Pixels>,
    /// The decoded `app_icon` file.
    pub icon_picture: Option<Pixels>,
    /// The old `icon_data` pixels, the last picture tried.
    pub last_picture: Option<Pixels>,
    /// The `desktop-entry` hint.
    pub desktop_entry: Option<String>,
    /// The `value` hint: how far the work it reports has got.
    pub progress: Option<i64>,
    /// The `transient` hint: it is not kept in the history.
    pub transient: bool,
    /// The [`live_hint::HINT`] hint: it is an activity, with a progress or not.
    pub live: bool,
    /// The `resident` hint: pressing an action does not close it.
    pub resident: bool,
    /// It carries `x-canonical-private-synchronous`: the level of a volume or
    /// a brightness, whose `value` is no work in progress.
    pub synchronous: bool,
    /// The unique bus name that sent it.
    pub sender: Option<String>,
    /// -1 for the server's default, 0 to stay until dismissed, else
    /// milliseconds.
    pub expire_timeout: i32,
    /// Who posts it. A `Shell` origin replaces its own live notice in place.
    pub origin: Origin,
    /// The action key drawn as danger; honoured only for a `Shell` origin.
    pub danger: Option<String>,
    /// A spinner replaces the buttons; honoured only for a `Shell` origin.
    pub busy: bool,
    /// The tone the icon is drawn in; honoured only for a `Shell` origin.
    pub icon_role: Option<IconRole>,
}

/// One notification as this server holds it: bounded, identified, and with its
/// deadline already decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: u32,
    pub app_name: String,
    pub summary: String,
    pub body: String,
    /// The message's picture: the pixels, else the `image-path` hint, else
    /// `app_icon`.
    pub image: Option<Image>,
    /// The application's own icon, for when [`Self::image`] cannot be drawn.
    pub app_icon: Option<Image>,
    /// The `icon_data` pixels, drawn when neither of the above can be.
    pub last_picture: Option<Image>,
    /// The application's desktop entry id, as the producer gave it.
    pub desktop_entry: Option<String>,
    pub actions: Vec<Action>,
    pub urgency: Urgency,
    /// Percent, when the producer reports a work in progress.
    pub progress: Option<u8>,
    /// Gone for good once it ends: never in the history.
    pub transient: bool,
    /// Its producer declared it an activity. See [`Self::is_live`].
    pub live: bool,
    /// Pressing one of its actions does not close it.
    pub resident: bool,
    /// Its value is a level, not a work in progress.
    pub synchronous: bool,
    /// Who declared it an activity: it ends when this name leaves the bus.
    /// `None` for any other notice.
    pub sender: Option<String>,
    /// When it arrived. An update of a live activity keeps it.
    pub posted_ms: u64,
    /// When its producer last sent it.
    pub updated_ms: u64,
    /// When it stops being shown, or `None` when only a person ends it.
    pub expires_at_ms: Option<u64>,
    /// Whether the person has seen it since it arrived.
    pub read: bool,
    /// Who posted it.
    pub origin: Origin,
    /// Whether a spinner stands in for the buttons. Always false for a bus
    /// notice.
    pub busy: bool,
    /// The tone of the icon. Always `None` for a bus notice.
    pub icon_role: Option<IconRole>,
}

impl Notification {
    /// Whether it is an activity, which only the Island shows, instead of a
    /// message: its producer says so, or it reports an unfinished work. A
    /// transient or synchronous value is a level, not a work, and a critical
    /// one ("battery at 5 %") is a message the person must see.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live
            || (self.progress.is_some_and(|percent| percent < 100)
                && self.urgency != Urgency::Critical
                && !self.transient
                && !self.synchronous)
    }

    /// The actions a live activity shows as buttons: the first
    /// [`MAX_LIVE_BUTTONS`], without the one a click on the notice stands for.
    pub fn live_buttons(&self) -> impl Iterator<Item = &Action> {
        self.actions
            .iter()
            .filter(|action| !self.busy && action.key != DEFAULT_ACTION)
            .take(MAX_LIVE_BUTTONS)
    }

    /// Whether this action key is one the producer actually offered. A busy
    /// notice offers none: its work is under way and nothing can be pressed.
    #[must_use]
    pub fn offers(&self, key: &str) -> bool {
        !self.busy && self.actions.iter().any(|action| action.key == key)
    }

    /// Whether eviction at [`MAX_VISIBLE`] should spare it in the first
    /// pass: critical, an activity still running (evicted, nothing would
    /// bring it back), or a shell notice that stays until its producer ends
    /// it.
    fn is_sticky(&self) -> bool {
        self.urgency == Urgency::Critical
            || self.is_live()
            || (matches!(self.origin, Origin::Shell(_)) && self.expires_at_ms.is_none())
    }
}

/// Why a notification stopped being shown, in the specification's own numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseReason {
    Expired = 1,
    Dismissed = 2,
    Requested = 3,
    Undefined = 4,
}

/// What the server owes the bus after one notification ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    pub id: u32,
    pub reason: CloseReason,
}

/// A millisecond clock that can be held still.
///
/// While the pointer rests on the banner stack nothing should expire, so the
/// notification worker reads time through this instead of the real clock:
/// logical time is real time minus every moment spent paused. It never reads
/// the system clock itself; the caller passes real milliseconds in, which keeps
/// the rule testable.
#[derive(Clone, Copy, Debug, Default)]
pub struct PausableClock {
    /// Total real milliseconds spent paused so far.
    paused_total_ms: u64,
    /// The real stamp the current pause began at, while paused.
    paused_since_ms: Option<u64>,
    /// The latest logical time handed out, so it never goes backwards.
    latest_ms: u64,
}

impl PausableClock {
    /// A running clock whose logical time starts at the real time given.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The logical time at this real stamp. Frozen while paused, and never
    /// less than a value returned before.
    pub fn now_ms(&mut self, real_ms: u64) -> u64 {
        let effective_real = self.paused_since_ms.unwrap_or(real_ms);
        let logical = effective_real.saturating_sub(self.paused_total_ms);
        self.latest_ms = self.latest_ms.max(logical);
        self.latest_ms
    }

    /// Pauses or resumes at this real stamp. Pausing while paused, or resuming
    /// while running, changes nothing.
    pub fn set_paused(&mut self, real_ms: u64, paused: bool) {
        match (paused, self.paused_since_ms) {
            (true, None) => {
                // Remember where logical time stands before freezing it.
                let _ = self.now_ms(real_ms);
                self.paused_since_ms = Some(real_ms);
            }
            (false, Some(since)) => {
                self.paused_total_ms = self
                    .paused_total_ms
                    .saturating_add(real_ms.saturating_sub(since));
                self.paused_since_ms = None;
            }
            _ => {}
        }
    }
}

/// What this server tells `GetCapabilities`.
///
/// Every entry is a promise. `body-markup` is absent because this shell renders
/// text as text, and claiming it would invite producers to send markup that is
/// then shown raw. `persistence` is absent because history does not survive the
/// session.
#[must_use]
pub fn capabilities() -> &'static [&'static str] {
    &["actions", "body", "icon-static", live_hint::CAPABILITY]
}

fn read_actions(flat: &[String], danger: Option<&str>) -> Vec<Action> {
    flat.chunks_exact(2)
        .filter_map(|pair| {
            let key = pair[0].trim();
            let label = pair[1].trim();
            // A button with no key cannot be answered, and one with no label
            // cannot be read. Neither is worth showing.
            (!key.is_empty() && !label.is_empty()).then(|| Action {
                key: bounded(key, MAX_ACTION_KEY_CHARS),
                label: bounded(label, MAX_ACTION_LABEL_CHARS),
                style: if danger == Some(key) {
                    ActionStyle::Danger
                } else {
                    ActionStyle::Neutral
                },
            })
        })
        .take(MAX_ACTIONS)
        .collect()
}

fn deadline(incoming: &Incoming, urgency: Urgency, now_ms: u64) -> Option<u64> {
    let requested = match incoming.expire_timeout {
        // The server's default, which is where urgency decides.
        i32::MIN..=-1 => return urgency.default_timeout_ms().map(|ms| now_ms + ms),
        // Explicitly "until somebody ends it".
        0 => return None,
        milliseconds => u64::from(milliseconds.unsigned_abs()),
    };
    Some(now_ms + requested.min(MAX_TIMEOUT_MS))
}

/// Every notification this session currently has, and the rules about them.
///
/// Ids are never reused, so an answer about a notification can never land on a
/// later one that happens to occupy its slot.
#[derive(Debug)]
pub struct Notifications {
    live: Vec<Notification>,
    history: Vec<Notification>,
    last_id: u32,
    quiet: bool,
    progress_idle_ms: u64,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            live: Vec::new(),
            history: Vec::new(),
            last_id: 0,
            quiet: false,
            progress_idle_ms: DEFAULT_PROGRESS_IDLE_MS,
        }
    }
}

impl Notifications {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether toasts are being withheld. History still records everything: not
    /// being interrupted is not the same as not being told.
    #[must_use]
    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
    }

    /// How long an activity known only by its `value` lasts after its last
    /// update. Those already posted get their new deadline at once.
    pub fn set_progress_idle(&mut self, ms: u64) {
        self.progress_idle_ms = ms;
        for entry in &mut self.live {
            if entry.is_live() && !entry.live {
                entry.expires_at_ms = Some(entry.updated_ms.saturating_add(ms));
            }
        }
    }

    fn next_id(&mut self) -> u32 {
        // Zero is the specification's "no notification", so it is never an id.
        self.last_id = self.last_id.checked_add(1).unwrap_or(1);
        self.last_id
    }

    fn position_of(&self, id: u32) -> Option<usize> {
        self.live.iter().position(|entry| entry.id == id)
    }

    fn remember(&mut self, entry: Notification) {
        if entry.transient || entry.is_live() {
            return;
        }
        self.history.insert(0, entry);
        self.history.truncate(MAX_HISTORY);
    }

    /// Accepts one `Notify` call and returns the id it is known by.
    ///
    /// A `replaces_id` that names a live notification keeps that id and its
    /// place in the stack, which is what makes a progress or "now playing"
    /// update one notification instead of a stream of them. A `replaces_id`
    /// that names nothing live is treated as a new notification rather than
    /// refused: the producer's own record is simply older than the session's.
    pub fn post(&mut self, incoming: &Incoming, now_ms: u64) -> u32 {
        let urgency = incoming.urgency;
        let shell = matches!(incoming.origin, Origin::Shell(_));
        // A shell notice replaces its own slot and ignores `replaces_id`.
        let replaced = match incoming.origin {
            Origin::Shell(origin) => self.position_of_shell(origin),
            // A bus `replaces_id` only matches a live bus notice.
            Origin::Bus => (incoming.replaces_id != 0)
                .then(|| self.position_of(incoming.replaces_id))
                .flatten()
                .filter(|position| self.live[*position].origin == Origin::Bus),
        };
        let id = match replaced {
            Some(position) => self.live[position].id,
            None => self.next_id(),
        };

        let app_icon = incoming
            .icon_picture
            .clone()
            .map(Image::Pixels)
            .or_else(|| Image::read(&incoming.app_icon));
        let mut entry = Notification {
            id,
            app_name: bounded(incoming.app_name.trim(), MAX_APP_NAME_CHARS),
            summary: bounded(incoming.summary.trim(), MAX_SUMMARY_CHARS),
            body: bounded(incoming.body.trim(), MAX_BODY_CHARS),
            image: incoming
                .picture
                .clone()
                .map(Image::Pixels)
                .or_else(|| incoming.image.as_deref().and_then(Image::read))
                .or_else(|| app_icon.clone()),
            app_icon,
            last_picture: incoming.last_picture.clone().map(Image::Pixels),
            desktop_entry: incoming
                .desktop_entry
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty() && id.chars().count() <= MAX_ICON_CHARS)
                .map(str::to_owned),
            actions: read_actions(
                &incoming.actions,
                incoming.danger.as_deref().filter(|_| shell),
            ),
            urgency,
            progress: incoming.progress.map(|value| value.clamp(0, 100) as u8),
            transient: incoming.transient,
            live: incoming.live,
            resident: incoming.resident,
            synchronous: incoming.synchronous,
            sender: incoming.sender.clone().filter(|_| incoming.live),
            posted_ms: now_ms,
            updated_ms: now_ms,
            expires_at_ms: deadline(incoming, urgency, now_ms),
            // A replacement is news again: a person who already looked has not
            // seen what it just became.
            read: false,
            origin: incoming.origin,
            busy: incoming.busy && shell,
            icon_role: incoming.icon_role.filter(|_| shell),
        };
        if entry.is_live() {
            // Its producer ends it by closing it or by leaving the bus. A
            // progress nobody declared has no sender to watch (`notify-send`
            // leaves at once), so it ends when its updates do.
            entry.expires_at_ms =
                (!entry.live).then(|| now_ms.saturating_add(self.progress_idle_ms));
            if let Some(known) = replaced
                .map(|position| &self.live[position])
                .filter(|known| known.is_live())
            {
                entry.posted_ms = known.posted_ms;
            }
        }

        match replaced {
            Some(position) => self.live[position] = entry,
            None => {
                self.live.push(entry);
                // One goes to history rather than vanishing, chosen by
                // `eviction_position`: a critical notice is never pushed out
                // while another can go.
                while self.live.len() > MAX_VISIBLE {
                    let position = self.eviction_position();
                    let dropped = self.live.remove(position);
                    self.remember(dropped);
                }
            }
        }
        id
    }

    /// Who goes to the history when the stack is over [`MAX_VISIBLE`]: the
    /// oldest that is not sticky. Failing that, a bus newcomer never pushes a
    /// persistent shell notice out (the author's rule of 2026-12-04): it goes
    /// to the history itself, unless it is critical and an older bus notice
    /// can go. A shell newcomer pushes out the oldest that is not critical,
    /// else goes itself when it is not critical; only a stack of nothing but
    /// critical notices gives up its oldest.
    fn eviction_position(&self) -> usize {
        let last = self.live.len() - 1;
        let newcomer = &self.live[last];
        let older = &self.live[..last];
        if let Some(position) = older.iter().position(|entry| !entry.is_sticky()) {
            return position;
        }
        let critical = |entry: &Notification| entry.urgency == Urgency::Critical;
        if newcomer.origin == Origin::Bus {
            if !critical(newcomer) {
                return last;
            }
            return older
                .iter()
                .position(|entry| entry.origin == Origin::Bus)
                .unwrap_or(last);
        }
        older
            .iter()
            .position(|entry| !critical(entry))
            .or_else(|| (!critical(newcomer)).then_some(last))
            .unwrap_or(0)
    }

    fn position_of_shell(&self, origin: ShellOrigin) -> Option<usize> {
        self.live
            .iter()
            .position(|entry| entry.origin == Origin::Shell(origin))
    }

    /// The live notice of this shell producer and slot, if any.
    #[must_use]
    pub fn find_shell(&self, origin: ShellOrigin) -> Option<&Notification> {
        self.position_of_shell(origin).map(|at| &self.live[at])
    }

    /// Ends the live notice of this shell producer and slot, if any.
    pub fn close_shell(&mut self, origin: ShellOrigin, reason: CloseReason) -> Option<Closed> {
        let id = self.find_shell(origin)?.id;
        self.close(id, reason)
    }

    /// Who posted this notification. Live notices only.
    #[must_use]
    pub fn origin_of(&self, id: u32) -> Option<Origin> {
        self.position_of(id).map(|at| self.live[at].origin)
    }

    /// Ends one notification, if it is live.
    pub fn close(&mut self, id: u32, reason: CloseReason) -> Option<Closed> {
        let position = self.position_of(id)?;
        let mut entry = self.live.remove(position);
        // Ending it by hand is the person having dealt with it; a timeout is
        // not, which is what keeps the unread count honest. Having looked at
        // something does not un-happen when it later times out, so this only
        // ever adds to what is known — it never resurrects a read entry.
        entry.read = entry.read || reason == CloseReason::Dismissed;
        self.remember(entry);
        Some(Closed { id, reason })
    }

    /// Ends the activities `sender` declared: it left the bus, so nobody will
    /// update or close them.
    pub fn close_owner(&mut self, sender: &str) -> Vec<Closed> {
        let left: Vec<u32> = self
            .live
            .iter()
            .filter(|entry| entry.sender.as_deref() == Some(sender))
            .map(|entry| entry.id)
            .collect();
        left.into_iter()
            .filter_map(|id| self.close(id, CloseReason::Undefined))
            .collect()
    }

    /// Ends everything whose deadline has passed, oldest first.
    pub fn expire(&mut self, now_ms: u64) -> Vec<Closed> {
        let due: Vec<u32> = self
            .live
            .iter()
            .filter(|entry| entry.expires_at_ms.is_some_and(|at| at <= now_ms))
            .map(|entry| entry.id)
            .collect();

        due.into_iter()
            .filter_map(|id| self.close(id, CloseReason::Expired))
            .collect()
    }

    /// Ends every notification of the stack as dismissed, oldest first.
    /// Critical ones go too: this is the person clearing the stack, not a
    /// timeout. The activities stay: they are not in the stack.
    pub fn dismiss_all(&mut self) -> Vec<Closed> {
        let ids: Vec<u32> = self
            .live
            .iter()
            .filter(|entry| !entry.is_live())
            .map(|entry| entry.id)
            .collect();
        ids.into_iter()
            .filter_map(|id| self.close(id, CloseReason::Dismissed))
            .collect()
    }

    /// Confirms that this action belongs to this notification.
    ///
    /// A key the producer never offered is refused: invoking one would send an
    /// application a message it has no handler for, on behalf of a person who
    /// never pressed anything.
    #[must_use]
    pub fn accepts_action(&self, id: u32, key: &str) -> bool {
        self.position_of(id)
            .is_some_and(|position| self.live[position].offers(key))
    }

    /// Marks everything as seen, live and history alike, and says whether
    /// anything changed.
    pub fn mark_read(&mut self) -> bool {
        let mut changed = false;
        for entry in self.live.iter_mut().chain(self.history.iter_mut()) {
            changed |= !entry.read;
            entry.read = true;
        }
        changed
    }

    /// Takes one notification off the list, live or finished. A live one is
    /// closed as dismissed (the returned [`Closed`]) and does not enter the
    /// history; a finished one just goes. An unknown id changes nothing.
    pub fn remove(&mut self, id: u32) -> Option<Closed> {
        if let Some(position) = self.position_of(id) {
            self.live.remove(position);
            return Some(Closed {
                id,
                reason: CloseReason::Dismissed,
            });
        }
        if let Some(position) = self.history.iter().position(|entry| entry.id == id) {
            self.history.remove(position);
        }
        None
    }

    /// Everything that has not ended, activities included, newest last.
    #[must_use]
    pub fn live(&self) -> &[Notification] {
        &self.live
    }

    /// What a surface may show as toasts right now. While quiet, only critical
    /// notifications interrupt; everything else waits in history. An activity
    /// is never a toast.
    #[must_use]
    pub fn toasts(&self) -> Vec<&Notification> {
        self.live
            .iter()
            .filter(|entry| !entry.is_live())
            .filter(|entry| !self.quiet || entry.urgency == Urgency::Critical)
            .collect()
    }

    /// What has already ended, newest first.
    #[must_use]
    pub fn history(&self) -> &[Notification] {
        &self.history
    }

    /// How many the person has not seen — the panel's indicator.
    #[must_use]
    pub fn unread(&self) -> usize {
        self.live
            .iter()
            .filter(|entry| !entry.read && !entry.is_live())
            .count()
            + self.history.iter().filter(|entry| !entry.read).count()
    }

    /// Forgets what has ended. Live notifications are untouched: clearing a
    /// list is not dismissing what is still on screen.
    pub fn clear_history(&mut self) {
        self.history.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(summary: &str) -> Incoming {
        Incoming {
            app_name: "Magnetita".to_owned(),
            summary: summary.to_owned(),
            expire_timeout: -1,
            ..Incoming::default()
        }
    }

    fn shell_incoming(summary: &str, slot: u64) -> Incoming {
        Incoming {
            origin: Origin::Shell(ShellOrigin {
                source: NoticeSource::Polkit,
                slot,
            }),
            ..incoming(summary)
        }
    }

    fn shell_origin(slot: u64) -> ShellOrigin {
        ShellOrigin {
            source: NoticeSource::Polkit,
            slot,
        }
    }

    #[test]
    fn a_shell_notice_updates_in_place() {
        let mut server = Notifications::new();
        let first = server.post(&shell_incoming("first", 1), 0);
        let mut second = shell_incoming("second", 1);
        second.actions = vec!["a".to_owned(), "Uno".to_owned()];
        let id = server.post(&second, 10);

        assert_eq!(id, first);
        assert_eq!(server.live().len(), 1);
        assert_eq!(server.live()[0].summary, "second");
        assert_eq!(server.live()[0].actions.len(), 1);
        assert_eq!(
            server.find_shell(shell_origin(1)).map(|entry| entry.id),
            Some(first)
        );
    }

    #[test]
    fn a_bus_notice_cannot_replace_a_shell_notice() {
        let mut server = Notifications::new();
        let shell = server.post(&shell_incoming("shell", 1), 0);
        let hijack = Incoming {
            replaces_id: shell,
            ..incoming("bus")
        };
        let id = server.post(&hijack, 10);

        assert_ne!(id, shell, "a fresh id, not the shell's");
        assert_eq!(server.live().len(), 2);
        assert_eq!(
            server
                .find_shell(shell_origin(1))
                .map(|entry| entry.summary.as_str()),
            Some("shell")
        );
        assert_eq!(server.origin_of(id), Some(Origin::Bus));
    }

    #[test]
    fn different_slots_are_different_notices() {
        let mut server = Notifications::new();
        let one = server.post(&shell_incoming("one", 1), 0);
        let two = server.post(&shell_incoming("two", 2), 0);

        assert_ne!(one, two);
        assert_eq!(server.live().len(), 2);
    }

    #[test]
    fn a_bus_notice_never_gets_a_danger_style() {
        let mut server = Notifications::new();
        let mut bus = incoming("bus");
        bus.actions = vec!["go".to_owned(), "Go".to_owned()];
        bus.danger = Some("go".to_owned());
        bus.busy = true;
        let id = server.post(&bus, 0);
        let entry = &server.live()[0];

        assert_eq!(entry.id, id);
        assert_eq!(entry.actions[0].style, ActionStyle::Neutral);
        assert!(!entry.busy);
        assert_eq!(server.origin_of(id), Some(Origin::Bus));
    }

    #[test]
    fn a_shell_notice_marks_one_action_danger() {
        let mut server = Notifications::new();
        let mut shell = shell_incoming("danger", 1);
        shell.actions = ["a", "Uno", "b", "Dos"].map(str::to_owned).to_vec();
        shell.danger = Some("b".to_owned());
        shell.busy = true;
        server.post(&shell, 0);
        let entry = &server.live()[0];

        let styles: Vec<ActionStyle> = entry.actions.iter().map(|a| a.style).collect();
        assert_eq!(styles, vec![ActionStyle::Neutral, ActionStyle::Danger]);
        assert!(entry.busy);
    }

    #[test]
    fn a_shell_notice_icon_takes_its_role() {
        let mut server = Notifications::new();
        let mut shell = shell_incoming("hung", 1);
        shell.icon_role = Some(IconRole::Warning);
        server.post(&shell, 0);
        assert_eq!(server.live()[0].icon_role, Some(IconRole::Warning));
        shell.icon_role = Some(IconRole::Danger);
        server.post(&shell, 10);
        assert_eq!(server.live()[0].icon_role, Some(IconRole::Danger));
    }

    #[test]
    fn a_bus_notice_icon_has_no_role() {
        let mut server = Notifications::new();
        let mut bus = incoming("bus");
        bus.icon_role = Some(IconRole::Danger);
        server.post(&bus, 0);
        assert_eq!(server.live()[0].icon_role, None);
    }

    #[test]
    fn persistent_shell_notices_survive_routine_arrivals() {
        let mut server = Notifications::new();
        let mut shell = shell_incoming("kept", 1);
        shell.expire_timeout = 0;
        let kept = server.post(&shell, 0);
        let mut bus_ids = Vec::new();
        for n in 0..MAX_VISIBLE {
            bus_ids.push(server.post(&incoming(&format!("bus {n}")), 0));
        }

        assert_eq!(server.live().len(), MAX_VISIBLE);
        assert!(server.live().iter().any(|entry| entry.id == kept));
        assert_eq!(server.history()[0].id, bus_ids[0]);
    }

    #[test]
    fn a_bus_notice_never_pushes_a_persistent_shell_notice_out() {
        let mut server = Notifications::new();
        let mut shell_ids = Vec::new();
        for slot in 1..=MAX_VISIBLE as u64 {
            let mut shell = shell_incoming("kept", slot);
            shell.expire_timeout = 0;
            shell_ids.push(server.post(&shell, slot));
        }
        let bus = server.post(&incoming("newcomer"), 10);

        // The author's rule: the bus notice goes to the history and every
        // persistent shell notice stays.
        assert_eq!(server.live().len(), MAX_VISIBLE);
        assert!(server.live().iter().all(|entry| entry.id != bus));
        assert_eq!(server.history()[0].id, bus);
        assert!(shell_ids
            .iter()
            .all(|id| server.live().iter().any(|entry| entry.id == *id)));
    }

    #[test]
    fn a_critical_shell_notice_is_never_the_one_pushed_out() {
        let mut server = Notifications::new();
        let mut critical = shell_incoming("critical", 1);
        critical.expire_timeout = 0;
        critical.urgency = Urgency::Critical;
        let kept = server.post(&critical, 0);
        for slot in 2..=MAX_VISIBLE as u64 {
            let mut shell = shell_incoming("kept", slot);
            shell.expire_timeout = 0;
            server.post(&shell, slot);
        }
        let mut newcomer = shell_incoming("newcomer", 99);
        newcomer.expire_timeout = 0;
        server.post(&newcomer, 10);

        assert!(server.live().iter().any(|entry| entry.id == kept));
        assert_eq!(server.history()[0].summary, "kept");
    }

    #[test]
    fn a_busy_notice_offers_no_action() {
        let mut server = Notifications::new();
        let mut shell = shell_incoming("working", 1);
        shell.actions = ["default", "Open", "stop", "Stop"]
            .map(str::to_owned)
            .to_vec();
        shell.busy = true;
        let id = server.post(&shell, 0);

        assert!(!server.accepts_action(id, "default"));
        assert!(!server.accepts_action(id, "stop"));
        assert!(!server.live()[0].offers("default"));
        shell.busy = false;
        server.post(&shell, 1);
        assert!(server.accepts_action(id, "default"));
        assert!(server.live()[0].offers("stop"));
    }

    #[test]
    fn a_shell_notice_with_no_deadline_never_expires() {
        let mut server = Notifications::new();
        let mut shell = shell_incoming("forever", 1);
        shell.expire_timeout = 0;
        server.post(&shell, 0);

        assert!(server.expire(u64::MAX).is_empty());
        assert_eq!(server.live().len(), 1);
    }

    #[test]
    fn close_shell_reports_the_reason_and_forgets_the_slot() {
        let mut server = Notifications::new();
        let first = server.post(&shell_incoming("one", 1), 0);
        let closed = server.close_shell(shell_origin(1), CloseReason::Requested);

        assert_eq!(
            closed,
            Some(Closed {
                id: first,
                reason: CloseReason::Requested
            })
        );
        assert!(server.find_shell(shell_origin(1)).is_none());
        assert_eq!(server.origin_of(first), None);
        let again = server.post(&shell_incoming("one", 1), 5);
        assert_ne!(again, first);
    }

    #[test]
    fn urgency_expiry_low_5s_normal_10s_critical_never() {
        let mut server = Notifications::new();
        let mut low = incoming("low");
        low.urgency = Urgency::Low;
        let mut normal = incoming("normal");
        normal.urgency = Urgency::Normal;
        let mut critical = incoming("critical");
        critical.urgency = Urgency::Critical;
        let low_id = server.post(&low, 0);
        let normal_id = server.post(&normal, 0);
        let critical_id = server.post(&critical, 0);

        assert!(server.expire(4_999).is_empty());
        assert_eq!(
            server.expire(5_000),
            vec![Closed {
                id: low_id,
                reason: CloseReason::Expired
            }]
        );
        assert!(server.expire(9_999).is_empty());
        assert_eq!(
            server.expire(10_000),
            vec![Closed {
                id: normal_id,
                reason: CloseReason::Expired
            }]
        );
        assert!(server.expire(u64::MAX).is_empty());
        assert_eq!(server.live()[0].id, critical_id);
    }

    #[test]
    fn hover_pauses_expiry() {
        let mut clock = PausableClock::new();
        let mut server = Notifications::new();
        let id = server.post(&incoming("x"), clock.now_ms(0));
        clock.set_paused(6_000, true);
        assert_eq!(clock.now_ms(20_000), 6_000);
        clock.set_paused(20_000, false);
        assert_eq!(clock.now_ms(20_000), 6_000);
        assert!(server.expire(clock.now_ms(23_900)).is_empty());
        assert_eq!(
            server.expire(clock.now_ms(24_000)),
            vec![Closed {
                id,
                reason: CloseReason::Expired
            }]
        );
    }

    #[test]
    fn the_pausable_clock_is_idempotent_and_saturating() {
        let mut clock = PausableClock::new();
        clock.set_paused(1_000, false);
        assert_eq!(clock.now_ms(2_000), 2_000);
        clock.set_paused(2_000, true);
        clock.set_paused(5_000, true);
        assert_eq!(clock.now_ms(9_000), 2_000);
        clock.set_paused(10_000, false);
        clock.set_paused(11_000, false);
        assert_eq!(clock.now_ms(12_000), 4_000);
        // A real clock going backwards never lowers logical time or panics.
        assert_eq!(clock.now_ms(0), 4_000);
        clock.set_paused(1, true);
        clock.set_paused(0, false);
        assert_eq!(clock.now_ms(0), 4_000);
    }

    #[test]
    fn dismiss_all_closes_every_live_notification_with_reason_dismissed() {
        let mut server = Notifications::new();
        let first = server.post(&incoming("a"), 0);
        let mut critical = incoming("b");
        critical.urgency = Urgency::Critical;
        let second = server.post(&critical, 0);

        let closed = server.dismiss_all();
        assert_eq!(
            closed,
            vec![
                Closed {
                    id: first,
                    reason: CloseReason::Dismissed
                },
                Closed {
                    id: second,
                    reason: CloseReason::Dismissed
                },
            ]
        );
        assert!(server.live().is_empty());
        assert_eq!(server.history().len(), 2);
        assert!(server.dismiss_all().is_empty());
    }

    #[test]
    fn an_id_is_never_zero_and_never_reused() {
        let mut server = Notifications::new();
        let first = server.post(&incoming("one"), 0);
        let second = server.post(&incoming("two"), 0);

        assert_ne!(first, 0);
        assert_ne!(first, second);

        server.close(first, CloseReason::Dismissed);
        assert_ne!(server.post(&incoming("three"), 0), first);
    }

    #[test]
    fn a_replacement_keeps_the_id_and_the_place() {
        let mut server = Notifications::new();
        let first = server.post(&incoming("first"), 0);
        let second = server.post(&incoming("second"), 0);

        let update = Incoming {
            replaces_id: first,
            ..incoming("first, updated")
        };
        assert_eq!(server.post(&update, 10), first);

        assert_eq!(server.live().len(), 2);
        assert_eq!(server.live()[0].id, first);
        assert_eq!(server.live()[0].summary, "first, updated");
        assert_eq!(server.live()[1].id, second);
    }

    #[test]
    fn replacing_something_that_is_gone_is_a_new_notification() {
        let mut server = Notifications::new();
        let first = server.post(&incoming("gone"), 0);
        server.close(first, CloseReason::Requested);

        let update = Incoming {
            replaces_id: first,
            ..incoming("late update")
        };
        let id = server.post(&update, 10);
        assert_ne!(id, first);
        assert_eq!(server.live().len(), 1);
    }

    #[test]
    fn the_default_timeout_comes_from_urgency() {
        let mut server = Notifications::new();
        let low = server.post(
            &Incoming {
                urgency: Urgency::Low,
                ..incoming("low")
            },
            1_000,
        );
        let critical = server.post(
            &Incoming {
                urgency: Urgency::Critical,
                ..incoming("critical")
            },
            1_000,
        );

        assert_eq!(server.live()[0].expires_at_ms, Some(1_000 + DEFAULT_LOW_MS));
        // Critical is ended by a person or by its producer, never by a timer.
        assert_eq!(server.live()[1].expires_at_ms, None);

        let closed = server.expire(1_000 + DEFAULT_LOW_MS);
        assert_eq!(
            closed,
            vec![Closed {
                id: low,
                reason: CloseReason::Expired
            }]
        );
        assert_eq!(server.live().len(), 1);
        assert_eq!(server.live()[0].id, critical);
    }

    #[test]
    fn a_producer_may_ask_to_stay_but_not_forever() {
        let mut server = Notifications::new();
        server.post(
            &Incoming {
                expire_timeout: 0,
                ..incoming("until dismissed")
            },
            0,
        );
        server.post(
            &Incoming {
                expire_timeout: i32::MAX,
                ..incoming("greedy")
            },
            0,
        );

        assert_eq!(server.live()[0].expires_at_ms, None);
        assert_eq!(server.live()[1].expires_at_ms, Some(MAX_TIMEOUT_MS));
    }

    #[test]
    fn hostile_text_is_bounded_before_anything_can_show_it() {
        let mut server = Notifications::new();
        server.post(
            &Incoming {
                app_name: "a".repeat(500),
                summary: "s".repeat(500),
                body: "b".repeat(5_000),
                ..incoming("ignored")
            },
            0,
        );

        let entry = &server.live()[0];
        assert_eq!(entry.app_name.chars().count(), MAX_APP_NAME_CHARS);
        assert_eq!(entry.summary.chars().count(), MAX_SUMMARY_CHARS);
        assert_eq!(entry.body.chars().count(), MAX_BODY_CHARS);

        // The bound is in UTF-16 code units, so a body of astral characters is
        // bounded by those units and not by how few characters they happen to
        // be.
        server.post(
            &Incoming {
                body: "😀".repeat(5_000),
                ..incoming("emoji")
            },
            0,
        );
        // Live entries keep the order they arrived in, so the emoji body is the
        // second of the two.
        let entry = &server.live()[1];
        assert!(entry.body.encode_utf16().count() <= MAX_BODY_CHARS);
        assert_eq!(entry.body.chars().count(), MAX_BODY_CHARS / 2);
    }

    #[test]
    fn actions_arrive_in_pairs_and_are_capped() {
        let mut server = Notifications::new();
        let mut flat: Vec<String> = Vec::new();
        for index in 0..10 {
            flat.push(format!("key{index}"));
            flat.push(format!("Label {index}"));
        }
        // A trailing key with no label is not a button.
        flat.push("orphan".to_owned());

        server.post(
            &Incoming {
                actions: flat,
                ..incoming("with actions")
            },
            0,
        );

        let entry = &server.live()[0];
        assert_eq!(entry.actions.len(), MAX_ACTIONS);
        assert_eq!(entry.actions[0].key, "key0");
        assert!(!entry.offers("orphan"));
    }

    #[test]
    fn an_action_nobody_offered_is_never_accepted() {
        let mut server = Notifications::new();
        let id = server.post(
            &Incoming {
                actions: vec!["open".to_owned(), "Open".to_owned()],
                ..incoming("with one action")
            },
            0,
        );

        assert!(server.accepts_action(id, "open"));
        assert!(!server.accepts_action(id, "delete-everything"));
        // Nor on a notification that is no longer live.
        server.close(id, CloseReason::Dismissed);
        assert!(!server.accepts_action(id, "open"));
    }

    #[test]
    fn an_image_reference_is_checked_rather_than_believed() {
        assert_eq!(
            Image::read("dialog-information"),
            Some(Image::Name("dialog-information".to_owned()))
        );
        assert_eq!(
            Image::read("/usr/share/icons/phone.png"),
            Some(Image::Path("/usr/share/icons/phone.png".to_owned()))
        );
        assert_eq!(
            Image::read("file:///tmp/shot.png"),
            Some(Image::Path("/tmp/shot.png".to_owned()))
        );
        // A relative path would be resolved against the server's directory,
        // which is not where the producer meant; traversal is never a name.
        assert_eq!(Image::read("../../etc/shadow"), None);
        assert_eq!(Image::read("icons/phone.png"), None);
        assert_eq!(Image::read("file://relative"), None);
        assert_eq!(
            Image::read("file:///home/u/Im%C3%A1genes/a%20b.png"),
            Some(Image::Path("/home/u/Im\u{e1}genes/a b.png".to_owned()))
        );
        assert_eq!(
            Image::read("/tmp/100%25.png"),
            Some(Image::Path("/tmp/100%25.png".to_owned())),
            "a plain path is literal"
        );
        for refused in [
            "file:///tmp/a%00.png",
            "file:///tmp/%2e%2e/a.png",
            "file:///a%zz",
        ] {
            assert_eq!(Image::read(refused), None, "{refused}");
        }
        assert_eq!(Image::read(""), None);
        assert_eq!(Image::read(&"n".repeat(MAX_ICON_CHARS + 1)), None);
    }

    #[test]
    fn the_stack_is_capped_and_the_oldest_is_remembered() {
        let mut server = Notifications::new();
        for index in 0..MAX_VISIBLE + 2 {
            server.post(&incoming(&format!("notice {index}")), index as u64);
        }

        assert_eq!(server.live().len(), MAX_VISIBLE);
        assert_eq!(server.history().len(), 2);
        assert_eq!(server.history()[0].summary, "notice 1");
        assert_eq!(server.live()[0].summary, "notice 2");
    }

    #[test]
    fn a_routine_notification_never_pushes_out_a_critical_one() {
        let mut server = Notifications::new();
        let critical = server.post(
            &Incoming {
                urgency: Urgency::Critical,
                ..incoming("battery critical")
            },
            0,
        );
        for index in 0..MAX_VISIBLE + 3 {
            server.post(&incoming(&format!("chatter {index}")), index as u64);
        }

        assert!(server.live().iter().any(|entry| entry.id == critical));
    }

    #[test]
    fn history_is_capped_too() {
        let mut server = Notifications::new();
        for index in 0..MAX_HISTORY + 10 {
            let id = server.post(&incoming(&format!("notice {index}")), index as u64);
            server.close(id, CloseReason::Expired);
        }

        assert_eq!(server.history().len(), MAX_HISTORY);
        // Newest first.
        assert_eq!(
            server.history()[0].summary,
            format!("notice {}", MAX_HISTORY + 9)
        );
    }

    #[test]
    fn quiet_withholds_the_interruption_but_not_the_record() {
        let mut server = Notifications::new();
        server.set_quiet(true);
        server.post(&incoming("routine"), 0);
        server.post(
            &Incoming {
                urgency: Urgency::Critical,
                ..incoming("critical")
            },
            0,
        );

        // Only the critical one interrupts; both are still held and counted.
        assert_eq!(server.toasts().len(), 1);
        assert_eq!(server.toasts()[0].summary, "critical");
        assert_eq!(server.live().len(), 2);
        assert_eq!(server.unread(), 2);
    }

    #[test]
    fn what_counts_as_unread_is_what_nobody_looked_at() {
        let mut server = Notifications::new();
        let seen = server.post(&incoming("seen"), 0);
        server.mark_read();
        assert_eq!(server.unread(), 0);

        server.post(&incoming("new"), 10);
        assert_eq!(server.unread(), 1);

        // Timing out is not having dealt with it; dismissing it is.
        server.expire(u64::MAX);
        assert_eq!(server.unread(), 1);

        let dismissed = server.post(&incoming("dismissed"), 20);
        server.close(dismissed, CloseReason::Dismissed);
        assert_eq!(server.unread(), 1);
        assert_eq!(seen, 1);
    }

    #[test]
    fn mark_read_marks_the_history_too() {
        let mut server = Notifications::new();
        server.post(&incoming("gone"), 0);
        server.expire(u64::MAX);
        assert!(server.live().is_empty());
        assert_eq!(server.unread(), 1);

        assert!(server.mark_read());
        assert_eq!(server.unread(), 0);
        assert!(server.history()[0].read);
        assert!(!server.mark_read(), "nothing left to mark");
    }

    #[test]
    fn remove_drops_a_history_entry() {
        let mut server = Notifications::new();
        let old = server.post(&incoming("old"), 0);
        let kept = server.post(&incoming("kept"), 0);
        server.close(old, CloseReason::Expired);
        server.close(kept, CloseReason::Expired);

        assert_eq!(server.remove(old), None);
        assert_eq!(server.history().len(), 1);
        assert_eq!(server.history()[0].id, kept);
    }

    #[test]
    fn remove_closes_a_live_one_as_dismissed() {
        let mut server = Notifications::new();
        let id = server.post(&incoming("live"), 0);

        assert_eq!(
            server.remove(id),
            Some(Closed {
                id,
                reason: CloseReason::Dismissed
            })
        );
        assert!(server.live().is_empty());
        assert!(server.history().is_empty(), "removing is not finishing");
    }

    #[test]
    fn remove_of_an_unknown_id_is_a_no_op() {
        let mut server = Notifications::new();
        let live = server.post(&incoming("live"), 0);
        let gone = server.post(&incoming("gone"), 0);
        server.close(gone, CloseReason::Expired);

        assert_eq!(server.remove(999), None);
        assert_eq!(server.live().len(), 1);
        assert_eq!(server.live()[0].id, live);
        assert_eq!(server.history().len(), 1);
    }

    #[test]
    fn a_replacement_is_news_again() {
        let mut server = Notifications::new();
        let id = server.post(&incoming("first"), 0);
        server.mark_read();
        assert_eq!(server.unread(), 0);

        server.post(
            &Incoming {
                replaces_id: id,
                ..incoming("changed")
            },
            10,
        );
        assert_eq!(server.unread(), 1);
    }

    #[test]
    fn clearing_history_leaves_what_is_still_on_screen() {
        let mut server = Notifications::new();
        let live = server.post(&incoming("live"), 0);
        let gone = server.post(&incoming("gone"), 0);
        server.close(gone, CloseReason::Expired);

        server.clear_history();
        assert!(server.history().is_empty());
        assert_eq!(server.live().len(), 1);
        assert_eq!(server.live()[0].id, live);
    }

    #[test]
    fn the_server_promises_only_what_it_does() {
        // Claiming markup would invite producers to send it and have it shown
        // raw; claiming persistence would promise a history that survives.
        assert!(capabilities().contains(&"actions"));
        assert!(!capabilities().contains(&"body-markup"));
        assert!(!capabilities().contains(&"persistence"));
    }

    #[test]
    fn magnetitas_call_shape_is_served_as_it_is_sent() {
        // magnetitad posts with no actions, no hints, the `phone` icon name and
        // the server's default timeout, then withdraws by id.
        let mut server = Notifications::new();
        let id = server.post(
            &Incoming {
                app_name: "Magnetita".to_owned(),
                replaces_id: 0,
                app_icon: "phone".to_owned(),
                summary: "Pixel".to_owned(),
                body: "A message arrived".to_owned(),
                actions: Vec::new(),
                urgency: Urgency::Normal,
                image: None,
                expire_timeout: -1,
                ..Incoming::default()
            },
            0,
        );

        assert_eq!(
            server.live()[0].image,
            Some(Image::Name("phone".to_owned()))
        );
        assert_eq!(server.live()[0].expires_at_ms, Some(DEFAULT_NORMAL_MS));

        let update = Incoming {
            replaces_id: id,
            summary: "Pixel".to_owned(),
            body: "Two messages arrived".to_owned(),
            app_icon: "phone".to_owned(),
            expire_timeout: -1,
            ..Incoming::default()
        };
        assert_eq!(server.post(&update, 100), id);
        assert_eq!(server.live().len(), 1);

        assert_eq!(
            server.close(id, CloseReason::Requested),
            Some(Closed {
                id,
                reason: CloseReason::Requested
            })
        );
        assert!(server.live().is_empty());
    }

    #[test]
    fn value_hint_is_clamped() {
        let mut store = Notifications::default();
        let mut work = incoming("copy");
        work.transient = true;
        let mut id = 0;
        for (value, percent) in [(-5, 0), (40, 40), (i64::MAX, 100)] {
            work.progress = Some(value);
            work.replaces_id = id;
            id = store.post(&work, 0);
            assert_eq!(store.live().len(), 1, "replaces_id updates it");
            assert_eq!(store.live()[0].progress, Some(percent));
        }
        store.close(id, CloseReason::Requested);
        assert!(store.history().is_empty(), "a transient one is not kept");
    }

    fn working(value: i64) -> Incoming {
        Incoming {
            progress: Some(value),
            ..incoming("copy")
        }
    }

    fn declared(sender: &str) -> Incoming {
        Incoming {
            live: true,
            sender: Some(sender.to_owned()),
            ..incoming("copy")
        }
    }

    #[test]
    fn a_live_notice_is_no_toast() {
        let mut server = Notifications::new();
        let mut critical = declared(":1.7");
        critical.urgency = Urgency::Critical;
        let id = server.post(&critical, 0);
        server.post(&working(40), 0);
        assert_eq!(server.live().len(), 2);
        assert!(server.toasts().is_empty());
        assert_eq!(server.unread(), 0);
        assert!(server.dismiss_all().is_empty(), "it is not in the stack");

        server.close(id, CloseReason::Requested);
        assert!(server.history().is_empty());
        assert!(capabilities().contains(&live_hint::CAPABILITY));
    }

    #[test]
    fn a_live_notice_leaves_with_its_sender() {
        let mut server = Notifications::new();
        let one = server.post(&declared(":1.7"), 0);
        let two = server.post(&declared(":1.8"), 0);
        let plain = server.post(
            &Incoming {
                sender: Some(":1.7".to_owned()),
                expire_timeout: 0,
                ..incoming("message")
            },
            0,
        );
        assert!(server.expire(u64::MAX).is_empty(), "no deadline of its own");
        assert_eq!(
            server.close_owner(":1.7"),
            [Closed {
                id: one,
                reason: CloseReason::Undefined
            }]
        );
        let left: Vec<u32> = server.live().iter().map(|entry| entry.id).collect();
        assert_eq!(left, [two, plain], "a message outlives its sender");
    }

    #[test]
    fn a_third_party_progress_expires_when_idle() {
        let mut server = Notifications::new();
        let mut work = working(40);
        // What it asks for does not matter: neither forever nor at once.
        work.expire_timeout = 0;
        let id = server.post(&work, 1_000);
        work.replaces_id = id;
        work.expire_timeout = 1;
        server.post(&work, 61_000);
        let entry = &server.live()[0];
        assert_eq!((entry.posted_ms, entry.updated_ms), (1_000, 61_000));
        assert!(server.expire(180_999).is_empty());
        server.set_progress_idle(30_000);
        assert!(server.expire(90_999).is_empty());
        assert_eq!(server.expire(91_000).len(), 1);
        assert!(server.history().is_empty());
    }

    #[test]
    fn a_synchronous_value_is_no_activity() {
        let mut server = Notifications::new();
        for (synchronous, transient) in [(true, false), (false, true)] {
            server.post(
                &Incoming {
                    synchronous,
                    transient,
                    ..working(40)
                },
                0,
            );
        }
        assert!(server.live().iter().all(|entry| !entry.is_live()));
        assert_eq!(server.toasts().len(), 2);
        assert_eq!(server.expire(DEFAULT_NORMAL_MS).len(), 2);
    }

    #[test]
    fn a_critical_value_is_still_a_banner() {
        let mut server = Notifications::new();
        server.post(
            &Incoming {
                urgency: Urgency::Critical,
                ..working(5)
            },
            0,
        );
        assert!(!server.live()[0].is_live());
        assert_eq!(server.toasts().len(), 1);
    }

    #[test]
    fn a_full_stack_keeps_the_running_work() {
        let mut server = Notifications::new();
        let work = server.post(&working(40), 0);
        for index in 0..MAX_VISIBLE + 5 {
            server.post(&incoming(&format!("message {index}")), 1);
        }
        assert!(server.live().iter().any(|entry| entry.id == work));
    }

    #[test]
    fn a_finished_progress_is_a_plain_notice() {
        let finished = [working(100), incoming("done")];
        for mut last in finished {
            let mut server = Notifications::new();
            let id = server.post(&working(99), 0);
            last.replaces_id = id;
            assert_eq!(server.post(&last, 5_000), id);
            let entry = &server.live()[0];
            assert!(!entry.is_live() && !entry.read);
            assert_eq!(entry.posted_ms, 5_000, "a message of now");
            assert_eq!(server.toasts().len(), 1);
            assert_eq!(server.unread(), 1);
            assert_eq!(server.expire(5_000 + DEFAULT_NORMAL_MS).len(), 1);
            assert_eq!(server.history().len(), 1);
        }
    }
}
