//! The side list: the library, the environments with their counts, the loose
//! programs, runners and components, built on the shared list of `celestina-app`; and
//! the page each entry opens.

use celestina_app::{
    controls::{button_within, icon_button, ButtonKind, Label},
    nav::{footer_room, item_index_of, item_key_at, side_list_entries, NavEntry, NavMode},
    ViewCx,
};
use celestina_app_pieces::{state, State};
use celestina_ui::{Key, View};
use pirita_core::{Activity, BottleSlug, ListSection, Listing, ProgramId};
use pirita_io::library::{Library, ProgramRef};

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
    /// "Nuevo entorno": an item that opens a dialog, not a page.
    NewBottle,
}

/// The list for `library`: the items in order, group labels included.
pub fn side_items(library: &Library, activity: &Activity) -> Vec<SideItem> {
    let count = |programs: &[ProgramRef<'_>]| {
        programs
            .iter()
            .filter(|p| activity.lists(p.program, ListSection::Own, Listing::Visible))
            .count()
    };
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
            Some(count(&library.programs_of(&bottle.file.bottle.slug))),
        ));
    }
    items.push(page(
        Page::Loose,
        "package",
        copy::LOOSE,
        Some(count(&library.loose_programs())),
    ));
    items.push(SideItem::NewBottle);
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
            SideItem::NewBottle => NavEntry::Item {
                icon: "plus",
                title: copy::NEW_BOTTLE,
                badge: 0,
            },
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

/// The items a person can press, in order; `None` is "Nuevo entorno".
fn pressable(items: &[SideItem]) -> impl Iterator<Item = Option<&Page>> {
    items.iter().filter_map(|item| match item {
        SideItem::Page { page, .. } => Some(Some(page)),
        SideItem::NewBottle => Some(None),
        SideItem::Group(_) => None,
    })
}

/// The page whose item is keyed `key`.
pub fn page_of(items: &[SideItem], key: Key) -> Option<Page> {
    let at = item_index_of(PREFIX, &entries(items), key)?;
    pressable(items).nth(at).flatten().cloned()
}

/// Whether `key` is the "Nuevo entorno" item's.
pub fn is_new_bottle(items: &[SideItem], key: Key) -> bool {
    item_index_of(PREFIX, &entries(items), key)
        .is_some_and(|at| pressable(items).nth(at) == Some(None))
}

fn pages(items: &[SideItem]) -> impl Iterator<Item = &Page> {
    pressable(items).flatten()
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
    let at = pressable(items)
        .position(|page| page == Some(lit))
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
        button_within(
            add_key(),
            Some("plus"),
            copy::ADD_PROGRAM,
            ButtonKind::Normal,
            can_add,
            footer_room(cx.theme),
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
    let spec = State {
        icon: "package",
        busy: false,
        phrase: words,
        explanation: None,
        action: None,
    };
    state("pirita-empty", spec, cx)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_paint::Theme;
    use celestina_ui::{Tree, ViewKind, ELLIPSIS};

    use super::*;

    fn find(view: &View, key: Key) -> Option<&View> {
        if view.key == key {
            return Some(view);
        }
        view.children.iter().find_map(|child| find(child, key))
    }

    fn texts_in(view: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } = &view.kind {
            out.push(text.clone());
        }
        view.children.iter().for_each(|child| texts_in(child, out));
    }

    #[test]
    fn nav_footer_is_capped_and_named() {
        let theme = Theme::dark().scaled(1.3);
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size: (1200.0, 740.0),
            text_scale: 1.3,
            reduced_motion: true,
        };
        let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            side_list(cx, &[], &Page::Library, 1200.0, true)
        });
        let add = find(&view, add_key()).unwrap_or(&view);
        let mut shown = Vec::new();
        texts_in(add, &mut shown);
        // The Spanish "add program" label still fits the card at 1.3 by the shared estimate,
        // so the cut itself is covered by the kit's `footer_label_elides_at_larger_text`.
        let text = shown.first().map_or("", String::as_str);
        assert!(
            text == copy::ADD_PROGRAM || text.ends_with(ELLIPSIS),
            "{text}"
        );
        let name = add.label.as_ref().map(|l| l.as_str().to_owned());
        assert_eq!(name.as_deref(), Some(copy::ADD_PROGRAM));
    }
}
