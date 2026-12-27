//! The hovered link's address capsule and the page's own tooltip: what they
//! say, when the tooltip shows and where both sit inside the page area.

use std::time::{Duration, Instant};

use berilo_core::{
    confusables::KnownSites,
    url_display::{self, Kind},
};
use berilo_engine::seam::ViewId;
use celestina_app_kit::label_clock::LABEL_DELAY;
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, View};
use url::Url;

/// The gap between the capsule and the page area's left, right and bottom
/// edges, and the least a tooltip keeps from any of them (preview).
const MARGIN: f32 = 8.0;
/// The capsule's height, side padding and widest (preview 2A).
const HEIGHT: f32 = 26.0;
const PADDING: f32 = 10.0;
const WIDTH_MAX: f32 = 420.0;
const RADIUS: f32 = 13.0;
/// The tooltip's widest, its lines and the tallest they make it (preview 3A).
const TIP_WIDTH_MAX: f32 = 320.0;
const TIP_LINES: u16 = 4;
const TIP_PADDING_Y: f32 = 4.0;
const TIP_HEIGHT_MAX: f32 = 90.0;
/// Where the tooltip hangs from the pointer: a little left of it, below the
/// cursor's own shape, or this far above when there is no room below.
const TIP_LEFT: f32 = 8.0;
const TIP_BELOW: f32 = 24.0;
const TIP_ABOVE: f32 = 8.0;
/// The most characters of the host and of what follows it that are kept.
pub(crate) const HOST_CHARS: usize = 52;
const REST_CHARS: usize = 200;
const TIP_CHARS: usize = 1024;
/// A guess of a glyph's width in type sizes, only to choose the capsule's side.
const CHAR_WIDTH: f32 = 0.56;

/// What the capsule says of one address. The address is page data: this is
/// never logged.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Capsule {
    /// Muted text before the host: a scheme, or all of a named address.
    lead: String,
    /// The subdomains.
    prefix: String,
    /// The registrable domain, bold.
    site: String,
    /// The path, muted; the first thing to be cut.
    path: String,
    /// The look-alike warning.
    warning: Option<String>,
}

/// `text` without its start when longer than `max` characters.
fn tail(text: &str, max: usize) -> String {
    let len = text.chars().count();
    if len <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().skip(len - (max - 1)).collect();
    format!("\u{2026}{kept}")
}

fn head(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

impl Capsule {
    /// The subdomains, the registrable domain and the look-alike warning.
    pub(crate) fn domain(&self) -> (&str, &str, Option<&str>) {
        (&self.prefix, &self.site, self.warning.as_deref())
    }

    /// `address` as the engine reported it; `lookalike` is the person's
    /// setting for the warning. `None` for what is not an address.
    pub fn of(address: &str, known: &KnownSites, lookalike: bool) -> Option<Capsule> {
        let url = Url::parse(address).ok()?;
        let named = |lead: &str| Capsule {
            lead: lead.to_owned(),
            ..Capsule::default()
        };
        let shown = url_display::display(&url, known);
        Some(match shown.kind {
            Kind::Web { secure } => {
                let port = shown.port.map(|p| format!(":{p}")).unwrap_or_default();
                let warning = shown
                    .looks_like
                    .as_deref()
                    .filter(|_| lookalike)
                    .map(|site| format!("\u{b7} {}", berilo_copy::looks_like(site)));
                let site = format!("{}{port}", tail(&shown.site, HOST_CHARS));
                let room = HOST_CHARS.saturating_sub(site.chars().count());
                let prefix = if room < 2 && !shown.prefix.is_empty() {
                    "\u{2026}".to_owned()
                } else {
                    tail(&shown.prefix, room.max(2))
                };
                let mut path = url.path().to_owned();
                if let Some(query) = url.query() {
                    path.push('?');
                    path.push_str(query);
                }
                if let Some(fragment) = url.fragment() {
                    path.push('#');
                    path.push_str(fragment);
                }
                if path == "/" {
                    path.clear();
                }
                Capsule {
                    lead: if secure {
                        String::new()
                    } else {
                        "http://".to_owned()
                    },
                    prefix,
                    site,
                    path: head(&path, REST_CHARS),
                    warning,
                }
            }
            Kind::Blank | Kind::Srcdoc => return None,
            Kind::File => named("file:"),
            Kind::Blob { site } => Capsule {
                site: tail(site.as_deref().unwrap_or_default(), HOST_CHARS),
                ..named("blob:")
            },
            Kind::Other(scheme) => match scheme.as_str() {
                "javascript" => named(berilo_copy::LINK_RUNS_CODE),
                "data" => named(berilo_copy::LINK_HOLDS_DATA),
                "mailto" => Capsule {
                    site: tail(url.path(), HOST_CHARS),
                    ..named("mailto:")
                },
                other => Capsule {
                    path: head(url.path(), REST_CHARS),
                    ..named(&format!("{}:", head(other, HOST_CHARS)))
                },
            },
        })
    }

    fn characters(&self) -> usize {
        [&self.lead, &self.prefix, &self.site, &self.path]
            .into_iter()
            .chain(self.warning.as_ref())
            .map(|part| part.chars().count())
            .sum()
    }
}

/// A page's tooltip as plain text: no control or bidi override characters,
/// at most 1024 characters.
pub fn sanitise(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter_map(|c| match c {
            '\t' | '\n' | '\r' | '\u{2028}' | '\u{2029}' => Some(' '),
            '\u{61c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => None,
            c if c.is_control() => None,
            c => Some(c),
        })
        .take(TIP_CHARS)
        .collect();
    kept.trim().to_owned()
}

struct Tip {
    view: ViewId,
    text: String,
    due: Instant,
    /// Where the pointer rested when it showed.
    at: Option<(f32, f32)>,
    /// A press, key or wheel put it away until the page asks for another.
    hidden: bool,
}

impl Tip {
    fn waiting(&self) -> bool {
        !self.hidden && self.at.is_none()
    }
}

/// One window's capsule and tooltip.
#[derive(Default)]
pub struct Hover {
    link: Option<(ViewId, Capsule)>,
    tip: Option<Tip>,
    /// Over the page area, in its px.
    pointer: Option<(f32, f32)>,
    area: (f32, f32),
    /// When the wake already asked for comes.
    armed: Option<Instant>,
}

impl Hover {
    /// The address of the link `view` has under the pointer or focused.
    pub fn link(&mut self, view: ViewId, capsule: Option<Capsule>) {
        match capsule {
            Some(capsule) => self.link = Some((view, capsule)),
            None => {
                self.link.take_if(|link| link.0 == view);
            }
        }
    }

    /// The tooltip `view` asks for, or `None` to take it away.
    pub fn tooltip(&mut self, view: ViewId, text: Option<&str>, now: Instant) {
        let text = text.map(sanitise).filter(|t| !t.is_empty());
        let Some(text) = text else {
            self.tip.take_if(|tip| tip.view == view);
            return;
        };
        if self
            .tip
            .as_ref()
            .is_some_and(|t| t.view == view && t.text == text)
        {
            return;
        }
        self.tip = Some(Tip {
            view,
            text,
            due: now + LABEL_DELAY,
            at: None,
            hidden: false,
        });
    }

    /// The pointer moved over the page area; a waiting tooltip waits again.
    /// True when the capsule changed side.
    pub fn moved(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let was = self.on_the_right();
        self.pointer = Some((x, y));
        if let Some(tip) = self.tip.as_mut().filter(|t| t.waiting()) {
            tip.due = now + LABEL_DELAY;
        }
        was != self.on_the_right()
    }

    /// A press, a key or the wheel. True when a tooltip went.
    pub fn dismiss(&mut self) -> bool {
        self.tip.as_mut().is_some_and(|tip| {
            let shown = !tip.hidden && tip.at.is_some();
            tip.hidden = true;
            shown
        })
    }

    /// The pointer left the page area. True when something changes on screen.
    pub fn left(&mut self) -> bool {
        let was = self.on_the_right();
        self.pointer = None;
        self.tip.take().is_some_and(|t| t.at.is_some()) || was
    }

    /// Drops what belongs to another view than the one in front. True when
    /// something went.
    pub fn keep(&mut self, front: Option<ViewId>) -> bool {
        let mut went = false;
        if self.link.as_ref().is_some_and(|l| Some(l.0) != front) {
            self.link = None;
            went = true;
        }
        if self.tip.as_ref().is_some_and(|t| Some(t.view) != front) {
            self.tip = None;
            went = true;
        }
        went
    }

    /// Drops what `view` showed: it navigated. True when something went.
    pub fn forget(&mut self, view: ViewId) -> bool {
        let link = self.link.as_ref().is_some_and(|l| l.0 == view);
        let tip = self.tip.as_ref().is_some_and(|t| t.view == view);
        if link {
            self.link = None;
        }
        if tip {
            self.tip = None;
        }
        link || tip
    }

    /// The page area's size.
    pub fn set_area(&mut self, size: (f32, f32)) {
        self.area = size;
    }

    /// Shows the tooltip whose time came; true the one time it does.
    pub fn ripen(&mut self, now: Instant) -> bool {
        let pointer = self.pointer;
        let Some(tip) = self.tip.as_mut().filter(|t| t.waiting() && now >= t.due) else {
            return false;
        };
        tip.at = pointer;
        tip.at.is_some()
    }

    /// How long to sleep before [`Hover::ripen`] can show the waiting
    /// tooltip; `None` while an earlier wake is still to come.
    pub fn arm(&mut self, now: Instant) -> Option<Duration> {
        let due = self.tip.as_ref().filter(|t| t.waiting())?.due;
        if due <= now || self.armed.is_some_and(|at| at > now) {
            return None;
        }
        self.armed = Some(due);
        Some(due - now)
    }

    fn capsule_width(&self) -> f32 {
        WIDTH_MAX.min(self.area.0 - 2.0 * MARGIN).max(0.0)
    }

    /// Whether the pointer is where the capsule would be drawn on the left.
    fn on_the_right(&self) -> bool {
        let (Some((_, capsule)), Some((x, y))) = (&self.link, self.pointer) else {
            return false;
        };
        // The type size of `style`; a guess is enough to pick a side.
        let guess = capsule.characters() as f32 * 12.0 * CHAR_WIDTH + 2.0 * PADDING;
        let width = guess.min(self.capsule_width());
        y >= self.area.1 - HEIGHT - 2.0 * MARGIN && x <= width + 2.0 * MARGIN
    }

    /// What to draw over the page of `front`, as absolute children of the
    /// page area.
    pub fn views(&self, front: Option<ViewId>, theme: &Theme) -> Vec<View> {
        let mut views = Vec::new();
        if let Some((view, capsule)) = &self.link {
            if Some(*view) == front {
                views.push(self.capsule_view(capsule, theme));
            }
        }
        if let Some(tip) = &self.tip {
            if let (false, true, Some(at)) = (tip.hidden, Some(tip.view) == front, tip.at) {
                views.push(self.tip_view(&tip.text, at, theme));
            }
        }
        views
    }

    fn capsule_view(&self, capsule: &Capsule, theme: &Theme) -> View {
        let edge = if capsule.warning.is_some() {
            Role::Danger
        } else {
            Role::HairlineCard
        };
        let mut body = view::row(Key::named("link-capsule"))
            .height(HEIGHT)
            .haze(RADIUS)
            .stroke(edge)
            .radius(RADIUS)
            .clip()
            .padding_xy(PADDING, 0.0);
        body.style.align_items = taffy::AlignItems::CENTER;
        body.style.max_size.width = taffy::LengthPercentageAuto::length(self.capsule_width());
        body.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let mut part = |key, words: &str, weight, role, shrink: f32| {
            if words.is_empty() {
                return;
            }
            let mut text = view::text(Key::named(key), words, style(theme, weight, role));
            text.style.flex_shrink = shrink;
            if shrink > 0.0 {
                text = text.elide();
                text.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
            }
            body = std::mem::replace(&mut body, view::row(Key::named("link-capsule"))).child(text);
        };
        // What gives way when the plate is narrow: the path first, then the
        // subdomains; never the domain.
        let (lo, hi) = (Role::TextLo, Role::TextHi);
        part("link-lead", &capsule.lead, Weight::Regular, lo, 0.0);
        part("link-prefix", &capsule.prefix, Weight::Regular, hi, 1.0);
        part("link-site", &capsule.site, Weight::Semibold, hi, 0.0);
        part("link-path", &capsule.path, Weight::Regular, lo, 1000.0);
        if let Some(warning) = &capsule.warning {
            let words = format!("\u{a0}{warning}");
            part("link-warning", &words, Weight::Regular, hi, 0.0);
        }
        let mut band = view::row(Key::named("link-band"))
            .absolute(MARGIN, (self.area.1 - HEIGHT - MARGIN).max(0.0))
            .width((self.area.0 - 2.0 * MARGIN).max(0.0))
            .height(HEIGHT);
        if self.on_the_right() {
            band.style.justify_content = taffy::JustifyContent::END;
        }
        band.child(body)
    }

    /// Placed by the layout: the spacer before the capsule gives way at the
    /// right edge, so its real width never has to be guessed.
    fn tip_view(&self, text: &str, (x, y): (f32, f32), theme: &Theme) -> View {
        let width = TIP_WIDTH_MAX
            .min(self.area.0 - 2.0 * MARGIN)
            .max(2.0 * PADDING);
        let words = view::text(
            Key::named("tooltip-text"),
            text,
            style(theme, Weight::Regular, Role::TextHi),
        )
        .wrap_lines(TIP_LINES)
        .max_width(width - 2.0 * PADDING);
        let mut body = view::row(Key::named("tooltip"))
            .haze(RADIUS)
            .stroke(Role::HairlineCard)
            .radius(RADIUS)
            .clip()
            .padding_xy(PADDING, TIP_PADDING_Y)
            .child(words);
        body.style.flex_shrink = 0.0;
        body.style.align_items = taffy::AlignItems::CENTER;
        body.style.min_size.height = taffy::LengthPercentageAuto::length(HEIGHT);
        let mut before = view::row(Key::named("tooltip-before")).width((x - TIP_LEFT).max(MARGIN));
        before.style.min_size.width = taffy::LengthPercentageAuto::length(MARGIN);
        let mut after = view::row(Key::named("tooltip-after")).width(MARGIN);
        after.style.flex_shrink = 0.0;
        let row = view::row(Key::named("tooltip-row"))
            .width(self.area.0)
            .child(before)
            .child(body)
            .child(after);
        if y + TIP_BELOW + TIP_HEIGHT_MAX + MARGIN <= self.area.1 {
            return row.absolute(0.0, y + TIP_BELOW);
        }
        let mut above = view::col(Key::named("tooltip-above"))
            .absolute(0.0, 0.0)
            .width(self.area.0)
            .height((y - TIP_ABOVE).max(HEIGHT + MARGIN))
            .child(row);
        above.style.justify_content = taffy::JustifyContent::END;
        above
    }
}

fn style(theme: &Theme, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size: theme.type_scale.caption,
        weight,
        tabular: false,
        role,
    }
}

#[cfg(test)]
mod tests;
