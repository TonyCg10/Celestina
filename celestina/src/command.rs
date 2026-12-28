//! The command surface: the verbs `celestina <verb>` forwards over
//! `org.celestina.Shell1`, and the binary's command line (design §5.5,
//! "Opens" and "Closes").
//!
//! The same words travel on the bus as an array of strings, so
//! [`Verb::parse`] is also what the served object runs on input from any
//! peer: it is bounded and never echoes more than a few dozen characters
//! back.

use std::time::Duration;

use celestina_settings::shell_file::plain_name;
use celestina_settings::shell_file::Mode as FitMode;
#[cfg(test)]
use celestina_settings::shell_file::MAX_NAME_BYTES;
use celestina_shell::session::{PowerAction, Switch};
use celestina_shell::wallpaper::is_showable;
use celestina_wayland::Config;

use crate::clipboard::verbs::ClipboardVerb;
use crate::energy::verbs;
use crate::osd::verbs as levels;
use crate::osd::verbs::{BrightnessVerb, MicrophoneVerb, VolumeVerb};
use crate::pieces::{self, PageId};
use crate::providers::magnetita::MediaKind;

/// Arguments the binary reads at most; a longer command line is a usage
/// error before anything is parsed.
pub const MAX_ARGS: usize = 16;

/// The longest verb, `wallpaper set <output> <file>`.
const MAX_VERB_WORDS: usize = 4;

/// The one verb with a word more: `live command-start <token> <pid> <label>`.
const COMMAND_START_WORDS: usize = 5;

/// The longest command token.
const MAX_TOKEN_BYTES: usize = 64;

/// The most characters of a command's label.
pub const MAX_LABEL_CHARS: usize = 64;

/// How much of a rejected command a usage error repeats.
const MAX_ECHO_CHARS: usize = 64;

/// What `celestina --help` prints and a usage error follows with.
pub const USAGE: &str = "\
usage: celestina [--exit-after SECONDS] [--metrics] [--no-blur]
       celestina --check
       celestina VERB

verbs: island toggle
       island open live|activity|notifications|tray|sysmon|clock|clipboard|network|bluetooth|power|phone|media
       island close
       launcher toggle
       overview toggle|open|close
       shortcuts toggle|open|close
       notifications toggle
       notifications dismiss-all
       notifications clear
       wallpaper set OUTPUT|all FILE
       wallpaper next [OUTPUT]
       wallpaper prev [OUTPUT]
       wallpaper mode fill|fit|stretch|center
       wallpaper retry
       live command-start TOKEN PID LABEL
       live command-end TOKEN STATUS
       caffeine on|off|toggle
       nightlight on|off|toggle
       session reboot|power-off|log-out
       lock
       lock suspend
       clipboard select N [S]|remove N [S]|clear|pause|resume
       volume up|down|mute
       volume set PERCENT
       microphone mute
       microphone set PERCENT
       brightness up|down [OUTPUT]
       brightness set PERCENT [OUTPUT]
       bubbles select
       bubbles minimize
       phone media PlayPause|Next|Previous
       quit";

/// What a wallpaper verb addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Every output.
    All,
    /// The output of this name (bounded text, not interpreted here).
    Output(String),
}

/// What a panel verb asks of a panel: flip it, open it or close it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Toggle,
    Open,
    Close,
}

impl Presence {
    /// The verb's last word.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Presence::Toggle => "toggle",
            Presence::Open => "open",
            Presence::Close => "close",
        }
    }

    fn from_word(word: &str) -> Option<Presence> {
        [Presence::Toggle, Presence::Open, Presence::Close]
            .into_iter()
            .find(|p| p.word() == word)
    }
}

/// One command of `org.celestina.Shell1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    IslandToggle,
    IslandOpen(PageId),
    IslandClose,
    LauncherToggle,
    /// `overview toggle|open|close`: the overview in Desktop mode.
    Overview(Presence),
    /// `shortcuts toggle|open|close`: the overview in Shortcuts mode.
    Shortcuts(Presence),
    NotificationsToggle,
    NotificationsDismissAll,
    /// Clears the history and dismisses what is live.
    NotificationsClear,
    /// `wallpaper set <output|all> <file>`: `file` is a bare name in the
    /// wallpaper folder.
    WallpaperSet {
        target: Target,
        file: String,
    },
    /// `wallpaper next [output]`.
    WallpaperNext(Option<String>),
    /// `wallpaper prev [output]`.
    WallpaperPrev(Option<String>),
    /// `wallpaper mode <fill|fit|stretch|center>`.
    WallpaperMode(FitMode),
    /// `wallpaper retry`.
    WallpaperRetry,
    /// Flip the persisted caffeine switch (a no-op while the duty is off).
    Caffeine(Switch),
    /// Flip the persisted forced night light (a no-op while the duty is off).
    NightLight(Switch),
    /// End the session or the machine's day.
    Session(PowerAction),
    /// `lock`: cover the session with the shell's own lock (refused with a
    /// notice while its duty is off). There is no verb that unlocks.
    Lock,
    /// `lock suspend`: lock, and suspend once the lock is confirmed.
    LockAndSuspend,
    /// A clipboard history verb: it answers success or failure only and
    /// never returns an entry (a no-op while the duty is off).
    Clipboard(ClipboardVerb),
    /// `volume up|down|set <0-100>|mute`: the default output (rejected while
    /// the `osd` duty is off).
    Volume(VolumeVerb),
    /// `microphone mute|set <0-100>`: the default input (rejected while the
    /// `osd` duty is off).
    Microphone(MicrophoneVerb),
    /// `brightness up|down|set <0-100> [output]`: that output's monitor, or
    /// the focused output's (rejected while the `osd` duty is off).
    Brightness {
        change: BrightnessVerb,
        output: Option<String>,
    },
    /// Open the selector of minimised windows (a no-op while the duty is off).
    BubblesSelect,
    /// Minimise the focused window (a no-op while the duty is off).
    BubblesMinimize,
    /// `phone media <PlayPause|Next|Previous>`: drive the phone's player.
    PhoneMedia(MediaKind),
    /// `live command-start <token> <pid> <label>`: the zsh hook says that the
    /// shell `pid` runs a command. `label` is what the hook kept of the line.
    LiveCommandStart {
        token: String,
        pid: u32,
        label: String,
    },
    /// `live command-end <token> <status>`.
    LiveCommandEnd {
        token: String,
        status: u8,
    },
    Quit,
}

/// The transport words `phone media` accepts, and no others.
const PHONE_MEDIA: [MediaKind; 3] = [MediaKind::PlayPause, MediaKind::Next, MediaKind::Previous];

fn phone_media_from_word(word: &str) -> Option<MediaKind> {
    PHONE_MEDIA.into_iter().find(|kind| kind.as_str() == word)
}

/// The word of a fit mode in a verb.
fn mode_word(mode: FitMode) -> &'static str {
    match mode {
        FitMode::Fill => "fill",
        FitMode::Fit => "fit",
        FitMode::Stretch => "stretch",
        FitMode::Center => "center",
    }
}

fn mode_from_word(word: &str) -> Option<FitMode> {
    [
        FitMode::Fill,
        FitMode::Fit,
        FitMode::Stretch,
        FitMode::Center,
    ]
    .into_iter()
    .find(|m| mode_word(*m) == word)
}

/// An output name (or `all`): the settings' own plain-name predicate, so a
/// verb is never accepted that the settings clamp would then drop.
fn output_name(name: &str) -> bool {
    plain_name(name)
}

/// A wallpaper file name: a plain name this shell can show, exactly what the
/// settings clamp keeps.
fn file_name(name: &str) -> bool {
    plain_name(name) && is_showable(name)
}

/// A command line or a verb that is not one of the shell's.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct UsageError(String);

impl Verb {
    /// The verb `args` spell, word for word.
    ///
    /// # Errors
    ///
    /// [`UsageError`] for anything that is not exactly one verb.
    pub fn parse(args: &[String]) -> Result<Verb, UsageError> {
        let most = match args {
            [first, second, ..] if first == "live" && second == "command-start" => {
                COMMAND_START_WORDS
            }
            _ => MAX_VERB_WORDS,
        };
        if args.len() > most {
            return Err(UsageError(format!(
                "a verb has at most {most} words, not {}",
                args.len()
            )));
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let verb = match words.as_slice() {
            ["island", "toggle"] => Verb::IslandToggle,
            ["island", "open", page] => match pieces::page_by_word(page) {
                Some(page) => Verb::IslandOpen(page),
                None => return Err(unknown(&words)),
            },
            ["island", "close"] => Verb::IslandClose,
            ["launcher", "toggle"] => Verb::LauncherToggle,
            ["overview", word] => {
                Verb::Overview(Presence::from_word(word).ok_or_else(|| unknown(&words))?)
            }
            ["shortcuts", word] => {
                Verb::Shortcuts(Presence::from_word(word).ok_or_else(|| unknown(&words))?)
            }
            ["notifications", "toggle"] => Verb::NotificationsToggle,
            ["notifications", "dismiss-all"] => Verb::NotificationsDismissAll,
            ["notifications", "clear"] => Verb::NotificationsClear,
            ["wallpaper", "set", target, file] if output_name(target) && file_name(file) => {
                Verb::WallpaperSet {
                    target: if *target == "all" {
                        Target::All
                    } else {
                        Target::Output((*target).to_owned())
                    },
                    file: (*file).to_owned(),
                }
            }
            ["wallpaper", "next"] => Verb::WallpaperNext(None),
            ["wallpaper", "next", out] if output_name(out) => {
                Verb::WallpaperNext(Some((*out).to_owned()))
            }
            ["wallpaper", "prev"] => Verb::WallpaperPrev(None),
            ["wallpaper", "prev", out] if output_name(out) => {
                Verb::WallpaperPrev(Some((*out).to_owned()))
            }
            ["wallpaper", "mode", word] => match mode_from_word(word) {
                Some(mode) => Verb::WallpaperMode(mode),
                None => return Err(unknown(&words)),
            },
            ["wallpaper", "retry"] => Verb::WallpaperRetry,
            ["caffeine", word] => {
                Verb::Caffeine(verbs::switch_from_word(word).ok_or_else(|| unknown(&words))?)
            }
            ["nightlight", word] => {
                Verb::NightLight(verbs::switch_from_word(word).ok_or_else(|| unknown(&words))?)
            }
            ["lock"] => Verb::Lock,
            ["lock", "suspend"] => Verb::LockAndSuspend,
            ["session", word] => {
                Verb::Session(verbs::action_from_word(word).ok_or_else(|| unknown(&words))?)
            }
            ["clipboard", rest @ ..] => {
                Verb::Clipboard(ClipboardVerb::parse(rest).ok_or_else(|| unknown(&words))?)
            }
            ["volume", rest @ ..] => {
                Verb::Volume(levels::parse_volume(rest).ok_or_else(|| unknown(&words))?)
            }
            ["microphone", rest @ ..] => {
                Verb::Microphone(levels::parse_microphone(rest).ok_or_else(|| unknown(&words))?)
            }
            ["brightness", rest @ ..] => {
                let (change, output) =
                    levels::parse_brightness(rest).ok_or_else(|| unknown(&words))?;
                Verb::Brightness { change, output }
            }
            ["bubbles", "select"] => Verb::BubblesSelect,
            ["bubbles", "minimize"] => Verb::BubblesMinimize,
            ["phone", "media", word] => {
                Verb::PhoneMedia(phone_media_from_word(word).ok_or_else(|| unknown(&words))?)
            }
            // A refusal of these repeats none of their words.
            ["live", "command-start", token, pid, label] => {
                match (command_token(token), shell_pid(pid), clean_label(label)) {
                    (Some(token), Some(pid), Some(label)) => {
                        Verb::LiveCommandStart { token, pid, label }
                    }
                    _ => return Err(bad_live_verb()),
                }
            }
            ["live", "command-end", token, status] => {
                match (command_token(token), status.parse().ok()) {
                    (Some(token), Some(status)) => Verb::LiveCommandEnd { token, status },
                    _ => return Err(bad_live_verb()),
                }
            }
            ["live", ..] => return Err(bad_live_verb()),
            ["quit"] => Verb::Quit,
            _ => return Err(unknown(&words)),
        };
        Ok(verb)
    }

    /// The words that spell the verb; [`Verb::parse`] reads them back.
    #[must_use]
    pub fn words(&self) -> Vec<String> {
        let own = |words: Vec<&str>| words.into_iter().map(str::to_owned).collect();
        match self {
            Verb::WallpaperSet { target, file } => {
                let target = match target {
                    Target::All => "all",
                    Target::Output(name) => name,
                };
                vec![
                    "wallpaper".to_owned(),
                    "set".to_owned(),
                    target.to_owned(),
                    file.clone(),
                ]
            }
            Verb::WallpaperNext(out) | Verb::WallpaperPrev(out) => {
                let mut words = vec![
                    "wallpaper".to_owned(),
                    if matches!(self, Verb::WallpaperNext(_)) {
                        "next"
                    } else {
                        "prev"
                    }
                    .to_owned(),
                ];
                words.extend(out.clone());
                words
            }
            Verb::WallpaperMode(mode) => own(vec!["wallpaper", "mode", mode_word(*mode)]),
            Verb::WallpaperRetry => own(vec!["wallpaper", "retry"]),
            Verb::Clipboard(verb) => verb.words(),
            Verb::LiveCommandStart { token, pid, label } => vec![
                "live".to_owned(),
                "command-start".to_owned(),
                token.clone(),
                pid.to_string(),
                label.clone(),
            ],
            Verb::LiveCommandEnd { token, status } => vec![
                "live".to_owned(),
                "command-end".to_owned(),
                token.clone(),
                status.to_string(),
            ],
            Verb::Volume(verb) => levels::volume_words(*verb),
            Verb::Microphone(verb) => levels::microphone_words(*verb),
            Verb::Brightness { change, output } => {
                levels::brightness_words(*change, output.as_deref())
            }
            other => own(other.fixed_words()),
        }
    }

    fn fixed_words(&self) -> Vec<&'static str> {
        match self {
            Verb::IslandToggle => vec!["island", "toggle"],
            Verb::IslandOpen(page) => vec!["island", "open", page.word()],
            Verb::IslandClose => vec!["island", "close"],
            Verb::LauncherToggle => vec!["launcher", "toggle"],
            Verb::Overview(presence) => vec!["overview", presence.word()],
            Verb::Shortcuts(presence) => vec!["shortcuts", presence.word()],
            Verb::NotificationsToggle => vec!["notifications", "toggle"],
            Verb::NotificationsDismissAll => vec!["notifications", "dismiss-all"],
            Verb::NotificationsClear => vec!["notifications", "clear"],
            Verb::Caffeine(switch) => vec!["caffeine", verbs::switch_word(*switch)],
            Verb::NightLight(switch) => vec!["nightlight", verbs::switch_word(*switch)],
            Verb::Session(action) => vec!["session", verbs::action_word(*action)],
            Verb::Lock => vec!["lock"],
            Verb::LockAndSuspend => vec!["lock", "suspend"],
            Verb::BubblesSelect => vec!["bubbles", "select"],
            Verb::BubblesMinimize => vec!["bubbles", "minimize"],
            Verb::PhoneMedia(kind) => vec!["phone", "media", kind.as_str()],
            Verb::Quit => vec!["quit"],
            Verb::WallpaperSet { .. }
            | Verb::WallpaperNext(_)
            | Verb::WallpaperPrev(_)
            | Verb::WallpaperMode(_)
            | Verb::WallpaperRetry
            | Verb::Clipboard(_)
            | Verb::Volume(_)
            | Verb::Microphone(_)
            | Verb::Brightness { .. }
            | Verb::LiveCommandStart { .. }
            | Verb::LiveCommandEnd { .. } => Vec::new(),
        }
    }
}

/// A command's token: the hook's shell pid and clock, digits and `-`.
fn command_token(word: &str) -> Option<String> {
    let fits = (1..=MAX_TOKEN_BYTES).contains(&word.len())
        && word.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    fits.then(|| word.to_owned())
}

/// A pid a shell can have.
fn shell_pid(word: &str) -> Option<u32> {
    word.parse()
        .ok()
        .filter(|pid| (2..=i32::MAX as u32).contains(pid))
}

/// The label without control characters, cut at [`MAX_LABEL_CHARS`].
fn clean_label(word: &str) -> Option<String> {
    let label: String = word
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_LABEL_CHARS)
        .collect();
    (!label.trim().is_empty()).then_some(label)
}

fn bad_live_verb() -> UsageError {
    UsageError("not a live verb".to_owned())
}

/// `unknown verb "<words>"`, the words cut to [`MAX_ECHO_CHARS`].
fn unknown(words: &[&str]) -> UsageError {
    let joined = words.join(" ");
    let mut shown: String = joined.chars().take(MAX_ECHO_CHARS).collect();
    if shown.len() < joined.len() {
        shown.push('…');
    }
    UsageError(format!("unknown verb {shown:?}"))
}

/// What one run of the binary is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The shell itself.
    Shell(Config),
    /// Forward a verb to the running shell and exit.
    Client(Verb),
    /// Load the theme, the fonts and the appearance file, then exit.
    Check,
    /// Print [`USAGE`].
    Usage,
}

/// Reads the command line, without the program name.
///
/// # Errors
///
/// [`UsageError`] for an unknown flag or verb, a flag without its value, or
/// more than [`MAX_ARGS`] arguments.
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Mode, UsageError> {
    let args: Vec<String> = args.into_iter().take(MAX_ARGS + 1).collect();
    if args.len() > MAX_ARGS {
        return Err(UsageError(format!("more than {MAX_ARGS} arguments")));
    }
    match args.first().map(String::as_str) {
        None => return Ok(Mode::Shell(Config::default())),
        Some(first) if !first.starts_with('-') => return Verb::parse(&args).map(Mode::Client),
        _ => {}
    }
    if let [only] = args.as_slice() {
        match only.as_str() {
            "--check" => return Ok(Mode::Check),
            "--help" | "-h" => return Ok(Mode::Usage),
            _ => {}
        }
    }
    let mut cfg = Config::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--metrics" => cfg.metrics = true,
            "--no-blur" => cfg.no_blur = true,
            "--exit-after" => {
                let value = rest
                    .next()
                    .ok_or_else(|| UsageError("--exit-after needs SECONDS".to_owned()))?;
                cfg.exit_after = Some(seconds(value)?);
            }
            other => {
                let shown: String = other.chars().take(MAX_ECHO_CHARS).collect();
                return Err(UsageError(format!("unknown argument {shown:?}")));
            }
        }
    }
    Ok(Mode::Shell(cfg))
}

/// A finite, non-negative number of seconds.
fn seconds(value: &str) -> Result<Duration, UsageError> {
    let invalid = || {
        let shown: String = value.chars().take(MAX_ECHO_CHARS).collect();
        UsageError(format!("invalid --exit-after value {shown:?}"))
    };
    let secs: f64 = value.parse().map_err(|_| invalid())?;
    if !secs.is_finite() || secs < 0.0 || secs > f64::from(u32::MAX) {
        return Err(invalid());
    }
    Ok(Duration::from_secs_f64(secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    fn parse(words: &[&str]) -> Result<Mode, UsageError> {
        parse_args(strings(words))
    }

    #[test]
    fn a_live_command_verb_round_trips_and_is_bounded() {
        let start = Verb::LiveCommandStart {
            token: "41-1700000000123456".to_owned(),
            pid: 41,
            label: "cargo build --release".to_owned(),
        };
        let end = Verb::LiveCommandEnd {
            token: "41-1700000000123456".to_owned(),
            status: 101,
        };
        for verb in [start, end] {
            assert_eq!(Verb::parse(&verb.words()), Ok(verb.clone()), "{verb:?}");
            assert_eq!(parse_args(verb.words()), Ok(Mode::Client(verb)));
        }

        let long = format!("a\n\u{1b}{}", "b".repeat(200));
        match Verb::parse(&strings(&["live", "command-start", "1-2", "41", &long])) {
            Ok(Verb::LiveCommandStart { label, .. }) => {
                assert_eq!(label, format!("a{}", "b".repeat(MAX_LABEL_CHARS - 1)));
            }
            other => panic!("{other:?}"),
        }
        for words in [
            &["live", "command-start", "1-2", "1", "make"][..],
            &["live", "command-start", "x y", "41", "make"],
            &["live", "command-start", "1-2", "41", "\n"],
            &["live", "command-end", "1-2", "256"],
            &["live", "user:secret@host"],
        ] {
            let refused = Verb::parse(&strings(words)).expect_err("refused");
            assert_eq!(refused, bad_live_verb(), "{words:?}");
        }
    }

    #[test]
    fn every_verb_round_trips_through_words_and_parse() {
        let table = [
            (Verb::IslandToggle, "island toggle"),
            (Verb::IslandOpen(PageId::ACTIVITY), "island open activity"),
            (
                Verb::IslandOpen(PageId::NOTIFICATIONS),
                "island open notifications",
            ),
            (Verb::IslandOpen(PageId::TRAY), "island open tray"),
            (Verb::IslandOpen(PageId::PHONE), "island open phone"),
            (Verb::IslandOpen(PageId::MEDIA), "island open media"),
            (Verb::IslandClose, "island close"),
            (Verb::LauncherToggle, "launcher toggle"),
            (Verb::Overview(Presence::Toggle), "overview toggle"),
            (Verb::Overview(Presence::Open), "overview open"),
            (Verb::Overview(Presence::Close), "overview close"),
            (Verb::Shortcuts(Presence::Toggle), "shortcuts toggle"),
            (Verb::Shortcuts(Presence::Open), "shortcuts open"),
            (Verb::Shortcuts(Presence::Close), "shortcuts close"),
            (Verb::NotificationsToggle, "notifications toggle"),
            (Verb::NotificationsDismissAll, "notifications dismiss-all"),
            (Verb::NotificationsClear, "notifications clear"),
            (Verb::Caffeine(Switch::On), "caffeine on"),
            (Verb::Caffeine(Switch::Off), "caffeine off"),
            (Verb::Caffeine(Switch::Toggle), "caffeine toggle"),
            (Verb::NightLight(Switch::On), "nightlight on"),
            (Verb::NightLight(Switch::Off), "nightlight off"),
            (Verb::NightLight(Switch::Toggle), "nightlight toggle"),
            (Verb::Session(PowerAction::Suspend), "session suspend"),
            (Verb::Session(PowerAction::Reboot), "session reboot"),
            (Verb::Session(PowerAction::PowerOff), "session power-off"),
            (Verb::Session(PowerAction::LogOut), "session log-out"),
            (Verb::Lock, "lock"),
            (Verb::LockAndSuspend, "lock suspend"),
            (
                Verb::Clipboard(ClipboardVerb::Select(3)),
                "clipboard select 3",
            ),
            (
                Verb::Clipboard(ClipboardVerb::Remove(0)),
                "clipboard remove 0",
            ),
            (Verb::Clipboard(ClipboardVerb::Clear), "clipboard clear"),
            (Verb::Clipboard(ClipboardVerb::Pause), "clipboard pause"),
            (Verb::Clipboard(ClipboardVerb::Resume), "clipboard resume"),
            (Verb::BubblesSelect, "bubbles select"),
            (Verb::BubblesMinimize, "bubbles minimize"),
            (
                Verb::PhoneMedia(MediaKind::PlayPause),
                "phone media PlayPause",
            ),
            (Verb::PhoneMedia(MediaKind::Next), "phone media Next"),
            (
                Verb::PhoneMedia(MediaKind::Previous),
                "phone media Previous",
            ),
            (Verb::Quit, "quit"),
            (
                Verb::WallpaperSet {
                    target: Target::All,
                    file: "a b.png".to_owned(),
                },
                "wallpaper set all a b.png",
            ),
            (
                Verb::WallpaperSet {
                    target: Target::Output("DP-1".to_owned()),
                    file: "sea.png".to_owned(),
                },
                "wallpaper set DP-1 sea.png",
            ),
            (Verb::WallpaperNext(None), "wallpaper next"),
            (
                Verb::WallpaperNext(Some("DP-1".to_owned())),
                "wallpaper next DP-1",
            ),
            (Verb::WallpaperPrev(None), "wallpaper prev"),
            (
                Verb::WallpaperPrev(Some("DP-1".to_owned())),
                "wallpaper prev DP-1",
            ),
            (Verb::WallpaperMode(FitMode::Fill), "wallpaper mode fill"),
            (Verb::WallpaperMode(FitMode::Fit), "wallpaper mode fit"),
            (
                Verb::WallpaperMode(FitMode::Stretch),
                "wallpaper mode stretch",
            ),
            (
                Verb::WallpaperMode(FitMode::Center),
                "wallpaper mode center",
            ),
            (Verb::WallpaperRetry, "wallpaper retry"),
            (Verb::Volume(VolumeVerb::Up), "volume up"),
            (Verb::Volume(VolumeVerb::Down), "volume down"),
            (Verb::Volume(VolumeVerb::Mute), "volume mute"),
            (Verb::Volume(VolumeVerb::Set(0)), "volume set 0"),
            (Verb::Volume(VolumeVerb::Set(100)), "volume set 100"),
            (Verb::Microphone(MicrophoneVerb::Mute), "microphone mute"),
            (
                Verb::Microphone(MicrophoneVerb::Set(35)),
                "microphone set 35",
            ),
            (
                Verb::Brightness {
                    change: BrightnessVerb::Up,
                    output: None,
                },
                "brightness up",
            ),
            (
                Verb::Brightness {
                    change: BrightnessVerb::Down,
                    output: Some("DP-1".to_owned()),
                },
                "brightness down DP-1",
            ),
            (
                Verb::Brightness {
                    change: BrightnessVerb::Set(80),
                    output: Some("HDMI-A-1".to_owned()),
                },
                "brightness set 80 HDMI-A-1",
            ),
        ];
        for (verb, spelled) in table {
            assert_eq!(verb.words().join(" "), spelled);
            let words = verb.words();
            assert_eq!(Verb::parse(&words), Ok(verb.clone()), "{spelled}");
            let words: Vec<&str> = spelled.split(' ').collect();
            // "a b.png" holds a space: compare through the word list instead.
            if !spelled.contains("a b.png") {
                assert_eq!(parse(&words), Ok(Mode::Client(verb)), "{spelled}");
            }
        }
    }

    #[test]
    fn t_c1_lock_and_lock_suspend_parse_and_unlock_and_every_other_word_are_refused() {
        assert_eq!(Verb::parse(&strings(&["lock"])), Ok(Verb::Lock));
        assert_eq!(
            Verb::parse(&strings(&["lock", "suspend"])),
            Ok(Verb::LockAndSuspend)
        );
        for bad in [
            &["unlock"][..],
            &["lock", "unlock"],
            &["lock", "off"],
            &["lock", "now"],
            &["lock", "suspend", "now"],
            &["lock", "Suspend"],
            &["lock", ""],
            &["unlock", "suspend"],
            &["session", "unlock"],
            &["session", "lock"],
            &["lock-session"],
            &["Lock"],
        ] {
            assert!(Verb::parse(&strings(bad)).is_err(), "{bad:?}");
        }
        // `session suspend` still parses: the shell refuses it by its own
        // rule, with the lock duty on or off (see `energy::verbs`).
        assert_eq!(
            Verb::parse(&strings(&["session", "suspend"])),
            Ok(Verb::Session(PowerAction::Suspend))
        );
        assert!(USAGE.contains("lock suspend"));
        // No verb word that undoes a lock exists anywhere in the grammar.
        assert!(!USAGE.contains("unlock"));
    }

    #[test]
    fn level_verbs_reject_bad_payloads_and_stay_within_the_word_bound() {
        for bad in [
            &["volume"][..],
            &["volume", "louder"],
            &["volume", "set"],
            &["volume", "set", "101"],
            &["volume", "set", "-1"],
            &["volume", "set", "5", "extra"],
            &["volume", "up", "now"],
            &["microphone"],
            &["microphone", "up"],
            &["microphone", "set", "x"],
            &["brightness"],
            &["brightness", "mute"],
            &["brightness", "set", "101", "DP-1"],
            &["brightness", "up", "a/b"],
            &["brightness", "up", ""],
            &["brightness", "set", "5", "DP-1", "extra"],
        ] {
            assert!(Verb::parse(&strings(bad)).is_err(), "{bad:?}");
        }
        // The longest of them is a verb of exactly the bound.
        assert_eq!(
            Verb::parse(&strings(&["brightness", "set", "5", "DP-1"])).map(|v| v.words().len()),
            Ok(MAX_VERB_WORDS)
        );
    }

    #[test]
    fn bubbles_and_phone_verbs_accept_only_their_words() {
        let long = "x".repeat(4096);
        for bad in [
            &["bubbles"][..],
            &["bubbles", "restore"],
            &["bubbles", "select", "now"],
            &["bubbles", "Minimize"],
            &["bubbles", &long],
            &["phone"],
            &["phone", "media"],
            &["phone", "media", "play"],
            &["phone", "media", "playpause"],
            &["phone", "media", "Stop"],
            &["phone", "media", "Pause"],
            &["phone", "media", "Play"],
            &["phone", "media", "Next", "extra"],
            &["phone", "media", "Next\n"],
            &["phone", "media", ""],
            &["phone", "media", &long],
            &["phone", "ring"],
        ] {
            assert!(Verb::parse(&strings(bad)).is_err(), "{bad:?}");
        }
        let err = Verb::parse(&strings(&["phone", "media", &long])).expect_err("long");
        assert!(err.to_string().len() < 100, "{err}");
        assert!(USAGE.contains("bubbles select") && USAGE.contains("phone media"));
    }

    #[test]
    fn wallpaper_verbs_reject_bad_payloads() {
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let fits = format!("{}.png", "x".repeat(MAX_NAME_BYTES - 4));
        for bad in [
            &["wallpaper", "set", "all", "dir/a.png"][..],
            &["wallpaper", "set", "all", ".sea.png"],
            &["wallpaper", "set", "all", "a\\b.png"],
            &["wallpaper", "set", "all", "notes.txt"],
            &["wallpaper", "set", "a/b", "a.png"],
            &["wallpaper", "set", ".x", "a.png"],
            &["wallpaper", "set", "all", "../a.png"],
            &["wallpaper", "set", "all", ".."],
            &["wallpaper", "set", "all", "."],
            &["wallpaper", "set", "all", "a\0.png"],
            &["wallpaper", "set", "all", ""],
            &["wallpaper", "set", "", "a.png"],
            &["wallpaper", "set", "all", &long],
            &["wallpaper", "set", &long, "a.png"],
            &["wallpaper", "set", "all"],
            &["wallpaper", "set"],
            &["wallpaper", "set", "all", "a.png", "extra"],
            &["wallpaper", "next", "DP-1", "extra"],
            &["wallpaper", "next", ""],
            &["wallpaper", "prev", "a\nb"],
            &["wallpaper", "mode", "tile"],
            &["wallpaper", "mode", "Fill"],
            &["wallpaper", "mode"],
            &["wallpaper", "retry", "now"],
            &["wallpaper"],
        ] {
            assert!(Verb::parse(&strings(bad)).is_err(), "{bad:?}");
        }
        assert!(Verb::parse(&strings(&["wallpaper", "set", "all", &fits])).is_ok());
        let err = Verb::parse(&strings(&["wallpaper", "mode", &long])).expect_err("mode");
        assert!(err.to_string().len() < 100, "{err}");
    }

    #[test]
    fn every_accepted_name_survives_the_settings_clamp() {
        use celestina_settings::shell_file::{Settings, Store};
        let names = [
            "a.png",
            "a b.png",
            "DP-1",
            "all",
            ".sea.png",
            "a\\b.png",
            "notes.txt",
            "a/b",
            "..",
            ".",
            "x\ny",
            "\u{e9}.webp",
            "A.JPG",
            "",
        ];
        for target in names {
            for file in names {
                let args = strings(&["wallpaper", "set", target, file]);
                let Ok(Verb::WallpaperSet { .. }) = Verb::parse(&args) else {
                    continue;
                };
                let store = Store::new(Settings::default());
                let pending = store.stage(|s| {
                    s.wallpaper
                        .outputs
                        .insert(target.to_owned(), file.to_owned());
                });
                assert_eq!(
                    pending
                        .wanted()
                        .wallpaper
                        .outputs
                        .get(target)
                        .map(String::as_str),
                    Some(file),
                    "{target:?} {file:?}"
                );
            }
        }
    }

    #[test]
    fn unknown_verbs_are_usage_errors() {
        for bad in [
            &["island", "fly"][..],
            &["island", "open", "menu"],
            &["island", "open"],
            &["island"],
            &["Island", "toggle"],
            &["quit", "now"],
            &["caffeine"],
            &["caffeine", "maybe"],
            &["caffeine", "on", "now"],
            &["nightlight", "Toggle"],
            &["idle", "on"],
            &["session"],
            &["session", "poweroff"],
            &["session", "reboot", "now"],
            &["clipboard"],
            &["clipboard", "select"],
            &["clipboard", "select", "-1"],
            &["clipboard", "select", "99999"],
            &["clipboard", "remove", "x"],
            &["clipboard", "clear", "all"],
            &["clipboard", "list"],
            &["clipboard", "show", "0"],
            &["clipboard", "get", "0"],
        ] {
            assert!(Verb::parse(&strings(bad)).is_err(), "{bad:?}");
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert_eq!(
            Verb::parse(&strings(&["island", "fly"])),
            Err(UsageError("unknown verb \"island fly\"".to_owned()))
        );
        // `celestina` followed by 200 arguments: refused by count, and the
        // message does not repeat them.
        let many: Vec<String> = std::iter::repeat_n("island".to_owned(), 200).collect();
        let err = parse_args(many.clone()).expect_err("too many arguments");
        assert!(err.to_string().len() < 100, "{err}");
        let err = Verb::parse(&many).expect_err("too many words");
        assert!(err.to_string().len() < 100, "{err}");
        // A long word is cut in the message.
        let long = "x".repeat(10_000);
        let err = Verb::parse(&[long]).expect_err("unknown");
        assert!(err.to_string().len() < 100, "{err}");
    }

    #[test]
    fn shell_mode_flags() {
        assert_eq!(parse(&[]), Ok(Mode::Shell(Config::default())));
        assert_eq!(
            parse(&["--exit-after", "3"]),
            Ok(Mode::Shell(Config {
                exit_after: Some(Duration::from_secs(3)),
                ..Config::default()
            }))
        );
        assert_eq!(
            parse(&["--metrics"]),
            Ok(Mode::Shell(Config {
                metrics: true,
                ..Config::default()
            }))
        );
        assert_eq!(
            parse(&["--no-blur"]),
            Ok(Mode::Shell(Config {
                no_blur: true,
                ..Config::default()
            }))
        );
        assert_eq!(
            parse(&["--exit-after", "2.5", "--metrics", "--no-blur"]),
            Ok(Mode::Shell(Config {
                exit_after: Some(Duration::from_millis(2500)),
                no_blur: true,
                metrics: true,
            }))
        );
        assert_eq!(parse(&["--check"]), Ok(Mode::Check));
        assert_eq!(parse(&["--help"]), Ok(Mode::Usage));
        assert_eq!(parse(&["-h"]), Ok(Mode::Usage));
        for bad in [
            &["--exit-after"][..],
            &["--exit-after", "soon"],
            &["--exit-after", "-1"],
            &["--exit-after", "inf"],
            &["--exit-after", "NaN"],
            &["--bogus"],
            &["--check", "--metrics"],
            &["--metrics", "island", "toggle"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    // ---- Characterisation (CEL-2-A, spec 6.7): pinned before `Page` becomes a
    // table identifier; they must pass unchanged.

    #[test]
    fn page_words_and_order_are_pinned() {
        let words: Vec<&str> = PageId::all().into_iter().map(PageId::word).collect();
        // "En vivo" leads (CEL-D-049); the three pages of 1.0.0 keep their
        // words and order after it; the glance, clipboard, connectivity, phone
        // and media pages follow them in table order.
        assert_eq!(
            words,
            [
                "live",
                "activity",
                "notifications",
                "tray",
                "sysmon",
                "clock",
                "clipboard",
                "network",
                "bluetooth",
                "power",
                "phone",
                "media"
            ]
        );
        assert_eq!(
            PageId::all(),
            [
                PageId::LIVE,
                PageId::ACTIVITY,
                PageId::NOTIFICATIONS,
                PageId::TRAY,
                PageId::SYSMON,
                PageId::CLOCK,
                PageId::CLIPBOARD,
                PageId::NETWORK,
                PageId::BLUETOOTH,
                PageId::POWER,
                PageId::PHONE,
                PageId::MEDIA
            ]
        );
    }

    #[test]
    fn every_accepted_verb_string_parses_to_its_verb() {
        let table: [(&[&str], Verb); 12] = [
            (&["island", "toggle"], Verb::IslandToggle),
            (
                &["island", "open", "activity"],
                Verb::IslandOpen(PageId::ACTIVITY),
            ),
            (
                &["island", "open", "notifications"],
                Verb::IslandOpen(PageId::NOTIFICATIONS),
            ),
            (&["island", "open", "tray"], Verb::IslandOpen(PageId::TRAY)),
            (&["island", "close"], Verb::IslandClose),
            (&["launcher", "toggle"], Verb::LauncherToggle),
            (&["overview", "toggle"], Verb::Overview(Presence::Toggle)),
            (&["shortcuts", "close"], Verb::Shortcuts(Presence::Close)),
            (&["notifications", "toggle"], Verb::NotificationsToggle),
            (
                &["notifications", "dismiss-all"],
                Verb::NotificationsDismissAll,
            ),
            (&["notifications", "clear"], Verb::NotificationsClear),
            (&["quit"], Verb::Quit),
        ];
        for (words, verb) in table {
            assert_eq!(Verb::parse(&strings(words)), Ok(verb), "{words:?}");
        }
    }

    #[test]
    fn every_refused_verb_string_is_refused_with_its_message() {
        let table: [(&[&str], &str); 16] = [
            (&[], "unknown verb \"\""),
            (&["island"], "unknown verb \"island\""),
            (&["island", "open"], "unknown verb \"island open\""),
            (
                &["island", "open", "menu"],
                "unknown verb \"island open menu\"",
            ),
            (
                &["island", "open", "Activity"],
                "unknown verb \"island open Activity\"",
            ),
            (&["island", "open", ""], "unknown verb \"island open \""),
            (&["island", "fly"], "unknown verb \"island fly\""),
            (&["Island", "toggle"], "unknown verb \"Island toggle\""),
            (&["quit", "now"], "unknown verb \"quit now\""),
            (&["launcher"], "unknown verb \"launcher\""),
            (&["overview"], "unknown verb \"overview\""),
            (&["shortcuts", "fly"], "unknown verb \"shortcuts fly\""),
            (&["notifications"], "unknown verb \"notifications\""),
            (
                &["notifications", "dismiss"],
                "unknown verb \"notifications dismiss\"",
            ),
            (
                &["island", "open", "tray", "now"],
                "unknown verb \"island open tray now\"",
            ),
            (
                &["island", "open", "tray", "now", "please"],
                "a verb has at most 4 words, not 5",
            ),
        ];
        for (words, message) in table {
            let err = Verb::parse(&strings(words)).expect_err("refused");
            assert_eq!(err.to_string(), message, "{words:?}");
        }
    }

    #[test]
    fn the_usage_text_names_every_page_word() {
        assert!(USAGE.contains("island open live|activity|notifications|tray|sysmon|clock|clipboard|network|bluetooth|power|phone|media"));
    }

    #[test]
    fn the_usage_text_lists_the_piece_tables_pages() {
        let words: Vec<&str> = PageId::all().into_iter().map(PageId::word).collect();
        assert!(USAGE.contains(&format!("island open {}\n", words.join("|"))));
    }
}
