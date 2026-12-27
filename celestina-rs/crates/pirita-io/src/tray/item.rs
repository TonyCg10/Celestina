//! The two objects Pirita serves to a tray: the
//! `org.kde.StatusNotifierItem` and its `com.canonical.dbusmenu`.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{Events, TrayEvent, TrayMenu};

pub(super) const ITEM_PATH: &str = "/StatusNotifierItem";
pub(super) const MENU_PATH: &str = "/MenuBar";
pub(super) const MENU_INTERFACE: &str = "com.canonical.dbusmenu";

const OPEN: i32 = 1;
const HIDE: i32 = 2;
const SEPARATOR_CHECK: i32 = 3;
const CHECK: i32 = 4;
const SEPARATOR_QUIT: i32 = 5;
const QUIT: i32 = 6;
const FIRST_GAME: i32 = 100;

/// The menu as last set, shared with the served objects.
pub(super) type Shared = Arc<Mutex<(u32, TrayMenu)>>;

/// A `dbusmenu` node: id, properties, children.
pub(super) type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

fn read(shared: &Shared) -> (u32, TrayMenu) {
    shared
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

fn owned(value: impl Into<Value<'static>>) -> Option<OwnedValue> {
    value.into().try_to_owned().ok()
}

fn props(pairs: Vec<(&str, Option<OwnedValue>)>) -> HashMap<String, OwnedValue> {
    pairs
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?)))
        .collect()
}

fn label(text: &str, enabled: bool) -> HashMap<String, OwnedValue> {
    props(vec![
        // A lone `_` marks a mnemonic.
        ("label", owned(text.replace('_', "__"))),
        ("enabled", owned(enabled)),
    ])
}

/// The menu's entries, in order: a disabled line per live game, then the
/// actions.
pub(super) fn entries(menu: &TrayMenu) -> Vec<(i32, HashMap<String, OwnedValue>)> {
    let separator = || props(vec![("type", owned("separator"))]);
    let mut check = label(&menu.hide_on_launch, true);
    check.extend(props(vec![
        ("toggle-type", owned("checkmark")),
        ("toggle-state", owned(i32::from(menu.hide_on_launch_on))),
    ]));
    let mut entries: Vec<_> = (FIRST_GAME..)
        .zip(&menu.games)
        .map(|(id, game)| (id, label(game, false)))
        .collect();
    entries.extend([
        (OPEN, label(&menu.open, true)),
        (HIDE, label(&menu.hide, menu.window_shown)),
        (SEPARATOR_CHECK, separator()),
        (CHECK, check),
        (SEPARATOR_QUIT, separator()),
        (QUIT, label(&menu.quit, true)),
    ]);
    entries
}

fn layout(menu: &TrayMenu, parent: i32) -> Layout {
    if parent != 0 {
        let found = entries(menu).into_iter().find(|(id, _)| *id == parent);
        return (
            parent,
            found.map(|(_, props)| props).unwrap_or_default(),
            Vec::new(),
        );
    }
    let children = entries(menu)
        .into_iter()
        .filter_map(|(id, props)| {
            let node: HashMap<String, Value<'static>> = props
                .into_iter()
                .map(|(key, value)| (key, Value::from(value)))
                .collect();
            Value::new((id, node, Vec::<Value<'static>>::new()))
                .try_to_owned()
                .ok()
        })
        .collect();
    let root = props(vec![("children-display", owned("submenu"))]);
    (0, root, children)
}

/// What a click on entry `id` means.
pub(super) fn event_of(menu: &TrayMenu, id: i32) -> Option<TrayEvent> {
    match id {
        OPEN => Some(TrayEvent::Open),
        HIDE => Some(TrayEvent::Hide),
        CHECK => Some(TrayEvent::HideOnLaunch(!menu.hide_on_launch_on)),
        QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

pub(super) struct Item {
    pub(super) title: String,
    pub(super) icon: String,
    pub(super) events: Events,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "pirita"
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        &self.title
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    #[zbus(property)]
    fn icon_name(&self) -> &str {
        &self.icon
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        ObjectPath::from_static_str_unchecked(MENU_PATH).into()
    }

    fn activate(&self, _x: i32, _y: i32) {
        (self.events)(TrayEvent::Toggle);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {
        (self.events)(TrayEvent::Toggle);
    }

    /// The host shows the dbusmenu itself.
    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}
}

pub(super) struct Menu {
    pub(super) shared: Shared,
    pub(super) events: Events,
}

impl Menu {
    fn clicked(&self, id: i32, event: &str) {
        if event != "clicked" {
            return;
        }
        if let Some(event) = event_of(&read(&self.shared).1, id) {
            (self.events)(event);
        }
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    fn get_layout(&self, parent: i32, _depth: i32, _properties: Vec<String>) -> (u32, Layout) {
        let (revision, menu) = read(&self.shared);
        (revision, layout(&menu, parent))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _properties: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        entries(&read(&self.shared).1)
            .into_iter()
            .filter(|(id, _)| ids.is_empty() || ids.contains(id))
            .collect()
    }

    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<OwnedValue> {
        entries(&read(&self.shared).1)
            .into_iter()
            .find(|(entry, _)| *entry == id)
            .and_then(|(_, mut props)| props.remove(name))
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("no such property".to_owned()))
    }

    fn event(&self, id: i32, event: &str, _data: Value<'_>, _timestamp: u32) {
        self.clicked(id, event);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) -> Vec<i32> {
        for (id, event, ..) in events {
            self.clicked(id, &event);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }
}
