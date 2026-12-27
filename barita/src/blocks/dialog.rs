//! The dialog that confirms a block before Calisto asks for the password (the preview's
//! `blockModal`): what will be rejected, and «Cancelar» and «Bloquear».

use calisto_client::{DestinationItem, Reach, RuleDest};
use celestina_app::{
    controls::{button, ButtonKind},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use super::Ask;
use crate::{
    copy::blocks as words,
    widgets::{shorten, style, visible},
};

/// The characters of an application's or a destination's name the dialog shows.
const NAME_SHOWN: usize = 60;

#[derive(Debug)]
struct Target {
    dest: RuleDest,
    what: String,
    /// The addresses seen today, when the destination has a name.
    by_name: Option<u32>,
    lan: bool,
}

/// The block the person is asked to confirm.
#[derive(Debug)]
pub struct Confirm {
    /// The `connections` key.
    pub app: String,
    name: String,
    /// `None` is the application's whole network.
    target: Option<Target>,
    /// The button that opened it, for the focus to go back to.
    pub from: Key,
}

pub fn cancel_key() -> Key {
    Key::named("barita-block-cancel")
}

pub fn ok_key() -> Key {
    Key::named("barita-block-ok")
}

impl Confirm {
    /// Cut the application's whole network.
    pub fn whole(app: &str, name: &str, from: Key) -> Confirm {
        Confirm {
            app: app.to_owned(),
            name: shorten(&visible(name), NAME_SHOWN),
            target: None,
            from,
        }
    }

    /// Block one destination: by its name, else by its first address.
    pub fn destination(app: &str, name: &str, d: &DestinationItem, from: Key) -> Confirm {
        let (dest, what) = match &d.name {
            Some(name) => (
                RuleDest::Name {
                    name: name.clone(),
                    subdomains: false,
                },
                name.clone(),
            ),
            None => {
                let addr = d.addresses.first().cloned().unwrap_or_default();
                (RuleDest::Addr { addr: addr.clone() }, addr)
            }
        };
        let total = u32::try_from(d.addresses.len()).unwrap_or(u32::MAX);
        Confirm {
            target: Some(Target {
                dest,
                what: shorten(&visible(&what), NAME_SHOWN),
                by_name: d
                    .name
                    .as_ref()
                    .map(|_| total.saturating_add(d.addresses_more)),
                lan: d.reach == Reach::Lan,
            }),
            ..Confirm::whole(app, name, from)
        }
    }

    pub fn names_destination(&self) -> bool {
        self.target.is_some()
    }

    pub fn ask(&self) -> Ask {
        Ask::Block {
            app: self.app.clone(),
            dest: self.target.as_ref().map(|target| target.dest.clone()),
        }
    }

    /// The dialog's card in a window of `cx.size`. `stopped` is why nothing can be blocked now.
    pub fn view(&self, browser: bool, stopped: Option<&str>, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let size = DialogSize::Wide;
        let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
        let k = |n: u64| Key::indexed("barita-block-dialog", n);
        let text = |id: u64, words: &str, size: f32, weight: Weight, role: Role, width: f32| {
            view::text(k(id), words, style(size, weight, false, role)).max_width(width)
        };
        let caption = theme.type_scale.caption;
        let note = |id: u64, icon_name: &'static str, words: &str, ink: Role| {
            let width = (room - icon::SM - cx.theme.spacing.sm).max(1.0);
            let mut row = view::row(k(id))
                .gap(cx.theme.spacing.sm)
                .child(view::icon(k(id + 1), icon_name, icon::SM).tint(ink))
                .child(text(id + 2, words, caption, Weight::Regular, ink, width));
            row.style.align_items = AlignItems::FLEX_START;
            row
        };
        let what = self.target.as_ref().map(|target| target.what.as_str());
        let mut body = view::col(k(0))
            .gap(cx.theme.spacing.md)
            .child(text(
                1,
                &words::confirm_title(&self.name, what),
                theme.type_scale.title,
                Weight::Semibold,
                Role::TextHi,
                room,
            ))
            .child(text(
                2,
                &words::confirm_text(&self.name, what),
                theme.type_scale.body,
                Weight::Regular,
                Role::TextLo,
                room,
            ));
        if let Some(target) = &self.target {
            if let Some(addresses) = target.by_name {
                body = body.child(note(10, "globe", &words::by_name(addresses), Role::TextLo));
            }
            if target.lan {
                body = body.child(note(20, "monitor", words::LAN, Role::TextLo));
            }
            if browser {
                let warning = words::browser(&self.name);
                body = body.child(note(30, "circle-alert", &warning, Role::Warning));
            }
        }
        body = body.child(text(
            3,
            words::PASSWORD,
            theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
            room,
        ));
        if let Some(stopped) = stopped {
            body = body.child(note(40, "circle-alert", stopped, Role::Warning));
        }
        // Cancel comes first: the host focuses the first control.
        let mut buttons = view::row(k(4))
            .gap(cx.theme.spacing.sm)
            .child(button(
                cancel_key(),
                words::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(
                ok_key(),
                words::CONFIRM,
                ButtonKind::Destructive,
                stopped.is_none(),
                cx,
            ));
        buttons.style.justify_content = JustifyContent::FLEX_END;
        sized(size, body.child(buttons))
    }
}
