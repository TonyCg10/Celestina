//! The window's side of each tab's document: which tabs have one, the
//! effects that reach a session, and what its answers change in the window.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::Arc,
};

use celestina_app::{AppCx, TickCx};
use celestina_ui::{EditorId, TextEditor};

use super::{Effect, Grafita, Message};
use crate::{
    document::{Document, Reaction},
    find,
    status::Text,
    tabs,
};

/// Where the tabs' editors live: the window's tree, or a test's map.
pub trait Editors {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor>;
}

impl Editors for AppCx<'_> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        self.editor_mut(id)
    }
}

impl Editors for TickCx<'_> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        self.editor_mut(id)
    }
}

impl Editors for HashMap<EditorId, TextEditor> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        Some(self.entry(id).or_default())
    }
}

fn editor_id(id: u32) -> EditorId {
    EditorId(u64::from(id))
}

impl Grafita {
    /// Runs the effects that reach a document and returns the rest, with
    /// whatever the documents asked for in turn.
    pub fn settle(&mut self, effects: Vec<Effect>, editors: &mut dyn Editors) -> Vec<Effect> {
        let mut out = self.sync_documents(editors);
        self.sync_find(editors);
        let mut queue = VecDeque::from(effects);
        while let Some(effect) = queue.pop_front() {
            let more = match effect {
                Effect::Save(id) => self.save(id, editors),
                Effect::SaveAs(id, path) => self.save_as(id, Some(path), editors),
                Effect::SaveCancelled(id) => self.save_as(id, None, editors),
                Effect::Undo => self.history(true, editors),
                Effect::Redo => self.history(false, editors),
                Effect::Search(what) => self.search(what, editors),
                other => {
                    out.push(other);
                    continue;
                }
            };
            queue.extend(more);
        }
        out.extend(self.sync_documents(editors));
        self.sync_find(editors);
        out
    }

    /// A message from a worker or another launch, as effects.
    pub fn react_message(&mut self, msg: Message, editors: &mut dyn Editors) -> Vec<Effect> {
        match msg {
            Message::Activate => vec![Effect::Raise],
            Message::Open(paths) => {
                if self.open(paths) {
                    vec![Effect::Redraw, Effect::Raise]
                } else {
                    vec![Effect::Raise]
                }
            }
            Message::Completion(id, completion) => {
                self.with_document(id, editors, |doc, editor| doc.receive(completion, editor))
            }
            Message::Grammars(grammars) => {
                self.grammars = Some(grammars);
                let ids: Vec<u32> = self.docs.keys().copied().collect();
                for id in ids {
                    self.recolour(id, editors);
                }
                vec![Effect::Redraw]
            }
            Message::Recents(recents) => {
                self.set_recents(recents);
                vec![Effect::Redraw]
            }
        }
    }

    /// The editor `id` changed: its edits go to the core, the caret to the
    /// status line, the brackets beside it are boxed.
    pub fn editor_changed(&mut self, id: EditorId, editors: &mut dyn Editors) -> Vec<Effect> {
        let Some(tab) = self
            .tabs
            .list()
            .iter()
            .find(|tab| tab.editor == id)
            .map(|tab| tab.id)
        else {
            return Vec::new();
        };
        let marking = self.marking(tab);
        let mut effects = self.with_document(tab, editors, |doc, editor| {
            let changes = editor.take_changes();
            let reactions = doc.edited(&changes, editor);
            doc.colouring.brackets(editor);
            // A caret move leaves the matches where they are.
            if let (Some((pattern, query)), false) = (&marking, changes.is_empty()) {
                find::mark(doc, editor, pattern, *query);
            }
            reactions
        });
        if self.tabs.current().is_some_and(|current| current.id == tab) {
            if let Some(editor) = editors.editor(id) {
                let (line, byte) = editor.cursor();
                self.status.set_caret(line, editor.line(line), byte);
            }
        }
        effects.push(Effect::Redraw);
        effects
    }

    /// Parses the active tab for one budget and colours what is on screen;
    /// `true` while lines still wait for their colours.
    pub fn colour_tick(&mut self, editors: &mut dyn Editors) -> bool {
        let Some(id) = self
            .tabs
            .current()
            .filter(|tab| tab.document)
            .map(|tab| tab.id)
        else {
            return false;
        };
        let Some(doc) = self.docs.get_mut(&id) else {
            return false;
        };
        on_editor(doc, id, editors, |doc, editor| doc.colouring.tick(editor))
    }

    /// Gives every document tab a document (opening its file, or a new
    /// one) and lets go of the documents whose tabs are gone.
    fn sync_documents(&mut self, editors: &mut dyn Editors) -> Vec<Effect> {
        let wanted: Vec<(u32, Option<PathBuf>)> = self
            .tabs
            .list()
            .iter()
            .filter(|tab| tab.document && !self.docs.contains_key(&tab.id))
            .map(|tab| (tab.id, tab.path.clone()))
            .collect();
        let live: Vec<u32> = self
            .tabs
            .list()
            .iter()
            .filter(|tab| tab.document)
            .map(|tab| tab.id)
            .collect();
        self.docs.retain(|id, _| live.contains(id));
        let mut effects = Vec::new();
        for (id, path) in wanted {
            let post = Arc::clone(&self.post);
            let doc = Document::with_recent(
                Arc::new(move |completion| post(Message::Completion(id, completion))),
                self.recent_store.clone(),
            );
            self.docs.insert(id, doc);
            effects.extend(self.with_document(id, editors, |doc, editor| match &path {
                Some(path) => doc.open(path, editor),
                None => doc.new_document(editor),
            }));
        }
        effects
    }

    /// Saves the tab `id` to its file; a tab with none asks for one.
    fn save(&mut self, id: u32, editors: &mut dyn Editors) -> Vec<Effect> {
        if !self.docs.contains_key(&id) {
            return Vec::new();
        }
        match self.tabs.get_mut(id) {
            Some(tab) if tab.saving => return Vec::new(),
            Some(tab) => tab.saving = true,
            None => return Vec::new(),
        }
        self.with_document(id, editors, |doc, editor| doc.save(editor))
    }

    fn save_as(
        &mut self,
        id: u32,
        path: Option<PathBuf>,
        editors: &mut dyn Editors,
    ) -> Vec<Effect> {
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.saving = path.is_some();
        }
        self.with_document(id, editors, |doc, editor| {
            doc.save_as(path.as_deref(), editor)
        })
    }

    fn history(&mut self, undo: bool, editors: &mut dyn Editors) -> Vec<Effect> {
        let Some(id) = self
            .tabs
            .current()
            .filter(|tab| tab.document)
            .map(|tab| tab.id)
        else {
            return Vec::new();
        };
        let marking = self.marking(id);
        self.with_document(id, editors, |doc, editor| {
            let reactions = if undo {
                doc.undo(editor)
            } else {
                doc.redo(editor)
            };
            doc.colouring.brackets(editor);
            if let Some((pattern, query)) = &marking {
                find::mark(doc, editor, pattern, *query);
            }
            reactions
        })
    }

    /// Runs `call` on the tab's document and its editor, then mirrors the
    /// answer into the window. Before the tree has the tab's editor (the
    /// frame after the tab appeared) the document keeps a staged one that
    /// the tree's takes over later.
    pub(super) fn with_document(
        &mut self,
        id: u32,
        editors: &mut dyn Editors,
        call: impl FnOnce(&mut Document, &mut TextEditor) -> Vec<Reaction>,
    ) -> Vec<Effect> {
        let Some(doc) = self.docs.get_mut(&id) else {
            return Vec::new();
        };
        let reactions = on_editor(doc, id, editors, call);
        self.answered(id, reactions, editors)
    }

    /// What a document's answer changes in its tab and the window.
    fn answered(
        &mut self,
        id: u32,
        reactions: Vec<Reaction>,
        editors: &mut dyn Editors,
    ) -> Vec<Effect> {
        let mut effects = vec![Effect::Redraw];
        let mut asked_destination = false;
        for reaction in reactions {
            match reaction {
                Reaction::Replaced => {
                    self.refusal = None;
                    self.recolour(id, editors);
                    if self.tabs.current().is_some_and(|tab| tab.id == id) {
                        effects.push(Effect::Focus(tabs::editor_key(id)));
                    }
                }
                Reaction::Rewritten => self.recolour(id, editors),
                Reaction::DestinationNeeded => {
                    asked_destination = true;
                    if let Some(tab) = self.tabs.get(id) {
                        effects.push(Effect::ChooseSave {
                            tab: id,
                            name: tab.title(),
                            folder: tab
                                .path
                                .as_deref()
                                .and_then(|path| path.parent())
                                .map(PathBuf::from),
                        });
                    }
                }
                Reaction::Declined(message) => {
                    // The tab goes back to its new-tab page, which says why.
                    if let Some(tab) = self.tabs.get_mut(id) {
                        tab.document = false;
                        tab.path = None;
                    }
                    self.docs.remove(&id);
                    self.refusal = Some(message);
                    return effects;
                }
                Reaction::Closed => {}
            }
        }
        let Some(doc) = self.docs.get(&id) else {
            return effects;
        };
        let state = doc.state().clone();
        let error = doc.error_text();
        let info = doc.status_text();
        let container = doc.container_label();
        let Some(tab) = self.tabs.get_mut(id) else {
            return effects;
        };
        tab.dirty = state.dirty;
        if state.active && !state.path.as_os_str().is_empty() {
            let opened = tab.path.as_ref() != Some(&state.path);
            tab.path = Some(state.path.clone());
            if opened {
                self.recents.retain(|path| path != &state.path);
                self.recents.insert(0, state.path.clone());
            }
        }
        let Some(tab) = self.tabs.get_mut(id) else {
            return effects;
        };
        if asked_destination {
            tab.saving = false;
        } else if tab.saving && !state.busy {
            let saved = state.failure.is_none() && !state.dirty;
            effects.extend(self.finish_save(id, saved));
        }
        if self.tabs.current().is_some_and(|tab| tab.id == id) {
            self.status.text = if state.busy {
                Text::Busy
            } else if let Some(error) = error {
                Text::Error(error)
            } else if let Some(info) = info {
                Text::Info(info.to_owned())
            } else {
                Text::Idle
            };
            self.status.container = container.map(str::to_owned);
        }
        effects
    }

    /// Picks the tab's grammar again (its name or first line may differ).
    fn recolour(&mut self, id: u32, editors: &mut dyn Editors) {
        let Some(grammars) = self.grammars.clone() else {
            return;
        };
        let Some(doc) = self.docs.get_mut(&id) else {
            return;
        };
        let name = doc.syntax_file_name();
        let on = on_editor(doc, id, editors, |doc, editor| {
            doc.colouring.start(&grammars, &name, editor)
        });
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.code = on;
        }
    }
}

/// Runs `call` with the tab's editor: the tree's (taking over a staged one),
/// or, before the tree has made it, the document's staged one.
fn on_editor<R>(
    doc: &mut Document,
    id: u32,
    editors: &mut dyn Editors,
    call: impl FnOnce(&mut Document, &mut TextEditor) -> R,
) -> R {
    match editors.editor(editor_id(id)) {
        Some(editor) => {
            if let Some(staged) = doc.staged.take() {
                *editor = staged;
            }
            call(doc, editor)
        }
        None => {
            let mut staged = doc.staged.take().unwrap_or_default();
            let answer = call(doc, &mut staged);
            doc.staged = Some(staged);
            answer
        }
    }
}
