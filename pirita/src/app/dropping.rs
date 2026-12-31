//! Files dragged onto the window: what takes them, its outline and capsule,
//! and the queue that adds them one after another.

use std::path::PathBuf;

use celestina_app::{controls::drop_capsule, page, AppCx, Key, Rect, View, ViewCx};
use celestina_core::file_uri::from_uri_list;
use celestina_paint::Role;
use celestina_ui::view;
use pirita_core::DropPlace;
use pirita_io::native::{self, FileKind};

use super::{nav, AddStage, Message, Page, Pirita};
use crate::copy;

/// The frame's content part, the target of the page on screen.
pub fn content_key() -> Key {
    Key::named(&format!("{}/content", nav::PREFIX))
}

pub fn zone_key() -> Key {
    Key::named("pirita-drop-zone")
}

/// `node`, outlined as the drop target.
fn outlined(node: View) -> View {
    node.fill(Role::AccentSoft)
        .stroke(Role::Accent)
        .stroke_width(2.0)
}

/// `list` with the item keyed `key` outlined.
pub(super) fn mark(mut list: View, key: Option<Key>) -> View {
    if Some(list.key) == key {
        return outlined(list);
    }
    let children = std::mem::take(&mut list.children);
    list.children = children.into_iter().map(|c| mark(c, key)).collect();
    list
}

impl Pirita {
    /// Whether a dialog is up: nothing drops on it, and the queue waits.
    fn asking(&self) -> bool {
        self.closing.is_some()
            || self.cover_dialog.is_some()
            || self.deps.is_some()
            || self.catalog.doomed.is_some()
            || self.catalog.origin.is_some()
            || self.entries.is_some()
            || self.bring.is_some()
            || self.environment.is_some()
            || self.folders.is_some()
            || self.args.is_some()
            || matches!(
                self.add,
                Some(AddStage::Choose(_) | AddStage::Installing { .. } | AddStage::Propose { .. })
            )
    }

    /// Where a drop on the node keyed `key` adds, if it takes drops now.
    pub(super) fn drop_target(&self, key: Key) -> Option<DropPlace> {
        if self.console.is_some() || self.asking() || !self.data_ready() {
            return None;
        }
        let content = key == content_key();
        let page = if content {
            self.page.clone()
        } else {
            nav::page_of(&nav::side_items(&self.library, &self.activity), key)?
        };
        match page {
            Page::Bottle(slug) => Some(DropPlace::Bottle(slug)),
            Page::Loose => Some(DropPlace::Loose),
            // The Library's own entry in the side list takes nothing.
            Page::Library if content => Some(DropPlace::Ask),
            _ => None,
        }
    }

    pub(super) fn drop_hover(&mut self, key: Option<Key>) {
        self.drop_over = key.filter(|key| self.drop_target(*key).is_some());
    }

    /// A URI list landed on `key`: its local files join the queue.
    pub(super) fn dropped(&mut self, key: Key, bytes: &[u8], cx: &mut AppCx<'_>) {
        self.drop_over = None;
        let Some(place) = self.drop_target(key) else {
            return;
        };
        let paths = from_uri_list(bytes);
        // A link with no local file behind it.
        if paths.is_empty() {
            Self::notice(cx, copy::NOT_A_PROGRAM, true);
        }
        if self.drops.push(paths, &place) > 0 {
            Self::notice(cx, copy::NOTICE_DROP_TOO_MANY, true);
        }
    }

    /// Reads the next dropped file once nothing else is being asked or added.
    pub(super) fn next_drop(&mut self) {
        if self.console.is_some() {
            self.drops.clear();
        }
        if self.drop_reading || self.add.is_some() || self.asking() {
            return;
        }
        let Some((path, place)) = self.drops.pop() else {
            return;
        };
        let name = path.display().to_string();
        self.drop_reading = self.spawn("pirita-drop", move |post| {
            let kind = native::file_kind(&path)
                .map_err(|error| eprintln!("pirita: {}: {error}", path.display()))
                .ok();
            post(Message::DropRead(path, kind, place));
        });
        if !self.drop_reading {
            eprintln!("pirita: {name}: no thread to read the dropped file");
        }
    }

    /// A dropped file, known: added as the add button would.
    pub(super) fn drop_read(
        &mut self,
        path: PathBuf,
        kind: Option<FileKind>,
        place: DropPlace,
        cx: &mut AppCx<'_>,
    ) {
        self.drop_reading = false;
        if self.console.is_some() {
            return;
        }
        // Something opened while the file was read: it keeps its turn.
        if self.add.is_some() || self.asking() {
            self.drops.put_back(path, place);
            return;
        }
        match kind.filter(|kind| *kind != FileKind::Unknown) {
            Some(kind) => self.add_file(path, kind, place, false, cx),
            None => Self::notice(cx, copy::NOT_A_PROGRAM, true),
        }
    }

    /// The outline over the page's content and the capsule naming the target.
    pub(super) fn drop_views(&self, cx: &ViewCx<'_>) -> Vec<View> {
        let target = self.drop_over.map(|key| (key, self.drop_target(key)));
        let Some((key, Some(place))) = target else {
            return Vec::new();
        };
        let card = Rect {
            x: page::content_start(cx.theme, cx.size.0),
            y: cx.theme.metrics.title_band,
            w: super::ui::content_width(cx),
            h: self.viewport(cx),
        };
        let words = match &place {
            DropPlace::Ask => copy::DROP_ADD.to_owned(),
            DropPlace::Loose => copy::drop_add_to(copy::LOOSE),
            DropPlace::Bottle(slug) => {
                copy::drop_add_to(self.library.bottle(slug).map_or("", |b| b.name()))
            }
        };
        let zone = (key == content_key()).then(|| {
            outlined(view::col(zone_key()))
                .size(card.w, card.h)
                .radius(cx.theme.radius_lg)
                .absolute(card.x, card.y)
        });
        let capsule = drop_capsule("pirita", &words, card, cx.theme);
        zone.into_iter().chain([capsule]).collect()
    }
}
