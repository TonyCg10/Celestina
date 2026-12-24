//! The side list: the library, the environments with their counts, the loose
//! programs, runners and components, built on the shared list of `celestina-app`; and
//! the page each entry opens.

use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    nav::{item_index_of, item_key_at, side_list_entries, NavEntry, NavMode},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};
use pirita_core::{BottleSlug, ProgramId};

use super::{state::Library, ui};
use crate::copy;

/// The prefix of the list's keys.
pub const PREFIX: &str = "pirita";

/// What the window's page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Bottle(BottleSlug),
    Loose,
    Program(ProgramId),
    Runners,
    Components,
    /// Importing Bottles' bottles; not in the side list.
    Import,
}

/// One line of the side list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideItem {
    Page {
        page: Page,
        icon: &'static str,
        title: String,
        count: Option<usize>,
    },
    /// The label over the items after it.
    Group(&'static str),
}

/// The list for `library`: the items in order, group labels included.
pub fn side_items(library: &Library) -> Vec<SideItem> {
    let page = |page, icon, title: &str, count| SideItem::Page {
        page,
        icon,
        title: title.to_owned(),
        count,
    };
    let mut items = vec![
        page(Page::Library, "view-grid", copy::LIBRARY, None),
        SideItem::Group(copy::BOTTLES),
    ];
    for bottle in library.bottles() {
        items.push(page(
            Page::Bottle(bottle.file.bottle.slug.clone()),
            "hard-drive",
            bottle.name(),
            Some(bottle.file.programs.len()),
        ));
    }
    items.push(page(
        Page::Loose,
        "package",
        copy::LOOSE,
        Some(library.loose_programs().len()),
    ));
    items.push(SideItem::Group(copy::TOOLS));
    items.push(page(Page::Runners, "cpu", copy::RUNNERS, None));
    items.push(page(Page::Components, "toolbox", copy::COMPONENTS, None));
    items
}

/// `items` as the shared list's entries; a count is the item's badge.
pub fn entries(items: &[SideItem]) -> Vec<NavEntry<'_>> {
    items
        .iter()
        .map(|item| match item {
            SideItem::Page {
                icon, title, count, ..
            } => NavEntry::Item {
                icon,
                title,
                badge: count.map_or(0, |c| u32::try_from(c).unwrap_or(u32::MAX)),
            },
            SideItem::Group(label) => NavEntry::Group(label),
        })
        .collect()
}

/// The list item that is lit while `page` shows: a program lights its bottle or Sueltos.
pub fn lit_page(page: &Page, library: &Library) -> Page {
    match page {
        Page::Program(id) => match library.program(id) {
            Some(found) if found.entry.is_loose() => Page::Loose,
            Some(found) => Page::Bottle(found.entry.file.bottle.slug.clone()),
            None => Page::Library,
        },
        other => other.clone(),
    }
}

/// The key of the item at `index` among the items (groups skipped).
pub fn item_key(index: usize) -> Key {
    item_key_at(PREFIX, index)
}

/// The page whose item is keyed `key`.
pub fn page_of(items: &[SideItem], key: Key) -> Option<Page> {
    let at = item_index_of(PREFIX, &entries(items), key)?;
    pages(items).nth(at).cloned()
}

fn pages(items: &[SideItem]) -> impl Iterator<Item = &Page> {
    items.iter().filter_map(|item| match item {
        SideItem::Page { page, .. } => Some(page),
        SideItem::Group(_) => None,
    })
}

/// The next page in the list after (or before) `current`, for Ctrl+Tab style walking.
pub fn step(items: &[SideItem], current: &Page, forward: bool) -> Option<Page> {
    let pages: Vec<&Page> = pages(items).collect();
    let at = pages.iter().position(|p| *p == current)?;
    let next = if forward {
        (at + 1) % pages.len()
    } else {
        (at + pages.len() - 1) % pages.len()
    };
    pages.get(next).map(|p| (*p).clone())
}

/// The key of the list's footer button.
pub fn add_key() -> Key {
    Key::named("pirita-nav-add")
}

/// The list for a window `window_width` wide with `lit` selected: the shared
/// list, and the add-program button at its foot (an icon button on the rail).
pub fn side_list(
    cx: &ViewCx<'_>,
    items: &[SideItem],
    lit: &Page,
    window_width: f32,
    can_add: bool,
) -> View {
    let at = pages(items)
        .position(|page| page == lit)
        .unwrap_or(usize::MAX);
    let footer = if celestina_app::nav::mode(window_width) == NavMode::Rail {
        icon_button(
            add_key(),
            "plus",
            Label::new(copy::ADD_PROGRAM),
            can_add,
            cx,
        )
    } else {
        button_with_icon(
            add_key(),
            "plus",
            copy::ADD_PROGRAM,
            ButtonKind::Normal,
            can_add,
            cx,
        )
    };
    side_list_entries(
        cx.theme,
        PREFIX,
        &entries(items),
        at,
        window_width,
        Some(footer),
    )
}

/// A page with nothing in it yet: Runners and Componentes until their chunk lands.
pub fn empty_page(cx: &ViewCx<'_>, words: &str) -> View {
    ui::centred(
        view::col(Key::named("pirita-empty-page"))
            .grow()
            .child(ui::text(
                Key::named("pirita-empty-words"),
                words,
                cx.theme.type_scale.body,
                Weight::Regular,
                Role::TextLo,
            )),
    )
}
