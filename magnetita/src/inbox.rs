//! Mensajes list model: people/automated tabs, day buckets, row time and
//! avatar initials. Pure, with "now" and the zone offset injected.

use magnetita_client::{
    devices::Conversation,
    messages::{sender_kind, SenderKind},
};

use crate::copy;

const MS_PER_DAY: i64 = 86_400_000;
/// Rows from yesterday back to this many days ago are "this week".
const WEEK_DAYS: i64 = 6;

/// Which tab a conversation lives in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    People,
    Automated,
}

impl Tab {
    pub const ALL: [Tab; 2] = [Tab::People, Tab::Automated];

    pub fn of(conversation: &Conversation) -> Tab {
        match sender_kind(&conversation.addresses) {
            SenderKind::Person => Tab::People,
            SenderKind::Automated => Tab::Automated,
        }
    }

    pub const fn index(self) -> usize {
        match self {
            Tab::People => 0,
            Tab::Automated => 1,
        }
    }
}

/// The unread messages of the conversations in `tab`.
pub fn unread_in(conversations: &[Conversation], tab: Tab) -> u32 {
    conversations
        .iter()
        .filter(|c| Tab::of(c) == tab)
        .map(|c| c.unread)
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
    ThisWeek,
    Before,
}

impl Bucket {
    pub const fn title(self) -> &'static str {
        match self {
            Bucket::Today => copy::messages::TODAY,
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

/// The conversations of `tab`, newest first, each bucket under its header.
pub fn layout(conversations: &[Conversation], tab: Tab, clock: Clock) -> Vec<Entry> {
    let mut shown: Vec<usize> = (0..conversations.len())
        .filter(|&i| Tab::of(&conversations[i]) == tab)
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

/// The clock time today, the word for yesterday, a short weekday within
/// the week, else the day and the short month.
pub fn time_label(timestamp: u64, clock: Clock) -> String {
    let days_ago = clock.days_ago(timestamp);
    let ts = i64::try_from(timestamp).unwrap_or(0);
    let day = clock.day(ts);
    match days_ago {
        d if d <= 0 => {
            let secs = clock.local_secs(ts).rem_euclid(86_400);
            format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
        }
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

    fn convo(address: &str, timestamp: u64) -> Conversation {
        Conversation {
            thread: timestamp,
            label: address.to_owned(),
            addresses: vec![address.to_owned()],
            snippet: String::new(),
            timestamp,
            unread: 1,
        }
    }

    #[test]
    fn messages_tabs_buckets_follow_local_days() {
        let c = clock();
        // Local midnight just passed: a message a minute before is yesterday
        // even though it is the same UTC day.
        let midnight = c.local_time(0, 0, 0);
        assert_eq!(bucket(midnight, c), Bucket::Today);
        assert_eq!(bucket(midnight - 60_000, c), Bucket::ThisWeek);
        assert_eq!(bucket(c.local_time(6, 0, 1), c), Bucket::ThisWeek);
        assert_eq!(bucket(c.local_time(7, 23, 59), c), Bucket::Before);
        assert_eq!(bucket(c.now_ms as u64 + 3_600_000, c), Bucket::Today);
    }

    #[test]
    fn messages_tabs_time_labels() {
        let c = clock();
        assert_eq!(time_label(c.local_time(0, 10, 44), c), "10:44");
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
    fn messages_tabs_layout_is_newest_first_under_headers() {
        let c = clock();
        let list = vec![
            convo("BBVA", c.local_time(0, 10, 12)),
            convo("+34600000001", c.local_time(3, 9, 0)),
            convo("+34600000002", c.local_time(0, 10, 44)),
            convo("+34600000003", c.local_time(12, 9, 0)),
        ];
        assert_eq!(
            layout(&list, Tab::People, c),
            [
                Entry::Header(Bucket::Today),
                Entry::Row(2),
                Entry::Header(Bucket::ThisWeek),
                Entry::Row(1),
                Entry::Header(Bucket::Before),
                Entry::Row(3),
            ]
        );
        assert_eq!(
            layout(&list, Tab::Automated, c),
            [Entry::Header(Bucket::Today), Entry::Row(0)]
        );
    }

    #[test]
    fn messages_tabs_unread_counts_per_tab() {
        let c = clock();
        let mut list = vec![
            convo("BBVA", c.local_time(0, 10, 12)),
            convo("+34600000001", c.local_time(0, 9, 0)),
        ];
        list[1].unread = 2;
        assert_eq!(unread_in(&list, Tab::People), 2);
        assert_eq!(unread_in(&list, Tab::Automated), 1);
    }

    #[test]
    fn messages_tabs_initials() {
        assert_eq!(initials("Marta Ruiz"), "MR");
        assert_eq!(initials("Grupo · Escalada"), "GE");
        assert_eq!(initials("Pap\u{e1}"), "P");
        assert_eq!(initials("+34 612 48 31 07"), "#");
        assert_eq!(initials("\u{e1}lvaro soto p\u{e9}rez"), "\u{c1}S");
    }
}
