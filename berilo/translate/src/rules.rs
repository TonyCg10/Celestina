//! The person's translation rules, one file per profile (`traduccion.toml`): the languages always
//! translated, each into one other, and the ones never offered.

use std::{collections::BTreeMap, fs, io, io::Read as _, path::Path};

use toml::{value::Table, Value};

use crate::{Lang, Route};

pub const FILE: &str = "traduccion.toml";
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// A language that is always translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub from: Lang,
    pub to: Lang,
    /// The person said yes to its download and there was no network: the next
    /// page in `from` tries again without asking.
    pub waiting: bool,
}

/// What adding a rule would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adding {
    New,
    /// The rule is there already.
    Same,
    /// `from` goes into this language now: the person is asked before it
    /// changes.
    Changes(Lang),
    /// A language into itself.
    Impossible,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// By source: into what, and whether its download waits.
    always: BTreeMap<Lang, (Lang, bool)>,
    never: Vec<Lang>,
}

impl Rules {
    pub fn adding(&self, from: Lang, to: Lang) -> Adding {
        if Route::between(from, to).is_none() {
            return Adding::Impossible;
        }
        match self.always.get(&from) {
            None => Adding::New,
            Some((now, _)) if *now == to => Adding::Same,
            Some((now, _)) => Adding::Changes(*now),
        }
    }

    /// Keeps `rule`, in the place of any other of its source; `true` when
    /// there is something new to save.
    pub fn put(&mut self, rule: Rule) -> bool {
        let Rule { from, to, waiting } = rule;
        Route::between(from, to).is_some()
            && self.always.insert(from, (to, waiting)) != Some((to, waiting))
    }

    pub fn remove(&mut self, from: Lang) -> bool {
        self.always.remove(&from).is_some()
    }

    pub fn rule(&self, from: Lang) -> Option<Rule> {
        let (to, waiting) = *self.always.get(&from)?;
        Some(Rule { from, to, waiting })
    }

    /// The rules in the order of their sources' codes.
    pub fn always(&self) -> impl Iterator<Item = Rule> + '_ {
        self.always.keys().filter_map(|from| self.rule(*from))
    }

    /// Never offer to translate `lang`. A rule for it still holds.
    pub fn refuse(&mut self, lang: Lang) -> bool {
        let new = !self.never.contains(&lang);
        if new {
            self.never.push(lang);
        }
        new
    }

    pub fn offer_again(&mut self, lang: Lang) -> bool {
        let before = self.never.len();
        self.never.retain(|l| *l != lang);
        before != self.never.len()
    }

    pub fn never(&self) -> &[Lang] {
        &self.never
    }

    /// Whether a page in `from` is offered into `to`: no rule translates it
    /// and the person did not refuse it.
    pub fn offers(&self, from: Lang, to: Lang) -> bool {
        !self.always.contains_key(&from)
            && !self.never.contains(&from)
            && Route::between(from, to).is_some()
    }

    /// The profile's file; a missing one is empty. One that is not wholly
    /// understood gives what was. Blocks: call from a worker.
    pub fn load(dir: &Path) -> Self {
        match read(&dir.join(FILE)) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                eprintln!("berilo: {FILE} was not read: {error}");
                Self::default()
            }
        }
    }

    /// Writes the file whole, 0600. Blocks: call from a worker.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        berilo_core::store::write_private(&dir.join(FILE), self.to_text().as_bytes())
    }

    fn to_text(&self) -> String {
        let code = |lang: Lang| Value::String(lang.code().to_owned());
        let waiting = self.always().filter(|r| r.waiting);
        let mut root = Table::new();
        let never = self.never.iter().map(|l| code(*l)).collect();
        root.insert("never".to_owned(), Value::Array(never));
        let waiting = waiting.map(|r| code(r.from)).collect();
        root.insert("waiting".to_owned(), Value::Array(waiting));
        let always = self.always();
        let always: Table = always
            .map(|r| (r.from.code().to_owned(), code(r.to)))
            .collect();
        root.insert("always".to_owned(), Value::Table(always));
        // A table of strings always has a text.
        toml::to_string(&Value::Table(root)).unwrap_or_default()
    }

    fn parse(text: &str) -> Self {
        let root = text.parse::<Value>().ok();
        let root = root.as_ref().and_then(Value::as_table);
        let langs = |name: &str| -> Vec<Lang> {
            let list = root.and_then(|r| r.get(name)).and_then(Value::as_array);
            let codes = list.into_iter().flatten().filter_map(Value::as_str);
            codes.filter_map(Lang::of).collect()
        };
        let mut rules = Self::default();
        for lang in langs("never") {
            rules.refuse(lang);
        }
        let waiting = langs("waiting");
        let always = root.and_then(|r| r.get("always")).and_then(Value::as_table);
        for (from, to) in always.into_iter().flatten() {
            let to = to.as_str().and_then(Lang::of);
            if let Some((from, to)) = Lang::of(from).zip(to) {
                rules.put(Rule {
                    from,
                    to,
                    waiting: waiting.contains(&from),
                });
            }
        }
        rules
    }
}

fn read(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    let file = fs::File::open(path)?;
    file.take(MAX_FILE_BYTES + 1).read_to_string(&mut text)?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too large"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EN: Lang = Lang::ENGLISH;
    const ES: Lang = Lang::SPANISH;

    fn rule(from: Lang, to: Lang) -> Rule {
        Rule {
            from,
            to,
            waiting: false,
        }
    }

    #[test]
    fn one_target_per_source() -> Result<(), &'static str> {
        let fr = Lang::of("fr").ok_or("no French")?;
        let mut rules = Rules::default();
        assert_eq!(rules.adding(EN, ES), Adding::New);
        assert!(rules.put(rule(EN, ES)));
        assert_eq!(rules.adding(EN, ES), Adding::Same);
        assert_eq!(rules.adding(EN, fr), Adding::Changes(ES));
        assert!(rules.put(rule(EN, fr)));
        assert_eq!(rules.always().collect::<Vec<_>>(), [rule(EN, fr)]);
        // The same target from another source is another rule.
        assert!(rules.put(rule(ES, fr)));
        assert_eq!(rules.always().count(), 2);
        assert_eq!(rules.adding(ES, ES), Adding::Impossible);
        assert!(!rules.put(rule(ES, ES)));
        Ok(())
    }

    #[test]
    fn a_refused_or_ruled_language_is_not_offered() {
        let mut rules = Rules::default();
        assert!(rules.offers(EN, ES) && !rules.offers(ES, ES));
        assert!(rules.refuse(EN) && !rules.refuse(EN));
        assert!(!rules.offers(EN, ES));
        assert!(rules.offer_again(EN) && rules.offers(EN, ES));
        rules.put(rule(EN, ES));
        assert!(!rules.offers(EN, ES));
        assert!(rules.remove(EN) && rules.offers(EN, ES));
    }

    #[test]
    fn the_file_reads_back_and_a_bad_line_loses_only_itself() {
        let mut rules = Rules::default();
        rules.put(Rule {
            waiting: true,
            ..rule(EN, ES)
        });
        rules.put(rule(ES, EN));
        rules.refuse(EN);
        assert_eq!(Rules::parse(&rules.to_text()), rules);
        let text = "never = [\"xx\", 3, \"en\"]\n[always]\nen = \"es\"\nes = \"es\"\nfr = 1\n";
        let read = Rules::parse(text);
        assert_eq!(read.always().collect::<Vec<_>>(), [rule(EN, ES)]);
        assert_eq!(read.never(), [EN]);
        assert_eq!(Rules::parse("always = [[["), Rules::default());
        assert_eq!(Rules::load(Path::new("/nonexistent")), Rules::default());
    }
}
