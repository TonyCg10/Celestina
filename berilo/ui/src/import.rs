//! First-start import screen: a centred card that offers Zen and Floorp's tabs and bookmarks, and the worker side that counts and reads them.

use std::{collections::HashSet, os::unix::fs::DirBuilderExt, path::Path};

use berilo_core::{
    bookmarks::{Node, MAX_NODES},
    import::{import, Browser, Imported},
    profile::{MAX_SPACES, MAX_TABS},
    Bookmarks, Profile, TabState,
};
use celestina_app::{
    controls::{button, ButtonKind},
    modal::{sized, DialogSize},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{centred, text_style, Effect, Ui};
use crate::copy;

/// Height of a browser's row; token candidate.
const ROW_HEIGHT: f32 = 52.0;
const ROW_RADIUS: f32 = 12.0;

pub fn k_import_skip() -> Key {
    Key::named("import-skip")
}
pub fn k_import_go() -> Key {
    Key::named("import-go")
}

/// What a source profile holds, counted before anything is imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub browser: Browser,
    pub pinned: usize,
    pub spaces: usize,
    pub bookmarks: usize,
}

impl Found {
    pub fn of(browser: Browser, imported: &Imported) -> Self {
        Self {
            browser,
            pinned: imported.pinned.len(),
            spaces: imported.spaces.len(),
            bookmarks: count_bookmarks(&imported.bookmarks.roots),
        }
    }

    fn row(&self) -> &'static str {
        match self.browser {
            Browser::Zen => copy::IMPORT_ROW_ZEN,
            Browser::Floorp => copy::IMPORT_ROW_FLOORP,
        }
    }
}

fn count_bookmarks(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| match n {
            Node::Bookmark { .. } => 1,
            Node::Folder { children, .. } => count_bookmarks(children),
        })
        .sum()
}

/// Folders and bookmarks together, what `MAX_NODES` caps.
fn count_nodes(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|n| match n {
            Node::Bookmark { .. } => 1,
            Node::Folder { children, .. } => 1 + count_nodes(children),
        })
        .sum()
}

/// The card on screen: one row per browser found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportCard {
    pub found: Vec<Found>,
}

impl Ui {
    /// Shows the card for what a scan found; nothing found shows nothing.
    pub fn show_import(&mut self, found: Vec<Found>) {
        if !found.is_empty() {
            self.import = Some(ImportCard { found });
        }
    }

    /// The entry point for the settings page: the window scans and shows the card.
    pub fn request_import(&self) -> Vec<Effect> {
        vec![Effect::ImportScan]
    }

    pub fn import_card(&self) -> Option<&ImportCard> {
        self.import.as_ref()
    }

    pub(crate) fn import_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        self.import.as_ref()?;
        if key == k_import_skip() {
            self.import = None;
            return Some(Vec::new());
        }
        if key == k_import_go() {
            let card = self.import.take()?;
            let browsers = card.found.iter().map(|f| f.browser).collect();
            return Some(vec![Effect::ImportRun(browsers)]);
        }
        None
    }
}

pub fn view(card: &ImportCard, cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let mut rows = view::col(Key::named("import-rows")).gap(cx.theme.spacing.sm);
    for (i, found) in card.found.iter().enumerate() {
        rows = rows.child(
            centred(view::row(Key::indexed("import-row", i as u64)))
                .height(ROW_HEIGHT)
                .padding_xy(14.0, 0.0) // style: allow off the spacing ladder
                .radius(ROW_RADIUS)
                .fill(Role::ControlHover)
                .child(
                    view::col(Key::indexed("import-row-text", i as u64))
                        .grow()
                        .child(view::text(
                            Key::named("import-row-name"),
                            found.row(),
                            text_style(scale.row_title, Weight::Regular, Role::TextHi),
                        ))
                        .child(view::text(
                            Key::named("import-row-counts"),
                            &copy::import_counts(found.pinned, found.spaces, found.bookmarks),
                            text_style(scale.caption, Weight::Regular, Role::TextLo),
                        )),
                ),
        );
    }
    let buttons = centred(view::row(Key::named("import-buttons")))
        .gap(cx.theme.spacing.sm)
        .child(view::row(Key::named("import-buttons-fill")).grow())
        .child(button(
            k_import_skip(),
            copy::IMPORT_SKIP,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            k_import_go(),
            copy::IMPORT_GO,
            ButtonKind::Main,
            true,
            cx,
        ));
    let inner = (DialogSize::XWide.width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg).max(0.0);
    let card = view::col(Key::named("import-card"))
        .gap(cx.theme.spacing.md)
        .child(view::text(
            Key::named("import-title"),
            copy::IMPORT_TITLE,
            text_style(scale.row_title, Weight::Semibold, Role::TextHi),
        ))
        .child(
            view::text(
                Key::named("import-line"),
                copy::IMPORT_LINE,
                text_style(scale.row_secondary, Weight::Regular, Role::TextLo),
            )
            .max_width(inner),
        )
        .child(rows)
        .child(
            view::text(
                Key::named("import-note"),
                copy::IMPORT_NOTE,
                text_style(scale.caption, Weight::Regular, Role::TextFaint),
            )
            .max_width(inner),
        )
        .child(buttons);
    sized(DialogSize::XWide, card)
}

/// Counts what each browser holds under `home`. Read-only; blocking: workers only.
pub fn scan(home: &Path) -> Vec<Found> {
    [Browser::Zen, Browser::Floorp]
        .into_iter()
        .filter_map(|b| {
            import(b, &b.default_root(home), 1)
                .ok()
                .map(|i| Found::of(b, &i))
        })
        .collect()
}

/// Reads the chosen browsers again for the merge; one that no longer reads is
/// left out. Read-only; blocking: workers only.
pub fn read(home: &Path, browsers: &[Browser]) -> Vec<Imported> {
    browsers
        .iter()
        .filter_map(|b| import(*b, &b.default_root(home), 1).ok())
        .collect()
}

/// Adds to `profile`, with fresh ids, asleep and within the caps, what it does
/// not hold yet: a pin by address, a space by name and its tabs by address.
/// Returns how many tabs were added.
pub fn merge(profile: &mut Profile, imported: Imported) -> usize {
    let total = |p: &Profile| p.pinned.len() + p.spaces.iter().map(|s| s.tabs.len()).sum::<usize>();
    let mut next_tab = profile.next_tab_id().0;
    let mut next_space = profile.next_space_id().0;
    let mut added = 0;
    // What the profile held before this merge: a source's own repeats stay.
    let pinned: HashSet<String> = profile.pinned.iter().map(|t| t.url.clone()).collect();
    let spaces = profile.spaces.len();
    for mut tab in imported.pinned {
        if pinned.contains(&tab.url) {
            continue;
        }
        if total(profile) >= MAX_TABS {
            break;
        }
        tab.id = berilo_core::TabId(next_tab);
        next_tab += 1;
        tab.split_partner = None;
        tab.state = TabState::Sleeping;
        profile.pinned.push(tab);
        added += 1;
    }
    for mut space in imported.spaces {
        let twins = || {
            profile.spaces[..spaces]
                .iter()
                .enumerate()
                .filter(|(_, s)| s.name == space.name)
        };
        let twin = twins().next().map(|(at, _)| at);
        if twin.is_some() {
            let held: HashSet<&str> = twins()
                .flat_map(|(_, s)| &s.tabs)
                .map(|t| t.url.as_str())
                .chain(pinned.iter().map(String::as_str))
                .collect();
            space.tabs.retain(|t| !held.contains(t.url.as_str()));
        } else if profile.spaces.len() >= MAX_SPACES {
            continue;
        }
        let room = MAX_TABS.saturating_sub(total(profile));
        space.tabs.truncate(room);
        for tab in &mut space.tabs {
            tab.id = berilo_core::TabId(next_tab);
            next_tab += 1;
            tab.split_partner = None;
            tab.state = TabState::Sleeping;
        }
        added += space.tabs.len();
        match twin {
            Some(at) => profile.spaces[at].tabs.append(&mut space.tabs),
            None => {
                space.id = berilo_core::SpaceId(next_space);
                next_space += 1;
                profile.spaces.push(space);
            }
        }
    }
    added
}

/// `incoming` without what `held` already has: a bookmark by its address in the
/// same folder, a folder by its title. A folder left empty is dropped.
fn unheld(held: &[&Node], incoming: Vec<Node>) -> Vec<Node> {
    incoming
        .into_iter()
        .filter_map(|node| match node {
            Node::Bookmark { ref url, .. } => (!held
                .iter()
                .any(|h| matches!(h, Node::Bookmark { url: u, .. } if u == url)))
            .then_some(node),
            Node::Folder { title, children } => {
                // Every folder of that title: Firefox allows several.
                let twins: Vec<&[Node]> = held
                    .iter()
                    .filter_map(|h| match h {
                        Node::Folder { title: t, children } if *t == title => {
                            Some(children.as_slice())
                        }
                        _ => None,
                    })
                    .collect();
                if twins.is_empty() {
                    return Some(Node::Folder { title, children });
                }
                let held: Vec<&Node> = twins.into_iter().flatten().collect();
                let children = unheld(&held, children);
                (!children.is_empty()).then_some(Node::Folder { title, children })
            }
        })
        .collect()
}

/// Appends `new` to `into`, folding a folder into the first one of its title
/// that was already there.
fn graft(into: &mut Vec<Node>, new: Vec<Node>) {
    let had = into.len();
    for node in new {
        match node {
            Node::Folder { title, children } => {
                let twin = into[..had]
                    .iter_mut()
                    .find(|n| matches!(n, Node::Folder { title: t, .. } if *t == title));
                match twin {
                    Some(Node::Folder { children: old, .. }) => graft(old, children),
                    _ => into.push(Node::Folder { title, children }),
                }
            }
            bookmark => into.push(bookmark),
        }
    }
}

/// Adds the imported bookmarks the profile's `marcadores.json` in `dir` lacks.
/// Blocking: workers only.
pub fn store_bookmarks(dir: &Path, imported: Bookmarks) -> std::io::Result<()> {
    if imported.roots.is_empty() {
        return Ok(());
    }
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let path = dir.join("marcadores.json");
    // A damaged file is not overwritten.
    let mut all = if path.exists() {
        Bookmarks::load(&path).map_err(std::io::Error::other)?
    } else {
        Bookmarks::default()
    };
    let new = unheld(&all.roots.iter().collect::<Vec<_>>(), imported.roots);
    // Past the cap the tail is cut, so there the new ones go last, not inside
    // what the file already had.
    if count_nodes(&all.roots) + count_nodes(&new) > MAX_NODES {
        all.roots.extend(new);
    } else {
        graft(&mut all.roots, new);
    }
    all.sanitize();
    all.save(&path).map_err(std::io::Error::other)
}
