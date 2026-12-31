//! The generator tab and the form's wands: `rbw generate`'s options for a password, a phrase or a user name, and the last result.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use zeroize::Zeroizing;

use super::{
    super::{
        items::{GenSpec, ItemKind},
        random_digits,
    },
    ItemJob, Menu, Out, Place, Text, Want,
};

/// What the generator makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenMode {
    Password,
    Phrase,
    /// Two words run together.
    UserWords,
    /// The person's address with a tag after `+`.
    UserPlus,
}

/// The switches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenOption {
    Symbols,
    DigitsOnly,
    Nonconfusable,
    /// Two digits after a user name.
    UserNumber,
    /// A user name's first letter in capitals.
    UserCapital,
}

/// How long the slider rests before `rbw` is asked.
const SETTLE: Duration = Duration::from_millis(150);
const CHARS: u8 = 16;
const WORDS: u8 = 5;
/// Words asked for a user name, of which two are used.
const USER_WORDS: u8 = 3;
/// Characters asked for a tag, and those used of them.
const TAG_ASKED: u8 = 8;
const TAG: usize = 6;

pub(super) struct Generator {
    mode: GenMode,
    /// The last of the two modes that make a secret: the form's wand asks it.
    secret: GenMode,
    chars: u8,
    words: u8,
    symbols: bool,
    digits_only: bool,
    nonconfusable: bool,
    number: bool,
    capital: bool,
    /// The address as typed; `None`: the vault's most used one.
    mail: Option<Text>,
    /// The result, and for [`GenMode::UserPlus`] its tag alone.
    pub made: Option<Text>,
    /// When the slider's value is asked for.
    pub due: Option<Instant>,
    /// The one wake on its way for `due`, however many steps the slider takes.
    pub wake: Option<Instant>,
}

impl Default for Generator {
    fn default() -> Self {
        Self {
            mode: GenMode::Password,
            secret: GenMode::Password,
            chars: CHARS,
            words: WORDS,
            symbols: true,
            digits_only: false,
            nonconfusable: false,
            number: true,
            capital: false,
            mail: None,
            made: None,
            due: None,
            wake: None,
        }
    }
}

impl Generator {
    pub fn set_mode(&mut self, mode: GenMode) {
        if self.mode != mode {
            self.mode = mode;
            self.made = None;
            self.due = None;
        }
        if matches!(mode, GenMode::Password | GenMode::Phrase) {
            self.secret = mode;
        }
    }

    /// Flips `option`; one that `rbw` would ignore stays as it is.
    pub fn toggle(&mut self, option: GenOption) {
        match option {
            GenOption::Symbols if !self.digits_only && !self.nonconfusable => {
                self.symbols = !self.symbols;
            }
            GenOption::Nonconfusable if !self.digits_only => {
                self.nonconfusable = !self.nonconfusable;
            }
            GenOption::DigitsOnly => self.digits_only = !self.digits_only,
            GenOption::UserNumber => self.number = !self.number,
            GenOption::UserCapital => self.capital = !self.capital,
            GenOption::Symbols | GenOption::Nonconfusable => {}
        }
    }

    fn spec_of(&self, mode: GenMode) -> GenSpec {
        let password = GenSpec {
            len: self.chars,
            symbols: self.symbols,
            digits_only: self.digits_only,
            nonconfusable: self.nonconfusable,
            words: false,
        };
        let phrase = |len| GenSpec {
            len,
            words: true,
            ..password
        };
        match mode {
            GenMode::Password => password,
            GenMode::Phrase => phrase(self.words),
            GenMode::UserWords => phrase(USER_WORDS),
            GenMode::UserPlus => GenSpec {
                len: TAG_ASKED,
                symbols: false,
                digits_only: false,
                nonconfusable: false,
                words: false,
            },
        }
    }

    /// What `want` asks `rbw` for.
    fn asks(&self, want: Want) -> GenSpec {
        self.spec_of(match want {
            Want::FormPassword => self.secret,
            Want::FormUser => GenMode::UserWords,
            _ => self.mode,
        })
    }

    pub fn spec(&self) -> GenSpec {
        self.spec_of(self.mode)
    }

    /// The length of the mode on show; a user name has none.
    pub fn set_len(&mut self, len: u8) {
        match self.mode {
            GenMode::Password => self.chars = len.clamp(8, 128),
            GenMode::Phrase => self.words = len.clamp(3, 12),
            GenMode::UserWords | GenMode::UserPlus => {}
        }
    }

    pub fn set_mail(&mut self, mail: Text) {
        self.mail = Some(mail);
    }

    /// Drops the result and what was typed.
    pub fn wipe(&mut self) {
        self.made = None;
        self.mail = None;
        self.due = None;
    }

    /// A user name from `words` with the options as set.
    pub fn user_name(&self, words: &str) -> Option<Text> {
        let digits = match self.number {
            true => Some(random_digits(2)?),
            false => None,
        };
        user_from_words(words, digits.as_ref().map(Text::as_str), self.capital)
    }

    /// Takes `rbw`'s answer for the tab.
    pub fn take(&mut self, answer: &str) -> bool {
        self.made = match self.mode {
            GenMode::Password | GenMode::Phrase => Some(Text::new(answer)),
            GenMode::UserWords => self.user_name(answer),
            GenMode::UserPlus => tag_of(answer),
        };
        self.made.is_some()
    }

    fn output(&self, mail: &str) -> Option<Text> {
        let made = self.made.as_ref()?;
        match self.mode {
            GenMode::UserPlus => plus_address(mail, made.as_str()),
            _ => Some(made.clone()),
        }
    }

    pub fn shown(&self, sharing: bool, usual: &str) -> GenShown {
        let mail = self.mail.as_ref().map_or(usual, Text::as_str);
        let mail = if sharing { "" } else { mail };
        GenShown {
            mode: self.mode,
            spec: self.spec(),
            output: self.output(mail).filter(|_| !sharing),
            hidden: sharing,
            mail: Text::new(mail),
            number: self.number,
            capital: self.capital,
        }
    }
}

/// The first two of `words` in lower case, run together, then `digits`.
fn user_from_words(words: &str, digits: Option<&str>, capital: bool) -> Option<Text> {
    let mut parts = words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty());
    let (first, second) = (parts.next()?, parts.next()?);
    let size = first.len() + second.len() + digits.map_or(0, str::len);
    // Sized at once, so no copy is left behind.
    let mut out = Zeroizing::new(String::with_capacity(size * 3));
    let letters = first.chars().chain(second.chars());
    for (i, c) in letters.flat_map(char::to_lowercase).enumerate() {
        if capital && i == 0 {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out.push_str(digits.unwrap_or_default());
    Some(Text::from(std::mem::take(&mut *out)))
}

fn tag_of(answer: &str) -> Option<Text> {
    let mut tag = Zeroizing::new(String::with_capacity(TAG));
    for c in answer.chars().filter(char::is_ascii_alphanumeric).take(TAG) {
        tag.push(c.to_ascii_lowercase());
    }
    (tag.len() == TAG).then(|| Text::from(std::mem::take(&mut *tag)))
}

/// `mail` with `tag` after a `+`, in the place of any tag it had; `None`
/// when it is no address.
pub fn plus_address(mail: &str, tag: &str) -> Option<Text> {
    let (name, host) = mail.split_once('@')?;
    let name = name.split('+').next().unwrap_or_default();
    let bad = host.contains('@') || mail.chars().any(char::is_whitespace);
    if bad || name.is_empty() || host.is_empty() {
        return None;
    }
    let size = name.len() + tag.len() + host.len() + 2;
    let mut out = Zeroizing::new(String::with_capacity(size));
    for part in [name, "+", tag, "@", host] {
        out.push_str(part);
    }
    Some(Text::from(std::mem::take(&mut *out)))
}

#[derive(Debug, PartialEq)]
pub struct GenShown {
    pub mode: GenMode,
    /// The options as set.
    pub spec: GenSpec,
    /// `None`: not made yet, hidden, or no address to tag.
    pub output: Option<Text>,
    /// The screen is shared.
    pub hidden: bool,
    /// The address [`GenMode::UserPlus`] tags.
    pub mail: Text,
    pub number: bool,
    pub capital: bool,
}

impl Menu {
    /// One `rbw generate`; only the last one asked for is waited for.
    pub(super) fn generate(&mut self, want: Want) -> Vec<Out> {
        self.pending.retain(|(_, w)| *w != want);
        let spec = self.generator.asks(want);
        vec![self.ask_rbw(ItemJob::Generate(spec), want)]
    }

    /// Another one for the tab.
    pub(super) fn regenerate(&mut self) -> Vec<Out> {
        if !matches!(self.place, Place::Generator) {
            return Vec::new();
        }
        self.generator.made = None;
        self.generator.due = None;
        self.generate(Want::Output)
    }

    /// The slider moved: the value is asked for once it rests.
    pub(super) fn set_length(&mut self, len: u8, now: Instant) -> Vec<Out> {
        let before = self.generator.spec();
        self.generator.set_len(len);
        if !matches!(self.place, Place::Generator) || self.generator.spec() == before {
            return Vec::new();
        }
        self.pending.retain(|(_, w)| *w != Want::Output);
        self.generator.due = Some(now + SETTLE);
        self.wake_to_settle(now)
    }

    /// Asks for what the slider left, when it has rested.
    pub(super) fn settle_length(&mut self, now: Instant) -> Vec<Out> {
        self.generator.wake.take_if(|at| *at <= now);
        match self.generator.due {
            Some(due) if now >= due => self.regenerate(),
            Some(_) => self.wake_to_settle(now),
            None => Vec::new(),
        }
    }

    fn wake_to_settle(&mut self, now: Instant) -> Vec<Out> {
        let Some(due) = self.generator.due else {
            return Vec::new();
        };
        if self.generator.wake.is_some() {
            return Vec::new();
        }
        self.generator.wake = Some(due);
        vec![Out::Wake(due.saturating_duration_since(now))]
    }

    /// The mail the vault's logins use most.
    pub(super) fn usual_mail(&self) -> &str {
        let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in &self.items {
            if entry.kind != ItemKind::Login || entry.deleted.is_some() {
                continue;
            }
            let user = entry.user.as_deref().unwrap_or_default();
            if plus_address(user, "x").is_some() {
                *uses.entry(user).or_default() += 1;
            }
        }
        // The first by name among those used as much.
        let most = uses.into_iter().rev().max_by_key(|(_, count)| *count);
        most.map_or("", |(mail, _)| mail)
    }

    pub(super) fn copy_generated(&mut self) -> Vec<Out> {
        let shown = self.generator.shown(self.sharing, self.usual_mail());
        match shown.output {
            Some(output) => self.copy(&output),
            None => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(generator: &mut Generator, mode: GenMode) -> u8 {
        generator.set_mode(mode);
        generator.spec().len
    }

    #[test]
    fn each_mode_keeps_its_length() {
        let mut generator = Generator::default();
        generator.set_len(20);
        assert_eq!(mode(&mut generator, GenMode::Phrase), 5);
        generator.set_len(7);
        assert_eq!(mode(&mut generator, GenMode::Password), 20);
        assert_eq!(mode(&mut generator, GenMode::Phrase), 7);
        generator.set_len(99);
        assert_eq!(generator.spec().len, 12);
    }

    #[test]
    fn words_make_a_user_name() {
        let made = |digits: Option<&str>, capital| {
            user_from_words("copper lynx barn", digits, capital)
                .map(|user| user.as_str().to_owned())
        };
        assert_eq!(made(Some("42"), false).as_deref(), Some("copperlynx42"));
        assert_eq!(made(Some("42"), true).as_deref(), Some("Copperlynx42"));
        assert_eq!(made(None, false).as_deref(), Some("copperlynx"));
        assert_eq!(user_from_words("copper", None, false), None);
    }

    #[test]
    fn a_plus_address_takes_the_tag() {
        let made = |mail| plus_address(mail, "k7mw2q").map(|a| a.as_str().to_owned());
        let want = Some("ana+k7mw2q@example.org");
        assert_eq!(made("ana@example.org").as_deref(), want);
        assert_eq!(made("ana+compras@example.org").as_deref(), want);
        for bad in [
            "",
            "ana",
            "@example.org",
            "ana@",
            "ana@@example.org",
            "ana@ex@ample.org",
            "an a@example.org",
            "+tag@example.org",
        ] {
            assert_eq!(made(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_switch_that_would_be_ignored_does_nothing() {
        let mut generator = Generator::default();
        generator.toggle(GenOption::DigitsOnly);
        generator.toggle(GenOption::Symbols);
        generator.toggle(GenOption::Nonconfusable);
        let spec = generator.spec();
        assert!(spec.digits_only && spec.symbols && !spec.nonconfusable);
        generator.toggle(GenOption::DigitsOnly);
        generator.toggle(GenOption::Nonconfusable);
        generator.toggle(GenOption::Symbols);
        assert!(generator.spec().symbols && generator.spec().nonconfusable);
    }
}
