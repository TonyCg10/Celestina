//! What Conexiones shows of network blocks: the «Red» card of an application and the marks and
//! buttons of its destination rows.

use calisto_client::{BlockWhy, ConnectionItem, DestinationItem, NetRuleItem, RuleDest, RuleState};
use celestina_app::{
    controls::{button_with_icon, icon_button, ButtonKind, Label},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

use super::detail::Facts;
use crate::{
    clock::parse_iso,
    copy::blocks as words,
    widgets::{id_of, plate, style, tag, visible},
};

pub fn cut_key() -> Key {
    Key::named("barita-conn-cut")
}

pub fn uncut_key() -> Key {
    Key::named("barita-conn-uncut")
}

/// «Ver en Bloqueos»: the window takes it to the page.
pub fn see_blocks_key() -> Key {
    Key::named("barita-conn-see-blocks")
}

pub fn block_key(destination: &DestinationItem) -> Key {
    Key::indexed("barita-conn-block", id_of(&destination.key))
}

pub fn unblock_key(destination: &DestinationItem) -> Key {
    Key::indexed("barita-conn-unblock", id_of(&destination.key))
}

/// The way from a row to the rule that covers more than it.
pub fn see_rule_key(destination: &DestinationItem) -> Key {
    Key::indexed("barita-conn-see-rule", id_of(&destination.key))
}

/// What the page knows about blocks when it draws.
pub struct Net {
    /// Why nothing can be blocked now.
    pub stopped: Option<&'static str>,
    /// A window runs: Calisto takes no other block.
    pub busy: bool,
    pub removable: bool,
    pub rules: Vec<NetRuleItem>,
}

/// The marks of a blocked destination row.
pub struct Mark {
    pending: bool,
    /// Today's rejections of the destination's own rule; a whole-network rule counts them on the
    /// card instead.
    pub rejected: Option<u64>,
}

impl Mark {
    pub fn word(&self) -> &'static str {
        if self.pending {
            words::CHIP_PENDING
        } else {
            words::CHIP_BLOCKED
        }
    }

    pub fn chip(&self, key: Key, cx: &ViewCx<'_>) -> View {
        let tone = if self.pending {
            Role::Warning
        } else {
            Role::DangerFill
        };
        tag(key, self.word(), tone, cx)
    }
}

impl Net {
    fn rule(&self, id: &str) -> Option<&NetRuleItem> {
        self.rules.iter().find(|rule| rule.id == id)
    }

    /// The marks of `d`, blocked by its own rule or by the application's cut.
    pub fn mark(&self, app: &ConnectionItem, d: &DestinationItem) -> Option<Mark> {
        let own = app.cut.is_none();
        let id = d.blocked.as_ref().or(app.cut.as_ref())?;
        let rule = self.rule(id);
        Some(Mark {
            pending: rule.is_some_and(|rule| rule.state == RuleState::Pending),
            rejected: rule.filter(|_| own).and_then(|rule| rule.hits_today),
        })
    }

    /// The domain of the application's own rule that blocks `d` and its subdomains too; none
    /// under a whole-network cut.
    pub fn wide_rule(&self, app: &ConnectionItem, d: &DestinationItem) -> Option<String> {
        if app.cut.is_some() {
            return None;
        }
        match &self.rule(d.blocked.as_ref()?)?.dest {
            Some(RuleDest::Name {
                name,
                subdomains: true,
            }) => Some(visible(name)),
            _ => None,
        }
    }

    /// Block, unblock or, under a rule that covers more than the row, the way to it; none for an application that cannot be blocked or is cut whole.
    pub fn row_button(
        &self,
        app: &ConnectionItem,
        d: &DestinationItem,
        cx: &ViewCx<'_>,
    ) -> Option<View> {
        if !app.blockable || app.cut.is_some() {
            return None;
        }
        if let Some(domain) = self.wide_rule(app, d) {
            return Some(icon_button(
                see_rule_key(d),
                "arrow-right",
                Label::owned(words::see_rule(&domain)),
                true,
                cx,
            ));
        }
        if d.blocked.is_some() {
            return Some(icon_button(
                unblock_key(d),
                "undo",
                Label::new(words::UNBLOCK),
                self.removable,
                cx,
            ));
        }
        let why = self.stopped.or(self.busy.then_some(words::BUSY));
        Some(icon_button(
            block_key(d),
            "circle-stop",
            Label::new(why.unwrap_or(words::BLOCK_DESTINATION)),
            why.is_none(),
            cx,
        ))
    }
}

/// `text` with a line through it, as wide as the layout makes the text.
pub fn struck(key: Key, line_key: Key, text: View) -> View {
    let mut line = view::row(line_key).fill(Role::Danger);
    line.style.position = Position::Absolute;
    line.style.inset.left = LengthPercentageAuto::length(0.0);
    line.style.inset.right = LengthPercentageAuto::length(0.0);
    line.style.inset.top = LengthPercentageAuto::percent(0.55);
    line.style.size.height = LengthPercentageAuto::length(1.0).into();
    view::col(key).child(text).child(line)
}

/// One row of a card about blocks: a wrapped line under its title, and at most one button. The
/// page «Bloqueos» uses it too; `id` keys its parts, unique on the page.
pub(crate) struct CardRow<'a> {
    pub id: u64,
    pub icon: &'static str,
    pub ink: Role,
    pub title: String,
    pub sub: &'a str,
    pub button: Option<(Key, &'static str, &'static str, bool)>,
}

pub(crate) fn card_row(spec: CardRow<'_>, width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let part = |n: u64| Key::indexed("barita-conn-net", spec.id * 8 + n);
    let mut text = view::col(part(1))
        .grow()
        .min_width(0.0)
        .child(
            view::text(
                part(2),
                &spec.title,
                style(
                    theme.type_scale.row_title,
                    Weight::Regular,
                    false,
                    Role::TextHi,
                ),
            )
            .wrap(),
        )
        .child(
            view::text(
                part(3),
                spec.sub,
                style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .wrap(),
        );
    text.style.justify_content = JustifyContent::CENTER;
    let mut row = view::row(part(0))
        .width(width)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, theme.spacing.sm)
        .child(view::icon(part(5), spec.icon, icon::MD).tint(spec.ink))
        .child(text);
    row.style.min_size.height = LengthPercentageAuto::length(theme.metrics.large_row);
    if let Some((key, icon_name, label, enabled)) = spec.button {
        row = row.child(
            button_with_icon(key, icon_name, label, ButtonKind::Normal, enabled, cx).shrink(0.0),
        );
    }
    row.style.align_items = AlignItems::CENTER;
    row
}

/// The «Red» card of `app`.
pub fn card(app: &ConnectionItem, facts: &Facts<'_>, width: f32, cx: &ViewCx<'_>) -> View {
    let net = &facts.net;
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let plain = |icon, ink, title: &str, sub| CardRow {
        id: 0,
        icon,
        ink,
        title: title.to_owned(),
        sub,
        button: None,
    };
    let since;
    let first = if !app.blockable {
        match app.why {
            Some(BlockWhy::Protected) => plain(
                "lock",
                Role::Success,
                words::PROTECTED,
                words::PROTECTED_SUB,
            ),
            Some(BlockWhy::Exe) => plain(
                "info",
                Role::TextLo,
                words::UNBLOCKABLE,
                words::UNBLOCKABLE_SUB,
            ),
            _ => plain(
                "info",
                Role::TextLo,
                words::UNBLOCKABLE,
                words::UNBLOCKABLE_OTHER,
            ),
        }
    } else if let Some(id) = &app.cut {
        let rule = net.rule(id);
        since = rule.map(|rule| {
            let at = parse_iso(&rule.since)
                .map_or_else(|| rule.since.clone(), |at| facts.zone.day_time(at));
            words::cut_since(&at, rule.hits_today)
        });
        let pending = rule.is_some_and(|rule| rule.state == RuleState::Pending);
        CardRow {
            button: Some((uncut_key(), "undo", words::GIVE_BACK, net.removable)),
            ..plain(
                "circle-stop",
                Role::Danger,
                if pending {
                    words::CUT_PENDING
                } else {
                    words::CUT_OFF
                },
                net.stopped.or(since.as_deref()).unwrap_or(words::CUT_OFF),
            )
        }
    } else {
        let enabled = net.stopped.is_none() && !net.busy;
        CardRow {
            button: Some((cut_key(), "circle-stop", words::CUT, enabled)),
            ..plain(
                "wifi",
                Role::TextLo,
                words::CAN_USE,
                net.stopped.unwrap_or(words::CAN_USE_SUB),
            )
        }
    };
    let mut rows = vec![card_row(first, inner, cx)];
    let blocked = net
        .rules
        .iter()
        .filter(|rule| rule.app == app.key && rule.dest.is_some())
        .count();
    if blocked > 0 && app.cut.is_none() {
        let count = u32::try_from(blocked).unwrap_or(u32::MAX);
        rows.push(card_row(
            CardRow {
                id: 1,
                icon: "circle-stop",
                ink: Role::TextLo,
                title: words::blocked_destinations(count),
                sub: words::MARKED_BELOW,
                button: Some((see_blocks_key(), "circle-stop", words::SEE_BLOCKS, true)),
            },
            inner,
            cx,
        ));
    }
    plate(Key::named("barita-conn-net-card"), rows, width, cx)
}
