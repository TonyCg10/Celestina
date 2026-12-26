//! Arch news (RSS feed items newer than the last upgrade) and the reboot
//! notice rule (kernel, systemd, mesa, nvidia, glibc).

use celestina_core::text::bounded;
use quick_xml::events::Event;
use quick_xml::Reader;

/// Largest feed read; the text comes from the network.
const MAX_FEED: usize = 1024 * 1024;
const MAX_ITEMS: usize = 100;
const TITLE_LIMIT: usize = 200;
const LINK_LIMIT: usize = 500;

/// One news entry. `published` is Unix seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewsItem {
    pub title: String,
    pub link: String,
    pub published: i64,
}

/// Reads the `<item>` elements of an RSS 2.0 feed. Items without a title, a
/// link or a readable date are dropped; a feed that stops parsing keeps the
/// items read so far.
#[must_use]
pub fn parse_rss(xml: &str) -> Vec<NewsItem> {
    let xml = &xml[..floor_boundary(xml, MAX_FEED)];
    let mut reader = Reader::from_str(xml);
    let mut items = Vec::new();
    let mut in_item = false;
    let mut field: Option<Field> = None;
    let (mut title, mut link, mut date) = (String::new(), String::new(), String::new());
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"item" => {
                    in_item = true;
                    title.clear();
                    link.clear();
                    date.clear();
                }
                b"title" if in_item => field = Some(Field::Title),
                b"link" if in_item => field = Some(Field::Link),
                b"pubDate" if in_item => field = Some(Field::Date),
                _ => field = None,
            },
            Ok(Event::End(e)) => {
                field = None;
                if e.name().as_ref() == b"item" {
                    in_item = false;
                    if let Some(item) = finish(&title, &link, &date) {
                        items.push(item);
                        if items.len() >= MAX_ITEMS {
                            break;
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                if let (Some(f), Ok(text)) = (field, t.decode()) {
                    append(f, &text, &mut title, &mut link, &mut date);
                }
            }
            Ok(Event::CData(t)) => {
                if let (Some(f), Ok(text)) = (field, t.decode()) {
                    append(f, &text, &mut title, &mut link, &mut date);
                }
            }
            Ok(Event::GeneralRef(r)) => {
                let resolved = match r.resolve_char_ref() {
                    Ok(Some(c)) => Some(c.to_string()),
                    _ => r
                        .decode()
                        .ok()
                        .and_then(|name| predefined(&name))
                        .map(str::to_owned),
                };
                if let (Some(f), Some(text)) = (field, resolved) {
                    append(f, &text, &mut title, &mut link, &mut date);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    items
}

#[derive(Clone, Copy)]
enum Field {
    Title,
    Link,
    Date,
}

fn append(field: Field, text: &str, title: &mut String, link: &mut String, date: &mut String) {
    let (target, limit) = match field {
        Field::Title => (title, TITLE_LIMIT),
        Field::Link => (link, LINK_LIMIT),
        Field::Date => (date, 64),
    };
    if target.len() < limit {
        target.push_str(text);
    }
}

fn predefined(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        _ => return None,
    })
}

fn finish(title: &str, link: &str, date: &str) -> Option<NewsItem> {
    let (title, link) = (title.trim(), link.trim());
    // Only web links are ever offered to "Leer".
    if title.is_empty() || !(link.starts_with("https://") || link.starts_with("http://")) {
        return None;
    }
    Some(NewsItem {
        title: bounded(title, TITLE_LIMIT),
        link: bounded(link, LINK_LIMIT),
        published: rfc2822_epoch(date)?,
    })
}

/// `Mon, 21 Dec 2026 10:00:00 +0000` into Unix seconds.
#[must_use]
pub fn rfc2822_epoch(text: &str) -> Option<i64> {
    let text = text.trim();
    let text = text.split_once(',').map_or(text, |(_, rest)| rest).trim();
    let mut parts = text.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':');
    let h: i64 = clock.next()?.parse().ok()?;
    let m: i64 = clock.next()?.parse().ok()?;
    let s: i64 = clock.next().unwrap_or("0").parse().ok()?;
    let offset = crate::history::zone_seconds(parts.next().unwrap_or("UTC"))?;
    if !(1..=31).contains(&day) || h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some(
        crate::history::days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + s - offset,
    )
}

/// The items published after the last upgrade, newest first. With no known
/// upgrade every item is returned: the person never upgraded here, or the log
/// is gone.
#[must_use]
pub fn since(items: &[NewsItem], last_upgrade: Option<i64>) -> Vec<NewsItem> {
    let mut newer: Vec<NewsItem> = items
        .iter()
        .filter(|item| last_upgrade.is_none_or(|at| item.published > at))
        .cloned()
        .collect();
    newer.sort_by_key(|item| std::cmp::Reverse(item.published));
    newer
}

/// Whether a transaction touching these packages asks for a reboot.
#[must_use]
pub fn needs_reboot(names: &[String]) -> bool {
    names.iter().any(|name| {
        let name = name.as_str();
        name.starts_with("linux")
            || name.starts_with("nvidia")
            || matches!(name, "systemd" | "mesa" | "glibc")
    })
}

fn floor_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0"?>
<rss version="2.0"><channel><title>Arch Linux: Recent news updates</title>
<link>https://archlinux.org/news/</link>
<item><title>Fish &amp; chips &lt;3</title><link>https://archlinux.org/news/a/</link>
<pubDate>Mon, 21 Dec 2026 10:00:00 +0000</pubDate></item>
<item><title><![CDATA[Plain CDATA]]></title><link>https://archlinux.org/news/b/</link>
<pubDate>Tue, 01 Dec 2026 08:30:00 +0100</pubDate></item>
<item><title>No date</title><link>https://archlinux.org/news/c/</link></item>
<item><title>Bad link</title><link>javascript:alert(1)</link><pubDate>Mon, 21 Dec 2026 10:00:00 +0000</pubDate></item>
</channel></rss>"#;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn rss_reads_items_and_drops_bad_ones() {
        let items = parse_rss(FEED);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Fish & chips <3");
        assert_eq!(items[0].published, 1_797_847_200);
        assert_eq!(items[1].title, "Plain CDATA");
        assert!(parse_rss("<rss><item><title>x").is_empty());
        assert!(parse_rss("").is_empty());
    }

    #[test]
    fn since_keeps_newer_items_newest_first() {
        let items = parse_rss(FEED);
        let cut = rfc2822_epoch("Fri, 11 Dec 2026 00:00:00 +0000");
        let newer = since(&items, cut);
        assert_eq!(newer.len(), 1);
        assert_eq!(newer[0].link, "https://archlinux.org/news/a/");
        let all = since(&items, None);
        assert_eq!(all.len(), 2);
        assert!(all[0].published > all[1].published);
    }

    #[test]
    fn rss_is_bounded() {
        let mut feed = String::from("<rss><channel>");
        for n in 0..300 {
            feed.push_str(&format!(
                "<item><title>t{n}</title><link>https://x.org/{n}</link><pubDate>Mon, 21 Dec 2026 10:00:00 GMT</pubDate></item>"
            ));
        }
        assert_eq!(parse_rss(&feed).len(), MAX_ITEMS);
    }

    #[test]
    fn kernel_upgrade_needs_reboot() {
        assert!(needs_reboot(&names(&["bash", "linux-zen"])));
        assert!(needs_reboot(&names(&["linux"])));
        assert!(needs_reboot(&names(&["nvidia-utils"])));
        assert!(needs_reboot(&names(&["glibc"])));
        assert!(needs_reboot(&names(&["systemd"])));
        assert!(needs_reboot(&names(&["mesa"])));
        assert!(!needs_reboot(&names(&[
            "bash",
            "mesa-utils",
            "systemd-libs",
            "firefox"
        ])));
        assert!(!needs_reboot(&[]));
    }
}
