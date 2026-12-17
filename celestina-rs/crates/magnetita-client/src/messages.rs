// language-contract: allow-non-english
// The code-word list and fixtures hold Spanish SMS text on purpose.

//! The phone's SMS as the app reads it: one snapshot of the conversation
//! list and the open thread, the Contactos / Códigos / Otros grouping,
//! one-time code extraction, contact photos and E.164 number display.

use base64::{
    alphabet,
    engine::{general_purpose::GeneralPurpose, DecodePaddingMode, GeneralPurposeConfig},
    Engine as _,
};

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

/// The fewest digits of a phone number a person can have; shorter codes
/// ("22374") are the short numbers businesses send from.
const MIN_PERSON_DIGITS: usize = 7;

/// Whether `address` is a dialable number, not an alphanumeric id or short code.
pub fn is_phone_number(address: &str) -> bool {
    let digits: Vec<char> = address
        .chars()
        .filter(|c| !matches!(c, '+' | ' ' | '-' | '(' | ')'))
        .collect();
    digits.len() >= MIN_PERSON_DIGITS && digits.iter().all(char::is_ascii_digit)
}

/// The tab group of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageGroup {
    Contact,
    Code,
    Other,
}

/// Code first (a bank that is also a contact still files its code under
/// Códigos), then contact, else Otros. `newest_body` is the newest message.
pub fn group(conv: &Conversation, newest_body: &str, contacts: &ContactIndex) -> MessageGroup {
    if extract_code(newest_body).is_some() {
        MessageGroup::Code
    } else if conv.addresses.iter().any(|a| contacts.lookup(a).is_some()) {
        MessageGroup::Contact
    } else {
        MessageGroup::Other
    }
}

/// Words that mark a number as a one-time code. Matched as whole words,
/// lowercase. A text with a number but none of these (an order id, or a
/// code message cut before its "código") stays out of Códigos.
const CODE_WORDS: &[&str] = &[
    "code",
    "codes",
    "verification",
    "otp",
    "pin",
    "passcode",
    "password",
    "security",
    "código",
    "codigo",
    "verificación",
    "verificacion",
    "clave",
    "contraseña",
    "contrasena",
    "seguridad",
];
/// How far (chars) a code word may sit from the number.
const CODE_WORD_REACH: usize = 40;
const CODE_DIGITS: std::ops::RangeInclusive<usize> = 4..=8;

/// The one-time code in `body`: the 4-8 digit group (spaces or hyphens
/// inside allowed, each part at least 3 digits so dates and phone numbers
/// do not pass) nearest to a code word. `None` when no code word is near.
pub fn extract_code(body: &str) -> Option<String> {
    let chars: Vec<char> = body.chars().flat_map(char::to_lowercase).collect();
    let words = code_word_spans(&chars);
    if words.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    for (start, end, digits) in number_spans(&chars) {
        let gap = words
            .iter()
            .map(|&(ws, we)| {
                if we <= start {
                    start - we
                } else {
                    ws.saturating_sub(end)
                }
            })
            .min()
            .unwrap_or(usize::MAX);
        if gap <= CODE_WORD_REACH && best.as_ref().is_none_or(|(g, _)| gap < *g) {
            best = Some((gap, digits));
        }
    }
    best.map(|(_, d)| d)
}

fn code_word_spans(chars: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_alphanumeric() {
            let start = i;
            while i < chars.len() && chars[i].is_alphanumeric() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if CODE_WORDS.contains(&word.as_str()) {
                out.push((start, i));
            }
        } else {
            i += 1;
        }
    }
    out
}

/// (start, end, digits) of each candidate code run, not glued to letters.
fn number_spans(chars: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_alphanumeric()) {
            i += 1;
            continue;
        }
        let start = i;
        let mut groups: Vec<usize> = Vec::new();
        loop {
            let g = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            groups.push(i - g);
            let joined = matches!(chars.get(i), Some(' ' | '-'))
                && chars.get(i + 1).is_some_and(char::is_ascii_digit);
            if joined {
                i += 1;
            } else {
                break;
            }
        }
        let total: usize = groups.iter().sum();
        let glued = chars.get(i).is_some_and(|c| c.is_alphanumeric());
        let parts_ok = groups.len() == 1 || groups.iter().all(|&g| g >= 3);
        if CODE_DIGITS.contains(&total) && parts_ok && !glued {
            let digits = chars[start..i]
                .iter()
                .filter(|c| c.is_ascii_digit())
                .collect();
            out.push((start, i, digits));
        }
    }
    out
}

/// A phone contact: its name and, when the vCard carried one, the JPEG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub photo: Option<Vec<u8>>,
}

/// Contacts by phone number, read from the phone's vCards.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContactIndex {
    entries: Vec<(String, Contact)>,
}

/// A vCard larger than this is skipped whole; a photo whose base64 is
/// larger is dropped (the name and numbers stay). The phone is untrusted.
const MAX_VCARD_BYTES: usize = 2 << 20;
const MAX_PHOTO_B64: usize = 512 << 10;

impl ContactIndex {
    /// One entry per `TEL` of every vCard that has an `FN`.
    pub fn from_vcards<S: AsRef<str>>(vcards: &[S]) -> ContactIndex {
        let mut entries = Vec::new();
        for vcard in vcards {
            let vcard = vcard.as_ref();
            if vcard.len() > MAX_VCARD_BYTES {
                continue;
            }
            if let Some((contact, numbers)) = parse_vcard(vcard) {
                for n in numbers {
                    entries.push((n, contact.clone()));
                }
            }
        }
        ContactIndex { entries }
    }

    /// The contact whose number is `address`: equal digits, or, when both
    /// have at least nine, equal last nine (the country code is what varies).
    pub fn lookup(&self, address: &str) -> Option<&Contact> {
        let digits = digits_of(address);
        if digits.is_empty() {
            return None;
        }
        self.entries
            .iter()
            .find(|(n, _)| same_line(n, &digits))
            .map(|(_, c)| c)
    }
}

fn digits_of(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn same_line(a: &str, b: &str) -> bool {
    const TAIL: usize = 9;
    a == b || (a.len() >= TAIL && b.len() >= TAIL && a[a.len() - TAIL..] == b[b.len() - TAIL..])
}

fn parse_vcard(vcard: &str) -> Option<(Contact, Vec<String>)> {
    let mut unfolded: Vec<String> = Vec::new();
    for raw in vcard.lines() {
        match (raw.strip_prefix([' ', '\t']), unfolded.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => unfolded.push(raw.to_owned()),
        }
    }
    let (mut name, mut photo, mut numbers) = (None, None, Vec::new());
    for line in &unfolded {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let property = key.split(';').next().unwrap_or("").to_ascii_uppercase();
        match property.as_str() {
            "FN" => name = Some(value.trim().to_owned()).filter(|n| !n.is_empty()),
            "TEL" => {
                let d = digits_of(value);
                if !d.is_empty() {
                    numbers.push(d);
                }
            }
            "PHOTO" if photo.is_none() => photo = decode_photo(value),
            _ => {}
        }
    }
    name.map(|name| (Contact { name, photo }, numbers))
}

/// The JPEG bytes of a vCard `PHOTO` value (bare base64 or a data URI);
/// anything that is not base64 JPEG, or too big, is `None`.
fn decode_photo(value: &str) -> Option<Vec<u8>> {
    let b64 = value.split_once("base64,").map_or(value, |(_, rest)| rest);
    if b64.len() > MAX_PHOTO_B64 {
        return None;
    }
    let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
    let engine = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let bytes = engine.decode(clean).ok()?;
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(bytes)
}

/// `raw` as E.164 with spaces: "+14378984557" -> "+1 437 898 4557". Numbers
/// without a `+`, with an unknown country or an unexpected length come back
/// as they were.
pub fn format_number(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix('+') else {
        return raw.to_owned();
    };
    let digits = digits_of(rest);
    let layout: Option<(&str, &[usize])> = [
        ("1", &[3, 3, 4][..]),
        ("34", &[3, 2, 2, 2]),
        ("33", &[1, 2, 2, 2, 2]),
        ("44", &[4, 6]),
    ]
    .into_iter()
    .find(|(cc, _)| digits.starts_with(cc));
    let Some((cc, parts)) = layout else {
        return raw.to_owned();
    };
    let national = &digits[cc.len()..];
    if national.len() != parts.iter().sum::<usize>() {
        return raw.to_owned();
    }
    let mut out = format!("+{cc}");
    let mut at = 0;
    for p in parts {
        out.push(' ');
        out.push_str(&national[at..at + p]);
        at += p;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(addresses: &[&str]) -> Conversation {
        Conversation {
            thread: 1,
            label: String::new(),
            addresses: addresses.iter().map(|a| (*a).to_owned()).collect(),
            snippet: String::new(),
            timestamp: 0,
            unread: 0,
        }
    }

    fn vcard(name: &str, tel: &str) -> String {
        format!("BEGIN:VCARD\r\nVERSION:3.0\r\nFN:{name}\r\nTEL;TYPE=CELL:{tel}\r\nEND:VCARD\r\n")
    }

    #[test]
    fn messages_group_board_examples_are_codes() {
        let none = ContactIndex::default();
        for (from, body, code) in [
            (
                "+1 734 555 0142",
                "Your Michigan Eye Institute check-in verification code: 281600.",
                "281600",
            ),
            (
                "+1 833 555 0199",
                "Tu código de verificación es 438446. NUNCA te llamaremos…",
                "438446",
            ),
            (
                "+1 415 555 0110",
                "985082 is your Gusto verification code.",
                "985082",
            ),
        ] {
            assert_eq!(
                group(&conv(&[from]), body, &none),
                MessageGroup::Code,
                "{body}"
            );
            assert_eq!(extract_code(body).as_deref(), Some(code), "{body}");
        }
    }

    // The board shows only "268438. ¿No lo solicitaste? Toca para rechazar"
    // for Amazon: no code word in the text we hold, so it is Otros.
    #[test]
    fn messages_group_number_without_code_word_is_other() {
        let body = "268438. ¿No lo solicitaste? Toca para rechazar";
        assert_eq!(extract_code(body), None);
        assert_eq!(
            group(&conv(&["+1 206 555 0100"]), body, &ContactIndex::default()),
            MessageGroup::Other
        );
        assert_eq!(extract_code("Order #48213 shipped"), None);
    }

    #[test]
    fn messages_group_code_beats_contact_and_contact_beats_other() {
        let idx = ContactIndex::from_vcards(&[vcard("Marta Ruiz", "+34 612 48 31 07")]);
        let c = conv(&["+34612483107"]);
        assert_eq!(group(&c, "Hola", &idx), MessageGroup::Contact);
        assert_eq!(group(&c, "Your code is 123456", &idx), MessageGroup::Code);
        assert_eq!(group(&conv(&["BBVA"]), "Hola", &idx), MessageGroup::Other);
    }

    #[test]
    fn messages_extract_code_picks_the_number_next_to_the_word() {
        assert_eq!(
            extract_code("Order 99120 paid. Your verification code is 4821.").as_deref(),
            Some("4821")
        );
        assert_eq!(extract_code("Code: 123-456").as_deref(), Some("123456"));
        assert_eq!(extract_code("OTP 12 34 is wrong").as_deref(), None);
        assert_eq!(extract_code("Your code is 123456789").as_deref(), None);
        assert_eq!(extract_code("Your code 2026-12-17").as_deref(), None);
        assert_eq!(extract_code("Your code is 123").as_deref(), None);
        assert_eq!(
            extract_code("Call +1 437 898 4557 for your code").as_deref(),
            None
        );
    }

    #[test]
    fn messages_contact_match_with_and_without_prefix() {
        let idx = ContactIndex::from_vcards(&[
            vcard("Ana", "734 555 0142"),
            vcard("Luis", "+1 206 555 0100"),
            vcard("Corto", "22374"),
        ]);
        assert_eq!(
            idx.lookup("+1 734 555 0142").map(|c| c.name.as_str()),
            Some("Ana")
        );
        assert_eq!(
            idx.lookup("2065550100").map(|c| c.name.as_str()),
            Some("Luis")
        );
        assert_eq!(idx.lookup("22374").map(|c| c.name.as_str()), Some("Corto"));
        assert!(idx.lookup("+1 734 555 0143").is_none());
        assert!(idx.lookup("BBVA").is_none());
        assert!(idx.lookup("4").is_none());
    }

    #[test]
    fn messages_vcard_photo_is_decoded_bounded_and_checked() {
        // FF D8 FF E0 -> "/9j/4A=="
        let ok =
            "BEGIN:VCARD\nFN:Ana\nTEL:111222333\nPHOTO;ENCODING=b;TYPE=JPEG:/9j/\n 4A==\nEND:VCARD";
        let idx = ContactIndex::from_vcards(&[ok]);
        assert_eq!(
            idx.lookup("111222333").and_then(|c| c.photo.clone()),
            Some(vec![0xFF, 0xD8, 0xFF, 0xE0])
        );
        let not_jpeg = "FN:A\nTEL:111222333\nPHOTO;ENCODING=b:aGVsbG8=\n";
        assert_eq!(
            ContactIndex::from_vcards(&[not_jpeg])
                .lookup("111222333")
                .unwrap()
                .photo,
            None
        );
        let huge = format!(
            "FN:A\nTEL:111222333\nPHOTO;ENCODING=b:{}\n",
            "A".repeat(MAX_PHOTO_B64 + 4)
        );
        let c = ContactIndex::from_vcards(&[huge]);
        assert_eq!(c.lookup("111222333").unwrap().photo, None);
        let junk = "FN:A\nTEL:111222333\nPHOTO;ENCODING=b:!!!notbase64\n";
        assert_eq!(
            ContactIndex::from_vcards(&[junk])
                .lookup("111222333")
                .unwrap()
                .photo,
            None
        );
        assert!(ContactIndex::from_vcards(&["TEL:123456789"])
            .lookup("123456789")
            .is_none());
    }

    #[test]
    fn messages_format_number_e164_groups() {
        assert_eq!(format_number("+14378984557"), "+1 437 898 4557");
        assert_eq!(format_number("+1 (437) 898-4557"), "+1 437 898 4557");
        assert_eq!(format_number("+34612483107"), "+34 612 48 31 07");
        assert_eq!(format_number("+33674725390"), "+33 6 74 72 53 90");
        assert_eq!(format_number("+81312345678"), "+81312345678");
        assert_eq!(format_number("612483107"), "612483107");
        assert_eq!(format_number("BBVA"), "BBVA");
        assert_eq!(format_number("+1 23"), "+1 23");
    }

    #[test]
    fn messages_phone_number_shapes() {
        assert!(is_phone_number("+34 612 48 31 07"));
        assert!(is_phone_number("(612) 483-107"));
        assert!(!is_phone_number("BBVA1234567"));
        assert!(!is_phone_number("22374"));
    }
}
