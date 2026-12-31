//! The create and edit form: its buffers, what changed, and the save request (only the changed keys, on standard input).

use std::time::Instant;

use serde::ser::{Serialize, SerializeMap, Serializer};

use super::{
    super::items::{Field, ItemKind, SaveBody},
    detail::{fields_of, is_secret},
    fresh, ItemJob, Menu, MenuClick, Out, Place, Text, Want, REVEAL_FOR,
};

/// One input of the form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormField {
    /// `Name`, `Notes` or a value of the type.
    Field(Field),
    Uri(usize),
    CustomName(usize),
    CustomValue(usize),
    Folder,
}

#[derive(Clone)]
struct Custom {
    /// The index in the item's fields; `None`: new.
    from: Option<u32>,
    name: Text,
    hidden: bool,
    /// `None`: never read, and sent only if typed over.
    value: Option<Text>,
    was_name: Text,
    was_hidden: bool,
    was_value: Option<Text>,
}

impl Custom {
    fn changed(&self) -> bool {
        self.from.is_none()
            || self.name != self.was_name
            || self.hidden != self.was_hidden
            || self.value != self.was_value
    }
}

pub(super) struct Form {
    /// `None`: a new item.
    pub id: Option<String>,
    kind: ItemKind,
    revision: Option<String>,
    /// Each value and what it was.
    values: Vec<(Field, Text, Text)>,
    uris: Vec<Text>,
    was_uris: Vec<Text>,
    custom: Vec<Custom>,
    was_custom: usize,
    folder: Text,
    was_folder: Text,
    favorite: bool,
    was_favorite: bool,
    /// The values still to read, the next one last.
    queue: Vec<Field>,
    reading: bool,
    shown: Vec<(FormField, Instant)>,
    pub saving: bool,
    /// The title and the line of a failed save.
    error: Option<(&'static str, &'static str)>,
    /// A creation timed out: the item may be on the server.
    unconfirmed: bool,
}

/// The fields of the form: the name, then the type's values.
fn inputs(kind: ItemKind) -> impl Iterator<Item = Field> {
    std::iter::once(Field::Name).chain(fields_of(kind).iter().copied())
}

impl Form {
    fn new(id: Option<String>, kind: ItemKind) -> Self {
        Self {
            id,
            kind,
            revision: None,
            values: Vec::new(),
            uris: Vec::new(),
            was_uris: Vec::new(),
            custom: Vec::new(),
            was_custom: 0,
            folder: Text::default(),
            was_folder: Text::default(),
            favorite: false,
            was_favorite: false,
            queue: Vec::new(),
            reading: false,
            shown: Vec::new(),
            saving: false,
            error: None,
            unconfirmed: false,
        }
    }

    pub fn loading(&self) -> bool {
        self.reading || !self.queue.is_empty()
    }

    fn value(&self, field: Field) -> &str {
        let found = self.values.iter().find(|(f, ..)| *f == field);
        found.map_or("", |(_, v, _)| v.as_str())
    }

    fn set(&mut self, field: Field, value: Text) {
        match self.values.iter_mut().find(|(f, ..)| *f == field) {
            Some((_, v, _)) => *v = value,
            None => self.values.push((field, value, Text::default())),
        }
    }

    /// A value read from the item: what a change is measured from.
    fn start_with(&mut self, field: Field, value: Text) {
        self.values.push((field, value.clone(), value));
    }

    pub fn name(&self) -> Text {
        Text::new(self.value(Field::Name))
    }

    fn uris_changed(&self) -> bool {
        let typed = |uris: &[Text]| {
            uris.iter()
                .filter(|u| !u.is_empty())
                .cloned()
                .collect::<Vec<_>>()
        };
        typed(&self.uris) != typed(&self.was_uris)
    }

    fn custom_changed(&self) -> bool {
        self.custom.len() != self.was_custom || self.custom.iter().any(Custom::changed)
    }

    pub fn dirty(&self) -> bool {
        self.values.iter().any(|(_, now, was)| now != was)
            || self.uris_changed()
            || self.custom_changed()
            || self.folder != self.was_folder
            || self.favorite != self.was_favorite
    }

    pub fn hide_all(&mut self) {
        self.shown.clear();
    }

    pub fn expire(&mut self, now: Instant) {
        self.shown.retain(|(_, at)| fresh(*at, now));
    }

    pub fn first_shown(&self) -> Option<Instant> {
        self.shown.iter().map(|(_, at)| *at).min()
    }

    fn masked(&self, field: FormField, sharing: bool, now: Instant) -> bool {
        let secret = match field {
            // In clear to be edited, but for a shared screen.
            FormField::Field(Field::Notes) => return sharing,
            FormField::Field(f) => is_secret(f),
            FormField::CustomValue(n) => self.custom.get(n).is_some_and(|c| c.hidden),
            _ => false,
        };
        secret
            && !self
                .shown
                .iter()
                .any(|(f, at)| *f == field && fresh(*at, now))
    }

    fn body(&self) -> Option<SaveBody> {
        #[derive(serde::Serialize)]
        struct Request<'a> {
            id: Option<&'a str>,
            #[serde(rename = "type")]
            kind: ItemKind,
            revision: Option<&'a str>,
            changes: Changes<'a>,
        }
        let request = Request {
            id: self.id.as_deref(),
            kind: self.kind,
            revision: self.revision.as_deref(),
            changes: Changes(self),
        };
        // Written straight into the buffer: no copy of a secret is left.
        let mut body = SaveBody::new();
        serde_json::to_writer(&mut body, &request).ok()?;
        Some(body)
    }
}

/// The save request of a new login, by the same serialiser as the form's.
/// `None` when it does not fit.
pub(crate) fn new_login(name: &str, user: &Text, password: &str, uri: &str) -> Option<SaveBody> {
    let mut form = Form::new(None, ItemKind::Login);
    form.set(Field::Name, Text::new(name));
    form.set(Field::Username, user.clone());
    form.set(Field::Password, Text::new(password));
    form.uris.push(Text::new(uri));
    form.body()
}

struct Changes<'a>(&'a Form);

/// The values under `card` or `identity`.
struct Nested<'a>(&'a [(Field, Text, Text)]);

impl Serialize for Nested<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut map = s.serialize_map(None)?;
        for (field, now, _) in self.0.iter().filter(|v| nested(v)) {
            map.serialize_entry(&field.name(), now.as_str())?;
        }
        map.end()
    }
}

fn nested((field, now, was): &(Field, Text, Text)) -> bool {
    now != was && !matches!(field, Field::Name | Field::Notes)
}

struct CustomRow<'a>(&'a Custom);

impl Serialize for CustomRow<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let c = self.0;
        let new = c.from.is_none();
        let mut map = s.serialize_map(None)?;
        if let Some(from) = c.from {
            map.serialize_entry("from", &from)?;
        }
        if new || c.name != c.was_name {
            map.serialize_entry("name", c.name.as_str())?;
        }
        if new || c.value != c.was_value {
            map.serialize_entry("value", c.value.as_ref().map_or("", Text::as_str))?;
        }
        if new || c.hidden != c.was_hidden {
            map.serialize_entry("hidden", &c.hidden)?;
        }
        map.end()
    }
}

impl Serialize for Changes<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let form = self.0;
        let mut map = s.serialize_map(None)?;
        let login = form.kind == ItemKind::Login;
        for (field, now, was) in &form.values {
            let top = login || matches!(field, Field::Name | Field::Notes);
            if top && now != was {
                map.serialize_entry(&field.name(), now.as_str())?;
            }
        }
        let under = match form.kind {
            ItemKind::Card => Some("card"),
            ItemKind::Identity => Some("identity"),
            _ => None,
        };
        if let Some(key) = under.filter(|_| form.values.iter().any(nested)) {
            map.serialize_entry(key, &Nested(&form.values))?;
        }
        if form.uris_changed() {
            let uris: Vec<&str> = form
                .uris
                .iter()
                .filter(|u| !u.is_empty())
                .map(Text::as_str)
                .collect();
            map.serialize_entry("uris", &uris)?;
        }
        if form.custom_changed() {
            let rows: Vec<_> = form.custom.iter().map(CustomRow).collect();
            map.serialize_entry("custom", &rows)?;
        }
        if form.folder != form.was_folder {
            map.serialize_entry("folder", form.folder.as_str())?;
        }
        if form.favorite != form.was_favorite {
            map.serialize_entry("favorite", &form.favorite)?;
        }
        map.end()
    }
}

#[derive(Debug, PartialEq)]
pub struct FormFieldShown {
    pub field: FormField,
    /// What the input holds, masked or not.
    pub value: Text,
    /// Drawn as dots, with `"Mostrar"`.
    pub masked: bool,
}

#[derive(Debug, PartialEq)]
pub struct CustomShown {
    pub name: Text,
    pub value: FormFieldShown,
    pub hidden: bool,
}

#[derive(Debug, PartialEq)]
pub struct FormShown {
    /// `None`: `"Nuevo elemento"`, and the type may be chosen.
    pub id: Option<String>,
    pub kind: ItemKind,
    /// The name, then the type's values.
    pub fields: Vec<FormFieldShown>,
    /// Logins only.
    pub uris: Vec<Text>,
    pub custom: Vec<CustomShown>,
    pub folder: Text,
    pub folders: Vec<String>,
    pub favorite: bool,
    pub dirty: bool,
    pub loading: bool,
    pub saving: bool,
    /// Title and line of a failed save; `"Reintentar"` is `Save`.
    pub error: Option<(&'static str, &'static str)>,
    /// The failed save may have created the item: no `"Reintentar"`.
    pub unconfirmed: bool,
    pub can_take_from_page: bool,
}

impl Menu {
    pub(super) fn create(&mut self) -> Vec<Out> {
        if self.may_write() {
            let mut form = Form::new(None, ItemKind::Login);
            form.uris.push(Text::default());
            self.go(Place::Form(Box::new(form)));
        }
        Vec::new()
    }

    /// The form of the item on show: its values are read one by one.
    pub(super) fn edit(&mut self) -> Vec<Out> {
        if !self.may_write() {
            return Vec::new();
        }
        let Place::Detail(detail) = &self.place else {
            return Vec::new();
        };
        let (Some(entry), Some(meta)) = (self.entry(&detail.id), &detail.meta) else {
            return Vec::new();
        };
        if entry.kind == ItemKind::SshKey {
            return Vec::new();
        }
        let mut form = Form::new(Some(entry.id.clone()), entry.kind);
        form.revision = Some(meta.revision.clone());
        form.start_with(Field::Name, Text::new(&entry.name));
        let login = entry.kind == ItemKind::Login;
        if login {
            form.start_with(
                Field::Username,
                Text::new(entry.user.as_deref().unwrap_or_default()),
            );
            form.uris = entry.uris.iter().map(|u| Text::new(u)).collect();
            form.was_uris = form.uris.clone();
            if form.uris.is_empty() {
                form.uris.push(Text::default());
            }
        }
        form.folder = Text::new(entry.folder.as_deref().unwrap_or_default());
        form.was_folder = form.folder.clone();
        form.favorite = entry.favorite;
        form.was_favorite = entry.favorite;
        form.custom = (0u32..)
            .zip(&meta.custom)
            .map(|(n, c)| Custom {
                from: Some(n),
                name: Text::new(&c.name),
                hidden: c.hidden,
                value: None,
                was_name: Text::new(&c.name),
                was_hidden: c.hidden,
                was_value: None,
            })
            .collect();
        form.was_custom = form.custom.len();
        form.queue = fields_of(entry.kind)
            .iter()
            .copied()
            .filter(|f| !(login && *f == Field::Username))
            // `item get totp` prints the current code, never the seed: the
            // form starts empty and sends what is typed over it.
            .filter(|f| *f != Field::Totp)
            .filter(|f| meta.fields.iter().any(|n| *n == f.name()))
            .chain((0u32..).zip(&meta.custom).map(|(n, _)| Field::Custom(n)))
            .collect();
        form.queue.reverse();
        self.go(Place::Form(Box::new(form)));
        self.next_load()
    }

    fn next_load(&mut self) -> Vec<Out> {
        let Place::Form(form) = &mut self.place else {
            return Vec::new();
        };
        let (Some(field), Some(id)) = (form.queue.pop(), form.id.clone()) else {
            form.reading = false;
            return Vec::new();
        };
        form.reading = true;
        vec![self.ask_rbw(ItemJob::Get(id, field), Want::Load(field))]
    }

    pub(super) fn loaded(&mut self, field: Field, value: Option<Text>) -> Vec<Out> {
        if let (Place::Form(form), Some(value)) = (&mut self.place, value) {
            match field {
                Field::Custom(n) => {
                    if let Some(custom) = form.custom.get_mut(n as usize) {
                        custom.value = Some(value.clone());
                        custom.was_value = Some(value);
                    }
                }
                _ => form.start_with(field, value),
            }
        }
        self.next_load()
    }

    /// The clicks of the form; nothing while it loads or saves.
    pub(super) fn form_click(&mut self, click: MenuClick, now: Instant) -> Vec<Out> {
        let sharing = self.sharing;
        let page = self.target.as_ref().map(|t| Text::new(&t.frame_url));
        let Place::Form(form) = &mut self.place else {
            return Vec::new();
        };
        if form.loading() || form.saving {
            return Vec::new();
        }
        match click {
            MenuClick::Type(kind) if form.id.is_none() && kind != ItemKind::SshKey => {
                // What was typed for both types stays.
                form.values
                    .retain(|(f, ..)| inputs(kind).any(|have| have == *f));
                if kind == ItemKind::Login && form.uris.is_empty() {
                    form.uris.push(Text::default());
                } else if kind != ItemKind::Login {
                    form.uris.clear();
                }
                form.kind = kind;
            }
            // Not on show, so not typed: the emptied editor's own word.
            MenuClick::Input(FormField::Field(Field::Notes), _) if sharing => {}
            MenuClick::Input(field, text) => match field {
                FormField::Field(f) if inputs(form.kind).any(|have| have == f) => {
                    form.set(f, text);
                }
                FormField::Uri(at) => {
                    if let Some(uri) = form.uris.get_mut(at) {
                        *uri = text;
                    }
                }
                FormField::CustomName(at) => {
                    if let Some(custom) = form.custom.get_mut(at) {
                        custom.name = text;
                    }
                }
                FormField::CustomValue(at) => {
                    if let Some(custom) = form.custom.get_mut(at) {
                        custom.value = Some(text);
                    }
                }
                FormField::Folder => form.folder = text,
                FormField::Field(_) => {}
            },
            MenuClick::ToggleFavorite => form.favorite = !form.favorite,
            MenuClick::AddUri if form.kind == ItemKind::Login => {
                form.uris.push(Text::default());
            }
            MenuClick::RemoveUri(at) if at < form.uris.len() => {
                form.uris.remove(at);
            }
            MenuClick::TakeFromPage if form.kind == ItemKind::Login => {
                let origin = page
                    .and_then(|p| url::Url::parse(p.as_str()).ok())
                    .map(|u| u.origin().ascii_serialization());
                let origin = origin.filter(|o| o != "null").map(|o| Text::new(&o));
                if let Some(origin) = origin.filter(|o| !form.uris.contains(o)) {
                    match form.uris.iter_mut().find(|uri| uri.is_empty()) {
                        Some(empty) => *empty = origin,
                        None => form.uris.push(origin),
                    }
                }
            }
            MenuClick::AddCustom(hidden) => form.custom.push(Custom {
                from: None,
                name: Text::default(),
                hidden,
                value: Some(Text::default()),
                was_name: Text::default(),
                was_hidden: hidden,
                was_value: None,
            }),
            MenuClick::RemoveCustom(at) if at < form.custom.len() => {
                form.custom.remove(at);
                form.shown.clear();
            }
            MenuClick::ToggleHidden(at) => {
                if let Some(custom) = form.custom.get_mut(at) {
                    custom.hidden = !custom.hidden;
                }
            }
            MenuClick::RevealField(field) => {
                if sharing {
                    self.notice = Some(self.texts.sharing);
                    return Vec::new();
                }
                form.shown.retain(|(f, _)| *f != field);
                form.shown.push((field, now));
                return vec![Out::Wake(REVEAL_FOR)];
            }
            MenuClick::HideField(field) => form.shown.retain(|(f, _)| *f != field),
            _ => {}
        }
        Vec::new()
    }

    /// The user field's wand: two words, with the generator's options.
    pub(super) fn form_generate_user(&mut self) -> Vec<Out> {
        match &self.place {
            Place::Form(form) if form.kind == ItemKind::Login && !form.loading() => {
                self.generate(Want::FormUser)
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn form_user(&mut self, user: Option<Text>) {
        if let (Place::Form(form), Some(user)) = (&mut self.place, user) {
            if !form.saving {
                form.set(Field::Username, user);
            }
        }
    }

    /// The password field's wand, with the generator's options.
    pub(super) fn form_generate(&mut self) -> Vec<Out> {
        match &self.place {
            Place::Form(form) if form.kind == ItemKind::Login && !form.loading() => {
                self.generate(Want::FormPassword)
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn form_password(&mut self, password: Option<Text>, now: Instant) -> Vec<Out> {
        let sharing = self.sharing;
        let (Place::Form(form), Some(password)) = (&mut self.place, password) else {
            return Vec::new();
        };
        if form.saving {
            return Vec::new();
        }
        form.set(Field::Password, password);
        if sharing {
            return Vec::new();
        }
        let field = FormField::Field(Field::Password);
        form.shown.retain(|(f, _)| *f != field);
        form.shown.push((field, now));
        vec![Out::Wake(REVEAL_FOR)]
    }

    pub(super) fn save(&mut self) -> Vec<Out> {
        if !matches!(&self.place, Place::Form(f) if !f.loading() && !f.saving) {
            return Vec::new();
        }
        if !self.may_write() {
            return Vec::new();
        }
        self.ask = None;
        let Place::Form(form) = &mut self.place else {
            return Vec::new();
        };
        if form.value(Field::Name).trim().is_empty() {
            self.notice = Some(self.texts.needs_name);
            return Vec::new();
        }
        if form.id.is_some() && !form.dirty() {
            return self.do_leave(self.leave);
        }
        let Some(body) = form.body() else {
            form.error = Some((self.texts.not_saved, self.texts.too_long));
            return Vec::new();
        };
        form.saving = true;
        form.error = None;
        form.unconfirmed = false;
        let job = ItemJob::Save(std::sync::Arc::new(body));
        vec![self.ask_rbw(job, Want::Save)]
    }

    /// The detail's star: a save of that one key.
    pub(super) fn toggle_favorite(&mut self) -> Vec<Out> {
        if matches!(self.place, Place::Form(_)) {
            return self.form_click(MenuClick::ToggleFavorite, Instant::now());
        }
        if !self.may_write() || self.pending.iter().any(|(_, w)| matches!(w, Want::Star)) {
            return Vec::new();
        }
        let Place::Detail(detail) = &self.place else {
            return Vec::new();
        };
        let (Some(entry), Some(meta)) = (self.entry(&detail.id), &detail.meta) else {
            return Vec::new();
        };
        let mut form = Form::new(Some(entry.id.clone()), entry.kind);
        form.revision = Some(meta.revision.clone());
        form.was_favorite = entry.favorite;
        form.favorite = !entry.favorite;
        let Some(body) = form.body() else {
            return Vec::new();
        };
        let job = ItemJob::Save(std::sync::Arc::new(body));
        vec![self.ask_rbw(job, Want::Star)]
    }

    pub(super) fn save_failed(&mut self, failure: crate::rbw::Failure) -> Vec<Out> {
        use crate::rbw::Failure;
        let t = self.texts;
        self.ask = None;
        self.leave = super::Leave::Back;
        if let Place::Form(form) = &mut self.place {
            form.saving = false;
            // Unlike an edit, whose stale revision the server refuses, a
            // second creation makes a second item.
            if failure == Failure::Timeout && form.id.is_none() {
                form.unconfirmed = true;
                form.error = Some((t.unconfirmed, t.check_list));
                return vec![super::run(ItemJob::Sync)];
            }
            let line = match failure {
                Failure::Changed => t.changed_elsewhere,
                Failure::Refused => t.save_refused,
                Failure::TooBig => t.too_long,
                _ => t.save_unreachable,
            };
            form.error = Some((t.not_saved, line));
        }
        Vec::new()
    }

    pub(super) fn form_shown(&self, form: &Form, now: Instant) -> FormShown {
        let input = |field: FormField, value: &str| FormFieldShown {
            field,
            value: Text::new(value),
            masked: form.masked(field, self.sharing, now),
        };
        FormShown {
            id: form.id.clone(),
            kind: form.kind,
            fields: inputs(form.kind)
                .map(|f| input(FormField::Field(f), form.value(f)))
                .collect(),
            uris: form.uris.clone(),
            custom: form
                .custom
                .iter()
                .enumerate()
                .map(|(at, c)| CustomShown {
                    name: c.name.clone(),
                    value: input(
                        FormField::CustomValue(at),
                        c.value.as_ref().map_or("", Text::as_str),
                    ),
                    hidden: c.hidden,
                })
                .collect(),
            folder: form.folder.clone(),
            folders: self.folders.clone(),
            favorite: form.favorite,
            dirty: form.dirty(),
            loading: form.loading(),
            saving: form.saving,
            error: form.error,
            unconfirmed: form.unconfirmed,
            can_take_from_page: form.kind == ItemKind::Login && self.target.is_some(),
        }
    }
}
