//! The phone's contacts, SMS conversations and calls on the desktop, over
//! the own wire, and the desktop's replies, sends and call actions back.
//!
//! Everything lives in the daemon's memory for the session: the contact
//! book (names resolve numbers for SMS and calls), the conversation list
//! and the pages of threads the desktop asked for, and the current call.
//! Nothing lands on disk.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use magnetita_proto::phone::contacts::{ContactsRequest, ContactsSync};
use magnetita_proto::phone::sms::{
    Conversation, SmsConversations, SmsMessage, SmsSend, SmsThread, SmsThreadRequest,
};
use magnetita_proto::phone::telephony::{
    CallAction, CallCommand, CallDial, CallEntry, CallEvent, CallKind, CallLog, CallLogRequest,
    CallState,
};
use magnetita_proto::{capability, Envelope};
use zbus::zvariant::{OwnedValue, Value};

use crate::lock::LockOk;

/// Most raw vCards held per device, and their total size: the contact book
/// is peer-chosen, so what `Contacts` can hand a client is capped.
const MAX_CARDS: usize = 5000;
const MAX_CARD_BYTES: usize = 8 << 20;
/// The longest number `Dial` accepts.
pub(crate) const MAX_DIAL: usize = 32;

/// What the log line of a dial the phone refused starts with; the client
/// reads the refusal by it.
pub(crate) const DIAL_LOG_PREFIX: &str = "llamada: ";
/// How long after a dial the phone's refusal can arrive.
pub(crate) const DIAL_ERROR_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);

/// The page size the desktop asks a thread in.
pub(crate) const THREAD_PAGE: u16 = 50;

/// One contact as the book keeps it: the name and its numbers, digits only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Person {
    pub(crate) version: u64,
    pub(crate) name: String,
    pub(crate) numbers: Vec<String>,
}

/// `vcard` without its `PHOTO` property and that property's folded lines.
fn without_photo(vcard: &str) -> String {
    let mut out = String::with_capacity(vcard.len());
    let mut in_photo = false;
    for line in vcard.split_inclusive('\n') {
        let folded = line.starts_with(' ') || line.starts_with('\t');
        if !folded {
            in_photo = line
                .get(..5)
                .is_some_and(|key| key.eq_ignore_ascii_case("PHOTO"));
        }
        if !in_photo {
            out.push_str(line);
        }
    }
    out
}

/// The vCard's `FN` and every `TEL`; a vCard without a name is skipped.
pub(crate) fn parse_vcard(vcard: &str) -> Option<(String, Vec<String>)> {
    let mut name = None;
    let mut numbers = Vec::new();
    for raw in vcard.lines() {
        let line = raw.trim_end_matches('\r');
        let (key, value) = match line.split_once(':') {
            Some(parts) => parts,
            None => continue,
        };
        let property = key.split(';').next().unwrap_or("").to_ascii_uppercase();
        match property.as_str() {
            "FN" => name = Some(value.trim().to_owned()).filter(|n| !n.is_empty()),
            "TEL" => {
                let digits = digits_of(value.trim_start_matches("tel:"));
                if !digits.is_empty() {
                    numbers.push(digits);
                }
            }
            _ => {}
        }
    }
    name.map(|n| (n, numbers))
}

/// A number reduced to its digits, for matching.
pub(crate) fn digits_of(number: &str) -> String {
    number.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// Whether two numbers name the same line: equal, or one ends with the
/// other's last nine digits (the country code is what varies).
fn same_line(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    fn tail(s: &str) -> &str {
        let n = s.len();
        &s[n.saturating_sub(9)..]
    }
    !a.is_empty() && a.len() >= 7 && b.len() >= 7 && tail(a) == tail(b)
}

/// One device's phone-side state.
#[derive(Default)]
pub(crate) struct DeviceBook {
    pub(crate) contacts_version: u64,
    pub(crate) people: BTreeMap<u64, Person>,
    pub(crate) conversations: Vec<Conversation>,
    /// Whether the phone has sent its conversation list this session; until
    /// then a read of the list asks the phone for it (MAG-12).
    pub(crate) conversations_held: bool,
    pub(crate) threads: HashMap<u64, Vec<SmsMessage>>,
    pub(crate) call: Option<CallEvent>,
    /// The phone's call log, newest first, at most `MAX_LIST` entries.
    pub(crate) calls: Vec<CallEntry>,
    /// Whether the phone has sent its call log this session.
    pub(crate) calls_held: bool,
    /// Whether the log was asked for on this connection: a phone that cannot
    /// read it answers an error, and asking again on every read would loop.
    pub(crate) calls_asked: bool,
    /// A full log was asked for: the next `CallLog` answers it and replaces
    /// the held one; any other is an announcement of new calls.
    pub(crate) calls_requested: bool,
    /// When a dial went out: a `CallError` within [`DIAL_ERROR_WINDOW`] of it
    /// is the dial's, any other the log read's. A dial that went through
    /// gets no answer, so a stale mark must not claim a later error.
    pub(crate) dial_pending: Option<std::time::Instant>,
    /// Missed calls that started at or before this were seen by the person.
    pub(crate) missed_seen_ms: u64,
    /// The vCards as the phone sent them, by contact id.
    pub(crate) cards: BTreeMap<u64, String>,
}

impl DeviceBook {
    /// The phone's conversation list replaces the one held.
    pub(crate) fn set_conversations(&mut self, list: Vec<Conversation>) {
        self.conversations = list;
        self.conversations_held = true;
    }

    /// A call log from the phone: the answer to a request replaces the one
    /// held (calls deleted on the phone go), an announcement joins it.
    pub(crate) fn receive_calls(&mut self, entries: Vec<CallEntry>) {
        if std::mem::take(&mut self.calls_requested) {
            self.calls.clear();
        }
        self.merge_calls(entries);
    }

    /// Whether a `CallError` arriving `now` answers the last dial; takes it.
    pub(crate) fn take_dial(&mut self, now: std::time::Instant) -> bool {
        self.dial_pending
            .take()
            .is_some_and(|at| now.saturating_duration_since(at) < DIAL_ERROR_WINDOW)
    }

    /// A call log from the phone joins the one held: the phone announces
    /// only the calls after its last send, so a replace would drop the rest.
    pub(crate) fn merge_calls(&mut self, entries: Vec<CallEntry>) {
        let mut all = std::mem::take(&mut self.calls);
        for e in entries {
            if !all
                .iter()
                .any(|held| held.start_ms == e.start_ms && held.number == e.number)
            {
                all.push(e);
            }
        }
        all.sort_by_key(|e| std::cmp::Reverse(e.start_ms));
        all.truncate(magnetita_proto::bound::MAX_LIST);
        self.calls = all;
        self.calls_held = true;
    }

    /// Missed calls the person has not seen.
    pub(crate) fn missed_unseen(&self) -> u32 {
        let n = self
            .calls
            .iter()
            .filter(|e| e.kind == CallKind::Missed && e.start_ms > self.missed_seen_ms)
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// Everything in the log so far counts as seen.
    pub(crate) fn mark_calls_seen(&mut self) {
        if let Some(newest) = self.calls.iter().map(|e| e.start_ms).max() {
            self.missed_seen_ms = self.missed_seen_ms.max(newest);
        }
    }

    fn keep_card(&mut self, id: u64, vcard: &str) {
        let held: usize = self.cards.values().map(String::len).sum();
        let replaced = self.cards.get(&id).map_or(0, String::len);
        let room = (MAX_CARD_BYTES + replaced).saturating_sub(held);
        let counted = self.cards.contains_key(&id) || self.cards.len() < MAX_CARDS;
        // Past the budget a card goes without its photo, so the window still
        // matches its numbers to a name.
        let kept = if vcard.len() <= room {
            Some(vcard.to_owned())
        } else {
            Some(without_photo(vcard)).filter(|card| card.len() <= room)
        };
        match kept.filter(|_| counted) {
            Some(card) => {
                self.cards.insert(id, card);
            }
            None => {
                self.cards.remove(&id);
            }
        }
    }

    /// Applies a page of the phone's contacts.
    pub(crate) fn sync(&mut self, page: &ContactsSync) {
        for c in &page.contacts {
            self.keep_card(c.id, &c.vcard);
            if let Some((name, numbers)) = parse_vcard(&c.vcard) {
                self.people.insert(
                    c.id,
                    Person {
                        version: c.version,
                        name,
                        numbers,
                    },
                );
            } else {
                self.people.remove(&c.id);
            }
        }
        for id in &page.removed {
            self.cards.remove(id);
            self.people.remove(id);
        }
        if page.complete {
            self.contacts_version = page.version;
        }
    }

    /// The contact name behind a number, when the book has one.
    pub(crate) fn resolve(&self, number: &str) -> Option<String> {
        let digits = digits_of(number);
        if digits.is_empty() {
            return None;
        }
        self.people
            .values()
            .find(|p| p.numbers.iter().any(|n| same_line(n, &digits)))
            .map(|p| p.name.clone())
    }

    /// A conversation's addresses as the person would read them.
    pub(crate) fn label(&self, addresses: &[String]) -> String {
        addresses
            .iter()
            .map(|a| self.resolve(a).unwrap_or_else(|| a.clone()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// A received message goes to the front of its conversation and into
    /// the cached page, if any.
    pub(crate) fn received(&mut self, thread: u64, message: &SmsMessage) {
        if let Some(page) = self.threads.get_mut(&thread) {
            if !page.iter().any(|m| m.id == message.id) {
                page.push(message.clone());
            }
        }
        match self.conversations.iter_mut().find(|c| c.thread == thread) {
            Some(c) => {
                c.snippet = message.body.clone();
                c.timestamp_ms = message.timestamp_ms;
                if !message.from_me {
                    c.unread = c.unread.saturating_add(1);
                }
            }
            None => self.conversations.insert(
                0,
                Conversation {
                    thread,
                    addresses: vec![message.address.clone()],
                    snippet: message.body.clone(),
                    timestamp_ms: message.timestamp_ms,
                    unread: u16::from(!message.from_me),
                },
            ),
        }
        self.conversations
            .sort_by_key(|c| std::cmp::Reverse(c.timestamp_ms));
    }
}

/// Every connected device's book, shared by the wire's sessions and the
/// `Devices1` methods that read it; one per daemon.
#[derive(Default)]
pub(crate) struct PhoneStore {
    books: Mutex<HashMap<String, DeviceBook>>,
}

static STORE: std::sync::LazyLock<PhoneStore> = std::sync::LazyLock::new(PhoneStore::default);

/// The daemon's one store.
pub(crate) fn store() -> &'static PhoneStore {
    &STORE
}

impl PhoneStore {
    pub(crate) fn with<T>(&self, device_id: &str, f: impl FnOnce(&mut DeviceBook) -> T) -> T {
        let mut books = self.books.lock_ok();
        f(books.entry(device_id.to_owned()).or_default())
    }

    /// The conversations as `Devices1` publishes them.
    pub(crate) fn conversations(&self, device_id: &str) -> Vec<HashMap<String, OwnedValue>> {
        self.with(device_id, |book| {
            book.conversations
                .iter()
                .map(|c| {
                    dict([
                        ("thread", Value::from(c.thread)),
                        ("label", Value::from(book.label(&c.addresses))),
                        ("addresses", Value::from(c.addresses.clone())),
                        ("snippet", Value::from(c.snippet.clone())),
                        ("timestamp", Value::from(c.timestamp_ms)),
                        ("unread", Value::from(u32::from(c.unread))),
                    ])
                })
                .collect()
        })
    }

    /// A thread's cached page as `Devices1` publishes it, oldest first.
    pub(crate) fn thread(&self, device_id: &str, thread: u64) -> Vec<HashMap<String, OwnedValue>> {
        self.with(device_id, |book| {
            let mut page = book.threads.get(&thread).cloned().unwrap_or_default();
            page.sort_by_key(|m| m.timestamp_ms);
            page.iter()
                .map(|m| {
                    dict([
                        ("id", Value::from(m.id)),
                        ("fromMe", Value::from(m.from_me)),
                        ("address", Value::from(m.address.clone())),
                        (
                            "name",
                            Value::from(book.resolve(&m.address).unwrap_or_default()),
                        ),
                        ("body", Value::from(m.body.clone())),
                        ("timestamp", Value::from(m.timestamp_ms)),
                        ("attachments", Value::from(m.attachments.len() as u32)),
                    ])
                })
                .collect()
        })
    }

    /// The call log as `Devices1` publishes it, newest first.
    pub(crate) fn call_log(&self, device_id: &str) -> Vec<HashMap<String, OwnedValue>> {
        self.with(device_id, |book| {
            book.calls
                .iter()
                .map(|e| {
                    let name = e.name.clone().or_else(|| book.resolve(&e.number));
                    dict([
                        ("number", Value::from(e.number.clone())),
                        ("name", Value::from(name.unwrap_or_default())),
                        ("kind", Value::from(call_kind_word(e.kind))),
                        ("start", Value::from(e.start_ms)),
                        ("duration", Value::from(e.duration_s)),
                        (
                            "unseen",
                            Value::from(
                                e.kind == CallKind::Missed && e.start_ms > book.missed_seen_ms,
                            ),
                        ),
                    ])
                })
                .collect()
        })
    }

    /// The raw vCards the phone sent, as the client's contact index reads them.
    pub(crate) fn vcards(&self, device_id: &str) -> Vec<String> {
        self.with(device_id, |book| book.cards.values().cloned().collect())
    }

    pub(crate) fn forget_device(&self, device_id: &str) {
        self.books.lock_ok().remove(device_id);
    }
}

fn dict<const N: usize>(fields: [(&str, Value<'_>); N]) -> HashMap<String, OwnedValue> {
    fields
        .into_iter()
        .map(|(k, v)| {
            (
                k.to_owned(),
                OwnedValue::try_from(v).expect("a basic value always converts"),
            )
        })
        .collect()
}

fn envelope(cap: u16, kind: u16, body: Vec<u8>) -> Envelope {
    Envelope {
        capability: cap,
        kind,
        id: 0,
        body,
    }
}

/// Desktop → phone: the contacts changed since the book's version.
pub(crate) fn contacts_request(since_version: u64) -> Envelope {
    envelope(
        capability::CONTACTS,
        ContactsRequest::KIND,
        ContactsRequest { since_version }.encode(),
    )
}

/// Desktop → phone: the conversation list. An empty list is the request;
/// only the phone fills it.
pub(crate) fn conversations_request() -> Envelope {
    envelope(
        capability::SMS,
        SmsConversations::KIND,
        SmsConversations {
            conversations: Vec::new(),
        }
        .encode(),
    )
}

pub(crate) fn thread_request(thread: u64, before_ms: Option<u64>) -> Envelope {
    envelope(
        capability::SMS,
        SmsThreadRequest::KIND,
        SmsThreadRequest {
            thread,
            before_ms,
            limit: THREAD_PAGE,
        }
        .encode(),
    )
}

pub(crate) fn sms_send(thread: u64, body: &str) -> Envelope {
    envelope(
        capability::SMS,
        SmsSend::KIND,
        SmsSend {
            thread,
            body: body.to_owned(),
        }
        .encode(),
    )
}

/// Desktop → phone: the call log; `since_ms` 0 asks for all of it.
pub(crate) fn call_log_request(since_ms: u64) -> Envelope {
    envelope(
        capability::TELEPHONY,
        CallLogRequest::KIND,
        CallLogRequest { since_ms }.encode(),
    )
}

/// Desktop → phone: dial `number`, already checked by [`valid_dial_number`].
pub(crate) fn call_dial(number: &str) -> Envelope {
    envelope(
        capability::TELEPHONY,
        CallDial::KIND,
        CallDial {
            number: number.to_owned(),
        }
        .encode(),
    )
}

/// A number the desktop will ask the phone to dial: `+` only first, then
/// digits, spaces and hyphens, starting with a digit (Android's hidden
/// numbers are `-1`, `-2`).
pub(crate) fn valid_dial_number(number: &str) -> bool {
    let n = number.trim();
    let body = n.strip_prefix('+').unwrap_or(n);
    n.len() <= MAX_DIAL
        && body.starts_with(|c: char| c.is_ascii_digit())
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
}

/// The registry's word for a log entry's kind.
pub(crate) fn call_kind_word(kind: CallKind) -> &'static str {
    match kind {
        CallKind::In => "in",
        CallKind::Out => "out",
        CallKind::Missed => "missed",
        CallKind::Rejected => "rejected",
    }
}

/// A call log body from the phone, or why it was refused.
pub(crate) fn decode_call_log(body: &[u8]) -> Result<Vec<CallEntry>, magnetita_proto::DecodeError> {
    CallLog::decode(body).map(|l| l.entries)
}

pub(crate) fn call_command(action: CallAction) -> Envelope {
    envelope(
        capability::TELEPHONY,
        CallCommand::KIND,
        CallCommand { action }.encode(),
    )
}

/// The desktop's word for a call action, as `Devices1` takes it.
pub(crate) fn call_action(word: &str) -> Option<CallAction> {
    Some(match word {
        "Mute" => CallAction::Mute,
        "Answer" => CallAction::Answer,
        "HangUp" => CallAction::HangUp,
        _ => return None,
    })
}

/// The buttons a call notification offers, in the order the action index
/// names them, and the key its notification is tracked under.
pub(crate) fn call_buttons(state: CallState) -> Vec<(&'static str, CallAction)> {
    match state {
        CallState::Ringing => vec![
            ("Silenciar", CallAction::Mute),
            ("Responder", CallAction::Answer),
            ("Colgar", CallAction::HangUp),
        ],
        CallState::Answered => vec![("Colgar", CallAction::HangUp)],
        CallState::Missed | CallState::Ended => Vec::new(),
    }
}

pub(crate) const CALL_KEY: &str = "call";
pub(crate) const SMS_KEY_PREFIX: &str = "sms:";

/// The line the registry and the notification show for a call.
pub(crate) fn call_line(event: &CallEvent, resolved: Option<&str>) -> (String, String) {
    let who = event
        .name
        .as_deref()
        .or(resolved)
        .filter(|n| !n.is_empty())
        .unwrap_or(&event.number)
        .to_owned();
    let what = match event.state {
        CallState::Ringing => "Llamada entrante",
        CallState::Answered => "En llamada",
        CallState::Missed => "Llamada perdida",
        CallState::Ended => "Llamada terminada",
    };
    (what.to_owned(), who)
}

/// The registry's word for a call state.
pub(crate) fn call_state_word(state: CallState) -> &'static str {
    match state {
        CallState::Ringing => "ringing",
        CallState::Answered => "answered",
        CallState::Missed => "missed",
        CallState::Ended => "ended",
    }
}

/// A thread page from the phone replaces or extends the cache.
pub(crate) fn merge_thread(book: &mut DeviceBook, page: &SmsThread) {
    let entry = book.threads.entry(page.thread).or_default();
    for m in &page.messages {
        if !entry.iter().any(|held| held.id == m.id) {
            entry.push(m.clone());
        }
    }
    entry.sort_by_key(|m| m.timestamp_ms);
    if entry.len() > 500 {
        let drop = entry.len() - 500;
        entry.drain(..drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use magnetita_proto::phone::contacts::Contact;

    fn card(id: u64, name: &str, tel: &str) -> Contact {
        Contact {
            id,
            version: 1,
            vcard: format!(
                "BEGIN:VCARD\r\nVERSION:4.0\r\nFN:{name}\r\nTEL;TYPE=cell:{tel}\r\nEND:VCARD\r\n"
            ),
        }
    }

    #[test]
    fn the_book_resolves_numbers_with_or_without_the_country_code() {
        let mut book = DeviceBook::default();
        book.sync(&ContactsSync {
            version: 7,
            contacts: vec![
                card(1, "Ana", "+34 600 111 222"),
                card(2, "Bo", "tel:912345678"),
            ],
            removed: vec![],
            complete: true,
        });
        assert_eq!(book.contacts_version, 7);
        assert_eq!(book.resolve("600111222").as_deref(), Some("Ana"));
        assert_eq!(book.resolve("+34600111222").as_deref(), Some("Ana"));
        assert_eq!(book.resolve("0034912345678").as_deref(), Some("Bo"));
        assert_eq!(book.resolve("600999999"), None);
        book.sync(&ContactsSync {
            version: 8,
            contacts: vec![],
            removed: vec![1],
            complete: true,
        });
        assert_eq!(book.resolve("600111222"), None);
        assert_eq!(book.label(&["912345678".into(), "5555".into()]), "Bo, 5555");
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn a_received_message_moves_its_conversation_to_the_front_and_counts_unread() {
        let mut book = DeviceBook::default();
        book.conversations = vec![
            Conversation {
                thread: 1,
                addresses: vec!["1".into()],
                snippet: "a".into(),
                timestamp_ms: 10,
                unread: 0,
            },
            Conversation {
                thread: 2,
                addresses: vec!["2".into()],
                snippet: "b".into(),
                timestamp_ms: 20,
                unread: 0,
            },
        ];
        book.received(
            1,
            &SmsMessage {
                id: 9,
                from_me: false,
                address: "1".into(),
                body: "new".into(),
                timestamp_ms: 30,
                attachments: vec![],
            },
        );
        assert_eq!(book.conversations[0].thread, 1);
        assert_eq!(
            (
                book.conversations[0].unread,
                book.conversations[0].snippet.as_str()
            ),
            (1, "new")
        );
        book.received(
            3,
            &SmsMessage {
                id: 10,
                from_me: true,
                address: "3".into(),
                body: "mine".into(),
                timestamp_ms: 40,
                attachments: vec![],
            },
        );
        assert_eq!(
            (book.conversations[0].thread, book.conversations[0].unread),
            (3, 0)
        );
    }

    fn entry(kind: CallKind, start_ms: u64) -> CallEntry {
        CallEntry {
            number: "600111222".into(),
            name: None,
            kind,
            start_ms,
            duration_s: 0,
        }
    }

    #[test]
    fn missed_calls_count_until_seen_and_new_ones_count_again() {
        let mut book = DeviceBook::default();
        book.merge_calls(vec![
            entry(CallKind::Missed, 10),
            entry(CallKind::In, 20),
            entry(CallKind::Missed, 30),
        ]);
        assert_eq!(book.calls[0].start_ms, 30);
        assert_eq!(book.missed_unseen(), 2);
        book.mark_calls_seen();
        assert_eq!(book.missed_unseen(), 0);
        book.merge_calls(vec![
            entry(CallKind::Missed, 40),
            entry(CallKind::Missed, 30),
        ]);
        assert_eq!(book.missed_unseen(), 1);
    }

    #[test]
    fn an_announced_call_joins_the_held_log() {
        let mut book = DeviceBook::default();
        book.merge_calls(vec![
            entry(CallKind::In, 10),
            entry(CallKind::In, 20),
            entry(CallKind::In, 30),
        ]);
        book.merge_calls(vec![entry(CallKind::Missed, 40)]);
        assert_eq!(
            book.calls.iter().map(|e| e.start_ms).collect::<Vec<_>>(),
            vec![40, 30, 20, 10]
        );
        // The same call sent again is not held twice.
        book.merge_calls(vec![entry(CallKind::In, 30)]);
        assert_eq!(book.calls.len(), 4);
        // The answer to a request replaces: a call deleted on the phone goes.
        book.calls_requested = true;
        book.receive_calls(vec![entry(CallKind::Missed, 40), entry(CallKind::In, 20)]);
        assert_eq!(
            book.calls.iter().map(|e| e.start_ms).collect::<Vec<_>>(),
            vec![40, 20]
        );
        book.receive_calls(vec![entry(CallKind::In, 50)]);
        assert_eq!(book.calls.len(), 3, "an announcement after it joins");
    }

    #[test]
    fn only_an_error_soon_after_a_dial_is_the_dials() {
        let mut book = DeviceBook::default();
        let at = std::time::Instant::now();
        assert!(!book.take_dial(at));
        book.dial_pending = Some(at);
        assert!(book.take_dial(at + std::time::Duration::from_secs(2)));
        assert!(!book.take_dial(at), "taken once");
        book.dial_pending = Some(at);
        assert!(
            !book.take_dial(at + DIAL_ERROR_WINDOW),
            "a dial that went through"
        );
    }

    #[test]
    fn the_call_log_is_capped_and_the_book_names_numbers() {
        let mut book = DeviceBook::default();
        book.merge_calls((0..300).map(|i| entry(CallKind::In, i)).collect::<Vec<_>>());
        assert_eq!(book.calls.len(), magnetita_proto::bound::MAX_LIST);
        book.sync(&ContactsSync {
            version: 1,
            contacts: vec![card(1, "Ana", "600111222")],
            removed: vec![],
            complete: true,
        });
        let store = PhoneStore::default();
        store.with("d", |b| *b = std::mem::take(&mut book));
        let log = store.call_log("d");
        let name: String = log[0]["name"].clone().try_into().unwrap();
        assert_eq!(name, "Ana");
    }

    #[test]
    fn dial_numbers_are_checked() {
        for ok in ["+34 600-111-222", "600111222", " 112 "] {
            assert!(valid_dial_number(ok), "{ok}");
        }
        for bad in [
            "",
            "+",
            "-2",
            "+-2",
            "abc",
            "6*#1",
            "60+0",
            "+34\n600",
            "600;rm",
            &"1".repeat(33),
        ] {
            assert!(!valid_dial_number(bad), "{bad}");
        }
    }

    #[test]
    fn raw_vcards_are_kept_bounded_and_dropped_when_removed() {
        let mut book = DeviceBook::default();
        book.sync(&ContactsSync {
            version: 1,
            contacts: vec![card(1, "Ana", "600111222"), card(2, "Bo", "912345678")],
            removed: vec![],
            complete: true,
        });
        assert_eq!(book.cards.len(), 2);
        book.sync(&ContactsSync {
            version: 2,
            contacts: vec![],
            removed: vec![1],
            complete: true,
        });
        assert_eq!(book.cards.keys().copied().collect::<Vec<_>>(), vec![2]);
        let big = "x".repeat(MAX_CARD_BYTES);
        book.keep_card(3, &big);
        assert!(!book.cards.contains_key(&3));
        // A card with a photo past the budget is kept without it.
        let photo = format!(
            "BEGIN:VCARD\nFN:Ana\nPHOTO:data:image/jpeg;base64,{}\n AAAA\nTEL:1\nEND:VCARD",
            "A".repeat(MAX_CARD_BYTES)
        );
        book.keep_card(4, &photo);
        assert_eq!(book.cards[&4], "BEGIN:VCARD\nFN:Ana\nTEL:1\nEND:VCARD");
        for id in 10..10 + MAX_CARDS as u64 + 5 {
            book.keep_card(id, "BEGIN:VCARD");
        }
        assert!(book.cards.len() <= MAX_CARDS);
    }

    #[test]
    fn call_lines_and_buttons_follow_the_state() {
        let event = CallEvent {
            state: CallState::Ringing,
            number: "600111222".into(),
            name: None,
            timestamp_ms: 0,
        };
        assert_eq!(
            call_line(&event, Some("Ana")),
            ("Llamada entrante".into(), "Ana".into())
        );
        assert_eq!(call_line(&event, None).1, "600111222");
        assert_eq!(call_buttons(CallState::Ringing).len(), 3);
        assert_eq!(call_buttons(CallState::Answered).len(), 1);
        assert!(call_buttons(CallState::Missed).is_empty());
        assert_eq!(call_action("HangUp"), Some(CallAction::HangUp));
        assert_eq!(call_action("Dance"), None);
    }
}
