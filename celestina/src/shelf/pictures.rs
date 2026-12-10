//! What the shelf holds of each minimized window's picture: which windows were
//! asked for, the bytes that wait for the painter, the textures and when they
//! go. One [`Pictures`] serves every output's shelf, because one painter does.
//!
//! - A window is **asked** when it enters the list, newest first, while fewer
//!   than [`MAX_PICTURES`] windows are held. The capture link answers a window
//!   without a picture with nothing at all, and may drop a wish, so the mark
//!   lives only while the window is listed, or is leaving and holds its picture
//!   during its fade. Once it has left, a later entry asks it again.
//! - A click **releases** a window's picture for the restore's [`HOLD`]. A
//!   window still listed when that ends was not restored: its mark is
//!   forgotten, and the next [`Pictures::sync`] asks it again.
//! - A reply waits as **bytes** until [`Pictures::upload`]; the upload takes
//!   them. A release, the end of a fade and [`Pictures::clear`] drop bytes that
//!   still wait.
//! - A **texture** that goes (its window's fade ended, a click released it, a
//!   newer reply replaced it) comes back through [`Settled::freed`], or through
//!   [`Pictures::clear`], for the caller to free.
//!
//! Nothing here stores or logs a pixel or a title, and `Debug` prints ids and
//! sizes only.

use std::{
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};

use celestina_paint::{Painter, PixmapId, Role, Theme};
use celestina_shell::thumbnail::{BakeStyle, Baked};

use super::{
    layout::BOX,
    state::{HOLD, SIZE_HOVER},
};
use crate::{capture::windows::ShelfReply, providers::tile_sizes::TileSizes};

/// How many windows are held at once: asked, pictured or fading.
pub const MAX_PICTURES: usize = 64;
/// The highest output scale a picture is baked for.
const MAX_SCALE: f64 = 4.0;

/// The output scale a picture is made for.
fn bake_scale(scale: f64) -> f64 {
    if scale.is_finite() {
        scale.clamp(1.0, MAX_SCALE)
    } else {
        1.0
    }
}

/// `length` logical px of a thumbnail at its largest (under the pointer), in
/// device px at `scale`. [`SIZE_HOVER`] as an `f32` is just under 1.06, so a
/// whole product, such as 160 at scale 2.5, is not rounded up past itself.
fn hovered(length: f32, scale: f64) -> f64 {
    f64::from(length) * f64::from(SIZE_HOVER) * bake_scale(scale)
}

/// The card as it shows on a window: [`Role::Card`] is translucent, and a
/// picture's backing is opaque, so it is composited over [`Role::Canvas`].
fn opaque_card(theme: &Theme) -> [u8; 3] {
    let card = theme.color(Role::Card);
    let under = theme.color(Role::Canvas);
    let mix = |over: u8, below: u8| {
        (f32::from(below) + (f32::from(over) - f32::from(below)) * card.3).round() as u8
    };
    [
        mix(card.0, under.0),
        mix(card.1, under.1),
        mix(card.2, under.2),
    ]
}

/// How the shelf's pictures are finished at output scale `scale`: backing
/// [`opaque_card`], hairline [`Role::DividerStrong`] with its alpha as a byte,
/// and the small radius at the hovered size. `scale` as [`within`] takes it.
#[must_use]
pub fn bake_style(theme: &Theme, scale: f64) -> BakeStyle {
    let line = theme.color(Role::DividerStrong);
    let alpha = (line.3 * 255.0).round().clamp(0.0, 255.0) as u8;
    BakeStyle {
        backing: opaque_card(theme),
        hairline: [line.0, line.1, line.2, alpha],
        radius: hovered(theme.radius_sm, scale).round() as u32,
    }
}

/// The box a picture must fit at `scale`, in device px: the thumbnail's box at
/// its hovered size, rounded up. `scale` is used clamped to 1..=4; 1 when not
/// finite. The caller passes the highest scale among its outputs.
#[must_use]
pub fn within(scale: f64) -> (u32, u32) {
    let side = |length: f32| hovered(length, scale).ceil() as u32;
    (side(BOX.0), side(BOX.1))
}

/// What is held of one window's picture.
#[derive(Debug)]
enum Held {
    /// Asked, and no reply yet.
    Asked,
    /// A reply's bytes, for the painter to take.
    Waiting(Baked),
    /// Uploaded.
    Shown { id: PixmapId, content: (u32, u32) },
    /// No picture to draw, its size known: the upload failed, or is under way.
    Boxed { content: (u32, u32) },
    /// A click restored the window: nothing more is taken for it. A window
    /// still listed at `until` is forgotten, to be asked again.
    Released { until: Instant },
}

impl Held {
    /// Whether there is a picture to draw, now or after the next upload.
    fn pictured(&self) -> bool {
        matches!(self, Held::Waiting(_) | Held::Shown { .. })
    }

    fn texture(&self) -> Option<PixmapId> {
        match self {
            Held::Shown { id, .. } => Some(*id),
            _ => None,
        }
    }

    fn content(&self) -> Option<(u32, u32)> {
        match self {
            Held::Waiting(picture) => Some(picture.content()),
            Held::Shown { content, .. } | Held::Boxed { content } => Some(*content),
            Held::Asked | Held::Released { .. } => None,
        }
    }
}

/// One asked window.
#[derive(Debug)]
struct Entry {
    held: Held,
    /// When the fade of a window that left the list ends; `None` while listed.
    leaving: Option<Instant>,
}

impl Entry {
    /// When the entry is forgotten: the end of its fade, or of the restore's
    /// hold of a released one. A leaving entry is never a released one.
    fn ends(&self) -> Option<Instant> {
        match self.held {
            Held::Released { until } => Some(until),
            _ => self.leaving,
        }
    }
}

/// What the shelf holds of each window's picture. `Debug` prints ids and sizes.
#[derive(Debug, Default)]
pub struct Pictures {
    kept: BTreeMap<u64, Entry>,
    /// Textures nothing shows any more, until the next settle.
    dead: Vec<PixmapId>,
}

/// What became free and when to look again.
#[derive(Debug, Default, PartialEq)]
pub struct Settled {
    /// Textures for the caller to free.
    pub freed: Vec<PixmapId>,
    /// When the next fade, or the next restore's hold, ends.
    pub due: Option<Instant>,
}

impl Pictures {
    /// The list changed (`listed` newest first): the windows to ask now. A
    /// window that left the list keeps its picture until `now + fade`; one
    /// without a picture is forgotten at once. Call it again after a settle
    /// that forgot a window: a place may be free, or a restore that did not
    /// happen leaves its window to be asked.
    pub fn sync(&mut self, listed: &[u64], now: Instant, fade: Duration) -> Vec<u64> {
        // A fade that has ended is over even if no settle ran: its window is
        // asked again if it is back.
        self.expire(now);
        let present: HashSet<u64> = listed.iter().copied().collect();
        let until = now.checked_add(fade).unwrap_or(now);
        self.kept.retain(|window, entry| {
            if present.contains(window) {
                entry.leaving = None;
                return true;
            }
            entry.leaving.get_or_insert(until);
            entry.held.pictured()
        });
        // Without a fade, what just left is over too.
        self.expire(now);
        let mut asked = Vec::new();
        for &window in listed {
            if self.kept.len() >= MAX_PICTURES {
                break;
            }
            self.kept.entry(window).or_insert_with(|| {
                asked.push(window);
                Entry {
                    held: Held::Asked,
                    leaving: None,
                }
            });
        }
        asked
    }

    /// A reply the link took. False, and nothing kept, when its window is not
    /// listed or was released. A second reply replaces the first.
    pub fn take(&mut self, reply: ShelfReply) -> bool {
        let Some(entry) = self.kept.get_mut(&reply.window) else {
            return false;
        };
        if entry.leaving.is_some() || matches!(entry.held, Held::Released { .. }) {
            return false;
        }
        self.dead.extend(entry.held.texture());
        entry.held = Held::Waiting(reply.picture);
        true
    }

    /// Uploads what waits; a failed upload leaves the box and is logged once
    /// (sizes only). The bytes are dropped either way.
    pub fn upload(&mut self, painter: &mut Painter) {
        for (window, picture) in self.take_waiting() {
            let texture = painter
                .upload_rgba(&picture.rgba, picture.width, picture.height)
                .inspect_err(|err| {
                    tracing::warn!(
                        %err,
                        width = picture.width,
                        height = picture.height,
                        "shelf: a window picture could not be uploaded; its box stays"
                    );
                })
                .ok();
            self.uploaded(window, texture);
        }
    }

    /// Moves out the bytes that wait; their windows show the box until
    /// [`Pictures::uploaded`] says otherwise.
    pub(super) fn take_waiting(&mut self) -> Vec<(u64, Baked)> {
        let mut waiting = Vec::new();
        for (&window, entry) in &mut self.kept {
            let Held::Waiting(picture) = &entry.held else {
                continue;
            };
            let boxed = Held::Boxed {
                content: picture.content(),
            };
            if let Held::Waiting(picture) = std::mem::replace(&mut entry.held, boxed) {
                waiting.push((window, picture));
            }
        }
        waiting
    }

    /// The painter's answer for the bytes taken for `window`.
    pub(super) fn uploaded(&mut self, window: u64, texture: Option<PixmapId>) {
        let Some(entry) = self.kept.get_mut(&window) else {
            self.dead.extend(texture);
            return;
        };
        match (texture, &entry.held) {
            (Some(id), &Held::Boxed { content }) => entry.held = Held::Shown { id, content },
            // A leaving window with no picture has nothing to fade.
            (None, _) if entry.leaving.is_some() => {
                self.kept.remove(&window);
            }
            // A texture nothing took is freed; a listed box stays a box.
            (stray, _) => self.dead.extend(stray),
        }
    }

    /// The texture and the picture's own size (content, without the border),
    /// once uploaded.
    #[must_use]
    pub fn get(&self, window: u64) -> Option<(PixmapId, (u32, u32))> {
        match self.kept.get(&window)?.held {
            Held::Shown { id, content } => Some((id, content)),
            _ => None,
        }
    }

    /// Whether a picture arrived for `window`, uploaded or not: its proportion
    /// is known.
    #[must_use]
    pub fn content(&self, window: u64) -> Option<(u32, u32)> {
        self.kept.get(&window)?.held.content()
    }

    /// The window's picture goes at `now` (a click restored it). A listed
    /// window stays asked: it is not asked again before it has left the list,
    /// or before the restore's [`HOLD`] has ended with it still listed.
    pub fn release(&mut self, window: u64, now: Instant) {
        let Some(entry) = self.kept.get_mut(&window) else {
            return;
        };
        self.dead.extend(entry.held.texture());
        if entry.leaving.is_some() {
            self.kept.remove(&window);
        } else {
            entry.held = Held::Released { until: now + HOLD };
        }
    }

    /// Forgets the windows whose fade, or restore's hold, has ended by `now`.
    fn expire(&mut self, now: Instant) {
        let dead = &mut self.dead;
        self.kept.retain(|_, entry| {
            let over = entry.ends().is_some_and(|until| until <= now);
            if over {
                dead.extend(entry.held.texture());
            }
            !over
        });
    }

    /// Pictures whose fade ended are freed, and the released marks whose hold
    /// ended are forgotten.
    pub fn settle(&mut self, now: Instant) -> Settled {
        self.expire(now);
        Settled {
            freed: std::mem::take(&mut self.dead),
            due: self.kept.values().filter_map(Entry::ends).min(),
        }
    }

    /// A lock, or the duty going off: everything goes and a new generation may
    /// ask again. The textures are for the caller to free.
    pub fn clear(&mut self) -> Vec<PixmapId> {
        let mut freed = std::mem::take(&mut self.dead);
        freed.extend(
            std::mem::take(&mut self.kept)
                .into_values()
                .filter_map(|entry| entry.held.texture()),
        );
        freed
    }

    /// How many windows are held: asked, pictured or fading, never above
    /// [`MAX_PICTURES`].
    #[must_use]
    pub fn len(&self) -> usize {
        self.kept.len()
    }

    /// Whether no window is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }
}

/// The proportion the shelf uses for `window`: its picture's, else the last
/// tile size, else [`BOX`].
#[must_use]
pub fn proportion(window: u64, pictures: &Pictures, sizes: &TileSizes) -> (f32, f32) {
    if let Some((width, height)) = pictures.content(window) {
        return (width as f32, height as f32);
    }
    sizes
        .get(window)
        .map_or(BOX, |(width, height)| (width as f32, height as f32))
}

#[cfg(test)]
mod tests {
    use celestina_paint::{PixmapId, Theme};
    use celestina_shell::thumbnail::{BakeStyle, Baked};

    use super::*;
    use crate::providers::{niri, tile_sizes::TileSizes};

    const FADE: Duration = Duration::from_millis(150);

    /// `at` milliseconds after `t0`.
    fn ms(t0: Instant, at: u64) -> Instant {
        t0 + Duration::from_millis(at)
    }

    /// A reply whose picture is `width` by `height` texels, border included.
    fn sized(window: u64, width: u32, height: u32, byte: u8) -> ShelfReply {
        ShelfReply {
            generation: 1,
            window,
            picture: Baked {
                width,
                height,
                rgba: vec![byte; (width * height * 4) as usize],
            },
        }
    }

    fn reply(window: u64) -> ShelfReply {
        sized(window, 174, 119, 0)
    }

    /// What [`Pictures::upload`] does, with `texture` as the painter's answer
    /// for `window`. The windows whose bytes it took.
    fn paint(pictures: &mut Pictures, texture: Option<PixmapId>) -> Vec<u64> {
        pictures
            .take_waiting()
            .into_iter()
            .map(|(window, _bytes)| {
                pictures.uploaded(window, texture);
                window
            })
            .collect()
    }

    /// Window 7, listed, its picture uploaded as texture 1.
    fn shown(t0: Instant) -> Pictures {
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        assert_eq!(paint(&mut pictures, Some(PixmapId(1))), [7]);
        pictures
    }

    #[test]
    fn one_bake_is_asked_at_the_highest_scale() {
        assert_eq!(within(1.0), (170, 115));
        assert_eq!(within(1.5), (255, 172));
        assert_eq!(within(2.5), (424, 287));
        assert_eq!(within(f64::NAN), (170, 115));
        assert_eq!(within(f64::INFINITY), (170, 115));
        assert_eq!(within(0.5), within(1.0));
        assert_eq!(within(9.0), within(4.0));
        let theme = Theme::dark();
        assert_eq!(
            bake_style(&theme, 1.5),
            BakeStyle {
                backing: [32, 33, 37],
                hairline: [255, 255, 255, 36],
                radius: 13,
            }
        );
        assert_eq!(bake_style(&theme, 1.0).radius, 8);
        assert_eq!(bake_style(&theme, 2.5).radius, 21);
        assert_eq!(bake_style(&theme, f64::NAN), bake_style(&theme, 1.0));
        assert_eq!(bake_style(&theme, 9.0), bake_style(&theme, 4.0));
    }

    #[test]
    fn a_window_that_enters_the_list_is_asked_once() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        assert_eq!(pictures.sync(&[7], t0, FADE), [7]);
        assert_eq!(pictures.sync(&[7], t0, FADE), [0u64; 0]);
        assert_eq!(pictures.sync(&[8, 7], t0, FADE), [8]);
        assert!(pictures.take(reply(7)));
        assert_eq!(pictures.sync(&[8], t0, FADE), [0u64; 0]);
        assert_eq!(pictures.sync(&[8, 7], ms(t0, 100), FADE), [0u64; 0]);
        assert_eq!(pictures.content(7), Some((170, 115)));
    }

    #[test]
    fn at_most_sixty_four_pictures_are_asked_newest_first() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        let ids: Vec<u64> = (1..=100).rev().collect();
        assert_eq!(pictures.sync(&ids, t0, FADE), ids[..MAX_PICTURES]);
        assert_eq!(pictures.sync(&ids, t0, FADE), [0u64; 0]);
        assert_eq!(pictures.len(), MAX_PICTURES);
        // Window 100 has its picture, so it keeps its place while it fades.
        assert!(pictures.take(reply(100)));
        assert_eq!(pictures.sync(&ids[1..], t0, FADE), [0u64; 0]);
        assert_eq!(pictures.len(), MAX_PICTURES);
        pictures.settle(ms(t0, 150));
        assert_eq!(pictures.sync(&ids[1..], ms(t0, 150), FADE), [36]);
        assert_eq!(pictures.len(), MAX_PICTURES);
    }

    #[test]
    fn a_window_without_a_picture_gives_its_place_up_at_once() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        let ids: Vec<u64> = (1..=100).rev().collect();
        pictures.sync(&ids, t0, FADE);
        assert_eq!(pictures.sync(&ids[1..], t0, FADE), [36]);
        assert_eq!(pictures.len(), MAX_PICTURES);
    }

    #[test]
    fn a_window_that_left_without_a_picture_is_asked_again() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert_eq!(pictures.sync(&[], t0, FADE), [0u64; 0]);
        assert!(pictures.is_empty());
        assert_eq!(pictures.settle(t0), Settled::default());
        assert_eq!(pictures.sync(&[7], t0, FADE), [7]);
    }

    #[test]
    fn a_window_that_returns_after_its_fade_is_asked_again() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, FADE);
        // No settle ran in between: the list itself sees that the fade ended.
        assert_eq!(pictures.sync(&[7], ms(t0, 150), FADE), [7]);
        assert_eq!(pictures.get(7), None);
        assert_eq!(pictures.content(7), None);
        assert_eq!(pictures.settle(ms(t0, 150)).freed, [PixmapId(1)]);
    }

    #[test]
    fn a_window_that_returns_within_its_fade_keeps_its_picture() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, FADE);
        assert_eq!(pictures.sync(&[7], ms(t0, 149), FADE), [0u64; 0]);
        assert_eq!(pictures.settle(ms(t0, 500)), Settled::default());
        assert_eq!(pictures.get(7), Some((PixmapId(1), (170, 115))));
    }

    #[test]
    fn a_reply_is_kept_until_the_painter_takes_it() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert_eq!(pictures.content(7), None);
        assert!(pictures.take(reply(7)));
        assert_eq!(pictures.content(7), Some((170, 115)));
        assert_eq!(pictures.get(7), None);
        assert_eq!(paint(&mut pictures, Some(PixmapId(4))), [7]);
        assert_eq!(pictures.get(7), Some((PixmapId(4), (170, 115))));
        assert_eq!(pictures.content(7), Some((170, 115)));
        // The bytes went with the upload: nothing waits any more.
        assert_eq!(paint(&mut pictures, Some(PixmapId(5))), [0u64; 0]);
    }

    #[test]
    fn a_failed_upload_leaves_the_box_and_is_not_tried_again() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        assert_eq!(paint(&mut pictures, None), [7]);
        assert_eq!(pictures.get(7), None);
        assert_eq!(pictures.content(7), Some((170, 115)));
        assert_eq!(paint(&mut pictures, None), [0u64; 0]);
        // It holds no picture, so leaving forgets it at once.
        pictures.sync(&[], t0, FADE);
        assert!(pictures.is_empty());
    }

    #[test]
    fn a_picture_that_waits_through_the_fade_is_uploaded_and_freed() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        pictures.sync(&[], t0, FADE);
        assert_eq!(paint(&mut pictures, Some(PixmapId(2))), [7]);
        assert_eq!(pictures.settle(ms(t0, 150)).freed, [PixmapId(2)]);
        assert!(pictures.is_empty());
    }

    #[test]
    fn a_failed_upload_during_the_fade_forgets_the_window() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        pictures.sync(&[], t0, FADE);
        assert_eq!(paint(&mut pictures, None), [7]);
        assert!(pictures.is_empty());
        assert_eq!(pictures.settle(t0), Settled::default());
    }

    #[test]
    fn a_waiting_picture_is_dropped_when_its_fade_ends() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        pictures.sync(&[], t0, FADE);
        assert_eq!(pictures.settle(ms(t0, 150)), Settled::default());
        assert!(pictures.is_empty());
        assert_eq!(paint(&mut pictures, Some(PixmapId(2))), [0u64; 0]);
    }

    #[test]
    fn a_second_reply_replaces_the_picture_and_frees_the_old_texture() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        assert!(pictures.take(sized(7, 174, 100, 0)));
        assert_eq!(pictures.content(7), Some((170, 96)));
        assert_eq!(pictures.get(7), None);
        assert_eq!(
            pictures.settle(t0),
            Settled {
                freed: vec![PixmapId(1)],
                due: None,
            }
        );
        assert_eq!(paint(&mut pictures, Some(PixmapId(2))), [7]);
        assert_eq!(pictures.get(7), Some((PixmapId(2), (170, 96))));
        assert_eq!(pictures.len(), 1);
    }

    #[test]
    fn a_picture_for_a_window_no_longer_listed_is_dropped() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        pictures.sync(&[], t0, FADE);
        assert!(!pictures.take(reply(7)));
        assert_eq!(pictures.len(), 0);
        assert!(!pictures.take(reply(9)));
        assert!(pictures.is_empty());
    }

    #[test]
    fn a_picture_for_a_leaving_window_is_dropped() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, FADE);
        assert!(!pictures.take(sized(7, 174, 100, 0)));
        assert_eq!(pictures.get(7), Some((PixmapId(1), (170, 115))));
        assert_eq!(paint(&mut pictures, Some(PixmapId(2))), [0u64; 0]);
    }

    #[test]
    fn a_reply_after_a_lock_is_dropped() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert_eq!(pictures.clear(), [PixmapId(0); 0]);
        assert!(!pictures.take(reply(7)));
        assert!(pictures.is_empty());
    }

    #[test]
    fn a_window_that_leaves_keeps_its_picture_for_the_fade_then_frees_it() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, FADE);
        assert_eq!(
            pictures.settle(ms(t0, 100)),
            Settled {
                freed: Vec::new(),
                due: Some(ms(t0, 150)),
            }
        );
        // A later list without it does not start the fade over.
        pictures.sync(&[], ms(t0, 120), FADE);
        assert_eq!(pictures.get(7), Some((PixmapId(1), (170, 115))));
        assert_eq!(
            pictures.settle(ms(t0, 150)),
            Settled {
                freed: vec![PixmapId(1)],
                due: None,
            }
        );
        assert!(pictures.is_empty());
        assert_eq!(pictures.settle(ms(t0, 200)), Settled::default());
    }

    #[test]
    fn the_next_look_is_at_the_first_fade_to_end() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[8, 7], t0, FADE);
        assert!(pictures.take(reply(7)));
        assert!(pictures.take(reply(8)));
        pictures.sync(&[8], t0, FADE);
        pictures.sync(&[], ms(t0, 50), FADE);
        assert_eq!(pictures.settle(ms(t0, 60)).due, Some(ms(t0, 150)));
        assert_eq!(pictures.settle(ms(t0, 150)).due, Some(ms(t0, 200)));
        assert_eq!(pictures.settle(ms(t0, 200)).due, None);
    }

    #[test]
    fn without_a_fade_a_window_that_leaves_is_forgotten_at_once() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, Duration::ZERO);
        assert!(pictures.is_empty());
        assert_eq!(
            pictures.settle(t0),
            Settled {
                freed: vec![PixmapId(1)],
                due: None,
            }
        );
    }

    #[test]
    fn a_click_restore_frees_the_picture_at_once() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.release(7, t0);
        assert_eq!(pictures.get(7), None);
        assert_eq!(pictures.content(7), None);
        assert_eq!(
            pictures.settle(t0),
            Settled {
                freed: vec![PixmapId(1)],
                due: Some(ms(t0, 1200)),
            }
        );
        // The hold ends: the mark goes, and nothing is freed twice.
        assert_eq!(pictures.settle(ms(t0, 1200)), Settled::default());
        assert!(pictures.is_empty());
    }

    #[test]
    fn a_released_window_stays_asked_while_it_is_listed() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(reply(7)));
        pictures.release(7, t0);
        // The bytes went with the release, and no later one is taken.
        assert_eq!(paint(&mut pictures, Some(PixmapId(3))), [0u64; 0]);
        assert!(!pictures.take(reply(7)));
        assert_eq!(pictures.content(7), None);
        assert_eq!(pictures.sync(&[7], t0, FADE), [0u64; 0]);
        pictures.sync(&[], t0, FADE);
        assert!(pictures.is_empty());
        assert_eq!(pictures.sync(&[7], t0, FADE), [7]);
    }

    #[test]
    fn a_release_during_the_fade_forgets_the_window() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        pictures.sync(&[], t0, FADE);
        pictures.release(7, t0);
        pictures.release(9, t0);
        assert!(pictures.is_empty());
        assert_eq!(
            pictures.settle(t0),
            Settled {
                freed: vec![PixmapId(1)],
                due: None,
            }
        );
        assert_eq!(pictures.sync(&[7], t0, FADE), [7]);
    }

    #[test]
    fn a_lock_frees_everything_and_the_next_list_asks_again() {
        let t0 = Instant::now();
        let mut pictures = shown(t0);
        // A replaced texture not settled yet, a shown one and waiting bytes.
        pictures.sync(&[9, 8, 7], t0, FADE);
        assert!(pictures.take(reply(7)));
        assert_eq!(paint(&mut pictures, Some(PixmapId(2))), [7]);
        assert!(pictures.take(reply(8)));
        assert_eq!(pictures.clear(), [PixmapId(1), PixmapId(2)]);
        assert!(pictures.is_empty());
        assert_eq!(paint(&mut pictures, Some(PixmapId(3))), [0u64; 0]);
        assert_eq!(pictures.settle(t0), Settled::default());
        assert_eq!(pictures.clear(), [PixmapId(0); 0]);
        assert_eq!(pictures.sync(&[7], t0, FADE), [7]);
    }

    #[test]
    fn a_picture_gives_its_own_proportion() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        let mut sizes = TileSizes::default();
        assert_eq!(proportion(7, &pictures, &sizes), (160.0, 108.0));
        sizes.record(&niri::NiriModel {
            windows: vec![niri::Window {
                id: 7,
                tile_size: (1256, 1360),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(proportion(7, &pictures, &sizes), (1256.0, 1360.0));
        pictures.sync(&[7], t0, FADE);
        assert!(pictures.take(sized(7, 174, 100, 0)));
        assert_eq!(proportion(7, &pictures, &sizes), (170.0, 96.0));
    }

    #[test]
    fn pictures_print_sizes_not_pixels() {
        let t0 = Instant::now();
        let mut pictures = Pictures::default();
        pictures.sync(&[7], t0, FADE);
        let held = sized(7, 174, 119, 171);
        assert!(!format!("{held:?}").contains("171"));
        assert!(pictures.take(held));
        let printed = format!("{pictures:?}");
        assert!(printed.contains('7'), "{printed}");
        assert!(printed.contains("174"), "{printed}");
        assert!(printed.contains("119"), "{printed}");
        assert!(!printed.contains("171"), "{printed}");
        assert!(printed.len() < 400, "{}", printed.len());
    }
}
