//! The top bar: the tabs from the corner inset, then the plus, a divider and the
//! undo, redo, find and save buttons (spec "Window").

use celestina_app::{
    controls::{tool_button, Label},
    ViewCx,
};
use celestina_app_kit::size::corner_inset;
use celestina_paint::Role;
use celestina_tokens::generated::border;
use celestina_ui::{view, Key, View};
use taffy::AlignItems;

use crate::{
    copy,
    tabs::{strip_view, Strip, Tabs},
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
    corner_inset(theme.metrics.radius.window)
}

/// How wide the strip may be in a window `width` px wide whose bar ends sit
/// `inset` from its edges, whose nodes sit `gap` apart and whose buttons are
/// `button` px round.
pub fn strip_room(width: f32, inset: f32, gap: f32, button: f32) -> f32 {
    let fixed = BUTTONS * button + border::HAIRLINE;
    let gaps = BUTTONS + 1.0;
    (width - 2.0 * inset - fixed - gaps * gap).max(0.0)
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
    let gap = cx.theme.spacing.sm;
    let strip = Strip::of(
        tabs.list().len(),
        strip_room(cx.size.0, inset, gap, cx.theme.control.capsule_height),
        gap,
    );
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
        .height(cx.theme.metrics.title_band)
        .padding_xy(inset, 0.0)
        .gap(gap)
        .child(strip_view(cx, tabs, &strip))
        .child(tool_button(
            key_of(Action::NewTab),
            "plus",
            new_tab,
            false,
            true,
            cx,
        ))
        .child(divider)
        .child(tool_button(
            key_of(Action::Undo),
            "undo",
            undo,
            false,
            bar.can_undo,
            cx,
        ))
        .child(tool_button(
            key_of(Action::Redo),
            "redo",
            redo,
            false,
            bar.can_redo,
            cx,
        ))
        .child(tinted(
            tool_button(key_of(Action::Find), "search", find, false, bar.editing, cx),
            find_ink,
        ))
        .child(tinted(
            tool_button(
                key_of(Action::Save),
                "save",
                save,
                false,
                bar.can_save(),
                cx,
            ),
            save_ink,
        ));
    row.style.align_items = AlignItems::CENTER;
    row
}
