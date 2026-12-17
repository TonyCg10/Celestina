//! Messages list model: Contacts/Codes/Other tabs, one described row per
//! conversation, search, day buckets, row time and avatar initials. Pure,
//! with "now" and the zone offset injected.

use magnetita_client::{
    devices::Conversation,
    messages::{extract_code, format_number, group, is_phone_number, ContactIndex, MessageGroup},
};

use crate::copy;

const MS_PER_DAY: i64 = 86_400_000;
/// Rows from yesterday back to this many days ago are "this week".
const WEEK_DAYS: i64 = 6;
/// A search with fewer digits than this does not match numbers by digits.
const MIN_SEARCH_DIGITS: usize = 3;

/// Which tab a conversation lives in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Contacts,
    Codes,
    Other,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Contacts, Tab::Codes, Tab::Other];

    pub const fn of(group: MessageGroup) -> Tab {
        match group {
            MessageGroup::Contact => Tab::Contacts,
            MessageGroup::Code => Tab::Codes,
            MessageGroup::Other => Tab::Other,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Tab::Contacts => 0,
            Tab::Codes => 1,
            Tab::Other => 2,
        }
    }

    /// Whether the tab shows its unread count.
    pub const fn counts(self) -> bool {
        !matches!(self, Tab::Other)
    }
}

/// What a conversation's row shows, worked out once per list or index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub group: MessageGroup,
    /// The contact's name, else the formatted number or sender id; never empty.
    pub title: String,
    /// The formatted number when the title is a name; else empty.
    pub number: String,
    /// "Grupo", or where an unknown number is from; empty for none.
    pub tag: String,
    /// The digits of a one-time code in the newest message.
    pub code: Option<String>,
    /// The first address of the conversation that is a contact.
    pub contact_address: Option<String>,
    /// Lowercase text the search looks in.
    haystack: String,
    /// The digits of the addresses.
    digits: String,
}

fn digits_of(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// A number written for reading; a sender id as it is.
fn shown_address(address: &str) -> String {
    if is_phone_number(address) {
        format_number(address)
    } else {
        address.trim().to_owned()
    }
}

/// How `conversation` shows against the phone's `contacts`.
pub fn describe(conversation: &Conversation, contacts: &ContactIndex) -> Row {
    let group = group(conversation, &conversation.snippet, contacts);
    let addresses = &conversation.addresses;
    let found: Vec<_> = addresses.iter().map(|a| contacts.lookup(a)).collect();
    let contact_address = addresses
        .iter()
        .zip(&found)
        .find(|(_, contact)| contact.is_some())
        .map(|(address, _)| address.clone());
    let label = conversation.label.trim();
    let names: Vec<String> = addresses
        .iter()
        .zip(&found)
        .map(|(address, contact)| match contact {
            Some(contact) => contact.name.clone(),
            None if addresses.len() == 1 && !label.is_empty() && !is_phone_number(label) => {
                label.to_owned()
            }
            None => shown_address(address),
        })
        .filter(|name| !name.is_empty())
        .collect();
    let title = if names.is_empty() {
        if label.is_empty() {
            copy::messages::UNKNOWN.to_owned()
        } else {
            shown_address(label)
        }
    } else {
        names.join(", ")
    };
    let single = (addresses.len() == 1).then(|| addresses[0].as_str());
    let number = single
        .filter(|address| is_phone_number(address))
        .map(format_number)
        .filter(|number| *number != title)
        .unwrap_or_default();
    let tag = match single {
        _ if addresses.len() > 1 => copy::messages::GROUP.to_owned(),
        Some(address) if found[0].is_none() && is_phone_number(address) => {
            copy::messages::unknown_from(copy::messages::country(&format_number(address)))
        }
        _ => String::new(),
    };
    let code = (group == MessageGroup::Code)
        .then(|| extract_code(&conversation.snippet))
        .flatten();
    let digits: String = addresses
        .iter()
        .map(|a| digits_of(a))
        .collect::<Vec<_>>()
        .join(" ");
    let haystack = format!(
        "{} {} {}",
        title.to_lowercase(),
        addresses.join(" ").to_lowercase(),
        conversation.snippet.to_lowercase()
    );
    Row {
        group,
        title,
        number,
        tag,
        code,
        contact_address,
        haystack,
        digits,
    }
}

impl Row {
    /// Whether the search `query` finds this row: its words in the title,
    /// the addresses or the text, or its digits in a number.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let digits = digits_of(&query);
        self.haystack.contains(&query)
            || (digits.len() >= MIN_SEARCH_DIGITS && self.digits.contains(&digits))
    }
}

/// A code's digits as they read best: `281 600`, `1234 5678`.
pub fn display_code(digits: &str) -> String {
    let half = digits.len() / 2;
    match digits.len() {
        6 | 8 => format!("{} {}", &digits[..half], &digits[half..]),
        _ => digits.to_owned(),
    }
}

/// The unread messages of the conversations in `tab`.
pub fn unread_in(conversations: &[Conversation], rows: &[Row], tab: Tab) -> u32 {
    conversations
        .iter()
        .zip(rows)
        .filter(|(_, row)| Tab::of(row.group) == tab)
        .map(|(c, _)| c.unread)
        .sum()
}

/// A moment and the zone's offset at it: what "today" means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub now_ms: i64,
    /// Seconds east of UTC.
    pub offset_secs: i64,
}

impl Clock {
    /// The system clock and zone; the offset at now serves every row, so a
    /// row across a DST change may sit an hour off its midnight.
    pub fn system() -> Clock {
        let now = chrono::Local::now();
        Clock {
            now_ms: now.timestamp_millis(),
            offset_secs: i64::from(now.offset().local_minus_utc()),
        }
    }

    fn local_secs(self, ts_ms: i64) -> i64 {
        ts_ms.div_euclid(1000) + self.offset_secs
    }

    /// Days since 1970-01-01 of the local date of `ts_ms`.
    fn day(self, ts_ms: i64) -> i64 {
        self.local_secs(ts_ms).div_euclid(86_400)
    }

    /// The first millisecond after the local day of `now_ms`.
    pub fn day_end_ms(self) -> i64 {
        ((self.day(self.now_ms) + 1) * 86_400 - self.offset_secs) * 1000
    }

    /// The timestamp of `hour:minute` local, `days_ago` days before today.
    pub fn local_time(self, days_ago: i64, hour: i64, minute: i64) -> u64 {
        let midnight = (self.day(self.now_ms) * 86_400 - self.offset_secs) * 1000;
        let ms = midnight - days_ago * MS_PER_DAY + (hour * 3600 + minute * 60) * 1000;
        u64::try_from(ms).unwrap_or(0)
    }

    fn days_ago(self, timestamp: u64) -> i64 {
        let ts = i64::try_from(timestamp).unwrap_or(0);
        self.day(self.now_ms) - self.day(ts)
    }
}

/// A separator of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bucket {
    Today,
    /// Only the call history separates yesterday; [`bucket`] never returns it.
    Yesterday,
    ThisWeek,
    Before,
}

impl Bucket {
    pub const fn title(self) -> &'static str {
        match self {
            Bucket::Today => copy::messages::TODAY,
            Bucket::Yesterday => copy::messages::YESTERDAY_HEADER,
            Bucket::ThisWeek => copy::messages::THIS_WEEK,
            Bucket::Before => copy::messages::BEFORE,
        }
    }
}

/// The bucket of a conversation last active at `timestamp` (ms); a time
/// ahead of now is today.
pub fn bucket(timestamp: u64, clock: Clock) -> Bucket {
    match clock.days_ago(timestamp) {
        d if d <= 0 => Bucket::Today,
        d if d <= WEEK_DAYS => Bucket::ThisWeek,
        _ => Bucket::Before,
    }
}

/// One line of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Header(Bucket),
    /// An index into the conversations given to [`layout`].
    Row(usize),
}

/// The conversations of `tab` that match `query`, newest first, each bucket
/// under its header.
pub fn layout(
    conversations: &[Conversation],
    rows: &[Row],
    tab: Tab,
    query: &str,
    clock: Clock,
) -> Vec<Entry> {
    let mut shown: Vec<usize> = (0..conversations.len().min(rows.len()))
        .filter(|&i| Tab::of(rows[i].group) == tab && rows[i].matches(query))
        .collect();
    shown.sort_by_key(|&i| std::cmp::Reverse(conversations[i].timestamp));
    let mut out = Vec::with_capacity(shown.len() + 3);
    let mut last = None;
    for i in shown {
        let b = bucket(conversations[i].timestamp, clock);
        if last != Some(b) {
            out.push(Entry::Header(b));
            last = Some(b);
        }
        out.push(Entry::Row(i));
    }
    out
}

/// Like [`bucket`], with yesterday apart.
pub fn day_bucket(timestamp: u64, clock: Clock) -> Bucket {
    match bucket(timestamp, clock) {
        Bucket::ThisWeek if clock.days_ago(timestamp) == 1 => Bucket::Yesterday,
        other => other,
    }
}

/// The local `hh:mm` of `timestamp`.
pub fn clock_time(timestamp: u64, clock: Clock) -> String {
    let ts = i64::try_from(timestamp).unwrap_or(0);
    let secs = clock.local_secs(ts).rem_euclid(86_400);
    format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

/// The clock time today, the word for yesterday, a short weekday within
/// the week, else the day and the short month.
pub fn time_label(timestamp: u64, clock: Clock) -> String {
    let days_ago = clock.days_ago(timestamp);
    let ts = i64::try_from(timestamp).unwrap_or(0);
    let day = clock.day(ts);
    match days_ago {
        d if d <= 0 => clock_time(timestamp, clock),
        1 => copy::messages::YESTERDAY.to_owned(),
        d if d <= WEEK_DAYS => {
            let weekday = usize::try_from((day + 4).rem_euclid(7)).unwrap_or(0);
            copy::messages::WEEKDAYS[weekday].to_owned()
        }
        _ => {
            let (_, month, date) = civil(day);
            let month = copy::messages::MONTHS[(month as usize - 1).min(11)];
            format!("{date} {month}")
        }
    }
}

/// (year, month 1-12, day) of days since 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let date = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, date)
}

/// The first letters of the first two words that start with a letter; "#"
/// when the label has none (a bare number).
pub fn initials(label: &str) -> String {
    let letters: String = label
        .split_whitespace()
        .filter_map(|word| word.chars().next().filter(|c| c.is_alphabetic()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() {
        "#".to_owned()
    } else {
        letters
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2026-12-17 12:00 in a zone two hours east (a Thursday).
    const OFFSET: i64 = 7200;
    fn clock() -> Clock {
        Clock {
            now_ms: 1_797_501_600_000,
            offset_secs: OFFSET,
        }
    }

    fn convo(address: &str, snippet: &str, timestamp: u64) -> Conversation {
        Conversation {
            thread: timestamp,
            label: String::new(),
            addresses: vec![address.to_owned()],
            snippet: snippet.to_owned(),
            timestamp,
            unread: 1,
        }
    }

    fn book() -> ContactIndex {
        ContactIndex::from_vcards(&["BEGIN:VCARD\nFN:Ana Ruiz\nTEL:+34 600 111 222\nEND:VCARD"])
    }

    fn rows(list: &[Conversation]) -> Vec<Row> {
        list.iter().map(|c| describe(c, &book())).collect()
    }

    #[test]
    fn messages_tabs_buckets_follow_local_days() {
        let c = clock();
        // Local midnight just passed: a message a minute before is yesterday
        // even though it is the same UTC day.
        let midnight = c.local_time(0, 0, 0);
        assert_eq!(bucket(midnight, c), Bucket::Today);
        assert_eq!(bucket(midnight - 60_000, c), Bucket::ThisWeek);
        assert_eq!(day_bucket(midnight - 60_000, c), Bucket::Yesterday);
        assert_eq!(day_bucket(c.local_time(2, 8, 0), c), Bucket::ThisWeek);
        assert_eq!(bucket(c.local_time(6, 0, 1), c), Bucket::ThisWeek);
        assert_eq!(bucket(c.local_time(7, 23, 59), c), Bucket::Before);
        assert_eq!(bucket(c.now_ms as u64 + 3_600_000, c), Bucket::Today);
    }

    #[test]
    fn messages_tabs_time_labels() {
        let c = clock();
        assert_eq!(time_label(c.local_time(0, 10, 44), c), "10:44");
        assert_eq!(clock_time(c.local_time(1, 19, 41), c), "19:41");
        assert_eq!(
            time_label(c.local_time(1, 23, 59), c),
            copy::messages::YESTERDAY
        );
        // 2026-12-17 is a Thursday: two days back is Tuesday.
        assert_eq!(
            time_label(c.local_time(2, 8, 0), c),
            copy::messages::WEEKDAYS[2]
        );
        assert_eq!(
            time_label(c.local_time(3, 8, 0), c),
            copy::messages::WEEKDAYS[1]
        );
        assert_eq!(
            time_label(c.local_time(5, 8, 0), c),
            copy::messages::WEEKDAYS[6]
        );
        assert_eq!(
            time_label(c.local_time(4, 8, 0), c),
            copy::messages::WEEKDAYS[0]
        );
        assert_eq!(
            time_label(c.local_time(7, 8, 0), c),
            format!("10 {}", copy::messages::MONTHS[11])
        );
        assert_eq!(
            time_label(c.local_time(15, 8, 0), c),
            format!("2 {}", copy::messages::MONTHS[11])
        );
    }

    #[test]
    fn messages_tabs_split_contacts_codes_and_other() {
        let c = clock();
        let list = vec![
            convo(
                "BANK",
                "Your verification code is 482913",
                c.local_time(0, 10, 12),
            ),
            convo("+34600111222", "Hello", c.local_time(3, 9, 0)),
            convo("+34600111222", "Your code: 123456", c.local_time(0, 10, 44)),
            convo("+33674725390", "Hello", c.local_time(12, 9, 0)),
        ];
        let rows = rows(&list);
        let groups: Vec<_> = rows.iter().map(|r| Tab::of(r.group)).collect();
        assert_eq!(groups, [Tab::Codes, Tab::Contacts, Tab::Codes, Tab::Other]);
        assert_eq!(
            layout(&list, &rows, Tab::Codes, "", c),
            [Entry::Header(Bucket::Today), Entry::Row(2), Entry::Row(0)]
        );
        assert_eq!(
            layout(&list, &rows, Tab::Contacts, "", c),
            [Entry::Header(Bucket::ThisWeek), Entry::Row(1)]
        );
        assert_eq!(
            layout(&list, &rows, Tab::Other, "", c),
            [Entry::Header(Bucket::Before), Entry::Row(3)]
        );
    }

    #[test]
    fn messages_tabs_unread_counts_per_tab() {
        let c = clock();
        let mut list = vec![
            convo(
                "BANK",
                "Your verification code is 482913",
                c.local_time(0, 10, 12),
            ),
            convo("+34600111222", "Hello", c.local_time(0, 9, 0)),
        ];
        list[1].unread = 2;
        let rows = rows(&list);
        assert_eq!(unread_in(&list, &rows, Tab::Contacts), 2);
        assert_eq!(unread_in(&list, &rows, Tab::Codes), 1);
        assert_eq!(unread_in(&list, &rows, Tab::Other), 0);
        assert!(Tab::Contacts.counts() && Tab::Codes.counts() && !Tab::Other.counts());
    }

    #[test]
    fn a_row_is_titled_by_its_contact_else_its_number_and_never_empty() {
        let c = clock();
        let known = describe(&convo("+34600111222", "Hello", 1), &book());
        assert_eq!(known.title, "Ana Ruiz");
        assert_eq!(known.number, "+34 600 11 12 22");
        assert!(known.tag.is_empty());
        let stranger = describe(&convo("+14378984557", "Hello", 1), &book());
        assert_eq!(stranger.title, "+1 437 898 4557");
        assert!(stranger.number.is_empty());
        assert_eq!(stranger.tag, copy::messages::UNKNOWN);
        let french = describe(&convo("+33674725390", "Hello", 1), &book());
        assert_eq!(french.tag, copy::messages::unknown_from(Some("Francia")));
        let sender = describe(&convo("BANK", "Hello", 1), &book());
        assert_eq!((sender.title.as_str(), sender.tag.as_str()), ("BANK", ""));
        let mut nameless = convo("", "Hello", c.local_time(0, 9, 0));
        nameless.addresses.clear();
        assert_eq!(describe(&nameless, &book()).title, copy::messages::UNKNOWN);
        let mut group = convo("+34600111222", "Hello", 1);
        group.addresses.push("+34600999888".to_owned());
        let group = describe(&group, &book());
        assert_eq!(group.title, "Ana Ruiz, +34 600 99 98 88");
        assert_eq!(group.tag, copy::messages::GROUP);
    }

    #[test]
    fn a_code_row_carries_the_digits_to_copy() {
        let row = describe(
            &convo("BANK", "Your verification code: 281 600", 1),
            &book(),
        );
        assert_eq!(row.code.as_deref(), Some("281600"));
        assert_eq!(display_code("281600"), "281 600");
        assert_eq!(display_code("12345678"), "1234 5678");
        assert_eq!(display_code("4821"), "4821");
        assert_eq!(
            describe(&convo("BANK", "Hello 281600", 1), &book()).code,
            None
        );
    }

    #[test]
    fn search_finds_names_numbers_digits_and_text() {
        let row = describe(&convo("+34600111222", "See you at eight", 1), &book());
        for query in [
            "ana",
            "RUIZ",
            "see you",
            "600111",
            "+34 600 111",
            "600-111-222",
        ] {
            assert!(row.matches(query), "{query}");
        }
        for query in ["zzz", "60011199"] {
            assert!(!row.matches(query), "{query}");
        }
        assert!(row.matches(""));
        assert!(row.matches("  "));
    }

    #[test]
    fn search_filters_every_tab() {
        let c = clock();
        let list = vec![
            convo(
                "BANK",
                "Your verification code is 482913",
                c.local_time(0, 10, 12),
            ),
            convo("+34600111222", "Hello there", c.local_time(0, 9, 0)),
            convo("+33674725390", "Hello again", c.local_time(0, 8, 0)),
        ];
        let rows = rows(&list);
        for tab in Tab::ALL {
            let hits = layout(&list, &rows, tab, "hello", c);
            let all = layout(&list, &rows, tab, "", c);
            assert!(hits.len() <= all.len(), "{tab:?}");
        }
        assert_eq!(layout(&list, &rows, Tab::Codes, "hello", c), []);
        assert_eq!(
            layout(&list, &rows, Tab::Contacts, "hello", c),
            [Entry::Header(Bucket::Today), Entry::Row(1)]
        );
    }

    #[test]
    fn messages_tabs_initials() {
        assert_eq!(initials("Ana Ruiz"), "AR");
        assert_eq!(initials("Group · Climbing"), "GC");
        assert_eq!(initials("Pap\u{e1}"), "P");
        assert_eq!(initials("+34 612 48 31 07"), "#");
        assert_eq!(initials("\u{e1}lvaro soto p\u{e9}rez"), "\u{c1}S");
    }
}
