//! The portal access dialog's pure domain (CEL-I-071): app id, trusted name,
//! kind, choices, the reply xdg-desktop-portal is given, and the gate.
//!
//! Spec `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`
//! §4.2, §4.6 and §4.7. xdp stores "no" for any response other than 0 when the
//! permission is unset (spec F4), so only a person's answer is a response;
//! every other ending is an error. The one identity trusted is `app_id`
//! (spec F2): the title, subtitle and body xdp sends are never stored, except
//! as the quoted text of a request whose kind the shell does not know.

use std::collections::VecDeque;
use std::fmt;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use celestina_core::desktop_entry;
pub use celestina_core::desktop_entry::Locale;

use crate::display_text::{sanitise_display, Limit};

/// The longest app id accepted, in bytes.
pub const MAX_APP_ID_BYTES: usize = 255;
/// The largest `.desktop` file read for a name.
pub const MAX_DESKTOP_BYTES: u64 = 64 * 1024;
/// The only directories a name is read from; never `XDG_DATA_HOME` or
/// `XDG_DATA_DIRS`, which the person's own processes can write.
pub const TRUSTED_DIRS: [&str; 3] = [
    "/usr/share/applications",
    "/usr/local/share/applications",
    "/var/lib/flatpak/exports/share/applications",
];
/// The app's name as shown.
pub const NAME_LIMIT: Limit = Limit::new(60, 256);
/// The quoted request of a [`Kind::Generic`].
pub const QUOTE_LIMIT: Limit = Limit::new(300, 1024);
/// A choice's or an option's label.
pub const LABEL_LIMIT: Limit = Limit::new(64, 256);
/// The most choices one request may carry.
pub const MAX_CHOICES: usize = 4;
/// The most options one choice may carry.
pub const MAX_OPTIONS: usize = 8;
/// The longest choice or option id, in bytes.
pub const MAX_CHOICE_ID_BYTES: usize = 64;
/// The most requests that wait behind the card that is up.
pub const MAX_QUEUED: usize = 4;
/// The most cards shown in [`RATE_WINDOW`].
pub const MAX_SHOWN_PER_MINUTE: usize = 6;
/// The window of [`MAX_SHOWN_PER_MINUTE`].
pub const RATE_WINDOW: Duration = Duration::from_secs(60);
/// Cards in a row that end without a person's answer before the cool-down.
pub const BACKOFF_ENDINGS: u32 = 3;
/// How long the cool-down refuses every request.
pub const BACKOFF_COOLDOWN: Duration = Duration::from_secs(60);
/// No card takes the keyboard sooner than this after the previous one ended.
pub const REGRAB_GAP: Duration = Duration::from_secs(3);

const ICON_CAMERA: &str = "camera-web-symbolic";
const ICON_SCREENSHOT: &str = "applets-screenshooter-symbolic";
const ICON_LOCATION: &str = "find-location-symbolic";
const ICON_WALLPAPER: &str = "preferences-desktop-wallpaper-symbolic";

/// Why a request gets an error and no card. It carries none of the caller's
/// text, so a refusal can be logged as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `app_id` is not empty and not a valid app id.
    BadAppId,
    /// `choices` is oversized or malformed.
    BadChoices,
    /// The request handle is not one this backend may export.
    BadHandle,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::BadAppId => "the app id is not valid",
            Self::BadChoices => "the choices are oversized or malformed",
            Self::BadHandle => "the request handle is not valid",
        })
    }
}

impl std::error::Error for Refusal {}

/// A valid desktop id: at most [`MAX_APP_ID_BYTES`], elements split by `.`,
/// each a non-empty run of `[A-Za-z0-9_-]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppId(String);

impl AppId {
    /// `""` is a host app without an id (`Ok(None)`).
    ///
    /// # Errors
    ///
    /// [`Refusal::BadAppId`] for any other text that is not a valid id.
    pub fn parse(text: &str) -> Result<Option<Self>, Refusal> {
        if text.is_empty() {
            return Ok(None);
        }
        if text.len() > MAX_APP_ID_BYTES {
            return Err(Refusal::BadAppId);
        }
        // Host apps arrive with the id xdp reads from their scope, often one
        // element (`firefox`, `1password`), so a desktop id's charset is
        // enough; no empty element and no `/` keep `<id>.desktop` in its
        // directory.
        let valid = text.split('.').all(|element| {
            !element.is_empty()
                && element
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        });
        if !valid {
            return Err(Refusal::BadAppId);
        }
        Ok(Some(Self(text.to_owned())))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Who asks, as far as the shell can tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A host app that sent no id.
    Host,
    /// An id with no trusted `.desktop` name.
    Unverified(AppId),
    /// An id whose name comes from a trusted `.desktop` file.
    Verified { name: String, app_id: AppId },
}

/// The IO seam of [`identity`].
pub trait TrustedFiles {
    /// The content of `path` only when the trust rule holds (spec §4.2): the
    /// file, after following symlinks, and every directory of its canonical
    /// path are owned by uid 0 and not writable by group or others.
    fn read_trusted(&self, path: &Path) -> Option<String>;
}

/// The trusted name of `app_id`, read from `<app_id>.desktop` in
/// [`TRUSTED_DIRS`] only, the first trusted file winning.
#[must_use]
pub fn identity(app_id: Option<AppId>, files: &dyn TrustedFiles, locale: &Locale) -> Identity {
    let Some(app_id) = app_id else {
        return Identity::Host;
    };
    let file_name = format!("{}.desktop", app_id.as_str());
    let name = TRUSTED_DIRS.iter().find_map(|dir| {
        let content = files.read_trusted(&Path::new(dir).join(&file_name))?;
        let entry = desktop_entry::parse(&file_name, &content)?;
        let raw = entry.localized_name(locale).unwrap_or(&entry.name);
        Some(sanitise_display(raw, NAME_LIMIT)).filter(|name| !name.is_empty())
    });
    match name {
        Some(name) => Identity::Verified { name, app_id },
        None => Identity::Unverified(app_id),
    }
}

/// [`TrustedFiles`] over the real filesystem.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemFiles;

impl TrustedFiles for SystemFiles {
    fn read_trusted(&self, path: &Path) -> Option<String> {
        read_checked(path, 0, Path::new("/"))
    }
}

fn owned_and_closed(meta: &fs::Metadata, owner: u32) -> bool {
    meta.uid() == owner && meta.mode() & 0o022 == 0
}

/// The bounded content of `path` when it and every directory of its canonical
/// path up to `top` (or `/` when it lies outside `top`) belong to `owner` and
/// are closed to group and others. `SystemFiles` passes uid 0 and `/`; tests
/// pass their own uid and tree so each check can be seen refusing alone.
fn read_checked(path: &Path, owner: u32, top: &Path) -> Option<String> {
    let canonical = fs::canonicalize(path).ok()?;
    let top = fs::canonicalize(top).ok()?;
    let within = canonical.starts_with(&top);
    for dir in canonical.ancestors().skip(1) {
        if !owned_and_closed(&fs::metadata(dir).ok()?, owner) {
            return None;
        }
        if within && dir == top {
            break;
        }
    }
    // Checked before opening so a FIFO never blocks the open; the directories
    // above are closed to everyone but `owner`, so nobody else can swap it.
    let before = fs::metadata(&canonical).ok()?;
    if !before.is_file() || !owned_and_closed(&before, owner) {
        return None;
    }
    let file = File::open(&canonical).ok()?;
    let opened = file.metadata().ok()?;
    if !opened.is_file() || !owned_and_closed(&opened, owner) {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_DESKTOP_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if u64::try_from(bytes.len()).ok()? > MAX_DESKTOP_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// What is asked, known from xdp's `icon` (spec F5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Camera,
    /// A screenshot permission kept until revoked (xdp sent a body).
    ScreenshotAlways,
    /// One screenshot (xdp sent no body).
    ScreenshotOnce,
    Location,
    Wallpaper,
    /// Any other request: its `title` and `subtitle`, sanitised and quoted.
    Generic {
        quote: String,
    },
}

/// The kind of a request. `icon` only selects; it is never shown or loaded.
#[must_use]
pub fn kind(icon: Option<&str>, title: &str, subtitle: &str, body: &str) -> Kind {
    match icon {
        Some(ICON_CAMERA) => Kind::Camera,
        Some(ICON_SCREENSHOT) if body.is_empty() => Kind::ScreenshotOnce,
        Some(ICON_SCREENSHOT) => Kind::ScreenshotAlways,
        Some(ICON_LOCATION) => Kind::Location,
        Some(ICON_WALLPAPER) => Kind::Wallpaper,
        _ => Kind::Generic {
            quote: quote(title, subtitle),
        },
    }
}

fn quote(title: &str, subtitle: &str) -> String {
    // Each part is cut first so the join never copies more than the limit.
    let title = sanitise_display(title, QUOTE_LIMIT);
    let subtitle = sanitise_display(subtitle, QUOTE_LIMIT);
    let joined = match (title.is_empty(), subtitle.is_empty()) {
        (_, true) => title,
        (true, false) => subtitle,
        (false, false) => format!("{title} — {subtitle}"),
    };
    sanitise_display(&joined, QUOTE_LIMIT)
}

/// One entry of xdp's `choices` option as it arrives: `(id, label, options, initial)`.
pub type RawChoice = (String, String, Vec<(String, String)>, String);

/// One of the request's `choices`, as the card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    /// An empty option list: a boolean, answered `"true"` or `"false"`.
    Toggle { id: String, label: String, on: bool },
    /// `options` are `(id, label)`; `selected` indexes them.
    Pick {
        id: String,
        label: String,
        options: Vec<(String, String)>,
        selected: usize,
    },
}

impl Choice {
    fn answer(&self) -> (String, String) {
        match self {
            Self::Toggle { id, on, .. } => (id.clone(), on.to_string()),
            Self::Pick {
                id,
                options,
                selected,
                ..
            } => (
                id.clone(),
                options
                    .get(*selected)
                    .map(|(option, _)| option.clone())
                    .unwrap_or_default(),
            ),
        }
    }
}

fn valid_choice_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_CHOICE_ID_BYTES
}

/// The `choices` option, `a(ssa(ss)s)` as `(id, label, options, initial)`.
///
/// # Errors
///
/// [`Refusal::BadChoices`] for more than [`MAX_CHOICES`], more than
/// [`MAX_OPTIONS`] in one, an empty or oversized id, or a repeated choice id.
pub fn choices(raw: &[RawChoice]) -> Result<Vec<Choice>, Refusal> {
    if raw.len() > MAX_CHOICES {
        return Err(Refusal::BadChoices);
    }
    let mut out: Vec<Choice> = Vec::with_capacity(raw.len());
    for (id, label, options, initial) in raw {
        let malformed = !valid_choice_id(id)
            || options.len() > MAX_OPTIONS
            || options.iter().any(|(option, _)| !valid_choice_id(option))
            || out.iter().any(|seen| seen.answer().0 == *id);
        if malformed {
            return Err(Refusal::BadChoices);
        }
        let label = sanitise_display(label, LABEL_LIMIT);
        out.push(if options.is_empty() {
            Choice::Toggle {
                id: id.clone(),
                label,
                on: initial == "true",
            }
        } else {
            Choice::Pick {
                id: id.clone(),
                label,
                selected: options
                    .iter()
                    .position(|(option, _)| option == initial)
                    .unwrap_or(0),
                options: options
                    .iter()
                    .map(|(option, text)| (option.clone(), sanitise_display(text, LABEL_LIMIT)))
                    .collect(),
            }
        });
    }
    Ok(out)
}

/// One request, as the card needs it. No text of xdp's is kept except a
/// [`Kind::Generic`] quote and the sanitised choice labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub identity: Identity,
    pub kind: Kind,
    pub modal: bool,
    pub choices: Vec<Choice>,
}

/// How a card or a waiting request ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The person pressed the grant button.
    Granted,
    /// The person pressed the deny button or Escape.
    Denied,
    /// The card never reached the person: keyboard proof, grace or map timeout.
    Unshown,
    /// No answer within the idle cap.
    Idle,
    /// The session locked.
    Locked,
    /// xdp closed the request.
    Closed,
    /// The duty went off or the shell is shutting down.
    Retired,
}

impl Ending {
    /// Whether the card was up and the person gave no answer: these, in a
    /// row, start the cool-down.
    const fn unanswered(self) -> bool {
        matches!(self, Self::Unshown | Self::Idle)
    }

    const fn answered(self) -> bool {
        matches!(self, Self::Granted | Self::Denied)
    }
}

/// What `AccessDialog` returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// `(code, {"choices": a(ss)})`; `choices` only on a grant of a request
    /// that had any.
    Response {
        code: u32,
        choices: Option<Vec<(String, String)>>,
    },
    /// `org.freedesktop.DBus.Error.Failed`: xdp stores nothing.
    Error,
}

/// The reply for `ending`: a response only for a person's answer.
#[must_use]
pub fn reply(ending: Ending, choices: &[Choice]) -> Reply {
    match ending {
        Ending::Granted => Reply::Response {
            code: 0,
            choices: (!choices.is_empty()).then(|| choices.iter().map(Choice::answer).collect()),
        },
        Ending::Denied => Reply::Response {
            code: 1,
            choices: None,
        },
        Ending::Unshown | Ending::Idle | Ending::Locked | Ending::Closed | Ending::Retired => {
            Reply::Error
        }
    }
}

/// What [`Gate::admit`] decided for a new request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// It is the card now and was counted as shown. A caller that still
    /// cannot show it (another prompt holds the keyboard, no output) calls
    /// [`Gate::hold`].
    Show,
    /// It waits; [`Gate::next`] says when it is shown.
    Queue,
    /// Answer it with [`Reply::Error`]; with `notice`, raise the cool-down
    /// notice (once per cool-down).
    Refuse { notice: bool },
}

/// What [`Gate::next`] decided for the front waiting request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// A card is up or nothing waits.
    Idle,
    /// The front may not take the keyboard before this moment.
    Later(Instant),
    /// The front is the card now and was counted as shown.
    Show,
    /// The front is refused: answer it with [`Reply::Error`] and call again.
    Refuse { notice: bool },
}

/// The counts behind spec §4.7: one card, [`MAX_QUEUED`] waiting, the rate
/// cap, the cool-down and its one notice, and the regrab gap. It holds no
/// request: the caller keeps them in the same order and tells the gate.
#[derive(Debug, Default)]
pub struct Gate {
    up: bool,
    waiting: usize,
    shown: VecDeque<Instant>,
    unanswered: u32,
    cooldown_until: Option<Instant>,
    notice_due: bool,
    last_ended: Option<Instant>,
}

impl Gate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a card may take the keyboard at `now` ([`REGRAB_GAP`]).
    #[must_use]
    pub fn may_grab(&self, now: Instant) -> bool {
        self.last_ended
            .is_none_or(|ended| now.saturating_duration_since(ended) >= REGRAB_GAP)
    }

    fn refusal(&mut self, now: Instant) -> Option<bool> {
        while self
            .shown
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= RATE_WINDOW)
        {
            self.shown.pop_front();
        }
        if self.cooldown_until.is_some_and(|until| now < until) {
            return Some(std::mem::take(&mut self.notice_due));
        }
        (self.shown.len() >= MAX_SHOWN_PER_MINUTE).then_some(false)
    }

    fn show(&mut self, now: Instant) {
        self.up = true;
        self.shown.push_back(now);
    }

    /// Decide a new request at `now`.
    pub fn admit(&mut self, now: Instant) -> Admission {
        if let Some(notice) = self.refusal(now) {
            return Admission::Refuse { notice };
        }
        if !self.up && self.waiting == 0 && self.may_grab(now) {
            self.show(now);
            return Admission::Show;
        }
        if self.waiting >= MAX_QUEUED {
            return Admission::Refuse { notice: false };
        }
        self.waiting += 1;
        Admission::Queue
    }

    /// Decide the front waiting request. Call after an ending and when a
    /// [`Next::Later`] moment comes, until [`Next::Idle`] or [`Next::Later`].
    pub fn next(&mut self, now: Instant) -> Next {
        if self.up || self.waiting == 0 {
            return Next::Idle;
        }
        if let Some(notice) = self.refusal(now) {
            self.waiting -= 1;
            return Next::Refuse { notice };
        }
        if let Some(ended) = self.last_ended.filter(|_| !self.may_grab(now)) {
            return Next::Later(ended + REGRAB_GAP);
        }
        self.waiting -= 1;
        self.show(now);
        Next::Show
    }

    /// The card that is up ended at `now`.
    pub fn ended(&mut self, ending: Ending, now: Instant) {
        if !self.up {
            return;
        }
        self.up = false;
        self.last_ended = Some(now);
        if ending.answered() {
            self.unanswered = 0;
        } else if ending.unanswered() {
            self.unanswered += 1;
            if self.unanswered >= BACKOFF_ENDINGS {
                self.unanswered = 0;
                self.cooldown_until = Some(now + BACKOFF_COOLDOWN);
                self.notice_due = true;
            }
        }
    }

    /// The card just admitted could not be shown after all: it waits at the
    /// front instead, and is not counted as shown.
    pub fn hold(&mut self) {
        if self.up {
            self.up = false;
            self.shown.pop_back();
            self.waiting += 1;
        }
    }

    /// A waiting request left without being shown (xdp closed it, the lock).
    pub fn dropped(&mut self) {
        self.waiting = self.waiting.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests;
