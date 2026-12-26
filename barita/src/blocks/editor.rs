//! The editor «Nueva regla» of the page «Bloqueos» (the preview's `blockModal`, kind `rule`): the
//! application, its whole network or one destination, and «Cancelar» and «Bloquear».

use calisto_client::{classify_destination, RuleDest};
use celestina_app::{
    controls::{button, check_capsule, segment_key, segmented, select, text_field, ButtonKind},
    modal::{sized, DialogSize},
    FieldId, MenuItem, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use super::{dialog, Ask};
use crate::{
    copy::blocks as words,
    source::{self, Env},
    widgets::{shorten, style, visible},
};

pub const NAME: FieldId = FieldId(0x7006);

/// The characters of an application's name the editor shows.
const NAME_SHOWN: usize = 48;

pub fn app_key() -> Key {
    Key::named("barita-rule-app")
}

pub fn kind_key() -> Key {
    Key::named("barita-rule-kind")
}

pub fn name_key() -> Key {
    Key::named("barita-rule-name")
}

pub fn subdomains_key() -> Key {
    Key::named("barita-rule-subdomains")
}

#[derive(Debug)]
pub struct Editor {
    /// The applications Calisto can block as the editor opened: `connections` key and name.
    apps: Vec<(String, String)>,
    app: usize,
    one: bool,
    text: String,
    subdomains: bool,
}

impl Editor {
    pub fn open(env: &Env) -> Editor {
        let area = env.source.area(calisto_client::Area::Connections);
        let mut apps: Vec<(String, String)> = source::connections(&area)
            .into_iter()
            .filter(|item| item.blockable)
            .map(|item| {
                let name = super::app_name(env, &item.key, None);
                (item.key.clone(), shorten(&name, NAME_SHOWN))
            })
            .collect();
        apps.sort_by_key(|(_, name)| name.to_lowercase());
        Editor {
            apps,
            app: 0,
            one: true,
            text: String::new(),
            subdomains: false,
        }
    }

    /// What the application's drop-down offers.
    pub fn choices(&self) -> Vec<MenuItem> {
        self.apps
            .iter()
            .map(|(_, name)| MenuItem {
                label: name.clone(),
                ..MenuItem::default()
            })
            .collect()
    }

    pub fn choose(&mut self, index: usize) {
        if index < self.apps.len() {
            self.app = index;
        }
    }

    pub fn typed(&mut self, text: &str) {
        text.clone_into(&mut self.text);
    }

    /// A click on the segments or the check; true when it was one of them.
    pub fn pressed(&mut self, key: Key) -> bool {
        if key == segment_key(&kind_key(), 0) {
            self.one = false;
        } else if key == segment_key(&kind_key(), 1) {
            self.one = true;
        } else if key == subdomains_key() {
            self.subdomains = !self.subdomains;
        } else {
            return false;
        }
        true
    }

    /// What «Bloquear» asks; `None` while something is missing.
    pub fn ask(&self) -> Option<Ask> {
        let (app, _) = self.apps.get(self.app)?;
        let dest = if self.one {
            if self.text.trim().is_empty() {
                return None;
            }
            Some(classify_destination(&self.text, self.subdomains))
        } else {
            None
        };
        Some(Ask::Block {
            app: app.clone(),
            dest,
        })
    }

    /// The dialog's card. `stopped` is why nothing can be blocked now.
    pub fn view(&self, stopped: Option<&str>, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let size = DialogSize::Wide;
        let room = (size.width(cx.size.0, theme) - 2.0 * theme.spacing.lg).max(0.0);
        let k = |n: u64| Key::indexed("barita-rule-dialog", n);
        let text = |id: u64, words: &str, size: f32, weight: Weight, role: Role| {
            view::text(k(id), words, style(size, weight, false, role)).max_width(room)
        };
        let small = theme.type_scale.row_secondary;
        let caption = |id: u64, words: &str| text(id, words, small, Weight::Regular, Role::TextLo);
        let group = |id: u64, label: View, control: View| {
            view::col(k(id))
                .gap(spacing::XS)
                .child(label)
                .child(control)
        };
        let mut body = view::col(k(0)).gap(spacing::SM).child(text(
            1,
            words::NEW_RULE,
            theme.type_scale.title,
            Weight::Semibold,
            Role::TextHi,
        ));
        match self.apps.get(self.app) {
            Some((_, name)) => {
                let picker = view::row(k(2)).child(select(app_key(), name, true, cx));
                body = body.child(group(3, caption(4, words::APPLICATION), picker));
            }
            None => body = body.child(caption(5, words::NO_APPLICATION)),
        }
        let kind = view::row(k(6)).child(segmented(
            kind_key(),
            &[words::WHOLE_NETWORK, words::ONE_DESTINATION],
            usize::from(self.one),
            cx,
        ));
        body = body.child(group(7, caption(8, words::WHAT), kind));
        if self.one {
            let field =
                text_field(name_key(), NAME, words::NAME_EXAMPLE, None, true, cx).width(room);
            body = body.child(group(9, caption(10, words::NAME_OR_ADDRESS), field));
            let typed = self.text.trim();
            let named = matches!(classify_destination(typed, false), RuleDest::Name { .. });
            let mut check = view::row(k(11))
                .gap(spacing::SM)
                .child(check_capsule(
                    subdomains_key(),
                    self.subdomains && named,
                    named,
                    cx,
                ))
                .child(text(
                    12,
                    words::WITH_SUBDOMAINS,
                    theme.type_scale.body,
                    Weight::Regular,
                    Role::TextHi,
                ));
            if named && !typed.is_empty() {
                let suffix = words::subdomains_of(&shorten(&visible(typed), NAME_SHOWN));
                check = check.child(caption(13, &suffix));
            }
            check.style.align_items = AlignItems::CENTER;
            body = body.child(check).child(caption(14, words::SUBDOMAINS_NOTE));
        }
        if let Some(stopped) = stopped {
            body = body.child(text(15, stopped, small, Weight::Regular, Role::Warning));
        }
        let ready = stopped.is_none() && self.ask().is_some();
        let mut buttons = view::row(k(16))
            .gap(spacing::SM)
            .child(button(
                dialog::cancel_key(),
                words::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(
                dialog::ok_key(),
                words::CONFIRM,
                ButtonKind::Destructive,
                ready,
                cx,
            ));
        buttons.style.justify_content = JustifyContent::FLEX_END;
        sized(size, body.child(buttons))
    }
}
