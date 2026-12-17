//! Mensajes: the phone's conversations and one thread with its composer.

use celestina_app::{
    controls::{icon_button, row, text_field, Label},
    UiEvent, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, FieldId, Key};
use magnetita_client::devices::{Conversation, Message};
use taffy::{AlignItems, Dimension, JustifyContent, LengthPercentageAuto};

use crate::{
    app::{column_width, Message as AppMessage, Workers},
    copy,
    look::style,
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

/// The composer's field.
pub const COMPOSER: FieldId = FieldId(0x7201);
/// A conversation row's height (spec §Mensajes). Token candidate.
const ROW_HEIGHT: f32 = 56.0;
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
    /// Nothing can be shown: the daemon is down, or the first read failed.
    down: bool,
    open: Option<Open>,
    /// What the composer holds, as the last edit left it.
    draft: String,
}

impl MessagesPage {
    pub fn new(workers: Workers) -> MessagesPage {
        MessagesPage {
            workers,
            device: None,
            conversations: None,
            down: false,
            open: None,
            draft: String::new(),
        }
    }

    /// The unread messages over every conversation.
    pub fn unread(&self) -> u32 {
        self.conversations
            .iter()
            .flatten()
            .map(|conversation| conversation.unread)
            .sum()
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
        self.open = Some(Open {
            thread: conversation.thread,
            label: conversation.label.clone(),
            messages: Vec::new(),
        });
        self.draft.clear();
        cx.set_field_text(COMPOSER, "");
        cx.focus(keys::composer());
        self.read_thread();
        true
    }

    fn close(&mut self, cx: &mut dyn Cx) -> bool {
        self.draft.clear();
        cx.set_field_text(COMPOSER, "");
        self.open.take().is_some()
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

    fn row_view(&self, index: usize, conversation: &Conversation, cx: &ViewCx<'_>) -> View {
        let at = index as u64;
        let scale = &cx.theme.type_scale;
        let unread = conversation.unread > 0;
        let words = view::col(Key::indexed("magnetita-conversation-words", at))
            .gap(2.0)
            .child(view::text(
                Key::indexed("magnetita-conversation-name", at),
                &conversation.label,
                style(
                    scale.row_title,
                    if unread {
                        Weight::Semibold
                    } else {
                        Weight::Regular
                    },
                    Role::TextHi,
                ),
            ))
            .child(view::text(
                Key::indexed("magnetita-conversation-snippet", at),
                &conversation.snippet,
                style(scale.caption, Weight::Regular, Role::TextLo),
            ))
            .grow();
        let mut children = vec![words];
        if unread {
            children.push(pill(at, conversation.unread, cx));
        }
        let mut node =
            row(keys::row(index), children, true, cx).label(copy_row_label(conversation));
        node.style.min_size.height = LengthPercentageAuto::length(ROW_HEIGHT);
        node.style.size.width = Dimension::percent(1.0);
        node
    }

    fn thread_view(&self, open: &Open, cx: &ViewCx<'_>) -> View {
        let scale = &cx.theme.type_scale;
        let header = {
            let mut header = view::row(Key::named("magnetita-thread-head")).gap(spacing::SM);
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
        };
        let bubble_width = column_width(cx.size.0) * BUBBLE_SHARE - 2.0 * spacing::MD;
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
        page.child(header).child(thread).child(composer)
    }
}

fn copy_row_label(conversation: &Conversation) -> String {
    // Joined, not formatted: the name and snippet are the peer's text.
    let mut parts = vec![conversation.label.clone(), conversation.snippet.clone()];
    if conversation.unread > 0 {
        parts.push(copy::messages::unread(conversation.unread));
    }
    parts.join(", ")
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

impl Page for MessagesPage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        if let Some(open) = &self.open {
            return self.thread_view(open, cx);
        }
        let mut list = view::col(Key::named("magnetita-conversations")).gap(2.0);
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
                for (index, conversation) in conversations.iter().enumerate() {
                    list = list.child(self.row_view(index, conversation, cx));
                }
            }
            (Some(_), None) if self.down => {
                list = list.child(note(copy::messages::DOWN, cx));
            }
            (Some(_), None) => {}
        }
        list
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        match ev {
            UiEvent::Escape => self.open.is_some() && self.close(cx),
            UiEvent::FieldChanged(id) if *id == COMPOSER => {
                self.draft = cx.field_text(COMPOSER).unwrap_or_default();
                true
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == keys::back() {
                    return self.close(cx);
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
        match msg {
            Msg::Conversations(device, read) => {
                if self.device.as_deref() != Some(device.as_str()) {
                    return false;
                }
                match read {
                    Ok(list) => {
                        self.conversations = Some(list);
                        self.down = false;
                    }
                    Err(error) => {
                        eprintln!("magnetita-rust: conversations unavailable: {error}");
                        self.down = self.conversations.is_none();
                    }
                }
                true
            }
            Msg::Thread(thread, read) => {
                let Some(open) = self.open.as_mut().filter(|open| open.thread == thread) else {
                    return false;
                };
                match read {
                    Ok(messages) => open.messages = messages,
                    Err(error) => eprintln!("magnetita-rust: thread unavailable: {error}"),
                }
                true
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita-rust: the daemon refused: {error}");
                }
                self.read_conversations();
                self.read_thread();
                false
            }
            Msg::Sent(thread, body, done) => {
                let mut changed = false;
                if let Err(error) = done {
                    eprintln!("magnetita-rust: the reply was not sent: {error}");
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
        self.close(cx);
        self.read_conversations();
        true
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.read_conversations();
        self.read_thread();
    }

    /// Opening the page asks the phone for a fresh list once, then reads.
    fn shown(&mut self, _cx: &mut dyn Cx) {
        if let Some(device) = self.device.clone() {
            self.act(Action::SmsRefresh(device));
        }
        self.read_conversations();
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
