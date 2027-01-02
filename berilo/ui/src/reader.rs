//! Reading mode in the interface: the book and "Aspecto" buttons of the address bar, and the appearance card under the latter.

use berilo_reader::{Appearance, Background, Face, Width};
use celestina_app::{
    controls::{button, icon_button, segment_key, segmented, ButtonKind, Label},
    Key, Rect, ViewCx,
};
use celestina_app_kit::scroll::Follow;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    centred, floating_card, line,
    safety::{k_panel, Panel},
    Effect, Ui,
};
use crate::{copy, web::kit::BUTTON};

/// The approved preview's width.
const WIDTH: f32 = 320.0;

pub fn k_book() -> Key {
    Key::named("address-reader")
}
pub fn k_look() -> Key {
    Key::named("address-reader-look")
}
pub fn k_face() -> Key {
    Key::named("reader-face")
}
pub fn k_width() -> Key {
    Key::named("reader-width")
}
pub fn k_background() -> Key {
    Key::named("reader-background")
}
pub fn k_smaller() -> Key {
    Key::named("reader-smaller")
}
pub fn k_larger() -> Key {
    Key::named("reader-larger")
}

/// What the person asks of reading mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderClick {
    /// The book or the shortcut: in, or back out.
    Toggle,
    /// The card changed how it looks.
    Look(Appearance),
}

/// What the interface keeps of reading mode in the tab in front.
#[derive(Default)]
pub(crate) struct State {
    /// `None` without an article; `Some(true)` while it is drawn.
    pub(crate) shown: Option<bool>,
    /// Where the card's button was last laid out.
    at: Option<Rect>,
}

impl Ui {
    /// Whether the tab in front has an article, and whether it is drawn. True
    /// when the view changed.
    pub fn set_reader(&mut self, shown: Option<bool>) -> bool {
        let changed = self.reader.shown != shown;
        self.reader.shown = shown;
        if shown != Some(true) && self.panel() == Some(Panel::Reader) {
            self.safety.panel = None;
        }
        changed
    }

    /// The buttons the address bar holds for reading mode.
    pub(crate) fn reader_buttons(&self) -> usize {
        match self.reader.shown {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        }
    }

    /// Reads where the card's button was laid out.
    pub fn reader_tick(&mut self, cx: &mut impl Follow) {
        let at = cx.rect_of(k_look());
        let moved = std::mem::replace(&mut self.reader.at, at) != at;
        if moved && self.panel() == Some(Panel::Reader) {
            cx.redraw();
        }
    }

    /// A click or activation on reading mode's buttons and card.
    pub(crate) fn reader_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        if key == k_book() {
            return Some(vec![Effect::Reader(ReaderClick::Toggle)]);
        }
        if key == k_look() {
            if self.panel() == Some(Panel::Reader) {
                return Some(self.toggle_panel(Panel::Reader));
            }
            self.safety.panel = Some(Panel::Reader);
            return Some(vec![Effect::FocusKey(segment_key(&k_face(), 0))]);
        }
        if self.panel() != Some(Panel::Reader) {
            return None;
        }
        let look = self.settings.values.reader_look;
        let at = |card: Key, count: usize| (0..count).find(|i| key == segment_key(&card, *i));
        let next = if let Some(i) = at(k_face(), Face::ALL.len()) {
            let mut next = look;
            next.face = Face::ALL[i];
            next
        } else if let Some(i) = at(k_width(), Width::ALL.len()) {
            let mut next = look;
            next.width = Width::ALL[i];
            next
        } else if let Some(i) = at(k_background(), Background::ALL.len()) {
            let mut next = look;
            next.background = Background::ALL[i];
            next
        } else if key == k_smaller() {
            look.smaller()
        } else if key == k_larger() {
            look.larger()
        } else {
            return None;
        };
        Some(vec![Effect::Reader(ReaderClick::Look(next))])
    }
}

/// The address bar's buttons: none without an article.
pub(super) fn address_buttons(ui: &Ui, cx: &ViewCx<'_>) -> Vec<View> {
    let Some(reading) = ui.reader.shown else {
        return Vec::new();
    };
    let name = if reading {
        copy::READER_LEAVE
    } else {
        copy::READER_ENTER
    };
    let book = icon_button(k_book(), "book-open", Label::new(name), true, cx).size(BUTTON, BUTTON);
    let look = reading.then(|| {
        let label = Label::new(copy::READER_LOOK);
        icon_button(k_look(), "type", label, true, cx).size(BUTTON, BUTTON)
    });
    std::iter::once(book).chain(look).collect()
}

/// The card under its button, or from `fallback` while the button is not on
/// screen.
pub(super) fn overlay(ui: &Ui, fallback: (f32, f32), cx: &ViewCx<'_>) -> View {
    let (w, h) = cx.size;
    let edge = cx.theme.spacing.sm;
    let width = (WIDTH * cx.text_scale).min(w - 2.0 * edge);
    let (x, y) = ui
        .reader
        .at
        .map_or(fallback, |at| (at.x + at.w - width, at.y + at.h + edge));
    let mut card = card(ui.settings.values.reader_look, width, cx).shrink(0.0);
    // Or its pointer catcher would cover the whole column.
    card.style.position = taffy::Position::Relative;
    let mut above = view::row(Key::named("reader-above"))
        .height((y - edge).max(0.0))
        .shrink(1.0);
    above.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    let mut column = view::col(Key::named("reader-place"))
        .absolute(x.min(w - width - edge).max(edge), edge)
        .width(width)
        .height((h - 2.0 * edge).max(0.0))
        .child(above)
        .child(card);
    column.style.align_items = taffy::AlignItems::STRETCH;
    column
}

/// A row's name and what changes it; it wraps when the words grow.
fn row(name: &str, words: &str, control: Vec<View>, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let named = |part: &str| Key::named(&format!("reader-{name}-{part}"));
    centred(view::row(named("row")))
        .gap(cx.theme.spacing.sm)
        .wrap_items()
        .child(line(
            named("name"),
            words,
            WIDTH * cx.text_scale / 3.0,
            size,
            Weight::Regular,
            Role::TextLo,
        ))
        .children(control)
}

fn card(look: Appearance, width: f32, cx: &ViewCx<'_>) -> View {
    let pad = cx.theme.metrics.plate_padding;
    let chosen = |index: Option<usize>| index.unwrap_or(0);
    let step = |key, words| button(key, words, ButtonKind::Normal, true, cx);
    let size = view::text(
        Key::named("reader-size-px"),
        &copy::reader_size(look.size()),
        super::text_style(
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        ),
    );
    let body = view::col(Key::named("reader-body"))
        .gap(cx.theme.spacing.sm)
        .child(segmented(
            k_face(),
            &copy::READER_FACES,
            chosen(Face::ALL.iter().position(|f| *f == look.face)),
            cx,
        ))
        .child(row(
            "size",
            copy::READER_SIZE,
            vec![
                step(k_smaller(), copy::READER_SMALLER),
                size,
                step(k_larger(), copy::READER_LARGER),
            ],
            cx,
        ))
        .child(row(
            "width",
            copy::READER_WIDTH,
            vec![segmented(
                k_width(),
                &copy::READER_WIDTHS,
                chosen(Width::ALL.iter().position(|w| *w == look.width)),
                cx,
            )],
            cx,
        ))
        .child(row(
            "background",
            copy::READER_BACKGROUND,
            vec![segmented(
                k_background(),
                &copy::READER_BACKGROUNDS,
                chosen(Background::ALL.iter().position(|b| *b == look.background)),
                cx,
            )],
            cx,
        ));
    floating_card(view::col(k_panel()), cx)
        .width(width)
        .padding(pad)
        .fades_in()
        .child(body)
}
