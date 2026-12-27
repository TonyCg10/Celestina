//! The page «Bloqueos» (the preview's `rulePage`): the rules by application, what was undone, what
//! is never blocked, the boards for a calistod that cannot block, and the way to a new rule.

use std::time::Duration;

use calisto_client::{
    Area, AreaState, Link, NetDetail, NetRuleItem, RevertWhy, RevertedItem, RuleDest, RuleState,
    NEEDS_NEWER,
};
use celestina_app::{
    controls::{button, button_with_icon, icon_button, section, text_field, ButtonKind, Label},
    AppCx, FieldId, MenuItem, Notice, NoticeKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_kit::page;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, Plate};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::{
    app_name, dest_text, dialog,
    editor::{self, Editor},
    Ask, Blocks,
};
use crate::{
    app::Section,
    clock::parse_iso,
    connections::network::{card_row, CardRow},
    copy,
    copy::blocks as words,
    source::Env,
    states,
    widgets::{blank, chosen, id_of, label, note, page_area, plate, shorten, style, tag, Scroller},
};

pub const SEARCH: FieldId = FieldId(0x7007);
const SEARCH_WIDTH: f32 = 280.0;
/// How long a rule shown from Conexiones stays highlighted.
pub const LIT_FOR: Duration = Duration::from_millis(2500);
/// The ticks that wait for the lit row to be laid out before giving up.
const SEEK_TICKS: u8 = 4;
/// The characters of an application's name a row shows.
const NAME_SHOWN: usize = 48;
const ROW: &str = "barita-rules-row";
const NOT_RUNNING: &str = "calistod is not running";
const SWITCHED_OFF: &str = "is disabled";

pub fn page_key() -> Key {
    Key::named("barita-rules")
}

/// The key `page::stack` gives the page's column.
fn content_key() -> Key {
    Key::named("barita-rules-stack")
}

/// The row of rule `id`.
pub fn row_key(id: &str) -> Key {
    Key::indexed(ROW, id_of(id).wrapping_mul(16))
}

pub fn search_key() -> Key {
    Key::named("barita-rules-search")
}

pub fn new_key() -> Key {
    Key::named("barita-rules-new")
}

pub fn resume_key() -> Key {
    Key::named("barita-rules-resume")
}

pub fn never_key() -> Key {
    Key::named("barita-rules-never")
}

pub fn copy_down_key() -> Key {
    Key::named("barita-rules-copy-down")
}

pub fn copy_nocap_key() -> Key {
    Key::named("barita-rules-copy-nocap")
}

pub fn remove_key(rule: &str) -> Key {
    Key::indexed("barita-rules-remove", id_of(rule))
}

pub fn see_key(app: &str) -> Key {
    Key::indexed("barita-rules-see", id_of(app))
}

pub fn again_key(reverted: &str) -> Key {
    Key::indexed("barita-rules-again", id_of(reverted))
}

/// The top bar's line and the summary's: why nothing blocks, else the kept rules and what they
/// rejected today.
pub fn status(env: &Env) -> String {
    if let Some(why) = super::stopped(env).filter(|why| *why != words::READ_ONLY) {
        return why.to_owned();
    }
    let kept: Vec<NetRuleItem> = super::rules(env)
        .into_iter()
        .filter(|rule| rule.state == RuleState::Kept)
        .collect();
    let rejected = kept
        .iter()
        .filter_map(|rule| rule.hits_today)
        .fold(0, u64::saturating_add);
    words::status(u32::try_from(kept.len()).unwrap_or(u32::MAX), rejected)
}

/// What stands where the page would: `None` when the rules can be read.
pub fn board(env: &Env, cx: &ViewCx<'_>) -> Option<View> {
    if !matches!(env.source.link(), Link::ReadOnly | Link::Ready) {
        return states::board(env, Section::Blocks, cx);
    }
    let area = env.source.area(Area::NetRules);
    let size = page_area(cx);
    let reason = area.reason.as_deref().unwrap_or_default();
    let commands = |prefix: &'static str, lines: &[&str]| -> Vec<View> {
        lines
            .iter()
            .enumerate()
            .map(|(n, text)| {
                let name = if n == 0 {
                    prefix
                } else {
                    "barita-rules-second"
                };
                states::code_line(name, text, cx)
            })
            .collect()
    };
    let copy_button =
        |key, label| button_with_icon(key, "copy", label, ButtonKind::Normal, true, cx);
    let board = |emblem, title, text, extras| {
        Some(blank(
            "barita-rules-board",
            emblem,
            title,
            text,
            extras,
            size,
            cx,
        ))
    };
    match area.state {
        AreaState::Ready => None,
        AreaState::Starting => Some(states::loading(size, cx)),
        _ if reason == NEEDS_NEWER => board(
            "circle-alert",
            words::OLD_CALISTO,
            words::OLD_TEXT,
            Vec::new(),
        ),
        _ if area.state == AreaState::Disabled || reason.ends_with(SWITCHED_OFF) => board(
            "power",
            words::SWITCH_TITLE,
            words::SWITCH_TEXT,
            commands(
                "barita-rules-switch",
                &[crate::copy::connections::OFF_COMMAND],
            ),
        ),
        _ if reason.contains("CAP_NET_ADMIN") => {
            let mut extras = commands("barita-rules-nocap", &words::NOCAP_COMMANDS);
            extras.push(copy_button(copy_nocap_key(), words::COPY_ORDERS));
            board("lock", words::NOCAP_TITLE, words::NOCAP_TEXT, extras)
        }
        _ if reason == NOT_RUNNING => {
            let mut extras = commands("barita-rules-down", &[words::DOWN_COMMAND]);
            extras.push(copy_button(copy_down_key(), words::COPY_ORDER));
            board("unplug", words::DOWN_TITLE, words::DOWN_TEXT, extras)
        }
        // Any other reason does not say that nothing is blocked.
        _ => states::area_board(env, Area::NetRules, Section::Blocks.title(), size, cx),
    }
}

/// What an event did.
#[derive(Debug, Default)]
pub struct Handled {
    pub taken: bool,
    /// What to ask of the network blocks.
    pub ask: Option<Ask>,
    /// An application to show in Conexiones.
    pub open_app: Option<String>,
    /// The drop-down to open under its trigger.
    pub menu: Option<(Key, Vec<MenuItem>)>,
    /// The text to put on the clipboard and what the notice says.
    pub copy: Option<(String, &'static str)>,
    pub focus: Option<Key>,
}

impl Handled {
    fn taken() -> Handled {
        Handled {
            taken: true,
            ..Handled::default()
        }
    }
}

/// The rules of one application.
struct Group {
    app: String,
    name: String,
    rules: Vec<NetRuleItem>,
}

/// The rules by application, in the area's order, filtered by `query` on the name or a
/// destination.
fn groups(env: &Env, query: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for rule in super::rules(env) {
        match groups.iter_mut().find(|group| group.app == rule.app) {
            Some(group) => group.rules.push(rule),
            None => groups.push(Group {
                app: rule.app.clone(),
                name: shorten(&app_name(env, &rule.app, rule.name.as_deref()), NAME_SHOWN),
                rules: vec![rule],
            }),
        }
    }
    let query = query.trim().to_lowercase();
    groups.retain(|group| {
        query.is_empty()
            || group.name.to_lowercase().contains(&query)
            || group.rules.iter().any(|rule| {
                dest_text(rule.dest.as_ref())
                    .is_some_and(|dest| dest.to_lowercase().contains(&query))
            })
    });
    groups
}

/// The undone changes worth offering again: not the ones a rule already covers.
fn undone(env: &Env) -> Vec<RevertedItem> {
    let rules = super::rules(env);
    super::reverted(env)
        .into_iter()
        .filter(|gone| {
            !rules
                .iter()
                .any(|rule| rule.app == gone.app && rule.dest == gone.dest)
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct RulesPage {
    query: String,
    never_open: bool,
    scroll: Scroller,
    editor: Option<Editor>,
    /// The id of the highlighted rule.
    lit: Option<String>,
    /// Counts the highlights, so that an old timer does not end a newer one.
    lights: u64,
    /// Ticks left to bring the highlighted row into view.
    seek: u8,
}

/// A highlight that started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lit {
    /// What [`RulesPage::unlight`] takes when [`LIT_FOR`] ran out.
    pub turn: u64,
    /// The search hid the rule and was cleared: the field must be emptied too.
    pub search_cleared: bool,
}

impl RulesPage {
    pub fn new() -> RulesPage {
        RulesPage::default()
    }

    /// The page is left: the editor and the highlight go.
    pub fn leave(&mut self) {
        // The search field goes with the page, so its words must too.
        self.query.clear();
        self.editor = None;
        self.lit = None;
        self.seek = 0;
    }

    /// Highlights rule `id` and asks to bring it into view; nothing for a rule that is gone.
    pub fn light(&mut self, id: &str, env: &Env) -> Option<Lit> {
        self.lit = None;
        self.seek = 0;
        let has = |groups: Vec<Group>| {
            groups
                .iter()
                .any(|group| group.rules.iter().any(|rule| rule.id == id))
        };
        if !has(groups(env, "")) {
            return None;
        }
        let search_cleared = !has(groups(env, &self.query));
        if search_cleared {
            self.query.clear();
        }
        self.lit = Some(id.to_owned());
        self.lights += 1;
        self.seek = SEEK_TICKS;
        Some(Lit {
            turn: self.lights,
            search_cleared,
        })
    }

    /// Ends highlight `turn`, unless a newer one took its place.
    pub fn unlight(&mut self, turn: u64) {
        if turn == self.lights {
            self.lit = None;
            self.seek = 0;
        }
    }

    /// What an event does to the page. `busy` is [`Blocks::busy`]; `text` is the changed field's.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env, busy: bool, text: Option<&str>) -> Handled {
        match ev {
            UiEvent::FieldChanged(id) if *id == SEARCH => {
                if let Some(text) = text {
                    text.clone_into(&mut self.query);
                }
                Handled::taken()
            }
            UiEvent::FieldChanged(id) if *id == editor::NAME => {
                if let (Some(editor), Some(text)) = (&mut self.editor, text) {
                    editor.typed(text);
                }
                Handled::taken()
            }
            UiEvent::Scroll(..) => Handled {
                taken: self.scroll.event(ev),
                ..Handled::default()
            },
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if self.editor.is_some() {
                    self.answer_editor(*key, env, busy)
                } else {
                    self.pressed(*key, env, busy)
                }
            }
            _ => Handled::default(),
        }
    }

    fn answer_editor(&mut self, key: Key, env: &Env, busy: bool) -> Handled {
        let Some(editor) = &mut self.editor else {
            return Handled::default();
        };
        if key == dialog::cancel_key() {
            self.editor = None;
            return Handled {
                focus: Some(new_key()),
                ..Handled::taken()
            };
        }
        if key == editor::app_key() {
            return Handled {
                menu: Some((key, editor.choices())),
                ..Handled::taken()
            };
        }
        if key == dialog::ok_key() {
            if busy || super::stopped(env).is_some() {
                return Handled::taken();
            }
            let ask = editor.ask();
            if ask.is_some() {
                self.editor = None;
            }
            return Handled {
                ask,
                ..Handled::taken()
            };
        }
        Handled {
            taken: editor.pressed(key),
            ..Handled::default()
        }
    }

    fn pressed(&mut self, key: Key, env: &Env, busy: bool) -> Handled {
        let ask = |ask| Handled {
            ask: Some(ask),
            ..Handled::taken()
        };
        let can_block = super::stopped(env).is_none();
        if key == never_key() {
            self.never_open = !self.never_open;
            return Handled::taken();
        }
        if key == new_key() && can_block {
            self.editor = Some(Editor::open(env));
            return Handled {
                focus: Some(dialog::cancel_key()),
                ..Handled::taken()
            };
        }
        if key == resume_key() && !busy && env.source.net_detail() == Some(NetDetail::Paused) {
            return ask(Ask::Resume);
        }
        if key == copy_down_key() {
            return Handled {
                copy: Some((words::DOWN_COMMAND.to_owned(), copy::states::COPIED)),
                ..Handled::taken()
            };
        }
        if key == copy_nocap_key() {
            return Handled {
                copy: Some((words::NOCAP_COMMANDS.join("\n"), words::ORDERS_COPIED)),
                ..Handled::taken()
            };
        }
        for rule in super::rules(env) {
            if key == see_key(&rule.app) {
                return Handled {
                    open_app: Some(rule.app),
                    ..Handled::taken()
                };
            }
            if key == remove_key(&rule.id) && super::removable(env) {
                return ask(Ask::Remove { id: rule.id });
            }
        }
        if can_block && !busy {
            if let Some(gone) = undone(env)
                .into_iter()
                .find(|gone| again_key(&gone.key) == key)
            {
                return ask(Ask::Block {
                    app: gone.app,
                    dest: gone.dest,
                });
            }
        }
        Handled::default()
    }

    /// The drop-down of the editor chose; true when it was the page's.
    pub fn menu_picked(&mut self, anchor: Key, index: usize) -> bool {
        match &mut self.editor {
            Some(editor) if anchor == editor::app_key() => {
                editor.choose(index);
                true
            }
            _ => false,
        }
    }

    /// An event reached the page: whether it was the page's, and the application to open.
    pub fn event(
        &mut self,
        ev: &UiEvent,
        env: &Env,
        blocks: &mut Blocks,
        cx: &mut AppCx<'_>,
    ) -> (bool, Option<String>) {
        let text = match ev {
            UiEvent::FieldChanged(id) if *id == SEARCH || *id == editor::NAME => {
                cx.field_text(*id).map(str::to_owned)
            }
            _ => None,
        };
        let busy = blocks.busy(env);
        let handled = self.handle(ev, env, busy, text.as_deref());
        if let Some((text, said)) = handled.copy {
            cx.copy(text);
            cx.show_notice(Notice {
                icon: "check",
                text: said.to_owned(),
                kind: NoticeKind::Info,
            });
        }
        if let Some((anchor, items)) = handled.menu {
            cx.open_menu(anchor, items);
        }
        if let Some(ask) = handled.ask {
            blocks.ask(ask, env, cx);
        }
        if let Some(key) = handled.focus {
            cx.focus(key);
        }
        (handled.taken, handled.open_app)
    }

    pub fn modal(&self, env: &Env, busy: bool, cx: &ViewCx<'_>) -> Option<View> {
        let stopped = super::stopped(env).or(busy.then_some(words::BUSY));
        self.editor.as_ref().map(|editor| editor.view(stopped, cx))
    }

    /// Escape or a click outside; true when the editor was closed.
    pub fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) -> bool {
        if self.editor.take().is_none() {
            return false;
        }
        cx.focus(new_key());
        true
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.tick(page_key(), cx);
        let Some(id) = self.lit.as_deref().filter(|_| self.seek > 0) else {
            return;
        };
        // The first tick after the page changed still sees the other page's layout.
        match (cx.rect_of(row_key(id)), cx.rect_of(content_key())) {
            (Some(row), Some(content)) => {
                let top = row.y - content.y;
                self.scroll.show(top, top + row.h);
                self.seek = 0;
            }
            _ => self.seek -= 1,
        }
        cx.redraw();
    }

    /// The page's content, in the room beside the side list.
    pub fn view(&self, env: &Env, busy: bool, cx: &ViewCx<'_>) -> View {
        let (width, height) = page_area(cx);
        let theme = cx.theme;
        let stopped = super::stopped(env);
        let found = groups(env, &self.query);
        let gone = undone(env);
        let empty = found.is_empty() && super::rules(env).is_empty();
        let count = found.len() + usize::from(!gone.is_empty()) + usize::from(empty) + 1;
        let column = page::column_width(width, count);
        // The notices, the bar and the hints are not cards: they sit above and below them.
        let mut above: Vec<View> = Vec::new();
        match env.source.net_detail() {
            Some(NetDetail::Paused) => above.push(notice_card(
                1,
                words::PAUSED_TITLE,
                words::PAUSED_TEXT,
                Some((
                    resume_key(),
                    "rotate-ccw",
                    words::RESUME,
                    !busy && env.source.link() == Link::Ready,
                )),
                width,
                cx,
            )),
            Some(NetDetail::BadFile) => above.push(notice_card(
                2,
                words::BAD_FILE_TITLE,
                words::BAD_FILE_TEXT,
                None,
                width,
                cx,
            )),
            _ => {}
        }
        above.push(toolbar(stopped.is_none(), width, cx));

        let mut sections: Vec<(View, usize)> = Vec::new();
        if empty {
            sections.push((empty_card(column, cx), 2));
        } else if found.is_empty() {
            above.push(note(
                Key::named("barita-rules-none"),
                "info",
                words::NO_MATCH,
                cx,
            ));
        }
        let removable = super::removable(env);
        let paused = env.source.net_detail() == Some(NetDetail::Paused);
        for group in &found {
            let rows: Vec<View> = group
                .rules
                .iter()
                .map(|rule| {
                    let row = rule_row(env, rule, removable, paused, column, cx);
                    if self.lit.as_deref() == Some(rule.id.as_str()) {
                        chosen(row, true, theme)
                    } else {
                        row
                    }
                })
                .collect();
            let weight = rows.len() + 1;
            let key = Key::indexed("barita-rules-card", id_of(&group.app));
            let section = view::col(Key::indexed("barita-rules-group", id_of(&group.app)))
                .child(group_header(group, cx))
                .child(plate(key, rows, column, cx));
            sections.push((section, weight));
        }
        if !gone.is_empty() {
            let enabled = !busy && stopped.is_none();
            let weight = gone.len() + 1;
            sections.push((
                section(
                    Key::named("barita-rules-undone"),
                    words::REVERTED,
                    undone_card(env, &gone, enabled, column, cx),
                    cx,
                ),
                weight,
            ));
        }
        let mut never = view::col(Key::named("barita-rules-never-section"))
            .child(never_header(self.never_open, cx));
        if self.never_open {
            never = never.child(never_card(column, cx));
        }
        sections.push((never, if self.never_open { 3 } else { 1 }));
        above.push(page::cards("barita-rules", width, sections));
        above.push(note(
            Key::named("barita-rules-hint"),
            "terminal",
            words::HINT,
            cx,
        ));

        let content = page::stack("barita-rules", width, above);
        self.scroll.view(page_key(), content, height)
    }
}

/// A card of card rows.
fn card_of(key: &'static str, rows: Vec<View>, width: f32, cx: &ViewCx<'_>) -> View {
    plate(Key::named(key), rows, width, cx)
}

fn notice_card(
    id: u64,
    title: &str,
    text: &str,
    button: Option<(Key, &'static str, &'static str, bool)>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let row = card_row(
        CardRow {
            id: 100 + id,
            icon: "circle-alert",
            ink: Role::Warning,
            title: title.to_owned(),
            sub: text,
            button,
        },
        width - 2.0 * cx.theme.metrics.plate_padding,
        cx,
    );
    card_of("barita-rules-notice", vec![row], width, cx)
}

/// The search and «Nueva regla».
fn toolbar(can_block: bool, width: f32, cx: &ViewCx<'_>) -> View {
    let height = cx.theme.control.capsule_height;
    let search = text_field(search_key(), SEARCH, words::SEARCH, None, true, cx)
        .width(SEARCH_WIDTH.min(width / 2.0));
    let mut spacer = view::row(Key::named("barita-rules-bar-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let new = button_with_icon(
        new_key(),
        "plus",
        words::NEW_RULE,
        ButtonKind::Main,
        can_block,
        cx,
    );
    let mut bar = view::row(Key::named("barita-rules-bar"))
        .width(width)
        .height(height)
        .gap(cx.theme.spacing.sm)
        .children([search, spacer, new]);
    bar.style.align_items = AlignItems::CENTER;
    bar
}

fn group_header(group: &Group, cx: &ViewCx<'_>) -> View {
    let id = id_of(&group.app);
    let height = cx
        .theme
        .metrics
        .control
        .max(cx.theme.control.capsule_height);
    let mut spacer = view::row(Key::indexed("barita-rules-head-spacer", id)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    // The button must not push into the card below: the row keeps the label's
    // gap under it.
    let gap = celestina_tokens::generated::control::SECTION_LABEL_GAP_BELOW;
    let mut row = view::row(Key::indexed("barita-rules-head", id))
        .height(height + gap)
        .child(label(
            Key::indexed("barita-rules-head-name", id),
            &group.name,
            cx,
        ))
        .child(spacer)
        .child(button(
            see_key(&group.app),
            words::SEE_CONNECTIONS,
            ButtonKind::Normal,
            true,
            cx,
        ));
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.bottom = LengthPercentage::length(gap);
    row
}

/// The share of the card a rule's destination takes when marks follow it.
const DEST_SHARE: f32 = 0.3;

/// A rule's row: what is rejected with its marks beside it, how, today's attempts and the ×.
fn rule_row(
    env: &Env,
    rule: &NetRuleItem,
    removable: bool,
    paused: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let theme = cx.theme;
    let id = id_of(&rule.id);
    let part = |n: u64| Key::indexed(ROW, id.wrapping_mul(16).wrapping_add(n));
    let pending = rule.state == RuleState::Pending;
    let since = parse_iso(&rule.since).map_or_else(|| rule.since.clone(), |at| env.zone.day(at));
    let sub = match &rule.dest {
        _ if pending => words::PENDING_LINE.to_owned(),
        Some(RuleDest::Name { .. }) => words::by_name_since(rule.addresses, &since),
        Some(RuleDest::Addr { .. }) => words::by_address_since(&since),
        None => words::outside_since(&since),
    };
    let mut marks = Vec::new();
    if matches!(
        rule.dest,
        Some(RuleDest::Name {
            subdomains: true,
            ..
        })
    ) {
        marks.push(tag(part(1), words::SUBDOMAINS, Role::ControlFill, cx).shrink(0.0));
    }
    if pending {
        marks.push(tag(part(3), words::CHIP_PENDING, Role::Warning, cx).shrink(0.0));
    }
    let mut trailing = Vec::new();
    if !pending {
        let meta = if paused {
            Some(words::IN_PAUSE.to_owned())
        } else {
            rule.hits_today.map(words::attempts_today)
        };
        if let Some(meta) = meta {
            let size = theme.type_scale.caption;
            trailing.push(
                view::text(
                    part(5),
                    &meta,
                    style(size, Weight::Regular, true, Role::TextFaint),
                )
                .shrink(0.0),
            );
        }
        trailing.push(
            icon_button(
                remove_key(&rule.id),
                "x",
                Label::new(words::REMOVE_RULE),
                removable,
                cx,
            )
            .shrink(0.0),
        );
    }
    let inner = width - 2.0 * cx.theme.metrics.plate_padding;
    let first = style(
        theme.type_scale.row_title,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    let second = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        false,
        Role::TextLo,
    );
    let what = dest_text(rule.dest.as_ref()).unwrap_or_else(|| words::WHOLE_NETWORK.to_owned());
    let mut what = view::text(part(7), &what, first).elide().min_width(0.0);
    if !marks.is_empty() {
        // A width from the card, not from the title line: what trails differs by row.
        what.style.flex_basis = taffy::Dimension::length(inner * DEST_SHARE);
        what.style.flex_grow = 0.0;
    }
    let mut title = view::row(part(6))
        .gap(theme.spacing.sm)
        .child(what)
        .children(marks);
    title.style.align_items = AlignItems::CENTER;
    let mut labels = view::col(part(8))
        .grow()
        .min_width(0.0)
        .clip()
        .child(title)
        .child(view::text(part(9), &sub, second).elide());
    labels.style.justify_content = JustifyContent::CENTER;
    let mut row = view::row(row_key(&rule.id))
        .width(inner)
        .height(theme.metrics.large_row)
        .gap(theme.spacing.md)
        .padding_xy(theme.spacing.md, 0.0)
        .child(view::icon(part(11), "circle-stop", icon::MD).tint(Role::Danger))
        .child(labels)
        .children(trailing);
    row.style.align_items = AlignItems::CENTER;
    row
}

fn empty_card(width: f32, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let body = view::col(Key::named("barita-rules-empty"))
        .width(width - 2.0 * theme.metrics.plate_padding)
        .padding_xy(theme.spacing.md, theme.spacing.md)
        .child(view::text(
            Key::named("barita-rules-empty-title"),
            words::EMPTY_TITLE,
            style(
                theme.type_scale.row_title,
                Weight::Semibold,
                false,
                Role::TextHi,
            ),
        ))
        .child(
            view::text(
                Key::named("barita-rules-empty-text"),
                words::EMPTY_TEXT,
                style(
                    theme.type_scale.row_secondary,
                    Weight::Regular,
                    false,
                    Role::TextLo,
                ),
            )
            .wrap(),
        );
    card_of("barita-rules-empty-card", vec![body], width, cx)
}

fn undone_card(
    env: &Env,
    gone: &[RevertedItem],
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let rows = gone
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let name = shorten(&app_name(env, &item.app, item.name.as_deref()), NAME_SHOWN);
            card_row(
                CardRow {
                    id: 200 + index as u64,
                    icon: "rotate-ccw",
                    ink: Role::TextLo,
                    title: words::reverted_title(&name, dest_text(item.dest.as_ref()).as_deref()),
                    sub: if item.why == RevertWhy::Timeout {
                        words::REVERTED_TIMEOUT
                    } else {
                        words::REVERTED_BY_YOU
                    },
                    button: Some((
                        again_key(&item.key),
                        "rotate-ccw",
                        words::APPLY_AGAIN,
                        enabled,
                    )),
                },
                width - 2.0 * cx.theme.metrics.plate_padding,
                cx,
            )
        })
        .collect();
    card_of("barita-rules-undone-card", rows, width, cx)
}

/// «Lo que nunca se bloquea», which folds.
fn never_header(open: bool, cx: &ViewCx<'_>) -> View {
    let mut spacer = view::row(Key::named("barita-rules-never-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut row = view::row(never_key())
        .height(cx.theme.metrics.control)
        .radius(cx.theme.radius_md)
        .plate(Plate::Row)
        .interactive()
        .focusable()
        .child(label(
            Key::named("barita-rules-never-name"),
            words::NEVER,
            cx,
        ))
        .child(spacer)
        .child(
            view::icon(
                Key::named("barita-rules-never-chevron"),
                if open { "chevron-up" } else { "chevron-down" },
                icon::SM,
            )
            .tint(Role::TextFaint),
        );
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.right = LengthPercentage::length(cx.theme.spacing.md);
    row
}

fn never_card(width: f32, cx: &ViewCx<'_>) -> View {
    let rows = [
        (words::NEVER_SERVICES, words::NEVER_SERVICES_SUB),
        (words::NEVER_ANY, words::NEVER_ANY_SUB),
    ]
    .into_iter()
    .zip(300..)
    .map(|((title, sub), id)| {
        card_row(
            CardRow {
                id,
                icon: "lock",
                ink: Role::Success,
                title: title.to_owned(),
                sub,
                button: None,
            },
            width - 2.0 * cx.theme.metrics.plate_padding,
            cx,
        )
    })
    .collect();
    card_of("barita-rules-never-card", rows, width, cx)
}
