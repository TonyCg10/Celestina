//! Console state and navigation: tab, focus zone, focused tile, the clock and
//! the cross-fade bookkeeping; keyboard, gamepad and click to [`ConsoleAction`].

use crate::{
    panel_view::panel_hint_key,
    view::{hint_key, Hint},
};
use celestina_app::UiEvent;
use celestina_ui::ListKey;
use pirita_core::{ListSection, ProgramId, RunnerId};

use super::{
    all_hidden,
    cover_search::{CoverSearch, Stage},
    panel::{row_key, Level, Panel},
    panel::{Row, Warning},
    primary_action, secondary_action, shelf,
    view::{
        manage_key, options_key, primary_key, root_key, secondary_key, show_hidden_key, tab_key,
        tile_key,
    },
    ConsoleAction,
};
use pirita_core::activity::{Activity, Live};
use pirita_io::library::Library;
use pirita_io::pad::{Dir, PadEvent};

pub const KEY_RETURN: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_SPACE: u32 = 0x20;
pub const KEY_ESCAPE: u32 = 0xff1b;
pub const KEY_MENU: u32 = 0xff67;
/// With Shift, the Menu key's other spelling.
pub const KEY_F10: u32 = 0xffc7;
pub const KEY_LEFT: u32 = 0xff51;
pub const KEY_UP: u32 = 0xff52;
pub const KEY_RIGHT: u32 = 0xff53;
pub const KEY_DOWN: u32 = 0xff54;

/// The row's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Games,
    Recent,
    Bottles,
    /// Only the hidden programs; there while there are some.
    Hidden,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Games, Tab::Recent, Tab::Bottles, Tab::Hidden];

    /// The tabs the top bar offers for `library`.
    pub fn offered(library: &Library) -> impl Iterator<Item = Tab> {
        let hidden = library
            .programs()
            .iter()
            .any(|p| p.program.hidden_in.contains(&ListSection::Console));
        Tab::ALL
            .into_iter()
            .filter(move |tab| hidden || *tab != Tab::Hidden)
    }
}

/// What the top bar's focus is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopItem {
    Tab(Tab),
    Manage,
}

impl TopItem {
    /// The item `delta` places on in the bar: its tabs, then `Gestionar`,
    /// which the layer over a game has not.
    fn at(self, delta: isize, library: &Library, over: bool) -> TopItem {
        let order: Vec<TopItem> = Tab::offered(library)
            .map(TopItem::Tab)
            .chain((!over).then_some(TopItem::Manage))
            .collect();
        let here = order.iter().position(|i| *i == self).unwrap_or(0);
        let next = here.saturating_add_signed(delta);
        order.get(next).or(order.last()).copied().unwrap_or(self)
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

/// The time of day at `now`, from the second the day began.
pub fn clock_at(now: u64, day_start: u64) -> Clock {
    let since = now.saturating_sub(day_start) % 86_400;
    Clock {
        hour: u8::try_from(since / 3600).unwrap_or(0),
        minute: u8::try_from(since % 3600 / 60).unwrap_or(0),
    }
}

/// The console key an event stands for, if any.
pub fn keysym_of(ev: &UiEvent) -> Option<u32> {
    match ev {
        UiEvent::Key(_, ListKey::Left, _) => Some(KEY_LEFT),
        UiEvent::Key(_, ListKey::Right, _) => Some(KEY_RIGHT),
        UiEvent::Key(_, ListKey::Up, _) => Some(KEY_UP),
        UiEvent::Key(_, ListKey::Down, _) => Some(KEY_DOWN),
        UiEvent::Escape => Some(KEY_ESCAPE),
        UiEvent::Activate(key) if *key == root_key() => Some(KEY_RETURN),
        _ => None,
    }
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
    /// Drawn over a frozen game: no window to manage, and Back goes back to it.
    over: bool,
    panel: Option<Panel>,
    /// The installed runners, as the host read them.
    runners: Vec<RunnerId>,
    /// Scroll not yet turned into a move, in tenths of a logical px.
    scrolled: i32,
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
            over: false,
            panel: None,
            runners: Vec::new(),
            scrolled: 0,
        }
    }

    /// Console mode on the layer over a paused game.
    pub fn over_game(clock: Clock) -> Console {
        Console {
            over: true,
            ..Console::new(clock)
        }
    }

    pub fn over(&self) -> bool {
        self.over
    }

    pub fn panel(&self) -> Option<&Panel> {
        self.panel.as_ref()
    }

    pub fn runners(&self) -> &[RunnerId] {
        &self.runners
    }

    pub fn offer_runners(&mut self, runners: Vec<RunnerId>) {
        self.runners = runners;
    }

    /// The panel's cover search, while it shows one.
    pub fn cover_search_mut(&mut self) -> Option<&mut CoverSearch> {
        match &mut self.panel.as_mut()?.level {
            Level::Cover(search) => Some(search),
            _ => None,
        }
    }

    pub fn cover_search(&self) -> Option<&CoverSearch> {
        match &self.panel.as_ref()?.level {
            Level::Cover(search) => Some(search),
            _ => None,
        }
    }

    /// Shows the cover grid for `id`, searching by `name`; the search's
    /// number, which its answers carry. `None` when the panel is not on `id`.
    pub fn start_cover_search(&mut self, id: &ProgramId, name: &str) -> Option<u64> {
        let panel = self.panel.as_mut().filter(|panel| panel.program == *id)?;
        let mut search = match &panel.level {
            Level::Cover(search) => search.clone(),
            _ => CoverSearch::new(id.clone(), name),
        };
        search.searching(name);
        let seq = search.seq;
        panel.open(Level::Cover(search), 0);
        Some(seq)
    }

    /// The chosen cover is in place: back to the main list.
    pub fn cover_taken(&mut self, id: &ProgramId, activity: &Activity) {
        if let Some(panel) = self.panel.as_mut().filter(|panel| panel.program == *id) {
            if matches!(panel.level, Level::Cover(_)) {
                panel.main_at(&Row::Cover, activity);
            }
        }
    }

    /// Asks before an older runner touches the environment.
    pub fn warn_runner(&mut self, id: &ProgramId, warning: Warning) {
        if let Some(panel) = self.panel.as_mut().filter(|panel| panel.program == *id) {
            panel.open(Level::Warning(warning), 0);
        }
    }

    /// Opens the options of `id`.
    fn open_panel(&mut self, library: &Library, id: ProgramId) -> ConsoleAction {
        self.panel = Some(Panel::of(library, id.clone()));
        ConsoleAction::Options(id)
    }

    /// A press while the panel shows.
    fn panel_step(
        &mut self,
        input: Input,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let over = self.over;
        let panel = self.panel.as_mut()?;
        if library.program(&panel.program).is_none() {
            self.panel = None;
            return None;
        }
        let rows = panel.rows(library, activity, &self.runners, over).len();
        let action = match input {
            Input::Up => {
                panel.moved(0, -1, rows);
                None
            }
            Input::Down => {
                panel.moved(0, 1, rows);
                None
            }
            Input::Left => {
                panel.moved(-1, 0, rows);
                None
            }
            Input::Right => {
                panel.moved(1, 0, rows);
                None
            }
            Input::Accept => panel.accept(library, activity, &self.runners, over),
            Input::Back => {
                if !panel.back(activity) {
                    self.panel = None;
                }
                None
            }
            Input::Menu => {
                self.panel = None;
                None
            }
            Input::Guide => None,
        };
        // Anything that acts on the game itself leaves the panel behind.
        if matches!(
            action,
            Some(
                ConsoleAction::Play(_)
                    | ConsoleAction::PlayWithoutScript(_)
                    | ConsoleAction::Resume(_)
                    | ConsoleAction::GoToGame(_)
                    | ConsoleAction::CloseGame(_)
                    | ConsoleAction::Window(_)
                    | ConsoleAction::MakeLoose(..)
                    | ConsoleAction::SetHidden(..)
            )
        ) {
            self.panel = None;
        }
        action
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

    /// Leaves the hidden tab once `library` has nothing hidden: the host
    /// calls it after the library changes.
    pub fn settle(&mut self, library: &Library) {
        if self.tab == Tab::Hidden && !Tab::offered(library).any(|t| t == Tab::Hidden) {
            self.select_tab(Tab::Games);
            if self.zone == Zone::Top(TopItem::Tab(Tab::Hidden)) {
                self.zone = Zone::Top(TopItem::Tab(Tab::Games));
            }
        }
    }

    /// Puts the focus on the first tile of `"Juegos"`, where the paused game is.
    pub fn show_first(&mut self) {
        self.panel = None;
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

    /// A key or pointer event of the host: `None` when it is not the
    /// console's, else what it asks.
    pub fn on_event(
        &mut self,
        ev: &UiEvent,
        library: &Library,
        activity: &Activity,
    ) -> Option<Option<ConsoleAction>> {
        match (keysym_of(ev), ev) {
            (Some(keysym), _) => Some(self.on_key(keysym, library, activity)),
            (None, UiEvent::Click(key) | UiEvent::Activate(key)) => {
                Some(self.on_click(*key, library, activity))
            }
            (None, UiEvent::Scroll(_, dx, dy)) => Some(self.on_scroll(dx + dy, library, activity)),
            _ => None,
        }
    }

    /// The wheel moves the focus: one move a notch, a touchpad's small steps
    /// added up. Down is the next tile, or the next row of the panel.
    fn on_scroll(
        &mut self,
        by: f32,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        const NOTCH: i32 = 150;
        // Bounded: one event never runs through the whole shelf.
        self.scrolled += (by.clamp(-45.0, 45.0) * 10.0) as i32;
        let (input, spent) = match self.scrolled {
            n if n >= NOTCH => (Input::Right, NOTCH),
            n if n <= -NOTCH => (Input::Left, -NOTCH),
            _ => return None,
        };
        self.scrolled -= spent;
        let input = match (self.panel.is_some(), input) {
            (true, Input::Right) => Input::Down,
            (true, _) => Input::Up,
            (false, _) => {
                self.zone = Zone::Shelf;
                input
            }
        };
        self.step(input, library, activity)
    }

    /// A click on a hint: what its key or pad button would do.
    fn on_hint(
        &mut self,
        hint: Hint,
        library: &Library,
        activity: &Activity,
    ) -> Option<ConsoleAction> {
        let input = match hint {
            Hint::Accept => Input::Accept,
            Hint::Options => Input::Menu,
            Hint::Back => Input::Back,
            Hint::Resume => {
                return activity
                    .paused_last()
                    .map(|id| ConsoleAction::Resume(id.clone()))
            }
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
        let pressed = Hint::ALL.into_iter().find(|hint| {
            key == if self.panel.is_some() {
                panel_hint_key(*hint)
            } else {
                hint_key(*hint)
            }
        });
        if let Some(hint) = pressed {
            return self.on_hint(hint, library, activity);
        }
        if let Some(panel) = self.panel.as_mut() {
            // Only the panel answers while it shows.
            let rows = panel.rows(library, activity, &self.runners, self.over);
            let count = match self.cover_search() {
                Some(CoverSearch {
                    stage: Stage::Choices(grids),
                    ..
                }) => grids.len(),
                Some(CoverSearch {
                    stage: Stage::Offline,
                    ..
                }) => 1,
                _ => rows.len(),
            };
            let index = (0..count).find(|i| row_key(*i) == key)?;
            self.panel.as_mut()?.focus_on(index);
            return self.panel_step(Input::Accept, library, activity);
        }
        if key == show_hidden_key() {
            self.zone = Zone::Shelf;
            return self.step(Input::Accept, library, activity);
        }
        let ids = self.ids(library, activity);
        if let Some(index) = (0..ids.len()).find(|i| tile_key(*i) == key) {
            self.zone = Zone::Shelf;
            if index == self.focused(&ids) {
                return self.step(Input::Accept, library, activity);
            }
            self.focus_tile(index, &ids);
            return None;
        }
        if let Some(tab) = Tab::offered(library).find(|t| tab_key(*t) == key) {
            self.zone = Zone::Top(TopItem::Tab(tab));
            self.select_tab(tab);
            return None;
        }
        if key == manage_key() && !self.over {
            return Some(ConsoleAction::Manage);
        }
        let id = ids.get(self.focused(&ids))?;
        if key == primary_key() {
            Some(primary_action(activity, id))
        } else if key == secondary_key() {
            match secondary_action(activity, id) {
                ConsoleAction::Options(id) => Some(self.open_panel(library, id)),
                other => Some(other),
            }
        } else if key == options_key() {
            Some(self.open_panel(library, id.clone()))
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
        if self.panel.is_some() {
            return self.panel_step(input, library, activity);
        }
        let ids = self.ids(library, activity);
        let at = self.focused(&ids);
        let focused = ids.get(at);
        // An empty shelf whose programs are all hidden holds the button that
        // shows them.
        let offers_hidden =
            ids.is_empty() && self.tab != Tab::Hidden && all_hidden(library, activity).is_some();
        let has_shelf = !ids.is_empty() || offers_hidden;
        match (input, self.zone) {
            (Input::Guide, _) => None,
            // On a game still opening, "back" is "Cancelar".
            (Input::Back, Zone::Shelf)
                if focused.and_then(|id| activity.live_of(id)) == Some(Live::Starting) =>
            {
                focused.cloned().map(ConsoleAction::CloseGame)
            }
            (Input::Back, _) if self.over => Some(ConsoleAction::KeepPlaying),
            (Input::Back, _) => Some(ConsoleAction::Manage),
            (Input::Menu, _) => focused.cloned().map(|id| self.open_panel(library, id)),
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
            (Input::Accept, Zone::Shelf) if offers_hidden => {
                self.select_tab(Tab::Hidden);
                None
            }
            (Input::Accept, Zone::Shelf) => focused.map(|id| primary_action(activity, id)),
            (Input::Left | Input::Right, Zone::Top(item)) => {
                let delta = if input == Input::Left { -1 } else { 1 };
                let item = item.at(delta, library, self.over);
                self.zone = Zone::Top(item);
                if let TopItem::Tab(tab) = item {
                    self.select_tab(tab);
                }
                None
            }
            (Input::Down, Zone::Top(_)) => {
                if has_shelf {
                    self.zone = Zone::Shelf;
                }
                None
            }
            (Input::Up, Zone::Top(_)) => None,
            (Input::Accept, Zone::Top(TopItem::Manage)) => Some(ConsoleAction::Manage),
            (Input::Accept, Zone::Top(TopItem::Tab(_))) => {
                if has_shelf {
                    self.zone = Zone::Shelf;
                }
                None
            }
        }
    }
}
