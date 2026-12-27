//! Servicios: every unit of both managers in one list, with the search, the
//! three scope toggles and the three actions on the bar (plan
//! `2026-12-13-hematita-rust-plan.md`, unit H4; the Qt build's
//! `ServicesPage.qml`, `ServiceRow.qml` and `services.rs`).
//!
//! The selection is a unit, which is its name and its manager together: the
//! same name can exist on both buses. An action asks first. Its answer comes
//! back from a worker and is shown only while it is still the newest action
//! asked (`publish::still_current`). The engine's `units::act` refuses a unit
//! the latest listing does not carry on that manager, so a unit that left
//! between the dialog and the answer is never sent to systemd.

use std::{
    cell::Cell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Arc,
    time::Instant,
};

use celestina_app::{
    controls::{button, text_field, tool_button, tool_switch, ButtonKind, Label},
    list::{list, ListOutcome, ListState, Rows},
    AppCx, FieldId, Key, MenuItem, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{self as pieces, Actions as Buttons, Confirm};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, radius, size};
use celestina_ui::{view, ListKey, Plate};
use hematita_core::services::{is_actionable, project, Unit, UnitKind};
use hematita_engine::{
    publish,
    sampler::{Section, ServiceSnapshot, Snapshot},
    units::{Action, Outcome, Scope},
};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use crate::{
    actions::Actions,
    app::Message,
    copy, marks,
    processes::table::{bar_height, page_area, text_style, DEBOUNCE},
    section::{SectionMessage, SectionView},
    worker::Workers,
};

#[cfg(test)]
pub(crate) mod tests;

/// The line under the bar; its room is reserved so the list does not jump.
/// Token candidate.
const NOTE_HEIGHT: f32 = 20.0;
/// The prefix of the dialog's keys.
const DIALOG: &str = "hematita-services";
/// A row's height before the first frame says its own.
const FIRST_ROW: f32 = 40.0;
const HEADER_HEIGHT: f32 = size::CONTROL_HEIGHT_SM;
const FIRST_VIEWPORT: f32 = 400.0;
const FIELD: FieldId = FieldId(0x6003);

/// What a worker sends back after an action.
#[derive(Debug)]
pub enum Msg {
    Acted(Acted),
}

/// An action's result: whose, which, how it went, and which ask it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Acted {
    pub token: u64,
    pub name: String,
    pub scope: Scope,
    pub action: Action,
    pub outcome: Outcome,
}

/// An action on its way to a worker.
pub struct Job {
    actions: Actions,
    listing: ServiceSnapshot,
    token: u64,
    name: String,
    scope: Scope,
    action: Action,
}

impl Job {
    /// Asks the manager. Blocks until systemd (and polkit) answered: a
    /// worker's.
    pub fn run(self) -> Acted {
        let outcome = self
            .actions
            .unit(&self.listing, &self.name, self.scope, self.action);
        Acted {
            token: self.token,
            name: self.name,
            scope: self.scope,
            action: self.action,
            outcome,
        }
    }
}

/// The dialog: which unit, which manager, which action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub name: String,
    pub scope: Scope,
    pub action: Action,
}

/// The last action's answer; `None` while it is still on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    token: u64,
    name: String,
    scope: Scope,
    action: Action,
    outcome: Option<Outcome>,
}

/// A unit as the list shows it.
#[derive(Clone, Debug)]
struct Entry {
    unit: Unit,
    actionable: bool,
}

/// What the page made of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    No,
    Yes,
    /// The page's, and the list takes the keyboard focus (a click on a row).
    Focus,
}

impl Handled {
    fn of(handled: bool) -> Handled {
        if handled {
            Handled::Yes
        } else {
            Handled::No
        }
    }
}

/// The page of Servicios.
pub struct Services {
    actions: Actions,
    workers: Workers,
    /// The newest listing: the units the actions are checked against.
    listing: Option<ServiceSnapshot>,
    units: Vec<Unit>,
    system_down: Option<String>,
    user_down: Option<String>,
    search: String,
    applied: String,
    debounce: Option<Instant>,
    show_system: bool,
    show_user: bool,
    services_only: bool,
    entries: Vec<Entry>,
    list: ListState,
    selected: Option<(Scope, String)>,
    dialog: Option<Dialog>,
    /// A row's height in the last frame, for the keys.
    row_height: Cell<f32>,
    answer: Option<Answer>,
    token: u64,
    viewport: Cell<f32>,
}

impl Services {
    pub fn new(actions: Actions, workers: Workers) -> Services {
        Services {
            actions,
            workers,
            listing: None,
            units: Vec::new(),
            system_down: None,
            user_down: None,
            search: String::new(),
            applied: String::new(),
            debounce: None,
            show_system: true,
            show_user: true,
            // A machine has hundreds of mounts, slices and devices and a few
            // dozen services: the page opens on what a person came for.
            services_only: true,
            entries: Vec::new(),
            list: ListState::new(),
            selected: None,
            dialog: None,
            row_height: Cell::new(FIRST_ROW),
            answer: None,
            token: 0,
            viewport: Cell::new(FIRST_VIEWPORT),
        }
    }

    // ── What the page holds ─────────────────────────────────────────────

    pub fn list_key(&self) -> Key {
        Key::named("hematita-services-list")
    }

    pub fn search_key(&self) -> Key {
        Key::named("hematita-services-search")
    }

    /// The scope toggle keys: the system's, the session's, services only.
    pub fn system_key() -> Key {
        Key::named("hematita-services-system")
    }

    pub fn user_key() -> Key {
        Key::named("hematita-services-user")
    }

    pub fn services_only_key() -> Key {
        Key::named("hematita-services-only")
    }

    pub fn start_key() -> Key {
        Key::named("hematita-services-start")
    }

    pub fn stop_key() -> Key {
        Key::named("hematita-services-stop")
    }

    pub fn restart_key() -> Key {
        Key::named("hematita-services-restart")
    }

    pub fn confirm_key() -> Key {
        pieces::confirm_key(DIALOG)
    }

    pub fn cancel_key() -> Key {
        pieces::cancel_key(DIALOG)
    }

    /// The key of the row of a unit.
    pub fn row_key(scope: Scope, name: &str) -> Key {
        Key::indexed("hematita-services-row", row_id(scope, name))
    }

    /// The names shown, in the list's order.
    pub fn shown(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|entry| entry.unit.name.as_str())
            .collect()
    }

    /// How many units the filters keep, and how many there are.
    pub fn counts(&self) -> (usize, usize) {
        (self.entries.len(), self.units.len())
    }

    pub fn selected(&self) -> Option<(Scope, &str)> {
        self.selected
            .as_ref()
            .map(|(scope, name)| (*scope, name.as_str()))
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn toggles(&self) -> (bool, bool, bool) {
        (self.show_system, self.show_user, self.services_only)
    }

    fn selected_entry(&self) -> Option<&Entry> {
        let (scope, name) = self.selected.as_ref()?;
        self.entries
            .iter()
            .find(|entry| entry.unit.scope == *scope && entry.unit.name == *name)
    }

    /// Whether the selected unit takes the three actions.
    pub fn can_act(&self) -> bool {
        self.selected_entry().is_some_and(|entry| entry.actionable)
    }

    /// The sentence under the bar, and whether it is a failure. A bus that
    /// is not there is the first thing the page says, unless there is an
    /// answer about an action on a bus that is there.
    pub fn note(&self) -> Option<(String, bool)> {
        let answer = self.answer.as_ref().map(|answer| {
            let verb = verb_of(answer.action);
            let text = match answer.outcome {
                None => copy::services::pending(verb, answer.scope == Scope::System),
                Some(Outcome::Done) => copy::services::done(verb),
                Some(Outcome::NoAgent) => copy::services::no_agent(verb),
                Some(Outcome::Denied) => copy::services::denied(verb),
                Some(Outcome::Failed) => copy::services::failed(verb),
                Some(Outcome::Refused) => copy::services::refused(verb),
            };
            let error = matches!(
                answer.outcome,
                Some(Outcome::Failed | Outcome::Denied | Outcome::NoAgent | Outcome::Refused)
            );
            (answer.scope, text, error)
        });
        let bus_up = |scope: Scope| match scope {
            Scope::System => self.system_down.is_none(),
            Scope::User => self.user_down.is_none(),
        };
        if let Some((scope, text, error)) = &answer {
            if bus_up(*scope) {
                return Some((text.clone(), *error));
            }
        }
        if self.system_down.is_some() {
            return Some((copy::services::SYSTEM_BUS_DOWN.to_owned(), true));
        }
        if self.user_down.is_some() {
            return Some((copy::services::USER_BUS_DOWN.to_owned(), true));
        }
        answer.map(|(_, text, error)| (text, error))
    }

    // ── Snapshots, filter ───────────────────────────────────────────────

    /// Takes a snapshot's listing when it carries one; true when the page
    /// changed. Most ticks carry none: the page keeps the last.
    pub fn weave(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        let Some(listing) = &snapshot.services else {
            return false;
        };
        let mut units = Vec::new();
        self.system_down = match &listing.system {
            Section::Available(list) => {
                units.extend(list.iter().cloned());
                None
            }
            Section::Unavailable(reason) => Some(reason.path.clone()),
        };
        self.user_down = match &listing.user {
            Section::Available(list) => {
                units.extend(list.iter().cloned());
                None
            }
            Section::Unavailable(reason) => Some(reason.path.clone()),
        };
        self.units = units;
        self.listing = Some(listing.clone());
        self.reproject();
        true
    }

    /// Filters and sorts again, then puts the cursor back on the selected
    /// unit; a selection no longer listed is let go. The scroll offset stays.
    fn reproject(&mut self) {
        let order = project(
            &self.units,
            &self.applied,
            self.show_system,
            self.show_user,
            self.services_only,
        );
        self.entries = order
            .into_iter()
            .filter_map(|index| self.units.get(index))
            .map(|unit| Entry {
                actionable: is_actionable(UnitKind::of_name(&unit.name)),
                unit: unit.clone(),
            })
            .collect();
        let at = self.selected.as_ref().and_then(|(scope, name)| {
            self.entries
                .iter()
                .position(|entry| entry.unit.scope == *scope && entry.unit.name == *name)
        });
        if at.is_none() {
            self.selected = None;
        }
        self.list.set_cursor(at);
    }

    /// The word in the search field changed: it filters once [`DEBOUNCE`]
    /// passes without another key.
    pub fn typed(&mut self, text: &str, now: Instant) {
        self.search = text.to_owned();
        self.debounce = Some(now + DEBOUNCE);
    }

    fn apply_now(&mut self) -> bool {
        self.debounce = None;
        if self.applied == self.search {
            return false;
        }
        self.applied = self.search.clone();
        self.reproject();
        true
    }

    /// Time passes: a typed word whose wait is over filters.
    pub fn settle(&mut self, now: Instant) -> bool {
        match self.debounce {
            Some(at) if now >= at => self.apply_now(),
            _ => false,
        }
    }

    fn select(&mut self, scope: Scope, name: &str) {
        let same = self
            .selected
            .as_ref()
            .is_some_and(|(held_scope, held)| *held_scope == scope && held == name);
        if !same {
            // Only a selection the person made is a new question.
            self.answer = None;
        }
        self.selected = Some((scope, name.to_owned()));
    }

    fn land(&mut self, at: usize) {
        self.list.set_cursor(Some(at));
        if let Some(entry) = self.entries.get(at) {
            let (scope, name) = (entry.unit.scope, entry.unit.name.clone());
            self.select(scope, &name);
        }
    }

    // ── Actions ─────────────────────────────────────────────────────────

    /// Opens the dialog for `action` on the selected unit. Nothing is sent.
    pub fn ask(&mut self, action: Action) -> bool {
        let Some(entry) = self.selected_entry().filter(|entry| entry.actionable) else {
            return false;
        };
        self.dialog = Some(Dialog {
            name: entry.unit.name.clone(),
            scope: entry.unit.scope,
            action,
        });
        true
    }

    pub fn cancel(&mut self) -> bool {
        self.dialog.take().is_some()
    }

    /// The answer to the dialog: closes it and returns the job, carrying the
    /// newest listing. The engine refuses at the moment of the call a unit
    /// that listing no longer carries.
    pub fn confirm(&mut self) -> Option<Job> {
        let dialog = self.dialog.take()?;
        let Some(listing) = self.listing.clone() else {
            self.answer = Some(Answer {
                token: self.token,
                name: dialog.name,
                scope: dialog.scope,
                action: dialog.action,
                outcome: Some(Outcome::Refused),
            });
            return None;
        };
        self.token += 1;
        self.answer = Some(Answer {
            token: self.token,
            name: dialog.name.clone(),
            scope: dialog.scope,
            action: dialog.action,
            outcome: None,
        });
        Some(Job {
            actions: self.actions.clone(),
            listing,
            token: self.token,
            name: dialog.name,
            scope: dialog.scope,
            action: dialog.action,
        })
    }

    /// A worker's answer: shown only while it answers the newest ask.
    pub fn acted(&mut self, acted: Acted) {
        if !publish::still_current(acted.token, self.token) {
            return;
        }
        self.answer = Some(Answer {
            token: acted.token,
            name: acted.name,
            scope: acted.scope,
            action: acted.action,
            outcome: Some(acted.outcome),
        });
    }

    fn start(&mut self, job: Job) {
        let (token, name, scope, action) = (job.token, job.name.clone(), job.scope, job.action);
        let started = self.workers.spawn(
            move || job.run(),
            |acted| Message::Section(SectionMessage::Services(Msg::Acted(acted))),
        );
        if !matches!(started, Ok(true)) {
            self.acted(Acted {
                token,
                name,
                scope,
                action,
                outcome: Outcome::Failed,
            });
        }
    }

    // ── Events ──────────────────────────────────────────────────────────

    pub fn handle_event(
        &mut self,
        ev: &UiEvent,
        text_of: &dyn Fn(FieldId) -> Option<String>,
    ) -> Handled {
        match *ev {
            UiEvent::FieldChanged(id) if id == FIELD => {
                self.typed(&text_of(id).unwrap_or_default(), Instant::now());
                Handled::Yes
            }
            UiEvent::Activate(key) if key == self.search_key() => {
                self.apply_now();
                Handled::Yes
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(key),
            UiEvent::Scroll(_, _, dy) => {
                self.list.scroll_mut().wheel(dy);
                Handled::Yes
            }
            UiEvent::Key(key, listkey, mods) if key == self.list_key() => {
                if matches!(listkey, ListKey::Left | ListKey::Right) {
                    return Handled::Yes;
                }
                let rows = Rows::Uniform {
                    count: self.entries.len(),
                    height: self.row_height.get(),
                };
                if self.list.key(listkey, mods, rows, self.viewport.get()) == ListOutcome::Moved {
                    if let Some(at) = self.list.cursor() {
                        self.land(at);
                    }
                }
                Handled::Yes
            }
            _ => Handled::No,
        }
    }

    fn pressed(&mut self, key: Key) -> Handled {
        if self.dialog.is_some() {
            if key == Self::confirm_key() {
                if let Some(job) = self.confirm() {
                    self.start(job);
                }
                return Handled::Yes;
            }
            return Handled::of(key == Self::cancel_key() && self.cancel());
        }
        let toggle = |held: &mut bool| {
            *held = !*held;
            true
        };
        let changed = if key == Self::system_key() {
            toggle(&mut self.show_system)
        } else if key == Self::user_key() {
            toggle(&mut self.show_user)
        } else if key == Self::services_only_key() {
            toggle(&mut self.services_only)
        } else if key == Self::start_key() {
            return Handled::of(self.ask(Action::Start));
        } else if key == Self::stop_key() {
            return Handled::of(self.ask(Action::Stop));
        } else if key == Self::restart_key() {
            return Handled::of(self.ask(Action::Restart));
        } else {
            false
        };
        if changed {
            self.reproject();
            return Handled::Yes;
        }
        let at = self
            .entries
            .iter()
            .position(|entry| Self::row_key(entry.unit.scope, &entry.unit.name) == key);
        match at {
            Some(at) => {
                self.land(at);
                Handled::Focus
            }
            None => Handled::No,
        }
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        let key = self.list_key();
        self.list.scroll_mut().follow(key, cx);
        if self.settle(cx.now()) || self.debounce.is_some() {
            cx.redraw();
        }
    }

    // ── Views ───────────────────────────────────────────────────────────

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(theme, cx.size);
        let row_height = marks::two_line_row(theme);
        self.row_height.set(row_height);
        let viewport = (height
            - bar_height(theme)
            - NOTE_HEIGHT
            - 2.0 * theme.spacing.sm
            - 2.0 * theme.metrics.plate_padding
            - HEADER_HEIGHT
            - 1.0)
            .max(0.0);
        self.viewport.set(viewport);
        let part = |n: u64| Key::indexed("hematita-services-page", n);

        let (shown, total) = self.counts();
        let count = view::text(
            part(1),
            &copy::services::unit_count(shown, total),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        );
        let mut spacer = view::row(part(2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let scopes = view::row(part(3)).gap(theme.spacing.sm).children([
            tool_switch(
                Self::system_key(),
                "monitor",
                Label::new(copy::labels::SYSTEM_SERVICES),
                self.show_system,
                true,
                cx,
            ),
            tool_switch(
                Self::user_key(),
                "app-window",
                Label::new(copy::labels::USER_SERVICES),
                self.show_user,
                true,
                cx,
            ),
            tool_switch(
                Self::services_only_key(),
                "view-list",
                Label::new(copy::labels::SERVICES_ONLY),
                self.services_only,
                true,
                cx,
            ),
        ]);
        let can = self.can_act();
        let verbs = view::row(part(4)).gap(theme.spacing.sm).children([
            tool_button(
                Self::start_key(),
                "media-play",
                Label::new(copy::labels::START).off_because(copy::labels::PICK_SERVICE),
                true,
                can,
                cx,
            ),
            tool_button(
                Self::stop_key(),
                "circle-stop",
                Label::new(copy::labels::STOP).off_because(copy::labels::PICK_SERVICE),
                true,
                can,
                cx,
            ),
            tool_button(
                Self::restart_key(),
                "view-refresh",
                Label::new(copy::labels::RESTART).off_because(copy::labels::PICK_SERVICE),
                true,
                can,
                cx,
            ),
        ]);
        let mut bar = view::row(part(5))
            .height(bar_height(theme))
            .gap(theme.spacing.sm)
            .children([count, spacer, scopes, verbs]);
        bar.style.align_items = AlignItems::CENTER;

        let note = self.note_view(width, theme);
        let header = self.header_view(theme);
        let rule = view::col(part(6)).height(1.0).fill(Role::Divider);
        let rows = Rows::Uniform {
            count: self.entries.len(),
            height: row_height,
        };
        let focused = cx.lit(self.list_key()).focused;
        let body = list(
            self.list_key(),
            &self.list,
            rows,
            viewport,
            |at| match self.entries.get(at) {
                Some(entry) => {
                    let cursor = focused && self.list.cursor() == Some(at);
                    let row = self.unit_row(entry, width, cursor, theme);
                    marks::menu_area(marks::menu_key(row.key), row)
                }
                None => {
                    view::row(Key::indexed("hematita-services-row", u64::MAX)).height(row_height)
                }
            },
        );
        let card = view::col(part(7))
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(theme.metrics.plate_padding)
            .children([header, rule, body]);
        view::col(Key::named("hematita-services-page"))
            .size(width, height)
            .gap(theme.spacing.sm)
            .children([bar, note, card])
    }

    fn note_view(&self, width: f32, theme: &celestina_paint::Theme) -> View {
        let (text, error) = self.note().unwrap_or_default();
        let role = if error { Role::Danger } else { Role::TextLo };
        let style = text_style(theme.type_scale.caption, Weight::Regular, false, role);
        let mut line = view::row(Key::indexed("hematita-services-page", 8)).height(NOTE_HEIGHT);
        line.style.align_items = AlignItems::CENTER;
        if !text.is_empty() {
            let words = view::text(Key::indexed("hematita-services-page", 9), &text, style);
            line = line.child(words.elide().max_width(width).min_width(0.0));
        }
        line
    }

    fn header_view(&self, theme: &celestina_paint::Theme) -> View {
        let style = text_style(
            theme.type_scale.caption,
            Weight::Semibold,
            false,
            Role::TextFaint,
        );
        let mut row = view::row(Key::indexed("hematita-services-page", 10))
            .height(HEADER_HEIGHT)
            .children([
                view::text(
                    Key::indexed("hematita-services-page", 11),
                    copy::services::UNIT,
                    style,
                ),
                view::row(Key::indexed("hematita-services-page", 12)).grow(),
                view::text(
                    Key::indexed("hematita-services-page", 13),
                    copy::services::SCOPE,
                    style,
                ),
            ]);
        row.style.align_items = AlignItems::CENTER;
        row.style.padding.left = LengthPercentage::length(theme.spacing.md);
        row.style.padding.right = LengthPercentage::length(theme.spacing.md);
        row
    }

    fn unit_row(
        &self,
        entry: &Entry,
        width: f32,
        cursor: bool,
        theme: &celestina_paint::Theme,
    ) -> View {
        let unit = &entry.unit;
        let id = row_id(unit.scope, &unit.name);
        let part = |n: u64| Key::indexed("hematita-services-cell", id * 8 + n);
        let dot_role = match unit.active.as_str() {
            "active" => Role::Success,
            "failed" => Role::Danger,
            "activating" | "deactivating" | "reloading" => Role::Warning,
            _ => Role::TextFaint,
        };
        let dot = view::col(part(0))
            .size(
                control::STATUS_INDICATOR_SIZE,
                control::STATUS_INDICATOR_SIZE,
            )
            .radius(control::STATUS_INDICATOR_SIZE / 2.0)
            .fill(dot_role);
        // systemd's description leads when it says something the name does
        // not; the name is then the second line, and otherwise the only one.
        let leads = !unit.description.is_empty() && unit.description != unit.name;
        let (primary, secondary) = if leads {
            (unit.description.as_str(), Some(unit.name.as_str()))
        } else {
            (unit.name.as_str(), None)
        };
        let scope_word = match unit.scope {
            Scope::System => copy::services::SYSTEM,
            Scope::User => copy::services::USER,
        };
        let chip_style = text_style(
            theme.type_scale.caption,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let first = text_style(
            theme.type_scale.row_title,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let second = text_style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let mut labels = view::col(part(1)).grow().min_width(0.0).clip();
        labels.style.justify_content = JustifyContent::CENTER;
        labels = labels.child(view::text(part(2), primary, first).elide());
        if let Some(name) = secondary {
            labels = labels.child(view::text(part(3), name, second).elide());
        }
        let mut chip = view::row(part(5))
            .radius(radius::PILL)
            .fill(Role::BadgeAccentFill)
            .child(view::text(part(6), scope_word, chip_style))
            .shrink(0.0);
        chip.style.align_items = AlignItems::CENTER;
        chip.style.padding.left = LengthPercentage::length(theme.spacing.sm);
        chip.style.padding.right = LengthPercentage::length(theme.spacing.sm);
        let mut node = view::row(Key::indexed("hematita-services-row", id))
            .width(width - 2.0 * theme.metrics.plate_padding)
            .height(marks::two_line_row(theme))
            .radius(theme.radius_md)
            .plate(Plate::Row)
            .gap(theme.spacing.md)
            .interactive()
            .clip()
            .children([dot, labels, chip]);
        node.style.align_items = AlignItems::CENTER;
        node.style.padding.left = LengthPercentage::length(theme.spacing.md);
        node.style.padding.right = LengthPercentage::length(theme.spacing.md);
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|(scope, name)| *scope == unit.scope && *name == unit.name);
        if selected {
            node = marks::selected(node, theme);
        } else if cursor {
            node = node.fill(Role::SurfaceHover);
        }
        node
    }

    /// The confirm dialog's content.
    pub fn dialog_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        let dialog = self.dialog.as_ref()?;
        let verb = verb_of(dialog.action);
        let title = copy::services::question(verb, &dialog.name);
        let body = match dialog.scope {
            Scope::System => copy::services::SYSTEM_UNIT,
            Scope::User => copy::services::USER_UNIT,
        };
        if dialog.action == Action::Stop {
            let spec = Confirm {
                title: &title,
                body: Some(body),
                verb,
                busy: false,
            };
            return Some(pieces::confirm(DIALOG, spec, cx));
        }
        let buttons = Buttons {
            apart: None,
            end: vec![
                button(
                    Self::cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ),
                button(Self::confirm_key(), verb, ButtonKind::Main, true, cx),
            ],
        };
        let words = text_style(
            cx.theme.type_scale.body,
            Weight::Regular,
            false,
            Role::TextHi,
        );
        let body = view::text(Key::named("hematita-services-scope"), body, words).wrap();
        Some(pieces::dialog(DIALOG, &title, body, buttons, cx))
    }

    // ── Context menu ────────────────────────────────────────────────────

    /// A right press on the area keyed `area`: the cursor goes to its unit and
    /// its actions come back. None for a unit that takes none.
    pub fn context(&mut self, area: Key) -> Option<Vec<MenuItem>> {
        if self.dialog.is_some() {
            return None;
        }
        let at = self.entries.iter().position(|entry| {
            marks::menu_key(Self::row_key(entry.unit.scope, &entry.unit.name)) == area
        })?;
        self.land(at);
        let item = |label: &str| MenuItem {
            label: label.to_owned(),
            ..MenuItem::default()
        };
        self.can_act().then(|| {
            vec![
                item(copy::labels::START),
                item(copy::labels::STOP),
                item(copy::labels::RESTART),
            ]
        })
    }

    /// The item `index` of that menu: it asks, as the bar's buttons do.
    pub fn pick(&mut self, index: usize) -> bool {
        let action = [Action::Start, Action::Stop, Action::Restart].get(index);
        action.is_some_and(|&action| self.ask(action))
    }
}

fn verb_of(action: Action) -> &'static str {
    match action {
        Action::Start => copy::services::START,
        Action::Stop => copy::services::STOP,
        Action::Restart => copy::services::RESTART,
    }
}

fn row_id(scope: Scope, name: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    scope.as_str().hash(&mut hasher);
    name.hash(&mut hasher);
    hasher.finish() % 1_000_000_000_000
}

impl SectionView for Services {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        Services::view(self, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool {
        if let Some(area) = marks::right_press(&ev) {
            let Some(items) = self.context(area) else {
                return false;
            };
            cx.focus(self.list_key());
            cx.open_menu_at_pointer(area, items);
            return true;
        }
        let handled = self.handle_event(&ev, &|id| cx.field_text(id).map(str::to_owned));
        if handled == Handled::Focus {
            cx.focus(self.list_key());
        }
        handled != Handled::No
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        if let SectionMessage::Services(Msg::Acted(acted)) = msg {
            self.acted(acted);
        }
    }

    fn snapshot(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        self.weave(snapshot)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        Services::tick(self, cx);
    }

    fn search(&self, cx: &ViewCx<'_>) -> Option<View> {
        Some(text_field(
            self.search_key(),
            FIELD,
            copy::services::SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        ))
    }

    fn search_field_key(&self) -> Option<Key> {
        Some(self.search_key())
    }

    fn clear_search(&mut self) -> Option<FieldId> {
        self.typed("", Instant::now());
        self.apply_now();
        Some(FIELD)
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, _cx: &mut AppCx<'_>) -> bool {
        self.pick(index)
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog_view(cx)
    }

    fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        self.cancel()
    }
}
