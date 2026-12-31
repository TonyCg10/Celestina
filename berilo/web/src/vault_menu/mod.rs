//! The vault menu under the key button (BER-19): what the window's vault model
//! shows, drawn by Berilo outside the page, and the clicks, typing and
//! questions it turns into [`MenuClick`]s.

mod detail;
mod form;
mod generator;
mod list;
mod parts;
mod sync;
#[cfg(test)]
mod tests;
mod trash;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

use celestina_app::{
    controls::{icon_button, segment_key, ImageHandle, Label},
    wheel_key, Key, Rect, ScrollState, SecretInput, ViewCx,
};
use celestina_app_pieces::{self as pieces, Confirm};
use celestina_ui::{view, EditorId, FieldId, View};

pub use berilo_vault_io::menu::{FormField, MenuClick, MenuShown, Page, Screen, Slot, Tab};
use berilo_vault_io::{
    items::{Field, ItemKind},
    menu::{icons::Picture, Ask, GenOption, ListShown},
};

use berilo_copy as copy;

/// The card's width at text scale 1, and how tall it gets in a tall window.
pub const WIDTH: f32 = 440.0;
pub const MAX_HEIGHT: f32 = 800.0;

const PREFIX: &str = "vm-ask";
const IDS: u64 = 0x766d_0000;
/// The list's and the trash's search field.
pub const SEARCH: FieldId = FieldId(IDS);
pub(crate) const MAIL: FieldId = FieldId(IDS + 1);
pub const NOTES: EditorId = EditorId(IDS);
const INPUTS: u64 = IDS + 0x100;
const URIS: u64 = IDS + 0x1000;
const CUSTOM_NAMES: u64 = IDS + 0x2000;
const CUSTOM_VALUES: u64 = IDS + 0x3000;
const FOLDER: FieldId = FieldId(IDS + 2);

/// The form's fields, by their place in a [`FieldId`].
const FIELDS: [Field; 30] = {
    use Field as F;
    [
        F::Name,
        F::Notes,
        F::Username,
        F::Password,
        F::Totp,
        F::CardholderName,
        F::Number,
        F::Brand,
        F::ExpMonth,
        F::ExpYear,
        F::Code,
        F::Title,
        F::FirstName,
        F::MiddleName,
        F::LastName,
        F::Address1,
        F::Address2,
        F::Address3,
        F::City,
        F::State,
        F::PostalCode,
        F::Country,
        F::Company,
        F::Phone,
        F::Email,
        F::Ssn,
        F::PassportNumber,
        F::LicenseNumber,
        F::PrivateKey,
        F::PublicKey,
    ]
};

/// The text field `field` of the form is typed in.
pub fn field_id(field: FormField) -> FieldId {
    match field {
        FormField::Field(f) => {
            let at = FIELDS.iter().position(|have| *have == f);
            FieldId(INPUTS + at.unwrap_or(FIELDS.len()) as u64)
        }
        FormField::Uri(i) => FieldId(URIS + i as u64),
        FormField::CustomName(i) => FieldId(CUSTOM_NAMES + i as u64),
        FormField::CustomValue(i) => FieldId(CUSTOM_VALUES + i as u64),
        FormField::Folder => FOLDER,
    }
}

pub(crate) fn input_key(field: FormField) -> Key {
    Key::indexed("vm-input", field_id(field).0)
}

/// Whether the form's `field` is typed into a masked field.
pub(crate) fn is_secret(field: Field) -> bool {
    use Field as F;
    matches!(
        field,
        F::Password
            | F::Totp
            | F::Number
            | F::Code
            | F::Ssn
            | F::PassportNumber
            | F::LicenseNumber
            | F::PrivateKey
    )
}

/// A drop-down of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Kind,
    Folder,
    FormFolder,
}

impl Pick {
    pub fn anchor(self) -> Key {
        match self {
            Self::Kind => Key::named("vm-kind"),
            Self::Folder => Key::named("vm-folder"),
            Self::FormFolder => Key::named("vm-form-folder"),
        }
    }
}

/// What a click in the menu or on its key asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultClick {
    /// The key button or its shortcut.
    Toggle,
    /// Escape or a press outside: asks first over a changed form.
    Close,
    Menu(MenuClick),
    /// Open a drop-down.
    Choose(Pick),
}

/// The key in the address bar.
pub fn k_vault_key() -> Key {
    Key::named("address-vault")
}

/// The key in the address bar. Always enabled: the menu opens anywhere.
pub fn key_button(cx: &ViewCx<'_>) -> View {
    let size = crate::kit::BUTTON;
    icon_button(k_vault_key(), "key", Label::new(copy::VAULT_KEY), true, cx).size(size, size)
}

/// What one window keeps of the menu beside the model's: the masked fields,
/// the scroll and where the key button and the list were laid out.
#[derive(Default)]
pub struct State {
    shown: Option<MenuShown>,
    /// The nodes of the card as last built: the wheel over one is the menu's.
    keys: RefCell<HashSet<Key>>,
    /// The list's scroll while another screen is on show.
    list_scroll: Option<ScrollState>,
    secrets: Vec<(FormField, SecretInput)>,
    pub scroll: ScrollState,
    body: Option<f32>,
    key: Option<Rect>,
    /// The window shows the list under a field, which draws the icons too.
    pub listed: bool,
    /// The uploaded site icons by host, with the pixels each was made from.
    icons: HashMap<String, (ImageHandle, Picture)>,
}

impl State {
    /// `host`'s site icon, once uploaded.
    pub(crate) fn icon(&self, host: Option<&str>) -> Option<ImageHandle> {
        self.icons.get(host?).map(|(image, _)| *image)
    }

    pub fn shown(&self) -> Option<&MenuShown> {
        self.shown.as_ref()
    }

    /// Takes what the model shows now; `true` when it changed.
    pub fn set(&mut self, shown: Option<MenuShown>) -> bool {
        if self.shown == shown {
            return false;
        }
        let screen = |s: &Option<MenuShown>| s.as_ref().map(|s| s.screen);
        let (before, after) = (screen(&self.shown), screen(&shown));
        if before != after {
            // Another screen starts at its top; the list comes back where
            // it was left.
            let left = std::mem::replace(&mut self.scroll, ScrollState::new());
            if before == Some(Screen::List) {
                self.list_scroll = Some(left);
            }
            match after {
                Some(Screen::List) => {
                    if let Some(kept) = self.list_scroll.take() {
                        self.scroll = kept;
                    }
                }
                None | Some(Screen::Locked | Screen::Off) => self.list_scroll = None,
                _ => {}
            }
        }
        if shown.is_none() {
            self.keys.get_mut().clear();
        }
        self.shown = shown;
        self.refill();
        true
    }

    /// A wheel over `key`; `true` when it was the menu's, which scrolls it.
    pub fn wheel(&mut self, key: Key, dy: f32) -> bool {
        let ours = self.shown.is_some()
            && (key == wheel_key(parts::k_scroll()) || self.keys.get_mut().contains(&key));
        if ours {
            self.scroll.wheel(dy);
        }
        ours
    }

    /// The masked fields hold what the form holds.
    fn refill(&mut self) {
        let mut wanted: Vec<(FormField, &str)> = Vec::new();
        if let Some(Page::Form(form)) = self.shown.as_ref().map(|s| &s.page) {
            for input in &form.fields {
                if matches!(input.field, FormField::Field(f) if is_secret(f)) {
                    wanted.push((input.field, input.value.as_str()));
                }
            }
            for custom in form.custom.iter().filter(|c| c.hidden) {
                wanted.push((custom.value.field, custom.value.value.as_str()));
            }
        }
        self.secrets.retain(|(field, input)| {
            wanted
                .iter()
                .any(|(f, value)| f == field && crate::secret_field::holds(input, value))
        });
        for (field, value) in wanted {
            if !self.secrets.iter().any(|(f, _)| *f == field) {
                if let Some(input) = SecretInput::filled(input_key(field), value) {
                    self.secrets.push((field, input));
                }
            }
        }
    }

    pub(crate) fn secret(&self, field: FormField) -> Option<&SecretInput> {
        self.secrets
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, input)| input)
    }

    /// The question to show over the window.
    pub fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.shown.as_ref()?;
        Some(match shown.ask.as_ref()? {
            Ask::Trash(name) => pieces::confirm(
                PREFIX,
                Confirm {
                    title: &copy::vault_trash_ask(name.as_str()),
                    body: Some(copy::VAULT_TRASH_ASK_LINE),
                    verb: copy::VAULT_TRASH_VERB,
                    busy: shown.busy,
                },
                cx,
            ),
            Ask::Save(name) => pieces::unsaved(PREFIX, name.as_str(), shown.busy, cx),
        })
    }

    pub fn asking(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.ask.is_some())
    }

    /// Where the question opens: on `"Guardar"`; a confirmation on
    /// `"Cancelar"`, its first button.
    pub fn modal_focus(&self) -> Option<Key> {
        match self.shown.as_ref()?.ask.as_ref()? {
            Ask::Save(_) => Some(pieces::save_key(PREFIX)),
            Ask::Trash(_) => Some(pieces::cancel_key(PREFIX)),
        }
    }

    /// The menu hung under the key button, right edge to right edge, never
    /// past the window; `fallback` until the button has been laid out.
    pub fn view(&self, panel: Key, fallback: (f32, f32), cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.shown.as_ref()?;
        let (w, h) = cx.size;
        let edge = cx.theme.spacing.sm;
        let width = (WIDTH * cx.text_scale).min(w - 2.0 * edge);
        let (x, y) = self.key.map_or(fallback, |key| {
            (key.x + key.w - width, key.y + key.h + edge)
        });
        let x = x.min(w - width - edge).max(edge);
        let tall = (h - y - edge).clamp(0.0, MAX_HEIGHT);
        let catcher = Key::named("vm-catcher");
        let card = crate::kit::liquid_card(view::col(panel), catcher, cx)
            .padding(edge)
            .gap(cx.theme.spacing.md)
            .width(width)
            .height(tall)
            .clip()
            .fades_in()
            .absolute(x, y);
        let children = match &shown.page {
            Page::Off(reason) => parts::message(Some(reason), shown, cx),
            Page::Locked => parts::message(None, shown, cx),
            Page::List(list) => list::page(self, shown, list, cx),
            Page::Detail(detail) => detail::page(self, shown, detail, cx),
            Page::Form(form) => form::page(self, shown, form, cx),
            Page::Generator(gen) => generator::page(self, shown, gen, cx),
            Page::Trash(trash) => trash::page(self, shown, trash, cx),
        };
        let card = card.children(children);
        let mut keys = self.keys.borrow_mut();
        keys.clear();
        collect_keys(&card, &mut keys);
        Some(card)
    }

    /// The click a key of the menu, or of its question, stands for.
    pub fn click_of(&self, key: Key) -> Option<VaultClick> {
        if key == k_vault_key() {
            return Some(VaultClick::Toggle);
        }
        let shown = self.shown.as_ref()?;
        if shown.ask.is_some() {
            let click = [
                (pieces::cancel_key(PREFIX), MenuClick::KeepEditing),
                (pieces::discard_key(PREFIX), MenuClick::Discard),
                (pieces::save_key(PREFIX), MenuClick::Save),
                (pieces::confirm_key(PREFIX), MenuClick::ConfirmTrash),
            ]
            .into_iter()
            .find(|(k, _)| *k == key);
            return click.map(|(_, click)| VaultClick::Menu(click));
        }
        bindings(self, shown)
            .into_iter()
            .find(|(k, _)| *k == key)
            .map(|(_, click)| click)
    }

    /// The rows of the drop-down `pick`: label, whether chosen, what it asks.
    pub fn choices(&self, pick: Pick) -> Vec<(String, bool, MenuClick)> {
        let Some(shown) = &self.shown else {
            return Vec::new();
        };
        match (pick, &shown.page) {
            (Pick::Kind, Page::List(list)) => std::iter::once(None)
                .chain(
                    [
                        ItemKind::Login,
                        ItemKind::Note,
                        ItemKind::Card,
                        ItemKind::Identity,
                        ItemKind::SshKey,
                    ]
                    .map(Some),
                )
                .map(|kind| {
                    let label = kind.map_or(copy::VAULT_KIND_ALL, parts::kind_name);
                    (label.to_owned(), list.kind == kind, MenuClick::Kind(kind))
                })
                .collect(),
            (Pick::Folder, Page::List(list)) => folders(list),
            (Pick::FormFolder, Page::Form(form)) => std::iter::once(String::new())
                .chain(form.folders.iter().cloned())
                .map(|folder| {
                    let label = if folder.is_empty() {
                        copy::VAULT_FOLDER_NONE.to_owned()
                    } else {
                        folder.clone()
                    };
                    let chosen = form.folder.as_str() == folder;
                    let click = MenuClick::Input(FormField::Folder, folder.as_str().into());
                    (label, chosen, click)
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

fn folders(list: &ListShown) -> Vec<(String, bool, MenuClick)> {
    let row = |label: &str, folder: Option<Option<String>>| {
        let chosen = list.folder == folder;
        (label.to_owned(), chosen, MenuClick::Folder(folder))
    };
    let named = list
        .folders
        .iter()
        .map(|name| row(name, Some(Some(name.clone()))));
    [
        row(copy::VAULT_FOLDER_ALL, None),
        row(copy::VAULT_FOLDER_NONE, Some(None)),
    ]
    .into_iter()
    .chain(named)
    .collect()
}

fn collect_keys(view: &View, out: &mut HashSet<Key>) {
    out.insert(view.key);
    for child in &view.children {
        collect_keys(child, out);
    }
}

/// Every button of the screen on show and what it asks.
pub(crate) fn bindings(state: &State, shown: &MenuShown) -> Vec<(Key, VaultClick)> {
    let mut out: Vec<(Key, MenuClick)> = Vec::new();
    let mut picks: Vec<Pick> = Vec::new();
    match &shown.page {
        Page::Off(_) => {}
        Page::Locked => out.push((Key::named("vm-unlock"), MenuClick::Unlock)),
        page => {
            // A detail has its actions where the tabs are.
            if !matches!(page, Page::Detail(_)) {
                for (i, tab) in parts::TABS.into_iter().enumerate() {
                    let key = segment_key(&parts::k_tabs(), i);
                    out.push((key, MenuClick::Tab(tab)));
                }
            }
            if shown.offline {
                out.push((Key::named("vm-retry"), MenuClick::Sync));
            }
            if matches!(page, Page::Detail(_) | Page::Form(_) | Page::Trash(_)) {
                out.push((Key::named("vm-back"), MenuClick::Back));
            }
        }
    }
    match &shown.page {
        Page::List(list) => {
            list::bindings(list, shown, &mut out);
            if list.confirm.is_none() {
                picks.extend([Pick::Kind, Pick::Folder]);
            }
        }
        Page::Detail(detail) => detail::bindings(detail, &mut out),
        Page::Form(form) => {
            form::bindings(state, form, &mut out);
            if !form.loading {
                picks.push(Pick::FormFolder);
            }
        }
        Page::Generator(gen) => generator::bindings(gen, &mut out),
        Page::Trash(trash) => trash::bindings(trash, &mut out),
        Page::Off(_) | Page::Locked => {}
    }
    let picks = picks
        .into_iter()
        .map(|pick| (pick.anchor(), VaultClick::Choose(pick)));
    out.into_iter()
        .map(|(key, click)| (key, VaultClick::Menu(click)))
        .chain(picks)
        .collect()
}

/// The generator's switches, keyed alike in the form and in the tab.
pub(crate) fn gen_key(option: GenOption) -> Key {
    Key::named(match option {
        GenOption::Symbols => "vm-gen-symbols",
        GenOption::DigitsOnly => "vm-gen-digits",
        GenOption::Nonconfusable => "vm-gen-nonconfusable",
        GenOption::UserNumber => "vm-gen-number",
        GenOption::UserCapital => "vm-gen-capital",
    })
}
