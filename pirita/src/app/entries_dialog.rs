//! The "Variables" and "Overrides de DLL" dialog of a bottle or a program:
//! its `NAME=value` entries, each with a remove button, and a field to add one.

use std::{collections::BTreeMap, path::PathBuf};

use celestina_app::{
    controls::{button, icon_button, row, text_field, ButtonKind, Label, RowState},
    scroll_area, AppCx, ScrollState, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, FieldId, Key, View};
use pirita_core::{parse_entry, EntryError, ProgramId};

use super::{
    state::{BottleEdit, Edit, Table},
    ui, Pirita,
};
use crate::copy;

/// The new entry's field: one dialog at a time.
pub const ENTRY_FIELD: FieldId = FieldId(0x5049_5204);
const PREFIX: &str = "pirita-entries";
/// Entries the list shows without scrolling.
const VISIBLE_ROWS: usize = 6;

/// Whose table the dialog edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    Bottle(PathBuf),
    Program(ProgramId),
}

#[derive(Clone, Debug)]
pub struct State {
    pub owner: Owner,
    pub table: Table,
    pub error: Option<EntryError>,
    pub scroll: ScrollState,
}

/// What the dialog shows of its owner.
pub struct Data<'a> {
    pub name: &'a str,
    pub entries: &'a BTreeMap<String, String>,
    /// A program in a bottle, which also gets the bottle's entries.
    pub inherits: bool,
}

pub fn field_key() -> Key {
    Key::named("pirita-entries-field")
}
pub fn add_key() -> Key {
    Key::named("pirita-entries-add")
}
pub fn close_key() -> Key {
    Key::named("pirita-entries-close")
}
pub fn list_key() -> Key {
    Key::named("pirita-entries-list")
}
pub fn remove_key(index: usize) -> Key {
    Key::indexed("pirita-entries-remove", index as u64)
}

pub fn modal(cx: &ViewCx<'_>, state: &State, data: &Data<'_>) -> View {
    let title = match state.table {
        Table::Env => copy::env_title(data.name),
        Table::Dll => copy::dll_title(data.name),
    };
    let mut body = Vec::new();
    if data.inherits {
        body.push(ui::line(
            PREFIX,
            0,
            copy::ENTRIES_OWN_ONLY,
            Role::TextLo,
            cx,
        ));
    }
    let rows: Vec<View> = data
        .entries
        .iter()
        .enumerate()
        .map(|(index, (name, value))| {
            let entry = format!("{name}={value}");
            row(
                Key::indexed("pirita-entries-row", index as u64),
                vec![
                    ui::title_over_detail("pirita-entries-item", index as u64, &entry, "", cx),
                    icon_button(
                        remove_key(index),
                        "x",
                        Label::owned(copy::remove_entry(name)),
                        true,
                        cx,
                    ),
                ],
                RowState::Static,
                cx,
            )
        })
        .collect();
    if !rows.is_empty() {
        // Besides the list: the field, the buttons, the hint and the error.
        let row = cx.theme.metrics.window_row;
        body.push(scroll_area(
            list_key(),
            &state.scroll,
            ui::list_height(rows.len(), VISIBLE_ROWS, row, 4, cx),
            view::col(Key::named("pirita-entries-rows")).children(rows),
        ));
    }
    let field = text_field(
        field_key(),
        ENTRY_FIELD,
        copy::ENTRY_PLACEHOLDER,
        None,
        true,
        cx,
    )
    .grow();
    body.push(
        view::row(Key::named("pirita-entries-new"))
            .gap(cx.theme.spacing.sm)
            .child(field)
            .child(button(
                add_key(),
                copy::ADD_ENTRY,
                ButtonKind::Normal,
                true,
                cx,
            )),
    );
    if let Some(error) = state.error {
        body.push(ui::line(
            PREFIX,
            1,
            copy::entry_error(error),
            Role::Warning,
            cx,
        ));
    }
    let close = button(close_key(), copy::CLOSE, ButtonKind::Cancel, true, cx);
    ui::dialog(PREFIX, &title, body, vec![close], cx)
}

impl Pirita {
    /// The name and table of the dialog's owner; `None` when it is gone.
    pub(super) fn entries_data(&self, state: &State) -> Option<Data<'_>> {
        let (name, env, dll, inherits) = match &state.owner {
            Owner::Bottle(dir) => {
                let entry = self.library.entries.iter().find(|e| &e.dir == dir)?;
                let base = &entry.file.bottle.base;
                (entry.name(), &base.env, &base.dll_overrides, false)
            }
            Owner::Program(id) => {
                let found = self.library.program(id)?;
                let own = &found.program.settings;
                (
                    found.program.name.as_str(),
                    &own.env,
                    &own.dll_overrides,
                    !found.entry.is_loose(),
                )
            }
        };
        let entries = state.table.of(env, dll);
        Some(Data {
            name,
            entries,
            inherits,
        })
    }

    pub(super) fn open_entries(&mut self, owner: Owner, table: Table, cx: &mut AppCx<'_>) {
        cx.set_field_text(ENTRY_FIELD, "");
        cx.focus(field_key());
        self.entries = Some(State {
            owner,
            table,
            error: None,
            scroll: ScrollState::new(),
        });
    }

    fn entries_edit(&mut self, owner: &Owner, edit: Edit) -> bool {
        match owner {
            Owner::Bottle(dir) => self.bottle_edit(dir, BottleEdit::Set(edit)),
            Owner::Program(id) => self.edit_program(id, edit),
        }
    }

    pub(super) fn entries_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        let Some(state) = self.entries.clone() else {
            return;
        };
        if key == close_key() {
            self.entries = None;
            return;
        }
        let Some(data) = self.entries_data(&state) else {
            self.entries = None;
            return;
        };
        if key == add_key() || key == field_key() {
            let text = cx.field_text(ENTRY_FIELD).unwrap_or_default();
            match parse_entry(data.entries, text) {
                Ok((name, value)) => {
                    if self.entries_edit(&state.owner, Edit::SetEntry(state.table, name, value)) {
                        cx.set_field_text(ENTRY_FIELD, "");
                    }
                    self.entries_error(None);
                }
                Err(error) => self.entries_error(Some(error)),
            }
        } else if let Some(name) = data
            .entries
            .keys()
            .enumerate()
            .find_map(|(index, name)| (remove_key(index) == key).then(|| name.clone()))
        {
            self.entries_edit(&state.owner, Edit::RemoveEntry(state.table, name));
            self.entries_error(None);
        }
    }

    fn entries_error(&mut self, error: Option<EntryError>) {
        if let Some(state) = self.entries.as_mut() {
            state.error = error;
        }
    }
}
