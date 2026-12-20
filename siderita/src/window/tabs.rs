//! The tab strip, shown from two tabs (`siderita-qt-main-window.md` §4).

use celestina_app::{Key, Rect, View};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{fit_end, view, Plate};

use super::{layout::TAB_HEIGHT, Frame};
use crate::{
    copy,
    folder::{Folder, TabId},
};

/// Chip width bounds and the gap between chips.
const CHIP_MIN: f32 = 110.0;
const CHIP_MAX: f32 = 200.0;
const GAP: f32 = spacing::SM;
const ICON: f32 = icon::SM;
const CLOSE: f32 = 30.0;
/// A rough glyph width for the title's cut.
const GLYPH_WIDTH: f32 = 7.0;

/// One tab: its folder, and a title that is empty until the folder is known.
#[derive(Debug, Default)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub folder: Folder,
}

impl Tab {
    pub fn new(id: TabId) -> Tab {
        Tab {
            id,
            ..Tab::default()
        }
    }
}

/// The strip shows from two tabs.
pub fn visible(count: usize) -> bool {
    count >= 2
}

/// The chip width for `count` tabs in a strip `width` wide.
pub fn chip_width(width: f32, count: usize) -> f32 {
    let room = width - (TAB_HEIGHT + GAP) - GAP * count.saturating_sub(1) as f32;
    (room / count.max(1) as f32).clamp(CHIP_MIN, CHIP_MAX)
}

pub fn strip_key() -> Key {
    Key::named("siderita-tabs")
}

pub fn tab_key(index: usize) -> Key {
    Key::indexed("siderita-tab", index as u64)
}

pub fn close_key(index: usize) -> Key {
    Key::indexed("siderita-tab-close", index as u64)
}

pub fn new_key() -> Key {
    Key::named("siderita-tab-new")
}

/// The strip in `rect`.
pub fn strip(frame: &Frame<'_, '_>, tabs: &[Tab], active: usize, rect: Rect) -> View {
    let small = frame.cx.theme.type_scale.row_secondary;
    let width = chip_width(rect.w, tabs.len());
    let mut strip = frame
        .middle(view::row(strip_key()))
        .size(rect.w, rect.h)
        .gap(GAP)
        .fades_in()
        .absolute(rect.x, rect.y);
    for (i, tab) in tabs.iter().enumerate() {
        let current = i == active;
        let title = if tab.title.is_empty() {
            copy::TAB_UNKNOWN.to_owned()
        } else {
            fit_end(&tab.title, width - 70.0, |t| {
                t.chars().count() as f32 * GLYPH_WIDTH
            })
        };
        let mut chip = frame
            .middle(view::row(tab_key(i)))
            .size(width, TAB_HEIGHT)
            .haze(TAB_HEIGHT / 2.0)
            .plate(Plate::Row)
            .interactive()
            .padding_xy(10.0, 0.0)
            .gap(8.0)
            .child(
                view::icon(Key::named("siderita-tab-icon"), "folder", ICON).tint(if current {
                    Role::Accent
                } else {
                    Role::TextLo
                }),
            )
            .child(
                view::col(Key::named("siderita-tab-title-box"))
                    .grow()
                    .child(view::text(
                        Key::named("siderita-tab-title"),
                        &title,
                        TextStyle {
                            size: small,
                            weight: Weight::Regular,
                            tabular: false,
                            role: if current { Role::TextHi } else { Role::TextLo },
                        },
                    )),
            )
            .child(frame.ghost_button(close_key(i), "x", copy::TAB_CLOSE.to_owned(), CLOSE, false));
        if current {
            chip = chip.fill(Role::BadgeAccentFill).stroke(Role::DividerStrong);
        }
        strip = strip.child(chip);
    }
    strip.child(
        frame
            .centre(view::row(Key::named("siderita-tab-new-box")))
            .size(TAB_HEIGHT, TAB_HEIGHT)
            .haze(TAB_HEIGHT / 2.0)
            .child(frame.ghost_button(new_key(), "plus", copy::TAB_NEW.to_owned(), CLOSE, false)),
    )
}
