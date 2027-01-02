//! The right-click menu of a page: rows for the link, image, selection or text field under the
//! pointer, or for the page itself.

use berilo_core::{tab::is_restorable_url, Profile, ProfileId, SpaceId};
use berilo_engine::{EditCommand, PageMenu, ViewId};
use berilo_phone::{address, Device};
use celestina_app::MenuItem;

use super::{
    settings::engine_label,
    tabs::{item, known_icon, Menu},
    MenuAction, Shortcut, Ui,
};
use crate::copy;
use crate::prefs::ShortcutId;

/// Characters of the selection its search row shows.
const SEARCH_SHOWN: usize = 24;

/// What a row of the page's menu does. Addresses come from the page: the
/// ones here that open or save are web addresses.
#[derive(Clone, Debug, PartialEq)]
pub enum PageAction {
    Back,
    Forward,
    Reload,
    Print,
    /// Move the page's video to the floating window.
    Float,
    /// List the page's images to download them.
    Images,
    /// Forget the paginator picked for this page.
    ForgetPager,
    /// Take a picture of the whole page and show it in Selenita.
    Capture,
    /// Open in a new tab behind the shown one.
    Open(String),
    OpenInSpace(String, SpaceId),
    OpenInProfile(String, ProfileId),
    /// Search this text in a new tab.
    Search(String),
    /// Search this text in a glance.
    SearchGlance(String),
    /// Put this text on the clipboard.
    CopyText(String),
    SaveImage(String),
    CopyImage(String),
    /// Put an address on the phone's clipboard; `None`: no phone is there.
    SendAddress(String, Option<Device>),
    /// Send an image to the phone as a file.
    SendImage(String, Option<Device>),
    Edit(EditCommand),
    Paste,
}

/// The label of a fixed editing key.
fn ctrl(letter: char) -> String {
    copy::KEY_NAMES.ctrl_label(letter)
}

/// Whether Berilo opens `url` from a page's menu.
fn is_web(url: &str) -> bool {
    is_restorable_url(url) && !url.eq_ignore_ascii_case("about:blank")
}

fn plain(label: &str) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        ..MenuItem::default()
    }
}

fn keyed(mut item: MenuItem, key: &str) -> MenuItem {
    item.key = Some(key.to_owned());
    item
}

fn enabled(mut item: MenuItem, on: bool) -> MenuItem {
    item.enabled = on;
    item
}

/// One line of `text`, cut to [`SEARCH_SHOWN`] characters.
fn shortened(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= SEARCH_SHOWN {
        return line;
    }
    let cut: String = line.chars().take(SEARCH_SHOWN - 1).collect();
    format!("{}…", cut.trim_end())
}

struct Rows {
    menu: Menu,
    view: ViewId,
}

impl Rows {
    fn push(&mut self, item: MenuItem, action: PageAction) {
        self.menu.push(item, MenuAction::Page(self.view, action));
    }

    /// The "send to phone" row of `url`, with a submenu when there are
    /// several phones; no row for an address that may not leave.
    fn send(
        &mut self,
        label: &str,
        url: &str,
        phones: &[Device],
        act: fn(String, Option<Device>) -> PageAction,
    ) {
        if address(url).is_none() {
            return;
        }
        let row = item(label, "phone");
        if phones.len() < 2 {
            self.push(row, act(url.to_owned(), phones.first().cloned()));
            return;
        }
        let view = self.view;
        let rows = phones
            .iter()
            .map(|phone| {
                let action = act(url.to_owned(), Some(phone.clone()));
                (
                    item(&copy::phone_send_to(&phone.name), "phone"),
                    MenuAction::Page(view, action),
                )
            })
            .collect();
        self.menu.submenu(row, rows);
    }

    fn group(&mut self) {
        if !self.menu.items.is_empty() {
            self.menu.inert(MenuItem::separator());
        }
    }
}

impl Ui {
    /// The menu of a right click on the page `view`; its rows are kept for
    /// the pick. `phones` are the connected ones.
    pub fn page_menu(
        &mut self,
        view: ViewId,
        under: PageMenu,
        profile: &Profile,
        phones: &[Device],
    ) -> Vec<MenuItem> {
        let mut rows = Rows {
            menu: Menu::new(),
            view,
        };
        // A link with no web address (mailto:) can only be copied; a script
        // in one is no address.
        let link = under.link.filter(|l| {
            !l.trim_start()
                .to_ascii_lowercase()
                .starts_with("javascript:")
        });
        let on_page = link.is_none()
            && under.image.is_none()
            && under.edit.is_none()
            && under.selection.trim().is_empty();
        if let Some(link) = &link {
            self.link_rows(&mut rows, link, profile, phones);
        }
        if let Some(image) = under.image {
            image_rows(&mut rows, image, phones);
        }
        if let Some(edit) = under.edit {
            rows.group();
            rows.push(
                enabled(
                    keyed(item(copy::PAGE_CUT, "scissors"), &ctrl('x')),
                    edit.cut,
                ),
                PageAction::Edit(EditCommand::Cut),
            );
            rows.push(
                enabled(keyed(item(copy::PAGE_COPY, "copy"), &ctrl('c')), edit.copy),
                PageAction::Edit(EditCommand::Copy),
            );
            rows.push(
                keyed(item(copy::PAGE_PASTE, "clipboard-paste"), &ctrl('v')),
                PageAction::Paste,
            );
            rows.menu.inert(MenuItem::separator());
            rows.push(
                enabled(
                    keyed(plain(copy::PAGE_SELECT_ALL), &ctrl('a')),
                    edit.select_all,
                ),
                PageAction::Edit(EditCommand::SelectAll),
            );
        } else if !under.selection.trim().is_empty() {
            rows.group();
            rows.push(
                keyed(item(copy::PAGE_COPY, "copy"), &ctrl('c')),
                PageAction::Edit(EditCommand::Copy),
            );
            let values = self.settings_values();
            let engine = engine_label(values, &values.engine);
            let label = copy::page_search(&shortened(&under.selection), engine);
            let text = under.selection;
            rows.push(item(&label, "search"), PageAction::Search(text.clone()));
            rows.push(
                item(copy::PAGE_SEARCH_GLANCE, "app-window"),
                PageAction::SearchGlance(text),
            );
        }
        if link.is_some() || on_page {
            self.page_rows(&mut rows, on_page, profile, phones);
        }
        let Menu { items, actions } = rows.menu;
        self.menu = Some(actions);
        items
    }

    fn link_rows(&self, rows: &mut Rows, link: &str, profile: &Profile, phones: &[Device]) {
        if is_web(link) {
            rows.push(
                keyed(
                    item(copy::PAGE_OPEN_LINK, "app-window"),
                    copy::PAGE_MIDDLE_CLICK,
                ),
                PageAction::Open(link.to_owned()),
            );
            let view = rows.view;
            let act = |action| MenuAction::Page(view, action);
            let here = self.space();
            rows.menu.submenu(
                item(copy::PAGE_OPEN_IN_SPACE, "folder"),
                profile
                    .spaces
                    .iter()
                    .filter(|s| s.id != here)
                    .map(|s| {
                        (
                            item(&s.name, known_icon(&s.icon)),
                            act(PageAction::OpenInSpace(link.to_owned(), s.id)),
                        )
                    })
                    .collect(),
            );
            rows.menu.submenu(
                item(copy::PAGE_OPEN_IN_PROFILE, "globe"),
                self.profiles
                    .iter()
                    .filter(|p| p.id != self.current)
                    .map(|p| {
                        (
                            plain(&p.name),
                            act(PageAction::OpenInProfile(link.to_owned(), p.id.clone())),
                        )
                    })
                    .collect(),
            );
            rows.group();
        }
        rows.push(
            item(copy::PAGE_COPY_LINK, "copy"),
            PageAction::CopyText(link.to_owned()),
        );
        if address(link).is_some() {
            rows.group();
            rows.send(copy::PAGE_SEND_LINK, link, phones, PageAction::SendAddress);
        }
    }

    fn page_rows(&self, rows: &mut Rows, on_page: bool, profile: &Profile, phones: &[Device]) {
        rows.group();
        if on_page && super::address::floats(self) == Some(false) {
            let row = item(copy::FLOAT_ASK_ROW, "picture-in-picture-2");
            rows.push(row, PageAction::Float);
        }
        let (back, forward) = self.history;
        let keyed_as = |mut row: MenuItem, action: Shortcut| {
            row.key = copy::KEY_NAMES.label(action.page_combo(self.settings_values()));
            row
        };
        rows.push(
            enabled(
                keyed_as(item(copy::PAGE_BACK, "chevron-left"), Shortcut::Back),
                back,
            ),
            PageAction::Back,
        );
        if on_page {
            rows.push(
                enabled(
                    keyed_as(item(copy::PAGE_FORWARD, "chevron-right"), Shortcut::Forward),
                    forward,
                ),
                PageAction::Forward,
            );
        }
        rows.push(
            keyed_as(item(copy::PAGE_RELOAD, "view-refresh"), Shortcut::Reload),
            PageAction::Reload,
        );
        if !on_page {
            return;
        }
        rows.menu.inert(MenuItem::separator());
        if let Some(url) = self.active_url(profile) {
            rows.send(copy::PAGE_SEND_PAGE, url, phones, PageAction::SendAddress);
        }
        if self.active_url(profile).is_some_and(is_web) {
            rows.push(item(copy::PAGE_IMAGES, "images"), PageAction::Images);
            rows.push(item(copy::PAGE_CAPTURE, "camera"), PageAction::Capture);
        }
        if self.web.pager_kept {
            rows.push(
                item(copy::PAGE_FORGET_PAGER, "rotate-ccw"),
                PageAction::ForgetPager,
            );
        }
        let mut print = item(copy::PAGE_PRINT, "printer");
        print.key = self.key_label(ShortcutId::Print);
        rows.push(print, PageAction::Print);
        if let Some(url) = self.active_url(profile).filter(|url| is_web(url)) {
            let url = url.to_owned();
            rows.push(item(copy::PAGE_COPY_URL, "copy"), PageAction::CopyText(url));
        }
    }
}

fn image_rows(rows: &mut Rows, image: String, phones: &[Device]) {
    rows.group();
    let web = is_web(&image);
    if web {
        rows.push(
            item(copy::PAGE_OPEN_IMAGE, "app-window"),
            PageAction::Open(image.clone()),
        );
        rows.push(
            item(copy::PAGE_SAVE_IMAGE, "folder-down"),
            PageAction::SaveImage(image.clone()),
        );
    }
    rows.push(
        item(copy::PAGE_COPY_IMAGE, "image"),
        PageAction::CopyImage(image.clone()),
    );
    if web {
        rows.push(
            item(copy::PAGE_COPY_IMAGE_URL, "link"),
            PageAction::CopyText(image.clone()),
        );
        if address(&image).is_some() {
            rows.group();
            rows.send(copy::PAGE_SEND_IMAGE, &image, phones, PageAction::SendImage);
        }
    }
}

#[cfg(test)]
mod tests {
    use berilo_engine::EditState;
    use celestina_app::MenuItemKind;

    use super::*;

    const VIEW: ViewId = ViewId(7);

    fn labels(under: PageMenu) -> (Vec<String>, Vec<Option<MenuAction>>) {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let mut ui = Ui::new(&profile);
        let items = ui.page_menu(VIEW, under, &profile, &[]);
        let shown = items
            .iter()
            .filter(|i| i.kind != MenuItemKind::Separator)
            .map(|i| i.label.clone())
            .collect();
        let counted: usize = items.iter().map(|i| 1 + i.submenu.len()).sum();
        let actions = ui.menu.take().unwrap_or_default();
        assert_eq!(counted, actions.len(), "each row has its slot");
        (shown, actions)
    }

    #[test]
    fn the_page_itself_offers_moving_printing_and_reloading() {
        let (shown, _) = labels(PageMenu::default());
        assert_eq!(
            shown[..4],
            [
                copy::PAGE_BACK,
                copy::PAGE_FORWARD,
                copy::PAGE_RELOAD,
                copy::PAGE_PRINT
            ]
        );
    }

    #[test]
    fn the_history_and_reload_rows_name_their_keys_while_free() {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let mut ui = Ui::new(&profile);
        let keys = |ui: &mut Ui| {
            let items = ui.page_menu(VIEW, PageMenu::default(), &profile, &[]);
            let keys = items.into_iter().take(3).map(|i| i.key);
            keys.collect::<Vec<_>>()
        };
        let named = |k: &str| Some(k.to_owned());
        let all = [named("Alt+←"), named("Alt+→"), named("Ctrl+R")];
        assert_eq!(keys(&mut ui), all);
        let mut values = ui.settings_values().clone();
        let reload = Shortcut::Reload.page_combo(&values);
        assert_eq!(values.set_combo(ShortcutId::Print, reload), Ok(()));
        ui.set_settings_values(values);
        assert_eq!(keys(&mut ui)[2], None);
    }

    #[test]
    fn a_video_that_can_float_has_its_row() {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let mut ui = Ui::new(&profile);
        ui.web.floatable = true;
        let items = ui.page_menu(VIEW, PageMenu::default(), &profile, &[]);
        assert_eq!(items[0].label, copy::FLOAT_ASK_ROW);
        let actions = ui.menu.take().unwrap_or_default();
        assert_eq!(actions[0], Some(MenuAction::Page(VIEW, PageAction::Float)));
    }

    #[test]
    fn a_remembered_paginator_has_its_row() {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let mut ui = Ui::new(&profile);
        let offered = |ui: &mut Ui| {
            let items = ui.page_menu(VIEW, PageMenu::default(), &profile, &[]);
            items.iter().any(|i| i.label == copy::PAGE_FORGET_PAGER)
        };
        assert!(!offered(&mut ui));
        ui.web.pager_kept = true;
        assert!(offered(&mut ui));
    }

    #[test]
    fn only_a_web_link_opens() {
        let link = |url: &str| PageMenu {
            link: Some(url.to_owned()),
            ..PageMenu::default()
        };
        let (shown, actions) = labels(link("https://a.example/x"));
        assert_eq!(shown[0], copy::PAGE_OPEN_LINK);
        assert!(actions.contains(&Some(MenuAction::Page(
            VIEW,
            PageAction::Open("https://a.example/x".to_owned())
        ))));
        for refused in ["file:///etc/passwd", "mailto:a@b.example", "about:blank"] {
            let (shown, _) = labels(link(refused));
            assert_eq!(shown[0], copy::PAGE_COPY_LINK, "{refused}");
        }
        let (shown, _) = labels(link(" JavaScript:alert(1)"));
        assert_eq!(shown[0], copy::PAGE_BACK, "a script is no address");
    }

    #[test]
    fn an_image_that_is_no_web_address_is_only_copied() {
        let (shown, _) = labels(PageMenu {
            image: Some("data:image/png;base64,AA".to_owned()),
            ..PageMenu::default()
        });
        assert_eq!(shown, [copy::PAGE_COPY_IMAGE]);
    }

    #[test]
    fn a_selection_is_searched_whole_and_shown_short() {
        let text = "a phrase\nmuch longer than the row";
        let (shown, actions) = labels(PageMenu {
            selection: text.to_owned(),
            ..PageMenu::default()
        });
        assert_eq!(
            shown[1],
            copy::page_search("a phrase much longer th…", "DuckDuckGo")
        );
        assert_eq!(
            actions[1],
            Some(MenuAction::Page(VIEW, PageAction::Search(text.to_owned())))
        );
        assert_eq!(shown[2], copy::PAGE_SEARCH_GLANCE);
        assert_eq!(
            actions[2],
            Some(MenuAction::Page(
                VIEW,
                PageAction::SearchGlance(text.to_owned())
            ))
        );
    }

    #[test]
    fn a_phone_row_names_its_phone_and_two_open_a_submenu() {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let phone = |name: &str| Device::new(name.to_lowercase(), name);
        let image = |url: &str| PageMenu {
            image: Some(url.to_owned()),
            ..PageMenu::default()
        };
        let mut ui = Ui::new(&profile);
        let mut sent = |url: &str, phones: &[Device]| {
            let items = ui.page_menu(VIEW, image(url), &profile, phones);
            let row = items.into_iter().find(|i| i.label == copy::PAGE_SEND_IMAGE);
            (row, ui.menu.take().unwrap_or_default())
        };
        let url = "https://a.example/a.png";
        for (phones, to) in [(vec![], None), (vec![phone("Pixel")], Some(phone("Pixel")))] {
            let (row, actions) = sent(url, &phones);
            assert!(row.is_some_and(|r| r.submenu.is_empty()));
            let want = PageAction::SendImage(url.to_owned(), to);
            assert!(actions.contains(&Some(MenuAction::Page(VIEW, want))));
        }
        let (row, actions) = sent(url, &[phone("Pixel"), phone("Tablet")]);
        let names: Vec<String> = row
            .map(|r| r.submenu.into_iter().map(|i| i.label).collect())
            .unwrap_or_default();
        assert_eq!(names, ["Enviar a Pixel", "Enviar a Tablet"]);
        let want = PageAction::SendImage(url.to_owned(), Some(phone("Tablet")));
        assert!(actions.contains(&Some(MenuAction::Page(VIEW, want))));
        let (row, _) = sent("https://u:p@a.example/a.png", &[phone("Pixel")]);
        assert!(row.is_none(), "credentials never leave");
    }

    #[test]
    fn a_field_dims_the_edits_it_does_not_take() {
        let mut profile = Profile::new(ProfileId("p".into()), "P");
        profile.add_space("Uno", "folder");
        let items = Ui::new(&profile).page_menu(
            VIEW,
            PageMenu {
                edit: Some(EditState {
                    cut: false,
                    copy: false,
                    select_all: true,
                }),
                ..PageMenu::default()
            },
            &profile,
            &[],
        );
        let on: Vec<bool> = items
            .iter()
            .filter(|i| i.kind != MenuItemKind::Separator)
            .map(|i| i.enabled)
            .collect();
        assert_eq!(on, [false, false, true, true]);
    }
}
