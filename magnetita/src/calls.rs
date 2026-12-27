//! Llamadas: the phone's call history, the field that dials a name or a
//! number, and the card while the phone dials. The audio stays on the phone.

use std::time::Duration;

use celestina_app::{
    controls::{
        button, card, icon_button, ringing_phone, section_label, text_field, ButtonKind, Label,
    },
    ImageCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{state, State};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, FieldId, Key};
use magnetita_client::{
    devices::{CallKind, CallLogEntry, LogEntry},
    messages::{format_number, ContactIndex},
};
use taffy::{AlignItems, Dimension, JustifyContent, LengthPercentageAuto};

use crate::{
    app::{Message as AppMessage, Workers},
    contacts::{avatar, Arrival, Contacts, ContactsRead, Face},
    copy,
    inbox::{self, Bucket, Clock},
    look::{inked, menu_item, right_press, style, with_icons, with_menu},
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

/// The dial field.
pub const NUMBER: FieldId = FieldId(0x7301);
/// The dial row: as tall as its field or its button, whichever is taller; the
/// button's height follows the window ladder, so it is read from the theme.
pub fn dial_height(theme: &celestina_paint::Theme) -> f32 {
    theme.metrics.field.max(theme.control.capsule_height)
}
/// Between the lines of one row, and between the rows of a list.
const LINE_GAP: f32 = 2.0;
/// A history row's least height (board `Llamadas`). Token candidate.
const ROW_HEIGHT: f32 = 60.0;
/// The card's one-row layout needs a window this wide, as the call banner's.
const ONE_ROW_MIN: f32 = 640.0;
/// Fewest digits a typed number has.
const MIN_DIGITS: usize = 3;
/// A card the phone never settles goes away after this long.
const CARD_FOR: Duration = Duration::from_secs(45);
/// When the log is read after a dial, to find the phone's refusal.
const REFUSAL_LOOKS: [Duration; 2] = [Duration::from_millis(1500), Duration::from_secs(4)];
/// A refusal logged this long before the dial still counts (clock skew).
const SKEW_MS: i64 = 2000;

/// What a worker of this page answers.
#[derive(Debug)]
pub enum Msg {
    Calls(String, Result<Vec<CallLogEntry>, String>),
    Contacts(ContactsRead),
    PhotoReady,
    /// The connection log, read to find a refused dial.
    Log(Result<Vec<LogEntry>, String>),
    /// The daemon took the dial numbered `.0`, or refused it.
    Dialed(u64, Result<(), String>),
    HungUp(Result<(), String>),
    Acted(Result<(), String>),
    /// Time to look for the refusal of dial `.0`.
    Look(u64),
    /// The card of dial `.0` has lasted long enough.
    CardExpired(u64),
}

fn wrap(msg: Msg) -> AppMessage {
    AppMessage::Page(PageMessage::Calls(msg))
}

pub mod keys {
    use std::hash::{DefaultHasher, Hash, Hasher};

    use celestina_ui::Key;

    /// The row of history entry `index`, where its menu opens.
    pub fn row_menu(index: usize) -> Key {
        Key::indexed("magnetita-call-menu", index as u64)
    }

    /// A row's call button, keyed by the call it shows: a log that grows
    /// between a frame and the click does not move the key to another row.
    pub fn call(start: u64, number: &str) -> Key {
        let mut hasher = DefaultHasher::new();
        (start, number).hash(&mut hasher);
        Key::indexed("magnetita-call", hasher.finish())
    }
    pub fn field() -> Key {
        Key::named("magnetita-call-field")
    }
    pub fn go() -> Key {
        Key::named("magnetita-call-go")
    }
    pub fn hang_up() -> Key {
        Key::named("magnetita-call-hang-up")
    }
    pub fn card() -> Key {
        Key::named("magnetita-call-card")
    }
}

/// A call row as it shows, worked out once per log or index.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CallRow {
    title: String,
    /// The number is no contact and the log has no name for it.
    unknown: bool,
    /// The number, when it belongs to a contact (the photo's lookup).
    contact_address: Option<String>,
    haystack: String,
    digits: String,
}

impl CallRow {
    fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let digits: String = query.chars().filter(char::is_ascii_digit).collect();
        self.haystack.contains(&query)
            || (digits.len() >= MIN_DIGITS && self.digits.contains(&digits))
    }
}

fn describe(entry: &CallLogEntry, contacts: &ContactIndex) -> CallRow {
    let contact = contacts.lookup(&entry.number);
    let name = entry.name.trim();
    let shown = if entry.number.trim().is_empty() {
        copy::messages::UNKNOWN.to_owned()
    } else {
        format_number(entry.number.trim())
    };
    let title = match (contact, name.is_empty()) {
        (Some(contact), _) => contact.name.clone(),
        (None, false) => name.to_owned(),
        (None, true) => shown.clone(),
    };
    CallRow {
        unknown: contact.is_none() && name.is_empty(),
        contact_address: contact.map(|_| entry.number.clone()),
        haystack: format!("{} {}", title.to_lowercase(), entry.number.to_lowercase()),
        digits: entry.number.chars().filter(char::is_ascii_digit).collect(),
        title,
    }
}

/// A call the phone is placing.
struct Dialing {
    id: u64,
    number: String,
    who: String,
    at_ms: i64,
    /// The newest log entry when the dial started: a newer one ends it.
    newest: u64,
}

/// A dial the daemon has not answered.
struct Asking {
    id: u64,
    number: String,
    who: String,
}

pub struct CallsPage {
    workers: Workers,
    device: Option<String>,
    calls: Option<Vec<CallLogEntry>>,
    rows: Vec<CallRow>,
    contacts: Contacts,
    visible: bool,
    down: bool,
    /// What the dial field holds.
    query: String,
    asking: Option<Asking>,
    dialing: Option<Dialing>,
    dials: u64,
    /// Why the last dial did not start.
    error: Option<&'static str>,
    /// Missed calls not yet seen, as the daemon counts them.
    missed: u32,
    clock: Clock,
    /// The open row menu: its anchor and who it calls, held at the right
    /// press since a new log shifts the rows.
    menu: Option<(Key, String, String)>,
}

impl CallsPage {
    pub fn new(workers: Workers) -> CallsPage {
        CallsPage {
            workers,
            device: None,
            calls: None,
            rows: Vec::new(),
            contacts: Contacts::default(),
            visible: false,
            down: false,
            query: String::new(),
            asking: None,
            dialing: None,
            dials: 0,
            error: None,
            missed: 0,
            clock: Clock::system(),
            menu: None,
        }
    }

    /// Whether the card of a call being placed shows.
    pub fn dialing(&self) -> bool {
        self.dialing.is_some()
    }

    /// The line that says why the last dial did not start.
    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    /// What the dial field holds.
    pub fn query(&self) -> &str {
        &self.query
    }

    fn read_calls(&self) {
        let Some(device) = self.device.clone() else {
            return;
        };
        self.workers.spawn(
            move |source| {
                let read = source.calls(&device);
                (device, read)
            },
            |(device, read)| wrap(Msg::Calls(device, read)),
        );
    }

    fn read_contacts(&mut self) {
        self.contacts
            .read(self.device.as_deref(), &self.workers, |read| {
                wrap(Msg::Contacts(read))
            });
    }

    fn read_log(&self) {
        self.workers
            .spawn(|source| source.log(), |read| wrap(Msg::Log(read)));
    }

    fn act(&self, action: Action) {
        self.workers.act(action, |done| wrap(Msg::Acted(done)));
    }

    fn rebuild(&mut self) {
        let calls = self.calls.as_deref().unwrap_or_default();
        self.rows = calls
            .iter()
            .map(|entry| describe(entry, self.contacts.index()))
            .collect();
        self.contacts.want(
            self.rows
                .iter()
                .filter_map(|row| row.contact_address.as_deref()),
            || wrap(Msg::PhotoReady),
            &self.workers,
        );
    }

    fn renew_clock(&mut self) {
        if chrono::Utc::now().timestamp_millis() >= self.clock.day_end_ms() {
            self.clock = Clock::system();
        }
    }

    /// Who the field's text calls: a number as typed, else the first
    /// history row the text names.
    fn target(&self) -> Option<(String, String)> {
        let text = self.query.trim();
        if text.is_empty() {
            return None;
        }
        if dialable(text) {
            let who = self
                .contacts
                .lookup(text)
                .map_or_else(|| format_number(text), |contact| contact.name.clone());
            return Some((text.to_owned(), who));
        }
        let calls = self.calls.as_deref().unwrap_or_default();
        self.rows
            .iter()
            .zip(calls)
            .find(|(row, entry)| row.matches(text) && dial_number(&entry.number).is_some())
            .map(|(row, entry)| (entry.number.clone(), row.title.clone()))
    }

    /// Who the history row whose menu is keyed `anchor` calls, if it can.
    fn dial_target(&self, anchor: Key) -> Option<(String, String)> {
        let calls = self.calls.as_deref()?;
        let at = (0..calls.len()).find(|at| keys::row_menu(*at) == anchor)?;
        self.device.as_ref()?;
        dial_number(&calls[at].number)?;
        Some((calls[at].number.clone(), self.rows[at].title.clone()))
    }

    fn busy(&self) -> bool {
        self.asking.is_some() || self.dialing.is_some()
    }

    fn dial(&mut self, number: String, who: String) -> bool {
        let Some(device) = self.device.clone() else {
            return false;
        };
        let Some(clean) = dial_number(&number) else {
            return false;
        };
        if self.busy() {
            return false;
        }
        self.dials += 1;
        let id = self.dials;
        self.error = None;
        self.asking = Some(Asking {
            id,
            number: number.clone(),
            who,
        });
        self.workers.spawn(
            move |source| {
                (
                    id,
                    source.act(Action::Dial {
                        device,
                        number: clean,
                    }),
                )
            },
            |(id, done)| wrap(Msg::Dialed(id, done)),
        );
        true
    }

    fn history_row(&self, index: usize, entry: &CallLogEntry, cx: &ViewCx<'_>) -> View {
        let at = index as u64;
        let info = &self.rows[index];
        let scale = &cx.theme.type_scale;
        let missed = entry.kind == CallKind::Missed;
        let (kind, glyph, tone) = match entry.kind {
            CallKind::In => (copy::calls::INCOMING, "phone-incoming", Role::Success),
            CallKind::Out => (copy::calls::OUTGOING, "phone-outgoing", Role::AccentLink),
            CallKind::Missed => (copy::calls::MISSED, "phone-missed", Role::Danger),
            CallKind::Rejected => (copy::calls::REJECTED, "phone-missed", Role::TextLo),
        };
        let line = copy::calls::kind_line(kind, entry.duration, info.unknown);
        let when = match inbox::day_bucket(entry.start, self.clock) {
            Bucket::Today | Bucket::Yesterday => inbox::clock_time(entry.start, self.clock),
            _ => inbox::time_label(entry.start, self.clock),
        };
        let photo = info
            .contact_address
            .as_deref()
            .and_then(|address| self.contacts.photo(address));
        let face = match photo {
            Some(handle) => Face::Photo(handle),
            None if info.contact_address.is_some() || !info.unknown => {
                Face::Initials(inbox::initials(&info.title))
            }
            None => Face::Glyph("phone", Role::TextLo),
        };
        let mut sub = view::row(Key::indexed("magnetita-call-kind", at)).gap(cx.theme.spacing.xs);
        sub.style.align_items = AlignItems::CENTER;
        let sub = sub
            .child(view::icon(Key::indexed("magnetita-call-glyph", at), glyph, icon::SM).tint(tone))
            .child(
                view::text(
                    Key::indexed("magnetita-call-line", at),
                    &line,
                    style(scale.caption, Weight::Regular, Role::TextLo),
                )
                .elide()
                .min_width(0.0),
            );
        let words = view::col(Key::indexed("magnetita-call-words", at))
            .gap(LINE_GAP)
            .child(
                view::text(
                    Key::indexed("magnetita-call-name", at),
                    &info.title,
                    style(
                        scale.row_title,
                        Weight::Regular,
                        if missed { Role::Danger } else { Role::TextHi },
                    ),
                )
                .elide(),
            )
            .child(sub)
            .grow()
            .min_width(0.0);
        let mut node = view::row(Key::indexed("magnetita-call-row", at))
            .radius(cx.theme.radius_md)
            .padding_xy(cx.theme.spacing.sm, 0.0)
            .gap(cx.theme.spacing.md)
            .child(avatar(
                Key::indexed("magnetita-call-avatar", at),
                at,
                face,
                cx,
            ))
            .child(words)
            .child(view::text(
                Key::indexed("magnetita-call-time", at),
                &when,
                TextStyle {
                    tabular: true,
                    ..style(scale.caption, Weight::Regular, Role::TextLo)
                },
            ))
            .child(icon_button(
                keys::call(entry.start, &entry.number),
                "phone-outgoing",
                Label::owned(copy::calls::call_to(&info.title)),
                !self.busy() && self.device.is_some() && dial_number(&entry.number).is_some(),
                cx,
            ))
            .label(format!("{}, {line}, {when}", info.title));
        node.style.align_items = AlignItems::CENTER;
        node.style.size.width = Dimension::percent(1.0);
        node.style.min_size.height = LengthPercentageAuto::length(ROW_HEIGHT);
        with_menu(keys::row_menu(index), node)
    }

    fn card_view(&self, dialing: &Dialing, cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let one_row = cx.size.0 >= ONE_ROW_MIN;
        let hang_up = with_icons(
            inked(
                button(
                    keys::hang_up(),
                    copy::calls::HANG_UP,
                    ButtonKind::Normal,
                    true,
                    cx,
                ),
                Role::Danger,
            ),
            Some("x"),
            None,
            Role::Danger,
            cx.theme.spacing.xs,
        );
        let words = view::col(Key::named("magnetita-call-card-words"))
            .child(
                view::text(
                    Key::named("magnetita-call-card-caption"),
                    copy::calls::DIALING,
                    style(scale.caption, Weight::Regular, Role::TextLo),
                )
                .elide(),
            )
            .child(
                view::text(
                    Key::named("magnetita-call-card-name"),
                    &dialing.who,
                    style(scale.row_title, Weight::Semibold, Role::TextHi),
                )
                .elide(),
            )
            .grow()
            .min_width(0.0);
        let mut who = view::row(Key::named("magnetita-call-card-who")).gap(cx.theme.spacing.md);
        who.style.align_items = AlignItems::CENTER;
        who.style.size.width = Dimension::percent(1.0);
        let who = who
            .child(ringing_phone(
                Key::named("magnetita-call-card-phone"),
                24.0,
                Role::AccentLink,
                true,
                cx,
            ))
            .child(words);
        let mut card = view::col(keys::card())
            .fill(Role::AccentSoft)
            .radius(cx.theme.radius_lg)
            .padding(cx.theme.spacing.md)
            .gap(cx.theme.spacing.sm);
        card.style.size.width = Dimension::percent(1.0);
        if one_row {
            let mut row = view::row(Key::named("magnetita-call-card-row")).gap(cx.theme.spacing.md);
            row.style.align_items = AlignItems::CENTER;
            row.style.size.width = Dimension::percent(1.0);
            card.child(row.child(who.grow()).child(hang_up))
        } else {
            let mut actions = view::row(Key::named("magnetita-call-card-actions"));
            actions.style.justify_content = JustifyContent::FLEX_END;
            actions.style.size.width = Dimension::percent(1.0);
            card.child(who).child(actions.child(hang_up))
        }
    }

    fn dial_row(&self, cx: &ViewCx<'_>) -> View {
        let mut row = view::row(Key::named("magnetita-call-dial"))
            .gap(cx.theme.spacing.sm)
            .height(dial_height(cx.theme));
        row.style.align_items = AlignItems::CENTER;
        row.style.size.width = Dimension::percent(1.0);
        let ready = !self.busy() && self.device.is_some() && self.target().is_some();
        row.child(text_field(keys::field(), NUMBER, copy::calls::FIELD, None, true, cx).grow())
            .child(with_icons(
                button(keys::go(), copy::calls::CALL, ButtonKind::Main, ready, cx),
                Some("phone-call"),
                None,
                Role::AccentInk,
                cx.theme.spacing.xs,
            ))
    }
}

/// `raw` as the daemon takes a number to dial: the separators people type
/// dropped, a leading `+` kept, digits only after it. A hidden number
/// (`-2`) or a code (`*#`) is none.
fn dial_number(raw: &str) -> Option<String> {
    // Android's hidden numbers are `-1`, `-2`: the hyphen would be dropped below.
    let first = raw.trim().trim_start_matches('+').chars().next()?;
    if !(first.is_ascii_digit() || first == '(') {
        return None;
    }
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '(' | ')' | '.'))
        .collect();
    let digits = clean.strip_prefix('+').unwrap_or(&clean);
    (!digits.is_empty() && clean.len() <= 32 && digits.chars().all(|c| c.is_ascii_digit()))
        .then_some(clean)
}

/// Whether `text` is a number to dial as typed: digits, spaces and the
/// signs of a phone number, at least [`MIN_DIGITS`] digits.
fn dialable(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | ' ' | '-' | '(' | ')' | '.'))
        && text.chars().filter(char::is_ascii_digit).count() >= MIN_DIGITS
}

/// What the page says with no calls to list.
fn note(text: &str, cx: &ViewCx<'_>) -> View {
    let spec = State {
        icon: "phone-call",
        busy: false,
        phrase: text,
        explanation: None,
        action: None,
    };
    state("magnetita-calls", spec, cx)
}

impl CallsPage {
    fn list_view(&self, cx: &ViewCx<'_>) -> View {
        let mut page = view::col(Key::named("magnetita-calls")).gap(cx.theme.spacing.sm);
        page.style.size.width = Dimension::percent(1.0);
        if self.device.is_none() {
            return page.child(note(
                if self.down {
                    copy::calls::DOWN
                } else {
                    copy::calls::NO_PHONE
                },
                cx,
            ));
        }
        if let Some(dialing) = &self.dialing {
            page = page.child(self.card_view(dialing, cx));
        }
        if let Some(error) = self.error {
            let mut line = view::text(
                Key::named("magnetita-call-error"),
                error,
                style(
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::Danger,
                ),
            );
            line.style.size.width = Dimension::percent(1.0);
            page = page.child(line);
        }
        let Some(calls) = &self.calls else {
            return if self.down {
                page.child(note(copy::calls::DOWN, cx))
            } else {
                page
            };
        };
        if calls.is_empty() {
            return page.child(note(copy::calls::EMPTY, cx));
        }
        let mut list = view::col(Key::named("magnetita-call-history")).gap(LINE_GAP);
        list.style.size.width = Dimension::percent(1.0);
        let mut last = None;
        let mut shown = 0;
        for (index, entry) in calls.iter().enumerate() {
            if !self.rows[index].matches(&self.query) {
                continue;
            }
            let bucket = inbox::day_bucket(entry.start, self.clock);
            if last != Some(bucket) {
                list = list.child(section_label(
                    Key::indexed("magnetita-call-bucket", index as u64),
                    bucket.title(),
                    cx,
                ));
                last = Some(bucket);
            }
            list = list.child(self.history_row(index, entry, cx));
            shown += 1;
        }
        if shown == 0 {
            list = list.child(note(copy::calls::NO_MATCH, cx));
        }
        // Only a list sits on a plate: a note stands on the glass.
        if shown > 0 {
            page.child(card(Key::named("magnetita-call-plate"), vec![list], cx))
        } else {
            page.child(list)
        }
    }
}

impl Page for CallsPage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        crate::app::single(cx.theme, self.list_view(cx), cx.size.0)
    }

    /// The dial field is also what narrows the history.
    fn find(&mut self, cx: &mut dyn Cx) -> bool {
        if self.device.is_none() {
            return false;
        }
        cx.focus(keys::field());
        true
    }

    fn menu_picked(&mut self, anchor: Key, _index: usize, _cx: &mut dyn Cx) -> bool {
        match self.menu.take() {
            Some((at, number, who)) if at == anchor => self.dial(number, who),
            _ => false,
        }
    }

    fn header(&self, cx: &ViewCx<'_>) -> Option<(View, f32)> {
        self.device
            .is_some()
            .then(|| (self.dial_row(cx), dial_height(cx.theme)))
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.contacts.images(cx);
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        if let Some(anchor) = right_press(ev) {
            let Some((number, who)) = self.dial_target(anchor) else {
                return false;
            };
            let item = menu_item(&copy::calls::call_to(&who), !self.busy());
            self.menu = Some((anchor, number, who));
            cx.open_menu_at_pointer(anchor, vec![item]);
            return true;
        }
        match ev {
            UiEvent::FieldChanged(id) if *id == NUMBER => {
                self.query = cx.field_text(NUMBER).unwrap_or_default();
                self.error = None;
                true
            }
            UiEvent::Activate(key) if *key == keys::field() => self
                .target()
                .is_some_and(|(number, who)| self.dial(number, who)),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == keys::go() {
                    return self
                        .target()
                        .is_some_and(|(number, who)| self.dial(number, who));
                }
                if *key == keys::hang_up() {
                    let Some(device) = self.device.clone() else {
                        return false;
                    };
                    self.workers
                        .act(Action::Call(device, "HangUp".to_owned()), |done| {
                            wrap(Msg::HungUp(done))
                        });
                    return false;
                }
                let calls = self.calls.as_deref().unwrap_or_default();
                let picked = calls
                    .iter()
                    .position(|entry| keys::call(entry.start, &entry.number) == *key)
                    .map(|index| (calls[index].number.clone(), self.rows[index].title.clone()));
                picked.is_some_and(|(number, who)| self.dial(number, who))
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: PageMessage, cx: &mut dyn Cx) -> bool {
        let PageMessage::Calls(msg) = msg else {
            return false;
        };
        self.renew_clock();
        match msg {
            Msg::Calls(device, read) => {
                if self.device.as_deref() != Some(device.as_str()) {
                    return false;
                }
                match read {
                    Ok(list) => {
                        self.clock = Clock::system();
                        let newest = list.first().map_or(0, |entry| entry.start);
                        self.calls = Some(list);
                        self.rebuild();
                        self.down = false;
                        // A call the log now holds is over, or at least begun.
                        if self.dialing.as_ref().is_some_and(|d| newest > d.newest) {
                            self.dialing = None;
                        }
                        // Missed calls that landed while the page is open were seen.
                        if self.visible && self.calls.iter().flatten().any(|c| c.unseen) {
                            if let Some(device) = self.device.clone() {
                                self.act(Action::MarkCallsSeen(device));
                            }
                        }
                    }
                    Err(error) => {
                        eprintln!("magnetita: calls unavailable: {error}");
                        self.down = self.calls.is_none();
                    }
                }
                true
            }
            Msg::Contacts(read) => match self.contacts.arrived(read, self.device.as_deref()) {
                Arrival::Changed => {
                    self.rebuild();
                    true
                }
                Arrival::Stale => {
                    self.read_contacts();
                    false
                }
                Arrival::Unchanged => false,
            },
            Msg::PhotoReady => true,
            Msg::Log(read) => {
                let Ok(entries) = read else {
                    return false;
                };
                let Some(dialing) = &self.dialing else {
                    return false;
                };
                let refused = entries.iter().rev().find_map(|entry| {
                    let word = entry.message.strip_prefix(copy::calls::DIAL_LOG_PREFIX)?;
                    (entry.failure && entry.time_ms >= dialing.at_ms - SKEW_MS)
                        .then(|| word.trim().to_owned())
                });
                let Some(word) = refused else {
                    return false;
                };
                // The number goes back into the field, so a retry is one press.
                let number = dialing.number.clone();
                self.dialing = None;
                self.error = Some(copy::calls::dial_failed(&word));
                cx.set_field_text(NUMBER, &number);
                self.query = number;
                true
            }
            Msg::Dialed(id, done) => {
                let Some(asking) = self.asking.take().filter(|asking| asking.id == id) else {
                    return false;
                };
                match done {
                    Ok(()) => {
                        let newest = self
                            .calls
                            .as_deref()
                            .and_then(<[CallLogEntry]>::first)
                            .map_or(0, |entry| entry.start);
                        self.dialing = Some(Dialing {
                            id,
                            number: asking.number,
                            who: asking.who,
                            at_ms: chrono::Utc::now().timestamp_millis(),
                            newest,
                        });
                        cx.set_field_text(NUMBER, "");
                        self.query.clear();
                        for after in REFUSAL_LOOKS {
                            self.workers.after(after, move || wrap(Msg::Look(id)));
                        }
                        self.workers
                            .after(CARD_FOR, move || wrap(Msg::CardExpired(id)));
                    }
                    Err(error) => {
                        eprintln!("magnetita: the call was refused: {error}");
                        self.error = Some(copy::calls::dial_failed(&error));
                    }
                }
                true
            }
            Msg::HungUp(done) => match done {
                Ok(()) => self.dialing.take().is_some(),
                Err(error) => {
                    eprintln!("magnetita: the daemon refused to hang up: {error}");
                    false
                }
            },
            Msg::Look(id) => {
                if self.dialing.as_ref().is_some_and(|d| d.id == id) {
                    self.read_log();
                    self.read_calls();
                }
                false
            }
            Msg::CardExpired(id) => {
                if self.dialing.as_ref().is_some_and(|d| d.id == id) {
                    self.dialing = None;
                    return true;
                }
                false
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita: the daemon refused: {error}");
                }
                self.read_calls();
                false
            }
        }
    }

    fn link(&mut self, link: &Link, cx: &mut dyn Cx) -> bool {
        let chosen = match link {
            Link::Up(devices) => devices
                .iter()
                .find(|device| device.connected)
                .or(devices.first()),
            _ => None,
        };
        let device = chosen.map(|device| device.id.clone());
        let missed = chosen.map_or(0, |device| device.missed_calls);
        let down = matches!(link, Link::Down(_));
        let unchanged = device == self.device && down == self.down && missed == self.missed;
        if unchanged {
            return false;
        }
        self.down = down;
        self.missed = missed;
        if device == self.device {
            return true;
        }
        self.device = device;
        self.calls = None;
        self.rows.clear();
        self.asking = None;
        self.dialing = None;
        self.error = None;
        self.query.clear();
        cx.set_field_text(NUMBER, "");
        self.contacts.replace(ContactIndex::default());
        self.read_calls();
        if self.visible {
            self.read_contacts();
        }
        true
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.renew_clock();
        self.read_calls();
        if self.visible {
            self.read_contacts();
            if self.dialing.is_some() {
                self.read_log();
            }
        }
    }

    /// Opening the page asks the phone for a fresh log, says the missed
    /// calls were seen, and reads.
    fn shown(&mut self, _cx: &mut dyn Cx) {
        self.clock = Clock::system();
        self.visible = true;
        if let Some(device) = self.device.clone() {
            self.act(Action::CallsRefresh(device.clone()));
            self.act(Action::MarkCallsSeen(device));
        }
        self.read_calls();
        self.read_contacts();
    }

    fn hidden(&mut self) {
        self.visible = false;
    }

    fn badge(&self) -> u32 {
        self.missed
    }
}
