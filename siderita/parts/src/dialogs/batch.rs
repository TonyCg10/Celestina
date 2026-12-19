//! The batch rename dialog: find and replace, or a numbering pattern, with a
//! live preview of the new names (changes in accent, clashes in danger).

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{text_field, ButtonKind},
    scroll_area, FieldId, Key, ScrollState, TickCx, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, View};

use super::{
    buttons, cancel_button, cancel_key, column, confirm_button, confirm_key, heading, paragraph,
    text_style, Answer, Confirmed, FIELD_FIND, FIELD_PATTERN, FIELD_REPLACE, FIELD_START,
};
use crate::copy;

/// The preview's scroll area.
pub fn preview_key() -> Key {
    Key::named("sid-batch-scroll")
}

/// The preview's height before it scrolls; a token candidate.
const PREVIEW_HEIGHT: f32 = 160.0;

pub fn pattern_key() -> Key {
    Key::named("sid-batch-pattern")
}

pub fn find_key() -> Key {
    Key::named("sid-batch-find")
}

pub fn replace_key() -> Key {
    Key::named("sid-batch-replace")
}

pub fn start_key() -> Key {
    Key::named("sid-batch-start")
}

/// What a preview row says about its new name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Unchanged,
    Changed,
    Clash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub old: String,
    pub new: String,
    pub mark: Mark,
}

#[derive(Debug)]
pub struct BatchDialog {
    sources: Vec<PathBuf>,
    /// File names of the folder, the batch's included.
    existing: Vec<OsString>,
    find: String,
    replace: String,
    pattern: String,
    start: String,
    scroll: ScrollState,
}

impl BatchDialog {
    pub fn new(sources: Vec<PathBuf>, existing: Vec<OsString>) -> BatchDialog {
        BatchDialog {
            sources,
            existing,
            find: String::new(),
            replace: String::new(),
            pattern: String::new(),
            start: "1".to_owned(),
            scroll: ScrollState::new(),
        }
    }

    /// A wheel notch over the preview.
    pub fn wheel(&mut self, dy: f32) -> bool {
        self.scroll.wheel(dy)
    }

    pub fn follow(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(preview_key(), cx);
    }

    pub fn set_find(&mut self, text: &str) {
        self.find = text.to_owned();
    }

    pub fn set_replace(&mut self, text: &str) {
        self.replace = text.to_owned();
    }

    pub fn set_pattern(&mut self, text: &str) {
        self.pattern = text.to_owned();
    }

    pub fn set_start(&mut self, text: &str) {
        self.start = text.to_owned();
    }

    /// The new name of the `index`th entry named `old`, before clashes.
    fn renamed(&self, old: &str, index: usize) -> String {
        if !self.pattern.is_empty() {
            let first: u64 = self.start.trim().parse().unwrap_or(1);
            let number = first.saturating_add(index as u64);
            let stem = numbered(&self.pattern, number);
            return match Path::new(old).extension().and_then(|e| e.to_str()) {
                Some(ext) => format!("{stem}.{ext}"),
                None => stem,
            };
        }
        if !self.find.is_empty() {
            return old.replace(&self.find, &self.replace);
        }
        old.to_owned()
    }

    /// One row per entry, in the order of the batch.
    pub fn preview(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = self
            .sources
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let file = path.file_name().unwrap_or(path.as_os_str());
                let old = file.to_string_lossy().into_owned();
                // A name that is not text is shown and left alone: replacing
                // inside its lossy form would write a different name.
                let new = match file.to_str() {
                    Some(text) => self.renamed(text, index),
                    None => old.clone(),
                };
                let mark = if new == old {
                    Mark::Unchanged
                } else {
                    Mark::Changed
                };
                Row {
                    path: path.clone(),
                    old,
                    new,
                    mark,
                }
            })
            .collect();
        let taken: HashSet<&[u8]> = self.existing.iter().map(|n| n.as_encoded_bytes()).collect();
        let own: HashSet<&[u8]> = self
            .sources
            .iter()
            .filter_map(|p| p.file_name())
            .map(|n| n.as_encoded_bytes())
            .collect();
        let news: Vec<String> = rows.iter().map(|r| r.new.clone()).collect();
        for (i, row) in rows.iter_mut().enumerate() {
            if row.mark == Mark::Unchanged {
                continue;
            }
            let repeated = news
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && *other == row.new);
            let used = taken.contains(row.new.as_bytes()) && !own.contains(row.new.as_bytes());
            let used_by_batch = own.contains(row.new.as_bytes());
            if row.new.is_empty()
                || row.new.contains('/')
                || row.new == "."
                || row.new == ".."
                || repeated
                || used
                || used_by_batch
            {
                row.mark = Mark::Clash;
            }
        }
        rows
    }

    pub fn has_clash(&self) -> bool {
        self.preview().iter().any(|r| r.mark == Mark::Clash)
    }

    /// The rename button is on: no clash and at least one name changes.
    pub fn can_rename(&self) -> bool {
        let rows = self.preview();
        rows.iter().all(|r| r.mark != Mark::Clash) && rows.iter().any(|r| r.mark == Mark::Changed)
    }

    pub fn press(&mut self, key: Key) -> Answer {
        if key == cancel_key() {
            return Answer::Close;
        }
        if key != confirm_key() || !self.can_rename() {
            return Answer::Stay;
        }
        Answer::Confirm(Confirmed::BatchRename(
            self.preview()
                .into_iter()
                .filter(|r| r.mark == Mark::Changed)
                .map(|r| (r.path, OsString::from(r.new)))
                .collect(),
        ))
    }

    pub fn typed(&mut self, id: FieldId, text: &str) {
        match id {
            FIELD_FIND => self.set_find(text),
            FIELD_REPLACE => self.set_replace(text),
            FIELD_PATTERN => self.set_pattern(text),
            FIELD_START => self.set_start(text),
            _ => {}
        }
    }

    /// Only the start number has a value to begin with.
    pub fn fill(&self) -> Vec<(FieldId, String)> {
        vec![(FIELD_START, self.start.clone())]
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let rows = self.preview();
        let clash = rows.iter().any(|r| r.mark == Mark::Clash);
        let field = |key, id, text: &str| text_field(key, id, text, None, true, cx).grow();
        let pair = |name: &'static str, a: View, b: View| {
            view::row(Key::named(name))
                .gap(spacing::SM)
                .children([a, b])
        };
        let help = if clash {
            copy::BATCH_CLASH
        } else {
            copy::BATCH_HELP
        };
        let help_role = if clash { Role::DangerInk } else { Role::TextLo };
        let size = cx.theme.type_scale.row_secondary;
        let list = rows.iter().enumerate().map(|(i, row)| {
            let tone = match row.mark {
                Mark::Unchanged => Role::TextLo,
                Mark::Changed => Role::Accent,
                Mark::Clash => Role::DangerInk,
            };
            let mut line = view::row(Key::indexed("sid-batch-row", i as u64)).gap(spacing::SM);
            line.style.align_items = taffy::AlignItems::CENTER;
            line.children([
                view::text(
                    Key::indexed("sid-batch-old", i as u64),
                    &row.old,
                    text_style(cx, size, Weight::Regular, Role::TextLo),
                )
                .grow(),
                view::icon(
                    Key::indexed("sid-batch-arrow", i as u64),
                    "arrow-right",
                    16.0,
                )
                .tint(Role::TextLo),
                view::text(
                    Key::indexed("sid-batch-new", i as u64),
                    &row.new,
                    text_style(cx, size, Weight::Regular, tone),
                )
                .grow(),
            ])
        });
        let mut previews = view::col(Key::named("sid-batch-preview")).gap(2.0);
        previews = previews.children(list);
        let previews = scroll_area(preview_key(), &self.scroll, PREVIEW_HEIGHT, previews);
        let footer = buttons(
            "sid-batch-buttons",
            vec![
                cancel_button(cx, copy::DIALOG_CANCEL),
                confirm_button(cx, copy::BATCH_RENAME, ButtonKind::Main, self.can_rename()),
            ],
        );
        column(
            "sid-batch",
            vec![
                heading(
                    cx,
                    "sid-batch-title",
                    &copy::batch_title(self.sources.len()),
                ),
                pair(
                    "sid-batch-top",
                    field(find_key(), FIELD_FIND, copy::BATCH_FIND),
                    field(replace_key(), FIELD_REPLACE, copy::BATCH_REPLACE),
                ),
                pair(
                    "sid-batch-bottom",
                    field(pattern_key(), FIELD_PATTERN, copy::BATCH_PATTERN),
                    field(start_key(), FIELD_START, copy::BATCH_START),
                ),
                paragraph(cx, "sid-batch-help", help, help_role),
                previews,
                footer,
            ],
        )
    }
}

/// `pattern` with each run of `#` replaced by `number` padded to the run's
/// length.
fn numbered(pattern: &str, number: u64) -> String {
    let mut out = String::new();
    let mut run = 0usize;
    for c in pattern.chars() {
        if c == '#' {
            run += 1;
            continue;
        }
        if run > 0 {
            out.push_str(&format!("{number:0run$}"));
            run = 0;
        }
        out.push(c);
    }
    if run > 0 {
        out.push_str(&format!("{number:0run$}"));
    }
    out
}
