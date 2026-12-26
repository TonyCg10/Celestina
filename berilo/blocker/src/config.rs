//! What the person's settings ask of the blocker: the global switch, the house
//! lists that are off, their own lists and rules, how often lists are fetched
//! and link cleaning.

use std::time::Duration;

use berilo_settings::Settings;

#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// Request, cosmetic and scriptlet blocking. The phishing engine stays.
    pub on: bool,
    /// Ids of [`crate::lists::SOURCES`] that are neither fetched nor parsed.
    pub off: Vec<String>,
    /// The person's own list addresses: untrusted, blocker only, never logged.
    pub own: Vec<String>,
    /// The person's own rules: blocker only.
    pub rules: Vec<String>,
    pub every: Duration,
    /// `removeparam` rules and the shortener rules.
    pub clean_links: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::from(&Settings::default())
    }
}

impl From<&Settings> for Config {
    fn from(values: &Settings) -> Self {
        Self {
            on: values.blocker,
            off: values.lists_off.clone(),
            own: values.own_lists.clone(),
            rules: values.own_rules.clone(),
            every: Duration::from_secs(values.lists_every.secs()),
            clean_links: values.clean_links,
        }
    }
}

impl Config {
    /// Whether the engines built under `other` differ from those built under
    /// this one.
    pub(crate) fn builds_other(&self, other: &Self) -> bool {
        (&self.off, &self.own, &self.rules) != (&other.off, &other.own, &other.rules)
    }
}
