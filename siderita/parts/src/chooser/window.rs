//! One app chooser window: rows, search, selection, the open/store/cancel
//! outcomes, entering and leaving rows, and the wait for a launch token. No
//! host: effects come back as [`Outcome`] and fields the app reads.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    path::PathBuf,
    time::{Duration, Instant},
};

use super::{
    display_line, Badge, Choice, ChooseAnswer, ChooseRequest, Chooser, Intro, Loaded, Row,
};
use crate::dialogs::open_with::{app_icon, app_row, AppIcon};
use std::cell::Cell;

use celestina_app::{
    controls::{button, button_with_icon, text_field, ButtonKind},
    scroll_area, FieldId, Key, ScrollState, TickCx, UiEvent, View, ViewCx, WindowId,
};
use celestina_paint::{MaterialStyle, Role, TextStyle, Theme, Weight, LINE_HEIGHT};
use celestina_tokens::spacing;
use celestina_ui::MotionMs;
use celestina_ui::{view, ClickPair, ListKey, LINEAR, ONE_UI};
use siderita_model::copy;

/// The search field.
pub const SEARCH_FIELD: FieldId = FieldId(0x5344_0201);
/// How long the answer waits for the launch token before it falls back to
/// the caller's.
pub const LAUNCH_TOKEN_WAIT: Duration = Duration::from_millis(500);
/// Window width and the tallest it gets, logical px (spec §4.2).
pub const WIDTH: u32 = 440;
pub const MAX_HEIGHT: u32 = 560;
/// The list's viewport at seven rows (spec §4.2).
const LIST_VIEWPORT: f32 = 296.0;
const ROW_GAP: f32 = 2.0;
const EMPTY_ICON: f32 = 32.0;
const DIVIDER: f32 = 1.0;

pub fn open_key() -> Key {
    Key::named("sidc-open")
}
pub fn cancel_key() -> Key {
    Key::named("sidc-cancel")
}
pub fn store_key() -> Key {
    Key::named("sidc-store")
}
pub fn search_key() -> Key {
    Key::named("sidc-search")
}
fn list_key() -> Key {
    Key::named("sidc-list")
}

/// The key of the row of launcher `id`.
pub fn row_key(id: &str) -> Key {
    Key::indexed("sidc-row", hashed(id))
}

fn hashed(id: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// What an event decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Stay,
    Chose(String),
    Cancel,
    Store,
}

struct Waiting {
    id: String,
    /// The toolkit's id of the token request, once it has one.
    request: Option<u64>,
    since: Instant,
}

struct Leaving {
    row: Row,
    at: usize,
    since: Instant,
}

pub struct ChooserWindow {
    pub token: String,
    pub app_id: String,
    pub content_type: String,
    pub last_choice: Option<String>,
    pub window: Option<WindowId>,
    /// The generation of the newest read asked for.
    pub generation: u64,
    /// A node the app should focus (once, after the next event or when the
    /// window takes the keyboard).
    pub focus_wanted: Option<Key>,
    answer: ChooseAnswer,
    title: String,
    subtitle: String,
    requester: Option<String>,
    store: bool,
    chooser: Chooser,
    icons: HashMap<String, PathBuf>,
    entering: HashMap<String, Instant>,
    leaving: Vec<Leaving>,
    clicks: ClickPair,
    scroll: ScrollState,
    waiting: Option<Waiting>,
    reduced_motion: bool,
    /// The window's duration ladder.
    motion: MotionMs,
    /// A row's height as of the last view.
    full_row: Cell<f32>,
}

impl std::fmt::Debug for ChooserWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChooserWindow")
            .field("token", &self.token)
            .finish()
    }
}

/// The title: the file's name, else the link's host, else the window's.
fn title_of(filename: Option<&str>, uri: Option<&str>) -> String {
    if let Some(name) = filename.map(display_line).filter(|n| !n.is_empty()) {
        return copy::open_with_title(&name);
    }
    match uri.and_then(host_of) {
        Some(host) => copy::chooser_title_link(&display_line(host)),
        None => copy::CHOOSER_WINDOW_TITLE.to_owned(),
    }
}

/// The host of `scheme://[user@]host[:port]/…`.
fn host_of(uri: &str) -> Option<&str> {
    let rest = uri.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

/// The room for words and rows inside the window's padding at the Normal
/// density, which the window is opened at.
const ROW_WIDTH: f32 = 440.0 - 40.0;

/// The width `text` takes at type `size`, estimated on the wide side: the
/// window is sized before anything can measure it. CJK and emoji fill the em,
/// the suite's own font 0.6 of it at most.
fn estimated_width(text: &str, size: f32) -> f32 {
    let em = |c: char| if c >= '\u{2E80}' { 1.0 } else { 0.6 };
    text.chars().map(em).sum::<f32>() * size
}

/// Lines `text` takes at type `size` wrapped to the window.
fn lines(text: &str, size: f32) -> f32 {
    (estimated_width(text, size) / ROW_WIDTH).ceil().max(1.0)
}

impl ChooserWindow {
    /// A window for `request` with what a first read found.
    pub fn open(request: ChooseRequest, loaded: Loaded) -> ChooserWindow {
        let intro = loaded.intro.unwrap_or_default();
        let Intro {
            description,
            requester,
            store,
        } = intro;
        let chooser = Chooser::new(loaded.rows, request.last_choice.as_deref());
        let focus = if chooser.has_search() {
            search_key()
        } else {
            chooser.selected().map_or_else(open_key, row_key)
        };
        ChooserWindow {
            title: title_of(request.filename.as_deref(), request.uri.as_deref()),
            subtitle: copy::chooser_subtitle(description.as_deref(), &request.content_type),
            requester,
            store,
            token: request.token,
            app_id: request.app_id,
            content_type: request.content_type,
            last_choice: request.last_choice,
            window: None,
            generation: loaded.generation,
            focus_wanted: Some(focus),
            answer: request.answer,
            chooser,
            icons: loaded.icons.into_iter().collect(),
            entering: HashMap::new(),
            leaving: Vec::new(),
            clicks: ClickPair::default(),
            scroll: ScrollState::new(),
            waiting: None,
            reduced_motion: false,
            motion: Theme::dark().motion,
            full_row: Cell::new(spacing::ROW_HEIGHT), // style: allow default before a theme exists
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn selected(&self) -> Option<&str> {
        self.chooser.selected()
    }

    #[cfg(test)]
    pub fn has_search_for_test(&self) -> bool {
        self.chooser.has_search()
    }

    pub fn has_store(&self) -> bool {
        self.store
    }

    /// The width and height the window is opened with, at the suite's own type
    /// scale: the theme of a window arrives with its first view.
    pub fn size(&self) -> (u32, u32) {
        let theme = Theme::for_window(&MaterialStyle::default());
        let rows = self.chooser.rows().len();
        let list = if rows == 0 {
            EMPTY_ICON + theme.spacing.sm + 2.0 * theme.type_scale.body * LINE_HEIGHT
        } else {
            (rows as f32 * (theme.metrics.window_row + ROW_GAP) - ROW_GAP).min(LIST_VIEWPORT)
        };
        let height = (self.around_list(&theme) + list).ceil() as u32;
        (WIDTH, height.min(MAX_HEIGHT))
    }

    /// The height of everything but the list: padding, gaps and the other
    /// parts.
    fn around_list(&self, theme: &Theme) -> f32 {
        let scale = &theme.type_scale;
        let text = |text: &str, size: f32| lines(text, size) * size * LINE_HEIGHT;
        let control = theme.control.capsule_height;
        let requester = self.requester.as_deref().map(copy::chooser_requester);
        let store = self.store && !self.chooser.rows().is_empty();
        let parts = [
            Some(text(&self.title, scale.row_title)),
            Some(text(&self.subtitle, scale.row_secondary)),
            requester.map(|line| text(&line, scale.caption)),
            self.chooser.has_search().then_some(control),
            store.then_some(DIVIDER + theme.spacing.sm + control),
            Some(control),
        ];
        // Each part and the list; one gap fewer than their number.
        let gaps = parts.iter().flatten().count() as f32 * theme.spacing.md;
        parts.iter().flatten().sum::<f32>() + gaps + 2.0 * theme.spacing.xl
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.reduced_motion = on;
    }

    /// Answers once: the first answer wins.
    pub fn answer(&self, choice: Option<Choice>) {
        self.answer.send(choice);
    }

    pub fn waiting_for(&self) -> Option<&str> {
        self.waiting.as_ref().map(|w| w.id.as_str())
    }

    /// The toolkit answered the token request of the choice being waited for.
    pub fn token_requested(&mut self, request: Option<u64>) -> bool {
        let Some(waiting) = self.waiting.as_mut() else {
            return false;
        };
        waiting.request = request;
        request.is_some()
    }

    /// The token of toolkit request `request` arrived: the choice to answer
    /// with, when it is the one waited for.
    pub fn take_token(&mut self, request: u64, token: Option<String>) -> Option<Choice> {
        if self.waiting.as_ref()?.request != Some(request) {
            return None;
        }
        self.end_wait(token)
    }

    /// The choice, without a token, once the wait ran out at `now`.
    pub fn wait_over(&mut self, now: Instant) -> Option<Choice> {
        if now.saturating_duration_since(self.waiting.as_ref()?.since) < LAUNCH_TOKEN_WAIT {
            return None;
        }
        self.end_wait(None)
    }

    fn end_wait(&mut self, activation_token: Option<String>) -> Option<Choice> {
        let id = self.waiting.take()?.id;
        Some(Choice {
            id,
            activation_token,
        })
    }

    pub fn set_query(&mut self, text: &str) {
        self.chooser.set_query(text);
        self.show_selection();
    }

    /// Replaces the rows with a newer read.
    pub fn update(&mut self, loaded: Loaded, now: Instant) {
        let old: Vec<Row> = self.chooser.rows().to_vec();
        let changed = self.chooser.update(loaded.rows);
        self.icons = loaded.icons.into_iter().collect();
        // A row back before it finished leaving is drawn once, as a live one.
        let live = self.chooser.rows();
        self.leaving
            .retain(|gone| live.iter().all(|row| row.id != gone.row.id));
        if self.reduced_motion {
            self.leaving.clear();
            self.entering.clear();
        } else {
            for id in changed.entered {
                self.entering.insert(id, now);
            }
            for id in changed.left {
                if let Some(at) = old.iter().position(|row| row.id == id) {
                    self.leaving.push(Leaving {
                        row: old[at].clone(),
                        at,
                        since: now,
                    });
                }
            }
        }
        self.show_selection();
    }

    /// Advances the motion and the token wait; true while a frame is due.
    pub fn tick(&mut self, now: Instant) -> bool {
        let (enter, leave) = (self.motion.normal_time(), self.motion.exit_time());
        self.entering
            .retain(|_, since| now.saturating_duration_since(*since) < enter);
        self.leaving
            .retain(|gone| now.saturating_duration_since(gone.since) < leave);
        !self.entering.is_empty() || !self.leaving.is_empty() || self.waiting.is_some()
    }

    /// The scroll follows the wheel and the focus.
    pub fn follow(&mut self, cx: &mut TickCx<'_>) {
        self.motion = cx.ladder();
        self.scroll.follow(list_key(), cx);
    }

    /// Height of the slot of row `id` at `now`: 0 entering, a window row at rest.
    pub fn row_height(&self, id: &str, now: Instant) -> f32 {
        let full = self.full_row.get();
        if self.reduced_motion || self.motion.exit_time().is_zero() {
            return full;
        }
        if let Some(since) = self.entering.get(id) {
            let share = now.saturating_duration_since(*since).as_secs_f32()
                / self.motion.normal_time().as_secs_f32();
            return full * ONE_UI.eval(share);
        }
        if let Some(gone) = self.leaving.iter().find(|gone| gone.row.id == id) {
            let share = now.saturating_duration_since(gone.since).as_secs_f32()
                / self.motion.exit_time().as_secs_f32();
            return full * (1.0 - LINEAR.eval(share));
        }
        full
    }

    fn show_selection(&mut self) {
        let Some(selected) = self.chooser.selected() else {
            return;
        };
        let at = self
            .chooser
            .visible()
            .iter()
            .position(|&i| self.chooser.rows()[i].id == selected);
        if let Some(at) = at {
            let row = self.full_row.get();
            let top = at as f32 * (row + ROW_GAP);
            self.scroll.scroll_to_show(top, top + row);
        }
    }

    // ----- events

    pub fn event(&mut self, ev: &UiEvent, now: Instant) -> Outcome {
        if self.waiting.is_some() {
            return Outcome::Stay;
        }
        match ev {
            UiEvent::Escape => Outcome::Cancel,
            UiEvent::Scroll(_, _, dy) => {
                self.scroll.wheel(*dy);
                Outcome::Stay
            }
            UiEvent::Key(_, key, _) => {
                self.list_key(*key);
                Outcome::Stay
            }
            UiEvent::Click(key) => self.click(*key, now),
            UiEvent::Activate(key) => self.activate(*key),
            _ => Outcome::Stay,
        }
    }

    fn list_key(&mut self, key: ListKey) {
        let rows = self.chooser.visible().len() as isize;
        let delta = match key {
            ListKey::Up => -1,
            ListKey::Down => 1,
            ListKey::PageUp => -7,
            ListKey::PageDown => 7,
            ListKey::Home => -rows,
            ListKey::End => rows,
            _ => return,
        };
        self.chooser.move_selection(delta);
        self.show_selection();
        if !self.chooser.has_search() {
            self.focus_wanted = self.chooser.selected().map(row_key);
        }
    }

    fn id_of(&self, key: Key) -> Option<String> {
        self.chooser
            .visible()
            .iter()
            .map(|&i| &self.chooser.rows()[i].id)
            .find(|id| row_key(id) == key)
            .cloned()
    }

    fn click(&mut self, key: Key, now: Instant) -> Outcome {
        if key == cancel_key() {
            return Outcome::Cancel;
        }
        if key == open_key() {
            return self.open_selected();
        }
        if key == store_key() {
            return Outcome::Store;
        }
        let Some(id) = self.id_of(key) else {
            return Outcome::Stay;
        };
        self.chooser.select(&id);
        if self.chooser.has_search() {
            self.focus_wanted = Some(search_key());
        }
        if self.clicks.click(key, now) {
            return Outcome::Chose(id);
        }
        Outcome::Stay
    }

    fn activate(&mut self, key: Key) -> Outcome {
        if key == cancel_key() {
            return Outcome::Cancel;
        }
        if key == store_key() {
            return Outcome::Store;
        }
        if let Some(id) = self.id_of(key) {
            self.chooser.select(&id);
            return Outcome::Chose(id);
        }
        self.open_selected()
    }

    /// The main button: the selected row, or the store when there are no
    /// choices at all.
    fn open_selected(&mut self) -> Outcome {
        if self.chooser.rows().is_empty() {
            return if self.store {
                Outcome::Store
            } else {
                Outcome::Stay
            };
        }
        match self.chooser.selected() {
            Some(id) => Outcome::Chose(id.to_owned()),
            None => Outcome::Stay,
        }
    }

    /// The person chose `id`: the answer waits for the launch token.
    pub fn begin_wait(&mut self, id: &str, now: Instant) {
        self.waiting = Some(Waiting {
            id: id.to_owned(),
            request: None,
            since: now,
        });
    }

    // ----- view

    pub fn view(&self, cx: &ViewCx<'_>, now: Instant) -> View {
        let style = |size: f32, weight: Weight, role: Role| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let mut root = view::col(Key::named("sidc-root"))
            .size(cx.size.0, cx.size.1)
            .fill(Role::Canvas)
            .radius(cx.theme.metrics.radius.window)
            .padding(cx.theme.spacing.xl)
            .gap(cx.theme.spacing.md);
        self.full_row.set(cx.theme.metrics.window_row);
        root = root.child(
            view::text(
                Key::named("sidc-title"),
                &self.title,
                style(
                    cx.theme.type_scale.row_title,
                    Weight::Semibold,
                    Role::TextHi,
                ),
            )
            .max_width(ROW_WIDTH),
        );
        root = root.child(
            view::text(
                Key::named("sidc-subtitle"),
                &self.subtitle,
                style(
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                ),
            )
            .max_width(ROW_WIDTH),
        );
        if let Some(name) = &self.requester {
            root = root.child(
                view::text(
                    Key::named("sidc-requester"),
                    &copy::chooser_requester(name),
                    style(cx.theme.type_scale.caption, Weight::Regular, Role::TextLo),
                )
                .max_width(ROW_WIDTH),
            );
        }
        if self.chooser.has_search() {
            root = root.child(text_field(
                search_key(),
                SEARCH_FIELD,
                copy::CHOOSER_SEARCH_PLACEHOLDER,
                None,
                true,
                cx,
            ));
        }
        let empty = self.chooser.rows().is_empty();
        root = root.child(if empty {
            self.notice(cx, "app-window", copy::CHOOSER_EMPTY, style)
        } else {
            self.list(cx, now, style)
        });
        if self.store && !empty {
            root = root.child(self.store_row(cx));
        }
        root.child(self.buttons(cx, empty))
    }

    /// A glyph over a muted line, in the list's place.
    fn notice(
        &self,
        cx: &ViewCx<'_>,
        icon: &'static str,
        text: &str,
        style: impl Fn(f32, Weight, Role) -> TextStyle,
    ) -> View {
        let mut col = view::col(Key::named("sidc-notice"))
            .gap(cx.theme.spacing.sm)
            .child(view::icon(Key::named("sidc-notice-icon"), icon, EMPTY_ICON).tint(Role::TextLo))
            .child(
                view::text(
                    Key::named("sidc-notice-text"),
                    text,
                    style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
                )
                .max_width(ROW_WIDTH),
            );
        col.style.align_items = taffy::AlignItems::CENTER;
        col
    }

    fn list(
        &self,
        cx: &ViewCx<'_>,
        now: Instant,
        style: impl Fn(f32, Weight, Role) -> TextStyle,
    ) -> View {
        if self.chooser.visible().is_empty() {
            let text = copy::chooser_no_match(&display_line(self.chooser.query()));
            return self.notice(cx, "search", &text, style);
        }
        let mut shown: Vec<&Row> = self
            .chooser
            .visible()
            .iter()
            .map(|&i| &self.chooser.rows()[i])
            .collect();
        let query = self.chooser.query().to_lowercase();
        for gone in &self.leaving {
            if query.is_empty() || gone.row.name.to_lowercase().contains(&query) {
                shown.insert(gone.at.min(shown.len()), &gone.row);
            }
        }
        let mut col = view::col(list_key()).gap(ROW_GAP);
        let mut height = 0.0;
        for row in &shown {
            let slot = self.row_height(&row.id, now);
            let icon = self
                .icons
                .get(&row.id)
                .map_or(AppIcon::Generic, |path| AppIcon::File(path.clone()));
            let badge = row.badge.map(|b| match b {
                Badge::Default => copy::OPEN_WITH_DEFAULT_BADGE,
                Badge::Last => copy::OPEN_WITH_LAST_BADGE,
            });
            let selected = self.chooser.selected() == Some(row.id.as_str());
            let key = row_key(&row.id);
            let lead = app_icon(Key::indexed("sidc-row-icon", hashed(&row.id)), icon);
            let inner = app_row(cx, key, lead, &row.name, badge, selected);
            let mut slot_view = view::col(Key::indexed("sidc-slot", hashed(&row.id)))
                .height(slot)
                .clip()
                .child(inner);
            slot_view.style.flex_shrink = 0.0;
            col = col.child(slot_view);
            height += slot + ROW_GAP;
        }
        // A long title or larger text takes its room from the list, never from
        // the buttons under it.
        let room = (cx.size.1 - self.around_list(cx.theme))
            .clamp(cx.theme.metrics.window_row, LIST_VIEWPORT);
        let viewport = (height - ROW_GAP).clamp(0.0, room);
        let mut area = scroll_area(Key::named("sidc-scroll"), &self.scroll, viewport, col);
        // Its rows give it no size of their own: it would shrink to nothing.
        area.style.flex_shrink = 0.0;
        area
    }

    fn store_row(&self, cx: &ViewCx<'_>) -> View {
        let divider = view::row(Key::named("sidc-divider"))
            .height(DIVIDER)
            .fill(Role::HairlineControl);
        let row = button_with_icon(
            store_key(),
            "package",
            copy::CHOOSER_STORE,
            ButtonKind::Normal,
            true,
            cx,
        );
        view::col(Key::named("sidc-store-block"))
            .gap(cx.theme.spacing.sm)
            .children([divider, row])
    }

    fn buttons(&self, cx: &ViewCx<'_>, empty: bool) -> View {
        let mut items = vec![button(
            cancel_key(),
            copy::DIALOG_CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        )];
        if empty {
            if self.store {
                items.push(button_with_icon(
                    open_key(),
                    "package",
                    copy::CHOOSER_STORE,
                    ButtonKind::Main,
                    true,
                    cx,
                ));
            }
        } else {
            items.push(button(
                open_key(),
                copy::OPEN_WITH_OPEN,
                ButtonKind::Main,
                self.chooser.selected().is_some(),
                cx,
            ));
        }
        let mut row = view::row(Key::named("sidc-buttons"))
            .gap(cx.theme.spacing.sm)
            .children(items);
        row.style.justify_content = taffy::JustifyContent::FLEX_END;
        row
    }
}
