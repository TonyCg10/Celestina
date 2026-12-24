//! The action menu of a control: what each choice does, the current one
//! checked, and the names an action shows under.

use celestina_app::{MenuIcon, MenuItem, MenuItemKind};
use turmalina_core::{
    action::{Chord, MediaKey, MouseButton, NiriAction, PlainAction},
    Action, KeyName,
};

use crate::copy;

/// What choosing an item of the menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    /// Bind this action.
    Set(Action),
    /// Open the chord dialog.
    Chord,
    /// Open the command dialog.
    Command,
}

/// The menu and, for each of its items in the order the menu counts them
/// (depth first: a row with a submenu, then its items), what it does.
pub struct Menu {
    pub items: Vec<MenuItem>,
    pub picks: Vec<Option<Pick>>,
}

/// What the menu is for.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// What the control does when the device keeps its own meaning.
    pub natural: &'static str,
    /// The control carries gestures: "Gestos" is a choice.
    pub gestures: bool,
}

struct Builder<'a> {
    current: &'a Action,
    items: Vec<MenuItem>,
    picks: Vec<Option<Pick>>,
}

impl Builder<'_> {
    fn leaf(&self, icon: Option<&'static str>, label: &str, action: Action) -> MenuItem {
        let current = *self.current == action;
        let mut item = MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Choice { current },
            icon: icon.map(MenuIcon::Semantic),
            ..MenuItem::default()
        };
        if current {
            item.icon = Some(MenuIcon::Semantic("check"));
        }
        item
    }

    fn choice(&mut self, icon: Option<&'static str>, label: &str, action: Action) {
        let item = self.leaf(icon, label, action.clone());
        self.items.push(item);
        self.picks.push(Some(Pick::Set(action)));
    }

    fn group(&mut self, icon: &'static str, label: &str, entries: &[(&str, Action)]) {
        let mut parent = MenuItem {
            label: label.to_owned(),
            icon: Some(MenuIcon::Semantic(icon)),
            ..MenuItem::default()
        };
        let mut picks = Vec::new();
        for (name, action) in entries {
            parent.submenu.push(self.leaf(None, name, action.clone()));
            picks.push(Some(Pick::Set(action.clone())));
        }
        self.items.push(parent);
        self.picks.push(None);
        self.picks.extend(picks);
    }

    fn separator(&mut self) {
        self.items.push(MenuItem::separator());
        self.picks.push(None);
    }

    fn action(&mut self, icon: &'static str, label: &str, pick: Pick, current: bool) {
        self.items.push(MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Choice { current },
            icon: Some(MenuIcon::Semantic(if current { "check" } else { icon })),
            ..MenuItem::default()
        });
        self.picks.push(Some(pick));
    }
}

/// The menu for `target`, with `current` checked. Inside a gesture row
/// (`nested`) there is no "Gestos".
pub fn build(current: &Action, target: Target, nested: bool) -> Menu {
    let mut b = Builder {
        current,
        items: Vec::new(),
        picks: Vec::new(),
    };
    b.choice(None, target.natural, Action::Default);
    if target.gestures && !nested {
        let current_gestures = matches!(current, Action::Gestures(_));
        b.items.push(MenuItem {
            label: copy::GESTURES.to_owned(),
            kind: MenuItemKind::Choice {
                current: current_gestures,
            },
            icon: Some(MenuIcon::Semantic(if current_gestures {
                "check"
            } else {
                "circle"
            })),
            ..MenuItem::default()
        });
        b.picks
            .push(Some(Pick::Set(Action::Gestures(Default::default()))));
    }
    b.choice(
        Some("circle"),
        copy::OVERVIEW,
        Action::Niri(NiriAction::ToggleOverview),
    );
    b.group(
        "view-grid",
        copy::SUB_WORKSPACE,
        &[
            (
                copy::WORKSPACE_UP,
                Action::Niri(NiriAction::FocusWorkspaceUp),
            ),
            (
                copy::WORKSPACE_DOWN,
                Action::Niri(NiriAction::FocusWorkspaceDown),
            ),
            (copy::COLUMN_LEFT, Action::Niri(NiriAction::FocusColumnLeft)),
            (
                copy::COLUMN_RIGHT,
                Action::Niri(NiriAction::FocusColumnRight),
            ),
        ],
    );
    b.group(
        "app-window",
        copy::SUB_WINDOW,
        &[
            (
                copy::MOVE_COLUMN_LEFT,
                Action::Niri(NiriAction::MoveColumnLeft),
            ),
            (
                copy::MOVE_COLUMN_RIGHT,
                Action::Niri(NiriAction::MoveColumnRight),
            ),
            (
                copy::MAXIMIZE_COLUMN,
                Action::Niri(NiriAction::MaximizeColumn),
            ),
            (copy::FULLSCREEN, Action::Niri(NiriAction::FullscreenWindow)),
            (copy::CLOSE_WINDOW, Action::Niri(NiriAction::CloseWindow)),
        ],
    );
    b.group(
        "media-play",
        copy::SUB_MEDIA,
        &[
            (copy::PLAY_PAUSE, Action::Media(MediaKey::PlayPause)),
            (copy::NEXT_TRACK, Action::Media(MediaKey::Next)),
            (copy::PREVIOUS_TRACK, Action::Media(MediaKey::Previous)),
            (copy::MUTE, Action::Media(MediaKey::Mute)),
            (copy::VOLUME_UP, Action::Media(MediaKey::VolumeUp)),
            (copy::VOLUME_DOWN, Action::Media(MediaKey::VolumeDown)),
        ],
    );
    b.choice(
        Some("gauge"),
        copy::POINTER_SPEED_CYCLE,
        Action::PointerSpeedCycle,
    );
    b.choice(None, copy::WHEEL_MODE, Action::WheelModeToggle);
    b.separator();
    // The chord dialog cannot capture a modifier alone, Super least of all.
    let held: Vec<(String, Action)> = HELD
        .iter()
        .filter_map(|key| {
            // One key is always a valid chord.
            let chord = Chord::new(vec![*key]).ok()?;
            Some((copy::key_name(*key), Action::Keys(chord)))
        })
        .collect();
    let entries: Vec<(&str, Action)> = held
        .iter()
        .map(|(name, action)| (name.as_str(), action.clone()))
        .collect();
    // A gesture fires its action as one click: there is nothing to hold.
    if !nested {
        b.group("key", copy::SUB_HOLD, &entries);
    }
    let is_keys = matches!(current, Action::Keys(_)) && !entries.iter().any(|(_, a)| a == current);
    let is_command = matches!(current, Action::Command(_));
    b.action("keyboard", copy::KEY_OR_SHORTCUT, Pick::Chord, is_keys);
    b.action("zap", copy::RUN_COMMAND, Pick::Command, is_command);
    b.separator();
    b.choice(Some("x"), copy::NOTHING, Action::Nothing);
    Menu {
        items: b.items,
        picks: b.picks,
    }
}

/// The modifiers "Mantener una tecla" offers, each held while the control is.
const HELD: [KeyName; 4] = [
    KeyName::SuperLeft,
    KeyName::CtrlLeft,
    KeyName::AltLeft,
    KeyName::ShiftLeft,
];

/// The name an action shows under in a row's drop-down.
pub fn name(action: &Action, natural: &str) -> String {
    match action {
        Action::Default => natural.to_owned(),
        Action::MouseButton(MouseButton::Middle) => copy::BUTTON_MIDDLE.to_owned(),
        Action::MouseButton(MouseButton::Back) => copy::BUTTON_BACK.to_owned(),
        Action::MouseButton(MouseButton::Forward) => copy::BUTTON_FORWARD.to_owned(),
        Action::Gestures(_) => copy::GESTURES.to_owned(),
        Action::Niri(niri) => match niri {
            NiriAction::ToggleOverview => copy::OVERVIEW,
            NiriAction::FocusWorkspaceUp => copy::WORKSPACE_UP,
            NiriAction::FocusWorkspaceDown => copy::WORKSPACE_DOWN,
            NiriAction::FocusColumnLeft => copy::COLUMN_LEFT,
            NiriAction::FocusColumnRight => copy::COLUMN_RIGHT,
            NiriAction::MoveColumnLeft => copy::MOVE_COLUMN_LEFT,
            NiriAction::MoveColumnRight => copy::MOVE_COLUMN_RIGHT,
            NiriAction::CloseWindow => copy::CLOSE_WINDOW,
            NiriAction::MaximizeColumn => copy::MAXIMIZE_COLUMN,
            NiriAction::FullscreenWindow => copy::FULLSCREEN,
        }
        .to_owned(),
        Action::Keys(chord) => chord
            .keys()
            .iter()
            .map(|key| copy::key_name(*key))
            .collect::<Vec<_>>()
            .join(" + "),
        Action::Media(media) => match media {
            MediaKey::PlayPause => copy::PLAY_PAUSE,
            MediaKey::Next => copy::NEXT_TRACK,
            MediaKey::Previous => copy::PREVIOUS_TRACK,
            MediaKey::Mute => copy::MUTE,
            MediaKey::VolumeUp => copy::VOLUME_UP,
            MediaKey::VolumeDown => copy::VOLUME_DOWN,
        }
        .to_owned(),
        Action::OpenApp(id) => copy::open_app(id.as_str()),
        Action::Command(argv) => argv.args().join(" "),
        Action::PointerSpeedCycle => copy::POINTER_SPEED_CYCLE.to_owned(),
        Action::WheelModeToggle => copy::WHEEL_MODE.to_owned(),
        Action::Nothing => copy::NOTHING.to_owned(),
    }
}

/// `action` as one gesture's, when it can be: `Gestures` cannot nest.
pub fn plain(action: &Action) -> Option<PlainAction> {
    Some(match action {
        Action::Default => PlainAction::Default,
        Action::MouseButton(button) => PlainAction::MouseButton(*button),
        Action::Gestures(_) => return None,
        Action::Niri(niri) => PlainAction::Niri(*niri),
        Action::Keys(chord) => PlainAction::Keys(chord.clone()),
        Action::Media(media) => PlainAction::Media(*media),
        Action::OpenApp(id) => PlainAction::OpenApp(id.clone()),
        Action::Command(argv) => PlainAction::Command(argv.clone()),
        Action::PointerSpeedCycle => PlainAction::PointerSpeedCycle,
        Action::WheelModeToggle => PlainAction::WheelModeToggle,
        Action::Nothing => PlainAction::Nothing,
    })
}
