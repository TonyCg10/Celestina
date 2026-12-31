//! What the window knows besides the disk: play activity and what a tile
//! says of it.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use pirita_core::ProgramId;

use crate::copy;

pub use pirita_console::when;
use pirita_core::activity::Failure;
pub use pirita_core::activity::{Activity, ActivitySource, Live, NoActivity, PlayTotals};

pub use pirita_io::manage::{MANIFEST, PREFIX};

/// The badge on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Starting,
    Paused,
    Running,
    /// Its sandbox did not start.
    Failed,
    /// A native program with nothing else to say.
    Linux,
}

/// What a tile or row says of a program besides its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub badge: Option<Badge>,
    /// `"41 h · hoy"`, `"64 h · ahora"` or `"sin jugar"`.
    pub subtitle: String,
}

/// Whether "Cerrar el juego" stands where "Jugar" did: the game is up. One
/// still opening keeps its cancel.
pub fn closable(activity: &Activity, id: &ProgramId) -> bool {
    matches!(activity.live_of(id), Some(Live::Running | Live::Paused))
}

/// The badge and subtitle of `id` from the ledger's totals and the scan.
pub fn card_state(activity: &Activity, id: &ProgramId, now: u64) -> Card {
    let totals = activity.totals_of(id);
    let live = activity.live_of(id);
    let badge = live
        .map(|live| match live {
            Live::Starting => Badge::Starting,
            Live::Running => Badge::Running,
            Live::Paused => Badge::Paused,
        })
        .or_else(|| {
            activity
                .failure_of(id)
                .filter(|failure| failure.kept_shut())
                .map(|_| Badge::Failed)
        });
    let subtitle = if totals.total_secs == 0 && live.is_none() {
        copy::NEVER_PLAYED.to_owned()
    } else {
        let played = copy::duration_short(totals.total_secs);
        let when = match live {
            Some(Live::Starting | Live::Running) => copy::NOW.to_owned(),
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
        let failures = self.failures();
        let paused_last = self
            .runtime_dir
            .as_deref()
            .and_then(|runtime| crate::run::state::last_paused(runtime, Path::new("/proc")));
        Activity::new(totals, live)
            .with_failures(failures)
            .with_paused_last(paused_last)
    }

    fn failures(&self) -> BTreeMap<ProgramId, Failure> {
        self.runtime_dir
            .as_deref()
            .map(crate::run::state::read_failures)
            .unwrap_or_default()
    }

    fn live(&self) -> BTreeMap<ProgramId, Live> {
        self.runtime_dir
            .as_deref()
            .map(|runtime| crate::run::state::read_all(runtime, Path::new("/proc")))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, state)| {
                let live = match state {
                    crate::run::state::LiveState::Starting => Live::Starting,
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
