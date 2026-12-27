//! What the window knows besides the disk: play activity and what a tile
//! says of it.

use crate::run::state::Failure;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use pirita_core::ProgramId;

use crate::copy;

pub use pirita_io::manage::{MANIFEST, PREFIX};

/// What the watcher's ledger says of one program: its play time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayTotals {
    pub total_secs: u64,
    pub today_secs: u64,
    /// The end of the last session, in seconds since the Unix epoch.
    pub last_unix: Option<u64>,
}

/// Whether a program's game is on screen or frozen by the console pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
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

/// The badge on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Paused,
    Running,
    /// Its sandbox did not start.
    Failed,
}

/// What a tile or row says of a program besides its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub badge: Option<Badge>,
    /// `"41 h · hoy"`, `"64 h · ahora"` or `"sin jugar"`.
    pub subtitle: String,
}

/// The seconds in a day: the unit `days_ago` counts.
const DAY: u64 = 86_400;

/// When `last` was, as a person says it, `now` being seconds since the epoch.
pub fn when(now: u64, last: Option<u64>) -> Option<String> {
    last.map(|last| copy::days_ago(now.saturating_sub(last) / DAY))
}

/// The badge and subtitle of `id` from the ledger's totals and the scan.
pub fn card_state(activity: &Activity, id: &ProgramId, now: u64) -> Card {
    let totals = activity.totals_of(id);
    let live = activity.live_of(id);
    let badge = live
        .map(|live| match live {
            Live::Running => Badge::Running,
            Live::Paused => Badge::Paused,
        })
        .or_else(|| activity.failure_of(id).map(|_| Badge::Failed));
    let subtitle = if totals.total_secs == 0 && live.is_none() {
        copy::NEVER_PLAYED.to_owned()
    } else {
        let played = copy::duration_short(totals.total_secs);
        let when = match live {
            Some(Live::Running) => copy::NOW.to_owned(),
            Some(Live::Paused) => copy::days_ago(0),
            None => when(now, totals.last_unix).unwrap_or_else(|| copy::days_ago(0)),
        };
        format!("{played} · {when}")
    };
    Card { badge, subtitle }
}

/// The real source: the session ledger and the marks live watchers leave in
/// `$XDG_RUNTIME_DIR/pirita/live/`. Read on a worker.
#[derive(Clone, Debug)]
pub struct RunActivity {
    pub sessions: PathBuf,
    pub runtime_dir: Option<PathBuf>,
}

impl ActivitySource for RunActivity {
    fn read(&self) -> Activity {
        let now = pirita_io::watch::session::unix_now();
        let day = crate::run::centre::day_start(now);
        let totals = pirita_io::watch::session::totals(&self.sessions, day)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, sums)| {
                let totals = PlayTotals {
                    total_secs: sums.total,
                    today_secs: sums.today,
                    last_unix: Some(sums.last).filter(|last| *last > 0),
                };
                (id, totals)
            })
            .collect();
        let live = self.live();
        let failures = self
            .runtime_dir
            .as_deref()
            .map(crate::run::state::take_failures)
            .unwrap_or_default();
        let paused_last = self
            .runtime_dir
            .as_deref()
            .and_then(|runtime| crate::run::state::last_paused(runtime, Path::new("/proc")));
        Activity::new(totals, live)
            .with_failures(failures)
            .with_paused_last(paused_last)
    }

    fn live(&self) -> BTreeMap<ProgramId, Live> {
        self.runtime_dir
            .as_deref()
            .map(|runtime| crate::run::state::read_all(runtime, Path::new("/proc")))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, state)| {
                let live = match state {
                    crate::run::state::LiveState::Running => Live::Running,
                    crate::run::state::LiveState::Paused { .. } => Live::Paused,
                };
                (id, live)
            })
            .collect()
    }

    fn is_paused(&self, id: &ProgramId) -> bool {
        self.runtime_dir.as_deref().is_some_and(|runtime| {
            matches!(
                crate::run::state::read_all(runtime, Path::new("/proc")).get(id),
                Some(crate::run::state::LiveState::Paused { .. })
            )
        })
    }
}
