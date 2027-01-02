//! The key combinations a person may change: the actions, their factory keys, how a combination is written and which are refused.

/// An action with a combination of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShortcutId {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    SpaceNext,
    SpacePrev,
    SleepSpace,
    NewSpace,
    ToggleCompact,
    FocusAddress,
    Home,
    Print,
    Vault,
    Finder,
    Reader,
    ImageZoom,
}

/// A key with its modifiers; a letter is kept in lower case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub keysym: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub const TAB: u32 = 0xff09;
/// What Shift+Tab gives.
pub const LEFT_TAB: u32 = 0xfe20;
const ESCAPE: u32 = 0xff1b;
const INSERT: u32 = 0xff63;
const F1: u32 = 0xffbe;
const F12: u32 = F1 + 11;

const NAMED: &[(&str, u32)] = &[
    ("tab", TAB),
    ("home", 0xff50),
    ("left", 0xff51),
    ("up", 0xff52),
    ("right", 0xff53),
    ("down", 0xff54),
    ("pageup", 0xff55),
    ("pagedown", 0xff56),
    ("end", 0xff57),
    ("insert", INSERT),
    ("delete", 0xffff),
    ("escape", ESCAPE),
    ("space", 0x20),
];

/// Why a combination cannot be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No key Berilo can name, or a plain key a page needs.
    Unusable,
    /// Berilo or editing keeps it for itself (paste, copy, Escape, the
    /// page zoom, the numbered tabs and spaces, the development tools).
    Reserved,
    /// Another action has it.
    Taken(ShortcutId),
    /// Another action of the video keys has it.
    TakenVideo(crate::VideoKey),
}

impl Combo {
    /// The combination of a pressed key, with letters and Shift+Tab made one
    /// form.
    pub fn pressed(keysym: u32, ctrl: bool, shift: bool, alt: bool) -> Self {
        let keysym = match keysym {
            LEFT_TAB => TAB,
            k if (0x41..=0x5a).contains(&k) => k + 0x20,
            k => k,
        };
        Self {
            keysym,
            ctrl,
            shift,
            alt,
        }
    }

    /// The key's word in the file: `t`, `5`, `f7`, `pageup`.
    pub fn key_word(self) -> Option<String> {
        if let Some((name, _)) = NAMED.iter().find(|(_, k)| *k == self.keysym) {
            return Some((*name).to_owned());
        }
        if (F1..=F12).contains(&self.keysym) {
            return Some(format!("f{}", self.keysym - F1 + 1));
        }
        char::from_u32(self.keysym)
            .filter(|c| c.is_ascii_graphic() && !c.is_ascii_uppercase() && *c != '+')
            .map(String::from)
    }

    /// `ctrl+shift+l`, as the file keeps it.
    pub fn word(self) -> Option<String> {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "ctrl+"),
            (self.alt, "alt+"),
            (self.shift, "shift+"),
        ] {
            if on {
                out.push_str(name);
            }
        }
        out.push_str(&self.key_word()?);
        Some(out)
    }

    pub fn named(word: &str) -> Option<Self> {
        let mut parts: Vec<&str> = word.split('+').collect();
        let key = parts.pop()?;
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        for part in parts {
            let slot = match part {
                "ctrl" => &mut ctrl,
                "shift" => &mut shift,
                "alt" => &mut alt,
                _ => return None,
            };
            if std::mem::replace(slot, true) {
                return None;
            }
        }
        let keysym = if let Some((_, k)) = NAMED.iter().find(|(n, _)| *n == key) {
            *k
        } else if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
            (1..=12).contains(&n).then_some(F1 + n - 1)?
        } else {
            let mut chars = key.chars();
            let c = chars.next()?;
            if chars.next().is_some() || !c.is_ascii_graphic() || c.is_ascii_uppercase() {
                return None;
            }
            u32::from(c)
        };
        Some(Self {
            keysym,
            ctrl,
            shift,
            alt,
        })
    }

    /// Whether any action may hold it.
    pub fn check(self) -> Result<(), Refused> {
        if self.key_word().is_none() {
            return Err(Refused::Unusable);
        }
        if self.keysym == ESCAPE || self.keysym == F12 {
            return Err(Refused::Reserved);
        }
        let function = (F1..F12).contains(&self.keysym);
        if !function && !self.ctrl && !self.alt {
            return Err(if self.keysym == INSERT && self.shift {
                Refused::Reserved
            } else {
                Refused::Unusable
            });
        }
        let letter = char::from_u32(self.keysym).unwrap_or('\0');
        // Editing a page or a field: copy, cut, paste, select all, undo,
        // redo, and moving or deleting by words (arrows, Home, End, Delete).
        let moving = matches!(self.keysym, 0xff50..=0xff54 | 0xff57 | 0xffff);
        let editing = self.ctrl
            && !self.alt
            && (matches!(letter, 'c' | 'x' | 'v' | 'a' | 'z' | 'y')
                || self.keysym == INSERT
                || moving);
        // Page zoom.
        let zoom = self.ctrl && !self.alt && matches!(letter, '+' | '-' | '=' | '0');
        let numbered = self.ctrl && !self.shift && letter.is_ascii_digit() && letter != '0';
        if editing || zoom || numbered {
            return Err(Refused::Reserved);
        }
        Ok(())
    }
}

impl ShortcutId {
    pub const ALL: [ShortcutId; 16] = [
        Self::NewTab,
        Self::CloseTab,
        Self::NextTab,
        Self::PrevTab,
        Self::SpaceNext,
        Self::SpacePrev,
        Self::SleepSpace,
        Self::NewSpace,
        Self::ToggleCompact,
        Self::FocusAddress,
        Self::Home,
        Self::Print,
        Self::Vault,
        Self::Finder,
        Self::Reader,
        Self::ImageZoom,
    ];

    /// The combination of a fresh Berilo.
    pub fn factory(self) -> Combo {
        let (keysym, ctrl, shift, alt) = match self {
            Self::NewTab => (u32::from(b't'), true, false, false),
            Self::CloseTab => (u32::from(b'w'), true, false, false),
            Self::NextTab => (TAB, true, false, false),
            Self::PrevTab => (TAB, true, true, false),
            Self::SpaceNext => (0xff53, true, false, true),
            Self::SpacePrev => (0xff51, true, false, true),
            Self::SleepSpace => (u32::from(b'z'), true, false, true),
            Self::NewSpace => (u32::from(b'n'), true, false, true),
            Self::ToggleCompact => (u32::from(b's'), true, false, true),
            Self::FocusAddress => (u32::from(b'l'), true, false, false),
            Self::Home => (0xff50, false, false, true),
            Self::Print => (u32::from(b'p'), true, false, false),
            Self::Vault => (u32::from(b'l'), true, true, false),
            Self::Finder => (u32::from(b'k'), true, false, false),
            Self::Reader => (u32::from(b'r'), true, false, true),
            Self::ImageZoom => (u32::from(b'i'), true, false, true),
        };
        Combo {
            keysym,
            ctrl,
            shift,
            alt,
        }
    }
}
