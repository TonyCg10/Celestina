//! Console mode's options panel: its levels, the focus in each, and what a
//! press asks of the host. Pure state; the host writes and searches.

use celestina_ui::Key;
use pirita_core::{activity::Activity, ListSection, ProgramId, RunnerId};
use pirita_io::library::{Library, ProgramRef};

use crate::{
    before_script_failed,
    cover_search::{CoverSearch, Stage},
    primary_action, ConsoleAction,
};

/// The cover grid's columns.
pub const COLUMNS: usize = 3;

/// What a downgrade warning says before a runner is taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub runner: RunnerId,
    pub chosen_wine: String,
    pub last_wine: String,
    /// The bottle's name and how many other programs it holds.
    pub place: String,
    pub others: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Main,
    Runners,
    Environment,
    Cover(CoverSearch),
    Warning(Warning),
}

/// A row of a list level, in the order shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Primary,
    /// "Jugar" with the script, while the primary entry skips it.
    WithScript,
    Close,
    Environment,
    Runner,
    Cover,
    /// The program's page in the window.
    Window,
    /// Hide the program, or show it again.
    Hide,
    /// One runner of the runners' list.
    Pick(RunnerId),
    /// The environment the program is in.
    Here,
    /// A copy of its own for a program of a shared environment.
    Loose,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub program: ProgramId,
    pub level: Level,
    focus: usize,
    /// A native program has no environment or runner rows.
    native: bool,
}

/// Whether any program of `found`'s environment is on screen or frozen.
fn environment_live(found: &ProgramRef<'_>, activity: &Activity) -> bool {
    found
        .entry
        .file
        .programs
        .iter()
        .any(|program| activity.live_of(&program.id).is_some())
}

impl Panel {
    pub fn new(program: ProgramId) -> Panel {
        Panel {
            program,
            level: Level::Main,
            focus: 0,
            native: false,
        }
    }

    /// The rows of the level; the cover grid has none. `over` is the layer on
    /// a game, which starts no copy that would die with it.
    pub fn rows(
        &self,
        library: &Library,
        activity: &Activity,
        runners: &[RunnerId],
        over: bool,
    ) -> Vec<Row> {
        match &self.level {
            Level::Main => {
                let mut rows = vec![Row::Primary];
                if self.offers_script(activity) {
                    rows.push(Row::WithScript);
                }
                if activity.live_of(&self.program).is_some() {
                    rows.push(Row::Close);
                }
                if !self.native {
                    rows.extend([Row::Environment, Row::Runner]);
                }
                rows.extend([Row::Cover, Row::Window, Row::Hide]);
                rows
            }
            Level::Runners => runners.iter().cloned().map(Row::Pick).collect(),
            Level::Environment => {
                let mut rows = vec![Row::Here];
                rows.extend(self.loose_row(library, activity, over));
                rows
            }
            // As the program page: leave it, or a copy of its own to lower.
            Level::Warning(_) => {
                let mut rows = vec![Row::Cancel];
                rows.extend(self.loose_row(library, activity, over));
                rows
            }
            Level::Cover(_) => Vec::new(),
        }
    }

    /// Whether the primary entry skips a before script that failed.
    fn offers_script(&self, activity: &Activity) -> bool {
        activity.live_of(&self.program).is_none() && before_script_failed(activity, &self.program)
    }

    /// "Hacer suelto", for a program of a shared environment with nothing
    /// running in it.
    fn loose_row(&self, library: &Library, activity: &Activity, over: bool) -> Option<Row> {
        let found = library.program(&self.program)?;
        let movable = !over && !found.entry.is_loose() && !environment_live(&found, activity);
        movable.then_some(Row::Loose)
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    /// [`new`](Panel::new) for a program of `library`.
    pub fn of(library: &Library, program: ProgramId) -> Panel {
        let native = library
            .program(&program)
            .is_some_and(|found| found.program.native);
        Panel {
            native,
            ..Panel::new(program)
        }
    }

    /// Goes to `level` with the focus on its `focus`-th entry.
    pub fn open(&mut self, level: Level, focus: usize) {
        self.level = level;
        self.focus = focus;
    }

    /// Back to the main list, on the row `row` came from.
    pub fn main_at(&mut self, row: &Row, activity: &Activity) {
        let live = activity.live_of(&self.program).is_some();
        let base = 1 + usize::from(live) + usize::from(self.offers_script(activity));
        let at = match row {
            Row::Environment => base,
            Row::Runner => base + 1,
            Row::Cover if self.native => base,
            Row::Cover => base + 2,
            _ => 0,
        };
        self.open(Level::Main, at);
    }

    /// One level back; false at the main list, where the panel closes.
    pub fn back(&mut self, activity: &Activity) -> bool {
        let from = match self.level {
            Level::Main => return false,
            Level::Environment => Row::Environment,
            Level::Runners | Level::Warning(_) => Row::Runner,
            Level::Cover(_) => Row::Cover,
        };
        self.main_at(&from, activity);
        true
    }

    /// The number of things the focus moves over.
    fn len(&self, rows: usize) -> usize {
        match &self.level {
            Level::Cover(search) => match &search.stage {
                Stage::Choices(grids) => grids.len(),
                _ => 0,
            },
            _ => rows,
        }
    }

    /// Moves the focus: rows up and down, the grid both ways.
    pub fn moved(&mut self, dx: isize, dy: isize, rows: usize) {
        let len = self.len(rows);
        let grid = matches!(self.level, Level::Cover(_));
        let step = if grid { dx + dy * COLUMNS as isize } else { dy };
        let next = self.focus.saturating_add_signed(step);
        if next < len {
            self.focus = next;
        }
    }

    pub fn focus_on(&mut self, index: usize) {
        self.focus = index;
    }

    /// What the focused entry asks. A row that only opens a level opens it.
    pub fn accept(
        &mut self,
        library: &Library,
        activity: &Activity,
        runners: &[RunnerId],
        over: bool,
    ) -> Option<ConsoleAction> {
        let id = self.program.clone();
        if let Level::Cover(search) = &mut self.level {
            return match &search.stage {
                Stage::Choices(grids) => {
                    let grid = grids.get(self.focus)?.clone();
                    search.chosen = Some(self.focus);
                    Some(ConsoleAction::UseCover(id, grid))
                }
                Stage::Offline => Some(ConsoleAction::SearchCover(id)),
                _ => None,
            };
        }
        let row = self
            .rows(library, activity, runners, over)
            .into_iter()
            .nth(self.focus)?;
        match row {
            Row::Primary => Some(primary_action(activity, &id)),
            Row::WithScript => Some(ConsoleAction::Play(id)),
            Row::Close => Some(ConsoleAction::CloseGame(id)),
            Row::Environment => {
                self.open(Level::Environment, 0);
                None
            }
            Row::Runner => {
                let current = library
                    .program(&id)
                    .map(|found| found.effective().runner)
                    .and_then(|runner| runners.iter().position(|r| *r == runner));
                self.open(Level::Runners, current.unwrap_or(0));
                None
            }
            Row::Cover => Some(ConsoleAction::SearchCover(id)),
            Row::Window => Some(ConsoleAction::Window(id)),
            Row::Hide => {
                let found = library.program(&id)?;
                let hidden = found.program.hidden_in.contains(&ListSection::Console);
                Some(ConsoleAction::SetHidden(id, !hidden))
            }
            Row::Pick(runner) => {
                self.main_at(&Row::Runner, activity);
                Some(ConsoleAction::ChooseRunner(id, runner))
            }
            Row::Here => {
                self.main_at(&Row::Environment, activity);
                None
            }
            Row::Loose => {
                // With the older runner when the copy is what the warning offers.
                let runner = match &self.level {
                    Level::Warning(warning) => Some(warning.runner.clone()),
                    _ => None,
                };
                self.main_at(&Row::Environment, activity);
                Some(ConsoleAction::MakeLoose(id, runner))
            }
            Row::Cancel => {
                self.main_at(&Row::Runner, activity);
                None
            }
        }
    }
}

/// The key of the panel's `index`-th row or thumbnail.
pub fn row_key(index: usize) -> Key {
    Key::indexed("console-panel-row", index as u64)
}
