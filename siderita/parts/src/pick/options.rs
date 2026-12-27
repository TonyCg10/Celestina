//! The portal file chooser's D-Bus options and results: `choices`,
//! `current_filter`, `current_file`, the parent window word and `SaveFiles`
//! names. Everything read here comes from another process and is bounded.

use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use zbus::zvariant::{OwnedValue, Value};

use super::{filters_from, Choice, Filter, Picked};

pub type Options = HashMap<String, OwnedValue>;

/// A filter as the portal serializes it, `(sa(us))`.
pub type WireFilter = (String, Vec<(u32, String)>);

/// A choice as the portal serializes it, `(ssa(ss)s)`.
type WireChoice = (String, String, Vec<(String, String)>, String);

pub const MAX_CHOICES: usize = 16;
pub const MAX_OPTIONS: usize = 64;
/// Longest label or id of a choice or option, and accept label, in chars.
pub const MAX_LABEL: usize = 256;
const MAX_PATH_BYTES: usize = 4096;
/// A Wayland message holds 4096 bytes; a longer handle would end the
/// connection.
const MAX_PARENT_BYTES: usize = 512;

/// A label without its mnemonic marks: `_Abrir` is `Abrir`, `__` is `_`.
pub fn strip_mnemonic(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        match c {
            '_' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

/// The `parent_window` word of a Wayland caller with a handle of sane length;
/// anything else opens a window with no parent.
pub fn parent_handle(word: &str) -> Option<String> {
    let handle = word.strip_prefix("wayland:")?;
    (!handle.is_empty() && word.len() <= MAX_PARENT_BYTES).then(|| word.to_owned())
}

pub fn bool_option(options: &Options, key: &str) -> bool {
    options
        .get(key)
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(false)
}

pub fn string_option(options: &Options, key: &str) -> Option<String> {
    options
        .get(key)
        .and_then(|value| String::try_from(value.try_clone().ok()?).ok())
}

/// A NUL-terminated byte string option, cut at the NUL.
fn path_option(options: &Options, key: &str) -> Option<PathBuf> {
    let value = options.get(key)?;
    let mut bytes = Vec::<u8>::try_from(value.try_clone().ok()?).ok()?;
    if let Some(end) = bytes.iter().position(|byte| *byte == 0) {
        bytes.truncate(end);
    }
    (!bytes.is_empty()).then(|| celestina_core::percent::path_from_bytes(&bytes))
}

fn typed<T: TryFrom<OwnedValue>>(options: &Options, key: &str) -> Option<T> {
    T::try_from(options.get(key)?.try_clone().ok()?).ok()
}

pub fn current_folder(options: &Options) -> Option<PathBuf> {
    path_option(options, "current_folder")
}

/// The file being saved again: an absolute path of sane length.
pub fn current_file(options: &Options) -> Option<PathBuf> {
    path_option(options, "current_file")
        .filter(|path| path.is_absolute() && path.as_os_str().len() <= MAX_PATH_BYTES)
}

/// The caller's filters and the one to start on.
#[derive(Debug, Default)]
pub struct Filtering {
    pub filters: Vec<Filter>,
    pub current: Option<Filter>,
    /// `filters` as the caller wrote them, to answer in its own words.
    pub wire: Vec<WireFilter>,
}

/// `filters` and `current_filter`; a current one not in the list is added.
pub fn filtering(options: &Options) -> Filtering {
    let mut wire: Vec<WireFilter> = typed(options, "filters").unwrap_or_default();
    let current: Option<WireFilter> = typed(options, "current_filter");
    let current = current.map(|current| {
        let at = wire.iter().position(|one| *one == current);
        at.unwrap_or_else(|| {
            wire.push(current);
            wire.len() - 1
        })
    });
    let filters = filters_from(wire.clone());
    Filtering {
        current: current.and_then(|at| filters.get(at).cloned()),
        filters,
        wire,
    }
}

/// `text` as one line of at most [`MAX_LABEL`] chars, mnemonics gone.
pub fn label(text: &str) -> String {
    if text.chars().nth(MAX_LABEL).is_some() {
        eprintln!("siderita: a portal label was cut to {MAX_LABEL} characters");
    }
    let cut: String = text
        .chars()
        .take(MAX_LABEL)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    strip_mnemonic(&cut)
}

/// An id goes back to the caller as it came, so a long one is not cut: its
/// choice or option is left out.
fn fits(id: &str) -> bool {
    id.chars().nth(MAX_LABEL).is_none()
}

/// The `choices` option, bounded. A choice with no options is a check box.
pub fn choices(options: &Options) -> Vec<Choice> {
    let list: Vec<WireChoice> = typed(options, "choices").unwrap_or_default();
    if list.len() > MAX_CHOICES {
        eprintln!(
            "siderita: {} portal choices, {MAX_CHOICES} kept",
            list.len()
        );
    }
    list.into_iter()
        .take(MAX_CHOICES)
        .filter_map(|(id, name, options, selected)| {
            if options.len() > MAX_OPTIONS {
                eprintln!(
                    "siderita: {} portal options, {MAX_OPTIONS} kept",
                    options.len()
                );
            }
            let check = options.is_empty();
            let options: Vec<(String, String)> = options
                .into_iter()
                .take(MAX_OPTIONS)
                .filter(|(id, _)| fits(id))
                .map(|(id, name)| (id, label(&name)))
                .collect();
            let selected = if check {
                (selected == "true").to_string()
            } else {
                let known = options.iter().any(|(id, _)| *id == selected);
                if known {
                    selected
                } else {
                    options.first()?.0.clone()
                }
            };
            if !fits(&id) {
                eprintln!("siderita: a portal choice with an oversized id was left out");
                return None;
            }
            Some(Choice {
                id,
                label: label(&name),
                options,
                selected,
            })
        })
        .collect()
}

/// Adds `choices` and `current_filter` to the results of an accepted call.
pub fn picked_results(results: &mut Options, picked: Picked, mut wire: Vec<WireFilter>) {
    let mut put = |key: &str, value: Value<'_>| {
        if let Ok(value) = OwnedValue::try_from(value) {
            results.insert(key.to_owned(), value);
        }
    };
    if !picked.choices.is_empty() {
        put("choices", Value::from(picked.choices));
    }
    if let Some(at) = picked.filter.filter(|at| *at < wire.len()) {
        put("current_filter", Value::from(wire.swap_remove(at)));
    }
}

/// The names `SaveFiles` asked for, stripped of any directory.
pub fn file_names(options: &Options) -> Vec<OsString> {
    let raw: Vec<Vec<u8>> = typed(options, "files").unwrap_or_default();
    raw.into_iter()
        .filter_map(|bytes| {
            let trimmed: Vec<u8> = bytes.into_iter().take_while(|byte| *byte != 0).collect();
            let name = celestina_core::percent::path_from_bytes(&trimmed);
            let name = name.file_name()?.to_os_string();
            (name != OsStr::new(".") && name != OsStr::new("..")).then_some(name)
        })
        .collect()
}

/// `names` inside `folder`, none over an existing file and no two alike:
/// a taken name gets ` (2)`, ` (3)` before its extension.
pub fn compose_save_files(folder: &Path, names: &[OsString]) -> Vec<PathBuf> {
    let mut taken: Vec<PathBuf> = Vec::with_capacity(names.len());
    for name in names {
        let mut candidate = folder.join(name);
        let mut attempt = 2u32;
        while taken.contains(&candidate) || std::fs::symlink_metadata(&candidate).is_ok() {
            candidate = folder.join(numbered(name, attempt));
            let Some(next) = attempt.checked_add(1) else {
                break;
            };
            attempt = next;
        }
        taken.push(candidate);
    }
    taken
}

fn numbered(name: &OsStr, attempt: u32) -> OsString {
    let as_path = Path::new(name);
    let stem = as_path.file_stem().unwrap_or(name);
    let mut out = OsString::from(stem);
    out.push(format!(" ({attempt})"));
    if let Some(extension) = as_path.extension() {
        out.push(".");
        out.push(extension);
    }
    out
}
