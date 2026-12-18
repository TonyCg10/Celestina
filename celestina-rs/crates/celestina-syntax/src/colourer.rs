//! Checkpointed, budgeted colouring: lines parsed in the background, cascade stop after edits.

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use syntect::parsing::{ParseState, Scope, ScopeStack};

use crate::grammar::{GrammarId, Grammars};
use crate::{Lines, Role};

/// Lines longer than this (in bytes) are left plain and do not touch the
/// parse state, so a minified file cannot stall the parser.
pub const GIANT_LINE: usize = 10_000;

const CHECKPOINT_EVERY: usize = 256;
// A checkpoint this close to the one before it adds nothing; edits would
// otherwise leave one extra checkpoint behind each time.
const CHECKPOINT_MIN_GAP: usize = 64;
const MEMO_CAP: usize = 4096;

type Spans = Vec<(Range<usize>, Role)>;

#[derive(Clone, PartialEq)]
struct Snapshot {
    parse: ParseState,
    scopes: ScopeStack,
}

struct Cursor {
    line: usize,
    snap: Snapshot,
}

struct Mark {
    snap: Snapshot,
    // Computed before an edit that has not been re-parsed up to here: usable
    // only as the target of the cascade comparison.
    stale: bool,
}

struct Parsed {
    hash: u64,
    spans: Spans,
}

/// Colours one document. `edit` after every change, `advance` from the host's
/// tick, `line` for what is on screen.
pub struct Colourer {
    grammars: Arc<Grammars>,
    // The state before line 0; `None` when the id belongs to no grammar, which
    // leaves the colourer inert.
    initial: Option<Snapshot>,
    parsed: Vec<Option<Parsed>>,
    marks: BTreeMap<usize, Mark>,
    // First line not parsed yet, with the state at its start.
    frontier: Option<Cursor>,
    // Re-parse after an edit, from the last good checkpoint, until a stale
    // checkpoint matches or it reaches the frontier.
    repair: Option<Cursor>,
    // No stale checkpoint before this line may end the repair: the edits
    // reach up to it.
    pending_end: usize,
    memo: HashMap<Vec<Scope>, Option<Role>>,
    parsed_lines: usize,
}

fn hash_text(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Colourer {
    pub fn new(grammars: Arc<Grammars>, id: GrammarId) -> Colourer {
        let initial = grammars.syntax(id).map(|syntax| Snapshot {
            parse: ParseState::new(syntax),
            scopes: ScopeStack::new(),
        });
        Colourer {
            frontier: initial.clone().map(|snap| Cursor { line: 0, snap }),
            initial,
            grammars,
            parsed: Vec::new(),
            marks: BTreeMap::new(),
            repair: None,
            pending_end: 0,
            memo: HashMap::new(),
            parsed_lines: 0,
        }
    }

    /// Lines parsed so far, re-parses included.
    pub fn parsed_lines(&self) -> usize {
        self.parsed_lines
    }

    /// Lines where a parse state is kept, in order.
    pub fn checkpoint_lines(&self) -> Vec<usize> {
        self.marks.keys().copied().collect()
    }

    /// The editor replaced `removed` lines from `first_line` with `inserted`
    /// lines. Colours the new text has not reached yet are never served for it.
    pub fn edit(&mut self, first_line: usize, removed: usize, inserted: usize) {
        if self.initial.is_none() {
            return;
        }
        let end = first_line + removed;
        if first_line < self.parsed.len() {
            let upto = end.min(self.parsed.len());
            self.parsed
                .splice(first_line..upto, (0..inserted).map(|_| None));
        }

        let moved = std::mem::take(&mut self.marks);
        for (line, mut mark) in moved {
            if line <= first_line {
                self.marks.insert(line, mark);
            } else if line > end {
                mark.stale = true;
                self.marks.insert(line + inserted - removed, mark);
            }
        }

        let Some(frontier) = self.frontier.as_mut() else {
            return;
        };
        if first_line >= frontier.line {
            return;
        }
        if end > frontier.line {
            self.marks.retain(|_, mark| !mark.stale);
            self.frontier = self.last_good(first_line);
            self.repair = None;
            self.pending_end = 0;
            return;
        }
        frontier.line = frontier.line + inserted - removed;
        let reach = first_line + inserted;
        self.pending_end = if self.repair.is_none() {
            reach
        } else if end <= self.pending_end {
            (self.pending_end + inserted)
                .saturating_sub(removed)
                .max(reach)
        } else {
            reach
        };
        self.repair = self.last_good(first_line);
    }

    fn last_good(&self, line: usize) -> Option<Cursor> {
        match self
            .marks
            .range(..=line)
            .rev()
            .find(|(_, mark)| !mark.stale)
        {
            Some((at, mark)) => Some(Cursor {
                line: *at,
                snap: mark.snap.clone(),
            }),
            None => self.initial.clone().map(|snap| Cursor { line: 0, snap }),
        }
    }

    /// The colours of line `n` if it has been parsed from exactly `text`.
    pub fn line(&mut self, n: usize, text: &str) -> Option<&[(Range<usize>, Role)]> {
        let held = self.parsed.get(n)?.as_ref()?;
        (held.hash == hash_text(text)).then_some(held.spans.as_slice())
    }

    /// Parses for at most about `budget`; `true` when more is left.
    pub fn advance(&mut self, lines: &dyn Lines, budget: Duration) -> bool {
        if self.initial.is_none() {
            return false;
        }
        let started = Instant::now();
        loop {
            if !self.step(lines) {
                return false;
            }
            if started.elapsed() >= budget {
                return true;
            }
        }
    }

    // One line of work; `false` when nothing is left.
    fn step(&mut self, lines: &dyn Lines) -> bool {
        let total = lines.len();
        self.parsed.truncate(total);
        self.marks.retain(|line, _| *line <= total);

        if let (Some(repair), Some(frontier)) = (&self.repair, &self.frontier) {
            if repair.line >= frontier.line {
                self.take_over_frontier();
            }
        }
        let repairing = self.repair.is_some();
        let cursor = match (self.repair.take(), self.frontier.take()) {
            (Some(repair), frontier) => {
                self.frontier = frontier;
                repair
            }
            (None, Some(frontier)) => frontier,
            (None, None) => return false,
        };
        let mut cursor = cursor;

        if cursor.line >= total {
            if repairing {
                self.take_over(cursor);
            } else {
                self.frontier = Some(cursor);
            }
            return false;
        }

        if repairing && self.cascade_stops(&cursor) {
            return self.frontier.as_ref().is_some_and(|f| f.line < total);
        }
        if cursor.line > 0 && cursor.line % CHECKPOINT_EVERY == 0 {
            self.marks.insert(
                cursor.line,
                Mark {
                    snap: cursor.snap.clone(),
                    stale: false,
                },
            );
        }

        self.parse_one(lines.line(cursor.line), cursor.line, &mut cursor.snap);
        cursor.line += 1;
        if repairing {
            self.repair = Some(cursor);
        } else {
            self.frontier = Some(cursor);
        }
        self.repair.is_some() || self.frontier.as_ref().is_some_and(|f| f.line < total)
    }

    fn take_over_frontier(&mut self) {
        if let Some(repair) = self.repair.take() {
            self.take_over(repair);
        }
    }

    // The repair reached the frontier (or the end): it is the frontier now,
    // and no checkpoint past it was ever computed.
    fn take_over(&mut self, cursor: Cursor) {
        self.marks.retain(|_, mark| !mark.stale);
        self.frontier = Some(cursor);
        self.repair = None;
        self.pending_end = 0;
        self.prune_marks();
    }

    // True when a stale checkpoint at this line has the very state the repair
    // arrived with: everything after it is as it was, so the repair is over.
    fn cascade_stops(&mut self, cursor: &Cursor) -> bool {
        let Some(mark) = self.marks.get(&cursor.line) else {
            return false;
        };
        if !mark.stale {
            return false;
        }
        if cursor.line >= self.pending_end && mark.snap == cursor.snap {
            for mark in self.marks.values_mut() {
                mark.stale = false;
            }
            self.pending_end = 0;
            self.prune_marks();
            return true;
        }
        self.marks.remove(&cursor.line);
        false
    }

    fn prune_marks(&mut self) {
        let mut previous: Option<usize> = None;
        let mut drop = Vec::new();
        for line in self.marks.keys() {
            match previous {
                Some(p) if line - p < CHECKPOINT_MIN_GAP => drop.push(*line),
                _ => previous = Some(*line),
            }
        }
        for line in drop {
            self.marks.remove(&line);
        }
    }

    fn parse_one(&mut self, text: &str, n: usize, snap: &mut Snapshot) {
        self.parsed_lines += 1;
        let spans = if text.len() > GIANT_LINE {
            Vec::new()
        } else {
            self.colour(text, snap)
        };
        if self.parsed.len() <= n {
            self.parsed.resize_with(n + 1, || None);
        }
        self.parsed[n] = Some(Parsed {
            hash: hash_text(text),
            spans,
        });
    }

    fn colour(&mut self, text: &str, snap: &mut Snapshot) -> Spans {
        let grammars = Arc::clone(&self.grammars);
        let Ok(ops) = snap.parse.parse_line(text, grammars.set()) else {
            return Vec::new();
        };
        let mut spans: Spans = Vec::new();
        let mut last = 0;
        for (at, op) in &ops {
            if *at > last {
                self.push_span(&grammars, &mut spans, last..*at, &snap.scopes);
            }
            if snap.scopes.apply(op).is_err() {
                return Vec::new();
            }
            last = *at;
        }
        if last < text.len() {
            self.push_span(&grammars, &mut spans, last..text.len(), &snap.scopes);
        }
        spans
    }

    fn push_span(
        &mut self,
        grammars: &Grammars,
        spans: &mut Spans,
        range: Range<usize>,
        scopes: &ScopeStack,
    ) {
        let Some(role) = self.role_for(grammars, scopes.as_slice()) else {
            return;
        };
        match spans.last_mut() {
            Some((last, held)) if *held == role && last.end == range.start => last.end = range.end,
            _ => spans.push((range, role)),
        }
    }

    fn role_for(&mut self, grammars: &Grammars, scopes: &[Scope]) -> Option<Role> {
        if let Some(role) = self.memo.get(scopes) {
            return *role;
        }
        let role = grammars.role_of(scopes);
        if self.memo.len() >= MEMO_CAP {
            self.memo.clear();
        }
        self.memo.insert(scopes.to_vec(), role);
        role
    }
}
