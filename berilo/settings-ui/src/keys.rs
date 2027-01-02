//! Keyboard shortcuts: the ids and the table Berilo registers with its window, how a combination is written, and recording one on the page.

use berilo_settings::{shortcuts, Combo, Refused, Settings, ShortcutId, VideoKey};
/// The keyboard shortcuts, by the id `WindowOptions::shortcuts` carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    Tab(usize),
    Space(usize),
    SpacePrev,
    SpaceNext,
    ToggleCompact,
    SleepSpace,
    NewSpace,
    FocusAddress,
    Vault,
    Print,
    Home,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// A combination kept from the page that does nothing.
    Reserved,
    Finder,
    Reader,
    Back,
    Forward,
    Reload,
    ImageZoom,
}

const ID_TAB_DIGIT: u16 = 10;
const ID_SPACE_DIGIT: u16 = 20;

impl Shortcut {
    pub fn id(self) -> u16 {
        match self {
            Shortcut::NewTab => 1,
            Shortcut::CloseTab => 2,
            Shortcut::NextTab => 3,
            Shortcut::PrevTab => 4,
            Shortcut::Tab(n) => ID_TAB_DIGIT + n as u16,
            Shortcut::Space(n) => ID_SPACE_DIGIT + n as u16,
            Shortcut::SpacePrev => 30,
            Shortcut::SpaceNext => 31,
            Shortcut::ToggleCompact => 32,
            Shortcut::SleepSpace => 33,
            Shortcut::NewSpace => 34,
            Shortcut::FocusAddress => 35,
            Shortcut::Vault => 36,
            Shortcut::Print => 37,
            Shortcut::Home => 38,
            Shortcut::ZoomIn => 39,
            Shortcut::ZoomOut => 40,
            Shortcut::ZoomReset => 41,
            Shortcut::Reserved => 42,
            Shortcut::Finder => 43,
            Shortcut::Reader => 44,
            Shortcut::Back => 45,
            Shortcut::Forward => 46,
            Shortcut::Reload => 47,
            Shortcut::ImageZoom => 48,
        }
    }

    pub fn from_id(id: u16) -> Option<Shortcut> {
        Some(match id {
            1 => Shortcut::NewTab,
            2 => Shortcut::CloseTab,
            3 => Shortcut::NextTab,
            4 => Shortcut::PrevTab,
            11..=19 => Shortcut::Tab(usize::from(id - ID_TAB_DIGIT)),
            21..=29 => Shortcut::Space(usize::from(id - ID_SPACE_DIGIT)),
            30 => Shortcut::SpacePrev,
            31 => Shortcut::SpaceNext,
            32 => Shortcut::ToggleCompact,
            33 => Shortcut::SleepSpace,
            34 => Shortcut::NewSpace,
            35 => Shortcut::FocusAddress,
            36 => Shortcut::Vault,
            37 => Shortcut::Print,
            38 => Shortcut::Home,
            39 => Shortcut::ZoomIn,
            40 => Shortcut::ZoomOut,
            41 => Shortcut::ZoomReset,
            42 => Shortcut::Reserved,
            43 => Shortcut::Finder,
            44 => Shortcut::Reader,
            45 => Shortcut::Back,
            46 => Shortcut::Forward,
            47 => Shortcut::Reload,
            48 => Shortcut::ImageZoom,
            _ => return None,
        })
    }

    /// The action of a combination a person may change.
    pub fn of(id: ShortcutId) -> Shortcut {
        match id {
            ShortcutId::NewTab => Shortcut::NewTab,
            ShortcutId::CloseTab => Shortcut::CloseTab,
            ShortcutId::NextTab => Shortcut::NextTab,
            ShortcutId::PrevTab => Shortcut::PrevTab,
            ShortcutId::SpaceNext => Shortcut::SpaceNext,
            ShortcutId::SpacePrev => Shortcut::SpacePrev,
            ShortcutId::SleepSpace => Shortcut::SleepSpace,
            ShortcutId::NewSpace => Shortcut::NewSpace,
            ShortcutId::ToggleCompact => Shortcut::ToggleCompact,
            ShortcutId::FocusAddress => Shortcut::FocusAddress,
            ShortcutId::Home => Shortcut::Home,
            ShortcutId::Print => Shortcut::Print,
            ShortcutId::Vault => Shortcut::Vault,
            ShortcutId::Finder => Shortcut::Finder,
            ShortcutId::Reader => Shortcut::Reader,
            ShortcutId::ImageZoom => Shortcut::ImageZoom,
        }
    }

    /// The fixed combination of back, forward and reload (Alt+Left, Alt+Right,
    /// Ctrl+R); `None` for any other action, and while the person gave that
    /// combination to an action of their own.
    pub fn page_combo(self, settings: &Settings) -> Option<Combo> {
        let combo = match self {
            Shortcut::Back => Combo::pressed(0xff51, false, false, true),
            Shortcut::Forward => Combo::pressed(0xff53, false, false, true),
            Shortcut::Reload => Combo::pressed(u32::from(b'r'), true, false, false),
            _ => return None,
        };
        let taken = ShortcutId::ALL
            .into_iter()
            .any(|id| settings.combo(id) == Some(combo));
        (!taken).then_some(combo)
    }

    /// Every registered key combination under `settings`. None of them
    /// reaches the page.
    pub fn all(settings: &Settings) -> Vec<celestina_app::Shortcut> {
        const DIGIT_ZERO: u32 = 0x30;
        const PAD_PLUS: u32 = 0xffab;
        const PAD_MINUS: u32 = 0xffad;
        const PAD_ZERO: u32 = 0xffb0;
        let mut out = Vec::new();
        for id in ShortcutId::ALL {
            if let Some(combo) = settings.combo(id) {
                register(&mut out, Shortcut::of(id), combo);
            }
        }
        for action in [Shortcut::Back, Shortcut::Forward, Shortcut::Reload] {
            if let Some(combo) = action.page_combo(settings) {
                register(&mut out, action, combo);
            }
        }
        // The vault's gesture never reaches the page, whoever has it (7.5).
        let gesture = ShortcutId::Vault.factory();
        if ShortcutId::ALL
            .into_iter()
            .all(|id| settings.combo(id) != Some(gesture))
        {
            register(&mut out, Shortcut::Reserved, gesture);
        }
        let mut fixed = |action, keysym, shift, alt| {
            out.push(entry(action, keysym, true, shift, alt));
        };
        // Where `+` needs Shift, the plain key (`=`) zooms in too.
        for (action, keysym, shift) in [
            (Shortcut::ZoomIn, u32::from(b'+'), false),
            (Shortcut::ZoomIn, u32::from(b'+'), true),
            (Shortcut::ZoomIn, u32::from(b'='), false),
            (Shortcut::ZoomIn, PAD_PLUS, false),
            (Shortcut::ZoomOut, u32::from(b'-'), false),
            (Shortcut::ZoomOut, PAD_MINUS, false),
            (Shortcut::ZoomReset, DIGIT_ZERO, false),
            (Shortcut::ZoomReset, PAD_ZERO, false),
        ] {
            fixed(action, keysym, shift, false);
        }
        for n in 1..=9usize {
            let digit = DIGIT_ZERO + n as u32;
            fixed(Shortcut::Tab(n), digit, false, false);
            fixed(Shortcut::Space(n), digit, false, true);
        }
        out
    }
}

fn entry(
    action: Shortcut,
    keysym: u32,
    ctrl: bool,
    shift: bool,
    alt: bool,
) -> celestina_app::Shortcut {
    celestina_app::Shortcut {
        id: action.id(),
        keysym,
        ctrl,
        shift,
        alt,
    }
}

/// The keysyms a combination arrives as: with Shift a letter may come in
/// either case, and Shift+Tab has a keysym of its own.
fn register(out: &mut Vec<celestina_app::Shortcut>, action: Shortcut, combo: Combo) {
    let Combo {
        keysym,
        ctrl,
        shift,
        alt,
    } = combo;
    if shift && (0x61..=0x7a).contains(&keysym) {
        out.push(entry(action, keysym - 0x20, ctrl, shift, alt));
    }
    let keysym = if shift && keysym == shortcuts::TAB {
        shortcuts::LEFT_TAB
    } else {
        keysym
    };
    out.push(entry(action, keysym, ctrl, shift, alt));
}

/// The names of the keys in the browser's language.
#[derive(Debug)]
pub struct KeyNames {
    pub ctrl: &'static str,
    pub alt: &'static str,
    pub shift: &'static str,
    /// Shown for an action without keys.
    pub none: &'static str,
    /// The file's word of a key and its name; another key shows in capitals.
    pub keys: &'static [(&'static str, &'static str)],
}

impl KeyNames {
    fn parts(&self, combo: Combo) -> Vec<String> {
        let mut parts: Vec<String> = [
            (combo.ctrl, self.ctrl),
            (combo.alt, self.alt),
            (combo.shift, self.shift),
        ]
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| (*name).to_owned())
        .collect();
        let word = combo.key_word().unwrap_or_default();
        let named = self.keys.iter().find(|(w, _)| *w == word);
        parts.push(named.map_or_else(|| word.to_uppercase(), |(_, n)| (*n).to_owned()));
        parts
    }

    /// The key caps the settings row draws.
    pub fn caps(&self, combo: Option<Combo>) -> Vec<String> {
        combo.map_or_else(|| vec![self.none.to_owned()], |c| self.parts(c))
    }

    /// The label a menu or a tooltip shows; none for an action without keys.
    pub fn label(&self, combo: Option<Combo>) -> Option<String> {
        combo.map(|c| self.parts(c).join("+"))
    }

    /// The label of a fixed Ctrl combination, such as an editing one.
    pub fn ctrl_label(&self, letter: char) -> String {
        self.parts(Combo::pressed(u32::from(letter), true, false, false))
            .join("+")
    }
}

/// What a key pressed while recording asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// A modifier alone: the recording waits for the key.
    Wait,
    Cancel,
    /// Take this combination, or none.
    Take(Option<Combo>),
    Refuse(Refused),
}

/// A key pressed while a video key is recorded: one character, without Ctrl,
/// Alt or Logo, and without Shift for a letter.
pub(crate) fn pressed_video(
    keysym: u32,
    (ctrl, shift, alt, logo): (bool, bool, bool, bool),
) -> VideoPressed {
    match pressed(keysym, false, false, false, false) {
        Pressed::Wait => return VideoPressed::Wait,
        Pressed::Cancel => return VideoPressed::Cancel,
        _ => {}
    }
    if ctrl || alt || logo {
        return VideoPressed::Refuse;
    }
    if keysym == 0xff08 && !shift {
        return VideoPressed::Take(None);
    }
    // The keysyms of Latin-1 are their own characters.
    let typed = matches!(keysym, 0x21..=0x7e | 0xa1..=0xff)
        .then(|| char::from_u32(keysym))
        .flatten();
    match typed {
        Some(c) if !(shift && c.to_lowercase().ne(c.to_uppercase())) => {
            let lower = c.to_lowercase().next().filter(|c| VideoKey::usable(*c));
            lower.map_or(VideoPressed::Refuse, |c| VideoPressed::Take(Some(c)))
        }
        _ => VideoPressed::Refuse,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum VideoPressed {
    Wait,
    Cancel,
    Take(Option<char>),
    Refuse,
}

pub(crate) fn pressed(keysym: u32, ctrl: bool, shift: bool, alt: bool, logo: bool) -> Pressed {
    const BACKSPACE: u32 = 0xff08;
    const ESCAPE: u32 = 0xff1b;
    // Shift to Hyper, AltGr, the mode switch and Num Lock.
    if matches!(keysym, 0xffe1..=0xffee | 0xfe03 | 0xff7e | 0xff7f) {
        Pressed::Wait
    } else if keysym == ESCAPE {
        Pressed::Cancel
    } else if logo {
        // The compositor's key: the window never matches it.
        Pressed::Refuse(Refused::Unusable)
    } else if keysym == BACKSPACE && !(ctrl || shift || alt) {
        Pressed::Take(None)
    } else {
        Pressed::Take(Some(Combo::pressed(keysym, ctrl, shift, alt)))
    }
}
