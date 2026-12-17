//! The phone's SMS as the app reads it: one snapshot of the conversation
//! list and the open thread.

use crate::devices::{self, Conversation, Message};

/// What the messages page shows; equal snapshots change nothing on screen.
#[derive(Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub conversations: Vec<Conversation>,
    pub thread: Option<(u64, Vec<Message>)>,
}

/// Reads the conversations and, when `open_thread` is set, that thread; a
/// thread that fails to read shows empty. Blocks: run it off the GUI thread.
pub fn read_snapshot(device: &str, open_thread: Option<u64>) -> Result<Snapshot, String> {
    let conversations = devices::sms_conversations(device);
    let thread = open_thread.map(|t| (t, devices::sms_thread(device, t).unwrap_or_default()));
    conversations.map(|conversations| Snapshot {
        conversations,
        thread,
    })
}

/// Who a conversation is with, as far as its addresses tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderKind {
    Person,
    Automated,
}

/// The fewest digits of a phone number a person can have; shorter codes
/// ("22374") are the short numbers businesses send from.
const MIN_PERSON_DIGITS: usize = 7;

/// A conversation with any address that is a phone number is with a person;
/// one whose addresses are all alphanumeric sender ids or short codes is
/// automated. No addresses at all counts as a person: a thread the phone
/// could not describe is never hidden in the other tab.
pub fn sender_kind(addresses: &[String]) -> SenderKind {
    if addresses.is_empty() || addresses.iter().any(|a| is_phone_number(a)) {
        SenderKind::Person
    } else {
        SenderKind::Automated
    }
}

fn is_phone_number(address: &str) -> bool {
    let digits: Vec<char> = address
        .chars()
        .filter(|c| !matches!(c, '+' | ' ' | '-' | '(' | ')'))
        .collect();
    digits.len() >= MIN_PERSON_DIGITS && digits.iter().all(char::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(addresses: &[&str]) -> SenderKind {
        let owned: Vec<String> = addresses.iter().map(|a| (*a).to_owned()).collect();
        sender_kind(&owned)
    }

    #[test]
    fn sender_kind_formatted_number_is_a_person() {
        assert_eq!(kind(&["+34 612 48 31 07"]), SenderKind::Person);
        assert_eq!(kind(&["(612) 483-107"]), SenderKind::Person);
    }

    #[test]
    fn sender_kind_alphanumeric_id_is_automated() {
        assert_eq!(kind(&["BBVA"]), SenderKind::Automated);
        assert_eq!(kind(&["BBVA1234567"]), SenderKind::Automated);
    }

    #[test]
    fn sender_kind_short_code_is_automated() {
        assert_eq!(kind(&["22374"]), SenderKind::Automated);
        assert_eq!(kind(&["123456"]), SenderKind::Automated);
    }

    #[test]
    fn sender_kind_any_number_makes_a_person() {
        assert_eq!(kind(&["+34600000000", "BBVA"]), SenderKind::Person);
    }

    #[test]
    fn sender_kind_without_addresses_is_a_person() {
        assert_eq!(kind(&[]), SenderKind::Person);
    }
}
