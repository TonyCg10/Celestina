//! The top bar: the tabs from the corner inset, then the plus, a divider and the
//! undo, redo, find and save buttons (spec "Window").

use celestina_app::{
    controls::{icon_button, Label},
    ViewCx,
};
use celestina_app_kit::size::corner_inset;
use celestina_paint::Role;
use celestina_tokens::generated::{border, control, spacing};
use celestina_ui::{view, Key, View};
use taffy::AlignItems;

use crate::{
    copy,
    tabs::{strip_view, Strip, Tabs, TAB_GAP},
};

/// The divider after the plus: 1 by 18. Token candidate.
const DIVIDER_HEIGHT: f32 = 18.0;
/// The buttons after the strip: the plus, undo, redo, find and save.
const BUTTONS: f32 = 5.0;

/// What a button of the bar asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewTab,
    Undo,
    Redo,
    Find,
    Save,
}

const KEYED: [(&str, Action); 5] = [
    ("grafita-new-tab", Action::NewTab),
    ("grafita-undo", Action::Undo),
    ("grafita-redo", Action::Redo),
    ("grafita-find", Action::Find),
    ("grafita-save", Action::Save),
];

fn key_of(action: Action) -> Key {
    KEYED
        .iter()
        .find(|(_, a)| *a == action)
        .map_or(Key::STALE, |(name, _)| Key::named(name))
}

impl Action {
    /// The button keyed `key`.
    pub fn of(key: Key) -> Option<Action> {
        KEYED
            .iter()
            .find(|(name, _)| Key::named(name) == key)
            .map(|(_, action)| *action)
    }
}

/// What the bar shows besides the tabs.
#[derive(Clone, Copy, Debug)]
pub struct Bar {
    /// The active tab shows an editor: find works.
    pub editing: bool,
    /// The active document has a change to take back, or one taken back.
    pub can_undo: bool,
    pub can_redo: bool,
    pub find_open: bool,
    pub dirty: bool,
    pub saving: bool,
}

impl Bar {
    /// Saving is possible: there is something to save and no save is under way.
    pub fn can_save(&self) -> bool {
        self.dirty && !self.saving
    }
}

/// How far the bar's ends sit from the window's edge: they clear the corner arc.
fn inset(theme: &celestina_paint::Theme) -> f32 {
    corner_inset(theme.material.radius_window)
}

/// How wide the strip may be in a window `width` px wide whose bar ends sit
/// `inset` from its edges.
pub fn strip_room(width: f32, inset: f32) -> f32 {
    let fixed = BUTTONS * control::ICON_BUTTON_SIZE + border::HAIRLINE;
    let gaps = BUTTONS + 1.0;
    (width - 2.0 * inset - fixed - gaps * TAB_GAP).max(0.0)
}

/// The icon of an icon button, in `role`.
fn tinted(mut button: View, role: Role) -> View {
    if !button.children.is_empty() {
        let icon = button.children.remove(0).tint(role);
        button.children.insert(0, icon);
    }
    button
}

/// The bar of a window of `cx.size`.
pub fn view(cx: &ViewCx<'_>, tabs: &Tabs, bar: Bar) -> View {
    let inset = inset(cx.theme);
    let strip = Strip::of(tabs.list().len(), strip_room(cx.size.0, inset));
    let new_tab = Label::new(copy::NEW_TAB).key(copy::KEY_NEW_TAB);
    let undo = Label::new(copy::UNDO).key(copy::KEY_UNDO);
    let redo = Label::new(copy::REDO).key(copy::KEY_REDO);
    let find = Label::new(copy::FIND).key(copy::KEY_FIND);
    let save = if bar.saving {
        Label::new(copy::SAVING).key(copy::KEY_SAVE)
    } else {
        Label::new(copy::SAVE).key(copy::KEY_SAVE)
    };
    let find_ink = if bar.find_open {
        Role::AccentLink
    } else {
        Role::TextHi
    };
    let save_ink = if bar.dirty {
        Role::AccentLink
    } else {
        Role::TextHi
    };
    let divider = view::col(Key::named("grafita-divider"))
        .size(border::HAIRLINE, DIVIDER_HEIGHT)
        .fill(Role::Divider);
    let mut row = view::row(Key::named("grafita-topbar"))
        .height(spacing::TOP_BAR_HEIGHT)
        .padding_xy(inset, 0.0)
        .gap(TAB_GAP)
        .child(strip_view(cx, tabs, &strip))
        .child(icon_button(
            key_of(Action::NewTab),
            "plus",
            new_tab,
            true,
            cx,
        ))
        .child(divider)
        .child(icon_button(
            key_of(Action::Undo),
            "undo",
            undo,
            bar.can_undo,
            cx,
        ))
        .child(icon_button(
            key_of(Action::Redo),
            "redo",
            redo,
            bar.can_redo,
            cx,
        ))
        .child(tinted(
            icon_button(key_of(Action::Find), "search", find, bar.editing, cx),
            find_ink,
        ))
        .child(tinted(
            icon_button(key_of(Action::Save), "save", save, bar.can_save(), cx),
            save_ink,
        ));
    row.style.align_items = AlignItems::CENTER;
    row
}
