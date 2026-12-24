//! Ajustes: paired devices, the commands the phone may run, the plugins.

use celestina_app::controls::RowState;
use std::collections::HashMap;

use celestina_app::{
    controls::{
        button, card, check_capsule_mark, icon_button, row, section, text_field, ButtonKind, Label,
    },
    UiEvent, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{control, radius, spacing};
use celestina_ui::{view, FieldId, Key};
use magnetita_client::{
    commands::{command_line, split_args},
    controller::PLUGINS,
    devices::{Paired, RegisteredCommand},
};
use taffy::{AlignItems, Dimension, LengthPercentageAuto};

use crate::{
    app::{Message as AppMessage, Workers},
    copy,
    look::{ellipsize, style},
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

/// The add row's fields.
pub const NAME_FIELD: FieldId = FieldId(0x7101);
pub const PROGRAM_FIELD: FieldId = FieldId(0x7102);
pub const ARGS_FIELD: FieldId = FieldId(0x7103);
/// A paired device's row height (spec §Ajustes). Token candidate.
const PAIRED_ROW: f32 = 66.0;
/// Below this window width the add row's fields stack. Token candidate.
const ADD_ONE_ROW_MIN: f32 = 640.0;
/// What the destructive `Olvidar` capsule takes of the row. Token candidate.
const FORGET_ROOM: f32 = 100.0;
/// A command's row height. Token candidate.
const COMMAND_ROW: f32 = 56.0;
/// A plugin's row height. Token candidate.
const PLUGIN_ROW: f32 = 46.0;
/// The add row's shares of the room the three fields leave.
const FIELD_SHARES: [f32; 3] = [0.30, 0.35, 0.35];

/// What a worker of this page answers.
#[derive(Debug)]
pub enum Msg {
    /// One read of the paired devices, plugin switches and commands. Both
    /// reads answered, or the page is unavailable.
    Snapshot(Result<Snapshot, String>),
    /// An ask finished: read what it changed.
    Acted(Result<(), String>),
}

#[derive(Debug)]
pub struct Snapshot {
    pub paired: Vec<Paired>,
    pub plugins: HashMap<String, bool>,
    pub commands: Vec<RegisteredCommand>,
}

fn wrap(msg: Msg) -> AppMessage {
    AppMessage::Page(PageMessage::Settings(msg))
}

pub mod keys {
    use celestina_ui::Key;

    pub fn forget(index: usize) -> Key {
        Key::indexed("magnetita-forget", index as u64)
    }
    pub fn remove(index: usize) -> Key {
        Key::indexed("magnetita-command-remove", index as u64)
    }
    pub fn name() -> Key {
        Key::named("magnetita-command-name")
    }
    pub fn program() -> Key {
        Key::named("magnetita-command-program")
    }
    pub fn args() -> Key {
        Key::named("magnetita-command-args")
    }
    pub fn add() -> Key {
        Key::named("magnetita-command-add")
    }
    pub fn plugin(index: usize) -> Key {
        Key::indexed("magnetita-plugin", index as u64)
    }
    pub fn wireless() -> Key {
        Key::named("magnetita-wireless-pair")
    }
}

pub struct SettingsPage {
    workers: Workers,
    /// The last confirmed read; none before the first and while the
    /// daemon is down.
    snapshot: Option<Snapshot>,
    /// No read can be shown: the daemon is down, or the first read failed.
    down: bool,
    /// What the add row's fields hold, as the last edit left them.
    draft: [String; 3],
    /// The name of a connected phone, for the pairing dialog's found line.
    connected: Option<String>,
}

impl SettingsPage {
    pub fn new(workers: Workers) -> SettingsPage {
        SettingsPage {
            workers,
            snapshot: None,
            down: false,
            draft: Default::default(),
            connected: None,
        }
    }

    fn read(&self) {
        self.workers.spawn(
            |source| {
                let settings = source.settings()?;
                let commands = source.commands()?;
                Ok(Snapshot {
                    paired: settings.paired,
                    plugins: settings.plugins,
                    commands,
                })
            },
            |read| wrap(Msg::Snapshot(read)),
        );
    }

    fn act(&self, action: Action) {
        self.workers.act(action, |done| wrap(Msg::Acted(done)));
    }

    /// A command needs a name and a program.
    pub fn can_add(&self) -> bool {
        !self.draft[0].trim().is_empty() && !self.draft[1].trim().is_empty()
    }

    fn add(&mut self, cx: &mut dyn Cx) -> bool {
        if !self.can_add() {
            return false;
        }
        let [name, program, args] = std::mem::take(&mut self.draft);
        for id in [NAME_FIELD, PROGRAM_FIELD, ARGS_FIELD] {
            cx.set_field_text(id, "");
        }
        self.act(Action::SetCommand {
            id: 0,
            name: name.trim().to_owned(),
            program: program.trim().to_owned(),
            args: split_args(&args),
        });
        true
    }

    fn paired_row(&self, index: usize, paired: &Paired, cx: &ViewCx<'_>) -> View {
        let at = index as u64;
        let scale = &cx.theme.type_scale;
        let dot = view::col(Key::indexed("magnetita-paired-dot", at))
            .size(
                control::STATUS_INDICATOR_SIZE,
                control::STATUS_INDICATOR_SIZE,
            )
            .radius(radius::PILL)
            .fill(if paired.connected {
                Role::Success
            } else {
                Role::TextFaint
            });
        let fingerprint = if paired.fingerprint.is_empty() {
            copy::settings::NO_FINGERPRINT.to_owned()
        } else {
            format!("{}{}", copy::settings::FINGERPRINT, paired.fingerprint)
        };
        // The button and the dot keep their room; the words are cut to the rest.
        let room = crate::app::card_width(cx.size.0)
            - 2.0 * spacing::LG
            - 2.0 * spacing::MD
            - control::STATUS_INDICATOR_SIZE
            - FORGET_ROOM;
        let words = view::col(Key::indexed("magnetita-paired-words", at))
            .gap(3.0)
            .child(
                view::text(
                    Key::indexed("magnetita-paired-name", at),
                    &ellipsize(&paired.name, room, scale.row_title),
                    style(scale.row_title, Weight::Semibold, Role::TextHi),
                )
                .label(paired.name.clone()),
            )
            .child(
                view::text(
                    Key::indexed("magnetita-paired-fingerprint", at),
                    &ellipsize(&fingerprint, room, scale.mini),
                    TextStyle {
                        tabular: true,
                        ..style(scale.mini, Weight::Regular, Role::TextLo)
                    },
                )
                .label(fingerprint.clone()),
            )
            .grow();
        let mut line = view::row(Key::indexed("magnetita-paired", at))
            .height(PAIRED_ROW)
            .padding_xy(spacing::LG, 0.0)
            .gap(spacing::MD)
            .child(dot)
            .child(words)
            .child(button(
                keys::forget(index),
                copy::settings::FORGET,
                ButtonKind::Destructive,
                true,
                cx,
            ));
        line.style.align_items = AlignItems::CENTER;
        line
    }

    fn command_row(&self, index: usize, command: &RegisteredCommand, cx: &ViewCx<'_>) -> View {
        let at = index as u64;
        let scale = &cx.theme.type_scale;
        let words = view::col(Key::indexed("magnetita-command-words", at))
            .gap(2.0)
            .child(view::text(
                Key::indexed("magnetita-command-title", at),
                &command.name,
                style(scale.row_title, Weight::Semibold, Role::TextHi),
            ))
            .child(view::text(
                Key::indexed("magnetita-command-line", at),
                &command_line(command),
                style(scale.mini, Weight::Regular, Role::TextLo),
            ))
            .grow();
        let mut line = view::row(Key::indexed("magnetita-command", at))
            .height(COMMAND_ROW)
            .padding_xy(spacing::LG, 0.0)
            .gap(spacing::SM)
            .child(words)
            .child(icon_button(
                keys::remove(index),
                "list-x",
                Label::new(copy::settings::REMOVE),
                true,
                cx,
            ));
        line.style.align_items = AlignItems::CENTER;
        line
    }

    fn add_row(&self, cx: &ViewCx<'_>) -> View {
        // Three fields and a button do not fit a narrow window in one row.
        let narrow = cx.size.0 < ADD_ONE_ROW_MIN;
        let mut row = if narrow {
            view::col(Key::named("magnetita-command-add-row"))
        } else {
            view::row(Key::named("magnetita-command-add-row"))
        }
        .padding_xy(spacing::LG, spacing::SM)
        .gap(spacing::SM);
        row.style.align_items = if narrow {
            AlignItems::STRETCH
        } else {
            AlignItems::CENTER
        };
        row.style.size.width = Dimension::percent(1.0);
        for (index, (key, id, placeholder)) in [
            (keys::name(), NAME_FIELD, copy::settings::NAME),
            (keys::program(), PROGRAM_FIELD, copy::settings::PROGRAM),
            (keys::args(), ARGS_FIELD, copy::settings::ARGS),
        ]
        .into_iter()
        .enumerate()
        {
            let mut field = text_field(key, id, placeholder, None, true, cx);
            if !narrow {
                field.style.flex_grow = FIELD_SHARES[index];
                field.style.flex_basis = Dimension::length(0.0);
            }
            row = row.child(field);
        }
        let add = button(
            keys::add(),
            copy::settings::ADD,
            ButtonKind::Main,
            self.can_add(),
            cx,
        );
        if narrow {
            let mut end = view::row(Key::named("magnetita-command-add-end"));
            end.style.justify_content = taffy::JustifyContent::FLEX_END;
            row.child(end.child(add))
        } else {
            row.child(add)
        }
    }

    fn plugin_row(&self, index: usize, label: &str, on: bool, cx: &ViewCx<'_>) -> View {
        let key = keys::plugin(index);
        let words = view::text(
            Key::indexed("magnetita-plugin-label", index as u64),
            label,
            style(cx.theme.type_scale.row_title, Weight::Regular, Role::TextHi),
        )
        .grow();
        let mark = check_capsule_mark(
            key,
            Key::indexed("magnetita-plugin-mark", index as u64),
            on,
            true,
            cx,
        );
        let mut line = row(key, vec![words, mark], RowState::Control, cx).label(label.to_owned());
        line.style.min_size.height = LengthPercentageAuto::length(PLUGIN_ROW);
        line.style.flex_grow = 1.0;
        line.style.flex_basis = Dimension::percent(0.5);
        line
    }
}

fn note(key: &str, text: &str, cx: &ViewCx<'_>) -> View {
    let mut note = view::text(
        Key::named(key),
        text,
        style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
    );
    note.style.padding.left = taffy::LengthPercentage::length(spacing::LG);
    note.style.padding.right = taffy::LengthPercentage::length(spacing::LG);
    note.style.padding.top = taffy::LengthPercentage::length(spacing::SM);
    note.style.padding.bottom = taffy::LengthPercentage::length(spacing::SM);
    note
}

impl Page for SettingsPage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        let Some(snapshot) = &self.snapshot else {
            let page = view::col(Key::named("magnetita-settings"));
            return crate::app::single(
                if self.down {
                    page.child(note("magnetita-settings-down", copy::settings::DOWN, cx))
                } else {
                    page
                },
                cx.size.0,
            );
        };
        let mut paired = Vec::new();
        if snapshot.paired.is_empty() {
            paired.push(note(
                "magnetita-paired-empty",
                copy::settings::NO_PAIRED,
                cx,
            ));
        }
        for (index, device) in snapshot.paired.iter().enumerate() {
            paired.push(self.paired_row(index, device, cx));
        }
        let mut commands = Vec::new();
        if snapshot.commands.is_empty() {
            commands.push(note(
                "magnetita-commands-empty",
                copy::settings::NO_COMMANDS,
                cx,
            ));
        }
        for (index, command) in snapshot.commands.iter().enumerate() {
            commands.push(self.command_row(index, command, cx));
        }
        commands.push(self.add_row(cx));
        commands.push(note(
            "magnetita-commands-note",
            copy::settings::COMMANDS_NOTE,
            cx,
        ));
        let mut plugins = Vec::new();
        // Two switches a line, one when the window is narrow.
        let per_line = if cx.size.0 < ADD_ONE_ROW_MIN { 1 } else { 2 };
        for pair in PLUGINS.chunks(per_line) {
            let mut line = view::row(Key::indexed("magnetita-plugin-line", plugins.len() as u64))
                .gap(spacing::SM);
            line.style.size.width = Dimension::percent(1.0);
            for (offset, (id, label)) in pair.iter().enumerate() {
                let index = plugins.len() * per_line + offset;
                let on = snapshot.plugins.get(*id).copied().unwrap_or(false);
                line = line.child(self.plugin_row(index, label, on, cx));
            }
            plugins.push(line);
        }
        let mut wireless = view::row(Key::named("magnetita-wireless-line")).gap(spacing::MD);
        wireless.style.align_items = AlignItems::CENTER;
        wireless.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
        let wireless = wireless
            .child(
                view::text(
                    Key::named("magnetita-wireless-text"),
                    copy::settings::WIRELESS_LINE,
                    style(cx.theme.type_scale.row_title, Weight::Regular, Role::TextHi),
                )
                .grow(),
            )
            .child(button(
                keys::wireless(),
                copy::settings::WIRELESS_PAIR,
                ButtonKind::Normal,
                true,
                cx,
            ));
        let counts = [1, paired.len(), commands.len(), plugins.len()];
        let sections = [
            ("wireless", copy::settings::WIRELESS, vec![wireless]),
            ("paired", copy::settings::PAIRED, paired),
            ("commands", copy::settings::COMMANDS, commands),
            ("plugins", copy::settings::PLUGINS, plugins),
        ]
        .into_iter()
        .zip(counts)
        .map(|((name, label, rows), count)| {
            let key = format!("magnetita-section-{name}");
            let card_key = format!("magnetita-card-{name}");
            (
                section(
                    Key::named(&key),
                    label,
                    card(Key::named(&card_key), rows, cx),
                    cx,
                ),
                count,
            )
        })
        .collect();
        celestina_app::page::cards("magnetita", crate::app::content_width(cx.size.0), sections)
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        match ev {
            UiEvent::FieldChanged(id) => {
                let at = [NAME_FIELD, PROGRAM_FIELD, ARGS_FIELD]
                    .iter()
                    .position(|field| field == id);
                match at {
                    Some(at) => {
                        self.draft[at] = cx.field_text(*id).unwrap_or_default();
                        true
                    }
                    None => false,
                }
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key, cx),
            _ => false,
        }
    }

    fn message(&mut self, msg: PageMessage, _cx: &mut dyn Cx) -> bool {
        let PageMessage::Settings(msg) = msg else {
            return false;
        };
        match msg {
            Msg::Snapshot(read) => {
                // Both reads answered, or the last confirmed values stay.
                match read {
                    Ok(snapshot) => {
                        self.snapshot = Some(snapshot);
                        self.down = false;
                    }
                    Err(error) => {
                        eprintln!("magnetita: settings unavailable: {error}");
                        self.down = self.snapshot.is_none();
                    }
                }
                true
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita: the daemon refused: {error}");
                }
                self.read();
                false
            }
        }
    }

    fn link(&mut self, link: &Link, _cx: &mut dyn Cx) -> bool {
        self.connected = match link {
            Link::Up(devices) => devices
                .iter()
                .find(|device| device.connected)
                .map(|device| device.name.clone()),
            _ => None,
        };
        if matches!(link, Link::Down(_)) {
            self.down = true;
            return self.snapshot.take().is_some();
        }
        self.read();
        false
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.read();
    }

    fn shown(&mut self, _cx: &mut dyn Cx) {
        self.read();
    }
}

impl SettingsPage {
    fn pressed(&mut self, key: Key, cx: &mut dyn Cx) -> bool {
        if key == keys::wireless() {
            let name = self.connected.clone();
            self.workers.adb().open(&self.workers, name);
            return true;
        }
        if key == keys::add() || key == keys::args() {
            return self.add(cx);
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let action = (0..snapshot.paired.len())
            .find(|index| keys::forget(*index) == key)
            .and_then(|index| snapshot.paired.get(index))
            .map(|paired| Action::Forget(paired.id.clone()))
            .or_else(|| {
                (0..snapshot.commands.len())
                    .find(|index| keys::remove(*index) == key)
                    .and_then(|index| snapshot.commands.get(index))
                    .map(|command| Action::RemoveCommand(command.id))
            })
            .or_else(|| {
                (0..PLUGINS.len())
                    .find(|index| keys::plugin(*index) == key)
                    .and_then(|index| PLUGINS.get(index))
                    .map(|(id, _)| {
                        let on = snapshot.plugins.get(*id).copied().unwrap_or(false);
                        Action::SetPlugin((*id).to_owned(), !on)
                    })
            });
        match action {
            Some(action) => {
                self.act(action);
                true
            }
            None => false,
        }
    }
}
