//! Translation in the interface: the address bar's button while the page in front can be translated, and the
//! menu a language is picked from. The card and the rules are `berilo-web`'s.

use berilo_copy as copy;
use berilo_translate::Lang;
use celestina_app::{
    controls::{icon_button, Label},
    Key, MenuItem, MenuItemKind, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::View;

use super::{address::BUTTON, tabs::Menu, Effect, MenuAction, Ui};
use crate::web::translate_card::Slot;

/// Languages a menu shows at once: menus do not scroll, so the rest wait in
/// submenus.
const MENU_MOST: usize = 12;

pub fn k_translate() -> Key {
    Key::named("address-translate")
}

/// Whether the button of the page in front is lit; `None` without a button.
pub(super) fn lit(ui: &Ui) -> Option<bool> {
    let front = ui.active?;
    let pages = &ui.web.translate;
    pages.iter().find(|(tab, _)| *tab == front).map(|p| p.1)
}

pub(super) fn translate_button(lit: bool, cx: &ViewCx<'_>) -> View {
    let says = Label::new(copy::TRANSLATE);
    let mut button = icon_button(k_translate(), "languages", says, true, cx);
    if lit {
        let glyphs = std::mem::take(&mut button.children);
        button.children = glyphs.into_iter().map(|g| g.tint(Role::Accent)).collect();
    }
    button.size(BUTTON, BUTTON)
}

fn language_menu(slot: Slot, now: Option<Lang>, choices: &[Lang]) -> Menu {
    let row = |lang: &Lang| {
        let item = MenuItem {
            label: copy::language_title(lang.code()),
            kind: now.map_or(MenuItemKind::Action, |now| MenuItemKind::Choice {
                current: now == *lang,
            }),
            ..MenuItem::default()
        };
        (item, MenuAction::Language(slot, *lang))
    };
    let mut menu = Menu::new();
    if choices.len() > MENU_MOST {
        let near = [Lang::SPANISH, Lang::ENGLISH];
        for lang in near.iter().filter(|l| choices.contains(l)) {
            let (item, action) = row(lang);
            menu.push(item, action);
        }
        menu.inert(MenuItem::separator());
        for some in choices.chunks(MENU_MOST) {
            let name = |lang: Option<&Lang>| {
                lang.map_or_else(String::new, |l| copy::language_title(l.code()))
            };
            let parent = MenuItem {
                label: copy::languages_between(&name(some.first()), &name(some.last())),
                ..MenuItem::default()
            };
            menu.submenu(parent, some.iter().map(row).collect());
        }
        return menu;
    }
    for (item, action) in choices.iter().map(row) {
        menu.push(item, action);
    }
    menu
}

impl Ui {
    /// Opens the menu of `choices` under `anchor`, `now` marked; what is
    /// picked comes back as [`Effect::Language`].
    pub fn pick_language(
        &mut self,
        anchor: Key,
        slot: Slot,
        now: Option<Lang>,
        choices: &[Lang],
    ) -> Vec<Effect> {
        self.dropdown(anchor, language_menu(slot, now, choices))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_one_row_within_reach() {
        let all: Vec<Lang> = Lang::all().collect();
        let menu = language_menu(Slot::Never, None, &all);
        assert!(menu.items.len() <= MENU_MOST);
        let rows = |items: &[MenuItem]| items.iter().map(|i| 1 + i.submenu.len()).sum::<usize>();
        assert_eq!(rows(&menu.items), menu.actions.len());
        for lang in &all {
            let action = Some(MenuAction::Language(Slot::Never, *lang));
            assert!(menu.actions.contains(&action), "{lang}");
        }
        for item in &menu.items {
            assert!(item.submenu.len() <= MENU_MOST);
        }
    }

    #[test]
    fn the_current_language_is_marked() {
        let now = Some(Lang::ENGLISH);
        let menu = language_menu(Slot::Never, now, &[Lang::ENGLISH, Lang::SPANISH]);
        let marks: Vec<_> = menu.items.iter().map(|i| i.kind).collect();
        let of = |current| MenuItemKind::Choice { current };
        assert_eq!(marks, [of(true), of(false)]);
    }
}
