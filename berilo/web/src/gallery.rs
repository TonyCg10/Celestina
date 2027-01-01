//! The gallery download's grid: the card that lists a page's images, its thumbnails, and the words
//! of a download under way. State and views; `berilo-gallery` holds the rules.

use std::{
    cell::Cell,
    path::PathBuf,
    time::{Duration, Instant},
};

use berilo_copy as copy;
use berilo_engine::seam::ViewId;
use berilo_gallery::{Choice, Queue, Target};
use celestina_app::{
    controls::{
        button, button_with_icon, thumbnail, thumbnail_height, ButtonKind, ImageHandle, ThumbState,
    },
    modal::{sized, DialogSize},
    scroll_area, wheel_key, Key, ScrollState, ViewCx,
};
use celestina_app_kit::scroll::Follow;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, DrawPart, DrawShape, Ink, View};
use taffy::AlignItems;

use crate::kit::{centred, line, text_style};

/// The grid's card in a large window, and what stays free around it.
const CARD: (f32, f32) = (920.0, 560.0);
const INSET: (f32, f32) = (48.0, 48.0);
/// The narrowest a tile is drawn, and the room between tiles.
const TILE: f32 = 160.0;
const GAP: f32 = 10.0;
/// Room for a tile's ring, and the line under it.
const RING: f32 = 4.0;
const CAPTION: f32 = 18.0;
/// The progress bar's height, and the narrowest card with a one-row footer.
const BAR: f32 = 4.0;
const FOOT_ONE_ROW: f32 = 760.0;
/// How long a page has to list its images.
pub const LIST_WITHIN: Duration = Duration::from_secs(12);
/// Thumbnails asked and not yet answered, at most.
const ASKING: usize = 6;

pub fn k_close() -> Key {
    Key::named("gallery-close")
}
pub fn k_size() -> Key {
    Key::named("gallery-size")
}
pub fn k_all() -> Key {
    Key::named("gallery-all")
}
pub fn k_none() -> Key {
    Key::named("gallery-none")
}
pub fn k_download() -> Key {
    Key::named("gallery-download")
}
pub fn k_tile(index: usize) -> Key {
    Key::indexed("gallery-tile", index as u64)
}
pub fn k_folder() -> Key {
    Key::named("gallery-change")
}
pub fn k_open() -> Key {
    Key::named("gallery-open")
}
pub fn k_retry() -> Key {
    Key::named("gallery-retry")
}
fn k_list() -> Key {
    Key::named("gallery-list")
}

/// What a press on the card asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Close,
    Download,
    ChooseFolder,
    OpenFolder,
    Retry,
}

#[derive(Debug)]
enum Thumb {
    Unasked,
    Asked,
    Arrived(Vec<u8>, (u32, u32)),
    Ready(ImageHandle),
    Failed,
}

#[derive(Debug)]
pub enum Phase {
    Searching,
    Choosing(Choice),
    /// Saved, failed and asked for, and whether it is over.
    Running {
        progress: (usize, usize, usize),
        finished: bool,
    },
}

#[derive(Debug)]
pub struct Card {
    pub view: ViewId,
    /// The view whose download a running card shows; not always the one it is
    /// drawn over.
    pub follows: ViewId,
    pub phase: Phase,
    /// The folder's name under the downloads one, and whether that one is the
    /// standard one.
    pub site: String,
    standard: bool,
    /// The folder chosen for this gallery instead of the site's.
    chosen: Option<PathBuf>,
    thumbs: Vec<Thumb>,
    scroll: ScrollState,
    /// The grid as last laid out: columns, a row's pitch and the list's height.
    grid: Cell<Option<(usize, f32, f32)>>,
    /// When the page was asked for its list.
    asked: Instant,
    /// Tells the thumbnails of this card from an older one's.
    serial: u16,
}

/// The card of one window, and the pictures to give back.
#[derive(Debug, Default)]
pub struct Gallery {
    pub open: Option<Card>,
    dropped: Vec<ImageHandle>,
    serial: u16,
}

/// `rgba` cut to 16:9 about its middle, so that a tile does not stretch it.
fn cropped(rgba: Vec<u8>, (w, h): (u32, u32)) -> (Vec<u8>, (u32, u32)) {
    let (width, height) = (w as usize, h as usize);
    let cut = (
        width.min(height * 16 / 9).max(1),
        height.min(width * 9 / 16).max(1),
    );
    if rgba.len() != width * height * 4 || cut == (width, height) {
        return (rgba, (w, h));
    }
    let (left, top) = ((width - cut.0) / 2, (height - cut.1) / 2);
    let rows = rgba.chunks_exact(width * 4).skip(top).take(cut.1);
    let out = rows
        .flat_map(|row| row[left * 4..(left + cut.0) * 4].iter().copied())
        .collect();
    (out, (cut.0 as u32, cut.1 as u32))
}

impl Gallery {
    /// A card for `view`, searching.
    pub fn search(&mut self, view: ViewId, site: String, standard: bool) {
        self.close();
        self.serial = self.serial.wrapping_add(1);
        self.open = Some(Card {
            view,
            follows: view,
            phase: Phase::Searching,
            site,
            standard,
            chosen: None,
            thumbs: Vec::new(),
            scroll: ScrollState::new(),
            grid: Cell::new(None),
            asked: Instant::now(),
            serial: self.serial,
        });
    }

    /// A card of `view` on a download already under way.
    pub fn watch(
        &mut self,
        view: ViewId,
        site: String,
        standard: bool,
        target: &Target,
        (follows, of): (ViewId, &Queue),
    ) {
        self.search(view, site, standard);
        if let Some(card) = self.open.as_mut() {
            card.follows = follows;
            if let Target::Chosen(dir) = target {
                card.chosen = Some(dir.clone());
            }
            card.phase = Phase::Running {
                progress: of.progress(),
                finished: of.finished(),
            };
        }
    }

    /// A page that listed nothing in [`LIST_WITHIN`] has no images.
    /// `true`: the card moved.
    pub fn give_up(&mut self, now: Instant) -> bool {
        let waited = self.open.as_ref().filter(|c| {
            matches!(c.phase, Phase::Searching) && now.duration_since(c.asked) >= LIST_WITHIN
        });
        let Some(view) = waited.map(|c| c.view) else {
            return false;
        };
        self.listed(view, Choice::default());
        true
    }

    /// Whether one was open.
    pub fn close(&mut self) -> bool {
        let Some(card) = self.open.take() else {
            return false;
        };
        self.dropped
            .extend(card.thumbs.into_iter().filter_map(|t| match t {
                Thumb::Ready(image) => Some(image),
                _ => None,
            }));
        true
    }

    /// Whether the card of `view` still waits for the page's list.
    pub fn searching(&self, view: ViewId) -> bool {
        let card = self.open.as_ref().filter(|c| c.view == view);
        card.is_some_and(|c| matches!(c.phase, Phase::Searching))
    }

    /// The view whose download the card shows as under way.
    pub fn waits_on(&self) -> Option<ViewId> {
        let running = self.open.as_ref().filter(|c| {
            matches!(
                c.phase,
                Phase::Running {
                    finished: false,
                    ..
                }
            )
        });
        running.map(|c| c.follows)
    }

    /// The page's list came; a card that no longer searches keeps its own.
    pub fn listed(&mut self, view: ViewId, choice: Choice) {
        if let Some(card) = self.open.as_mut() {
            if card.view == view && matches!(card.phase, Phase::Searching) {
                card.thumbs = choice.images().iter().map(|_| Thumb::Unasked).collect();
                card.phase = Phase::Choosing(choice);
            }
        }
    }

    /// A press on `key`: what the window has to do, and whether the card took it.
    pub fn click(&mut self, key: Key) -> (bool, Option<Click>) {
        let Some(card) = self.open.as_mut() else {
            return (false, None);
        };
        if key == k_close() {
            return (true, Some(Click::Close));
        }
        if let Phase::Running { progress, finished } = card.phase {
            if key == k_open() && finished {
                return (true, Some(Click::OpenFolder));
            }
            if key == k_retry() && finished && progress.1 > 0 {
                return (true, Some(Click::Retry));
            }
        }
        let Phase::Choosing(choice) = &mut card.phase else {
            return (false, None);
        };
        if key == k_folder() {
            return (true, Some(Click::ChooseFolder));
        }
        if key == k_download() {
            return (true, Some(Click::Download));
        }
        if key == k_size() {
            choice.next_size();
        } else if key == k_all() || key == k_none() {
            choice.set_all(key == k_all());
        } else {
            let Some(index) = (0..choice.images().len()).find(|&i| k_tile(i) == key) else {
                return (false, None);
            };
            choice.toggle(index);
        }
        (true, None)
    }

    /// The person pressed download: the queue, and the card says it runs.
    pub fn press(&mut self) -> Option<(ViewId, Target, Queue)> {
        let card = self.open.as_mut()?;
        let Phase::Choosing(choice) = &card.phase else {
            return None;
        };
        let queue = choice.press()?;
        card.phase = Phase::Running {
            progress: queue.progress(),
            finished: false,
        };
        Some((card.view, card.target(), queue))
    }

    /// The number a folder dialog's answer must carry: this card's.
    pub fn serial(&self) -> Option<u16> {
        self.open.as_ref().map(|c| c.serial)
    }

    /// The folder dialog of card `serial` answered with `dir`.
    pub fn chose(&mut self, serial: u16, dir: PathBuf) {
        if let Some(card) = self.open.as_mut().filter(|c| c.serial == serial) {
            card.chosen = Some(dir);
        }
    }

    /// Shows how the download goes, on a card that says so; `true`: it moved.
    pub fn progress(&mut self, view: ViewId, of: &Queue) -> bool {
        // A card follows the queue of its own page alone.
        let running = |c: &&mut Card| c.follows == view && matches!(c.phase, Phase::Running { .. });
        let Some(card) = self.open.as_mut().filter(running) else {
            return false;
        };
        let now = Phase::Running {
            progress: of.progress(),
            finished: of.finished(),
        };
        let moved = !matches!((&card.phase, &now), (
            Phase::Running { progress: a, finished: b },
            Phase::Running { progress: c, finished: d },
        ) if a == c && b == d);
        card.phase = now;
        moved
    }

    /// The thumbnails to ask for now, by their number.
    pub fn wanted(&mut self) -> Vec<(u32, String)> {
        let Some(card) = self.open.as_mut() else {
            return Vec::new();
        };
        let Phase::Choosing(choice) = &card.phase else {
            return Vec::new();
        };
        let asked = card
            .thumbs
            .iter()
            .filter(|t| matches!(t, Thumb::Asked))
            .count();
        // The rows in view and one to each side; before the first layout, the
        // first ones.
        let near = card.grid.get().map(|(columns, pitch, height)| {
            let top = card.scroll.offset();
            let first = ((top / pitch) as usize).saturating_sub(1);
            let last = ((top + height) / pitch) as usize + 1;
            first * columns..(last + 1) * columns
        });
        let mut out = Vec::new();
        for (at, i) in choice.shown().into_iter().enumerate() {
            if near.as_ref().is_some_and(|near| !near.contains(&at)) {
                continue;
            }
            if asked + out.len() >= ASKING {
                break;
            }
            if matches!(card.thumbs.get(i), Some(Thumb::Unasked)) {
                card.thumbs[i] = Thumb::Asked;
                let tag = u32::from(card.serial) << 16 | i as u32;
                out.push((tag, choice.images()[i].url.clone()));
            }
        }
        out
    }

    pub fn thumbnail_arrived(&mut self, tag: u32, picture: Option<(Vec<u8>, (u32, u32))>) {
        let Some(card) = self
            .open
            .as_mut()
            .filter(|c| u32::from(c.serial) == tag >> 16)
        else {
            return;
        };
        if let Some(thumb) = card.thumbs.get_mut((tag & 0xffff) as usize) {
            if matches!(thumb, Thumb::Asked) {
                *thumb = match picture {
                    Some((rgba, size)) => Thumb::Arrived(rgba, size),
                    None => Thumb::Failed,
                };
            }
        }
    }

    /// Uploads what arrived; the pictures to release.
    pub fn upload(
        &mut self,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        for thumb in self.open.iter_mut().flat_map(|c| &mut c.thumbs) {
            if let Thumb::Arrived(rgba, size) = thumb {
                let (rgba, size) = cropped(std::mem::take(rgba), *size);
                *thumb = upload(&rgba, size).map_or(Thumb::Failed, Thumb::Ready);
            }
        }
        std::mem::take(&mut self.dropped)
    }

    /// The wheel over the grid.
    pub fn wheel(&mut self, key: Key, dy: f32) -> bool {
        // A wheel over a thumbnail comes with the tile's own key.
        let Some(card) = self.open.as_mut().filter(|c| {
            key == wheel_key(k_list()) || (0..c.thumbs.len()).any(|i| key == k_tile(i))
        }) else {
            return false;
        };
        card.scroll.wheel(dy);
        true
    }

    /// The scroll glides, and follows the keyboard's focus.
    pub fn follow(&mut self, cx: &mut impl Follow) {
        if let Some(card) = self.open.as_mut() {
            card.scroll.follow(k_list(), cx);
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> Option<View> {
        let card = self.open.as_ref()?;
        Some(match &card.phase {
            Phase::Searching => message(
                copy::GALLERY_SEARCHING,
                None,
                &[copy::GALLERY_SEARCHING_DETAIL],
                vec![button(
                    k_close(),
                    copy::GALLERY_STOP,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )],
                cx,
            ),
            Phase::Choosing(choice) => card.grid(choice, cx),
            Phase::Running { progress, finished } => card.running(*progress, *finished, cx),
        })
    }
}

/// The width inside a small card.
fn small_room(cx: &ViewCx<'_>) -> f32 {
    DialogSize::Wide.width(cx.size.0, cx.theme) - 2.0 * cx.theme.spacing.lg
}

/// How far a download under way is: `of` from 0 to 1 of `width`.
fn bar(of: f32, width: f32) -> View {
    let part = |key, width: f32, role| {
        view::draw(
            Key::named(key),
            vec![DrawPart {
                shape: DrawShape::Plate { radius: BAR / 2.0 },
                ink: Ink::of(role),
            }],
        )
        .size(width, BAR)
    };
    part("gallery-track", width, Role::ControlFill).child(part(
        "gallery-done",
        (width * of.clamp(0.0, 1.0)).floor(),
        Role::Accent,
    ))
}

/// A small card: a title, what goes under it, some lines and its buttons.
fn message(
    title: &str,
    under: Option<View>,
    lines: &[&str],
    acts: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let type_scale = cx.theme.type_scale;
    let mut body = view::col(Key::named("gallery-message"))
        .gap(cx.theme.spacing.md)
        .child(line(
            Key::named("gallery-title"),
            title,
            small_room(cx),
            type_scale.body,
            Weight::Semibold,
            Role::TextHi,
        ))
        .children(under);
    for (i, text) in lines.iter().enumerate() {
        body = body.child(view::text(
            Key::indexed("gallery-line", i as u64),
            text,
            text_style(type_scale.caption, Weight::Regular, Role::TextLo),
        ));
    }
    let mut row = view::row(Key::named("gallery-acts")).gap(cx.theme.spacing.sm);
    row.style.flex_wrap = taffy::FlexWrap::Wrap;
    sized(
        DialogSize::Wide,
        body.child(acts.into_iter().fold(row, View::child)),
    )
}

impl Card {
    /// Where this card's gallery goes.
    pub fn target(&self) -> Target {
        match &self.chosen {
            Some(dir) => Target::Chosen(dir.clone()),
            None => Target::Site(self.site.clone()),
        }
    }

    fn folder_label(&self) -> String {
        match &self.chosen {
            Some(dir) => dir.display().to_string(),
            None => copy::gallery_folder(&self.site, self.standard),
        }
    }

    /// Under way, or over: with what failed and a way to try it again.
    fn running(
        &self,
        (done, failed, total): (usize, usize, usize),
        finished: bool,
        cx: &ViewCx<'_>,
    ) -> View {
        let folder = self.folder_label();
        let act = |key, label, kind| button(key, label, kind, true, cx);
        if !finished {
            let of = (done + failed) as f32 / total.max(1) as f32;
            let lost = (failed > 0).then(|| copy::gallery_failed(failed));
            let started = copy::gallery_started(total, &folder);
            let mut lines = vec![started.as_str(), copy::GALLERY_ELSEWHERE];
            lines.extend(lost.as_deref());
            let cancel = act(k_close(), copy::GALLERY_CANCEL, ButtonKind::Cancel);
            return message(
                &copy::gallery_progress(done, total),
                Some(bar(of, small_room(cx))),
                &lines,
                vec![cancel],
                cx,
            );
        }
        let close = act(k_close(), copy::GALLERY_CLOSE, ButtonKind::Cancel);
        let open = act(k_open(), copy::GALLERY_OPEN, ButtonKind::Normal);
        if failed == 0 {
            let started = copy::gallery_started(total, &folder);
            let title = copy::gallery_finished(done);
            return message(&title, None, &[&started], vec![close, open], cx);
        }
        let rest = (done > 0).then(|| copy::gallery_rest(done, &folder));
        let lines: Vec<&str> = rest.as_deref().into_iter().collect();
        let retry = act(k_retry(), copy::GALLERY_RETRY, ButtonKind::Main);
        let title = copy::gallery_failed(failed);
        message(&title, None, &lines, vec![close, open, retry], cx)
    }

    fn grid(&self, choice: &Choice, cx: &ViewCx<'_>) -> View {
        let size = DialogSize::Sheet {
            max: CARD,
            inset: INSET,
        };
        let pad = 2.0 * cx.theme.spacing.lg;
        let room = (size.width(cx.size.0, cx.theme) - pad).max(TILE);
        let shown = choice.shown();
        let count = choice.count();
        let type_scale = cx.theme.type_scale;

        // Fixed rows, none of which wraps, so that the list's height is known.
        let title = centred(view::row(Key::named("gallery-head")).gap(cx.theme.spacing.sm))
            .child(line(
                Key::named("gallery-title"),
                copy::GALLERY_TITLE,
                room / 2.0,
                type_scale.body,
                Weight::Semibold,
                Role::TextHi,
            ))
            .child(line(
                Key::named("gallery-counts"),
                &copy::gallery_counts(choice.images().len(), count),
                room / 2.0 - cx.theme.spacing.sm,
                type_scale.caption,
                Weight::Regular,
                Role::TextLo,
            ));
        let size_label = copy::gallery_size(choice.min_side());
        let filters = view::row(Key::named("gallery-filters"))
            .gap(cx.theme.spacing.sm)
            .child(button(k_size(), &size_label, ButtonKind::Normal, true, cx))
            .child(button(
                k_all(),
                copy::GALLERY_ALL,
                ButtonKind::Normal,
                true,
                cx,
            ))
            .child(button(
                k_none(),
                copy::GALLERY_NONE,
                ButtonKind::Normal,
                true,
                cx,
            ));

        let folder = centred(view::row(Key::named("gallery-where")).gap(cx.theme.spacing.sm))
            .child(line(
                Key::named("gallery-folder"),
                &self.folder_label(),
                room * 0.5,
                type_scale.caption,
                Weight::Regular,
                Role::TextLo,
            ))
            .child(button(
                k_folder(),
                copy::GALLERY_CHANGE,
                ButtonKind::Normal,
                true,
                cx,
            ));
        let acts = view::row(Key::named("gallery-acts"))
            .gap(cx.theme.spacing.sm)
            .child(button(
                k_close(),
                copy::GALLERY_CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button_with_icon(
                k_download(),
                "arrow-down",
                &copy::gallery_download(count),
                ButtonKind::Main,
                count > 0,
                cx,
            ));
        // One row where it holds both, else the folder over the buttons.
        let wide = room >= FOOT_ONE_ROW;
        let mut foot = if wide {
            centred(view::row(Key::named("gallery-foot")))
        } else {
            view::col(Key::named("gallery-foot"))
        }
        .gap(cx.theme.spacing.sm);
        if wide {
            foot.style.justify_content = taffy::JustifyContent::SPACE_BETWEEN;
        }
        let foot = foot.child(folder).child(acts);

        let rows = if wide { 2.0 } else { 3.0 };
        let buttons = rows * cx.theme.control.capsule_height;
        let chrome = buttons + 1.5 * type_scale.body + 4.0 * cx.theme.spacing.md;
        let height = size.height(cx.size.1).unwrap_or(CARD.1);
        let height = (height - pad - chrome).max(cx.theme.control.capsule_height);
        let list = if shown.is_empty() {
            view::col(Key::named("gallery-empty"))
                .gap(cx.theme.spacing.sm)
                .child(view::text(
                    Key::named("gallery-empty-title"),
                    copy::GALLERY_EMPTY,
                    text_style(type_scale.body, Weight::Semibold, Role::TextHi),
                ))
                .child(view::text(
                    Key::named("gallery-empty-detail"),
                    copy::GALLERY_EMPTY_DETAIL,
                    text_style(type_scale.caption, Weight::Regular, Role::TextLo),
                ))
        } else {
            self.tiles(choice, &shown, (room, height), cx)
        };
        sized(
            size,
            view::col(Key::named("gallery"))
                .gap(cx.theme.spacing.md)
                .child(title)
                .child(filters)
                .child(scroll_area(k_list(), &self.scroll, height, list))
                .child(foot),
        )
    }

    fn tiles(
        &self,
        choice: &Choice,
        shown: &[usize],
        (room, height): (f32, f32),
        cx: &ViewCx<'_>,
    ) -> View {
        let columns = (((room - 2.0 * RING + GAP) / (TILE + GAP)) as usize).max(1);
        let width = ((room - 2.0 * RING - GAP * (columns - 1) as f32) / columns as f32).floor();
        let pitch = thumbnail_height(width) + CAPTION + GAP;
        self.grid.set(Some((columns, pitch, height)));
        let mut grid = view::col(Key::named("gallery-rows")).gap(GAP).padding(RING);
        for (row, cells) in shown.chunks(columns).enumerate() {
            let mut line_of = view::row(Key::indexed("gallery-row", row as u64)).gap(GAP);
            for &i in cells {
                line_of = line_of.child(self.tile(choice, i, width, cx));
            }
            grid = grid.child(line_of);
        }
        grid
    }

    fn tile(&self, choice: &Choice, index: usize, width: f32, cx: &ViewCx<'_>) -> View {
        let state = match self.thumbs.get(index) {
            Some(Thumb::Ready(image)) => ThumbState::Ready(*image),
            Some(Thumb::Failed) => ThumbState::Failed,
            _ => ThumbState::Loading,
        };
        let ready = matches!(state, ThumbState::Ready(_));
        let mut picture = thumbnail(
            k_tile(index),
            state,
            choice.is_chosen(index),
            (width, thumbnail_height(width)),
            cx,
        );
        // An image without a thumbnail is chosen like any other.
        if !ready {
            picture = picture.interactive().focusable();
        }
        let image = &choice.images()[index];
        let size = if image.width > 0 && image.height > 0 {
            format!("{} × {}", image.width, image.height)
        } else {
            String::new()
        };
        picture = picture.label(copy::gallery_image(
            index + 1,
            choice.images().len(),
            &size,
            choice.is_chosen(index),
        ));
        let mut tile = view::col(Key::indexed("gallery-cell", index as u64)).width(width);
        tile.style.align_items = AlignItems::CENTER;
        tile.child(picture).child(
            view::text(
                Key::indexed("gallery-size-of", index as u64),
                &size,
                text_style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
            )
            .height(CAPTION),
        )
    }
}

#[cfg(test)]
mod tests;
