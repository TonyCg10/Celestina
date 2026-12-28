//! The Island's live activities (CEL-D-049): music, the recording, the
//! Bluetooth file, a disk eject, the phone's call, a pending restart, a long
//! terminal command, the files on the tray, a notification with progress, a
//! window that asks for attention and the minimized windows mapped to
//! [`Activity`]s, the microphone and screen share dots, and what a button on
//! one of them asks of its source.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

use celestina_settings::island::IslandSettings;
use celestina_shell::{
    audio::Capture,
    bounded::bounded,
    live::{Action, Activity, ActivityIcon, Kind, NoticeButton, NoticeVerb, Place},
    melibea::Window,
    notifications::{Image, Notification, MAX_LIVE_LABEL_CHARS},
    phone::{CallState, PhoneState},
    storage::StorageState,
};

use crate::{
    connectivity::TransferState,
    copy,
    island::live::{
        commands::{Commands, Run, State},
        files::Held,
    },
    media::{MediaCommand, PlayerView},
    notifications::excerpt,
    pieces,
    providers::{
        calisto::Scan,
        magnetita::CallWord,
        niri::{ScreenCast, Stoppable, Window as NiriWindow},
        restart::Offer,
    },
    recording::{self, Phase, Published},
};

/// What the sources hold now.
#[derive(Clone, Copy, Debug)]
pub struct Sources<'a> {
    /// The player shown, while the media duty follows the bus.
    pub player: Option<&'a PlayerView>,
    pub recording: Published,
    pub transfer: Option<&'a TransferState>,
    pub storage: &'a StorageState,
    pub phone: &'a PhoneState,
    /// The restart a new kernel asks for; `None` also while it is turned off.
    pub restart: Option<Offer>,
    /// Calisto's running scan; `None` also while it is turned off.
    pub scan: Option<&'a Scan>,
    /// The files on the tray; `None` while it is empty.
    pub files: Option<Held>,
    /// The long terminal commands; none while they are turned off.
    pub commands: &'a Commands,
    /// The live notifications; [`Notification::is_live`] tells the activities.
    pub notices: &'a [Notification],
    /// Since when each of those runs.
    pub jobs: &'a Jobs,
    /// The bar's layout has the player's piece.
    pub player_piece: bool,
    /// The windows Melibea keeps minimized, the oldest first.
    pub kept: &'a [Window],
    /// How many of their icons are shown.
    pub kept_max: usize,
    /// niri's windows; none while attention is turned off.
    pub windows: &'a [NiriWindow],
    pub dismissed: &'a Dismissed,
}

/// What a button asks of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Media(MediaCommand),
    Recording(recording::Command),
    CancelTransfer,
    Call(CallWord),
    StopScan,
    /// Send the files of the tray to the phone, scan them, or let go of them.
    ToPhone,
    Analyze,
    Empty,
    /// Restart the computer, once the worker has checked it again.
    Restart,
    /// The action of this key on this notification.
    Invoke(u32, String),
}

/// Since when each live notification runs, by the shell's clock (Unix
/// milliseconds): the notification worker's own stops while the pointer holds
/// the banners, so a short job after that would count as an old one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Jobs {
    since: HashMap<u32, u64>,
    /// How long one runs before it is shown.
    after_ms: u64,
}

impl Jobs {
    /// Takes in what runs at `now_ms`; a job shows once it has run `after_ms`.
    pub fn follow(&mut self, notices: &[Notification], after_ms: u32, now_ms: u64) {
        self.after_ms = after_ms.into();
        let live = |id: u32| notices.iter().any(|n| n.id == id && n.is_live());
        self.since.retain(|id, _| live(*id));
        for notice in notices.iter().filter(|n| n.is_live()) {
            let since = self.since.entry(notice.id).or_insert(now_ms);
            // The clock was set back.
            *since = (*since).min(now_ms);
        }
    }

    /// When job `id` began, once it has run long enough to be shown.
    fn shown_since(&self, id: u32, now_ms: u64) -> Option<u64> {
        let since = *self.since.get(&id)?;
        (since.saturating_add(self.after_ms) <= now_ms).then_some(since)
    }

    /// How many milliseconds until the next job is to be shown.
    #[must_use]
    pub fn next_in(&self, now_ms: u64) -> Option<u64> {
        self.since
            .values()
            .filter_map(|since| since.saturating_add(self.after_ms).checked_sub(now_ms))
            .filter(|left| *left > 0)
            .min()
    }
}

/// The windows that ask for attention: urgent, and not the focused one.
pub fn asking(windows: &[NiriWindow]) -> impl Iterator<Item = &NiriWindow> {
    windows.iter().filter(|w| w.is_urgent && !w.is_focused)
}

/// The window the attention activity `id` is about.
#[must_use]
pub fn attended(id: u64, windows: &[NiriWindow]) -> Option<u64> {
    asking(windows)
        .find(|w| attention_id(w.id) == id)
        .map(|w| w.id)
}

fn attention_id(window: u64) -> u64 {
    activity_id(Kind::Attention, &window.to_string())
}

/// The windows whose attention was put away, each until it is calm.
#[derive(Clone, Debug, Default)]
pub struct Dismissed(HashSet<u64>);

impl Dismissed {
    /// Forgets those that are no longer urgent, or gone.
    pub fn follow(&mut self, windows: &[NiriWindow]) {
        self.0
            .retain(|id| windows.iter().any(|w| w.id == *id && w.is_urgent));
    }

    /// Puts away the window of the attention activity `id`.
    pub fn dismiss(&mut self, id: u64, windows: &[NiriWindow]) {
        self.0.extend(attended(id, windows));
    }
}

/// A window that asks for attention, under its application's name.
fn attention(window: &NiriWindow) -> Activity {
    let app = [&window.app_name, &window.app_id]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .map_or(copy::LIVE_ATTENTION_SOMEONE, String::as_str);
    let title = window.title.as_deref().unwrap_or_default();
    Activity {
        icon: window
            .icon
            .clone()
            .map_or(ActivityIcon::Kind, ActivityIcon::App),
        ..activity(
            Kind::Attention,
            &window.id.to_string(),
            &copy::live_attention(app),
            title.lines().next().unwrap_or_default().to_owned(),
        )
    }
}

/// Who uses the microphone or the camera and whether the screen is shared:
/// the dots on the time's line. They are not activities: they take no side and nothing hides
/// them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Privacy {
    pub mic: Option<Microphone>,
    /// The applications with the camera open; one dot for all of them.
    pub camera: Vec<Camera>,
    pub screen: Option<Screen>,
}

impl Privacy {
    #[must_use]
    pub fn any(&self) -> bool {
        self.mic.is_some() || !self.camera.is_empty() || self.screen.is_some()
    }
}

/// The applications recording from a microphone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Microphone {
    /// The first one's name; empty when it gave none.
    pub who: String,
    /// Every one of them is muted.
    pub muted: bool,
}

/// An application with the camera open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Camera {
    pub who: String,
    /// Its local `HH:MM`; empty when it cannot be told.
    pub since: String,
}

/// The screencasts streaming now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// The sessions niri can stop; none for a wlr-screencopy one.
    pub sessions: Vec<u64>,
}

/// What a button on a dot's card asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrivacyAct {
    /// Mute (`true`) or unmute the applications recording.
    MuteMic(bool),
    StopShare,
}

/// The dots for what records and what is cast now. `new_niri` is whether
/// niri can stop an image copy ([`Stoppable::NewNiri`]).
#[must_use]
pub fn privacy(
    captures: &[Capture],
    casts: &[ScreenCast],
    camera: Vec<Camera>,
    new_niri: bool,
) -> Privacy {
    Privacy {
        camera,
        mic: captures.first().map(|first| Microphone {
            who: first.name.clone(),
            muted: captures.iter().all(|capture| capture.muted),
        }),
        screen: (!casts.is_empty()).then(|| Screen {
            sessions: casts
                .iter()
                .filter(|cast| match cast.stop {
                    Stoppable::Always => true,
                    Stoppable::NewNiri => new_niri,
                    Stoppable::Never => false,
                })
                .map(|cast| cast.session_id)
                .collect(),
        }),
    }
}

/// The id of the activity of `kind` that `source` tells apart: the same for
/// as long as it runs.
#[must_use]
pub fn activity_id(kind: Kind, source: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (kind, source).hash(&mut hasher);
    hasher.finish()
}

fn activity(kind: Kind, source: &str, title: &str, detail: String) -> Activity {
    Activity {
        id: activity_id(kind, source),
        kind,
        title: title.to_owned(),
        detail,
        progress: None,
        started_ms: 0,
        wide: false,
        paused: false,
        ringing: false,
        armed: false,
        ending: false,
        no_bar: false,
        no_room: false,
        no_window: false,
        no_phone: false,
        no_scan: false,
        quiet: false,
        buttons: Vec::new(),
        icon: ActivityIcon::Kind,
    }
}

fn music(player: &PlayerView) -> Activity {
    let title = if player.title.is_empty() {
        &player.identity
    } else {
        &player.title
    };
    Activity {
        paused: !player.playing,
        ..activity(Kind::Music, &player.bus_name, title, player.artist.clone())
    }
}

fn recorded(published: Published) -> Activity {
    Activity {
        paused: published.phase == Phase::Paused,
        ending: published.phase == Phase::Stopping,
        ..activity(
            Kind::Recording,
            "",
            copy::PIECE_RECORDING,
            recording::clock(published.elapsed),
        )
    }
}

fn received(transfer: &TransferState) -> Activity {
    // A share of a file, so within a byte after the clamp.
    let percent = pieces::transfer::share(transfer).map(|share| (share * 100.0) as u8);
    Activity {
        progress: percent,
        ..activity(
            Kind::Transfer,
            &transfer.name,
            &transfer.name,
            transfer.alias.clone(),
        )
    }
}

/// The phone's call while it rings or is answered. A ringing one is wide and
/// stays announced.
fn called(phone: &PhoneState) -> Option<Activity> {
    let PhoneState::Present(phone) = phone else {
        return None;
    };
    let call = phone.call.as_ref()?;
    let ringing = match call.state {
        CallState::Ringing => true,
        CallState::Answered => false,
        CallState::Missed => return None,
    };
    let title = if call.who.is_empty() {
        copy::LIVE_CALL_UNKNOWN
    } else {
        &call.who
    };
    Some(Activity {
        ringing,
        wide: ringing,
        ..activity(
            Kind::Call,
            &phone.id,
            title,
            copy::live_call(ringing, &phone.name),
        )
    })
}

/// Calisto's running scan.
fn scanning(scan: &Scan) -> Activity {
    Activity {
        progress: scan.progress,
        paused: scan.paused,
        ..activity(Kind::Scan, "", &scan.title, scan.detail.clone())
    }
}

/// The restart a new kernel asks for.
fn restarting(offer: Offer) -> Activity {
    Activity {
        quiet: offer.quiet,
        ..activity(
            Kind::Restart,
            "",
            copy::LIVE_RESTART_TITLE,
            copy::LIVE_RESTART_DETAIL.to_owned(),
        )
    }
}

/// The files on the tray, as one activity that says how many they are.
fn held(files: Held, phone: &PhoneState) -> Activity {
    Activity {
        no_bar: true,
        no_phone: !files.sendable || !matches!(phone, PhoneState::Present(_)),
        no_scan: !files.scannable,
        ..activity(
            Kind::Files,
            "",
            &copy::live_files(files.count),
            String::new(),
        )
    }
}

/// The activity of a long command, running or ended.
fn ran(run: Run<'_>) -> Activity {
    let (source, title, detail) = match run.state {
        State::Running(ms) => (
            run.token.to_owned(),
            run.label.to_owned(),
            copy::live_duration(ms),
        ),
        // Another activity, so how it ended is announced.
        State::Ended { status, took_ms } => (
            format!("done:{}", run.token),
            copy::live_command_done(run.label),
            copy::live_command_result(status, took_ms),
        ),
    };
    Activity {
        no_window: run.window.is_none(),
        ..activity(Kind::Command, &source, &title, detail)
    }
}

/// The window of the command activity `id`.
#[must_use]
pub fn command_window(id: u64, commands: &Commands, now_ms: u64) -> Option<u64> {
    commands
        .shown(now_ms)
        .find_map(|run| run.window.filter(|_| ran(run).id == id))
}

/// The icon of the application that sent `notice`: the theme name or the
/// desktop entry's file its picture was resolved to. A path or a picture of
/// the producer's own is not its application's icon.
fn app_icon(notice: &Notification) -> ActivityIcon {
    let icon = match &notice.image {
        Some(Image::Name(name)) => Some(name.clone()),
        Some(Image::File(path)) => path.to_str().map(str::to_owned),
        Some(Image::Path(_) | Image::Pixels(_) | Image::Texture(_)) | None => None,
    };
    icon.map_or(ActivityIcon::Kind, ActivityIcon::App)
}

/// The activity of a live notification that has run since `since_ms`.
fn worked(notice: &Notification, since_ms: u64) -> Option<Activity> {
    if !notice.is_live() {
        return None;
    }
    let (title, detail) = if notice.summary.is_empty() {
        (&notice.app_name, &notice.body)
    } else if notice.body.is_empty() {
        (&notice.summary, &notice.app_name)
    } else {
        (&notice.summary, &notice.body)
    };
    // One line of the card: a body may be thousands of characters long.
    let detail = excerpt(detail).lines().next().unwrap_or_default();
    Some(Activity {
        progress: notice.progress,
        started_ms: since_ms,
        buttons: notice
            .live_buttons()
            .map(|action| NoticeButton {
                label: bounded(&action.label, MAX_LIVE_LABEL_CHARS),
                verb: NoticeVerb::of(&action.key),
            })
            .collect(),
        icon: app_icon(notice),
        ..activity(
            Kind::Progress,
            &notice.id.to_string(),
            title,
            detail.to_owned(),
        )
    })
}

/// The minimized windows, as one activity that says how many they are, with
/// the icons of the last `max` of them; an empty one stands for none.
fn kept(windows: &[Window], max: usize) -> Option<Activity> {
    if windows.is_empty() {
        return None;
    }
    let more = windows.len().saturating_sub(max.max(1));
    let icons = windows[more..]
        .iter()
        .map(|window| window.icon_name.clone().unwrap_or_default())
        .collect();
    Some(Activity {
        icon: ActivityIcon::Apps(icons, more),
        ..activity(
            Kind::Windows,
            "",
            copy::LIVE_WINDOWS,
            windows.len().to_string(),
        )
    })
}

/// Everything running, wherever it shows. One that was in `previous` keeps
/// when it started; a new one starts at `now_ms`.
#[must_use]
pub fn activities(sources: &Sources<'_>, previous: &[Activity], now_ms: u64) -> Vec<Activity> {
    let published = sources.recording;
    let mut list: Vec<Activity> = sources
        .player
        .map(|player| Activity {
            no_bar: !sources.player_piece,
            ..music(player)
        })
        .into_iter()
        .chain((published.present && published.phase.shows_capsule()).then(|| recorded(published)))
        .chain(sources.transfer.map(received))
        .chain(called(sources.phone))
        .chain(
            asking(sources.windows)
                .filter(|w| !sources.dismissed.0.contains(&w.id))
                .map(attention),
        )
        .chain(sources.restart.map(restarting))
        .chain(sources.scan.map(scanning))
        .chain(sources.files.map(|files| held(files, sources.phone)))
        .chain(sources.commands.shown(now_ms).map(ran))
        .chain(
            sources
                .notices
                .iter()
                .filter_map(|notice| worked(notice, sources.jobs.shown_since(notice.id, now_ms)?)),
        )
        .chain(kept(sources.kept, sources.kept_max))
        .collect();
    for drive in &sources.storage.ejecting {
        let name = sources
            .storage
            .devices
            .iter()
            .find(|device| device.drive == *drive)
            .map(|device| device.name.as_str())
            .filter(|name| !name.is_empty());
        list.push(activity(
            Kind::Eject,
            drive.as_str(),
            name.unwrap_or(copy::STORAGE_FALLBACK_NAME),
            copy::STORAGE_EJECTING.to_owned(),
        ));
    }
    for one in list.iter_mut().filter(|one| one.kind != Kind::Progress) {
        one.started_ms = previous
            .iter()
            .find(|known| known.id == one.id)
            .map_or(now_ms, |known| known.started_ms);
    }
    list
}

/// Leaves the bar's live piece as many activities as `island` lets it show, the
/// first by kind and then by age; the rest stay on the Island.
pub fn make_room(list: &mut [Activity], island: &IslandSettings) {
    let mut barred: Vec<&mut Activity> = list
        .iter_mut()
        .filter(|a| pieces::live::draws(a.kind) && island.places.get(a.kind) == Place::Bar)
        .collect();
    barred.sort_by_key(|a| (a.kind, a.started_ms, a.id));
    for left_out in barred.into_iter().skip(island.bar_live_max as usize) {
        left_out.no_room = true;
    }
}

/// What `action` on activity `id` of `kind` asks of its source; `None` for a
/// move to another place, which is not the source's, and for a button that one
/// of `notices` no longer has.
#[must_use]
pub fn order(id: u64, kind: Kind, action: Action, notices: &[Notification]) -> Option<Ask> {
    use recording::Command;
    Some(match (kind, action) {
        (Kind::Music, Action::PlayPause) => Ask::Media(MediaCommand::PlayPause),
        (Kind::Music, Action::Next) => Ask::Media(MediaCommand::Next),
        (Kind::Recording, Action::Pause) => Ask::Recording(Command::Pause),
        (Kind::Recording, Action::Resume) => Ask::Recording(Command::Resume),
        (Kind::Recording, Action::Stop) => Ask::Recording(Command::Stop),
        // The second press: the Island keeps the first one to itself.
        (Kind::Recording, Action::Discard) => Ask::Recording(Command::Discard),
        (Kind::Transfer, Action::Cancel) => Ask::CancelTransfer,
        (Kind::Call, Action::Mute) => Ask::Call(CallWord::Mute),
        (Kind::Call, Action::Answer) => Ask::Call(CallWord::Answer),
        (Kind::Call, Action::HangUp) => Ask::Call(CallWord::HangUp),
        (Kind::Restart, Action::Restart) => Ask::Restart,
        (Kind::Scan, Action::Stop) => Ask::StopScan,
        (Kind::Files, Action::ToPhone) => Ask::ToPhone,
        (Kind::Files, Action::Analyze) => Ask::Analyze,
        (Kind::Files, Action::Empty) => Ask::Empty,
        (Kind::Progress, Action::Notice(index)) => {
            let notice = notices
                .iter()
                .find(|n| n.is_live() && activity_id(kind, &n.id.to_string()) == id)?;
            let pressed = notice.live_buttons().nth(index.into())?;
            Ask::Invoke(notice.id, pressed.key.clone())
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use celestina_shell::{
        notifications::{Incoming, Notifications},
        storage::DriveId,
    };

    use super::*;
    use crate::pieces::tests_support::storage_device;

    fn player(playing: bool) -> PlayerView {
        PlayerView {
            bus_name: "org.mpris.MediaPlayer2.vlc".to_owned(),
            identity: "VLC".to_owned(),
            playing,
            title: "Song".to_owned(),
            artist: "Band".to_owned(),
            album: String::new(),
            art_url: String::new(),
            length_ms: -1,
            position_ms: -1,
            pinned: false,
        }
    }

    fn transfer() -> TransferState {
        TransferState {
            alias: "Pixel".to_owned(),
            name: "foto.jpg".to_owned(),
            transferred: 1,
            size: Some(4),
        }
    }

    fn published(phase: Phase) -> Published {
        Published {
            phase,
            elapsed: 134,
            present: true,
        }
    }

    fn ejecting() -> StorageState {
        let mut device = storage_device(
            "KINGSTON",
            celestina_shell::storage::Kind::Usb,
            celestina_shell::storage::FsState::Unmounted,
        );
        device.drive = DriveId::new("/org/freedesktop/UDisks2/drives/k").expect("a drive");
        let mut state = StorageState::default();
        state.ejecting.insert(device.drive.clone());
        state.devices.push(device);
        state
    }

    fn all(player: &PlayerView, transfer: &TransferState, storage: &StorageState) -> Vec<Activity> {
        let sources = Sources {
            player: Some(player),
            recording: published(Phase::Paused),
            transfer: Some(transfer),
            storage,
            phone: &PhoneState::Absent,
            restart: None,
            scan: None,
            files: None,
            commands: &Commands::default(),
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        activities(&sources, &[], 7)
    }

    #[test]
    fn each_source_maps_to_one_activity() {
        let (player, transfer, storage) = (player(true), transfer(), ejecting());
        let list = all(&player, &transfer, &storage);
        let seen: Vec<_> = list
            .iter()
            .map(|a| {
                (
                    a.kind,
                    a.title.as_str(),
                    a.detail.as_str(),
                    a.progress,
                    a.paused,
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                (Kind::Music, "Song", "Band", None, false),
                (Kind::Recording, copy::PIECE_RECORDING, "2:14", None, true),
                (Kind::Transfer, "foto.jpg", "Pixel", Some(25), false),
                (Kind::Eject, "KINGSTON", copy::STORAGE_EJECTING, None, false),
            ]
        );
        // The same source keeps its id and its start on the next reading.
        let sources = Sources {
            player: Some(&player),
            recording: published(Phase::Recording),
            transfer: Some(&transfer),
            storage: &storage,
            phone: &PhoneState::Absent,
            restart: None,
            scan: None,
            files: None,
            commands: &Commands::default(),
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        let again = activities(&sources, &list, 9_000);
        assert_eq!(
            again
                .iter()
                .map(|a| (a.id, a.started_ms))
                .collect::<Vec<_>>(),
            list.iter().map(|a| (a.id, 7)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn gone_source_removes_the_activity() {
        let (player, transfer, storage) = (player(false), transfer(), ejecting());
        let list = all(&player, &transfer, &storage);
        assert_eq!(list.len(), 4);
        let none = StorageState::default();
        for gone in [
            Published::default(),
            published(Phase::Idle),
            // A Selenita that died: what it last said does not count.
            Published {
                present: false,
                ..published(Phase::Recording)
            },
        ] {
            let sources = Sources {
                player: None,
                recording: gone,
                transfer: None,
                storage: &none,
                phone: &PhoneState::Absent,
                restart: None,
                scan: None,
                files: None,
                commands: &Commands::default(),
                notices: &[],
                jobs: &Jobs::default(),
                player_piece: false,
                kept: &[],
                kept_max: 3,
                windows: &[],
                dismissed: &Dismissed::default(),
            };
            assert_eq!(activities(&sources, &list, 9), []);
        }
    }

    /// Windows 1 to `count`, the oldest first; the fourth has no icon.
    fn minimized(count: u64) -> Vec<Window> {
        (1..=count)
            .map(|id| Window {
                id,
                app_id: None,
                title: None,
                icon_name: (id != 4).then(|| format!("app-{id}")),
            })
            .collect()
    }

    #[test]
    fn the_kept_windows_are_one_activity_that_counts_them() {
        let one = kept(&minimized(1), 3).expect("an activity");
        let three = kept(&minimized(3), 3).expect("an activity");
        assert_eq!(three.detail, "3");
        assert_eq!(three.id, one.id);
        assert_eq!(kept(&[], 3), None);
    }

    fn calling(state: CallState, who: &str) -> PhoneState {
        PhoneState::Present(celestina_shell::phone::Phone {
            id: "p1".to_owned(),
            name: "Pixel".to_owned(),
            battery: None,
            charging: false,
            media: None,
            mirror: celestina_shell::phone::MirrorView::default(),
            call: Some(celestina_shell::phone::Call {
                state,
                who: who.to_owned(),
            }),
        })
    }

    #[test]
    fn a_call_is_an_activity_while_it_rings_or_is_answered() {
        let ringing = called(&calling(CallState::Ringing, "Ana")).expect("a call");
        assert!(ringing.ringing && ringing.wide);
        assert_eq!(ringing.title, "Ana");
        let answered = called(&calling(CallState::Answered, "")).expect("a call");
        assert!(!answered.ringing && !answered.wide);
        assert_eq!(answered.title, copy::LIVE_CALL_UNKNOWN);
        assert_eq!(answered.id, ringing.id);
        assert_eq!(called(&calling(CallState::Missed, "Ana")), None);
        assert_eq!(called(&PhoneState::Absent), None);
    }

    #[test]
    fn hostile_names_are_bounded() {
        use celestina_shell::phone::{reduce, DeviceRow, MAX_CALLER_UNITS};
        let phone = reduce(&[DeviceRow {
            id: "p1".to_owned(),
            connected: true,
            call_state: "ringing".to_owned(),
            call_name: "n".repeat(100_000),
            ..DeviceRow::default()
        }]);
        let call = called(&phone).expect("a call");
        assert_eq!(call.title.len(), MAX_CALLER_UNITS);

        let mut store = celestina_shell::notifications::Notifications::new();
        store.post(
            &celestina_shell::notifications::Incoming {
                summary: "s".repeat(100_000),
                app_name: "a".repeat(100_000),
                progress: Some(3),
                ..Default::default()
            },
            0,
        );
        let work = worked(&store.live()[0], 0).expect("an activity");
        assert!(work.title.len() < 1_000 && work.detail.len() < 1_000);
    }

    #[test]
    fn the_dots_follow_what_records_and_casts() {
        assert!(!privacy(&[], &[], Vec::new(), true).any());
        let camera = Camera {
            who: "Chromium".to_owned(),
            since: "21:09".to_owned(),
        };
        assert!(privacy(&[], &[], vec![camera], true).any());
        let capture = |name: &str, muted| Capture {
            id: 1,
            name: name.to_owned(),
            muted,
        };
        let casts = [
            ScreenCast {
                session_id: 7,
                stop: Stoppable::Always,
            },
            ScreenCast {
                session_id: 9,
                stop: Stoppable::Never,
            },
        ];
        let captures = [capture("Zen", true), capture("Other", false)];
        let shown = privacy(&captures, &casts, Vec::new(), false);
        assert_eq!(
            shown.mic,
            Some(Microphone {
                who: "Zen".to_owned(),
                muted: false
            })
        );
        assert_eq!(shown.screen, Some(Screen { sessions: vec![7] }));
    }

    #[test]
    fn the_player_goes_to_the_bar_only_with_its_piece_there() {
        let player = player(true);
        let none = StorageState::default();
        for player_piece in [false, true] {
            let sources = Sources {
                player: Some(&player),
                recording: Published::default(),
                transfer: None,
                storage: &none,
                phone: &PhoneState::Absent,
                restart: None,
                scan: None,
                files: None,
                commands: &Commands::default(),
                notices: &[],
                jobs: &Jobs::default(),
                player_piece,
                kept: &[],
                kept_max: 3,
                windows: &[],
                dismissed: &Dismissed::default(),
            };
            let list = activities(&sources, &[], 1);
            let offered = list[0]
                .actions(celestina_shell::live::Place::Island)
                .contains(&Action::ToBar);
            assert_eq!(offered, player_piece);
        }
        let layout = |ids: &[&str]| celestina_settings::shell_file::BarLayout {
            start: ids.iter().map(|id| (*id).to_owned()).collect(),
            ..Default::default()
        };
        assert!(!layout(&["workspaces"]).holds("media"));
        assert!(layout(&["workspaces", "media"]).holds("media"));
    }

    #[test]
    fn a_scan_is_an_activity_that_stops() {
        let storage = StorageState::default();
        let scan = Scan {
            title: "Analizando Descargas".to_owned(),
            detail: "Contando archivos".to_owned(),
            progress: None,
            paused: true,
        };
        let sources = Sources {
            player: None,
            recording: Published::default(),
            transfer: None,
            storage: &storage,
            phone: &PhoneState::Absent,
            restart: None,
            scan: Some(&scan),
            files: None,
            commands: &Commands::default(),
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        let list = activities(&sources, &[], 1);
        let one = &list[0];
        assert_eq!(
            (one.kind, one.progress, one.paused, one.no_bar),
            (Kind::Scan, None, true, false)
        );
        assert_eq!(
            order(one.id, one.kind, Action::Stop, &[]),
            Some(Ask::StopScan)
        );
    }

    #[test]
    fn no_phone_hides_the_button() {
        let offered = |files: Held, phone: &PhoneState| {
            let one = held(files, phone);
            one.actions(celestina_shell::live::Place::Island)
        };
        let files = Held {
            count: 2,
            sendable: true,
            scannable: true,
        };
        let phone = calling(CallState::Missed, "");
        assert_eq!(
            offered(files, &phone),
            [
                Action::ToPhone,
                Action::Analyze,
                Action::Empty,
                Action::Hide
            ]
        );
        assert_eq!(
            offered(files, &PhoneState::Absent),
            [Action::Analyze, Action::Empty, Action::Hide]
        );
        // Only folders, and no Calisto.
        let bare = Held {
            sendable: false,
            scannable: false,
            ..files
        };
        assert_eq!(offered(bare, &phone), [Action::Empty, Action::Hide]);
    }

    #[test]
    fn a_pending_restart_is_an_activity_with_one_button() {
        let storage = StorageState::default();
        let sources = Sources {
            player: None,
            recording: Published::default(),
            transfer: None,
            storage: &storage,
            phone: &PhoneState::Absent,
            restart: Some(Offer { quiet: true }),
            scan: None,
            files: None,
            commands: &Commands::default(),
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        let list = activities(&sources, &[], 1);
        assert_eq!(list.len(), 1);
        let one = &list[0];
        assert_eq!((one.kind, one.quiet), (Kind::Restart, true));
        assert_eq!(one.title, copy::LIVE_RESTART_TITLE);
        let offered = one.actions(celestina_shell::live::Place::Island);
        assert_eq!(offered, [Action::Restart, Action::ToBar, Action::Hide]);
        assert_eq!(
            order(one.id, one.kind, Action::Restart, &[]),
            Some(Ask::Restart)
        );
    }

    #[test]
    fn a_button_asks_its_source_and_a_move_asks_none() {
        assert_eq!(
            order(1, Kind::Music, Action::Next, &[]),
            Some(Ask::Media(MediaCommand::Next))
        );
        assert_eq!(
            order(1, Kind::Recording, Action::Discard, &[]),
            Some(Ask::Recording(recording::Command::Discard))
        );
        assert_eq!(
            order(1, Kind::Transfer, Action::Cancel, &[]),
            Some(Ask::CancelTransfer)
        );
        for action in [Action::Hide, Action::ToBar, Action::ToIsland] {
            assert_eq!(order(1, Kind::Music, action, &[]), None);
        }
    }

    /// The live notifications of a server that got `sent`.
    fn posted(sent: Incoming) -> Vec<Notification> {
        let mut store = Notifications::new();
        store.post(&sent, 0);
        store.live().to_vec()
    }

    fn exporting() -> Incoming {
        Incoming {
            app_name: "kdenlive".to_owned(),
            summary: "Exporting".to_owned(),
            progress: Some(55),
            actions: ["default", "Open", "pause", "Pause", "cancel", "", "stop"]
                .into_iter()
                .chain(["A label that is far too long", "log", "Log"])
                .map(str::to_owned)
                .collect(),
            ..Incoming::default()
        }
    }

    fn noticed(notices: &[Notification], jobs: &Jobs, now_ms: u64) -> Vec<Activity> {
        let sources = Sources {
            player: None,
            recording: Published::default(),
            transfer: None,
            storage: &StorageState::default(),
            phone: &PhoneState::Absent,
            restart: None,
            scan: None,
            files: None,
            commands: &Commands::default(),
            notices,
            jobs,
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        activities(&sources, &[], now_ms)
    }

    #[test]
    fn a_short_job_never_shows() {
        let notices = posted(exporting());
        let mut jobs = Jobs::default();
        jobs.follow(&notices, 3_000, 10_000);
        assert_eq!(noticed(&notices, &jobs, 12_999), []);
        assert_eq!(jobs.next_in(12_999), Some(1));
        // Over before its time: nothing is left to wait for.
        let mut short = jobs.clone();
        short.follow(&[], 3_000, 12_999);
        assert_eq!(short.next_in(12_999), None);

        jobs.follow(&notices, 3_000, 13_000);
        let shown = noticed(&notices, &jobs, 13_000);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].started_ms, 10_000, "since it began");
        assert_eq!(jobs.next_in(13_000), None);
    }

    #[test]
    fn a_notice_offers_two_buttons_at_most() {
        let notices = posted(exporting());
        let work = worked(&notices[0], 0).expect("an activity");
        let labels: Vec<&str> = work.buttons.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0], "Pause");
        let verbs: Vec<_> = work.buttons.iter().map(|b| b.verb).collect();
        assert_eq!(verbs, [Some(NoticeVerb::Pause), None]);
        assert_eq!(labels[1].chars().count(), MAX_LIVE_LABEL_CHARS);
        let ask = |index| order(work.id, Kind::Progress, Action::Notice(index), &notices);
        let id = notices[0].id;
        assert_eq!(ask(0), Some(Ask::Invoke(id, "pause".to_owned())));
        assert_eq!(ask(1), Some(Ask::Invoke(id, "stop".to_owned())));
        assert_eq!(ask(2), None);

        // The notice changed under the press.
        let bare = posted(Incoming {
            actions: Vec::new(),
            ..exporting()
        });
        let late = order(work.id, Kind::Progress, Action::Notice(0), &bare);
        assert_eq!(late, None);
    }

    #[test]
    fn a_live_notice_without_progress_is_an_activity_too() {
        let notices = posted(Incoming {
            live: true,
            progress: None,
            body: "first line\nsecond".to_owned(),
            app_icon: "kdenlive".to_owned(),
            ..exporting()
        });
        let work = worked(&notices[0], 0).expect("an activity");
        assert_eq!((work.progress, work.detail.as_str()), (None, "first line"));
        assert_eq!(work.icon, ActivityIcon::App("kdenlive".to_owned()));

        let peers_file = posted(Incoming {
            app_icon: "/tmp/any.png".to_owned(),
            ..exporting()
        });
        let work = worked(&peers_file[0], 0).expect("an activity");
        assert_eq!(work.icon, ActivityIcon::Kind);
        let message = posted(Incoming {
            progress: None,
            ..exporting()
        });
        assert_eq!(worked(&message[0], 0), None);
    }

    #[test]
    fn the_pile_shows_three_and_counts_the_rest() {
        let icons = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect();
        let five = kept(&minimized(5), 3).expect("kept windows");
        let last = icons(&["app-3", "", "app-5"]);
        assert_eq!(five.icon, ActivityIcon::Apps(last, 2));
        assert_eq!(five.detail, "5", "the accessible name counts them all");
        let two = kept(&minimized(2), 3).expect("kept windows");
        assert_eq!(two.icon, ActivityIcon::Apps(icons(&["app-1", "app-2"]), 0));
    }

    fn urgent(id: u64) -> NiriWindow {
        NiriWindow {
            id,
            title: Some("notes.md\nsecond".to_owned()),
            app_id: Some("org.celestina.Grafita".to_owned()),
            app_name: Some("Grafita".to_owned()),
            icon: Some("grafita".to_owned()),
            is_urgent: true,
            ..NiriWindow::default()
        }
    }

    fn attending(windows: &[NiriWindow], dismissed: &Dismissed) -> Vec<Activity> {
        let sources = Sources {
            player: None,
            recording: Published::default(),
            transfer: None,
            storage: &StorageState::default(),
            phone: &PhoneState::Absent,
            restart: None,
            scan: None,
            files: None,
            commands: &Commands::default(),
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows,
            dismissed,
        };
        activities(&sources, &[], 1)
    }

    #[test]
    fn an_urgent_window_is_an_activity() {
        let calm = NiriWindow {
            is_urgent: false,
            ..urgent(2)
        };
        let list = attending(&[urgent(1), calm], &Dismissed::default());
        assert_eq!(list.len(), 1);
        let one = &list[0];
        assert_eq!(one.kind, Kind::Attention);
        assert_eq!(one.title, copy::live_attention("Grafita"));
        assert_eq!(copy::live_attention_app(&one.title), "Grafita");
        assert_eq!(one.detail, "notes.md");
        assert_eq!(one.icon, ActivityIcon::App("grafita".to_owned()));
        let offered = one.actions(celestina_shell::live::Place::Island);
        assert_eq!(offered, [Action::Go, Action::Dismiss, Action::Hide]);
        assert_eq!(attended(one.id, &[urgent(1)]), Some(1));

        let nameless = NiriWindow {
            id: 3,
            is_urgent: true,
            ..NiriWindow::default()
        };
        let one = &attending(&[nameless], &Dismissed::default())[0];
        assert_eq!(
            copy::live_attention_app(&one.title),
            copy::LIVE_ATTENTION_SOMEONE
        );
    }

    #[test]
    fn focus_clears_the_attention() {
        let focused = NiriWindow {
            is_focused: true,
            ..urgent(1)
        };
        assert_eq!(attending(&[focused], &Dismissed::default()), []);
    }

    #[test]
    fn a_dismissed_window_stays_dismissed_until_calm() {
        let windows = [urgent(1), urgent(2)];
        let mut dismissed = Dismissed::default();
        let first = attending(&windows, &dismissed)[0].id;
        dismissed.dismiss(first, &windows);
        dismissed.follow(&windows);
        let left = attending(&windows, &dismissed);
        assert_eq!(left.len(), 1);
        assert_eq!(attended(left[0].id, &windows), Some(2));
        let calm = NiriWindow {
            is_urgent: false,
            ..urgent(1)
        };
        dismissed.follow(&[calm, urgent(2)]);
        assert_eq!(attending(&windows, &dismissed).len(), 2);
    }
}
