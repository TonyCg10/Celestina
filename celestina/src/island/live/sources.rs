//! The Island's live activities (CEL-D-049): music, the recording, the
//! Bluetooth file, a disk eject, the phone's call, a notification with
//! progress and the minimized windows mapped to [`Activity`]s, the microphone and screen share dots, and
//! what a button on one of them asks of its source.

use std::hash::{DefaultHasher, Hash, Hasher};

use celestina_shell::{
    audio::Capture,
    live::{Action, Activity, Kind},
    notifications::Notification,
    phone::{CallState, PhoneState},
    storage::StorageState,
};

use crate::{
    connectivity::TransferState,
    copy,
    media::{MediaCommand, PlayerView},
    pieces,
    providers::{magnetita::CallWord, niri::ScreenCast},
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
    /// The live notifications; those with progress are activities.
    pub notices: &'a [Notification],
    /// The bar's layout has the player's piece.
    pub player_piece: bool,
    /// How many windows Melibea keeps minimized.
    pub kept: usize,
}

/// What a button asks of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Media(MediaCommand),
    Recording(recording::Command),
    CancelTransfer,
    Call(CallWord),
}

/// Who uses the microphone and whether the screen is shared: the dots on the
/// time's line. They are not activities: they take no side and nothing hides
/// them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Privacy {
    pub mic: Option<Microphone>,
    pub screen: Option<Screen>,
}

impl Privacy {
    #[must_use]
    pub fn any(&self) -> bool {
        self.mic.is_some() || self.screen.is_some()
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

/// The dots for what records and what is cast now.
#[must_use]
pub fn privacy(captures: &[Capture], casts: &[ScreenCast]) -> Privacy {
    Privacy {
        mic: captures.first().map(|first| Microphone {
            who: first.name.clone(),
            muted: captures.iter().all(|capture| capture.muted),
        }),
        screen: (!casts.is_empty()).then(|| Screen {
            sessions: casts
                .iter()
                .filter(|cast| cast.stoppable)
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

fn worked(notice: &Notification) -> Option<Activity> {
    let percent = notice.progress?;
    let title = if notice.summary.is_empty() {
        &notice.app_name
    } else {
        &notice.summary
    };
    Some(Activity {
        progress: Some(percent),
        ..activity(
            Kind::Progress,
            &notice.id.to_string(),
            title,
            notice.app_name.clone(),
        )
    })
}

/// The minimized windows, as one activity that says how many they are.
fn kept(count: usize) -> Option<Activity> {
    (count > 0).then(|| activity(Kind::Windows, "", copy::LIVE_WINDOWS, count.to_string()))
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
        .chain(sources.notices.iter().filter_map(worked))
        .chain(kept(sources.kept))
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
    for one in &mut list {
        one.started_ms = previous
            .iter()
            .find(|known| known.id == one.id)
            .map_or(now_ms, |known| known.started_ms);
    }
    list
}

/// What `action` on an activity of `kind` asks of its source; `None` for a
/// move to another place, which is not the source's.
#[must_use]
pub fn order(kind: Kind, action: Action) -> Option<Ask> {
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
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use celestina_shell::storage::DriveId;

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
            notices: &[],
            player_piece: false,
            kept: 0,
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
            notices: &[],
            player_piece: false,
            kept: 0,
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
                notices: &[],
                player_piece: false,
                kept: 0,
            };
            assert_eq!(activities(&sources, &list, 9), []);
        }
    }

    #[test]
    fn the_kept_windows_are_one_activity_that_counts_them() {
        let one = kept(1).expect("an activity");
        let three = kept(3).expect("an activity");
        assert_eq!(three.detail, "3");
        assert_eq!(three.id, one.id);
        assert_eq!(kept(0), None);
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
        let work = worked(&store.live()[0]).expect("an activity");
        assert!(work.title.len() < 1_000 && work.detail.len() < 1_000);
    }

    #[test]
    fn the_dots_follow_what_records_and_casts() {
        assert!(!privacy(&[], &[]).any());
        let capture = |name: &str, muted| Capture {
            id: 1,
            name: name.to_owned(),
            muted,
        };
        let casts = [
            ScreenCast {
                session_id: 7,
                stoppable: true,
            },
            ScreenCast {
                session_id: 9,
                stoppable: false,
            },
        ];
        let shown = privacy(&[capture("Zen", true), capture("Other", false)], &casts);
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
                notices: &[],
                player_piece,
                kept: 0,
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
    fn a_button_asks_its_source_and_a_move_asks_none() {
        assert_eq!(
            order(Kind::Music, Action::Next),
            Some(Ask::Media(MediaCommand::Next))
        );
        assert_eq!(
            order(Kind::Recording, Action::Discard),
            Some(Ask::Recording(recording::Command::Discard))
        );
        assert_eq!(
            order(Kind::Transfer, Action::Cancel),
            Some(Ask::CancelTransfer)
        );
        for action in [Action::Hide, Action::ToBar, Action::ToIsland] {
            assert_eq!(order(Kind::Music, action), None);
        }
    }
}
