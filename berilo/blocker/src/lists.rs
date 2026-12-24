//! Filter lists (threat model 5.7): the fixed sources, the caps a downloaded
//! list must fit, and the rule pre-filter that drops what Berilo never
//! runs (scriptlets, `replace`, response-header rules, unsafe styles).

use std::time::{Duration, Instant};

/// What a list feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feeds {
    /// The request and cosmetic blocker; a failure lets requests through.
    Blocker,
    /// The phishing and malware engine: host-anchored block rules only.
    Phishing,
}

/// A list Berilo downloads; the URLs are compiled in.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub id: &'static str,
    pub url: &'static str,
    pub feeds: Feeds,
}

pub const SOURCES: &[Source] = &[
    Source {
        id: "easylist",
        url: "https://easylist.to/easylist/easylist.txt",
        feeds: Feeds::Blocker,
    },
    Source {
        id: "easyprivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        feeds: Feeds::Blocker,
    },
    Source {
        id: "ublock-filters",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        feeds: Feeds::Blocker,
    },
    Source {
        id: "ublock-badware",
        url: "https://ublockorigin.github.io/uAssets/filters/badware.txt",
        feeds: Feeds::Phishing,
    },
    Source {
        id: "phishing-filter",
        url: "https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt",
        feeds: Feeds::Phishing,
    },
];

pub const MAX_LIST_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_LINE_BYTES: usize = 8 * 1024;
pub const MAX_RULES: usize = 500_000;
pub const MAX_PARSE: Duration = Duration::from_secs(30);
/// A list older than this is marked stale in the shield panel.
pub const STALE_AFTER: Duration = Duration::from_secs(14 * 24 * 3600);
/// Cosmetic selectors longer than this are dropped.
const MAX_SELECTOR_BYTES: usize = 1024;
/// Lines between two checks of the parse deadline.
const CLOCK_EVERY: usize = 4096;

/// Why a list was refused; the previous good one stays.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    #[error("the list is larger than {MAX_LIST_BYTES} bytes")]
    TooLarge,
    #[error("the lists together are larger than {MAX_TOTAL_BYTES} bytes")]
    TotalTooLarge,
    #[error("the list is not UTF-8")]
    NotText,
    #[error("the list has more than {MAX_RULES} rules")]
    TooManyRules,
    #[error("parsing the list took longer than {} s", MAX_PARSE.as_secs())]
    TooSlow,
}

/// The rules of `bytes` Berilo keeps, after the caps and the pre-filter.
/// `total_so_far` is what the lists read before this one hold, for the
/// overall cap.
pub fn prepare(bytes: &[u8], total_so_far: usize) -> Result<Vec<String>, ListError> {
    prepare_with_clock(bytes, total_so_far, Instant::now, MAX_PARSE)
}

fn prepare_with_clock(
    bytes: &[u8],
    total_so_far: usize,
    now: impl Fn() -> Instant,
    limit: Duration,
) -> Result<Vec<String>, ListError> {
    if bytes.len() > MAX_LIST_BYTES {
        return Err(ListError::TooLarge);
    }
    if total_so_far.saturating_add(bytes.len()) > MAX_TOTAL_BYTES {
        return Err(ListError::TotalTooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ListError::NotText)?;
    let started = now();
    let mut rules = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if n % CLOCK_EVERY == 0 && now().saturating_duration_since(started) > limit {
            return Err(ListError::TooSlow);
        }
        let line = line.trim();
        if line.is_empty()
            || line.len() > MAX_LINE_BYTES
            || line.starts_with('!')
            || line.starts_with('[')
        {
            continue;
        }
        if !rule_allowed(line) {
            continue;
        }
        if rules.len() == MAX_RULES {
            return Err(ListError::TooManyRules);
        }
        rules.push(line.to_owned());
    }
    Ok(rules)
}

/// Whether Berilo keeps a rule (5.7).
pub fn rule_allowed(rule: &str) -> bool {
    // Scriptlets: none is bundled yet, so none runs; `trusted-` never.
    if rule.contains("+js(") {
        return false;
    }
    if rule.contains("##^") || rule.contains("$replace=") || rule.contains(",replace=") {
        return false;
    }
    if rule.contains("$removeheader") || rule.contains("responseheader(") {
        return false;
    }
    if let Some(at) = rule.find("##").or_else(|| rule.find("#@#")) {
        let selector = rule[at..].trim_start_matches(['#', '@']);
        if selector.len() > MAX_SELECTOR_BYTES {
            return false;
        }
        if let Some(style) = selector.find(":style(") {
            let declarations = selector[style..].to_ascii_lowercase();
            if ["url(", "image-set(", "@import", "expression", "\\"]
                .iter()
                .any(|bad| declarations.contains(bad))
            {
                return false;
            }
        }
    }
    true
}

/// The host a phishing rule blocks: only `||host^` with no options or with
/// `$document`/`$all`; exceptions and everything else yield nothing.
pub fn phishing_host(rule: &str) -> Option<String> {
    let rest = rule.strip_prefix("||")?;
    let (pattern, options) = match rest.split_once('$') {
        Some((pattern, options)) => (pattern, Some(options)),
        None => (rest, None),
    };
    if options.is_some_and(|o| !matches!(o, "document" | "all" | "doc")) {
        return None;
    }
    let host = pattern.strip_suffix('^').unwrap_or(pattern);
    let valid = !host.is_empty()
        && host.contains('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    valid.then(|| host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn oversized_list_rejected() {
        let big = vec![b'a'; MAX_LIST_BYTES + 1];
        assert_eq!(prepare(&big, 0), Err(ListError::TooLarge));
        assert_eq!(
            prepare(b"||a.example^", MAX_TOTAL_BYTES),
            Err(ListError::TotalTooLarge)
        );
        assert_eq!(prepare(&[0xff, 0xfe], 0), Err(ListError::NotText));
    }

    #[test]
    fn malformed_rule_skipped() -> Result<(), Box<dyn std::error::Error>> {
        let long = format!("||{}.example^", "a".repeat(MAX_LINE_BYTES));
        let list = format!(
            "! comment\n[Adblock Plus 2.0]\n||ads.example^\n{long}\n\
             example.com##+js(trusted-set-cookie, a, b)\nexample.com##+js(set-constant, a, b)\n\
             ||x.example^$replace=/a/b/\nexample.com##.ad:style(background: url(https://t.example/p))\n\
             example.com##.banner\n"
        );
        let rules = prepare(list.as_bytes(), 0)?;
        assert_eq!(
            rules,
            vec![
                "||ads.example^".to_owned(),
                "example.com##.banner".to_owned()
            ]
        );
        Ok(())
    }

    #[test]
    fn slow_parse_rejected() {
        let ticks = Cell::new(0u64);
        let start = Instant::now();
        let clock = || {
            ticks.set(ticks.get() + 1);
            start + Duration::from_secs(ticks.get() * 20)
        };
        let list = "||a.example^\n".repeat(CLOCK_EVERY * 3);
        assert_eq!(
            prepare_with_clock(list.as_bytes(), 0, clock, MAX_PARSE),
            Err(ListError::TooSlow)
        );
    }

    #[test]
    fn phishing_rules_are_host_blocks_only() {
        assert_eq!(
            phishing_host("||evil.example^"),
            Some("evil.example".to_owned())
        );
        assert_eq!(
            phishing_host("||Evil.Example^$document"),
            Some("evil.example".to_owned())
        );
        assert_eq!(phishing_host("@@||bank.example^"), None);
        assert_eq!(phishing_host("||x.example^$badfilter"), None);
        assert_eq!(phishing_host("||x.example/path^"), None);
        assert_eq!(phishing_host("/regex/"), None);
    }
}
