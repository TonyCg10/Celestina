//! Filter lists (threat model 5.7): the fixed sources, the caps a downloaded
//! list must fit, uBO's `!#if` blocks, and the rule pre-filter that drops
//! what Berilo never runs (`trusted-` scriptlets, `replace`, response-header
//! rules, unsafe styles).

use std::time::{Duration, Instant};

/// A list Berilo downloads; the URLs are compiled in.
#[derive(Clone, Copy, Debug)]
pub struct Source {
    pub id: &'static str,
    pub url: &'static str,
    /// Feeds the request and cosmetic blocker; a failure lets requests through.
    pub blocker: bool,
    /// Feeds the phishing and malware engine, which keeps host-anchored
    /// block rules only.
    pub phishing: bool,
}

const fn source(id: &'static str, url: &'static str, blocker: bool, phishing: bool) -> Source {
    Source {
        id,
        url,
        blocker,
        phishing,
    }
}

/// uBlock Origin's default lists, plus the phishing list. uBO's own lists
/// are taken in their `.min.txt` form, which has the `!#include`s resolved;
/// `ublock-filters-min` has a new id so a fresh copy of the old `filters.txt`
/// is not kept for a day.
pub const SOURCES: &[Source] = &[
    source("easylist", "https://easylist.to/easylist/easylist.txt", true, false),
    source("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt", true, false),
    source("ublock-filters-min", "https://ublockorigin.github.io/uAssets/filters/filters.min.txt", true, false),
    source("ublock-badware", "https://ublockorigin.github.io/uAssets/filters/badware.min.txt", true, true),
    source("ublock-privacy", "https://ublockorigin.github.io/uAssets/filters/privacy.min.txt", true, false),
    source("ublock-quick-fixes", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.min.txt", true, false),
    source("ublock-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.min.txt", true, false),
    source(
        "plowe",
        "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
        true,
        false,
    ),
    source("urlhaus", "https://malware-filter.gitlab.io/urlhaus-filter/urlhaus-filter-agh-online.txt", true, true),
    source("phishing-filter", "https://malware-filter.gitlab.io/malware-filter/phishing-filter.txt", false, true),
    source("easylist-spanish", "https://easylist-downloads.adblockplus.org/easylistspanish.txt", true, false),
];

/// `!#if` tokens uBO sets on desktop Chromium; every other one is false.
const TRUE_TOKENS: &[&str] = &["env_chromium", "ext_ublock", "cap_user_stylesheet"];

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
    let mut blocks = Preprocessor::default();
    for (n, line) in text.lines().enumerate() {
        if n % CLOCK_EVERY == 0 && now().saturating_duration_since(started) > limit {
            return Err(ListError::TooSlow);
        }
        let line = line.trim();
        if !blocks.keeps(line) {
            continue;
        }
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

/// uBO's `!#if` / `!#else` / `!#endif` blocks: whether each line is in a
/// branch that holds on desktop Chromium. A block left open runs to the end.
#[derive(Default)]
struct Preprocessor {
    /// One entry per open block: whether its current branch holds.
    open: Vec<bool>,
}

impl Preprocessor {
    fn keeps(&mut self, line: &str) -> bool {
        if let Some(condition) = line.strip_prefix("!#if ") {
            self.open.push(holds(condition));
            return false;
        }
        if line.starts_with("!#else") {
            if let Some(top) = self.open.last_mut() {
                *top = !*top;
            }
            return false;
        }
        if line.starts_with("!#endif") {
            self.open.pop();
            return false;
        }
        self.open.iter().all(|&on| on)
    }
}

/// A `!#if` condition: tokens with `!`, joined by `&&` and `||` (`&&` binds
/// tighter, as in uBO); parentheses are not used by the lists.
fn holds(condition: &str) -> bool {
    condition.split("||").any(|all| {
        all.split("&&").all(|term| {
            let term = term.trim();
            match term.strip_prefix('!') {
                Some(token) => !TRUE_TOKENS.contains(&token.trim()),
                None => TRUE_TOKENS.contains(&term),
            }
        })
    })
}

/// Whether a rule the person typed would be kept, whole, as a rule.
pub fn keeps(rule: &str) -> bool {
    prepare(rule.as_bytes(), 0).is_ok_and(|kept| kept == [rule.trim()])
}

/// Whether Berilo keeps a rule (5.7).
pub fn rule_allowed(rule: &str) -> bool {
    // Scriptlets run only from the bundled set, never a `trusted-` one.
    if rule
        .split("+js(")
        .skip(1)
        .any(|args| args.trim_start().starts_with("trusted"))
    {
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
             example.com##+js(trusted-set-cookie, a, b)\nexample.com##+js( trusted-x, a)\n\
             example.com##+js(set-constant, a, b)\n\
             ||x.example^$replace=/a/b/\nexample.com##.ad:style(background: url(https://t.example/p))\n\
             example.com##.banner\n"
        );
        let rules = prepare(list.as_bytes(), 0)?;
        assert_eq!(
            rules,
            vec![
                "||ads.example^".to_owned(),
                "example.com##+js(set-constant, a, b)".to_owned(),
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
    fn preprocessor_keeps_chromium_branches() -> Result<(), ListError> {
        let list = "!#if env_firefox\n||firefox.example^\n!#else\n||other.example^\n!#endif\n\
             !#if !ext_ubol\n||ublock.example^\n!#if env_mobile\n||mobile.example^\n!#endif\n!#endif\n\
             !#if env_chromium && !cap_html_filtering\n||chromium.example^\n!#endif\n\
             !#if env_safari || env_chromium\n||either.example^\n!#endif\n||after.example^\n";
        assert_eq!(
            prepare(list.as_bytes(), 0)?,
            [
                "||other.example^",
                "||ublock.example^",
                "||chromium.example^",
                "||either.example^",
                "||after.example^"
            ]
        );
        Ok(())
    }

    #[test]
    fn sources_are_ubo_defaults() {
        let ids: Vec<&str> = SOURCES.iter().map(|s| s.id).collect();
        for id in [
            "ublock-filters-min",
            "ublock-badware",
            "ublock-privacy",
            "ublock-quick-fixes",
            "ublock-unbreak",
            "easylist",
            "easyprivacy",
            "plowe",
            "urlhaus",
        ] {
            assert!(ids.contains(&id), "{id} missing");
        }
        for source in SOURCES {
            assert!(source.url.starts_with("https://"), "{}", source.id);
            assert!(
                !source.url.ends_with("filters/filters.txt"),
                "includes unresolved"
            );
            assert!(
                source.blocker || source.phishing,
                "{} feeds nothing",
                source.id
            );
        }
        let both = |id: &str| {
            SOURCES
                .iter()
                .any(|s| s.id == id && s.blocker && s.phishing)
        };
        assert!(both("ublock-badware") && both("urlhaus"));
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
