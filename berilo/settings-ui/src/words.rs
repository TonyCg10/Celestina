//! The page's product copy, as the browser gives it: the registry's words and the page's own strings.

use berilo_settings::{ActionId, SectionWords, Words};

use crate::{keys::KeyNames, order::OrderWords};

/// The words of one list sheet.
#[derive(Debug)]
pub struct ListWords {
    pub action: ActionId,
    pub title: &'static str,
    pub empty: &'static str,
    /// The placeholder of each field of the add form; none without a form.
    pub fields: &'static [&'static str],
    /// Said when what was typed is refused.
    pub invalid: &'static str,
}

#[derive(Debug)]
pub struct Texts {
    pub sections: &'static [SectionWords],
    pub words: &'static [Words],
    /// The house search engines, keyword and name.
    pub engines: &'static [(&'static str, &'static str)],
    /// A language's name as it starts a label, by its code.
    pub language: fn(&str) -> String,
    pub lists: &'static [ListWords],
    pub order: OrderWords,
    pub search: &'static str,
    pub results: &'static str,
    pub found: fn(usize) -> String,
    pub none: fn(&str) -> String,
    pub lowered: fn(usize) -> String,
    pub restore: &'static str,
    pub keep: &'static str,
    pub change: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub add: &'static str,
    pub remove: &'static str,
    /// The button of a row whose data is deleted.
    pub erase: &'static str,
    pub close: &'static str,
    pub on: &'static str,
    pub off: &'static str,
    /// Said when a typed text is refused.
    pub invalid: &'static str,
    pub keys: KeyNames,
    /// Shown in a shortcut's row while it waits for the keys.
    pub recording: &'static str,
    pub reserved_key: &'static str,
    pub unusable_key: &'static str,
    pub unusable_video_key: &'static str,
    /// Said when another action, named, holds the combination.
    pub taken_key: fn(&str) -> String,
    pub reset: &'static str,
    pub reset_all: &'static str,
}

impl Texts {
    pub fn of(&self, id: &str) -> Option<&'static Words> {
        self.words.iter().find(|w| w.id == id)
    }
}
