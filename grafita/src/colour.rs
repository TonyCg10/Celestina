//! Syntax colours for one tab: picks the grammar, keeps the incremental
//! parse in step with the editor's edits and hands visible lines their roles.

use std::{ops::Range, sync::Arc, time::Duration};

use celestina_paint::Role;
use celestina_syntax::{pair_at_caret, Colourer, Grammars, Lines, Role as Syntax};
use celestina_ui::{EditChange, Mark, MarkKind, TextEditor};

/// Parse time per frame; the rest waits for the next tick.
pub const BUDGET: Duration = Duration::from_millis(2);

/// The paint role a syntax role is drawn with (spec, "Colours").
pub const fn role(syntax: Syntax) -> Role {
    match syntax {
        Syntax::Keyword => Role::CodeKeyword,
        Syntax::Function => Role::GlyphAccentBlue,
        Syntax::Type => Role::GlyphAccentCyan,
        Syntax::BuiltIn => Role::GlyphAccentViolet,
        Syntax::Attribute => Role::GlyphAccentCoral,
        Syntax::String => Role::CodeString,
        Syntax::Escape => Role::GlyphAccentAmber,
        Syntax::Number => Role::CodeNumber,
        Syntax::Comment => Role::CodeComment,
        // The painter names the `textMuted` token `TextLo`.
        Syntax::Operator => Role::TextLo,
        Syntax::Warning => Role::Warning,
        Syntax::Error => Role::Danger,
    }
}

/// The editor's lines as the colourer reads them.
struct EditorLines<'a>(&'a TextEditor);

impl Lines for EditorLines<'_> {
    fn len(&self) -> usize {
        self.0.line_count()
    }

    fn line(&self, n: usize) -> &str {
        self.0.line(n)
    }
}

/// One tab's colourer; plain text until a grammar matches.
#[derive(Default)]
pub struct Colouring {
    colourer: Option<Colourer>,
}

impl Colouring {
    /// Picks the grammar by file name, then first line; `false` keeps it plain.
    pub fn start(
        &mut self,
        grammars: &Arc<Grammars>,
        file_name: &str,
        editor: &TextEditor,
    ) -> bool {
        let first = if editor.line_count() > 0 {
            editor.line(0)
        } else {
            ""
        };
        self.colourer = grammars
            .pick(file_name, first)
            .map(|id| Colourer::new(Arc::clone(grammars), id));
        self.colourer.is_some()
    }

    /// Moves the parse past `changes`, in the order the editor made them.
    pub fn edited(&mut self, changes: &[EditChange]) {
        let Some(colourer) = &mut self.colourer else {
            return;
        };
        for change in changes {
            let (first, removed, inserted) = match change {
                EditChange::Insert { at, text } => (at.0, 0, text.matches('\n').count()),
                EditChange::Delete { from, to } => (from.0, to.0 - from.0, 0),
            };
            colourer.edit(first, removed, inserted);
        }
    }

    /// Parses for one budget and colours the visible lines, and a screen
    /// of lines above and below them; `true` while lines are still waiting,
    /// so the caller asks for another frame.
    ///
    /// The tick runs over the last layout: the screen around the visible
    /// lines covers what a wheel step brings in this frame, and a scroll the
    /// editor has not laid out yet (a jump, a long drag) asks for the frame
    /// that colours its rows.
    pub fn tick(&mut self, editor: &mut TextEditor) -> bool {
        let more = self.advance(editor, BUDGET);
        let visible = editor.visible_lines();
        let screen = visible.len();
        let lines =
            visible.start.saturating_sub(screen)..(visible.end + screen).min(editor.line_count());
        for n in lines {
            let spans = self.roles(n, editor.line(n));
            editor.set_colours(n, &spans);
        }
        // An editor never laid out (no rows) has nobody to clear its scroll.
        let laid_out = !editor.visible_rows().is_empty();
        more || (self.colourer.is_some() && laid_out && editor.scroll_pending())
    }

    /// Line `n`'s paint roles; empty while it is not parsed or plain.
    pub fn roles(&mut self, n: usize, text: &str) -> Vec<(Range<usize>, Role)> {
        let Some(colourer) = &mut self.colourer else {
            return Vec::new();
        };
        colourer
            .line(n, text)
            .unwrap_or_default()
            .iter()
            .map(|(range, syntax)| (range.clone(), role(*syntax)))
            .collect()
    }

    /// Parses up to `budget`; `true` while lines are still waiting.
    pub fn advance(&mut self, editor: &TextEditor, budget: Duration) -> bool {
        self.colourer
            .as_mut()
            .is_some_and(|colourer| colourer.advance(&EditorLines(editor), budget))
    }

    /// Boxes the bracket beside the caret and its partner, keeping the
    /// editor's other marks.
    pub fn brackets(&mut self, editor: &mut TextEditor) {
        let mut marks: Vec<Mark> = editor
            .marks()
            .iter()
            .filter(|mark| mark.kind != MarkKind::Bracket)
            .cloned()
            .collect();
        if let Some(colourer) = &mut self.colourer {
            let caret = editor.cursor();
            let lines = EditorLines(editor);
            let pair = pair_at_caret(&lines, caret, |n| {
                colourer
                    .line(n, lines.line(n))
                    .map(<[_]>::to_vec)
                    .unwrap_or_default()
            });
            if let Some(pair) = pair {
                for (line, col) in [pair.bracket, pair.partner] {
                    let width = lines.line(line)[col..]
                        .chars()
                        .next()
                        .map_or(1, char::len_utf8);
                    marks.push(Mark {
                        line,
                        range: col..col + width,
                        kind: MarkKind::Bracket,
                    });
                }
            }
        }
        editor.set_marks(marks);
    }
}

#[cfg(test)]
mod tests;
