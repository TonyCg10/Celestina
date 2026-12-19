// language-contract: allow-non-english (tests name a localised music folder, as in the Qt build)
//! What the rest of the desktop sees while Fluorita plays.
//!
//! MPRIS2 is how a shell panel, the media keys and Magnetita's phone link all
//! read one source of truth instead of three. This module publishes it and
//! nothing else: the state it reports is what the player already confirmed from
//! the engine, and a control that arrives over the bus becomes exactly the same
//! `PlaybackRequest` a click would.
//!
//! Two rules from the suite's contract shape it:
//!
//! - **Best effort.** A session bus that is missing, a name already taken, a
//!   send that fails — none of it may stop playback or the window. Everything
//!   here degrades to silence.
//! - **Nothing invented.** `PlaybackStatus` moves when the engine reports, not
//!   when a request is sent, and a length or a title that is not known is
//!   simply absent from the metadata rather than guessed at.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fluorita_core::{PlaybackRequest, PlaybackState, Speed};
use zbus::zvariant::{ObjectPath, Value};

const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";

/// What the player has confirmed, in the shape MPRIS asks for.
#[derive(Clone, Debug, Default)]
pub struct NowPlaying {
    pub state: PlaybackState,
    pub path: Option<PathBuf>,
    pub title: Option<String>,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub volume: f64,
    /// The playback rate the engine confirmed.
    pub rate: f64,
    pub seekable: bool,
}

impl NowPlaying {
    /// The rate MPRIS publishes: what the engine confirmed, or the normal rate
    /// before anything was — the spec forbids zero and a negative rate, and
    /// a panel dividing by one would show nonsense.
    fn published_rate(&self) -> f64 {
        if self.rate.is_finite() && self.rate > 0.0 {
            self.rate
        } else {
            Speed::NORMAL.rate()
        }
    }

    /// The MPRIS word for the confirmed state. `Opening` is deliberately
    /// reported as stopped: nothing is playing yet, and saying otherwise would
    /// put a phone's lock screen into a state the engine never confirmed.
    fn status(&self) -> &'static str {
        match self.state {
            PlaybackState::Playing => "Playing",
            PlaybackState::Paused => "Paused",
            PlaybackState::Idle
            | PlaybackState::Opening
            | PlaybackState::Ended
            | PlaybackState::Failed => "Stopped",
        }
    }

    /// The metadata map. A field that is not known is left out entirely —
    /// consumers treat an absent key as unknown, which is the truth.
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        let mut map: HashMap<String, Value<'static>> = HashMap::new();
        // A track id is required by the spec and must be a valid object path.
        map.insert(
            "mpris:trackid".to_owned(),
            Value::from(
                ObjectPath::try_from("/org/celestina/fluorita/track/0")
                    .unwrap_or_else(|_| ObjectPath::from_static_str_unchecked("/")),
            ),
        );
        if let Some(title) = &self.title {
            map.insert("xesam:title".to_owned(), Value::from(title.clone()));
        }
        if let Some(path) = &self.path {
            if let Some(url) = fluorita_core::file_uri(path) {
                map.insert("xesam:url".to_owned(), Value::from(url));
            }
            if let Some(art) = art_url(path) {
                map.insert("mpris:artUrl".to_owned(), Value::from(art));
            }
        }
        if let Some(duration) = self.duration {
            map.insert(
                "mpris:length".to_owned(),
                Value::from(microseconds(duration)),
            );
        }
        map
    }
}

/// The cover the shared cache already holds, if something produced it. Nothing
/// is generated here: a panel asking what is playing must not start a decoder.
fn art_url(source: &Path) -> Option<String> {
    let cache = celestina_core::xdg::cache_home()?.join("thumbnails");
    let entry = fluorita_core::large_thumbnail_path(&cache, source)?;
    entry.is_file().then(|| fluorita_core::file_uri(&entry))?
}

fn microseconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
}

/// What a bus client asked for, translated into the player's own vocabulary.
type Control = Arc<dyn Fn(PlaybackRequest) + Send + Sync>;

/// What a `Rate` write asks the player for.
///
/// The spec says a client should not set zero and that a player receiving it
/// acts as if `Pause` was called; any other rate is the same request the speed
/// menu makes, clamped by the domain to the rates this player offers. A value
/// that is no number asks for nothing.
fn rate_request(rate: f64) -> Option<PlaybackRequest> {
    if rate.is_nan() {
        None
    } else if rate <= 0.0 {
        Some(PlaybackRequest::Pause)
    } else {
        Some(PlaybackRequest::SetSpeed(Speed::new(rate)))
    }
}

/// A position that moved by more than this between two confirmed reports did
/// not get there by playing: reports arrive several times a second, so the only
/// way to cross it inside one track is a seek.
const SEEK_JUMP: Duration = Duration::from_secs(2);

/// Whether two consecutive positions of the same track describe a seek.
fn is_seek(before: Duration, after: Duration) -> bool {
    after.abs_diff(before) >= SEEK_JUMP
}

/// The published service. Dropping it stops publishing.
pub struct Mpris {
    now: Arc<Mutex<NowPlaying>>,
    /// Wakes the serving thread so it emits what changed. One pending nudge is
    /// enough: the thread reads the latest snapshot, so a queue of them would
    /// only make it emit the same values twice.
    nudge: std::sync::mpsc::SyncSender<()>,
}

impl Mpris {
    /// Starts publishing on the session bus.
    ///
    /// `name` is the well-known name the desktop looks for
    /// (`org.mpris.MediaPlayer2.` and an element naming this build), and
    /// `control` receives every transport request that arrives over the bus.
    /// Returns `None` when there is no session bus or the name is taken —
    /// neither is an error worth showing anyone.
    pub fn start(name: &'static str, control: Control) -> Option<Self> {
        let now = Arc::new(Mutex::new(NowPlaying::default()));
        let served = Arc::clone(&now);
        let (nudge, woken) = std::sync::mpsc::sync_channel(1);

        let started = std::thread::Builder::new()
            .name("fluorita-mpris".to_owned())
            .spawn(move || serve(name, &served, &control, &woken));
        started.ok()?;

        Some(Self { now, nudge })
    }

    /// Publishes what the player just confirmed.
    pub fn publish(&self, now: NowPlaying) {
        // A poisoned lock would mean the serving thread panicked mid-update;
        // there is nothing useful to do about it here, and playback continues.
        if let Ok(mut slot) = self.now.lock() {
            *slot = now;
        }
        // Best effort by design: a full channel already has a nudge waiting and
        // a closed one means the service is gone. Neither may touch playback.
        let _ = self.nudge.try_send(());
    }
}

/// Emits what actually changed between two confirmed states.
///
/// Writing the mutex alone published nothing: `PropertiesChanged` is a signal
/// the interface has to send, so every consumer of the spec — `playerctl`, a
/// panel, a phone's lock screen — sat on whatever it read the first time.
fn announce(
    player: &zbus::blocking::object_server::InterfaceRef<Player>,
    before: &NowPlaying,
    after: &NowPlaying,
) {
    let emitter = player.signal_emitter();
    let interface = player.get();

    if before.status() != after.status() {
        let _ = zbus::block_on(interface.playback_status_changed(emitter));
    }
    // The metadata map is derived from exactly these three, so comparing them
    // avoids building it twice per report to find out nothing moved.
    if before.path != after.path || before.title != after.title || before.duration != after.duration
    {
        let _ = zbus::block_on(interface.metadata_changed(emitter));
    }
    if (before.volume - after.volume).abs() > f64::EPSILON {
        let _ = zbus::block_on(interface.volume_changed(emitter));
    }
    if (before.published_rate() - after.published_rate()).abs() > f64::EPSILON {
        let _ = zbus::block_on(interface.rate_changed(emitter));
    }
    // `Position` is deliberately not a change-notified property in the spec:
    // a player emitting it per frame would be a broadcast storm. A jump is the
    // one thing consumers cannot infer, and `Seeked` is how it is told.
    if before.path == after.path && is_seek(before.position, after.position) {
        let _ = zbus::block_on(Player::seeked(emitter, microseconds(after.position)));
    }
}

fn serve(
    name: &str,
    now: &Arc<Mutex<NowPlaying>>,
    control: &Control,
    woken: &std::sync::mpsc::Receiver<()>,
) {
    let root = Root;
    let player = Player {
        now: Arc::clone(now),
        control: Arc::clone(control),
    };

    let Ok(connection) = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.name(name))
        .and_then(|builder| builder.serve_at(OBJECT_PATH, root))
        .and_then(|builder| builder.serve_at(OBJECT_PATH, player))
        .and_then(zbus::blocking::connection::Builder::build)
    else {
        // No session bus, or another Fluorita already owns the name. Playback
        // is unaffected; the desktop simply does not see this one.
        return;
    };

    // The exported interface, kept for the process: emitting a change needs the
    // same registration the object server answers property reads from.
    let Ok(exported) = connection
        .object_server()
        .interface::<_, Player>(OBJECT_PATH)
    else {
        // Serving without announcing is still better than not serving; the
        // connection below keeps the read-only view alive.
        let _connection = connection;
        loop {
            std::thread::park();
        }
    };

    let mut announced = NowPlaying::default();
    // Ends when the player drops the service, which is the process leaving.
    while woken.recv().is_ok() {
        let Ok(current) = now.lock().map(|now| now.clone()) else {
            break;
        };
        announce(&exported, &announced, &current);
        announced = current;
    }

    // Keep the connection — and the service — alive for the process.
    let _connection = connection;
}

/// `org.mpris.MediaPlayer2`: what the application is.
struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    /// Raising needs a compositor path this application does not have, so it
    /// says so rather than accepting and doing nothing.
    fn raise(&self) {}

    fn quit(&self) {}

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        "Fluorita"
    }

    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        celestina_core::activation::FLUORITA.0
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        vec!["file".to_owned()]
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// `org.mpris.MediaPlayer2.Player`: what is playing and how to steer it.
struct Player {
    now: Arc<Mutex<NowPlaying>>,
    control: Control,
}

impl Player {
    fn snapshot(&self) -> NowPlaying {
        self.now.lock().map(|now| now.clone()).unwrap_or_default()
    }

    fn ask(&self, request: PlaybackRequest) {
        (self.control)(request);
    }
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play(&self) {
        self.ask(PlaybackRequest::Play);
    }

    fn pause(&self) {
        self.ask(PlaybackRequest::Pause);
    }

    fn play_pause(&self) {
        // Which way it goes is decided from what the engine last confirmed,
        // never from what was last asked for.
        let request = if matches!(self.snapshot().state, PlaybackState::Playing) {
            PlaybackRequest::Pause
        } else {
            PlaybackRequest::Play
        };
        self.ask(request);
    }

    fn stop(&self) {
        self.ask(PlaybackRequest::Stop);
    }

    /// Relative seek, in microseconds, as the spec defines it.
    fn seek(&self, offset: i64) {
        let now = self.snapshot();
        let current = i64::try_from(now.position.as_micros()).unwrap_or(i64::MAX);
        let target = current.saturating_add(offset).max(0);
        self.ask(PlaybackRequest::Seek(Duration::from_micros(
            target.unsigned_abs(),
        )));
    }

    /// Absolute seek. The track id is ignored: this player has one item, and
    /// refusing on a stale id would only make a panel's scrubber feel broken.
    fn set_position(&self, _track: ObjectPath<'_>, position: i64) {
        self.ask(PlaybackRequest::Seek(Duration::from_micros(
            position.max(0).unsigned_abs(),
        )));
    }

    fn open_uri(&self, _uri: &str) {}

    /// The spec's own notification for a position that did not get there by
    /// playing. Without it a panel's scrubber only ever moves when it is the
    /// one that moved it.
    #[zbus(signal)]
    async fn seeked(
        signal_emitter: &zbus::object_server::SignalEmitter<'_>,
        position: i64,
    ) -> zbus::Result<()>;

    fn next(&self) {}

    fn previous(&self) {}

    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.snapshot().status().to_owned()
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        self.snapshot().metadata()
    }

    #[zbus(property)]
    fn position(&self) -> i64 {
        microseconds(self.snapshot().position)
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        self.snapshot().volume
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        self.ask(PlaybackRequest::SetVolume(volume.clamp(0.0, 1.0)));
    }

    /// The rate the engine confirmed, never the one last asked for.
    #[zbus(property)]
    fn rate(&self) -> f64 {
        self.snapshot().published_rate()
    }

    #[zbus(property)]
    fn set_rate(&self, rate: f64) {
        if let Some(request) = rate_request(rate) {
            self.ask(request);
        }
    }

    /// The domain's bounds, which are the rates the speed menu offers.
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        Speed::SLOWEST
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        Speed::FASTEST
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        self.snapshot().path.is_some()
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        self.snapshot().path.is_some()
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        self.snapshot().seekable
    }

    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }

    /// One item at a time: there is no queue to step through, and claiming
    /// otherwise would put dead buttons on every panel.
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{is_seek, microseconds, rate_request, NowPlaying, Value, OBJECT_PATH};
    use fluorita_core::{PlaybackRequest, PlaybackState, Speed};
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn the_status_is_what_the_engine_confirmed() {
        let playing = NowPlaying {
            state: PlaybackState::Playing,
            ..NowPlaying::default()
        };
        assert_eq!(playing.status(), "Playing");

        // Opening is not playing: a lock screen that said otherwise would be
        // showing a state the engine never reported.
        let opening = NowPlaying {
            state: PlaybackState::Opening,
            ..NowPlaying::default()
        };
        assert_eq!(opening.status(), "Stopped");
        assert_eq!(
            NowPlaying {
                state: PlaybackState::Paused,
                ..NowPlaying::default()
            }
            .status(),
            "Paused"
        );
    }

    #[test]
    fn an_unknown_field_is_absent_rather_than_guessed() {
        let bare = NowPlaying {
            state: PlaybackState::Playing,
            path: Some(PathBuf::from("/home/toni/Música/pista.mp3")),
            ..NowPlaying::default()
        };
        let metadata = bare.metadata();

        assert!(
            metadata.contains_key("mpris:trackid"),
            "el id es obligatorio"
        );
        assert!(metadata.contains_key("xesam:url"));
        assert!(!metadata.contains_key("xesam:title"));
        assert!(!metadata.contains_key("mpris:length"));
    }

    #[test]
    fn a_known_track_carries_its_title_and_length() {
        let known = NowPlaying {
            state: PlaybackState::Playing,
            path: Some(PathBuf::from("/home/toni/Música/pista con espacio.mp3")),
            title: Some("Pista".to_owned()),
            duration: Some(Duration::from_secs(213)),
            ..NowPlaying::default()
        };
        let metadata = known.metadata();

        assert_eq!(
            metadata.get("xesam:title"),
            Some(&Value::from("Pista".to_owned()))
        );
        // The URL is the suite's frozen `file://` spelling, so a space survives.
        assert!(metadata
            .get("xesam:url")
            .map(ToString::to_string)
            .is_some_and(|url| url.contains("%20")));
        // Microseconds, as the spec spells a length.
        assert_eq!(
            metadata.get("mpris:length"),
            Some(&Value::from(213_000_000_i64))
        );
    }

    #[test]
    fn ordinary_progress_is_not_announced_as_a_seek() {
        // Reports arrive several times a second, so this is what playing looks
        // like; announcing `Seeked` for it would be a broadcast storm.
        assert!(!is_seek(
            Duration::from_millis(4_000),
            Duration::from_millis(4_250)
        ));
    }

    #[test]
    fn a_jump_in_either_direction_is_a_seek() {
        assert!(is_seek(Duration::from_secs(10), Duration::from_secs(90)));
        assert!(is_seek(Duration::from_secs(90), Duration::from_secs(10)));
    }

    #[test]
    fn the_bus_name_and_path_are_the_spec_ones() {
        assert!(crate::player::MPRIS_NAME.starts_with("org.mpris.MediaPlayer2."));
        assert_eq!(OBJECT_PATH, "/org/mpris/MediaPlayer2");
        assert_eq!(microseconds(Duration::from_millis(1_500)), 1_500_000);
    }

    #[test]
    fn the_rate_published_is_the_one_the_engine_confirmed() {
        let faster = NowPlaying {
            rate: 1.5,
            ..NowPlaying::default()
        };
        assert!((faster.published_rate() - 1.5).abs() < f64::EPSILON);
        // Before any report the rate is the normal one, never zero.
        assert!((NowPlaying::default().published_rate() - 1.0).abs() < f64::EPSILON);
        let nonsense = NowPlaying {
            rate: f64::NAN,
            ..NowPlaying::default()
        };
        assert!((nonsense.published_rate() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_rate_written_over_the_bus_is_the_speed_menus_request() {
        assert_eq!(
            rate_request(2.0),
            Some(PlaybackRequest::SetSpeed(Speed::new(2.0)))
        );
        // Out of range is clamped by the domain, exactly as the menu is.
        assert_eq!(
            rate_request(100.0),
            Some(PlaybackRequest::SetSpeed(Speed::new(Speed::FASTEST)))
        );
        // Zero is the spec's way of saying pause.
        assert_eq!(rate_request(0.0), Some(PlaybackRequest::Pause));
        assert_eq!(rate_request(f64::NAN), None);
    }
}
