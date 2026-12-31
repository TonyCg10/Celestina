//! The menu and the window between frames: the model's text into the fields,
//! what is typed back into the model, and the two measures the layout needs.

use std::{collections::HashMap, sync::Arc};

use celestina_app::{controls::ImageHandle, AppCx, Key, Rect, TickCx};
use celestina_ui::{EditorId, FieldId, TextEditor};

use berilo_vault_io::{
    items::{Field, GenSpec},
    menu::{
        icons::{Icons, Picture},
        FormField, FormShown, MenuClick, MenuShown, Page, RowShown, Text,
    },
};

use super::{
    field_id, input_key, is_secret, k_vault_key, list, parts, State, LENGTH, NOTES, SEARCH,
};

/// The lengths the model takes: characters, or words of a phrase.
const CHARACTERS: std::ops::RangeInclusive<u8> = 8..=128;
const WORDS: std::ops::RangeInclusive<u8> = 3..=12;

/// Every input of the form: its field, what it holds and whether it is typed
/// masked.
fn inputs(form: &FormShown) -> impl Iterator<Item = (FormField, &str, bool)> {
    let fields = form.fields.iter().map(|f| {
        let secret = matches!(f.field, FormField::Field(x) if is_secret(x));
        (f.field, f.value.as_str(), secret)
    });
    let uris = form
        .uris
        .iter()
        .enumerate()
        .map(|(i, uri)| (FormField::Uri(i), uri.as_str(), false));
    let custom = form.custom.iter().enumerate().flat_map(|(i, c)| {
        [
            (FormField::CustomName(i), c.name.as_str(), false),
            (c.value.field, c.value.value.as_str(), c.hidden),
        ]
    });
    let folder = (FormField::Folder, form.folder.as_str(), false);
    fields.chain(uris).chain(custom).chain([folder])
}

/// The text each plain field of the screen holds.
fn texts(shown: &MenuShown) -> Vec<(FieldId, String)> {
    let length = |spec: GenSpec| (LENGTH, spec.len.to_string());
    match &shown.page {
        Page::List(list) => vec![(SEARCH, list.search.as_str().to_owned())],
        Page::Trash(trash) => vec![(SEARCH, trash.search.as_str().to_owned())],
        Page::Generator(gen) => vec![length(gen.spec)],
        Page::Form(form) => inputs(form)
            .filter(|(field, _, secret)| !secret && *field != FormField::Field(Field::Notes))
            .map(|(field, value, _)| (field_id(field), value.to_owned()))
            .chain([length(form.spec)])
            .collect(),
        _ => Vec::new(),
    }
}

/// The notes the editor holds; `None` too while they are masked, so that it
/// is emptied and what it then says is no edit.
fn notes(shown: &MenuShown) -> Option<&str> {
    let Page::Form(form) = &shown.page else {
        return None;
    };
    form.fields
        .iter()
        .find(|f| f.field == FormField::Field(Field::Notes) && !f.masked)
        .map(|f| f.value.as_str())
}

fn editor_holds(editor: &TextEditor, value: &str) -> bool {
    let want = value.split('\n').map(|line| line.trim_end_matches('\r'));
    editor.text_lines().eq(want)
}

/// The fields of one window, from a handler or from its tick.
pub trait Inputs {
    fn field_text(&self, id: FieldId) -> Option<&str>;
    fn set_field_text(&mut self, id: FieldId, text: &str) -> bool;
    fn editor(&self, id: EditorId) -> Option<&TextEditor>;
    fn editor_mut(&mut self, id: EditorId) -> Option<&mut TextEditor>;
    fn focused(&self) -> Option<Key>;
}

macro_rules! inputs_of {
    ($cx:ident) => {
        impl Inputs for $cx<'_> {
            fn field_text(&self, id: FieldId) -> Option<&str> {
                $cx::field_text(self, id)
            }
            fn set_field_text(&mut self, id: FieldId, text: &str) -> bool {
                $cx::set_field_text(self, id, text)
            }
            fn editor(&self, id: EditorId) -> Option<&TextEditor> {
                $cx::editor(self, id)
            }
            fn editor_mut(&mut self, id: EditorId) -> Option<&mut TextEditor> {
                $cx::editor_mut(self, id)
            }
            fn focused(&self) -> Option<Key> {
                $cx::focused(self)
            }
        }
    };
}
inputs_of!(AppCx);
inputs_of!(TickCx);

impl State {
    /// Writes into the fields what the model holds, when it differs. Never
    /// between an edit and the model taking it ([`State::typed`]): it would
    /// undo the edit. A field not laid out yet takes its text from the tick
    /// after it is.
    pub fn fill_fields(&self, cx: &mut impl Inputs) {
        // The notes leave the editor with their form.
        let held = cx.editor(NOTES).is_some_and(|e| !editor_holds(e, ""));
        if held && self.shown.as_ref().and_then(notes).is_none() {
            if let Some(editor) = cx.editor_mut(NOTES) {
                editor.set_text("");
            }
        }
        let Some(shown) = &self.shown else {
            return;
        };
        let typing = cx.focused();
        for (id, value) in texts(shown) {
            // A length half typed is not the model's yet.
            if id == LENGTH && typing == Some(Key::indexed("vm-input", LENGTH.0)) {
                continue;
            }
            if cx.field_text(id) != Some(value.as_str()) {
                cx.set_field_text(id, &value);
            }
        }
        if let Some(value) = notes(shown) {
            match cx.editor(NOTES).map(|editor| editor_holds(editor, value)) {
                Some(true) => {}
                Some(false) => {
                    if let Some(editor) = cx.editor_mut(NOTES) {
                        editor.set_text(value);
                    }
                }
                None => {}
            }
        }
    }

    /// What the field `id` now holds, for the model.
    pub fn typed(&self, id: FieldId, text: &str) -> Option<MenuClick> {
        let shown = self.shown.as_ref()?;
        if id == SEARCH {
            return Some(MenuClick::Search(Text::new(text)));
        }
        if id == LENGTH {
            let words = match &shown.page {
                Page::Generator(gen) => gen.spec.words,
                Page::Form(form) => form.spec.words,
                _ => return None,
            };
            let range = if words { WORDS } else { CHARACTERS };
            let length = text.trim().parse::<u8>().ok()?;
            return range
                .contains(&length)
                .then_some(MenuClick::GenLength(length));
        }
        let Page::Form(form) = &shown.page else {
            return None;
        };
        let found = inputs(form).find(|(field, ..)| field_id(*field) == id);
        found.map(|(field, ..)| MenuClick::Input(field, Text::new(text)))
    }

    /// What the masked field `key` now holds.
    pub fn secret_typed(&self, key: Key) -> Option<MenuClick> {
        let (field, input) = self.secrets.iter().find(|(_, input)| input.key() == key)?;
        Some(MenuClick::Input(*field, crate::secret_field::read(input)))
    }

    /// The masked field `key`, for the toolkit to type into.
    pub fn secret_mut(&mut self, key: Key) -> Option<&mut celestina_app::SecretInput> {
        self.secrets
            .iter_mut()
            .map(|(_, input)| input)
            .find(|input| input.key() == key)
    }

    /// The notes editor changed.
    pub fn notes_typed(&self, editor: &TextEditor) -> Option<MenuClick> {
        let value = notes(self.shown.as_ref()?)?;
        if editor_holds(editor, value) {
            return None;
        }
        let lines: Vec<&str> = editor.text_lines().collect();
        let text = zeroize::Zeroizing::new(lines.join("\n"));
        Some(MenuClick::Input(
            FormField::Field(Field::Notes),
            Text::new(&text),
        ))
    }

    /// Enter on a field of the form saves it.
    pub fn enter(&self, key: Key) -> Option<MenuClick> {
        let shown = self.shown.as_ref()?;
        let Page::Form(form) = &shown.page else {
            return None;
        };
        let on_field = inputs(form).any(|(field, ..)| input_key(field) == key);
        (shown.ask.is_none() && on_field).then_some(MenuClick::Save)
    }

    /// The icon hosts of the rows the last layout shows in the list's body.
    pub fn on_screen(&self, rect_of: impl Fn(Key) -> Option<Rect>) -> Vec<String> {
        let rows: Vec<&RowShown> = match self.shown.as_ref().map(|s| &s.page) {
            Some(Page::List(list)) => list::rows(list).map(|(_, row)| row).collect(),
            Some(Page::Trash(trash)) => trash.rows.iter().collect(),
            _ => return Vec::new(),
        };
        let Some(body) = rect_of(parts::k_body()) else {
            return Vec::new();
        };
        let mut hosts = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let Some(rect) = rect_of(Key::indexed("vm-row", i as u64)) else {
                continue;
            };
            // Rows go down the list: none after this one shows either.
            if rect.y >= body.y + body.h {
                break;
            }
            if rect.y + rect.h > body.y {
                hosts.extend(row.icon.clone());
            }
        }
        hosts
    }

    /// Uploads the icons the menu or the list shows through `upload` and gives back the
    /// handles to release: all of them once both close or the vault
    /// locks.
    pub fn upload(
        &mut self,
        icons: &Icons,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        let wanted: HashMap<&str, &Picture> = if self.shown.is_some() || self.listed {
            icons.ready().collect()
        } else {
            HashMap::new()
        };
        let mut released = Vec::new();
        self.icons.retain(|host, (image, picture)| {
            let keep = wanted
                .get(host.as_str())
                .is_some_and(|now| Arc::ptr_eq(now, picture));
            if !keep {
                released.push(*image);
            }
            keep
        });
        for (host, picture) in wanted {
            if !self.icons.contains_key(host) {
                if let Some(image) = upload(&picture.0, picture.1) {
                    let kept = (image, Arc::clone(picture));
                    self.icons.insert(host.to_owned(), kept);
                }
            }
        }
        released
    }

    /// Fills the fields, reads the last layout and follows the focus.
    /// Returns whether the window should draw again.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) -> bool {
        self.fill_fields(cx);
        if self.shown.is_none() {
            self.key = None;
            return false;
        }
        let key = cx.rect_of(k_vault_key());
        let body = cx.rect_of(parts::k_body()).map(|rect| rect.h);
        let mut changed = false;
        // A hidden key button keeps the last place.
        if key.is_some() && key != self.key {
            self.key = key;
            changed = true;
        }
        if body.is_some() && body != self.body {
            self.body = body;
            changed = true;
        }
        self.scroll.follow(parts::k_scroll(), cx);
        changed
    }
}
