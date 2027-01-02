//! The capsule that says what a video key did, over the top of the video (speed and skips), or a short word of Berilo's over the page. State and view.

use std::time::{Duration, Instant};

use berilo_engine::{
    bridge::{FieldRect, VideoCue},
    seam::ViewId,
};
use celestina_app::{Glide, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, View};

/// How long the capsule stays, and how long it takes to go.
pub const SHOWN_FOR: Duration = Duration::from_millis(800);
/// Longer than any question stays unanswered.
const ASKED_FOR: Duration = Duration::from_secs(86_400);
const FADE: Duration = Duration::from_millis(120);
/// The approved preview's measures.
const HEIGHT: f32 = 40.0;
const FROM_TOP: f32 = 16.0;
const PADDING: f32 = 18.0;
const GAP: f32 = 10.0;
const ICON: f32 = 16.0;
/// Room the widest words need, under a video narrower than them.
const MIN_BAND: f32 = 260.0;

struct Shown {
    view: ViewId,
    icon: &'static str,
    words: String,
    /// The video's place; none for a word about the page.
    rect: Option<FieldRect>,
    until: Instant,
    /// Its time is over and the window was told.
    over: bool,
    /// A question: it stays until answered.
    asking: bool,
}

#[derive(Default)]
pub struct Osd {
    shown: Option<Shown>,
    /// The page area's size, as last laid out.
    area: (f32, f32),
    /// When the timer on its way fires.
    armed: Option<Instant>,
}

/// The band's left edge, top and width: centred on the video near its top, and
/// whole inside a page of `area` px.
fn place(rect: FieldRect, area: (f32, f32)) -> (f32, f32, f32) {
    let width = (rect.w() * area.0).max(MIN_BAND).min(area.0);
    let centre = (rect.x() + rect.w() / 2.0) * area.0;
    let left = (centre - width / 2.0).clamp(0.0, (area.0 - width).max(0.0));
    let top = (rect.y() * area.1 + FROM_TOP).min((area.1 - HEIGHT).max(0.0));
    (left, top, width)
}

fn words(cue: VideoCue) -> (&'static str, String) {
    match cue {
        VideoCue::Rate(quarters) => ("gauge", berilo_copy::video_rate(quarters)),
        VideoCue::Normal => ("gauge", berilo_copy::VIDEO_NORMAL_SPEED.to_owned()),
        VideoCue::Back(secs) => ("media-skip-back-fill", berilo_copy::video_skip(false, secs)),
        VideoCue::Forward(secs) => (
            "media-skip-forward-fill",
            berilo_copy::video_skip(true, secs),
        ),
    }
}

impl Osd {
    pub fn set_area(&mut self, area: (f32, f32)) {
        self.area = area;
    }

    /// Shows what `view`'s page did, in place of what it did before.
    pub fn show(&mut self, view: ViewId, cue: VideoCue, rect: FieldRect, now: Instant) {
        let (icon, words) = words(cue);
        self.put(view, icon, words, Some(rect), now);
    }

    /// Says `words` at the top of `view`'s page.
    pub fn say(&mut self, view: ViewId, icon: &'static str, words: &str, now: Instant) {
        self.put(view, icon, words.to_owned(), None, now);
    }

    fn put(
        &mut self,
        view: ViewId,
        icon: &'static str,
        words: String,
        rect: Option<FieldRect>,
        now: Instant,
    ) {
        self.shown = Some(Shown {
            view,
            icon,
            words,
            rect,
            until: now + SHOWN_FOR,
            over: false,
            asking: false,
        });
    }

    /// Asks `words` at the top of `view`'s page, until [`Self::hush`] or
    /// something else is said.
    pub fn ask(&mut self, view: ViewId, icon: &'static str, words: &str, now: Instant) {
        self.put(view, icon, words.to_owned(), None, now);
        if let Some(shown) = &mut self.shown {
            (shown.until, shown.over, shown.asking) = (now + ASKED_FOR, true, true);
        }
    }

    /// Whether `view`'s question is what shows.
    pub fn asks(&self, view: ViewId) -> bool {
        self.shown
            .as_ref()
            .is_some_and(|s| s.asking && s.view == view)
    }

    /// Takes `view`'s question down; `true` when it showed.
    pub fn hush(&mut self, view: ViewId) -> bool {
        let asked = self.asks(view);
        if asked {
            self.shown = None;
        }
        asked
    }

    /// The wait for the timer the window must start, if none is on its way.
    pub fn arm(&mut self, now: Instant) -> Option<Duration> {
        let shown = self
            .shown
            .as_ref()
            .filter(|s| !s.over && self.armed.is_none())?;
        self.armed = Some(shown.until);
        Some(shown.until.saturating_duration_since(now))
    }

    /// True once, when the capsule's time is over: the window draws it go.
    pub fn ripen(&mut self, now: Instant) -> bool {
        let Some(shown) = self.shown.as_mut().filter(|s| !s.over) else {
            // The timer of a cue that a question replaced is spent too.
            self.armed = self.armed.filter(|at| now < *at);
            return false;
        };
        if now < shown.until {
            // The timer was an earlier cue's: this one needs its own.
            self.armed = self.armed.filter(|at| now < *at);
            return false;
        }
        shown.over = true;
        self.armed = None;
        true
    }

    /// The capsule over the page of `front`, as an absolute child of the page
    /// area. It fades out, at once under reduced motion.
    pub fn view(&self, front: Option<ViewId>, now: Instant, cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.shown.as_ref().filter(|s| Some(s.view) == front)?;
        let up = f32::from(u8::from(now < shown.until));
        let at = cx.glide(Key::named("video-cue-fade"), 0, up, Glide::standard(FADE));
        if at <= 0.0 {
            return None;
        }
        let (icon, words) = (shown.icon, &shown.words);
        let mut capsule = view::row(Key::named("video-cue"))
            .height(HEIGHT)
            .haze(HEIGHT / 2.0)
            .stroke(Role::HairlineCard)
            .radius(HEIGHT / 2.0)
            .padding_xy(PADDING, 0.0)
            .gap(GAP)
            .opacity_now(at)
            .child(view::icon(Key::named("video-cue-icon"), icon, ICON).tint(Role::TextHi))
            .child(view::text(
                Key::named("video-cue-text"),
                words,
                TextStyle {
                    size: cx.theme.type_scale.row_secondary,
                    weight: Weight::Semibold,
                    tabular: true,
                    role: Role::TextHi,
                },
            ));
        capsule.style.align_items = taffy::AlignItems::CENTER;
        let page = (
            0.0,
            FROM_TOP.min((self.area.1 - HEIGHT).max(0.0)),
            self.area.0,
        );
        let (left, top, width) = shown.rect.map_or(page, |rect| place(rect, self.area));
        let mut band = view::row(Key::named("video-cue-band"))
            .absolute(left, top)
            .width(width)
            .height(HEIGHT)
            .child(capsule);
        band.style.justify_content = taffy::JustifyContent::CENTER;
        Some(band)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_capsule_stays_in_the_page() {
        let at = |x, y, w, h| FieldRect::clamped(x, y, w, h).map(|r| place(r, (1000.0, 500.0)));
        assert_eq!(at(0.25, 0.2, 0.5, 0.5), Some((250.0, 116.0, 500.0)));
        assert_eq!(at(0.0, 0.0, 0.1, 0.1), Some((0.0, 16.0, 260.0)));
        assert_eq!(at(0.9, 0.99, 0.1, 0.01), Some((740.0, 460.0, 260.0)));
    }

    #[test]
    fn the_capsule_goes_once_after_its_time() {
        let mut osd = Osd::default();
        let now = Instant::now();
        let Some(rect) = FieldRect::clamped(0.0, 0.0, 1.0, 1.0) else {
            unreachable!("a sane rectangle");
        };
        osd.show(ViewId(1), VideoCue::Normal, rect, now);
        assert_eq!(osd.arm(now), Some(SHOWN_FOR));
        assert_eq!(osd.arm(now), None, "one timer");
        assert!(!osd.ripen(now));
        assert!(osd.ripen(now + SHOWN_FOR));
        assert!(!osd.ripen(now + SHOWN_FOR));
        assert_eq!(osd.arm(now + SHOWN_FOR), None);
    }

    #[test]
    fn a_second_key_s_capsule_goes_too() {
        let mut osd = Osd::default();
        let now = Instant::now();
        let Some(rect) = FieldRect::clamped(0.0, 0.0, 1.0, 1.0) else {
            unreachable!("a sane rectangle");
        };
        osd.show(ViewId(1), VideoCue::Normal, rect, now);
        assert_eq!(osd.arm(now), Some(SHOWN_FOR));
        let later = now + SHOWN_FOR / 2;
        osd.show(ViewId(1), VideoCue::Normal, rect, later);
        // The first timer fires: too soon for this one, which starts its own.
        assert!(!osd.ripen(now + SHOWN_FOR));
        assert_eq!(osd.arm(now + SHOWN_FOR), Some(SHOWN_FOR / 2));
        assert!(osd.ripen(later + SHOWN_FOR));
    }
}
