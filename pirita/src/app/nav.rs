//! The side list: Biblioteca, one entry per bottle with its count, Sueltos,
//! Runners and Componentes; and the page each entry opens.

use celestina_app::{controls::section_label, nav::NavMode, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, icon, radius, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use pirita_core::{BottleSlug, ProgramId};
use taffy::JustifyContent;

use super::{state::Library, ui};
use crate::copy;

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
    /// The `BOTELLAS` label over the bottles.
    Heading(&'static str),
}

/// The list for `library`: the items in order, headings included.
pub fn side_items(library: &Library) -> Vec<SideItem> {
    let page = |page, icon, title: &str, count| SideItem::Page {
        page,
        icon,
        title: title.to_owned(),
        count,
    };
    let mut items = vec![
        page(Page::Library, "view-grid", copy::LIBRARY, None),
        SideItem::Heading(copy::BOTTLES),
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
    items.push(page(Page::Runners, "cpu", copy::RUNNERS, None));
    items.push(page(Page::Components, "toolbox", copy::COMPONENTS, None));
    items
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

pub fn item_key(index: usize) -> Key {
    Key::indexed("pirita-side-item", index as u64)
}

/// The page whose item is keyed `key`.
pub fn page_of(items: &[SideItem], key: Key) -> Option<Page> {
    items
        .iter()
        .enumerate()
        .find_map(|(index, item)| match item {
            SideItem::Page { page, .. } if item_key(index) == key => Some(page.clone()),
            _ => None,
        })
}

/// The next page in the list after (or before) `current`, for Ctrl+Tab style walking.
pub fn step(items: &[SideItem], current: &Page, forward: bool) -> Option<Page> {
    let pages: Vec<&Page> = items
        .iter()
        .filter_map(|item| match item {
            SideItem::Page { page, .. } => Some(page),
            SideItem::Heading(_) => None,
        })
        .collect();
    let at = pages.iter().position(|p| *p == current)?;
    let next = if forward {
        (at + 1) % pages.len()
    } else {
        (at + pages.len() - 1) % pages.len()
    };
    pages.get(next).map(|p| (*p).clone())
}

/// The list for a window `window_width` wide: titles and counts as a column
/// `control::SIDEBAR_WIDTH` wide, or under `control::SIDEBAR_COLLAPSE_BELOW` an
/// icon rail whose items carry their title as accessible name.
pub fn side_list(cx: &ViewCx<'_>, items: &[SideItem], lit: &Page, window_width: f32) -> View {
    let mode = celestina_app::nav::mode(window_width);
    let rail = mode == NavMode::Rail;
    let mut list = view::col(Key::named("pirita-side"))
        .width(celestina_app::nav::width(mode))
        .gap(2.0)
        .padding_sides(spacing::XS, spacing::SM, size::WINDOW_MARGIN);
    for (index, item) in items.iter().enumerate() {
        match item {
            SideItem::Heading(words) => {
                if !rail {
                    list = list.child(section_label(Key::named("pirita-side-heading"), words, cx));
                }
            }
            SideItem::Page {
                page,
                icon: glyph,
                title,
                count,
            } => {
                let current = page == lit;
                let ink = if current { Role::TextHi } else { Role::TextLo };
                let mut node = view::row(item_key(index))
                    .height(spacing::ROW_HEIGHT)
                    .radius(radius::MD)
                    .plate(Plate::Piece)
                    .ring_outside(border::FOCUS)
                    .interactive()
                    .focusable()
                    .child(
                        view::icon(
                            Key::indexed("pirita-side-icon", index as u64),
                            glyph,
                            icon::MD,
                        )
                        .tint(if current { Role::AccentLink } else { ink }),
                    );
                if rail {
                    node.style.justify_content = JustifyContent::CENTER;
                    node = node.label(copy::rail_label(title, *count));
                } else {
                    node = node.padding_xy(spacing::MD, 0.0).gap(spacing::MD).child(
                        ui::text(
                            Key::indexed("pirita-side-title", index as u64),
                            title,
                            cx.theme.type_scale.body,
                            if current {
                                Weight::Semibold
                            } else {
                                Weight::Regular
                            },
                            ink,
                        )
                        .grow(),
                    );
                    if let Some(count) = count {
                        node = node.child(ui::text(
                            Key::indexed("pirita-side-count", index as u64),
                            &count.to_string(),
                            cx.theme.type_scale.caption,
                            Weight::Regular,
                            Role::TextFaint,
                        ));
                    }
                }
                if current {
                    node = node.fill(Role::SurfaceSelected);
                }
                list = list.child(ui::middle(node));
            }
        }
    }
    list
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
