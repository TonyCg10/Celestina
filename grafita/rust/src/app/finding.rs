//! What the find, replace and go-to-line cards ask of the window: opening and
//! closing them, their events and the searches that reach the active document.

use celestina_app::AppCx;
use celestina_ui::{FieldId, UiEvent};
use grafita_core::Query;

use super::{documents::Editors, Effect, Grafita};
use crate::{
    find::{self, Card, Search, Tally},
    tabs,
};

impl Grafita {
    fn editing(&self) -> Option<u32> {
        self.tabs
            .current()
            .filter(|tab| tab.document)
            .map(|tab| tab.id)
    }

    /// The matches of the tab's search and the selected one.
    pub(super) fn tally(&self, id: u32) -> Tally {
        let state = self.docs.get(&id).map(|doc| doc.state());
        Tally {
            matches: state.map_or(0, |state| state.search_matches),
            index: state.and_then(|state| state.search_index),
        }
    }

    /// The pattern to box in the tab's editor, while the find card is open.
    pub(super) fn marking(&self, id: u32) -> Option<(String, Query)> {
        (self.find.card == Card::Find && self.find.tab == Some(id) && !self.find.pattern.is_empty())
            .then(|| (self.find.pattern.clone(), self.find.query()))
    }

    fn focus_text(&self) -> Vec<Effect> {
        match self.editing() {
            Some(id) => vec![Effect::Focus(tabs::editor_key(id))],
            None => Vec::new(),
        }
    }

    /// Closes the card, forgets the search and gives the text the focus.
    fn close_card(&mut self) -> Vec<Effect> {
        self.find.card = Card::Closed;
        self.find.pattern.clear();
        self.find.line.clear();
        let mut effects = vec![Effect::Search(Search::Clear), Effect::Redraw];
        effects.extend(self.focus_text());
        effects
    }

    pub(super) fn toggle_find(&mut self) -> Vec<Effect> {
        if self.find.card == Card::Find {
            return self.close_card();
        }
        self.open_find(false)
    }

    /// Opens the find card, with the replace row when `replacing`. The text
    /// stays where it is: nothing is searched until something is typed.
    fn open_find(&mut self, replacing: bool) -> Vec<Effect> {
        self.find.card = Card::Find;
        self.find.replacing = replacing;
        self.find.pattern.clear();
        vec![Effect::Redraw, Effect::Focus(self.find_focus())]
    }

    fn find_focus(&self) -> celestina_ui::Key {
        if self.find.replacing {
            find::replacement_key()
        } else {
            find::pattern_key()
        }
    }

    /// Ctrl+H: the card opens with the replace row, or the row comes and goes.
    pub(super) fn show_replace(&mut self) -> Vec<Effect> {
        if self.editing().is_none() {
            return Vec::new();
        }
        if self.find.card == Card::Find {
            self.find.replacing = !self.find.replacing;
            return vec![Effect::Redraw, Effect::Focus(self.find_focus())];
        }
        self.open_find(true)
    }

    pub(super) fn toggle_line(&mut self) -> Vec<Effect> {
        if self.editing().is_none() {
            return Vec::new();
        }
        if self.find.card == Card::Line {
            return self.close_card();
        }
        let cleared = self.find.card == Card::Find;
        self.find.card = Card::Line;
        self.find.line.clear();
        self.find.pattern.clear();
        let mut effects = vec![Effect::Redraw, Effect::Focus(find::line_key())];
        if cleared {
            effects.insert(0, Effect::Search(Search::Clear));
        }
        effects
    }

    /// F3, Shift+F3 and Shift+Enter.
    pub(super) fn step(&mut self, what: Search) -> Vec<Effect> {
        if self.editing().is_none() {
            return Vec::new();
        }
        vec![Effect::Search(what), Effect::Redraw]
    }

    /// Shift+Enter in the text itself: a new line, as Enter would type.
    pub(super) fn new_line(&mut self, cx: &mut AppCx<'_>) -> Vec<Effect> {
        let Some(tab) = self.tabs.current().filter(|tab| tab.document) else {
            return Vec::new();
        };
        let (id, editor) = (tab.id, tab.editor);
        if cx.focused() != Some(tabs::editor_key(id)) {
            return Vec::new();
        }
        if let Some(text) = cx.editor_mut(editor) {
            text.insert("\n");
        }
        self.editor_changed(editor, cx)
    }

    /// The cards' own events: their fields, buttons and Escape. `None` for
    /// everything else.
    pub fn react_find_event(
        &mut self,
        ev: &UiEvent,
        texts: &dyn Fn(FieldId) -> Option<String>,
    ) -> Option<Vec<Effect>> {
        if self.find.card == Card::Closed {
            return None;
        }
        let text = |id| texts(id).unwrap_or_default();
        match ev {
            UiEvent::Escape => Some(self.close_card()),
            UiEvent::FieldChanged(id) if *id == find::PATTERN => {
                let pattern = text(find::PATTERN);
                self.find.pattern.clone_from(&pattern);
                Some(vec![Effect::Search(Search::Set(pattern)), Effect::Redraw])
            }
            UiEvent::FieldChanged(id) if *id == find::LINE => {
                self.find.line = text(find::LINE);
                Some(vec![Effect::Redraw])
            }
            UiEvent::Activate(key) if find::is_field(*key) => self.pressed_card(*key, &text),
            UiEvent::Click(key) | UiEvent::Activate(key) if !find::is_field(*key) => {
                self.pressed_card(*key, &text)
            }
            _ => None,
        }
    }

    fn pressed_card(
        &mut self,
        key: celestina_ui::Key,
        text: &dyn Fn(FieldId) -> String,
    ) -> Option<Vec<Effect>> {
        let again = |this: &Grafita| {
            vec![
                Effect::Search(Search::Set(this.find.pattern.clone())),
                Effect::Redraw,
            ]
        };
        if key == find::case_key() {
            self.find.case_sensitive = !self.find.case_sensitive;
            Some(again(self))
        } else if key == find::word_key() {
            self.find.whole_word = !self.find.whole_word;
            Some(again(self))
        } else if key == find::previous_key() {
            Some(vec![Effect::Search(Search::Previous), Effect::Redraw])
        } else if key == find::next_key() || key == find::pattern_key() {
            Some(vec![Effect::Search(Search::Next), Effect::Redraw])
        } else if key == find::toggle_replace_key() {
            self.find.replacing = !self.find.replacing;
            Some(vec![Effect::Redraw, Effect::Focus(self.find_focus())])
        } else if key == find::replace_one_key() || key == find::replacement_key() {
            let replacement = text(find::REPLACEMENT);
            Some(vec![
                Effect::Search(Search::Replace(replacement)),
                Effect::Redraw,
            ])
        } else if key == find::replace_all_key() {
            let replacement = text(find::REPLACEMENT);
            Some(vec![
                Effect::Search(Search::ReplaceAll(replacement)),
                Effect::Redraw,
            ])
        } else if key == find::go_key() || key == find::line_key() {
            let line = self.find.line.trim().parse::<usize>().ok()?;
            let mut effects = vec![Effect::Search(Search::GoToLine(line))];
            self.find.card = Card::Closed;
            self.find.line.clear();
            effects.push(Effect::Redraw);
            effects.extend(self.focus_text());
            Some(effects)
        } else {
            None
        }
    }

    /// Runs a card's request on the active document and boxes its matches.
    pub(super) fn search(&mut self, what: Search, editors: &mut dyn Editors) -> Vec<Effect> {
        let Some(id) = self.editing() else {
            return Vec::new();
        };
        let query = self.find.query();
        let pattern = self.find.pattern.clone();
        self.with_document(id, editors, |doc, editor| {
            let reactions = match what {
                Search::Set(pattern) => {
                    let found = doc.drive(|session| session.set_search(&pattern, query), editor);
                    find::mark(doc, editor, &pattern, query);
                    return found;
                }
                Search::Next => doc.drive(|session| session.find_next(), editor),
                Search::Previous => doc.drive(|session| session.find_previous(), editor),
                Search::Replace(with) => doc.replace_current(&with, &pattern, query, editor),
                Search::ReplaceAll(with) => doc.replace_all(&with, editor),
                Search::GoToLine(line) => {
                    return doc.drive(|session| session.go_to_line(line), editor);
                }
                Search::Clear => {
                    doc.quiet_search("", query);
                    find::mark(doc, editor, "", query);
                    return Vec::new();
                }
            };
            find::mark(doc, editor, &pattern, query);
            reactions
        })
    }

    /// When the active tab changed, the old one drops the search and the new
    /// one takes the card's pattern without selecting anything.
    pub(super) fn sync_find(&mut self, editors: &mut dyn Editors) {
        let current = self.editing();
        if self.find.tab == current {
            return;
        }
        let query = self.find.query();
        let old = self.find.tab;
        self.find.tab = current;
        if let Some(old) = old {
            self.with_document(old, editors, |doc, editor| {
                doc.quiet_search("", query);
                find::mark(doc, editor, "", query);
                Vec::new()
            });
        }
        if let Some((id, pattern)) = current
            .filter(|_| self.find.card == Card::Find)
            .map(|id| (id, self.find.pattern.clone()))
            .filter(|(_, pattern)| !pattern.is_empty())
        {
            self.with_document(id, editors, |doc, editor| {
                doc.quiet_search(&pattern, query);
                find::mark(doc, editor, &pattern, query);
                Vec::new()
            });
        }
    }
}
