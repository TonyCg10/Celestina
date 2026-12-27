//! The tab rows of the sidebar and the context menu of a tab, a pin or a space chip.

use berilo_core::{Profile, Tab, TabId, TabState};
use celestina_app::{
    controls::{icon_button, Label},
    Key, MenuIcon, MenuItem, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, ButtonMask, PointerSpec, View};

use super::{
    centred, glyph, k_close, k_tab, line, Effect, Held, MenuAction, Ui, ICON_SIZE, TAB_RADIUS,
};
use crate::{copy, prefs_ui::current};

/// Opacity of a sleeping tab's row, tile or pin.
pub(super) const SLEEPING: f32 = 0.55;
const CLOSE_SIZE: f32 = 24.0;

/// What a tab shows as its title.
pub fn title_of(tab: &Tab) -> String {
    if super::home::is_blank_url(&tab.url) {
        return copy::HOME.to_owned();
    }
    if !tab.title.is_empty() {
        return tab.title.clone();
    }
    super::display_host(&tab.url)
}

pub fn row_spec() -> PointerSpec {
    PointerSpec {
        buttons: ButtonMask::LEFT | ButtonMask::RIGHT | ButtonMask::MIDDLE,
        ..PointerSpec::default()
    }
}

/// One row of 36 px: icon, title, the sound or crash mark and the close
/// button. A `lifted` row (dragged) is filled and has no button.
pub fn tab_row(
    ui: &Ui,
    profile: &Profile,
    id: TabId,
    lifted: bool,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let tab = profile.tab(id)?;
    let key = k_tab(id);
    let selected = ui.active == Some(id);
    let hovered = ui.hover == Some(key) || ui.hover == Some(k_close(id));
    let plate = if hovered || lifted {
        Some(Role::RowHover)
    } else {
        None
    };
    let mut row = centred(view::row(Key::indexed("tab-plate", id.0)))
        .grow()
        .radius(TAB_RADIUS)
        .padding_xy(10.0, 0.0) // style: allow off the spacing ladder
        .gap(cx.theme.spacing.sm)
        .child(super::favicons::tab_icon(
            ui,
            Key::named("tab-icon"),
            tab,
            super::favicons::ROW_FAVICON,
        ));
    if selected {
        row = current(row, TAB_RADIUS);
    } else if let Some(role) = plate {
        row = row.fill(role);
    }
    let room = ui.inner_width(cx.theme) - 20.0 - 2.0 * 8.0 - ICON_SIZE - CLOSE_SIZE;
    let ink = if selected { Role::TextHi } else { Role::TextLo };
    let mut title = view::row(Key::named("tab-title")).grow();
    title = title.child(line(
        Key::named("tab-text"),
        &title_of(tab),
        room,
        cx.theme.type_scale.row_secondary,
        Weight::Regular,
        ink,
    ));
    row = row.child(title);
    if tab.audio {
        row = row.child(glyph(Key::named("tab-audio"), "music", 16.0, Role::Accent));
    }
    if let Some(icon) = ui.live_icon(id) {
        row = row.child(glyph(
            Key::indexed("tab-live", id.0),
            icon,
            16.0,
            Role::Accent,
        ));
    }
    if ui.is_waiting(id) {
        row = row.child(glyph(
            Key::indexed("tab-waiting", id.0),
            "info",
            16.0,
            Role::Accent,
        ));
    }
    if tab.state == TabState::Crashed {
        row = row.child(glyph(
            Key::named("tab-crashed"),
            "circle-alert",
            16.0,
            Role::Danger,
        ));
    }
    if (hovered || selected) && !lifted {
        row = row.child(
            icon_button(k_close(id), "x", Label::new(copy::CLOSE_TAB), true, cx)
                .size(CLOSE_SIZE, CLOSE_SIZE),
        );
    }
    if tab.state == TabState::Sleeping && !selected {
        row = row.opacity(SLEEPING);
    }
    Some(
        view::pointer_area(key, super::list::list_row_spec())
            .height(ui.tab_row_height())
            .child(row),
    )
}

pub(super) fn item(label: &str, icon: &'static str) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        icon: Some(MenuIcon::Semantic(icon)),
        ..MenuItem::default()
    }
}

/// A menu and what each item does, listed depth first as the toolkit counts
/// them (a row, then its submenu's); `None` for a row that opens a submenu.
pub struct Menu {
    pub items: Vec<MenuItem>,
    pub actions: Vec<Option<MenuAction>>,
}

impl Menu {
    pub(super) fn new() -> Self {
        Menu {
            items: Vec::new(),
            actions: Vec::new(),
        }
    }

    pub(super) fn push(&mut self, item: MenuItem, action: MenuAction) {
        self.items.push(item);
        self.actions.push(Some(action));
    }

    /// A row that is never picked: a separator or a section caption.
    pub(super) fn inert(&mut self, item: MenuItem) {
        self.items.push(item);
        self.actions.push(None);
    }

    /// A row opening `rows` beside it; nothing when there are none.
    pub(super) fn submenu(&mut self, mut parent: MenuItem, rows: Vec<(MenuItem, MenuAction)>) {
        if rows.is_empty() {
            return;
        }
        let (items, actions): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        parent.submenu = items;
        self.inert(parent);
        self.actions.extend(actions.into_iter().map(Some));
    }
}

/// The menu of a tab: close, sleep, duplicate, move to a space, pin.
pub fn tab_menu(profile: &Profile, id: TabId) -> Menu {
    let mut menu = Menu::new();
    menu.push(item(copy::MENU_CLOSE, "x"), MenuAction::CloseTab(id));
    menu.push(item(copy::MENU_SLEEP, "moon"), MenuAction::SleepTab(id));
    menu.push(
        item(copy::MENU_DUPLICATE, "copy"),
        MenuAction::Duplicate(id),
    );
    let here = profile.space_of(id);
    let targets: Vec<&berilo_core::Space> = profile
        .spaces
        .iter()
        .filter(|s| Some(s.id) != here)
        .collect();
    menu.submenu(
        item(copy::MENU_MOVE_TO_SPACE, "folder"),
        targets
            .iter()
            .map(|s| {
                (
                    item(&s.name, known_icon(&s.icon)),
                    MenuAction::MoveTo(id, s.id),
                )
            })
            .collect(),
    );
    if here.is_some() {
        menu.push(item(copy::MENU_PIN, "pin"), MenuAction::Pin(id));
    } else {
        menu.push(item(copy::MENU_UNPIN, "pin"), MenuAction::Unpin(id));
    }
    menu
}

/// A space's icon is a stored string and the toolkit takes `'static` names:
/// only the dialog's icons resolve, any other is a folder.
pub fn known_icon(name: &str) -> &'static str {
    super::space_dialog::ICONS
        .iter()
        .copied()
        .find(|i| *i == name)
        .unwrap_or("folder")
}

impl Ui {
    /// The menu of a right click: a tab's at the pointer, a space chip's
    /// under the chip.
    pub(crate) fn open_menu(&mut self, anchor: Key, held: Held, profile: &Profile) -> Vec<Effect> {
        match held {
            Held::Tab(id) | Held::Pin(id) => {
                let menu = tab_menu(profile, id);
                self.menu = Some(menu.actions);
                vec![Effect::Menu(anchor, menu.items)]
            }
            Held::Chip(id) => self.dropdown(anchor, super::spaces::space_menu(profile, id)),
        }
    }

    /// Opens `menu` under `anchor`.
    pub(crate) fn dropdown(&mut self, anchor: Key, menu: Menu) -> Vec<Effect> {
        self.menu = Some(menu.actions);
        vec![Effect::Dropdown(anchor, menu.items)]
    }
}
