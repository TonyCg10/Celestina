//! Ajustes: paired devices, the commands the phone may run, the plugins.

use celestina_app::controls::RowState;
use std::collections::HashMap;

use celestina_app::{
    controls::{
        button, card, check_capsule_mark, icon_button, row, section, text_field, ButtonKind, Label,
    },
    UiEvent, View, ViewCx,
};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, state, Confirm, State};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{control, radius};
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
    look::{menu_item, right_press, style, with_menu},
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

/// The add row's fields.
pub const NAME_FIELD: FieldId = FieldId(0x7101);
pub const PROGRAM_FIELD: FieldId = FieldId(0x7102);
pub const ARGS_FIELD: FieldId = FieldId(0x7103);
/// Between the lines of one row, and between the rows of a list.
const LINE_GAP: f32 = 2.0;
/// Between a paired device's name and its fingerprint.
const FINGERPRINT_GAP: f32 = 3.0;
/// A paired device's row height (spec §Ajustes). Token candidate.
const PAIRED_ROW: f32 = 66.0;
/// Below this window width the add row's fields stack. Token candidate.
const ADD_ONE_ROW_MIN: f32 = 640.0;
/// A command's row height. Token candidate.
const COMMAND_ROW: f32 = 56.0;
/// A plugin's row height. Token candidate.
const PLUGIN_ROW: f32 = 46.0;
/// The add row's shares of the room the three fields leave.
const FIELD_SHARES: [f32; 3] = [0.30, 0.35, 0.35];

/// The confirmation dialog's keys.
const ASK: &str = "magnetita-settings-ask";

/// What the dialog asks about.
enum Asking {
    Forget { id: String, name: String },
    Remove { id: u32, name: String },
}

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
    pub fn paired_menu(index: usize) -> Key {
        Key::indexed("magnetita-paired-menu", index as u64)
    }
    pub fn command_menu(index: usize) -> Key {
        Key::indexed("magnetita-command-menu", index as u64)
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
    asking: Option<Asking>,
    /// The open row menu: its anchor and what it asks about, held at the
    /// right press since a new snapshot shifts the rows.
    menu: Option<(Key, Asking)>,
}

impl SettingsPage {
    pub fn new(workers: Workers) -> SettingsPage {
        SettingsPage {
            workers,
            snapshot: None,
            down: false,
            draft: Default::default(),
            connected: None,
            asking: None,
            menu: None,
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
        let words = view::col(Key::indexed("magnetita-paired-words", at))
            .gap(FINGERPRINT_GAP)
            .child(
                view::text(
                    Key::indexed("magnetita-paired-name", at),
                    &paired.name,
                    style(scale.row_title, Weight::Semibold, Role::TextHi),
                )
                .elide(),
            )
            .child(
                view::text(
                    Key::indexed("magnetita-paired-fingerprint", at),
                    &fingerprint,
                    TextStyle {
                        tabular: true,
                        ..style(scale.mini, Weight::Regular, Role::TextLo)
                    },
                )
                .elide(),
            )
            .grow()
            .min_width(0.0);
        let mut line = view::row(Key::indexed("magnetita-paired", at))
            .height(PAIRED_ROW)
            .padding_xy(cx.theme.spacing.lg, 0.0)
            .gap(cx.theme.spacing.md)
            .child(dot)
            .child(words)
            .child(
                button(
                    keys::forget(index),
                    copy::settings::FORGET,
                    ButtonKind::Destructive,
                    true,
                    cx,
                )
                .shrink(0.0),
            );
        line.style.align_items = AlignItems::CENTER;
        with_menu(keys::paired_menu(index), line)
    }

    fn command_row(&self, index: usize, command: &RegisteredCommand, cx: &ViewCx<'_>) -> View {
        let at = index as u64;
        let scale = &cx.theme.type_scale;
        let words = view::col(Key::indexed("magnetita-command-words", at))
            .gap(LINE_GAP)
            .child(
                view::text(
                    Key::indexed("magnetita-command-title", at),
                    &command.name,
                    style(scale.row_title, Weight::Semibold, Role::TextHi),
                )
                .elide(),
            )
            .child(
                view::text(
                    Key::indexed("magnetita-command-line", at),
                    &command_line(command),
                    style(scale.mini, Weight::Regular, Role::TextLo),
                )
                .elide_middle(),
            )
            .grow()
            .min_width(0.0);
        let mut line = view::row(Key::indexed("magnetita-command", at))
            .height(COMMAND_ROW)
            .padding_xy(cx.theme.spacing.lg, 0.0)
            .gap(cx.theme.spacing.sm)
            .child(words)
            .child(icon_button(
                keys::remove(index),
                "list-x",
                Label::new(copy::settings::REMOVE),
                true,
                cx,
            ));
        line.style.align_items = AlignItems::CENTER;
        with_menu(keys::command_menu(index), line)
    }

    fn add_row(&self, cx: &ViewCx<'_>) -> View {
        // Three fields and a button do not fit a narrow window in one row.
        let narrow = cx.size.0 < ADD_ONE_ROW_MIN;
        let mut row = if narrow {
            view::col(Key::named("magnetita-command-add-row"))
        } else {
            view::row(Key::named("magnetita-command-add-row"))
        }
        .padding_xy(cx.theme.spacing.lg, cx.theme.spacing.sm)
        .gap(cx.theme.spacing.sm);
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

/// Switches a line of the plugins card: two only when each half holds the
/// longest label, its row padding and gap, and the switch. Text is guessed at
/// 0.6 of the font size a char, a little over the real mean.
fn plugins_per_line(inner: f32, cx: &ViewCx<'_>) -> usize {
    let longest = PLUGINS
        .iter()
        .map(|(_, label)| label.chars().count())
        .max()
        .unwrap_or(0) as f32;
    let space = cx.theme.spacing;
    let half = 2.0 * space.sm
        + longest * cx.theme.type_scale.row_title * 0.6
        + space.md
        + control::CHECK_CAPSULE_WIDTH;
    if inner >= 2.0 * half + space.sm {
        2
    } else {
        1
    }
}

fn note(key: &str, text: &str, cx: &ViewCx<'_>) -> View {
    let mut note = view::text(
        Key::named(key),
        text,
        style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
    );
    let space = cx.theme.spacing;
    note.style.padding.left = taffy::LengthPercentage::length(space.lg);
    note.style.padding.right = taffy::LengthPercentage::length(space.lg);
    note.style.padding.top = taffy::LengthPercentage::length(space.sm);
    note.style.padding.bottom = taffy::LengthPercentage::length(space.sm);
    note.wrap()
}

impl Page for SettingsPage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        let Some(snapshot) = &self.snapshot else {
            let page = view::col(Key::named("magnetita-settings"));
            let down = self.down.then(|| {
                let spec = State {
                    icon: "unplug",
                    busy: false,
                    phrase: copy::settings::DOWN,
                    explanation: None,
                    action: None,
                };
                state("magnetita-settings", spec, cx)
            });
            return crate::app::single(cx.theme, page.children(down), cx.size.0);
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
        let content = crate::app::content_width(cx.theme, cx.size.0);
        let inner =
            celestina_app::page::column_width(content, 4) - 2.0 * cx.theme.metrics.plate_padding;
        let per_line = plugins_per_line(inner, cx);
        for pair in PLUGINS.chunks(per_line) {
            let mut line = view::row(Key::indexed("magnetita-plugin-line", plugins.len() as u64))
                .gap(cx.theme.spacing.sm);
            line.style.size.width = Dimension::percent(1.0);
            for (offset, (id, label)) in pair.iter().enumerate() {
                let index = plugins.len() * per_line + offset;
                let on = snapshot.plugins.get(*id).copied().unwrap_or(false);
                line = line.child(self.plugin_row(index, label, on, cx));
            }
            plugins.push(line);
        }
        let mut wireless =
            view::row(Key::named("magnetita-wireless-line")).gap(cx.theme.spacing.md);
        wireless.style.align_items = AlignItems::CENTER;
        wireless.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.window_row);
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
        celestina_app::page::cards(
            "magnetita",
            crate::app::content_width(cx.theme, cx.size.0),
            sections,
        )
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let asked = self.asking.as_ref()?;
        let (title, body, verb) = match asked {
            Asking::Forget { name, .. } => (
                copy::ask::forget_title(name),
                copy::ask::FORGET_BODY,
                copy::ask::FORGET,
            ),
            Asking::Remove { name, .. } => (
                copy::ask::remove_title(name),
                copy::ask::REMOVE_BODY,
                copy::ask::REMOVE,
            ),
        };
        let spec = Confirm {
            title: &title,
            body: Some(body),
            verb,
            busy: false,
        };
        Some(confirm(ASK, spec, cx))
    }

    fn modal_dismissed(&mut self, _cx: &mut dyn Cx) -> bool {
        self.asking.take().is_some()
    }

    fn menu_picked(&mut self, anchor: Key, _index: usize, _cx: &mut dyn Cx) -> bool {
        match self.menu.take() {
            Some((at, asked)) if at == anchor => {
                self.asking = Some(asked);
                true
            }
            _ => false,
        }
    }

    fn hidden(&mut self) {
        self.asking = None;
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        if let Some(anchor) = right_press(ev) {
            return self.row_menu(anchor, cx);
        }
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
    fn forget_of(&self, at: usize) -> Option<Asking> {
        let paired = self.snapshot.as_ref()?.paired.get(at)?;
        Some(Asking::Forget {
            id: paired.id.clone(),
            name: paired.name.clone(),
        })
    }

    fn remove_of(&self, at: usize) -> Option<Asking> {
        let command = self.snapshot.as_ref()?.commands.get(at)?;
        Some(Asking::Remove {
            id: command.id,
            name: command.name.clone(),
        })
    }

    fn ask_forget(&mut self, at: usize) -> bool {
        self.asking = self.forget_of(at);
        self.asking.is_some()
    }

    fn ask_remove(&mut self, at: usize) -> bool {
        self.asking = self.remove_of(at);
        self.asking.is_some()
    }

    fn row_menu(&mut self, anchor: Key, cx: &mut dyn Cx) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let forget = (0..snapshot.paired.len()).find(|at| keys::paired_menu(*at) == anchor);
        let remove = (0..snapshot.commands.len()).find(|at| keys::command_menu(*at) == anchor);
        let (label, asked) = match (forget, remove) {
            (Some(at), _) => (copy::settings::FORGET, self.forget_of(at)),
            (_, Some(at)) => (copy::settings::REMOVE, self.remove_of(at)),
            _ => return false,
        };
        self.menu = asked.map(|asked| (anchor, asked));
        cx.open_menu_at_pointer(anchor, vec![menu_item(label, true)]);
        true
    }

    fn pressed(&mut self, key: Key, cx: &mut dyn Cx) -> bool {
        if key == keys::wireless() {
            let name = self.connected.clone();
            self.workers.adb().open(&self.workers, name);
            return true;
        }
        if key == cancel_key(ASK) {
            return self.asking.take().is_some();
        }
        if key == confirm_key(ASK) {
            let Some(asked) = self.asking.take() else {
                return false;
            };
            self.act(match asked {
                Asking::Forget { id, .. } => Action::Forget(id),
                Asking::Remove { id, .. } => Action::RemoveCommand(id),
            });
            return true;
        }
        if key == keys::add() || key == keys::args() {
            return self.add(cx);
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        if let Some(at) = (0..snapshot.paired.len()).find(|index| keys::forget(*index) == key) {
            return self.ask_forget(at);
        }
        if let Some(at) = (0..snapshot.commands.len()).find(|index| keys::remove(*index) == key) {
            return self.ask_remove(at);
        }
        let action = (0..PLUGINS.len())
            .find(|index| keys::plugin(*index) == key)
            .and_then(|index| PLUGINS.get(index))
            .map(|(id, _)| {
                let on = snapshot.plugins.get(*id).copied().unwrap_or(false);
                Action::SetPlugin((*id).to_owned(), !on)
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
