//! Look-alike hosts (threat model 5.2, rules 3 to 5): which labels may show as
//! Unicode, a site's skeleton, and the known sites a look-alike is checked against.

use std::collections::HashMap;

/// Accented letters a label may carry and still show as Unicode; each maps to
/// its base letter for the skeleton.
const LATIN_ACCENTED: &[(char, char)] = &[
    ('\u{e1}', 'a'),
    ('\u{e0}', 'a'),
    ('\u{e2}', 'a'),
    ('\u{e4}', 'a'),
    ('\u{e3}', 'a'),
    ('\u{e9}', 'e'),
    ('\u{e8}', 'e'),
    ('\u{ea}', 'e'),
    ('\u{eb}', 'e'),
    ('\u{ed}', 'i'),
    ('\u{ec}', 'i'),
    ('\u{ee}', 'i'),
    ('\u{ef}', 'i'),
    ('\u{f3}', 'o'),
    ('\u{f2}', 'o'),
    ('\u{f4}', 'o'),
    ('\u{f6}', 'o'),
    ('\u{f5}', 'o'),
    ('\u{fa}', 'u'),
    ('\u{f9}', 'u'),
    ('\u{fb}', 'u'),
    ('\u{fc}', 'u'),
    ('\u{f1}', 'n'),
    ('\u{e7}', 'c'),
];

/// Interpunct, allowed only between two `l` (Catalan `l\u{b7}l`).
const INTERPUNCT: char = '\u{b7}';

/// Whether a decoded label may be shown as Unicode (rule 3): plain `a`\u{2013}`z`,
/// digits, `-`, the accented letters above, or `\u{b7}` between two `l`.
pub fn label_is_displayable(label: &str) -> bool {
    let chars: Vec<char> = label.chars().collect();
    chars.iter().enumerate().all(|(i, &c)| {
        c.is_ascii_lowercase()
            || c.is_ascii_digit()
            || c == '-'
            || LATIN_ACCENTED.iter().any(|&(accented, _)| accented == c)
            || (c == INTERPUNCT
                && i > 0
                && chars.get(i - 1) == Some(&'l')
                && chars.get(i + 1) == Some(&'l'))
    })
}

/// A site's skeleton (rule 5): diacritics stripped, then `rn\u{2192}m`, `vv\u{2192}w`,
/// `0\u{2192}o`, `1\u{2192}l`, `I\u{2192}l`; ASCII lowercased last.
pub fn skeleton(site: &str) -> String {
    let plain: String = site
        .chars()
        .map(|c| {
            LATIN_ACCENTED
                .iter()
                .find(|&&(accented, _)| accented == c)
                .map_or(c, |&(_, base)| base)
        })
        .filter(|&c| c != INTERPUNCT)
        .collect();
    plain
        .replace("rn", "m")
        .replace("vv", "w")
        .replace('0', "o")
        .replace(['1', 'I'], "l")
        .to_ascii_lowercase()
}

/// The sites a host is compared with: the house list, the profile's bookmarks
/// and pinned tabs, and hosts visited on three or more days (rule 4).
#[derive(Debug, Default, Clone)]
pub struct KnownSites {
    by_skeleton: HashMap<String, String>,
}

/// The house list: the head of a public ranking, one site per line, `#`
/// comments (source, date and licence in the file's head).
const HOUSE_LIST: &str = include_str!("../data/known-sites.txt");

impl KnownSites {
    /// The house list alone.
    pub fn house() -> Self {
        let mut known = Self::default();
        known.extend(
            HOUSE_LIST
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(|line| psl::domain_str(line).unwrap_or(line)),
        );
        known
    }

    /// Adds sites (registrable domains, as `url_display` derives them). The
    /// first site with a skeleton keeps it.
    pub fn extend<'a>(&mut self, sites: impl IntoIterator<Item = &'a str>) {
        for site in sites {
            let site = site.to_ascii_lowercase();
            self.by_skeleton.entry(skeleton(&site)).or_insert(site);
        }
    }

    /// The known site `site` imitates: same skeleton, different site.
    pub fn imitated(&self, site: &str) -> Option<&str> {
        self.by_skeleton
            .get(&skeleton(site))
            .map(String::as_str)
            .filter(|known| *known != site)
    }

    pub fn len(&self) -> usize {
        self.by_skeleton.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_skeleton.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_letters_display_others_do_not() {
        assert!(label_is_displayable("espa\u{f1}a"));
        assert!(label_is_displayable("paral\u{b7}lel"));
        assert!(!label_is_displayable("\u{b7}lel"));
        assert!(!label_is_displayable("p\u{430}ypal"));
        assert!(!label_is_displayable("\u{3b1}\u{3b2}"));
        assert!(!label_is_displayable("\u{1ea1}"));
    }

    #[test]
    fn skeleton_folds_lookalikes() {
        assert_eq!(skeleton("rnicrosoft.com"), skeleton("microsoft.com"));
        assert_eq!(skeleton("g00gle.com"), "google.com");
        assert_eq!(skeleton("paypa1.com"), "paypal.com");
        assert_eq!(skeleton("vvikipedia.org"), "wikipedia.org");
        assert_eq!(skeleton("b\u{e1}nco.es"), "banco.es");
    }

    #[test]
    fn house_list_is_loaded() {
        let known = KnownSites::house();
        assert!(known.len() > 4000);
        assert_eq!(known.imitated("g00gle.com"), Some("google.com"));
        assert_eq!(known.imitated("google.com"), None);
    }

    #[test]
    fn a_site_never_imitates_itself() {
        let mut known = KnownSites::default();
        known.extend(["paypal.com"]);
        assert_eq!(known.imitated("paypal.com"), None);
        assert_eq!(known.imitated("paypa1.com"), Some("paypal.com"));
    }
}
