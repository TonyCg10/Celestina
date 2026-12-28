//! The long terminal commands the zsh hook tells of (CEL-D-050): which run,
//! how the ended ones went and the window each was typed in. `/proc` is only
//! read, and nothing is ever signalled.

use std::{collections::VecDeque, fs, os::unix::fs::MetadataExt};

use crate::providers::niri::Window;

/// The commands followed at once, and the ended ones shown at once.
const MAX_COMMANDS: usize = 16;

/// The ended tokens remembered, for a start that arrives after its end.
const REMEMBERED: usize = 32;

/// How far up a shell's parents its terminal is looked for.
const MAX_PARENTS: usize = 32;

/// How often a shown command's time and shell are looked at.
const STEP_MS: u64 = 1000;

/// What `/proc` says of a process that still runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub parent: u32,
    /// When it began, in clock ticks since boot: tells a reused pid apart.
    pub start: u64,
    /// It runs as this user.
    pub mine: bool,
}

/// Where processes are read from.
pub trait Processes {
    /// `None` for one that is gone or only waits to be reaped.
    fn stat(&self, pid: u32) -> Option<Stat>;
}

/// `/proc`.
pub struct Procfs;

impl Processes for Procfs {
    fn stat(&self, pid: u32) -> Option<Stat> {
        let dir = format!("/proc/{pid}");
        let mine = fs::metadata(&dir).ok()?.uid() == fs::metadata("/proc/self").ok()?.uid();
        let text = fs::read(format!("{dir}/stat")).ok()?;
        parse_stat(&String::from_utf8_lossy(&text), mine)
    }
}

/// `pid (comm) state ppid … starttime …`; `comm` may hold spaces and `)`.
fn parse_stat(text: &str, mine: bool) -> Option<Stat> {
    let mut fields = text.rsplit_once(')')?.1.split_ascii_whitespace();
    if matches!(fields.next()?, "Z" | "X") {
        return None;
    }
    let parent = fields.next()?.parse().ok()?;
    // `starttime` is field 22; `ppid`, just read, is field 4.
    let start = fields.nth(17)?.parse().ok()?;
    Some(Stat {
        parent,
        start,
        mine,
    })
}

/// The window the shell `pid` sits in: that of its nearest parent with one;
/// among several of one process, the focused one.
fn window_of(pid: u32, processes: &dyn Processes, windows: &[Window]) -> Option<u64> {
    let mut at = pid;
    for _ in 0..MAX_PARENTS {
        let own: Vec<&Window> = windows
            .iter()
            .filter(|w| w.pid.and_then(|p| u32::try_from(p).ok()) == Some(at))
            .collect();
        match own.as_slice() {
            [] => {}
            [only] => return Some(only.id),
            several => return several.iter().find(|w| w.is_focused).map(|w| w.id),
        }
        at = processes.stat(at)?.parent;
        if at <= 1 {
            break;
        }
    }
    None
}

/// The clock in a `<pid>-<digits>` token, ordered as a number.
fn clock(token: &str) -> (usize, &str) {
    let digits = token.split_once('-').map_or("", |(_, digits)| digits);
    (digits.len(), digits)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Running {
    token: String,
    label: String,
    pid: u32,
    start: u64,
    since_ms: u64,
    window: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ended {
    token: String,
    label: String,
    status: u8,
    took_ms: u64,
    until_ms: u64,
    window: Option<u64>,
}

/// How a shown command stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Running for so many milliseconds.
    Running(u64),
    Ended {
        status: u8,
        took_ms: u64,
    },
}

/// A command to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run<'a> {
    pub token: &'a str,
    pub label: &'a str,
    pub window: Option<u64>,
    pub state: State,
}

/// The commands told of. Times are the shell's clock, in Unix milliseconds.
#[derive(Clone, Debug, Default)]
pub struct Commands {
    running: Vec<Running>,
    ended: Vec<Ended>,
    over: VecDeque<String>,
    /// How long one runs before it is shown.
    after_ms: u64,
}

impl Commands {
    /// Takes in that the shell `pid` runs a command now. Refused: one that
    /// already ended, a shell that is gone or another user's, and one over
    /// the limit.
    pub fn start(
        &mut self,
        token: String,
        pid: u32,
        label: String,
        now_ms: u64,
        processes: &dyn Processes,
        windows: &[Window],
    ) {
        if self.over.contains(&token) || self.running.iter().any(|r| r.token == token) {
            return;
        }
        let Some(shell) = processes.stat(pid).filter(|stat| stat.mine) else {
            return;
        };
        // The hook sends in the background: an older start may come late.
        if self
            .running
            .iter()
            .any(|r| r.pid == pid && r.start == shell.start && clock(&r.token) > clock(&token))
        {
            return;
        }
        // A shell runs one command at a time: an older one lost its end.
        self.running.retain(|r| r.pid != pid);
        self.drop_dead(processes);
        if self.running.len() >= MAX_COMMANDS {
            return;
        }
        self.running.push(Running {
            window: window_of(pid, processes, windows),
            token,
            label,
            pid,
            start: shell.start,
            since_ms: now_ms,
        });
    }

    /// Takes in that the command `token` ended. One that got to be shown says
    /// how for `done_ms`.
    pub fn end(&mut self, token: String, status: u8, now_ms: u64, done_ms: u64) {
        if let Some(at) = self.running.iter().position(|r| r.token == token) {
            let run = self.running.remove(at);
            let took_ms = now_ms.saturating_sub(run.since_ms);
            if took_ms >= self.after_ms && done_ms > 0 {
                if self.ended.len() >= MAX_COMMANDS {
                    self.ended.remove(0);
                }
                self.ended.push(Ended {
                    token: run.token,
                    label: run.label,
                    status,
                    took_ms,
                    until_ms: now_ms.saturating_add(done_ms),
                    window: run.window,
                });
            }
        }
        if self.over.len() >= REMEMBERED {
            self.over.pop_front();
        }
        self.over.push_back(token);
    }

    /// Forgets what is over at `now_ms` and the commands of shells that died.
    pub fn follow(&mut self, now_ms: u64, after_ms: u64, processes: &dyn Processes) {
        self.after_ms = after_ms;
        self.drop_dead(processes);
        self.ended.retain(|e| e.until_ms > now_ms);
        // The clock was set back.
        for run in &mut self.running {
            run.since_ms = run.since_ms.min(now_ms);
        }
    }

    fn drop_dead(&mut self, processes: &dyn Processes) {
        self.running.retain(|r| {
            processes
                .stat(r.pid)
                .is_some_and(|stat| stat.start == r.start)
        });
    }

    /// The commands to show at `now_ms`.
    pub fn shown(&self, now_ms: u64) -> impl Iterator<Item = Run<'_>> {
        let running = self.running.iter().filter_map(move |r| {
            let ran = now_ms.saturating_sub(r.since_ms);
            (ran >= self.after_ms).then_some(Run {
                token: &r.token,
                label: &r.label,
                window: r.window,
                state: State::Running(ran),
            })
        });
        let ended = self.ended.iter().filter(move |e| e.until_ms > now_ms);
        running.chain(ended.map(|e| Run {
            token: &e.token,
            label: &e.label,
            window: e.window,
            state: State::Ended {
                status: e.status,
                took_ms: e.took_ms,
            },
        }))
    }

    /// How many milliseconds until what is shown changes.
    #[must_use]
    pub fn next_in(&self, now_ms: u64) -> Option<u64> {
        let running = self.running.iter().map(|r| {
            let ran = now_ms.saturating_sub(r.since_ms);
            if ran < self.after_ms {
                self.after_ms - ran
            } else {
                STEP_MS - ran % STEP_MS
            }
        });
        let ended = self.ended.iter().map(|e| e.until_ms.saturating_sub(now_ms));
        running.chain(ended).filter(|left| *left > 0).min()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use celestina_shell::{
        live::{Action, Activity, Place},
        phone::PhoneState,
        storage::StorageState,
    };

    use super::*;
    use crate::{
        copy,
        island::live::sources::{self, Dismissed, Jobs, Sources},
        recording::Published,
    };

    const AFTER: u64 = 10_000;
    const DONE: u64 = 8_000;

    /// A terminal (`10`) with a shell (`41`) in it.
    struct Table(HashMap<u32, Stat>);

    impl Table {
        fn new() -> Self {
            let stat = |parent| Stat {
                parent,
                start: 7,
                mine: true,
            };
            Table(HashMap::from([(41, stat(10)), (10, stat(1))]))
        }
    }

    impl Processes for Table {
        fn stat(&self, pid: u32) -> Option<Stat> {
            self.0.get(&pid).copied()
        }
    }

    fn window(id: u64, pid: i32, is_focused: bool) -> Window {
        Window {
            id,
            pid: Some(pid),
            is_focused,
            ..Window::default()
        }
    }

    fn started(table: &Table, windows: &[Window]) -> Commands {
        let mut commands = Commands::default();
        commands.follow(0, AFTER, table);
        commands.start("41-1".into(), 41, "cargo test".into(), 0, table, windows);
        commands
    }

    fn listed(commands: &Commands, now_ms: u64) -> Vec<Activity> {
        let sources = Sources {
            player: None,
            recording: Published::default(),
            transfer: None,
            storage: &StorageState::default(),
            phone: &PhoneState::Absent,
            restart: None,
            scan: None,
            files: None,
            commands,
            notices: &[],
            jobs: &Jobs::default(),
            player_piece: false,
            kept: &[],
            kept_max: 3,
            windows: &[],
            dismissed: &Dismissed::default(),
        };
        sources::activities(&sources, &[], now_ms)
    }

    #[test]
    fn an_end_before_its_start_shows_nothing() {
        let table = Table::new();
        let mut commands = Commands::default();
        commands.follow(0, AFTER, &table);
        commands.end("41-1".into(), 0, 0, DONE);
        commands.start("41-1".into(), 41, "make".into(), 1, &table, &[]);
        assert!(listed(&commands, AFTER * 2).is_empty());
        assert_eq!(commands.next_in(1), None);
    }

    #[test]
    fn a_short_command_never_shows() {
        let table = Table::new();
        let mut commands = started(&table, &[]);
        assert!(listed(&commands, AFTER - 1).is_empty());
        assert_eq!(commands.next_in(4_000), Some(AFTER - 4_000));
        commands.end("41-1".into(), 0, AFTER - 1, DONE);
        assert!(listed(&commands, AFTER).is_empty());
    }

    #[test]
    fn a_long_command_runs_and_then_says_how_it_ended() {
        let table = Table::new();
        let mut commands = started(&table, &[]);
        let running = listed(&commands, 72_500);
        assert_eq!(
            (running[0].title.as_str(), running[0].detail.as_str()),
            ("cargo test", "1 min 12 s")
        );
        assert_eq!(commands.next_in(72_500), Some(500));

        commands.end("41-1".into(), 101, 184_000, DONE);
        let done = listed(&commands, 184_000);
        assert_eq!(done[0].title, copy::live_command_done("cargo test"));
        assert_eq!(done[0].detail, copy::live_command_result(101, 184_000));
        assert_ne!(done[0].id, running[0].id);
        assert_eq!(commands.next_in(184_000), Some(DONE));
        commands.follow(184_000 + DONE, AFTER, &table);
        assert!(listed(&commands, 184_000 + DONE).is_empty());
    }

    #[test]
    fn a_late_older_start_keeps_the_running_command() {
        let table = Table::new();
        let mut commands = Commands::default();
        commands.follow(0, AFTER, &table);
        commands.start("41-200".into(), 41, "cargo test".into(), 0, &table, &[]);
        commands.start("41-100".into(), 41, "make".into(), 0, &table, &[]);
        let shown = listed(&commands, AFTER);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].title, "cargo test");
        commands.start("41-300".into(), 41, "make".into(), 0, &table, &[]);
        assert_eq!(listed(&commands, AFTER)[0].title, "make");
    }

    #[test]
    fn a_dead_shell_takes_its_command_away() {
        let mut table = Table::new();
        let mut commands = started(&table, &[]);
        // Its pid went to another process.
        if let Some(stat) = table.0.get_mut(&41) {
            stat.start = 8;
        }
        commands.follow(AFTER, AFTER, &table);
        assert!(listed(&commands, AFTER).is_empty());

        let commands = started(&Table(HashMap::new()), &[]);
        assert_eq!(commands.next_in(0), None);
    }

    #[test]
    fn a_command_without_window_has_no_go() {
        let table = Table::new();
        let bare = listed(&started(&table, &[window(3, 99, true)]), AFTER);
        assert!(!bare[0].actions(Place::Island).contains(&Action::Go));

        // Two windows of one terminal process: the focused one.
        let windows = [window(1, 10, false), window(2, 10, true)];
        let commands = started(&table, &windows);
        let list = listed(&commands, AFTER);
        assert!(list[0].actions(Place::Island).contains(&Action::Go));
        assert_eq!(
            sources::command_window(list[0].id, &commands, AFTER),
            Some(2)
        );
    }

    #[test]
    fn another_users_shell_and_a_seventeenth_command_are_refused() {
        let mut table = Table::new();
        if let Some(stat) = table.0.get_mut(&41) {
            stat.mine = false;
        }
        assert_eq!(started(&table, &[]).next_in(0), None);

        let mut commands = Commands::default();
        for pid in 100..120 {
            table.0.insert(
                pid,
                Stat {
                    parent: 1,
                    start: 1,
                    mine: true,
                },
            );
            commands.start(format!("{pid}-1"), pid, "make".into(), 0, &table, &[]);
        }
        assert_eq!(commands.shown(0).count(), MAX_COMMANDS);
    }

    #[test]
    fn a_stat_line_gives_the_parent_and_the_start() {
        let line = "41 (a ) b) S 10 41 41 0 -1 4194304 1 0 0 0 0 0 0 0 20 0 1 0 555 1 2";
        assert_eq!(
            parse_stat(line, true),
            Some(Stat {
                parent: 10,
                start: 555,
                mine: true
            })
        );
        assert_eq!(parse_stat(&line.replace(" S ", " Z "), true), None);
        let me = std::process::id();
        assert!(Procfs.stat(me).is_some_and(|stat| stat.mine));
    }
}
