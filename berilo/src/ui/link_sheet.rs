//! The sheet that asks which profile opens a link of another app.

use celestina_app::{
    controls::{button, ButtonKind},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{centred, dot, floating_card, text_style, Effect, Ui, POPOVER_PAD, POPOVER_ROW};
use crate::copy;

const WIDTH: f32 = 360.0;
/// Addresses listed before the rest are counted.
const SHOWN: usize = 4;

fn k_profile(i: usize) -> Key {
    Key::indexed("link-profile", i as u64)
}

pub fn k_cancel() -> Key {
    Key::named("link-cancel")
}

impl Ui {
    /// Holds `url` until a profile is picked.
    pub fn ask_link(&mut self, url: String) {
        self.link.push(url);
    }

    /// The addresses waiting, once.
    pub fn take_links(&mut self) -> Vec<String> {
        std::mem::take(&mut self.link)
    }

    pub(crate) fn link_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        if self.link.is_empty() {
            return None;
        }
        if key == k_cancel() {
            self.link.clear();
            return Some(Vec::new());
        }
        let i = (0..self.profiles.len()).find(|i| key == k_profile(*i))?;
        Some(vec![Effect::OpenLinks(self.profiles[i].id.clone())])
    }
}

/// The sheet, while a link waits.
pub fn view(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    ui.link.first()?;
    let width = WIDTH - 2.0 * (POPOVER_PAD + 8.0);
    let size = cx.theme.type_scale;
    let mut card = floating_card(view::col(Key::named("link-sheet")), cx)
        .padding(POPOVER_PAD + 8.0)
        .gap(8.0)
        .width(WIDTH)
        .child(view::text(
            Key::named("link-title"),
            copy::LINK_TITLE,
            text_style(size.row_title, Weight::Semibold, Role::TextHi),
        ));
    // Picking a profile opens every one of them.
    let more = ui.link.len().saturating_sub(SHOWN);
    let rest = (more > 0).then(|| copy::links_more(more));
    let lines = ui.link.iter().take(SHOWN).chain(rest.iter());
    for (i, text) in lines.enumerate() {
        let (key, role) = (Key::indexed("link-url", i as u64), Role::TextLo);
        card = card.child(super::line(
            key,
            text,
            width,
            size.caption,
            Weight::Regular,
            role,
        ));
    }
    for (i, profile) in ui.profiles.iter().enumerate() {
        card = card.child(
            centred(view::row(k_profile(i)))
                .height(POPOVER_ROW)
                .radius(10.0)
                .padding_xy(10.0, 0.0)
                .gap(10.0)
                .interactive()
                .focusable()
                .child(dot(Key::named("link-dot"), &profile.colour, 10.0))
                .child(view::text(
                    Key::named("link-name"),
                    &profile.name,
                    text_style(size.row_secondary, Weight::Regular, Role::TextHi),
                )),
        );
    }
    Some(card.child(button(
        k_cancel(),
        copy::LINK_CANCEL,
        ButtonKind::Cancel,
        true,
        cx,
    )))
}
