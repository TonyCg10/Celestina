//! The wallpaper palette: one tone per output, published by the shell and read
//! by every client.
//!
//! `$XDG_STATE_HOME/celestina/palette.toml` is state the shell derives from the
//! wallpapers it paints, not a choice the person made, so it lives in the state
//! directory and not beside `appearance.toml`. Its shape is fixed:
//!
//! ```toml
//! schema_version = 1
//! default = "#c9baa6"
//!
//! [outputs]
//! "DP-1" = "#c9baa6"
//! ```
//!
//! Like the appearance file it is read and written by hand (the workspace has
//! no TOML crate), but it is machine-written, so the reader is strict: any
//! file it does not fully understand reads as [`Palette::default`], which every
//! client paints as "no tone". That covers a file over 64 KiB, text that is not
//! UTF-8 or does not parse, an unknown key or table, a repeated key or output,
//! a `schema_version` other than 1 (or none), a tone that is not exactly `#`
//! and six hex digits, and more than [`MAX_OUTPUTS`] outputs.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use celestina_core::atomic_file;
use celestina_core::xdg;

use crate::SettingsError;

/// The file is a few lines; anything near this is not a palette.
const READ_LIMIT: u64 = 64 * 1024;

/// More outputs than this is not a desktop; the file is then read as no tone.
pub const MAX_OUTPUTS: usize = 16;

const SCHEMA_VERSION: &str = "schema_version";
const DEFAULT_KEY: &str = "default";
const OUTPUTS_TABLE: &str = "[outputs]";

/// The tone of each output's wallpaper, and the one a client without a known
/// output takes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    /// Output name (`DP-1`) to tone, `[r, g, b]`.
    pub outputs: BTreeMap<String, [u8; 3]>,
    /// The tone for an output not listed; `None` means no tone at all.
    pub default: Option<[u8; 3]>,
}

impl Palette {
    /// A palette of `outputs` whose `default` is their most common tone; on a
    /// tie, the tone of the output whose name sorts first. No outputs, no
    /// default.
    #[must_use]
    pub fn with_default(outputs: BTreeMap<String, [u8; 3]>) -> Palette {
        let mut counts: BTreeMap<[u8; 3], usize> = BTreeMap::new();
        for tone in outputs.values() {
            *counts.entry(*tone).or_insert(0) += 1;
        }
        let mut default: Option<([u8; 3], usize)> = None;
        // Name order, and only a strictly higher count replaces the choice, so
        // the first name among tied tones wins.
        for tone in outputs.values() {
            let count = counts.get(tone).copied().unwrap_or(0);
            if default.is_none_or(|(_, best)| count > best) {
                default = Some((*tone, count));
            }
        }
        Palette {
            outputs,
            default: default.map(|(tone, _)| tone),
        }
    }
}

/// `$XDG_STATE_HOME/celestina/palette.toml`, else
/// `$HOME/.local/state/celestina/palette.toml`.
///
/// When neither base is an absolute path this answers the relative
/// `celestina/palette.toml` for messages only, and [`load`] and [`save`]
/// refuse to use it.
#[must_use]
pub fn path() -> PathBuf {
    located().unwrap_or_else(|| PathBuf::from("celestina").join("palette.toml"))
}

pub(crate) fn located() -> Option<PathBuf> {
    xdg::state_home().map(|home| home.join("celestina").join("palette.toml"))
}

/// The published palette, or [`Palette::default`] for a missing, unreadable or
/// malformed file (logged, and the file is left as it is).
#[must_use]
pub fn load() -> Palette {
    located().map_or_else(Palette::default, |path| load_from(&path))
}

/// Publishes `value`, atomically (a temporary sibling renamed over the file),
/// creating the directory private (`0700`) if it is missing, or tightening an
/// existing one of this user's to `0700`. A palette with no outputs removes
/// the file instead, and succeeds when there is none.
///
/// # Errors
///
/// [`SettingsError::NoStateHome`] without a state directory, and
/// [`SettingsError::Write`] when the file cannot be written or removed, or the
/// palette has more than [`MAX_OUTPUTS`] outputs (it would read back as no
/// tone, so it is not written).
pub fn save(value: &Palette) -> Result<(), SettingsError> {
    let path = located().ok_or(SettingsError::NoStateHome)?;
    save_to(&path, value)
}

pub(crate) fn save_to(path: &Path, value: &Palette) -> Result<(), SettingsError> {
    let write_error = |source| SettingsError::Write {
        path: path.to_path_buf(),
        source,
    };
    if value.outputs.is_empty() {
        return match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(write_error(error)),
        };
    }
    if value.outputs.len() > MAX_OUTPUTS {
        return Err(write_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "more outputs than a palette file holds",
        )));
    }
    // The state directory is private (0700), as the clipboard store makes
    // it: whoever writes into it first must not leave it open to others.
    if let Some(directory) = path.parent() {
        xdg::ensure_private_dir(directory).map_err(|error| write_error(io::Error::other(error)))?;
    }
    atomic_file::replace(path, render(value).as_bytes()).map_err(write_error)
}

/// [`load`] for a path already located: the watcher's re-read.
pub(crate) fn load_from(path: &Path) -> Palette {
    let bytes = match atomic_file::read_bounded(path, READ_LIMIT) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Palette::default(),
        Err(error) => {
            eprintln!("celestina-settings: using no wallpaper tone: {error}");
            return Palette::default();
        }
    };
    let Ok(text) = String::from_utf8(bytes) else {
        eprintln!(
            "celestina-settings: using no wallpaper tone: {} is not UTF-8",
            path.display()
        );
        return Palette::default();
    };
    match parse(&text) {
        Ok(value) => value,
        Err(reason) => {
            eprintln!(
                "celestina-settings: using no wallpaper tone: {}: {reason}",
                path.display()
            );
            Palette::default()
        }
    }
}

fn render(value: &Palette) -> String {
    let mut text = String::from("schema_version = 1\n");
    if let Some(tone) = value.default {
        text.push_str(&format!("{DEFAULT_KEY} = \"{}\"\n", hex(tone)));
    }
    text.push_str("\n[outputs]\n");
    for (name, tone) in &value.outputs {
        text.push_str(&format!("{} = \"{}\"\n", quote(name), hex(*tone)));
    }
    text
}

pub(crate) fn hex(tone: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", tone[0], tone[1], tone[2])
}

/// `name` as a TOML basic string.
fn quote(name: &str) -> String {
    let mut quoted = String::with_capacity(name.len() + 2);
    quoted.push('"');
    for character in name.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            '\r' => quoted.push_str("\\r"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            control if control.is_control() => {
                quoted.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The basic string at the start of `text` and what follows it. `None` for a
/// string that is not closed, a bad escape, or a raw control character.
fn basic_string(text: &str) -> Option<(String, &str)> {
    let mut characters = text.strip_prefix('"')?.char_indices();
    let mut value = String::new();
    while let Some((index, character)) = characters.next() {
        match character {
            '"' => {
                let rest = &text[index + 2..];
                return Some((value, rest));
            }
            '\\' => {
                let (_, escape) = characters.next()?;
                match escape {
                    '"' => value.push('"'),
                    '\\' => value.push('\\'),
                    'n' => value.push('\n'),
                    't' => value.push('\t'),
                    'r' => value.push('\r'),
                    'b' => value.push('\u{8}'),
                    'f' => value.push('\u{c}'),
                    'u' | 'U' => {
                        let digits = if escape == 'u' { 4 } else { 8 };
                        let mut code = 0u32;
                        for _ in 0..digits {
                            let (_, digit) = characters.next()?;
                            code = code.checked_mul(16)?.checked_add(digit.to_digit(16)?)?;
                        }
                        value.push(char::from_u32(code)?);
                    }
                    _ => return None,
                }
            }
            control if control.is_control() && control != '\t' => return None,
            other => value.push(other),
        }
    }
    None
}

/// Whether what follows a value is nothing or a comment.
fn only_comment(rest: &str) -> bool {
    let rest = rest.trim();
    rest.is_empty() || rest.starts_with('#')
}

/// A tone: exactly `#` and six hex digits.
fn tone(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// `"..."` then a comment or nothing, read as a tone.
fn tone_value(text: &str) -> Result<[u8; 3], String> {
    let (inner, rest) = basic_string(text.trim_start()).ok_or("a value is not a string")?;
    if !only_comment(rest) {
        return Err("text after a value".to_owned());
    }
    tone(&inner).ok_or_else(|| format!("{inner:?} is not #rrggbb"))
}

fn parse(text: &str) -> Result<Palette, String> {
    let mut palette = Palette::default();
    let mut version_seen = false;
    let mut in_outputs = false;
    let mut outputs_seen = false;
    let mut default_seen = false;
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let fail = |reason: &str| format!("line {number}: {reason}");
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            let header = line.split('#').next().unwrap_or(line).trim();
            if header != OUTPUTS_TABLE || outputs_seen {
                return Err(fail("an unknown or repeated table"));
            }
            outputs_seen = true;
            in_outputs = true;
            continue;
        }
        if in_outputs {
            let (name, rest) = basic_string(line).ok_or_else(|| fail("a name is not quoted"))?;
            let value = rest
                .trim_start()
                .strip_prefix('=')
                .ok_or_else(|| fail("no ="))?;
            let value = tone_value(value).map_err(|reason| fail(&reason))?;
            if palette.outputs.insert(name, value).is_some() {
                return Err(fail("an output is repeated"));
            }
            if palette.outputs.len() > MAX_OUTPUTS {
                return Err(fail("too many outputs"));
            }
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| fail("no ="))?;
        match key.trim() {
            SCHEMA_VERSION => {
                if std::mem::replace(&mut version_seen, true) {
                    return Err(fail("schema_version is repeated"));
                }
                let number_text = value.split('#').next().unwrap_or(value).trim();
                if number_text != "1" {
                    return Err(fail("schema_version is not 1"));
                }
            }
            DEFAULT_KEY => {
                if std::mem::replace(&mut default_seen, true) {
                    return Err(fail("default is repeated"));
                }
                palette.default = Some(tone_value(value).map_err(|reason| fail(&reason))?);
            }
            _ => return Err(fail("an unknown key")),
        }
    }
    if version_seen {
        Ok(palette)
    } else {
        Err("no schema_version".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{load_from, save_to, Palette};
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("celestina-palette-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("a scratch directory");
            Self(root)
        }

        fn file(&self) -> PathBuf {
            self.0.join("celestina").join("palette.toml")
        }

        fn write(&self, text: impl AsRef<[u8]>) {
            std::fs::create_dir_all(self.0.join("celestina")).expect("the directory");
            std::fs::write(self.file(), text).expect("the file");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn outputs(entries: &[(&str, [u8; 3])]) -> BTreeMap<String, [u8; 3]> {
        entries
            .iter()
            .map(|(name, tone)| ((*name).to_owned(), *tone))
            .collect()
    }

    const X: [u8; 3] = [0xc9, 0xba, 0xa6];
    const Y: [u8; 3] = [0x10, 0x20, 0x30];

    fn names(directory: &Path) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(directory)
            .expect("a directory")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_missing_file_loads_as_the_default() {
        let scratch = Scratch::new("missing");
        assert_eq!(load_from(&scratch.file()), Palette::default());
    }

    #[test]
    fn two_outputs_and_the_default_round_trip_with_awkward_names() {
        let scratch = Scratch::new("round-trip");
        let value = Palette {
            outputs: outputs(&[
                ("DP-1", X),
                ("Dell \"U2720Q\" \\ bay\t2\u{1}", Y),
                ("naïve \u{7f}", X),
            ]),
            default: Some(Y),
        };
        save_to(&scratch.file(), &value).expect("saved");
        assert_eq!(load_from(&scratch.file()), value);
    }

    #[test]
    fn the_file_is_written_in_the_documented_shape() {
        let scratch = Scratch::new("shape");
        let value = Palette {
            outputs: outputs(&[("DP-1", X)]),
            default: Some(X),
        };
        save_to(&scratch.file(), &value).expect("saved");
        assert_eq!(
            std::fs::read_to_string(scratch.file()).expect("the file"),
            "schema_version = 1\ndefault = \"#c9baa6\"\n\n[outputs]\n\"DP-1\" = \"#c9baa6\"\n"
        );
    }

    #[test]
    fn a_hand_written_file_with_comments_and_upper_case_loads() {
        let scratch = Scratch::new("hand");
        scratch.write(
            "# mine\nschema_version = 1 # now\ndefault = \"#C9BAA6\"\n\n[outputs]\n\"A # b\" = \"#102030\" # tone\n",
        );
        let loaded = load_from(&scratch.file());
        assert_eq!(loaded.default, Some(X));
        assert_eq!(loaded.outputs, outputs(&[("A # b", Y)]));
    }

    #[test]
    fn a_file_over_64_kib_loads_as_the_default() {
        let scratch = Scratch::new("huge");
        let mut text = String::from("schema_version = 1\ndefault = \"#c9baa6\"\n");
        text.push_str(&"#".repeat(64 * 1024 + 1));
        text.push('\n');
        scratch.write(text);
        assert_eq!(load_from(&scratch.file()), Palette::default());
    }

    #[test]
    fn text_that_does_not_parse_loads_as_the_default() {
        for text in [
            "this is not toml",
            "schema_version = 1\ndefault = \"#c9baa6\"\n[outputs]\n\"DP-1\" = \"#c9baa",
            "schema_version = 1\n[outputs]\nDP-1 = \"#c9baa6\"\n",
            "schema_version = 1\n[outputs]\n\"DP-1\" = \"#c9baa6\"\n\"DP-1\" = \"#102030\"\n",
            "schema_version = 1\n[outputs]\n\"bad\\q\" = \"#c9baa6\"\n",
            "schema_version = 1\nsurprise = 3\n",
            "schema_version = 1\n[other]\nx = 1\n",
            "default = \"#c9baa6\"\n",
            "schema_version = 1\ndefault = \"#c9baa6\"\ndefault = \"#102030\"\n",
        ] {
            let scratch = Scratch::new("garbage");
            scratch.write(text);
            assert_eq!(load_from(&scratch.file()), Palette::default(), "{text:?}");
        }
        let scratch = Scratch::new("binary");
        scratch.write([0xff, 0xfe, 0x00, 0x80]);
        assert_eq!(load_from(&scratch.file()), Palette::default());
    }

    #[test]
    fn another_schema_version_loads_as_the_default() {
        let scratch = Scratch::new("schema");
        scratch
            .write("schema_version = 2\ndefault = \"#c9baa6\"\n[outputs]\n\"A\" = \"#c9baa6\"\n");
        assert_eq!(load_from(&scratch.file()), Palette::default());
    }

    #[test]
    fn a_tone_that_is_not_rrggbb_loads_as_the_default() {
        for tone in [
            "c9baa6",
            "#c9baa",
            "#c9baa66",
            "#c9baaz",
            "#fff",
            "rgb(1,2,3)",
            "#c9ba a6",
            "",
            "#+9baa6",
        ] {
            let scratch = Scratch::new("tone");
            scratch.write(format!(
                "schema_version = 1\n[outputs]\n\"A\" = \"{tone}\"\n"
            ));
            assert_eq!(load_from(&scratch.file()), Palette::default(), "{tone:?}");
            scratch.write(format!("schema_version = 1\ndefault = \"{tone}\"\n"));
            assert_eq!(load_from(&scratch.file()), Palette::default(), "{tone:?}");
        }
    }

    #[test]
    fn more_than_sixteen_outputs_load_as_the_default() {
        let scratch = Scratch::new("many");
        let mut text = String::from("schema_version = 1\ndefault = \"#c9baa6\"\n[outputs]\n");
        for index in 0..17 {
            text.push_str(&format!("\"O-{index}\" = \"#c9baa6\"\n"));
        }
        scratch.write(&text);
        assert_eq!(load_from(&scratch.file()), Palette::default());
        // Sixteen is allowed.
        let sixteen = text.replace("\"O-16\" = \"#c9baa6\"\n", "");
        scratch.write(&sixteen);
        assert_eq!(load_from(&scratch.file()).outputs.len(), 16);
    }

    #[test]
    fn saving_more_than_sixteen_outputs_is_refused_and_leaves_the_file() {
        let scratch = Scratch::new("refuse");
        let keep = Palette::with_default(outputs(&[("A", X)]));
        save_to(&scratch.file(), &keep).expect("saved");
        let many: BTreeMap<String, [u8; 3]> =
            (0..17).map(|index| (format!("O-{index}"), X)).collect();
        assert!(save_to(&scratch.file(), &Palette::with_default(many)).is_err());
        assert_eq!(load_from(&scratch.file()), keep);
    }

    #[test]
    fn with_default_takes_the_most_common_tone_and_breaks_ties_by_name() {
        let three = Palette::with_default(outputs(&[("A", X), ("B", Y), ("C", Y)]));
        assert_eq!(three.default, Some(Y));
        let tie = Palette::with_default(outputs(&[("A", X), ("B", Y)]));
        assert_eq!(tie.default, Some(X));
        let tie_reversed = Palette::with_default(outputs(&[("A", Y), ("B", X)]));
        assert_eq!(tie_reversed.default, Some(Y));
        assert_eq!(Palette::with_default(BTreeMap::new()).default, None);
        assert_eq!(three.outputs.len(), 3);
    }

    #[test]
    fn a_save_leaves_no_temporary_file_and_replaces_the_target() {
        let scratch = Scratch::new("atomic");
        let first = Palette::with_default(outputs(&[("A", X)]));
        let second = Palette::with_default(outputs(&[("A", Y), ("B", Y)]));
        save_to(&scratch.file(), &first).expect("first");
        save_to(&scratch.file(), &second).expect("second");
        assert_eq!(names(&scratch.0.join("celestina")), ["palette.toml"]);
        assert_eq!(load_from(&scratch.file()), second);
    }

    #[test]
    fn saving_an_empty_palette_removes_the_file_and_succeeds_without_one() {
        let scratch = Scratch::new("empty");
        save_to(&scratch.file(), &Palette::default()).expect("no file, no error");
        assert!(!scratch.file().exists());
        save_to(
            &scratch.file(),
            &Palette::with_default(outputs(&[("A", X)])),
        )
        .expect("saved");
        assert!(scratch.file().exists());
        save_to(&scratch.file(), &Palette::default()).expect("removed");
        assert!(!scratch.file().exists());
    }

    #[test]
    fn a_save_creates_a_missing_directory() {
        let scratch = Scratch::new("mkdir");
        assert!(!scratch.0.join("celestina").exists());
        save_to(
            &scratch.file(),
            &Palette::with_default(outputs(&[("A", X)])),
        )
        .expect("saved");
        assert!(scratch.file().is_file());
    }

    #[test]
    fn a_save_makes_the_directory_private() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("private");
        let mode = |path: &Path| {
            std::fs::metadata(path)
                .expect("the directory")
                .permissions()
                .mode()
                & 0o777
        };
        let directory = scratch.0.join("celestina");
        let saved = Palette::with_default(outputs(&[("A", X)]));
        save_to(&scratch.file(), &saved).expect("created");
        assert_eq!(mode(&directory), 0o700, "a new directory");
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o755))
            .expect("opened");
        save_to(&scratch.file(), &saved).expect("tightened");
        assert_eq!(mode(&directory), 0o700, "an open one of this user's");
    }
}
