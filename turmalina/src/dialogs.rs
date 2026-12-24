//! The two dialogs of the action menu (the 360 modal): "Tecla o atajo"
//! takes the next chord pressed, "Ejecutar orden" one line split into argv.

use celestina_app::{
    controls::{button, text_field, ButtonKind},
    modal::{sized, DialogSize},
    Shortcut, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, FieldId, Key, View};
use turmalina_core::{
    action::{Argv, ArgvError, Chord, CHORD_MAX},
    KeyName,
};

use crate::{copy, look};

/// Chord keys the dialog cannot take because it uses them itself.
const DIALOG_KEYS: [KeyName; 4] = [
    KeyName::Enter,
    KeyName::Tab,
    KeyName::Space,
    KeyName::Escape,
];

/// The command dialog's field.
pub const COMMAND_FIELD: FieldId = FieldId(0x7475_0001);

pub fn command_field_key() -> Key {
    Key::named("turmalina-command-field")
}

pub fn accept_key() -> Key {
    Key::named("turmalina-dialog-accept")
}

pub fn cancel_key() -> Key {
    Key::named("turmalina-dialog-cancel")
}

/// "Tecla o atajo...": the chord pressed last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChordDialog {
    keys: Vec<KeyName>,
}

impl ChordDialog {
    /// A chord was pressed: it replaces the one shown. Keys past the
    /// fourth are dropped.
    pub fn press(&mut self, keys: &[KeyName]) {
        self.keys = keys.iter().copied().take(CHORD_MAX).collect();
    }

    pub fn keys(&self) -> &[KeyName] {
        &self.keys
    }

    /// The chord "Aceptar" keeps; `None` while nothing was pressed.
    pub fn chord(&self) -> Option<Chord> {
        Chord::new(self.keys.clone()).ok()
    }
}

/// "Ejecutar orden...": the line as typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandDialog {
    pub text: String,
}

impl CommandDialog {
    pub fn argv(&self) -> Result<Argv, ArgvError> {
        Argv::new(split_argv(&self.text))
    }
}

/// `text` split into arguments on spaces; a double quote groups what is
/// inside it (the quotes go), and nothing else is expanded: no escapes, no
/// variables, no globs.
pub fn split_argv(text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

pub const fn argv_message(error: &ArgvError) -> &'static str {
    match error {
        ArgvError::Empty => copy::COMMAND_EMPTY,
        ArgvError::TooManyArgs => copy::COMMAND_TOO_MANY,
        ArgvError::ArgTooLong | ArgvError::TooLong => copy::COMMAND_TOO_LONG,
    }
}

/// The keysym a key produces, as the window's shortcuts name it.
fn keysym(key: KeyName) -> Option<u32> {
    use KeyName as K;
    let code = key.name().as_bytes();
    if let [c @ b'a'..=b'z'] = code {
        return Some(u32::from(*c));
    }
    if let [c @ b'0'..=b'9'] = code {
        return Some(u32::from(*c));
    }
    let function = key
        .name()
        .strip_prefix('f')
        .and_then(|n| n.parse::<u32>().ok());
    if let Some(n @ 1..=24) = function {
        return Some(0xffbd + n);
    }
    Some(match key {
        K::Up => 0xff52,
        K::Down => 0xff54,
        K::Left => 0xff51,
        K::Right => 0xff53,
        K::Backspace => 0xff08,
        K::Delete => 0xffff,
        K::Insert => 0xff63,
        K::Home => 0xff50,
        K::End => 0xff57,
        K::PageUp => 0xff55,
        K::PageDown => 0xff56,
        K::PlayPause => 0x1008_ff14,
        K::NextTrack => 0x1008_ff17,
        K::PreviousTrack => 0x1008_ff16,
        K::Mute => 0x1008_ff12,
        K::VolumeDown => 0x1008_ff11,
        K::VolumeUp => 0x1008_ff13,
        _ => return None,
    })
}

/// The punctuation the table registers only to say it cannot be used.
const UNUSABLE: &[u8] = b";',./[]-=\\`";

/// What a captured shortcut means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Captured {
    /// These keys, modifiers first.
    Keys(Vec<KeyName>),
    /// A key `keys.rs` does not know.
    Unknown,
}

struct Entry {
    shortcut: Shortcut,
    captured: Captured,
}

/// Every shortcut the window registers for the chord dialog, the id being
/// the position: the keys of `keys.rs` that are not modifiers (the dialog
/// keeps Enter, Tab, Space and Escape for itself), alone and with Ctrl,
/// Shift and Alt in every mix, and some punctuation that only answers
/// "unknown key". The window claims them only while the dialog is open.
pub fn shortcuts() -> Vec<Shortcut> {
    table().into_iter().map(|entry| entry.shortcut).collect()
}

/// What shortcut `id` of [`shortcuts`] captured.
pub fn captured(id: u16) -> Option<Captured> {
    table()
        .into_iter()
        .nth(usize::from(id))
        .map(|entry| entry.captured)
}

fn table() -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut id = 0u16;
    let mut push = |keysym: u32, mods: (bool, bool, bool), captured: Captured| {
        entries.push(Entry {
            shortcut: Shortcut {
                id,
                keysym,
                ctrl: mods.0,
                shift: mods.1,
                alt: mods.2,
            },
            captured,
        });
        id += 1;
    };
    for key in KeyName::ALL.iter().copied() {
        if DIALOG_KEYS.contains(&key) {
            continue;
        }
        let Some(sym) = keysym(key) else { continue };
        let letter = key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_lowercase();
        let digit = key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_digit();
        for bits in 0..8u8 {
            let (ctrl, shift, alt) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            // A shifted digit is another keysym on each layout.
            if shift && digit {
                continue;
            }
            let shown = if shift && letter { sym - 0x20 } else { sym };
            let mut keys = Vec::new();
            if ctrl {
                keys.push(KeyName::CtrlLeft);
            }
            if shift {
                keys.push(KeyName::ShiftLeft);
            }
            if alt {
                keys.push(KeyName::AltLeft);
            }
            keys.push(key);
            push(shown, (ctrl, shift, alt), Captured::Keys(keys));
        }
    }
    for symbol in UNUSABLE {
        for mods in [
            (false, false, false),
            (true, false, false),
            (false, false, true),
        ] {
            push(u32::from(*symbol), mods, Captured::Unknown);
        }
    }
    entries
}

pub(crate) fn heading(words: &str, cx: &ViewCx<'_>) -> View {
    look::text(
        Key::named("turmalina-dialog-title"),
        words,
        cx.theme.type_scale.title,
        Weight::Regular,
        Role::TextHi,
    )
}

pub(crate) fn detail(words: &str, cx: &ViewCx<'_>) -> View {
    look::text(
        Key::named("turmalina-dialog-detail"),
        words,
        cx.theme.type_scale.body,
        Weight::Regular,
        Role::TextLo,
    )
}

pub(crate) fn buttons(accept_enabled: bool, cx: &ViewCx<'_>) -> View {
    look::at_end(
        view::row(Key::named("turmalina-dialog-buttons"))
            .gap(spacing::SM)
            .child(button(
                cancel_key(),
                copy::CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ))
            .child(button(
                accept_key(),
                copy::ACCEPT,
                ButtonKind::Main,
                accept_enabled,
                cx,
            )),
    )
}

/// The chord dialog: the keys pressed as caps, or the invitation to press.
pub fn chord_view(dialog: &ChordDialog, cx: &ViewCx<'_>) -> View {
    let mut shown = look::middle(view::row(Key::named("turmalina-chord-keys")).gap(spacing::XS));
    if dialog.keys().is_empty() {
        shown = shown.child(look::text(
            Key::named("turmalina-chord-waiting"),
            copy::CHORD_WAITING,
            cx.theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    for (index, key) in dialog.keys().iter().enumerate() {
        let cap = look::centred(
            view::row(Key::indexed("turmalina-chord-cap", index as u64))
                .height(look::KEY_CAP)
                .radius(look::KEY_CAP_RADIUS)
                .fill(Role::ControlFill)
                .padding_xy(spacing::MD, 0.0),
        )
        .child(look::text(
            Key::indexed("turmalina-chord-cap-name", index as u64),
            &copy::key_name(*key),
            cx.theme.type_scale.body,
            Weight::Semibold,
            Role::TextHi,
        ));
        shown = shown.child(cap);
    }
    let body = view::col(Key::named("turmalina-chord-body"))
        .gap(spacing::MD)
        .child(heading(copy::CHORD_TITLE, cx))
        .child(detail(copy::CHORD_DETAIL, cx))
        .child(shown)
        .child(buttons(dialog.chord().is_some(), cx));
    sized(DialogSize::Base, body)
}

/// The command dialog: one field, and what is wrong with the line.
pub fn command_view(dialog: &CommandDialog, cx: &ViewCx<'_>) -> View {
    let error = match dialog.argv() {
        Err(ArgvError::Empty) | Ok(_) => None,
        Err(error) => Some(argv_message(&error)),
    };
    let body = view::col(Key::named("turmalina-command-body"))
        .gap(spacing::MD)
        .child(heading(copy::COMMAND_TITLE, cx))
        .child(detail(copy::COMMAND_DETAIL, cx))
        .child(text_field(
            command_field_key(),
            COMMAND_FIELD,
            copy::COMMAND_PLACEHOLDER,
            error,
            true,
            cx,
        ))
        .child(buttons(dialog.argv().is_ok(), cx));
    sized(DialogSize::Base, body)
}
