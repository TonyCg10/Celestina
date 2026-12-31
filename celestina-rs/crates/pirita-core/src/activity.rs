//! Play activity: what the window and the console know of a program besides
//! the disk, its play time, whether its game lives and why it did not start.

use std::collections::BTreeMap;

use crate::{
    ids::ProgramId,
    program::{ListSection, Program},
};

/// Which programs a list is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listing {
    #[default]
    Visible,
    /// Only the hidden ones.
    Hidden,
}

/// Which of a program's two scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptMoment {
    Before,
    After,
}

/// What went wrong with a script.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptFault {
    /// It ended with this code, not zero.
    Exit(i32),
    /// A signal ended it.
    Signal,
    /// It could not be started.
    Spawn,
    /// It ran past the wait and was stopped.
    TimedOut,
    /// Refused: the isolated game could change it.
    Writable,
}

/// Why a program did not start; the window names it in Spanish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `bwrap` is not installed.
    NoBwrap,
    /// `bwrap` did not start, or ended before the program appeared.
    Start,
    /// GameMode's D-Bus proxy did not start.
    Bus,
    /// The runner it asks for is not installed.
    NoRunner,
    /// Preparing or spawning it failed.
    Launch,
    /// A native program's file has no execute permission.
    NotExecutable,
    /// It ran and ended before showing a window, after these seconds.
    Ended(u32),
    /// A script failed. Only [`ScriptMoment::Before`] keeps the game from
    /// starting; `After` is a notice.
    Script(ScriptMoment, ScriptFault),
}

impl Failure {
    /// Whether the game never opened: an after script's failure is a notice.
    pub fn kept_shut(self) -> bool {
        !matches!(self, Self::Script(ScriptMoment::After, _))
    }

    /// What the state file holds: a word, and what [`Failure::Ended`] and
    /// [`Failure::Script`] carry.
    pub fn words(self) -> String {
        match self {
            Self::NoBwrap => "bwrap".to_owned(),
            Self::Start => "start".to_owned(),
            Self::Bus => "bus".to_owned(),
            Self::NoRunner => "runner".to_owned(),
            Self::Launch => "launch".to_owned(),
            Self::NotExecutable => "noexec".to_owned(),
            Self::Ended(secs) => format!("ended {secs}"),
            Self::Script(moment, fault) => {
                let moment = match moment {
                    ScriptMoment::Before => "before",
                    ScriptMoment::After => "after",
                };
                let fault = match fault {
                    ScriptFault::Exit(code) => format!("exit {code}"),
                    ScriptFault::Signal => "signal".to_owned(),
                    ScriptFault::Spawn => "spawn".to_owned(),
                    ScriptFault::TimedOut => "timeout".to_owned(),
                    ScriptFault::Writable => "writable".to_owned(),
                };
                format!("script {moment} {fault}")
            }
        }
    }

    pub fn from_words<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        Some(match words.next()? {
            "bwrap" => Self::NoBwrap,
            "start" => Self::Start,
            "bus" => Self::Bus,
            "runner" => Self::NoRunner,
            "launch" => Self::Launch,
            "noexec" => Self::NotExecutable,
            "ended" => Self::Ended(words.next()?.parse().ok()?),
            "script" => {
                let moment = match words.next()? {
                    "before" => ScriptMoment::Before,
                    "after" => ScriptMoment::After,
                    _ => return None,
                };
                let fault = match words.next()? {
                    "exit" => ScriptFault::Exit(words.next()?.parse().ok()?),
                    "signal" => ScriptFault::Signal,
                    "spawn" => ScriptFault::Spawn,
                    "timeout" => ScriptFault::TimedOut,
                    "writable" => ScriptFault::Writable,
                    _ => return None,
                };
                Self::Script(moment, fault)
            }
            _ => return None,
        })
    }
}

/// What the watcher's ledger says of one program: its play time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayTotals {
    pub total_secs: u64,
    pub today_secs: u64,
    /// The end of the last session, in seconds since the Unix epoch.
    pub last_unix: Option<u64>,
}

/// Whether a program's game is opening, on screen or frozen by the console
/// pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    /// Launched, with no window yet.
    Starting,
    Running,
    Paused,
}

/// Play totals from `sessions.tsv` and the processes found by the scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    totals: BTreeMap<ProgramId, PlayTotals>,
    live: BTreeMap<ProgramId, Live>,
    /// Programs whose sandbox did not start; kept until a retry or a start.
    failures: BTreeMap<ProgramId, Failure>,
    paused_last: Option<ProgramId>,
}

impl Activity {
    /// Whether a list of `section` asked for `listing` shows `program`. Every
    /// list of programs asks here. A hidden program whose game lives stays in
    /// the visible lists, so it can always be resumed or closed.
    pub fn lists(&self, program: &Program, section: ListSection, listing: Listing) -> bool {
        let hidden = program.hidden_in.contains(&section);
        match listing {
            Listing::Visible => !hidden || self.live_of(&program.id).is_some(),
            Listing::Hidden => hidden,
        }
    }

    /// How many `programs` a list of `section` hides, when that leaves its
    /// visible view with none: what its empty state says.
    pub fn all_hidden<'a>(
        &self,
        programs: impl IntoIterator<Item = &'a Program>,
        section: ListSection,
    ) -> Option<usize> {
        let mut hidden = 0;
        for program in programs {
            if self.lists(program, section, Listing::Visible) {
                return None;
            }
            hidden += 1;
        }
        (hidden > 0).then_some(hidden)
    }

    pub fn new(
        totals: BTreeMap<ProgramId, PlayTotals>,
        live: BTreeMap<ProgramId, Live>,
    ) -> Activity {
        Activity {
            totals,
            live,
            failures: BTreeMap::new(),
            paused_last: None,
        }
    }

    pub fn with_failures(mut self, failures: BTreeMap<ProgramId, Failure>) -> Activity {
        self.failures = failures;
        self
    }

    pub fn with_paused_last(mut self, id: Option<ProgramId>) -> Activity {
        self.paused_last = id;
        self
    }

    /// The game paused last, which the console shows first.
    pub fn paused_last(&self) -> Option<&ProgramId> {
        self.paused_last.as_ref()
    }

    /// Keeps the failures `old` showed: a failure file is read only once. A
    /// program that runs again has none.
    pub fn carry_failures(&mut self, old: &Activity) {
        for (id, failure) in &old.failures {
            self.failures.entry(id.clone()).or_insert(*failure);
        }
        let live = &self.live;
        self.failures.retain(|id, _| !live.contains_key(id));
    }

    pub fn failure_of(&self, id: &ProgramId) -> Option<Failure> {
        self.failures.get(id).copied()
    }

    pub fn set_failure(&mut self, id: &ProgramId, failure: Failure) {
        self.failures.insert(id.clone(), failure);
    }

    pub fn clear_failure(&mut self, id: &ProgramId) {
        self.failures.remove(id);
    }

    pub fn totals_of(&self, id: &ProgramId) -> PlayTotals {
        self.totals.get(id).copied().unwrap_or_default()
    }

    pub fn live_of(&self, id: &ProgramId) -> Option<Live> {
        self.live.get(id).copied()
    }

    pub fn live(&self) -> &BTreeMap<ProgramId, Live> {
        &self.live
    }

    pub fn any_live(&self) -> bool {
        !self.live.is_empty()
    }
}

/// Where the window gets its [`Activity`]: the watcher's ledger and the scan
/// for running games. Read on a worker.
pub trait ActivitySource: Send + std::marker::Sync {
    fn read(&self) -> Activity;

    /// The failures left now, without reading the rest.
    fn failures(&self) -> BTreeMap<ProgramId, Failure> {
        self.read().failures
    }

    /// The games running or paused now, without reading the rest.
    fn live(&self) -> BTreeMap<ProgramId, Live> {
        self.read().live
    }

    /// Whether the game of `id` is paused now, without reading the rest.
    fn is_paused(&self, id: &ProgramId) -> bool {
        self.read().live_of(id) == Some(Live::Paused)
    }
}

/// A source with nothing played and nothing running.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoActivity;

impl ActivitySource for NoActivity {
    fn read(&self) -> Activity {
        Activity::default()
    }
}
