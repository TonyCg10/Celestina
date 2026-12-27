//! The portal app chooser's request, rows, badges, selection, search and
//! updates, with no host: the service posts a [`ChooseRequest`], the window
//! drives a [`Chooser`].

use std::{collections::HashSet, path::PathBuf};

use crate::pick::Answered;

/// Most choices one call keeps; the rest are dropped.
pub const MAX_CHOICES: usize = 512;
/// Longest desktop-file id, in bytes.
pub const MAX_ID_BYTES: usize = 255;
/// Rows from which the search field appears.
pub const SEARCH_FROM: usize = 8;
/// Rows the list shows before it scrolls.
pub const VISIBLE_ROWS: usize = 7;
/// Longest name or line shown, in characters.
pub const NAME_CHARS: usize = 120;

/// The application the person chose, and the token to launch it with when the
/// window made a new one (else the service falls back to the incoming one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub activation_token: Option<String>,
}

/// The one answer of a chooser call: a choice, or `None` for response 1.
pub type ChooseAnswer = Answered<Option<Choice>>;

/// One `ChooseApplication` call, bounded and sanitised by the service.
#[derive(Debug)]
pub struct ChooseRequest {
    pub token: String,
    pub app_id: String,
    /// `wayland:<handle>` or another window system's word, as given.
    pub parent_window: String,
    /// Valid, unique ids (no `.desktop`), at most [`MAX_CHOICES`].
    pub choices: Vec<String>,
    pub last_choice: Option<String>,
    pub content_type: String,
    pub filename: Option<String>,
    pub uri: Option<String>,
    pub activation_token: Option<String>,
    pub answer: ChooseAnswer,
}

/// A desktop-file id the portal may name: `[A-Za-z0-9._-]`, 1..=255 bytes.
pub fn valid_id(id: &str) -> bool {
    (1..=MAX_ID_BYTES).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `choices` without invalid ids or repeats, the first [`MAX_CHOICES`] kept.
pub fn bounded(choices: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    choices
        .into_iter()
        .filter(|id| valid_id(id) && seen.insert(id.clone()))
        .take(MAX_CHOICES)
        .collect()
}

/// A character that would break the line or reorder what is shown (a bidi
/// mark or override can make `gpj.exe` read as `exe.jpg`).
fn unshown(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}' | '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        )
}

/// One line of a caller's text: control and bidi characters removed, at most
/// [`NAME_CHARS`] characters, the last an ellipsis when it was cut.
pub fn display_line(s: &str) -> String {
    let mut chars = s.chars().filter(|c| !unshown(*c));
    let mut line: String = chars.by_ref().take(NAME_CHARS).collect();
    if chars.next().is_some() {
        line.pop();
        line.push('…');
    }
    line
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Default,
    Last,
}

/// The label of a row: the default wins over the last choice.
pub fn badge(id: &str, default: Option<&str>, last: Option<&str>) -> Option<Badge> {
    if default == Some(id) {
        Some(Badge::Default)
    } else if last == Some(id) {
        Some(Badge::Last)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub badge: Option<Badge>,
}

/// What the first read of a request found beyond its rows.
#[derive(Debug, Default)]
pub struct Intro {
    /// The type's name from shared-mime-info.
    pub description: Option<String>,
    /// The name of the requesting app's launcher.
    pub requester: Option<String>,
    /// Malaquita is installed.
    pub store: bool,
}

/// What a worker read for the window of `token`: the rows (launchers that
/// exist and are listed), the icon files by row id, and, for the first read,
/// the [`Intro`]. `generation` orders the reads of one window.
#[derive(Debug)]
pub struct Loaded {
    pub token: String,
    pub generation: u64,
    pub rows: Vec<Row>,
    pub icons: Vec<(String, PathBuf)>,
    pub intro: Option<Intro>,
}

/// What an update changed, for the window to animate.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub entered: Vec<String>,
    pub left: Vec<String>,
}

/// The rows, the search and the selection (by id).
pub struct Chooser {
    rows: Vec<Row>,
    last_choice: Option<String>,
    query: String,
    visible: Vec<usize>,
    selected: Option<String>,
    /// The selection before a search began, restored when it is cleared.
    before_search: Option<String>,
}

impl Chooser {
    pub fn new(rows: Vec<Row>, last_choice: Option<&str>) -> Chooser {
        let mut chooser = Chooser {
            rows,
            last_choice: last_choice.map(str::to_owned),
            query: String::new(),
            visible: Vec::new(),
            selected: None,
            before_search: None,
        };
        chooser.refilter();
        chooser.selected = chooser.fallback();
        chooser
    }

    /// Indices into the rows, in order, of those the query keeps.
    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn has_search(&self) -> bool {
        self.rows.len() >= SEARCH_FROM
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Moves by `delta` rows among the visible ones, stopping at the ends.
    pub fn move_selection(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let at = self
            .selected
            .as_deref()
            .and_then(|id| self.visible.iter().position(|&i| self.rows[i].id == id));
        let last = self.visible.len() - 1;
        let next = match at {
            Some(at) => at.saturating_add_signed(delta).min(last),
            None if delta < 0 => last,
            None => 0,
        };
        self.selected = Some(self.rows[self.visible[next]].id.clone());
    }

    /// Selects the visible row `id`; any other id changes nothing.
    pub fn select(&mut self, id: &str) {
        if self.is_visible(id) {
            self.selected = Some(id.to_owned());
        }
    }

    pub fn set_query(&mut self, q: &str) {
        if q == self.query {
            return;
        }
        let was_empty = self.query.is_empty();
        self.query = q.to_owned();
        self.refilter();
        if q.is_empty() {
            let back = self.before_search.take();
            self.selected = back
                .filter(|id| self.rows.iter().any(|row| row.id == *id))
                .or_else(|| self.selected.take())
                .or_else(|| self.fallback());
        } else {
            if was_empty {
                self.before_search = self.selected.take();
            }
            self.selected = self.visible.first().map(|&i| self.rows[i].id.clone());
        }
    }

    /// Replaces the rows; the selection follows its id, else falls to the last
    /// choice, else the first row.
    pub fn update(&mut self, rows: Vec<Row>) -> Update {
        let entered = rows
            .iter()
            .filter(|new| self.rows.iter().all(|old| old.id != new.id))
            .map(|row| row.id.clone())
            .collect();
        let left = self
            .rows
            .iter()
            .filter(|old| rows.iter().all(|new| new.id != old.id))
            .map(|row| row.id.clone())
            .collect();
        self.rows = rows;
        self.refilter();
        let kept = self.selected.take().filter(|id| self.is_visible(id));
        self.selected = kept.or_else(|| self.fallback());
        Update { entered, left }
    }

    fn is_visible(&self, id: &str) -> bool {
        self.visible.iter().any(|&i| self.rows[i].id == id)
    }

    fn refilter(&mut self) {
        let needle = self.query.to_lowercase();
        self.visible = (0..self.rows.len())
            .filter(|&i| needle.is_empty() || self.rows[i].name.to_lowercase().contains(&needle))
            .collect();
    }

    /// The last choice when visible, else the first visible row.
    fn fallback(&self) -> Option<String> {
        let last = self.last_choice.as_deref().and_then(|id| {
            self.visible
                .iter()
                .map(|&i| &self.rows[i])
                .find(|row| row.id == id)
        });
        last.or_else(|| self.visible.first().map(|&i| &self.rows[i]))
            .map(|row| row.id.clone())
    }
}

pub mod load;
pub mod set;
pub mod window;

pub use set::{Ask, Choosers, Fx};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
