//! Scroll of the open Island page's body ("En vivo", Notifications): the
//! offset, wheel and focus reveal the page sheets use, over a page that has no
//! window of theirs.

use std::time::Instant;

use celestina_ui::{scrolling, view, Key, Scroll, View};

use crate::pieces::PageId;

use super::{
    pages::{live, notifications, PageCx},
    view as island_view, Island,
};

/// The offset of the page's body, the page it belongs to and the offset the
/// views were last built at.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PageScroll {
    scroll: Scroll,
    page: Option<PageId>,
    applied: f32,
}

/// The node of `page` that holds what scrolls; `None` for a page that does
/// not scroll.
fn rows_key(page: PageId) -> Option<Key> {
    if page == PageId::LIVE {
        Some(Key::named("live-rows"))
    } else if page == PageId::NOTIFICATIONS {
        Some(Key::named("notifications-rows"))
    } else {
        None
    }
}

impl Island {
    /// Whether the open page's body scrolls.
    fn page_scrolls(&self) -> bool {
        self.state.is_open() && rows_key(self.state.shown_page()).is_some()
    }

    /// The height of what `page` scrolls.
    fn scroll_content(&self, page: PageId) -> f32 {
        if page == PageId::LIVE {
            let panel = self.live.panel();
            let width = super::state::PAGE_SIZE.0 - 2.0 * self.theme.spacing.lg;
            live::content_height(&self.theme, panel.activities, &panel.places, width)
        } else if self.owners.notifications.is_none() {
            notifications::content_height(&self.theme, &self.presented)
        } else {
            0.0
        }
    }

    /// Bounds the scroll to what the page has now, and goes back to the top
    /// once another page shows. Whether the offset differs from the views'.
    pub(super) fn fit_page_scroll(&mut self) -> bool {
        let page = self.state.shown_page();
        if rows_key(page).is_none() || self.page_scroll.page.is_some_and(|p| p != page) {
            self.page_scroll = PageScroll::default();
        }
        if rows_key(page).is_some() && self.state.is_open() {
            // A closing page keeps its offset while it shrinks.
            let content = self.scroll_content(page);
            let body = island_view::body_height(&self.theme, self.state.page_size().1, self.lead);
            self.page_scroll.page = Some(page);
            self.page_scroll.scroll.set_extent(content, body);
        }
        let offset = self.page_scroll.scroll.offset();
        std::mem::replace(&mut self.page_scroll.applied, offset) != offset
    }

    /// `content` of `page`, moved up by the scroll when the page scrolls.
    pub(super) fn scrolled(&self, page: PageId, content: View, cx: &PageCx<'_>) -> View {
        if rows_key(page).is_none() {
            return content;
        }
        let width = cx.content_width();
        let (above, below) = self.page_scroll.scroll.hidden();
        view::col(Key::named("page-scroll"))
            .width(width)
            .grow()
            .child(
                content
                    .width(width)
                    .absolute(0.0, -self.page_scroll.scroll.offset())
                    .scroll_edges(above, below),
            )
    }

    /// A wheel turn at `at`: whether it was over a page that scrolls.
    pub(super) fn wheel_page(
        &mut self,
        now: Instant,
        at: (f32, f32),
        vertical: f32,
        notches: f32,
    ) -> bool {
        if !self.page_scrolls() || !self.state.rect(now, self.size.0).contains(at.0, at.1) {
            return false;
        }
        let delta = scrolling::wheel_px(vertical, notches);
        self.stale |= self.page_scroll.scroll.wheel(delta);
        true
    }

    /// Scrolls the least that shows the page's focused node; a node outside
    /// the body (the title, the tabs) moves nothing.
    pub(super) fn reveal_page_focus(&mut self) {
        if !self.page_scrolls() {
            return;
        }
        let tree = &self.page;
        let (Some(body), Some(rows), Some(focused)) = (
            tree.node_by_key(Key::named("body")),
            rows_key(self.state.shown_page()).and_then(|key| tree.node_by_key(key)),
            tree.highlight().focused,
        ) else {
            return;
        };
        let (body, rows, mut rect) = (tree.rect(body), tree.rect(rows), tree.rect(focused));
        if rect.y < rows.y || rect.y + rect.h > rows.y + rows.h {
            return;
        }
        let offset = self.page_scroll.scroll.offset();
        rect.y += offset - body.y;
        let want = crate::sheet::revealed(offset, rect, body.h, self.theme.scroll_edge.reach());
        self.stale |= self.page_scroll.scroll.wheel(want - offset);
    }

    /// The page's scroll offset (tests).
    #[cfg(test)]
    pub(super) fn page_offset(&self) -> f32 {
        self.page_scroll.scroll.offset()
    }
}
