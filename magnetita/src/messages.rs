//! Mensajes: the phone's conversations and one thread with its composer.

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        button, icon_button, row, section_label, segment_key, segmented, text_field, ButtonKind,
        Label,
    },
    ImageCx, UiEvent, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{control, spacing};
use celestina_ui::{view, FieldId, Key};
use magnetita_client::{
    devices::{Conversation, Message},
    messages::{ContactIndex, MessageGroup},
};
use taffy::{AlignItems, Dimension, JustifyContent, LengthPercentageAuto};

use crate::{
    app::{Message as AppMessage, Workers},
    contacts::{avatar, Arrival, Contacts, ContactsRead, Face, AVATAR},
    copy,
    inbox::{self, Clock, Entry, Row, Tab},
    look::{ellipsize, style, with_icons},
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

/// The composer's field.
pub const COMPOSER: FieldId = FieldId(0x7201);
/// The search field.
pub const SEARCH: FieldId = FieldId(0x7202);
/// A conversation row's least height (board `Mensajes-2`). Token candidate.
const ROW_HEIGHT: f32 = 64.0;
/// The room a row's time takes at its right. Token candidate.
const TIME_ROOM: f32 = 52.0;
/// A bubble's widest share of the thread. Token candidate.
const BUBBLE_SHARE: f32 = 0.78;
/// A bubble's corner radius. Token candidate.
const BUBBLE_RADIUS: f32 = 12.0;
/// The unread pill's height and least width. Token candidate.
const PILL: f32 = 18.0;

/// What a worker of this page answers.
#[derive(Debug)]
pub enum Msg {
    Conversations(String, Result<Vec<Conversation>, String>),
    /// The phone's contacts, parsed off the loop.
    Contacts(ContactsRead),
    /// A contact's photo was decoded: the next frame uploads it.
    PhotoReady,
    Thread(u64, Result<Vec<Message>, String>),
    /// An ask finished: read what it changed.
    Acted(Result<(), String>),
    /// The reply with this body to this thread was sent, or not.
    Sent(u64, String, Result<(), String>),
}

fn wrap(msg: Msg) -> AppMessage {
    AppMessage::Page(PageMessage::Messages(msg))
}

pub mod keys {
    use celestina_ui::Key;

    pub fn row(index: usize) -> Key {
        Key::indexed("magnetita-conversation", index as u64)
    }
    pub fn back() -> Key {
        Key::named("magnetita-thread-back")
    }
    pub fn tabs() -> Key {
        Key::named("magnetita-messages-tabs")
    }
    pub fn search() -> Key {
        Key::named("magnetita-messages-search")
    }
    pub fn search_field() -> Key {
        Key::named("magnetita-messages-search-field")
    }
    pub fn copy(index: usize) -> Key {
        Key::indexed("magnetita-conversation-copy", index as u64)
    }
    pub fn composer() -> Key {
        Key::named("magnetita-composer")
    }
    pub fn send() -> Key {
        Key::named("magnetita-composer-send")
    }
}

struct Open {
    thread: u64,
    label: String,
    messages: Vec<Message>,
}

pub struct MessagesPage {
    workers: Workers,
    /// The device whose messages show: the first the daemon lists.
    device: Option<String>,
    /// The phone's conversations; none before the first read.
    conversations: Option<Vec<Conversation>>,
    /// The phone's contacts and their photos.
    contacts: Contacts,
    /// One described row per conversation.
    rows: Vec<Row>,
    /// The page is in front: the photos are decoded only then.
    visible: bool,
    /// The search field is open, and what it holds.
    searching: bool,
    query: String,
    /// Nothing can be shown: the daemon is down, or the first read failed.
    down: bool,
    open: Option<Open>,
    /// What the composer holds, as the last edit left it.
    draft: String,
    /// The tab shown; kept while the window lives, not saved.
    tab: Tab,
    /// The open thread grew: the window scrolls to its end.
    pinned: bool,
    /// The thread closed: the window scrolls back to the top.
    top: bool,
    /// "Now" and the zone the rows' days and times are read against;
    /// refreshed with every list.
    clock: Clock,
}

impl MessagesPage {
    pub fn new(workers: Workers) -> MessagesPage {
        MessagesPage {
            workers,
            device: None,
            conversations: None,
            contacts: Contacts::default(),
            rows: Vec::new(),
            visible: false,
            searching: false,
            query: String::new(),
            down: false,
            open: None,
            draft: String::new(),
            tab: Tab::default(),
            pinned: false,
            top: false,
            clock: Clock::system(),
        }
    }

    /// The unread messages of contacts: what the side list counts.
    pub fn unread(&self) -> u32 {
        self.unread_in(Tab::Contacts)
    }

    /// The unread messages of one tab.
    pub fn unread_in(&self, tab: Tab) -> u32 {
        inbox::unread_in(
            self.conversations.as_deref().unwrap_or_default(),
            &self.rows,
            tab,
        )
    }

    /// The row of conversation `index`, as the list shows it.
    pub fn row_of(&self, index: usize) -> Option<&Row> {
        self.rows.get(index)
    }

    /// Whether the search field is open.
    pub fn searching(&self) -> bool {
        self.searching
    }

    /// The list's own key per tab and per whether a search narrows it: a
    /// new key swaps the whole list like a page, while typing in the search
    /// keeps it.
    fn list_key(&self) -> Key {
        let tab = match self.tab {
            Tab::Contacts => 0,
            Tab::Codes => 1,
            Tab::Other => 2,
        };
        let narrowed = u64::from(!self.query.trim().is_empty());
        Key::indexed("magnetita-conversations", tab * 2 + narrowed)
    }

    /// Describes every conversation against the contacts and asks for the
    /// photos the rows will show.
    fn rebuild(&mut self) {
        let conversations = self.conversations.as_deref().unwrap_or_default();
        self.rows = conversations
            .iter()
            .map(|c| inbox::describe(c, self.contacts.index()))
            .collect();
        if self.visible {
            self.want_photos();
        }
    }

    fn want_photos(&mut self) {
        self.contacts.want(
            self.rows
                .iter()
                .filter_map(|row| row.contact_address.as_deref()),
            || wrap(Msg::PhotoReady),
            &self.workers,
        );
    }

    fn read_contacts(&mut self) {
        self.contacts
            .read(self.device.as_deref(), &self.workers, |read| {
                wrap(Msg::Contacts(read))
            });
    }

    fn close_search(&mut self, cx: &mut dyn Cx) -> bool {
        let was = std::mem::take(&mut self.searching);
        self.query.clear();
        cx.set_field_text(SEARCH, "");
        was
    }

    /// The tab shown.
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// The thread open, if any.
    pub fn open_thread(&self) -> Option<u64> {
        self.open.as_ref().map(|open| open.thread)
    }

    fn read_conversations(&self) {
        let Some(device) = self.device.clone() else {
            return;
        };
        self.workers.spawn(
            move |source| {
                let read = source.conversations(&device);
                (device, read)
            },
            |(device, read)| wrap(Msg::Conversations(device, read)),
        );
    }

    fn read_thread(&self) {
        let (Some(device), Some(open)) = (self.device.clone(), &self.open) else {
            return;
        };
        let thread = open.thread;
        self.workers.spawn(
            move |source| (thread, source.thread(&device, thread)),
            |(thread, read)| wrap(Msg::Thread(thread, read)),
        );
    }

    fn act(&self, action: Action) {
        self.workers.act(action, |done| wrap(Msg::Acted(done)));
    }

    fn open_row(&mut self, index: usize, cx: &mut dyn Cx) -> bool {
        let Some(conversation) = self.conversations.as_ref().and_then(|list| list.get(index))
        else {
            return false;
        };
        let label = self
            .rows
            .get(index)
            .map_or_else(|| conversation.label.clone(), |row| row.title.clone());
        self.open = Some(Open {
            thread: conversation.thread,
            label,
            messages: Vec::new(),
        });
        self.draft.clear();
        cx.set_field_text(COMPOSER, "");
        cx.focus(keys::composer());
        self.read_thread();
        true
    }

    /// A new day makes "today" and "yesterday" move: renew the clock then.
    fn renew_clock(&mut self) {
        let now = chrono::Utc::now().timestamp_millis();
        if now >= self.clock.day_end_ms() {
            self.clock = Clock::system();
        }
    }

    fn close(&mut self, cx: &mut dyn Cx) -> bool {
        self.draft.clear();
        cx.set_field_text(COMPOSER, "");
        self.pinned = false;
        let was_open = self.open.take().is_some();
        self.top |= was_open;
        was_open
    }

    fn send(&mut self, cx: &mut dyn Cx) -> bool {
        let body = self.draft.trim().to_owned();
        let (Some(device), Some(open)) = (self.device.clone(), &self.open) else {
            return false;
        };
        if body.is_empty() {
            return false;
        }
        let thread = open.thread;
        self.draft.clear();
        cx.set_field_text(COMPOSER, "");
        let action = Action::SmsSend {
            device,
            thread,
            body: body.clone(),
        };
        self.workers.spawn(
            move |source| (thread, body, source.act(action)),
            |(thread, body, done)| wrap(Msg::Sent(thread, body, done)),
        );
        true
    }

    fn row_view(
        &self,
        index: usize,
        conversation: &Conversation,
        row_info: &Row,
        cx: &ViewCx<'_>,
    ) -> View {
        let at = index as u64;
        let scale = &cx.theme.type_scale;
        let unread = conversation.unread > 0;
        let (time_weight, time_role) = if unread {
            (Weight::Semibold, Role::AccentLink)
        } else {
            (Weight::Regular, Role::TextLo)
        };
        // A view has no text measure: what each line may take is worked out
        // from the column and cut with an ellipsis.
        let words_room =
            crate::app::list_width(cx.size.0) - 2.0 * spacing::SM - AVATAR - spacing::MD;
        let tag_room = if row_info.tag.is_empty() {
            0.0
        } else {
            ellipsize(&row_info.tag, words_room / 3.0, scale.caption)
                .chars()
                .count() as f32
                * (scale.caption * 0.6).max(7.0)
                + spacing::SM
        };
        let number_room = if row_info.number.is_empty() || row_info.code.is_none() {
            0.0
        } else {
            row_info.number.chars().count() as f32 * (scale.caption * 0.6).max(7.0) + spacing::SM
        };
        let title_room =
            (words_room - TIME_ROOM - tag_room - number_room - 2.0 * spacing::SM).max(0.0);
        let mut head = view::row(Key::indexed("magnetita-conversation-head", at)).gap(spacing::SM);
        head.style.align_items = AlignItems::CENTER;
        head.style.size.width = Dimension::percent(1.0);
        head = head.child(view::text(
            Key::indexed("magnetita-conversation-name", at),
            &ellipsize(&row_info.title, title_room, scale.row_title),
            style(
                scale.row_title,
                if unread {
                    Weight::Semibold
                } else {
                    Weight::Regular
                },
                Role::TextHi,
            ),
        ));
        if number_room > 0.0 {
            head = head.child(view::text(
                Key::indexed("magnetita-conversation-number", at),
                &row_info.number,
                style(scale.caption, Weight::Regular, Role::TextLo),
            ));
        }
        if !row_info.tag.is_empty() {
            head = head.child(view::text(
                Key::indexed("magnetita-conversation-tag", at),
                &ellipsize(&row_info.tag, words_room / 3.0, scale.caption),
                style(scale.caption, Weight::Regular, Role::TextLo),
            ));
        }
        let head = head
            .child(view::col(Key::indexed("magnetita-conversation-gap", at)).grow())
            .child(view::text(
                Key::indexed("magnetita-conversation-time", at),
                &inbox::time_label(conversation.timestamp, self.clock),
                TextStyle {
                    tabular: true,
                    ..style(scale.caption, time_weight, time_role)
                },
            ));
        let pill_room = if unread { PILL + spacing::SM } else { 0.0 };
        let mut foot = view::row(Key::indexed("magnetita-conversation-foot", at)).gap(spacing::SM);
        foot.style.align_items = AlignItems::CENTER;
        foot.style.size.width = Dimension::percent(1.0);
        let mut foot = foot.child(
            view::text(
                Key::indexed("magnetita-conversation-snippet", at),
                &ellipsize(&conversation.snippet, words_room - pill_room, scale.caption),
                style(scale.caption, Weight::Regular, Role::TextLo),
            )
            .grow(),
        );
        if unread {
            foot = foot.child(pill(at, conversation.unread, cx));
        }
        let mut words = view::col(Key::indexed("magnetita-conversation-words", at))
            .gap(2.0)
            .child(head);
        if let Some(code) = &row_info.code {
            words = words.child(code_line(at, index, code, cx));
        }
        let words = words.child(foot).grow();
        let mut node = row(
            keys::row(index),
            vec![self.avatar_of(at, row_info, cx), words],
            RowState::Control,
            cx,
        )
        .label(copy_row_label(conversation, row_info));
        node.style.min_size.height = LengthPercentageAuto::length(ROW_HEIGHT);
        node.style.size.width = Dimension::percent(1.0);
        node
    }

    /// The contact's photo, else initials; a shield for a code, a hash for
    /// a stranger's number.
    fn avatar_of(&self, at: u64, info: &Row, cx: &ViewCx<'_>) -> View {
        let key = Key::indexed("magnetita-conversation-avatar", at);
        let photo = info
            .contact_address
            .as_deref()
            .and_then(|address| self.contacts.photo(address));
        let face = match (info.group, photo) {
            (_, Some(handle)) => Face::Photo(handle),
            (MessageGroup::Contact, None) => Face::Initials(inbox::initials(&info.title)),
            (MessageGroup::Code, None) => Face::Glyph("shield", Role::Success),
            (MessageGroup::Other, None) => Face::Glyph("hash", Role::TextLo),
        };
        avatar(key, at, face, cx)
    }

    fn thread_view(&self, open: &Open, cx: &ViewCx<'_>) -> View {
        let bubble_width = crate::app::list_width(cx.size.0) * BUBBLE_SHARE - 2.0 * spacing::MD;
        let mut thread = view::col(Key::named("magnetita-thread")).gap(spacing::XS);
        thread.style.size.width = Dimension::percent(1.0);
        let mut previous: Option<&Message> = None;
        for (index, message) in open.messages.iter().enumerate() {
            thread = thread.child(bubble(index as u64, message, previous, bubble_width, cx));
            previous = Some(message);
        }
        let enabled = !self.draft.trim().is_empty();
        let mut composer = view::row(Key::named("magnetita-composer-row")).gap(spacing::SM);
        composer.style.align_items = AlignItems::CENTER;
        composer.style.size.width = Dimension::percent(1.0);
        let composer = composer
            .child(
                text_field(
                    keys::composer(),
                    COMPOSER,
                    copy::messages::PLACEHOLDER,
                    None,
                    true,
                    cx,
                )
                .grow(),
            )
            .child(icon_button(
                keys::send(),
                "corner-down-left",
                Label::new(copy::messages::SEND),
                enabled,
                cx,
            ));
        let mut page = view::col(Key::named("magnetita-thread-page")).gap(spacing::SM);
        page.style.size.width = Dimension::percent(1.0);
        page.child(thread).child(composer)
    }

    fn thread_head(&self, open: &Open, cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let mut header = view::row(Key::named("magnetita-thread-head"))
            .gap(spacing::SM)
            .height(control::ICON_BUTTON_SIZE);
        header.style.align_items = AlignItems::CENTER;
        header
            .child(icon_button(
                keys::back(),
                "chevron-left",
                Label::new(copy::messages::BACK),
                true,
                cx,
            ))
            .child(view::text(
                Key::named("magnetita-thread-name"),
                &open.label,
                style(scale.row_title, Weight::Semibold, Role::TextHi),
            ))
    }
}

fn copy_row_label(conversation: &Conversation, row: &Row) -> String {
    // Joined, not formatted: the title and snippet are the peer's text.
    let mut parts = vec![row.title.clone(), conversation.snippet.clone()];
    if conversation.unread > 0 {
        parts.push(copy::messages::unread(conversation.unread));
    }
    parts.join(", ")
}

/// The code large in tabular figures and the button that copies its digits.
fn code_line(at: u64, index: usize, code: &str, cx: &ViewCx<'_>) -> View {
    let mut line = view::row(Key::indexed("magnetita-conversation-code-line", at)).gap(10.0);
    line.style.align_items = AlignItems::CENTER;
    line.style.size.width = Dimension::percent(1.0);
    line.child(view::text(
        Key::indexed("magnetita-conversation-code", at),
        &inbox::display_code(code),
        TextStyle {
            tabular: true,
            ..style(cx.theme.type_scale.title, Weight::Semibold, Role::TextHi)
        },
    ))
    .child(with_icons(
        button(
            keys::copy(index),
            copy::messages::COPY,
            ButtonKind::Normal,
            true,
            cx,
        )
        .label(copy::messages::copy_code(code)),
        Some("copy"),
        None,
        Role::TextHi,
    ))
}

fn pill(at: u64, count: u32, cx: &ViewCx<'_>) -> View {
    let mut pill = view::row(Key::indexed("magnetita-conversation-pill", at))
        .height(PILL)
        .radius(PILL / 2.0)
        .fill(Role::Accent)
        .padding_xy(spacing::SM, 0.0)
        .child(view::text(
            Key::indexed("magnetita-conversation-pill-text", at),
            &count.to_string(),
            TextStyle {
                tabular: true,
                ..style(cx.theme.type_scale.mini, Weight::Semibold, Role::AccentInk)
            },
        ));
    pill.style.min_size.width = LengthPercentageAuto::length(PILL);
    pill.style.align_items = AlignItems::CENTER;
    pill.style.justify_content = JustifyContent::CENTER;
    pill
}

/// One bubble, mine on the right in the accent, theirs on the left; the
/// sender's name shows over the first of a run of theirs.
fn bubble(
    at: u64,
    message: &Message,
    previous: Option<&Message>,
    width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let scale = &cx.theme.type_scale;
    let (fill, ink) = if message.from_me {
        (Role::Accent, Role::AccentInk)
    } else {
        (Role::ControlFill, Role::TextHi)
    };
    let mut body = view::col(Key::indexed("magnetita-bubble", at))
        .fill(fill)
        .radius(BUBBLE_RADIUS)
        .padding_xy(spacing::MD, spacing::SM)
        .gap(2.0);
    let starts_run =
        previous.is_none_or(|p| p.from_me != message.from_me || p.name != message.name);
    if !message.from_me && starts_run && !message.name.is_empty() {
        body = body.child(view::text(
            Key::indexed("magnetita-bubble-name", at),
            &message.name,
            style(scale.caption, Weight::Semibold, Role::TextLo),
        ));
    }
    body = body.child(
        view::text(
            Key::indexed("magnetita-bubble-text", at),
            &message.body,
            style(scale.row_title, Weight::Regular, ink),
        )
        .max_width(width.max(0.0)),
    );
    let mut line = view::row(Key::indexed("magnetita-bubble-row", at));
    line.style.size.width = Dimension::percent(1.0);
    line.style.justify_content = if message.from_me {
        JustifyContent::FLEX_END
    } else {
        JustifyContent::FLEX_START
    };
    line.child(body)
}

impl MessagesPage {
    fn list_view(&self, cx: &ViewCx<'_>) -> View {
        if let Some(open) = &self.open {
            return self.thread_view(open, cx);
        }
        let mut list = view::col(self.list_key()).gap(2.0);
        list.style.size.width = Dimension::percent(1.0);
        match (&self.device, &self.conversations) {
            (None, _) if self.down => {
                list = list.child(note(copy::messages::DOWN, cx));
            }
            (None, _) => {
                list = list.child(note(copy::messages::NO_PHONE, cx));
            }
            (Some(_), Some(conversations)) if conversations.is_empty() => {
                list = list.child(note(copy::messages::EMPTY, cx));
            }
            (Some(_), Some(conversations)) => {
                let entries =
                    inbox::layout(conversations, &self.rows, self.tab, &self.query, self.clock);
                if entries.is_empty() {
                    let empty = if !self.query.trim().is_empty() {
                        copy::messages::NO_MATCH
                    } else {
                        match self.tab {
                            Tab::Contacts => copy::messages::EMPTY_CONTACTS,
                            Tab::Codes => copy::messages::EMPTY_CODES,
                            Tab::Other => copy::messages::EMPTY_OTHER,
                        }
                    };
                    list = list.child(note(empty, cx));
                }
                for (at, entry) in entries.into_iter().enumerate() {
                    list = list.child(match entry {
                        Entry::Header(bucket) => section_label(
                            Key::indexed("magnetita-conversations-bucket", at as u64),
                            bucket.title(),
                            cx,
                        ),
                        Entry::Row(index) => {
                            self.row_view(index, &conversations[index], &self.rows[index], cx)
                        }
                    });
                }
            }
            (Some(_), None) if self.down => {
                list = list.child(note(copy::messages::DOWN, cx));
            }
            (Some(_), None) => {}
        }
        list
    }
}

impl Page for MessagesPage {
    fn pin_end(&mut self) -> bool {
        std::mem::take(&mut self.pinned)
    }

    fn pin_start(&mut self) -> bool {
        std::mem::take(&mut self.top)
    }

    fn view(&self, cx: &ViewCx<'_>) -> View {
        crate::app::single(self.list_view(cx), cx.size.0)
    }

    fn header(&self, cx: &ViewCx<'_>) -> Option<(View, f32)> {
        if let Some(open) = &self.open {
            return Some((self.thread_head(open, cx), control::ICON_BUTTON_SIZE));
        }
        if !self.searching || self.conversations.is_none() {
            return None;
        }
        let mut search = view::col(Key::named("magnetita-search-head")).child(text_field(
            keys::search_field(),
            SEARCH,
            copy::messages::SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        ));
        search.style.size.width = Dimension::percent(1.0);
        Some((search, control::FIELD_HEIGHT))
    }

    fn trailing(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.open.is_some() || self.conversations.is_none() {
            return None;
        }
        let names: Vec<String> = Tab::ALL
            .iter()
            .map(|tab| copy::messages::tab(tab.index(), self.unread_in(*tab)))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut bar = view::row(Key::named("magnetita-messages-bar")).gap(spacing::SM);
        bar.style.align_items = AlignItems::CENTER;
        Some(
            bar.child(segmented(keys::tabs(), &names, self.tab.index(), cx))
                .child(icon_button(
                    keys::search(),
                    "search",
                    Label::new(if self.searching {
                        copy::messages::SEARCH_CLOSE
                    } else {
                        copy::messages::SEARCH
                    }),
                    true,
                    cx,
                )),
        )
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        match ev {
            UiEvent::Escape if self.open.is_none() && self.searching => self.close_search(cx),
            UiEvent::Escape => self.open.is_some() && self.close(cx),
            UiEvent::FieldChanged(id) if *id == COMPOSER => {
                self.draft = cx.field_text(COMPOSER).unwrap_or_default();
                true
            }
            UiEvent::FieldChanged(id) if *id == SEARCH => {
                self.query = cx.field_text(SEARCH).unwrap_or_default();
                true
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == keys::back() {
                    return self.close(cx);
                }
                if *key == keys::search() {
                    if self.searching {
                        return self.close_search(cx);
                    }
                    self.searching = true;
                    cx.focus(keys::search_field());
                    return true;
                }
                let copying = self
                    .rows
                    .iter()
                    .enumerate()
                    .find(|(index, _)| keys::copy(*index) == *key)
                    .and_then(|(_, row)| row.code.clone());
                if let Some(code) = copying {
                    // The digits only: a form field takes them as they are.
                    let digits: String = code.chars().filter(char::is_ascii_digit).collect();
                    cx.copy(digits);
                    return true;
                }
                if let Some(tab) = Tab::ALL
                    .into_iter()
                    .find(|tab| segment_key(&keys::tabs(), tab.index()) == *key)
                {
                    return std::mem::replace(&mut self.tab, tab) != tab;
                }
                if *key == keys::send() || *key == keys::composer() {
                    return self.send(cx);
                }
                let count = self.conversations.as_ref().map_or(0, Vec::len);
                (0..count)
                    .find(|index| keys::row(*index) == *key)
                    .is_some_and(|index| self.open_row(index, cx))
            }
            _ => false,
        }
    }

    fn message(&mut self, msg: PageMessage, cx: &mut dyn Cx) -> bool {
        let PageMessage::Messages(msg) = msg else {
            return false;
        };
        self.renew_clock();
        match msg {
            Msg::Conversations(device, read) => {
                if self.device.as_deref() != Some(device.as_str()) {
                    return false;
                }
                match read {
                    Ok(list) => {
                        self.clock = Clock::system();
                        self.conversations = Some(list);
                        self.rebuild();
                        self.down = false;
                    }
                    Err(error) => {
                        eprintln!("magnetita: conversations unavailable: {error}");
                        self.down = self.conversations.is_none();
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
            Msg::Thread(thread, read) => {
                let Some(open) = self.open.as_mut().filter(|open| open.thread == thread) else {
                    return false;
                };
                match read {
                    Ok(messages) => {
                        let last = |list: &[Message]| list.last().map(|m| (m.timestamp, m.from_me));
                        self.pinned |=
                            last(&messages).is_some() && last(&messages) != last(&open.messages);
                        open.messages = messages;
                    }
                    Err(error) => eprintln!("magnetita: thread unavailable: {error}"),
                }
                true
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita: the daemon refused: {error}");
                }
                self.read_conversations();
                self.read_thread();
                false
            }
            Msg::Sent(thread, body, done) => {
                let mut changed = false;
                if let Err(error) = done {
                    eprintln!("magnetita: the reply was not sent: {error}");
                    // Back in the composer, unless something new was typed.
                    if self.open_thread() == Some(thread) && self.draft.is_empty() {
                        cx.set_field_text(COMPOSER, &body);
                        self.draft = body;
                        changed = true;
                    }
                }
                self.read_conversations();
                self.read_thread();
                changed
            }
        }
    }

    fn link(&mut self, link: &Link, cx: &mut dyn Cx) -> bool {
        // The first connected device, else the first listed.
        let device = match link {
            Link::Up(devices) => devices
                .iter()
                .find(|device| device.connected)
                .or(devices.first())
                .map(|device| device.id.clone()),
            _ => None,
        };
        let down = matches!(link, Link::Down(_));
        if device == self.device && down == self.down {
            return false;
        }
        self.down = down;
        if device == self.device {
            return true;
        }
        self.device = device;
        self.conversations = None;
        self.rows.clear();
        self.contacts.replace(ContactIndex::default());
        self.close(cx);
        self.close_search(cx);
        self.read_conversations();
        // The side list counts unread messages of contacts, so the names
        // are read with the page out of sight; only the photos wait.
        self.read_contacts();
        true
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.renew_clock();
        self.read_conversations();
        self.read_thread();
        // The phone sends its contacts after it connects: until they are
        // here the list is read again, whether or not the page shows.
        if self.visible || self.contacts.is_empty() {
            self.read_contacts();
        }
    }

    fn hidden(&mut self) {
        self.visible = false;
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.contacts.images(cx);
    }

    /// Opening the page asks the phone for a fresh list once, then reads.
    fn shown(&mut self, _cx: &mut dyn Cx) {
        self.clock = Clock::system();
        self.visible = true;
        self.pinned = self.open.is_some();
        self.top = false;
        if let Some(device) = self.device.clone() {
            self.act(Action::SmsRefresh(device));
        }
        self.read_conversations();
        self.read_contacts();
        self.want_photos();
    }

    fn badge(&self) -> u32 {
        self.unread()
    }
}

fn note(text: &str, cx: &ViewCx<'_>) -> View {
    let mut note = view::text(
        Key::named("magnetita-messages-note"),
        text,
        style(cx.theme.type_scale.row_title, Weight::Regular, Role::TextLo),
    );
    note.style.size.width = Dimension::percent(1.0);
    note
}
