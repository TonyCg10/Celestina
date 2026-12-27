//! The page «Bloqueos» (the preview's `rulePage`): the rules by application, what was undone, what
//! is never blocked, the boards for a calistod that cannot block, and the way to a new rule.

use std::time::Duration;

use calisto_client::{
    Area, AreaState, Link, NetDetail, NetRuleItem, RevertWhy, RevertedItem, RuleDest, RuleState,
    NEEDS_NEWER,
};
use celestina_app::{
    controls::{button, button_with_icon, icon_button, text_field, ButtonKind, Label},
    table, AppCx, FieldId, MenuItem, Notice, NoticeKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon, spacing};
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
    widgets::{
        blank, card_height, chip, chip_width, column_width, hint, id_of, label, note_height,
        page_area, plate, shorten, style, tinted_chip, Scroller, BLOCK_GAP, GLYPH_SHARE,
        LABEL_HEIGHT, TALL_ROW,
    },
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

fn content_key() -> Key {
    Key::named("barita-rules-content")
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
    let size = page_area(cx.size);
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
            cx.theme,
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
        let (width, height) = page_area(cx.size);
        let column = column_width(width);
        let theme = cx.theme;
        let stopped = super::stopped(env);
        let mut blocks: Vec<(View, f32)> = Vec::new();
        match env.source.net_detail() {
            Some(NetDetail::Paused) => blocks.push(notice_card(
                1,
                words::PAUSED_TITLE,
                words::PAUSED_TEXT,
                Some((
                    resume_key(),
                    "rotate-ccw",
                    words::RESUME,
                    !busy && env.source.link() == Link::Ready,
                )),
                column,
                cx,
            )),
            Some(NetDetail::BadFile) => blocks.push(notice_card(
                2,
                words::BAD_FILE_TITLE,
                words::BAD_FILE_TEXT,
                None,
                column,
                cx,
            )),
            _ => {}
        }
        blocks.push(toolbar(stopped.is_none(), column, cx));

        let found = groups(env, &self.query);
        if found.is_empty() {
            blocks.push(if super::rules(env).is_empty() {
                empty_card(column, cx)
            } else {
                let note = hint(
                    Key::named("barita-rules-none"),
                    "info",
                    words::NO_MATCH,
                    column,
                    theme,
                );
                (note, note_height(words::NO_MATCH, column, theme))
            });
        }
        let removable = super::removable(env);
        let paused = env.source.net_detail() == Some(NetDetail::Paused);
        for group in &found {
            blocks.push(group_header(group, column, cx));
            let rows: Vec<View> = group
                .rules
                .iter()
                .map(|rule| {
                    let row = rule_row(env, rule, removable, paused, column, cx);
                    if self.lit.as_deref() == Some(rule.id.as_str()) {
                        row.radius(theme.radius_md).fill(Role::SurfaceSelected)
                    } else {
                        row
                    }
                })
                .collect();
            let tall = card_height(rows.len(), TALL_ROW);
            let key = Key::indexed("barita-rules-card", id_of(&group.app));
            blocks.push((plate(key, rows, column, cx), tall));
        }

        let gone = undone(env);
        if !gone.is_empty() {
            blocks.push((
                label(Key::named("barita-rules-undone"), words::REVERTED, cx),
                LABEL_HEIGHT,
            ));
            let enabled = !busy && stopped.is_none();
            blocks.push(undone_card(env, &gone, enabled, column, cx));
        }

        blocks.push(never_header(self.never_open, column, cx));
        if self.never_open {
            blocks.push(never_card(column, cx));
        }
        let note = hint(
            Key::named("barita-rules-hint"),
            "terminal",
            words::HINT,
            column,
            theme,
        );
        blocks.push((note, note_height(words::HINT, column, theme)));

        let total = blocks.iter().map(|(_, h)| h + BLOCK_GAP).sum::<f32>();
        let content = view::col(content_key())
            .width(column)
            .gap(BLOCK_GAP)
            .children(blocks.into_iter().map(|(view, _)| view).collect::<Vec<_>>());
        self.scroll.view(page_key(), content, total, height)
    }
}

/// A card of card rows, `heights` tall together.
fn card_of(key: &'static str, rows: Vec<(View, f32)>, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let inner: f32 = rows.iter().map(|(_, h)| h).sum();
    let rows: Vec<View> = rows.into_iter().map(|(view, _)| view).collect();
    let extra = card_height(rows.len(), 0.0);
    (plate(Key::named(key), rows, width, cx), inner + extra)
}

fn notice_card(
    id: u64,
    title: &str,
    text: &str,
    button: Option<(Key, &'static str, &'static str, bool)>,
    width: f32,
    cx: &ViewCx<'_>,
) -> (View, f32) {
    let row = card_row(
        CardRow {
            id: 100 + id,
            icon: "circle-alert",
            ink: Role::Warning,
            title: title.to_owned(),
            sub: text,
            button,
        },
        width - 2.0 * spacing::CARD_INSET,
        cx,
    );
    card_of("barita-rules-notice", vec![row], width, cx)
}

/// The search and «Nueva regla».
fn toolbar(can_block: bool, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let height = control::FIELD_HEIGHT.max(control::ICON_BUTTON_SIZE);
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
        .gap(spacing::SM)
        .children([search, spacer, new]);
    bar.style.align_items = AlignItems::CENTER;
    (bar, height)
}

fn group_header(group: &Group, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let id = id_of(&group.app);
    let height = LABEL_HEIGHT.max(control::CAPSULE_BUTTON_HEIGHT);
    let mut spacer = view::row(Key::indexed("barita-rules-head-spacer", id)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut row = view::row(Key::indexed("barita-rules-head", id))
        .width(width)
        .height(height)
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
    (row, height)
}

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
    let mut marked = 0.0;
    if matches!(
        rule.dest,
        Some(RuleDest::Name {
            subdomains: true,
            ..
        })
    ) {
        marks.push(chip(
            part(1),
            part(2),
            words::SUBDOMAINS,
            Role::ControlFill,
            theme,
        ));
        marked += chip_width(words::SUBDOMAINS, theme) + spacing::SM;
    }
    if pending {
        marks.push(tinted_chip(
            part(3),
            part(4),
            words::CHIP_PENDING,
            Role::ControlFill,
            Role::Warning,
            theme,
        ));
        marked += chip_width(words::CHIP_PENDING, theme) + spacing::SM;
    }
    let mut trailing = Vec::new();
    let mut trail = 0.0;
    if !pending {
        let meta = if paused {
            Some(words::IN_PAUSE.to_owned())
        } else {
            rule.hits_today.map(words::attempts_today)
        };
        if let Some(meta) = meta {
            let size = theme.type_scale.caption;
            trail += meta.chars().count() as f32 * size * GLYPH_SHARE + spacing::MD;
            trailing.push(view::text(
                part(5),
                &meta,
                style(size, Weight::Regular, true, Role::TextFaint),
            ));
        }
        trailing.push(icon_button(
            remove_key(&rule.id),
            "x",
            Label::new(words::REMOVE_RULE),
            removable,
            cx,
        ));
        trail += control::ICON_BUTTON_SIZE + spacing::MD;
    }
    let inner = width - 2.0 * spacing::CARD_INSET;
    let room = (inner - 3.0 * spacing::MD - icon::MD - trail).max(1.0);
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
    let mut title = view::row(part(6))
        .gap(spacing::SM)
        .child(view::text(
            part(7),
            &table::cut_to_width(&what, first.size, (room - marked).max(1.0)),
            first,
        ))
        .children(marks);
    title.style.align_items = AlignItems::CENTER;
    let mut labels = view::col(part(8))
        .width(room)
        .clip()
        .child(title)
        .child(view::text(
            part(9),
            &table::cut_to_width(&sub, second.size, room),
            second,
        ));
    labels.style.justify_content = JustifyContent::CENTER;
    let mut spacer = view::row(part(10)).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut row = view::row(row_key(&rule.id))
        .width(inner)
        .height(TALL_ROW)
        .gap(spacing::MD)
        .child(view::icon(part(11), "circle-stop", icon::MD).tint(Role::Danger))
        .child(labels)
        .child(spacer)
        .children(trailing);
    row.style.align_items = AlignItems::CENTER;
    row.style.padding.left = LengthPercentage::length(spacing::MD);
    row.style.padding.right = LengthPercentage::length(spacing::MD);
    row
}

fn empty_card(width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let theme = cx.theme;
    let room = (width - 2.0 * spacing::CARD_INSET - 2.0 * spacing::MD).max(1.0);
    let second = theme.type_scale.row_secondary;
    let chars = words::EMPTY_TEXT.chars().count() as f32 * second * GLYPH_SHARE;
    let height = theme.type_scale.row_title * 1.45
        + (chars / room).ceil().max(1.0) * second * 1.45
        + 2.0 * spacing::MD;
    let body = view::col(Key::named("barita-rules-empty"))
        .width(width - 2.0 * spacing::CARD_INSET)
        .height(height)
        .padding_xy(spacing::MD, spacing::MD)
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
                style(second, Weight::Regular, false, Role::TextLo),
            )
            .max_width(room),
        );
    card_of("barita-rules-empty-card", vec![(body, height)], width, cx)
}

fn undone_card(
    env: &Env,
    gone: &[RevertedItem],
    enabled: bool,
    width: f32,
    cx: &ViewCx<'_>,
) -> (View, f32) {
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
                width - 2.0 * spacing::CARD_INSET,
                cx,
            )
        })
        .collect();
    card_of("barita-rules-undone-card", rows, width, cx)
}

/// «Lo que nunca se bloquea», which folds.
fn never_header(open: bool, width: f32, cx: &ViewCx<'_>) -> (View, f32) {
    let mut spacer = view::row(Key::named("barita-rules-never-spacer")).grow();
    spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
    let mut row = view::row(never_key())
        .width(width)
        .height(LABEL_HEIGHT)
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
    row.style.padding.right = LengthPercentage::length(spacing::MD);
    (row, LABEL_HEIGHT)
}

fn never_card(width: f32, cx: &ViewCx<'_>) -> (View, f32) {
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
            width - 2.0 * spacing::CARD_INSET,
            cx,
        )
    })
    .collect();
    card_of("barita-rules-never-card", rows, width, cx)
}
