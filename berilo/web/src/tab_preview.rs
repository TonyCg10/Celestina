//! The tab preview (hover card with a thumbnail): the pictures kept in memory, the label delay
//! before the card shows, and the card. The pictures are of the person's pages: never logged.

use std::time::{Duration, Instant};

use berilo_core::{ProfileId, TabId};
use berilo_engine::ViewId;
use celestina_app::{controls::ImageHandle, ViewCx};
use celestina_app_kit::label_clock::LabelClock;
use celestina_paint::{Rect, Role, Weight};
use celestina_ui::{view, Key, View};
use zeroize::Zeroizing;

use crate::kit::{centred, line, text_style};
use berilo_copy as copy;

/// The most pictures one process keeps.
pub const MAX: usize = 40;
/// A kept picture's size in px: twice the card's.
pub const SIZE: (u32, u32) = (576, 360);

// The preview's measures; token candidates.
pub const WIDTH: f32 = 304.0;
/// Between the row and its card.
pub const GAP: f32 = 8.0;
const PADDING: f32 = 8.0;
const PICTURE: (f32, f32) = (288.0, 180.0);
const PICTURE_RADIUS: f32 = 10.0;
const ASLEEP_OPACITY: f32 = 0.55;
const TEXT_SIDE: f32 = 4.0;
const TITLE_ROW: f32 = 20.0;
const HOST_ROW: f32 = 20.0;
const BADGE_HEIGHT: f32 = 18.0;
const EDGE: f32 = 8.0;

pub fn k_card() -> Key {
    Key::named("tab-preview")
}

/// A tab of one profile: ids are only unique within it.
pub type TabRef = (ProfileId, TabId);

struct Frame {
    tab: TabRef,
    /// The view it was taken from.
    view: ViewId,
    /// The site the tab was on.
    site: String,
    /// Tells a picture from a later one of the same tab.
    serial: u64,
    rgba: Zeroizing<Vec<u8>>,
}

/// The pictures of tabs that left the front, the oldest first. Memory only.
#[derive(Default)]
pub struct Frames {
    list: Vec<Frame>,
    serial: u64,
}

impl Frames {
    /// Keeps `rgba` (`SIZE`, RGBA8) as the picture of `tab`.
    pub fn put(&mut self, tab: TabRef, view: ViewId, site: String, rgba: Zeroizing<Vec<u8>>) {
        self.drop_tab(&tab);
        self.serial += 1;
        self.list.push(Frame {
            tab,
            view,
            site,
            serial: self.serial,
            rgba,
        });
        if self.list.len() > MAX {
            self.list.remove(0);
        }
    }

    pub fn get(&self, tab: &TabRef) -> Option<(u64, &[u8])> {
        let frame = self.list.iter().find(|f| f.tab == *tab)?;
        Some((frame.serial, frame.rgba.as_slice()))
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn drop_tab(&mut self, tab: &TabRef) {
        self.list.retain(|f| f.tab != *tab);
    }

    /// Drops what was taken from `view`.
    pub fn drop_view(&mut self, view: ViewId) {
        self.list.retain(|f| f.view != view);
    }

    pub fn retain(&mut self, keep: impl Fn(&TabRef, ViewId, &str) -> bool) {
        self.list.retain(|f| keep(&f.tab, f.view, &f.site));
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }
}

/// Where a picture of `size` px is drawn to fill `SIZE`: centred, its top at the top.
pub fn cover(size: (u32, u32)) -> Rect {
    let (w, h) = (SIZE.0 as f32, SIZE.1 as f32);
    let (from_w, from_h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let scale = (w / from_w).max(h / from_h);
    Rect {
        x: (w - from_w * scale) / 2.0,
        y: 0.0,
        w: from_w * scale,
        h: from_h * scale,
    }
}

/// What `Card::follow` asks of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    pub redraw: bool,
    /// Look again after this.
    pub wake: Option<Duration>,
}

/// One window's card: which tab the pointer rests on, under the toolkit's label delay.
#[derive(Default)]
pub struct Card {
    clock: LabelClock,
    hovered: Option<(TabId, Key)>,
    at: (f32, f32),
}

impl Card {
    /// `hovered` is the tab whose row, pin or tile has the pointer and that
    /// control's key.
    pub fn follow(&mut self, hovered: Option<(TabId, Key)>, now: Instant) -> Followed {
        let was = self.open();
        let changed = hovered != self.hovered;
        self.hovered = hovered;
        self.clock.hover(hovered.map(|(_, key)| key), now);
        self.clock.poll(now);
        Followed {
            redraw: was != self.open(),
            wake: self
                .clock
                .wait(now)
                .filter(|_| changed && hovered.is_some()),
        }
    }

    /// A press, a drag or the wheel: the card goes until the pointer reaches
    /// another tab.
    pub fn hide(&mut self, now: Instant) {
        self.clock.hide(now);
    }

    /// The tab whose card shows.
    pub fn open(&self) -> Option<TabId> {
        let (tab, key) = self.hovered?;
        (self.clock.shown() == Some(key)).then_some(tab)
    }

    /// The card's preferred top left corner, in the window.
    pub fn place_at(&mut self, at: (f32, f32)) -> bool {
        std::mem::replace(&mut self.at, at) != at
    }

    pub fn at(&self) -> (f32, f32) {
        self.at
    }
}

fn height(picture: bool) -> f32 {
    let text = TITLE_ROW + HOST_ROW;
    let picture = if picture { PICTURE.1 + PADDING } else { 0.0 };
    2.0 * PADDING + picture + text
}

/// `at` moved as far as the card needs to stay inside `window`.
fn place(at: (f32, f32), height: f32, window: (f32, f32)) -> (f32, f32) {
    let x = at.0.min(window.0 - WIDTH - EDGE).max(EDGE);
    let y = at.1.min(window.1 - height - EDGE).max(EDGE);
    (x, y)
}

/// The card at `at`. It takes no pointer.
pub fn view(
    title: &str,
    host: &str,
    asleep: bool,
    picture: Option<ImageHandle>,
    at: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let tall = height(picture.is_some());
    let (x, y) = place(at, tall, cx.size);
    let room = WIDTH - 2.0 * (PADDING + TEXT_SIDE);
    let types = &cx.theme.type_scale;
    let mut card = view::col(k_card())
        .absolute(x, y)
        .size(WIDTH, tall)
        .padding(PADDING)
        .gap(PADDING)
        .radius(cx.theme.radius_lg)
        .haze(cx.theme.radius_lg)
        .frosted();
    if let Some(image) = picture {
        let shown = view::picture(
            Key::named("tab-preview-picture"),
            image.id,
            image.size,
            PICTURE_RADIUS,
        )
        .size(PICTURE.0, PICTURE.1);
        card = card.child(if asleep {
            shown.opacity(ASLEEP_OPACITY)
        } else {
            shown
        });
    }
    let mut title_row = centred(view::row(Key::named("tab-preview-title"))).height(TITLE_ROW);
    title_row = title_row.child(line(
        Key::named("tab-preview-title-text"),
        title,
        room,
        types.row_secondary,
        Weight::Semibold,
        Role::TextHi,
    ));
    let mut host_row = centred(view::row(Key::named("tab-preview-host")))
        .height(HOST_ROW)
        .gap(PADDING);
    host_row = host_row.child(
        view::row(Key::named("tab-preview-host-fill"))
            .grow()
            .child(line(
                Key::named("tab-preview-host-text"),
                host,
                if asleep { room * 0.7 } else { room },
                types.caption,
                Weight::Regular,
                Role::TextLo,
            )),
    );
    if asleep {
        let badge = centred(view::row(Key::named("tab-preview-asleep")))
            .height(BADGE_HEIGHT)
            .padding_xy(PADDING, 0.0)
            .radius(BADGE_HEIGHT / 2.0)
            .fill(Role::RowHover)
            .child(view::text(
                Key::named("tab-preview-asleep-text"),
                copy::TAB_ASLEEP,
                text_style(types.caption, Weight::Semibold, Role::TextHi),
            ));
        host_row = host_row.child(badge);
    }
    let text = view::col(Key::named("tab-preview-text"))
        .padding_xy(TEXT_SIDE, 0.0)
        .child(title_row)
        .child(host_row);
    card.child(text)
}

#[cfg(test)]
mod tests {
    use berilo_core::ProfileId;
    use celestina_app_kit::label_clock::LABEL_DELAY;

    use super::*;

    fn tab(id: u64) -> TabRef {
        (ProfileId("p".into()), TabId(id))
    }

    fn put(frames: &mut Frames, id: u64) {
        frames.put(
            tab(id),
            ViewId(id),
            "a.example".into(),
            Zeroizing::new(vec![1]),
        );
    }

    #[test]
    fn forty_frames_then_the_oldest_goes() {
        let mut frames = Frames::default();
        for id in 0..MAX as u64 {
            put(&mut frames, id);
        }
        assert_eq!(frames.len(), 40);
        // Taken again: it is the newest one now.
        put(&mut frames, 0);
        assert_eq!(frames.len(), 40);
        put(&mut frames, 100);
        assert_eq!(frames.len(), 40);
        assert!(frames.get(&tab(1)).is_none());
        assert!(frames.get(&tab(0)).is_some() && frames.get(&tab(100)).is_some());
    }

    #[test]
    fn a_frame_is_one_profiles_tab() {
        let mut frames = Frames::default();
        put(&mut frames, 1);
        assert!(frames.get(&(ProfileId("other".into()), TabId(1))).is_none());
    }

    #[test]
    fn the_card_stays_inside_the_window() {
        let window = (640.0, 420.0);
        for at in [(-50.0, -50.0), (600.0, 400.0), (100.0, 8.0)] {
            for picture in [false, true] {
                let tall = height(picture);
                let (x, y) = place(at, tall, window);
                assert!(x >= EDGE && x + WIDTH <= window.0 - EDGE, "{at:?}");
                assert!(y >= EDGE && y + tall <= window.1 - EDGE, "{at:?}");
            }
        }
    }

    #[test]
    fn the_picture_covers_and_keeps_its_top() {
        let wide = cover((1440, 852));
        assert_eq!((wide.y, wide.h), (0.0, 360.0));
        assert!(wide.w >= 576.0 && wide.x <= 0.0);
        let tall = cover((400, 900));
        assert_eq!((tall.x, tall.y, tall.w), (0.0, 0.0, 576.0));
        assert!(tall.h > 360.0);
    }

    #[test]
    fn the_card_waits_for_the_label_delay_and_a_press_hides_it() {
        let mut card = Card::default();
        let t0 = Instant::now();
        let row = Some((TabId(2), Key::named("row")));
        assert_eq!(card.follow(row, t0).wake, Some(LABEL_DELAY));
        assert_eq!(card.open(), None);
        assert!(card.follow(row, t0 + LABEL_DELAY).redraw);
        assert_eq!(card.open(), Some(TabId(2)));
        card.hide(t0 + LABEL_DELAY);
        card.follow(row, t0 + 3 * LABEL_DELAY);
        assert_eq!(card.open(), None, "the pointer has not left");
    }
}
