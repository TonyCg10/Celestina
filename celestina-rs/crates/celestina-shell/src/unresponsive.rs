//! The shell's notice for windows that stop answering the compositor, and the
//! judge that decides whether the shell may end a process (CEL-I-045, plan
//! `docs/superpowers/plans/2026-12-04-celestina-unresponsive-windows-plan.md`,
//! Task 2, decisions D1, D3, D5 and D7).
//!
//! Melibea flags a window whose client has not answered a ping for 5 s. The
//! product hands [`Unresponsive::sync`] every window of its model after each
//! change; the state answers with the notices to show or withdraw. A notice is
//! keyed by the windows' process when that pid is usable (every window of it
//! has the same `app_id`), so three hung windows of one client share one
//! notice; otherwise by the window itself ([`HungKey`]). Forcing a pid key asks
//! the product to end that process ([`Effect::Force`]); a window key has no
//! process to end and turns into "could not close" at once.
//!
//! [`judge`] is the last word before a signal: a pid of another user, PID 1,
//! the shell, its parent, the compositor (or an unknown one) and the leader of
//! the shell's own session are refused. A leader of another session is
//! allowed, because the launcher starts every program with `setsid` (D3).
//!
//! Nothing here reads `/proc`, holds a clock or sends a signal: the product
//! reads the facts and acts on the effects.

use std::collections::BTreeMap;

/// The most windows one [`Unresponsive::sync`] looks at: the niri provider's
/// own bound on its window list (`celestina/src/providers/niri.rs`).
pub const MAX_WINDOWS: usize = 1024;

/// The bit that marks a pid slot in a notice's `ShellOrigin::slot`.
const PID_SLOT: u64 = 1 << 63;

/// What the state needs to know of one window of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowFacts {
    pub id: u64,
    /// The client's pid, when the compositor knows one above 1.
    pub pid: Option<i32>,
    pub app_id: Option<String>,
    /// The name the notice shows (the product fills it by decision D2).
    pub name: String,
    pub unresponsive: bool,
    /// An X11 window: `pid` is then `xwayland-satellite`, which serves every
    /// X11 application, so it is never signalled.
    pub x11: bool,
}

/// What one notice stands for: a usable process, or one window alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HungKey {
    Pid(i32),
    Window(u64),
}

impl HungKey {
    /// The notice's `ShellOrigin::slot`. A pid slot sets the top bit, so it
    /// never equals the slot of a window whose id is below `1 << 63`.
    #[must_use]
    pub fn slot(self) -> u64 {
        match self {
            Self::Window(id) => id,
            Self::Pid(pid) => PID_SLOT | pid as u64,
        }
    }

    /// The key a slot was made from; `None` for a pid slot whose pid is not a
    /// positive `i32`.
    #[must_use]
    pub fn from_slot(slot: u64) -> Option<Self> {
        if slot & PID_SLOT == 0 {
            return Some(Self::Window(slot));
        }
        i32::try_from(slot & !PID_SLOT)
            .ok()
            .filter(|pid| *pid > 0)
            .map(Self::Pid)
    }
}

/// What a notice says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoticeView {
    /// `"{name} no responde"`, with `"Esperar"` and `"Forzar cierre"`.
    Hung { name: String },
    /// `"Cerrando {name}…"`, the busy notice with no buttons (D7).
    Forcing { name: String },
    /// `"No se pudo cerrar {name}"`, with `"Descartar"`. `process_known`
    /// tells a force that ran and failed (or was refused) from a window with
    /// no usable pid, so the body does not claim the process is unknown.
    CouldNotClose { name: String, process_known: bool },
}

/// What the product does after a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Post or update the notice of `key`.
    Show { key: HungKey, view: NoticeView },
    /// Withdraw the notice of `key`.
    Withdraw { key: HungKey },
    /// Judge `pid` and, if allowed, end it; report with
    /// [`Unresponsive::force_finished`].
    Force { key: HungKey, pid: i32 },
    /// Ask the compositor to close an X11 window (satellite cuts the client
    /// off if it stays silent), then report with
    /// [`Unresponsive::force_finished`] once it had time to go.
    Close { key: HungKey, window: u64 },
}

/// How a force the product ran ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForceOutcome {
    /// The process ended (3 s after, by D5).
    Ended,
    /// [`judge`] refused the pid.
    Refused(Refusal),
    /// The process could not be checked or signalled.
    Failed,
}

/// Why [`judge`] refuses a pid, in the order it checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotAProcess,
    Init,
    Shell,
    ShellParent,
    Compositor,
    CompositorUnknown,
    OtherUser,
    Satellite,
    OwnSessionLeader,
}

/// What the shell knows of itself when it judges a pid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelfFacts {
    pub uid: u32,
    pub shell: i32,
    pub parent: Option<i32>,
    /// From `SO_PEERCRED` on the compositor's socket (D4).
    pub compositor: Option<i32>,
    /// `getsid(None)`.
    pub own_session: i32,
}

/// What the product read of the process it may end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcFacts {
    /// Real, effective, saved and filesystem uids ([`status_uids`]).
    pub uids: [u32; 4],
    /// `getsid(pid)`.
    pub sid: i32,
    /// It is `xwayland-satellite` ([`is_satellite`]).
    pub satellite: bool,
}

/// Whether a `/proc/<pid>/comm` names `xwayland-satellite`, which every X11
/// application reaches the compositor through. `comm` is cut at 15 bytes.
#[must_use]
pub fn is_satellite(comm: &str) -> bool {
    comm.starts_with("xwayland-sat")
}

/// Whether the shell may end `pid`.
pub fn judge(pid: i32, proc: &ProcFacts, me: &SelfFacts) -> Result<(), Refusal> {
    if pid <= 0 {
        Err(Refusal::NotAProcess)
    } else if pid == 1 {
        Err(Refusal::Init)
    } else if pid == me.shell {
        Err(Refusal::Shell)
    } else if me.parent == Some(pid) {
        Err(Refusal::ShellParent)
    } else if me.compositor == Some(pid) {
        Err(Refusal::Compositor)
    } else if me.compositor.is_none() {
        Err(Refusal::CompositorUnknown)
    } else if proc.uids.iter().any(|uid| *uid != me.uid) {
        Err(Refusal::OtherUser)
    } else if proc.satellite {
        Err(Refusal::Satellite)
    } else if proc.sid == pid && pid == me.own_session {
        Err(Refusal::OwnSessionLeader)
    } else {
        Ok(())
    }
}

/// The four uids of the `Uid:` line of `/proc/<pid>/status`.
#[must_use]
pub fn status_uids(status: &str) -> Option<[u32; 4]> {
    let line = status.lines().find_map(|line| line.strip_prefix("Uid:"))?;
    let mut fields = line
        .split_whitespace()
        .map(|field| field.parse::<u32>().ok());
    let uids = [
        fields.next()??,
        fields.next()??,
        fields.next()??,
        fields.next()??,
    ];
    fields.next().is_none().then_some(uids)
}

/// What [`Unresponsive::sync`] gathers of one key: the name of its first
/// window and whether any of its windows is hung.
struct Seen<'a> {
    name: &'a str,
    hung: bool,
    x11: bool,
}

/// The key of every window, by decision D1: a pid is usable when it is above
/// zero and every window of it has the same, known `app_id`.
fn keys(windows: &[WindowFacts]) -> Vec<HungKey> {
    let mut apps: BTreeMap<i32, Option<&str>> = BTreeMap::new();
    for facts in windows {
        if let Some(pid) = facts.pid.filter(|pid| *pid > 0) {
            let app = facts.app_id.as_deref();
            apps.entry(pid)
                .and_modify(|seen| {
                    if *seen != app {
                        *seen = None;
                    }
                })
                .or_insert(app);
        }
    }
    windows
        .iter()
        .map(|facts| match facts.pid.filter(|_| !facts.x11) {
            Some(pid) if matches!(apps.get(&pid), Some(Some(_))) => HungKey::Pid(pid),
            _ => HungKey::Window(facts.id),
        })
        .collect()
}

/// The phases of one tracked key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Announced,
    Waited,
    Forcing,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    phase: Phase,
    name: String,
    x11: bool,
}

/// The notices of hung windows, one per [`HungKey`].
#[derive(Clone, Debug, Default)]
pub struct Unresponsive {
    entries: BTreeMap<HungKey, Entry>,
}

impl Unresponsive {
    /// Takes every window of the model and answers with the notices that
    /// change.
    pub fn sync(&mut self, windows: &[WindowFacts]) -> Vec<Effect> {
        let windows = &windows[..windows.len().min(MAX_WINDOWS)];
        let mut seen: BTreeMap<HungKey, Seen<'_>> = BTreeMap::new();
        for (key, facts) in keys(windows).into_iter().zip(windows) {
            seen.entry(key)
                .and_modify(|seen| seen.hung |= facts.unresponsive)
                .or_insert(Seen {
                    name: &facts.name,
                    hung: facts.unresponsive,
                    x11: facts.x11,
                });
        }
        let mut effects = Vec::new();
        self.entries.retain(|key, entry| {
            let present = seen.get(key);
            let hung = present.is_some_and(|seen| seen.hung);
            let keep = match entry.phase {
                Phase::Announced | Phase::Failed | Phase::Waited => hung,
                Phase::Forcing => present.is_some(),
            };
            if !keep && entry.phase != Phase::Waited {
                effects.push(Effect::Withdraw { key: *key });
            }
            keep
        });
        for (key, seen) in seen {
            if seen.hung && !self.entries.contains_key(&key) {
                let name = seen.name.to_owned();
                effects.push(Effect::Show {
                    key,
                    view: NoticeView::Hung { name: name.clone() },
                });
                self.entries.insert(
                    key,
                    Entry {
                        phase: Phase::Announced,
                        name,
                        x11: seen.x11,
                    },
                );
            }
        }
        effects
    }

    /// `"Esperar"`, the notice's dismiss button or `"Descartar"`.
    pub fn wait(&mut self, key: HungKey) -> Vec<Effect> {
        // A dismissed failure waits too: forgetting it would announce a
        // still-hung window again at the next sync.
        match self.entries.get_mut(&key) {
            Some(entry) if matches!(entry.phase, Phase::Announced | Phase::Failed) => {
                entry.phase = Phase::Waited;
            }
            _ => return Vec::new(),
        }
        vec![Effect::Withdraw { key }]
    }

    /// `"Forzar cierre"`.
    pub fn force(&mut self, key: HungKey) -> Vec<Effect> {
        let Some(entry) = self.entries.get_mut(&key) else {
            return Vec::new();
        };
        if entry.phase != Phase::Announced {
            return Vec::new();
        }
        let name = entry.name.clone();
        match key {
            HungKey::Pid(pid) => {
                entry.phase = Phase::Forcing;
                vec![
                    Effect::Show {
                        key,
                        view: NoticeView::Forcing { name },
                    },
                    Effect::Force { key, pid },
                ]
            }
            HungKey::Window(window) if entry.x11 => {
                entry.phase = Phase::Forcing;
                vec![
                    Effect::Show {
                        key,
                        view: NoticeView::Forcing { name },
                    },
                    Effect::Close { key, window },
                ]
            }
            HungKey::Window(_) => {
                entry.phase = Phase::Failed;
                vec![Effect::Show {
                    key,
                    view: NoticeView::CouldNotClose {
                        name,
                        process_known: false,
                    },
                }]
            }
        }
    }

    /// The product's report on an [`Effect::Force`].
    pub fn force_finished(&mut self, key: HungKey, _outcome: ForceOutcome) -> Vec<Effect> {
        // Every outcome ends the same way: a key still forcing still has
        // windows (`sync` forgets a forcing key once they are gone), so the
        // force did not close them (D5).
        let Some(entry) = self.entries.get_mut(&key) else {
            return Vec::new();
        };
        if entry.phase != Phase::Forcing {
            return Vec::new();
        }
        entry.phase = Phase::Failed;
        vec![Effect::Show {
            key,
            view: NoticeView::CouldNotClose {
                name: entry.name.clone(),
                process_known: true,
            },
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: u64, pid: Option<i32>, app_id: &str, unresponsive: bool) -> WindowFacts {
        WindowFacts {
            id,
            pid,
            app_id: Some(app_id.to_owned()),
            name: app_id.to_owned(),
            unresponsive,
            x11: false,
        }
    }

    fn x11_window(id: u64, app_id: &str) -> WindowFacts {
        WindowFacts {
            x11: true,
            ..window(id, Some(900), app_id, true)
        }
    }

    #[test]
    fn satellite_is_never_signalled() {
        assert!(is_satellite("xwayland-satell\n"));
        assert!(!is_satellite("Xwayland\n"));
        let me = SelfFacts {
            uid: 1000,
            shell: 10,
            parent: Some(9),
            compositor: Some(8),
            own_session: 7,
        };
        let proc = ProcFacts {
            uids: [1000; 4],
            sid: 5,
            satellite: true,
        };
        assert_eq!(judge(900, &proc, &me), Err(Refusal::Satellite));
    }

    #[test]
    fn x11_window_is_closed_through_the_compositor_never_signalled() {
        // Alone, its pid would pass for a usable process.
        let mut state = Unresponsive::default();
        let key = HungKey::Window(7);
        assert_eq!(
            state.sync(&[x11_window(7, "hoi4")]),
            vec![hung(key, "hoi4")]
        );
        assert_eq!(
            state.force(key),
            vec![forcing(key, "hoi4"), Effect::Close { key, window: 7 }]
        );
        assert_eq!(state.sync(&[]), vec![Effect::Withdraw { key }]);
    }

    #[test]
    fn x11_windows_of_one_app_keep_their_own_notices() {
        let mut state = Unresponsive::default();
        let effects = state.sync(&[x11_window(7, "wine"), x11_window(8, "wine")]);
        assert_eq!(
            effects,
            vec![
                hung(HungKey::Window(7), "wine"),
                hung(HungKey::Window(8), "wine")
            ]
        );
    }

    #[test]
    fn x11_window_still_there_after_the_close_could_not_be_closed() {
        let mut state = Unresponsive::default();
        let key = HungKey::Window(7);
        state.sync(&[x11_window(7, "hoi4")]);
        state.force(key);
        assert_eq!(state.sync(&[x11_window(7, "hoi4")]), vec![]);
        // The close was tried: the text must not say the process is unknown.
        assert_eq!(
            state.force_finished(key, ForceOutcome::Ended),
            vec![Effect::Show {
                key,
                view: NoticeView::CouldNotClose {
                    name: "hoi4".to_owned(),
                    process_known: true,
                },
            }]
        );
    }

    fn hung(key: HungKey, name: &str) -> Effect {
        Effect::Show {
            key,
            view: NoticeView::Hung {
                name: name.to_owned(),
            },
        }
    }

    fn could_not_close(key: HungKey, name: &str) -> Effect {
        Effect::Show {
            key,
            view: NoticeView::CouldNotClose {
                name: name.to_owned(),
                process_known: matches!(key, HungKey::Pid(_)),
            },
        }
    }

    fn forcing(key: HungKey, name: &str) -> Effect {
        Effect::Show {
            key,
            view: NoticeView::Forcing {
                name: name.to_owned(),
            },
        }
    }

    const FOX: HungKey = HungKey::Pid(4242);

    /// A hung Firefox window, already announced.
    fn announced() -> Unresponsive {
        let mut state = Unresponsive::default();
        let effects = state.sync(&[window(7, Some(4242), "firefox", true)]);
        assert_eq!(effects, vec![hung(FOX, "firefox")]);
        state
    }

    #[test]
    fn slot_round_trips() {
        for key in [
            HungKey::Window(0),
            HungKey::Window(7),
            HungKey::Window(PID_SLOT - 1),
            HungKey::Pid(1),
            HungKey::Pid(4242),
            HungKey::Pid(i32::MAX),
        ] {
            assert_eq!(HungKey::from_slot(key.slot()), Some(key));
        }
        assert_eq!(HungKey::Pid(5).slot(), PID_SLOT | 5);
        assert_ne!(HungKey::Pid(5).slot(), HungKey::Window(5).slot());
        assert!(HungKey::Pid(1).slot() > HungKey::Window(PID_SLOT - 1).slot());
        assert_eq!(HungKey::from_slot(PID_SLOT), None);
        assert_eq!(HungKey::from_slot(PID_SLOT | (1 << 31)), None);
        assert_eq!(HungKey::from_slot(u64::MAX), None);
    }

    #[test]
    fn hung_window_is_announced_once() {
        let mut state = announced();
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![]
        );
    }

    #[test]
    fn answer_withdraws_the_notice() {
        let mut state = announced();
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", false)]),
            vec![Effect::Withdraw { key: FOX }]
        );
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", false)]),
            vec![]
        );
    }

    #[test]
    fn closed_window_withdraws_the_notice() {
        let mut state = announced();
        assert_eq!(state.sync(&[]), vec![Effect::Withdraw { key: FOX }]);
        assert_eq!(state.sync(&[]), vec![]);
    }

    #[test]
    fn waited_window_is_not_announced_again_while_hung() {
        let mut state = announced();
        assert_eq!(state.wait(FOX), vec![Effect::Withdraw { key: FOX }]);
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![]
        );
        assert_eq!(state.wait(FOX), vec![]);
    }

    #[test]
    fn waited_window_is_announced_after_a_new_hang() {
        let mut state = announced();
        state.wait(FOX);
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", false)]),
            vec![]
        );
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![hung(FOX, "firefox")]
        );
    }

    #[test]
    fn windows_of_one_pid_share_one_notice() {
        let mut state = Unresponsive::default();
        let windows = [
            WindowFacts {
                name: "Firefox".to_owned(),
                ..window(3, Some(4242), "firefox", true)
            },
            window(5, Some(4242), "firefox", true),
            window(9, Some(4242), "firefox", true),
            window(11, Some(77), "foot", false),
        ];
        assert_eq!(state.sync(&windows), vec![hung(FOX, "Firefox")]);
        assert_eq!(
            state.force(FOX),
            vec![
                forcing(FOX, "Firefox"),
                Effect::Force {
                    key: FOX,
                    pid: 4242
                },
            ]
        );
    }

    #[test]
    fn pid_shared_by_two_apps_is_not_usable() {
        let mut state = Unresponsive::default();
        let windows = [
            window(3, Some(900), "org.gimp.GIMP", true),
            window(5, Some(900), "steam", true),
        ];
        assert_eq!(
            state.sync(&windows),
            vec![
                hung(HungKey::Window(3), "org.gimp.GIMP"),
                hung(HungKey::Window(5), "steam"),
            ]
        );
        assert_eq!(
            state.force(HungKey::Window(3)),
            vec![could_not_close(HungKey::Window(3), "org.gimp.GIMP")]
        );
        assert_eq!(state.force(HungKey::Pid(900)), vec![]);
    }

    #[test]
    fn force_without_pid_could_not_close() {
        let mut state = Unresponsive::default();
        let lone = HungKey::Window(7);
        assert_eq!(
            state.sync(&[window(7, None, "firefox", true)]),
            vec![hung(lone, "firefox")]
        );
        assert_eq!(state.force(lone), vec![could_not_close(lone, "firefox")]);
        // "Descartar" withdraws; the window is not announced again while hung.
        assert_eq!(state.wait(lone), vec![Effect::Withdraw { key: lone }]);
        assert_eq!(state.sync(&[window(7, None, "firefox", true)]), vec![]);
    }

    #[test]
    fn failed_notice_goes_once_the_window_answers() {
        let mut state = Unresponsive::default();
        let lone = HungKey::Window(7);
        state.sync(&[window(7, None, "firefox", true)]);
        state.force(lone);
        assert_eq!(state.sync(&[window(7, None, "firefox", true)]), vec![]);
        assert_eq!(
            state.sync(&[window(7, None, "firefox", false)]),
            vec![Effect::Withdraw { key: lone }]
        );
    }

    #[test]
    fn force_with_pid_shows_forcing_and_asks_once() {
        let mut state = announced();
        assert_eq!(
            state.force(FOX),
            vec![
                forcing(FOX, "firefox"),
                Effect::Force {
                    key: FOX,
                    pid: 4242
                },
            ]
        );
        assert_eq!(state.force(FOX), vec![]);
        assert_eq!(state.wait(FOX), vec![]);
    }

    #[test]
    fn forcing_survives_a_pong() {
        let mut state = announced();
        state.force(FOX);
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", false)]),
            vec![]
        );
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![]
        );
        assert_eq!(
            state.force_finished(FOX, ForceOutcome::Ended),
            vec![could_not_close(FOX, "firefox")]
        );
    }

    #[test]
    fn window_left_after_exit_fails() {
        let mut state = announced();
        state.force(FOX);
        assert_eq!(
            state.force_finished(FOX, ForceOutcome::Ended),
            vec![could_not_close(FOX, "firefox")]
        );
        // A late report changes nothing; "Descartar" withdraws, and the
        // still-hung window is not announced again until it answers.
        assert_eq!(state.force_finished(FOX, ForceOutcome::Ended), vec![]);
        assert_eq!(state.wait(FOX), vec![Effect::Withdraw { key: FOX }]);
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![]
        );
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", false)]),
            vec![]
        );
        assert_eq!(
            state.sync(&[window(7, Some(4242), "firefox", true)]),
            vec![hung(FOX, "firefox")]
        );
    }

    #[test]
    fn refused_or_failed_force_could_not_close() {
        for outcome in [
            ForceOutcome::Refused(Refusal::Compositor),
            ForceOutcome::Failed,
        ] {
            let mut state = announced();
            state.force(FOX);
            assert_eq!(
                state.force_finished(FOX, outcome),
                vec![could_not_close(FOX, "firefox")]
            );
            assert_eq!(state.sync(&[]), vec![Effect::Withdraw { key: FOX }]);
        }
    }

    #[test]
    fn window_gone_after_exit_withdraws() {
        let mut state = announced();
        state.force(FOX);
        assert_eq!(state.sync(&[]), vec![Effect::Withdraw { key: FOX }]);
        assert_eq!(state.force_finished(FOX, ForceOutcome::Ended), vec![]);
        assert_eq!(state.sync(&[]), vec![]);
    }

    #[test]
    fn unknown_keys_do_nothing() {
        let mut state = Unresponsive::default();
        assert_eq!(state.wait(FOX), vec![]);
        assert_eq!(state.force(FOX), vec![]);
        assert_eq!(state.force_finished(FOX, ForceOutcome::Ended), vec![]);
    }

    #[test]
    fn sync_looks_at_most_at_max_windows() {
        let mut state = Unresponsive::default();
        let windows: Vec<WindowFacts> = (0..MAX_WINDOWS as u64 + 10)
            .map(|id| window(id, None, "app", true))
            .collect();
        assert_eq!(state.sync(&windows).len(), MAX_WINDOWS);
        assert_eq!(state.entries.len(), MAX_WINDOWS);
    }

    fn me() -> SelfFacts {
        SelfFacts {
            uid: 1000,
            shell: 2000,
            parent: Some(1990),
            compositor: Some(1500),
            own_session: 1400,
        }
    }

    fn mine(sid: i32) -> ProcFacts {
        ProcFacts {
            uids: [1000; 4],
            sid,
            satellite: false,
        }
    }

    #[test]
    fn refuses_init_shell_parent_and_compositor() {
        assert_eq!(judge(0, &mine(0), &me()), Err(Refusal::NotAProcess));
        assert_eq!(judge(-3, &mine(0), &me()), Err(Refusal::NotAProcess));
        assert_eq!(judge(1, &mine(1), &me()), Err(Refusal::Init));
        assert_eq!(judge(2000, &mine(1400), &me()), Err(Refusal::Shell));
        assert_eq!(judge(1990, &mine(1400), &me()), Err(Refusal::ShellParent));
        assert_eq!(judge(1500, &mine(1400), &me()), Err(Refusal::Compositor));
    }

    #[test]
    fn unknown_compositor_is_refused() {
        let me = SelfFacts {
            compositor: None,
            ..me()
        };
        assert_eq!(
            judge(4242, &mine(4242), &me),
            Err(Refusal::CompositorUnknown)
        );
    }

    #[test]
    fn other_user_is_refused() {
        for index in 0..4 {
            let mut proc = mine(4242);
            proc.uids[index] = 0;
            assert_eq!(judge(4242, &proc, &me()), Err(Refusal::OtherUser));
        }
    }

    #[test]
    fn own_session_leader_is_refused() {
        assert_eq!(
            judge(1400, &mine(1400), &me()),
            Err(Refusal::OwnSessionLeader)
        );
    }

    #[test]
    fn session_leader_of_another_session_is_allowed() {
        // The launcher starts programs with `setsid -f` (D3).
        assert_eq!(judge(4242, &mine(4242), &me()), Ok(()));
    }

    #[test]
    fn ordinary_process_is_allowed() {
        assert_eq!(judge(4242, &mine(1400), &me()), Ok(()));
    }

    #[test]
    fn status_uids_reads_the_uid_line() {
        let status = "Name:\tcat\nUmask:\t0022\nState:\tR (running)\nTgid:\t31337\n\
                      Ngid:\t0\nPid:\t31337\nPPid:\t2468\nTracerPid:\t0\n\
                      Uid:\t1000\t1001\t1002\t1003\nGid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(status_uids(status), Some([1000, 1001, 1002, 1003]));
        assert_eq!(status_uids("Name:\tcat\nGid:\t1\t1\t1\t1\n"), None);
        assert_eq!(status_uids("Uid:\t1000\t1000\t1000\n"), None);
        assert_eq!(status_uids("Uid:\t1000\t1000\tx\t1000\n"), None);
        assert_eq!(status_uids("Uid:\t1000\t1000\t1000\t1000\t1000\n"), None);
    }
}
