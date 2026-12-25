//! The play-session ledger: one bounded TSV line per finished session,
//! appended, and the totals the library and console read from it.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use pirita_core::ids::ProgramId;

pub const MAX_LINE: usize = 256;
/// The tail of the ledger that is read; older sessions drop out of the
/// totals rather than make the read unbounded.
pub const MAX_READ: u64 = 16 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub program: ProgramId,
    /// Unix seconds.
    pub start: u64,
    pub end: u64,
    pub paused_secs: u64,
}

impl Session {
    /// Seconds played: the span minus the time spent frozen.
    pub fn played(&self) -> u64 {
        self.end
            .saturating_sub(self.start)
            .saturating_sub(self.paused_secs)
    }

    fn line(&self) -> Option<String> {
        let id = &self.program.0;
        if id.is_empty() || id.contains(['\t', '\n', '\r']) {
            return None;
        }
        let line = format!("{id}\t{}\t{}\t{}\n", self.start, self.end, self.paused_secs);
        (line.len() <= MAX_LINE).then_some(line)
    }

    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split('\t');
        let program = fields.next().filter(|id| !id.is_empty())?;
        let start = fields.next()?.parse().ok()?;
        let end: u64 = fields.next()?.parse().ok()?;
        let paused_secs = fields.next()?.parse().ok()?;
        if fields.next().is_some() || end < start {
            return None;
        }
        Some(Self {
            program: ProgramId(program.to_owned()),
            start,
            end,
            paused_secs,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    /// Seconds played, all sessions read.
    pub total: u64,
    /// Seconds played in sessions that ended at or after `day_start`.
    pub today: u64,
    /// The end of the last session (Unix seconds).
    pub last: u64,
}

pub struct Ledger;

impl Ledger {
    /// Appends `session` as one line in one write (`O_APPEND`), so two
    /// watchers ending together never interleave.
    pub fn append(path: &Path, session: &Session) -> io::Result<()> {
        let line = session
            .line()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "session line too long"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        file.write_all(line.as_bytes())
    }
}

/// Totals per program from the last [`MAX_READ`] bytes of the ledger; a
/// line that does not parse is skipped. A missing ledger is empty.
pub fn totals(path: &Path, day_start: u64) -> io::Result<BTreeMap<ProgramId, Totals>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    let len = file.metadata()?.len();
    let skip_first = len > MAX_READ;
    if skip_first {
        file.seek(SeekFrom::Start(len - MAX_READ))?;
    }
    let mut bytes = Vec::new();
    file.take(MAX_READ).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut sums: BTreeMap<ProgramId, Totals> = BTreeMap::new();
    for line in text.lines().skip(usize::from(skip_first)) {
        let Some(session) = Session::parse(line) else {
            continue;
        };
        let played = session.played();
        let entry = sums.entry(session.program).or_default();
        entry.total = entry.total.saturating_add(played);
        if session.end >= day_start {
            entry.today = entry.today.saturating_add(played);
        }
        entry.last = entry.last.max(session.end);
    }
    Ok(sums)
}

/// The current Unix second; 0 on a clock before 1970.
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}
