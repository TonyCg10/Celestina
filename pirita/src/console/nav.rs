//! Console state and navigation: tab, focus zone, focused tile, the clock and
//! the cross-fade bookkeeping; keyboard, gamepad and click to [`ConsoleAction`].

use pirita_core::ProgramId;

use super::{
    primary_action, secondary_action, shelf,
    view::{manage_key, primary_key, secondary_key, tab_key, tile_key},
    ConsoleAction,
};
use crate::app::state::Activity;
use pirita_io::library::Library;
use pirita_io::pad::{Dir, PadEvent};

pub(crate) const KEY_RETURN: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_SPACE: u32 = 0x20;
pub(crate) const KEY_ESCAPE: u32 = 0xff1b;
const KEY_MENU: u32 = 0xff67;
pub(crate) const KEY_LEFT: u32 = 0xff51;
pub(crate) const KEY_UP: u32 = 0xff52;
pub(crate) const KEY_RIGHT: u32 = 0xff53;
pub(crate) const KEY_DOWN: u32 = 0xff54;

/// The row's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Games,
    Recent,
    Bottles,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Games, Tab::Recent, Tab::Bottles];
}

/// What the top bar's focus is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopItem {
    Tab(Tab),
    Manage,
}

impl TopItem {
    const ORDER: [TopItem; 4] = [
        TopItem::Tab(Tab::Games),
        TopItem::Tab(Tab::Recent),
        TopItem::Tab(Tab::Bottles),
        TopItem::Manage,
    ];

    fn at(&self, delta: isize) -> TopItem {
        let here = Self::ORDER.iter().position(|i| i == self).unwrap_or(0);
        let next = here.saturating_add_signed(delta).min(Self::ORDER.len() - 1);
        Self::ORDER[next]
    }
}

/// Where the focus is: the tile row or the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Shelf,
    Top(TopItem),
}

/// The time of day the caller reads; the console only shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    Left,
    Right,
    Up,
    Down,
    Accept,
    Back,
    Menu,
    Guide,
}

/// Console mode's state. Its animations live in the view (`ViewCx::glide`);
/// the state keeps what they need: the tile that just lost the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Console {
    tab: Tab,
    zone: Zone,
    /// Where the focus was when its program last had a place on the shelf.
    focus: usize,
    /// The focused program: the shelf reorders (Recientes) and the index alone would slide.
    focus_id: Option<ProgramId>,
    previous: Option<ProgramId>,
    clock: Clock,
}

impl Console {
    pub fn new(clock: Clock) -> Console {
        Console {
            tab: Tab::Games,
            zone: Zone::Shelf,
            focus: 0,
            focus_id: None,
            previous: None,
            clock,
        }
    }

    pub fn tab(&self) -> Tab {
        self.tab
    }

    pub fn zone(&self) -> Zone {
        self.zone
    }

    pub fn clock(&self) -> Clock {
        self.clock
    }

    pub fn set_clock(&mut self, clock: Clock) {
        self.clock = clock;
    }

    /// Puts the focus on the first tile of `"Juegos"`, where the paused game is.
    pub fn show_first(&mut self) {
        self.select_tab(Tab::Games);
        self.zone = Zone::Shelf;
        self.focus = 0;
        self.focus_id = None;
        self.previous = None;
    }

    /// The focused tile's index on the shelf `ids`: where its program is now,
    /// or, once it left, the old index kept inside the shelf.
    pub fn focused(&self, ids: &[ProgramId]) -> usize {
        self.focus_id
            .as_ref()
            .and_then(|id| ids.iter().position(|i| i == id))
            .unwrap_or_else(|| self.focus.min(ids.len().saturating_sub(1)))
    }

    /// The tile that lost the focus last, while its background fades out.
    pub fn previous(&self, ids: &[ProgramId]) -> Option<usize> {
        let left = self.previous.as_ref()?;
        ids.iter()
            .position(|i| i == left)
            .filter(|p| *p != self.focused(ids))
    }

    /// A key press, by xkb keysym: arrows, Enter or Space, Esc, Menu.
    pub fn on_key(
        &mut self,
        keysym: u32,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let input = match keysym {
            KEY_LEFT => Input::Left,
            KEY_RIGHT => Input::Right,
            KEY_UP => Input::Up,
            KEY_DOWN => Input::Down,
            KEY_RETURN | KEY_KP_ENTER | KEY_SPACE => Input::Accept,
            KEY_ESCAPE => Input::Back,
            KEY_MENU => Input::Menu,
            _ => return None,
        };
        self.step(input, library, activity)
    }

    /// A gamepad event. Guide does nothing here: a running game's watcher
    /// owns it, and with no game there is nothing to pause.
    pub fn on_pad(
        &mut self,
        event: PadEvent,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let input = match event {
            PadEvent::Nav(Dir::Left) => Input::Left,
            PadEvent::Nav(Dir::Right) => Input::Right,
            PadEvent::Nav(Dir::Up) => Input::Up,
            PadEvent::Nav(Dir::Down) => Input::Down,
            PadEvent::Accept => Input::Accept,
            PadEvent::Back => Input::Back,
            PadEvent::Menu => Input::Menu,
            PadEvent::Guide => Input::Guide,
        };
        self.step(input, library, activity)
    }

    /// A click on a node of the view: a tile (focus, or the primary action
    /// when it already has it), a tab, `Gestionar` or one of the two buttons.
    pub fn on_click(
        &mut self,
        key: celestina_ui::Key,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let ids = self.ids(library, activity);
        if let Some(index) = (0..ids.len()).find(|i| tile_key(*i) == key) {
            self.zone = Zone::Shelf;
            if index == self.focused(&ids) {
                return self.step(Input::Accept, library, activity);
            }
            self.focus_tile(index, &ids);
            return None;
        }
        if let Some(tab) = Tab::ALL.into_iter().find(|t| tab_key(*t) == key) {
            self.zone = Zone::Top(TopItem::Tab(tab));
            self.select_tab(tab);
            return None;
        }
        if key == manage_key() {
            return Some(ConsoleAction::Manage);
        }
        let id = ids.get(self.focused(&ids))?;
        if key == primary_key() {
            Some(primary_action(activity, id))
        } else if key == secondary_key() {
            Some(secondary_action(activity, id))
        } else {
            None
        }
    }

    fn ids(&self, library: &Library, activity: &Activity) -> Vec<ProgramId> {
        shelf(library, activity, self.tab)
            .into_iter()
            .map(|p| p.program.id.clone())
            .collect()
    }

    fn focus_tile(&mut self, index: usize, ids: &[ProgramId]) {
        let now = ids.get(index).cloned();
        if now != self.focus_id {
            self.previous = self
                .focus_id
                .clone()
                .or_else(|| ids.get(self.focus).cloned());
            self.focus = index;
            self.focus_id = now;
        }
    }

    fn select_tab(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.focus = 0;
            self.focus_id = None;
            self.previous = None;
        }
    }

    fn step(
        &mut self,
        input: Input,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let ids = self.ids(library, activity);
        let at = self.focused(&ids);
        let focused = ids.get(at);
        match (input, self.zone) {
            (Input::Guide, _) => None,
            (Input::Back, _) => Some(ConsoleAction::Manage),
            (Input::Menu, _) => focused.map(|id| ConsoleAction::Options(id.clone())),
            (Input::Left, Zone::Shelf) => {
                self.focus_tile(at.saturating_sub(1), &ids);
                None
            }
            (Input::Right, Zone::Shelf) => {
                self.focus_tile((at + 1).min(ids.len().saturating_sub(1)), &ids);
                None
            }
            (Input::Up, Zone::Shelf) => {
                self.zone = Zone::Top(TopItem::Tab(self.tab));
                None
            }
            (Input::Down, Zone::Shelf) => None,
            (Input::Accept, Zone::Shelf) => focused.map(|id| primary_action(activity, id)),
            (Input::Left | Input::Right, Zone::Top(item)) => {
                let item = item.at(if input == Input::Left { -1 } else { 1 });
                self.zone = Zone::Top(item);
                if let TopItem::Tab(tab) = item {
                    self.select_tab(tab);
                }
                None
            }
            (Input::Down, Zone::Top(_)) => {
                if !ids.is_empty() {
                    self.zone = Zone::Shelf;
                }
                None
            }
            (Input::Up, Zone::Top(_)) => None,
            (Input::Accept, Zone::Top(TopItem::Manage)) => Some(ConsoleAction::Manage),
            (Input::Accept, Zone::Top(TopItem::Tab(_))) => {
                if !ids.is_empty() {
                    self.zone = Zone::Shelf;
                }
                None
            }
        }
    }
}
