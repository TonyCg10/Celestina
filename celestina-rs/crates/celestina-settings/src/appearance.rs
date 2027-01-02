//! The appearance file: `reduced_motion`, `text_scale`, `density`, `roundness`
//! and the screen corners, among others, in the root table.
//! The `[material]` table is [`crate::material`]'s; an old `wallpaper_tint` key is kept and ignored.
//!
//! The file is TOML, but this module reads and rewrites only its own keys in
//! the root table, line by line. That is what lets [`save`] keep every other
//! line — an unknown key a later release added, a comment the author wrote —
//! byte for byte, which a parse-and-serialise round trip through a TOML
//! library would not. Lines this module does not recognise are kept and
//! ignored; a known key with a value it cannot read makes the whole file
//! malformed, and [`load`] then answers the defaults without touching it.
//! `density` and `roundness` are the exception: an unknown value of either falls
//! back to that key's default alone.

use std::path::{Path, PathBuf};

use celestina_core::atomic_file;
use celestina_core::xdg;
use celestina_tokens::{Density, Roundness};

use crate::motion::{
    AnimationSpeed, ContentChange, CornerRadius, EdgeHeight, Feel, ScreenCorners, ScrollEdgeMode,
    ShadeStrength,
};

use crate::SettingsError;

/// The variable that forces reduced motion on, whatever the file says: the
/// suite's development and accessibility override since before the file
/// existed.
const REDUCED_MOTION_VARIABLE: &str = "CELESTINA_REDUCED_MOTION";

/// The file is a few lines; anything near this is not an appearance file.
pub(crate) const READ_LIMIT: u64 = 64 * 1024;

const REDUCED_MOTION_KEY: &str = "reduced_motion";
const TEXT_SCALE_KEY: &str = "text_scale";
const DENSITY_KEY: &str = "density";
const ROUNDNESS_KEY: &str = "roundness";
const ANIMATION_SPEED_KEY: &str = "animation_speed";
const CONTENT_CHANGE_KEY: &str = "content_change";
const PRESS_KEY: &str = "press_recoil";
const BOUNCE_KEY: &str = "bounce";
const SCROLL_EDGE_KEY: &str = "scroll_edge";
const SCROLL_EDGE_HEIGHT_KEY: &str = "scroll_edge_height";
const SCROLL_SHADE_KEY: &str = "scroll_shade";
const CORNER_RADIUS_KEY: &str = "screen_corner_radius";
const CORNERS_FULLSCREEN_KEY: &str = "screen_corners_over_fullscreen";
/// How many root keys this module owns.
const KEYS: usize = 13;

/// How large the suite draws its text, as a factor on the theme's type roles.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum TextScale {
    Compact,
    #[default]
    Normal,
    Large,
    Larger,
}

impl TextScale {
    /// The factor `CelestinaTheme.textScale` takes.
    #[must_use]
    pub fn factor(self) -> f64 {
        match self {
            Self::Compact => 0.9,
            Self::Normal => 1.0,
            Self::Large => 1.15,
            Self::Larger => 1.3,
        }
    }

    /// The value's spelling in the file.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Large => "large",
            Self::Larger => "larger",
        }
    }

    /// The value a file spelling names, if it names one.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "compact" => Some(Self::Compact),
            "normal" => Some(Self::Normal),
            "large" => Some(Self::Large),
            "larger" => Some(Self::Larger),
            _ => None,
        }
    }
}

/// The suite's appearance choices.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Appearance {
    pub reduced_motion: bool,
    pub text_scale: TextScale,
    pub density: Density,
    pub roundness: Roundness,
    pub animation_speed: AnimationSpeed,
    pub content_change: ContentChange,
    pub scroll_edge: ScrollEdgeMode,
    pub scroll_edge_height: EdgeHeight,
    pub scroll_shade: ShadeStrength,
    /// How far a press sinks what it lands on.
    pub press: Feel,
    /// How far an emphasised motion overshoots.
    pub bounce: Feel,
    /// The curve of the screen's corners, drawn by the compositor.
    pub corners: ScreenCorners,
}

/// `$XDG_CONFIG_HOME/celestina/appearance.toml`.
///
/// When neither `$XDG_CONFIG_HOME` nor `$HOME` is absolute there is no
/// configuration directory; this then answers the relative
/// `celestina/appearance.toml` for messages only, and [`load`], [`save`] and
/// [`watch`](crate::watch) refuse to use it.
#[must_use]
pub fn path() -> PathBuf {
    located().unwrap_or_else(|| PathBuf::from("celestina").join("appearance.toml"))
}

pub(crate) fn located() -> Option<PathBuf> {
    xdg::config_home().map(|home| home.join("celestina").join("appearance.toml"))
}

/// Whether `CELESTINA_REDUCED_MOTION` is set (to anything).
///
/// While it is, reduced motion is on: the file cannot turn it off.
#[must_use]
pub fn env_forces_reduced_motion() -> bool {
    std::env::var_os(REDUCED_MOTION_VARIABLE).is_some()
}

/// The current appearance: the file's values, or the defaults for a missing,
/// unreadable or malformed file (logged, and the file is left as it is), with
/// the environment override applied. This is what a window shows; a caller
/// that reads, changes and saves starts from [`load_stored`] instead.
#[must_use]
pub fn load() -> Appearance {
    with_override(load_stored())
}

/// The file's values as stored, without the `CELESTINA_REDUCED_MOTION`
/// override: the starting point of a read-modify-save, so changing the text
/// size while the variable is set does not write `reduced_motion = true`.
/// The defaults for a missing, unreadable or malformed file, as [`load`].
#[must_use]
pub fn load_stored() -> Appearance {
    located().map_or_else(Appearance::default, |path| read_file(&path))
}

/// [`load_stored`] that says when it cannot trust the file instead of reading
/// the defaults: a read-modify-save starts from it, so a damaged file is not
/// rewritten with the defaults in place of the values it may still hold. A
/// missing file is the defaults.
///
/// # Errors
///
/// [`SettingsError::NoConfigHome`] without a configuration directory,
/// [`SettingsError::Read`] or [`SettingsError::NotText`] when the file cannot
/// be read as text, [`SettingsError::Malformed`] when it is text the reader
/// does not accept.
pub fn load_stored_strict() -> Result<Appearance, SettingsError> {
    let path = located().ok_or(SettingsError::NoConfigHome)?;
    let bytes = match atomic_file::read_bounded(&path, READ_LIMIT) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Ok(Appearance::default()),
        Err(source) => return Err(SettingsError::Read { path, source }),
    };
    let text =
        String::from_utf8(bytes).map_err(|_| SettingsError::NotText { path: path.clone() })?;
    parse(&text).map_err(|problem| SettingsError::Malformed {
        path,
        line: problem.line,
        reason: problem.reason,
    })
}

/// [`load`] for a path already located: the watcher's re-read.
pub(crate) fn load_from(path: &Path) -> Appearance {
    with_override(read_file(path))
}

fn with_override(mut value: Appearance) -> Appearance {
    if env_forces_reduced_motion() {
        value.reduced_motion = true;
    }
    value
}

fn read_file(path: &Path) -> Appearance {
    let bytes = match atomic_file::read_bounded(path, READ_LIMIT) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => return Appearance::default(),
        Err(error) => {
            eprintln!("celestina-settings: using the default appearance: {error}");
            return Appearance::default();
        }
    };
    let Ok(text) = String::from_utf8(bytes) else {
        eprintln!(
            "celestina-settings: using the default appearance: {} is not UTF-8",
            path.display()
        );
        return Appearance::default();
    };
    match parse(&text) {
        Ok(value) => value,
        Err(problem) => {
            eprintln!(
                "celestina-settings: using the default appearance: {} line {}: {}",
                path.display(),
                problem.line,
                problem.reason
            );
            Appearance::default()
        }
    }
}

/// Writes the root keys (a newer one only once it is not the default), atomically, keeping every other line of the file.
///
/// # Errors
///
/// [`SettingsError::NoConfigHome`] without a configuration directory,
/// [`SettingsError::Read`] or [`SettingsError::NotText`] when the existing
/// file cannot be read as text (it is then not replaced), and [`SettingsError::Write`] when the new bytes cannot be
/// published.
pub fn save(value: &Appearance) -> Result<(), SettingsError> {
    let path = located().ok_or(SettingsError::NoConfigHome)?;
    let existing = match atomic_file::read_bounded(&path, READ_LIMIT) {
        Ok(Some(bytes)) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return Err(SettingsError::NotText { path }),
        },
        Ok(None) => String::new(),
        Err(source) => return Err(SettingsError::Read { path, source }),
    };
    let text = rewrite(&existing, value);
    atomic_file::replace(&path, text.as_bytes())
        .map_err(|source| SettingsError::Write { path, source })
}

/// Where and why the file could not be read.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Malformed {
    line: usize,
    reason: &'static str,
}

/// One of the keys this module owns, in the order they are added to a file.
#[derive(Clone, Copy)]
pub(crate) enum Known {
    ReducedMotion,
    TextScale,
    Density,
    Roundness,
    AnimationSpeed,
    ContentChange,
    ScrollEdge,
    ScrollEdgeHeight,
    ScrollShade,
    Press,
    Bounce,
    CornerRadius,
    CornersFullscreen,
}

/// What one line of the file is, as far as this module cares.
pub(crate) enum Line<'a> {
    /// A real `[table]` or `[[array]]` header: the root table ends here.
    Header,
    /// A known key of the root table, with the text after its `=`.
    Known(Known, &'a str),
    /// Anything else, kept as it is: comments, blanks, other keys and the
    /// continuation lines of their multi-line values.
    Other,
}

/// A multi-line value still open at the end of a line.
#[derive(Clone, Copy)]
enum Open {
    Nothing,
    /// Brackets or braces not yet closed, counted across lines.
    Brackets(i64),
    /// A `"""` or `'''` string not yet closed.
    Text(&'static str),
}

/// Where a `#` comment starts in `text`, ignoring one inside a string.
fn comment_start(text: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if character == '\\' => escaped = true,
            Some(open) if character == open => quote = None,
            Some(_) => {}
            None if character == '"' || character == '\'' => quote = Some(character),
            None if character == '#' => return Some(index),
            None => {}
        }
    }
    None
}

/// `text` without its comment, trimmed.
pub(crate) fn code(text: &str) -> &str {
    comment_start(text)
        .map_or(text, |start| &text[..start])
        .trim()
}

/// Opening minus closing brackets and braces outside strings and comments.
fn bracket_balance(text: &str) -> i64 {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut balance = 0;
    for character in code(text).chars() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if character == '\\' => escaped = true,
            Some(open) if character == open => quote = None,
            Some(_) => {}
            None => match character {
                '"' | '\'' => quote = Some(character),
                '[' | '{' => balance += 1,
                ']' | '}' => balance -= 1,
                _ => {}
            },
        }
    }
    balance
}

/// A `[table]` or `[[array]]` header line (outside any multi-line value,
/// which [`classify`] checks first).
pub(crate) fn is_table_header(line: &str) -> bool {
    let line = code(line);
    line.len() > 2 && line.starts_with('[') && line.ends_with(']')
}

/// The key of a `key = value` line, unquoted, and the text after the `=`.
pub(crate) fn key_value(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let key = key
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or(key);
    Some((key, value))
}

/// Classifies every line (without its line ending), following multi-line
/// values so that none of their lines is taken for a header or a key.
pub(crate) fn classify<'a>(lines: &[&'a str]) -> Vec<Line<'a>> {
    let mut open = Open::Nothing;
    let mut kinds = Vec::with_capacity(lines.len());
    for line in lines {
        match open {
            Open::Text(delimiter) => {
                if line.contains(delimiter) {
                    open = Open::Nothing;
                }
                kinds.push(Line::Other);
                continue;
            }
            Open::Brackets(depth) => {
                let depth = depth + bracket_balance(line);
                open = if depth > 0 {
                    Open::Brackets(depth)
                } else {
                    Open::Nothing
                };
                kinds.push(Line::Other);
                continue;
            }
            Open::Nothing => {}
        }
        if line.trim_start().starts_with('#') {
            kinds.push(Line::Other);
            continue;
        }
        if is_table_header(line) {
            kinds.push(Line::Header);
            continue;
        }
        let Some((key, value)) = key_value(line) else {
            kinds.push(Line::Other);
            continue;
        };
        match key {
            REDUCED_MOTION_KEY => kinds.push(Line::Known(Known::ReducedMotion, value)),
            TEXT_SCALE_KEY => kinds.push(Line::Known(Known::TextScale, value)),
            DENSITY_KEY => kinds.push(Line::Known(Known::Density, value)),
            ROUNDNESS_KEY => kinds.push(Line::Known(Known::Roundness, value)),
            ANIMATION_SPEED_KEY => kinds.push(Line::Known(Known::AnimationSpeed, value)),
            CONTENT_CHANGE_KEY => kinds.push(Line::Known(Known::ContentChange, value)),
            SCROLL_EDGE_KEY => kinds.push(Line::Known(Known::ScrollEdge, value)),
            SCROLL_EDGE_HEIGHT_KEY => kinds.push(Line::Known(Known::ScrollEdgeHeight, value)),
            SCROLL_SHADE_KEY => kinds.push(Line::Known(Known::ScrollShade, value)),
            PRESS_KEY => kinds.push(Line::Known(Known::Press, value)),
            BOUNCE_KEY => kinds.push(Line::Known(Known::Bounce, value)),
            CORNER_RADIUS_KEY => kinds.push(Line::Known(Known::CornerRadius, value)),
            CORNERS_FULLSCREEN_KEY => kinds.push(Line::Known(Known::CornersFullscreen, value)),
            _ => {
                let trimmed = value.trim_start();
                for delimiter in ["\"\"\"", "'''"] {
                    if let Some(rest) = trimmed.strip_prefix(delimiter) {
                        if !rest.contains(delimiter) {
                            open = Open::Text(delimiter);
                        }
                    }
                }
                if matches!(open, Open::Nothing) {
                    let depth = bracket_balance(value);
                    if depth > 0 {
                        open = Open::Brackets(depth);
                    }
                }
                kinds.push(Line::Other);
            }
        }
    }
    kinds
}

/// A known key's value without its comment: a string's contents, or a bare
/// word.
pub(crate) enum Scalar<'a> {
    Text(&'a str),
    Bare(&'a str),
}

pub(crate) fn scalar(value: &str) -> Scalar<'_> {
    let value = code(value);
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            if !inner.contains(quote) {
                return Scalar::Text(inner);
            }
        }
    }
    Scalar::Bare(value)
}

/// A boolean key's value, refused when it is repeated or not a bare `true` or
/// `false`.
fn boolean(
    raw: &str,
    line: usize,
    seen: &mut bool,
    repeated: &'static str,
    invalid: &'static str,
) -> Result<bool, Malformed> {
    if std::mem::replace(seen, true) {
        return Err(Malformed {
            line,
            reason: repeated,
        });
    }
    match scalar(raw) {
        Scalar::Bare("true") => Ok(true),
        Scalar::Bare("false") => Ok(false),
        _ => Err(Malformed {
            line,
            reason: invalid,
        }),
    }
}

/// A newer switch; a value that is not `true` or `false` is off (logged), as
/// [`choice`].
fn flag(
    raw: &str,
    line: usize,
    seen: &mut bool,
    repeated: &'static str,
) -> Result<bool, Malformed> {
    if std::mem::replace(seen, true) {
        return Err(Malformed {
            line,
            reason: repeated,
        });
    }
    let value = match scalar(raw) {
        Scalar::Bare("true") => Some(true),
        Scalar::Bare("false") => Some(false),
        _ => None,
    };
    if value.is_none() {
        eprintln!("celestina-settings: line {line}: unknown value, using the default");
    }
    Ok(value.unwrap_or_default())
}

/// A whole number; one that is not is the default (logged), as [`choice`].
fn number(
    raw: &str,
    line: usize,
    seen: &mut bool,
    repeated: &'static str,
) -> Result<Option<u16>, Malformed> {
    if std::mem::replace(seen, true) {
        return Err(Malformed {
            line,
            reason: repeated,
        });
    }
    let value = match scalar(raw) {
        Scalar::Bare(word) => word.parse().ok(),
        Scalar::Text(_) => None,
    };
    if value.is_none() {
        eprintln!("celestina-settings: line {line}: unknown value, using the default");
    }
    Ok(value)
}

/// A density or roundness value; one this release does not know is that key's
/// default (logged), so it does not take the other keys with it.
fn choice<T: Default>(
    raw: &str,
    line: usize,
    seen: &mut bool,
    repeated: &'static str,
    from_name: fn(&str) -> Option<T>,
) -> Result<T, Malformed> {
    if std::mem::replace(seen, true) {
        return Err(Malformed {
            line,
            reason: repeated,
        });
    }
    let named = match scalar(raw) {
        Scalar::Text(name) => from_name(name),
        Scalar::Bare(_) => None,
    };
    Ok(named.unwrap_or_else(|| {
        eprintln!("celestina-settings: line {line}: unknown value, using the default");
        T::default()
    }))
}

pub(crate) fn parse(text: &str) -> Result<Appearance, Malformed> {
    let lines: Vec<&str> = text.lines().collect();
    let mut value = Appearance::default();
    let mut seen_motion = false;
    let mut seen_scale = false;
    let mut seen_density = false;
    let mut seen_roundness = false;
    let mut seen = [false; KEYS];
    for (index, kind) in classify(&lines).into_iter().enumerate() {
        let line = index + 1;
        let (key, raw) = match kind {
            Line::Header => break,
            Line::Other => continue,
            Line::Known(key, raw) => (key, raw),
        };
        match key {
            Known::ReducedMotion => {
                value.reduced_motion = boolean(
                    raw,
                    line,
                    &mut seen_motion,
                    "reduced_motion is repeated",
                    "reduced_motion is not true or false",
                )?;
            }
            Known::TextScale => {
                if std::mem::replace(&mut seen_scale, true) {
                    return Err(Malformed {
                        line,
                        reason: "text_scale is repeated",
                    });
                }
                value.text_scale = match scalar(raw) {
                    Scalar::Text(name) => TextScale::from_name(name),
                    Scalar::Bare(_) => None,
                }
                .ok_or(Malformed {
                    line,
                    reason: "text_scale is not \"compact\", \"normal\", \"large\" or \"larger\"",
                })?;
            }
            Known::Density => {
                value.density = choice(
                    raw,
                    line,
                    &mut seen_density,
                    "density is repeated",
                    Density::from_name,
                )?;
            }
            Known::Roundness => {
                value.roundness = choice(
                    raw,
                    line,
                    &mut seen_roundness,
                    "roundness is repeated",
                    Roundness::from_name,
                )?;
            }
            Known::AnimationSpeed => {
                value.animation_speed = choice(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "animation_speed is repeated",
                    AnimationSpeed::from_name,
                )?;
            }
            Known::ContentChange => {
                value.content_change = choice(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "content_change is repeated",
                    ContentChange::from_name,
                )?;
            }
            Known::ScrollEdge => {
                value.scroll_edge = choice(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "scroll_edge is repeated",
                    ScrollEdgeMode::from_name,
                )?;
            }
            Known::ScrollEdgeHeight => {
                let read = number(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "scroll_edge_height is repeated",
                )?;
                value.scroll_edge_height = read.map_or_else(EdgeHeight::default, EdgeHeight::new);
            }
            Known::Press => {
                value.press = choice(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "press_recoil is repeated",
                    Feel::from_name,
                )?;
            }
            Known::Bounce => {
                value.bounce = choice(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "bounce is repeated",
                    Feel::from_name,
                )?;
            }
            Known::ScrollShade => {
                let read = number(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "scroll_shade is repeated",
                )?;
                value.scroll_shade = read.map_or_else(ShadeStrength::default, ShadeStrength::new);
            }
            Known::CornerRadius => {
                let read = number(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "screen_corner_radius is repeated",
                )?;
                value.corners.radius = read.map_or_else(CornerRadius::default, CornerRadius::new);
            }
            Known::CornersFullscreen => {
                value.corners.over_fullscreen = flag(
                    raw,
                    line,
                    &mut seen[key as usize],
                    "screen_corners_over_fullscreen is repeated",
                )?;
            }
        }
    }
    Ok(value)
}

/// The comment after a known key's value, with the space before it, if any.
pub(crate) fn trailing_comment(value: &str) -> &str {
    match comment_start(value) {
        Some(start) => &value[value[..start].trim_end().len()..],
        None => "",
    }
}

/// `existing` with the known lines of the root table replaced (a repeat is
/// dropped, a trailing comment kept), and any missing one added at the end of
/// the root table, before the first real header. The rewritten lines use the
/// file's own line ending.
pub(crate) fn rewrite(existing: &str, value: &Appearance) -> String {
    let eol = if existing.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let motion = format!("{REDUCED_MOTION_KEY} = {}", value.reduced_motion);
    // Indexed by `Known`.
    let lines = [
        motion,
        format!("{TEXT_SCALE_KEY} = \"{}\"", value.text_scale.as_str()),
        format!("{DENSITY_KEY} = \"{}\"", value.density.as_str()),
        format!("{ROUNDNESS_KEY} = \"{}\"", value.roundness.as_str()),
        format!(
            "{ANIMATION_SPEED_KEY} = \"{}\"",
            value.animation_speed.as_str()
        ),
        format!(
            "{CONTENT_CHANGE_KEY} = \"{}\"",
            value.content_change.as_str()
        ),
        format!("{SCROLL_EDGE_KEY} = \"{}\"", value.scroll_edge.as_str()),
        format!(
            "{SCROLL_EDGE_HEIGHT_KEY} = {}",
            value.scroll_edge_height.get()
        ),
        format!("{SCROLL_SHADE_KEY} = {}", value.scroll_shade.get()),
        format!("{PRESS_KEY} = \"{}\"", value.press.as_str()),
        format!("{BOUNCE_KEY} = \"{}\"", value.bounce.as_str()),
        format!("{CORNER_RADIUS_KEY} = {}", value.corners.radius.get()),
        format!(
            "{CORNERS_FULLSCREEN_KEY} = {}",
            value.corners.over_fullscreen
        ),
    ];
    // A newer key at its default is not added to a file that lacks it.
    let skip = [
        false,
        false,
        false,
        false,
        value.animation_speed == AnimationSpeed::default(),
        value.content_change == ContentChange::default(),
        value.scroll_edge == ScrollEdgeMode::default(),
        value.scroll_edge_height == EdgeHeight::default(),
        value.scroll_shade == ShadeStrength::default(),
        value.press == Feel::default(),
        value.bounce == Feel::default(),
        value.corners.radius == CornerRadius::default(),
        !value.corners.over_fullscreen,
    ];
    let pieces: Vec<&str> = existing.split_inclusive('\n').collect();
    let bodies: Vec<&str> = pieces
        .iter()
        .map(|piece| {
            piece
                .strip_suffix('\n')
                .map_or(*piece, |body| body.strip_suffix('\r').unwrap_or(body))
        })
        .collect();
    let mut output = String::with_capacity(existing.len() + 128);
    let mut written = [false; KEYS];
    let mut in_root = true;
    for (piece, kind) in pieces.iter().zip(classify(&bodies)) {
        match kind {
            Line::Header if in_root => {
                in_root = false;
                append_missing(&mut output, eol, written, &lines, skip);
            }
            Line::Known(key, raw) if in_root => {
                let slot = key as usize;
                if !std::mem::replace(&mut written[slot], true) {
                    output.push_str(&lines[slot]);
                    output.push_str(trailing_comment(raw));
                    output.push_str(eol);
                }
                continue;
            }
            _ => {}
        }
        output.push_str(piece);
    }
    if in_root {
        append_missing(&mut output, eol, written, &lines, skip);
    }
    output
}

/// Appends each line not yet written, on a line of its own.
fn append_missing(
    output: &mut String,
    eol: &str,
    written: [bool; KEYS],
    lines: &[String; KEYS],
    skip: [bool; KEYS],
) {
    let missing: Vec<&String> = lines
        .iter()
        .enumerate()
        .filter(|&(index, _)| !written[index] && !skip[index])
        .map(|(_, line)| line)
        .collect();
    if !missing.is_empty() && !output.is_empty() && !output.ends_with('\n') {
        output.push_str(eol);
    }
    for line in missing {
        output.push_str(line);
        output.push_str(eol);
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, rewrite, Appearance, TextScale};

    #[test]
    fn a_trailing_comment_and_a_literal_string_are_read() {
        let value = parse("reduced_motion = true # mine\ntext_scale = 'large' # bigger\n")
            .expect("a valid file");
        assert_eq!(
            value,
            Appearance {
                reduced_motion: true,
                text_scale: TextScale::Large,
                ..Appearance::default()
            }
        );
    }

    #[test]
    fn keys_inside_a_table_are_not_the_root_keys() {
        let value = parse("[other]\ntext_scale = \"larger\"\n").expect("a valid file");
        assert_eq!(value, Appearance::default());
    }

    #[test]
    fn a_missing_key_goes_before_the_first_table() {
        let text = rewrite(
            "# head\n[other]\nx = 1\n",
            &Appearance {
                reduced_motion: true,
                text_scale: TextScale::Compact,
                ..Appearance::default()
            },
        );
        assert_eq!(
            text,
            "# head\nreduced_motion = true\ntext_scale = \"compact\"\ndensity = \"normal\"\nroundness = \"current\"\n[other]\nx = 1\n"
        );
    }

    #[test]
    fn a_repeated_key_is_malformed_and_rewritten_once() {
        assert!(parse("reduced_motion = true\nreduced_motion = false\n").is_err());
        let text = rewrite(
            "reduced_motion = true\nreduced_motion = false\n",
            &Appearance::default(),
        );
        assert_eq!(text, "reduced_motion = false\ntext_scale = \"normal\"\ndensity = \"normal\"\nroundness = \"current\"\n");
    }

    #[test]
    fn a_trailing_comment_on_a_known_line_is_kept() {
        let text = rewrite(
            "text_scale = \"large\"  # mine\nreduced_motion = false\n",
            &Appearance {
                reduced_motion: true,
                text_scale: TextScale::Compact,
                ..Appearance::default()
            },
        );
        assert_eq!(
            text,
            "text_scale = \"compact\"  # mine\nreduced_motion = true\ndensity = \"normal\"\nroundness = \"current\"\n"
        );
    }

    #[test]
    fn a_crlf_file_stays_crlf() {
        let text = rewrite(
            "# head\r\ntext_scale = \"large\"\r\n",
            &Appearance::default(),
        );
        assert_eq!(
            text,
            "# head\r\ntext_scale = \"normal\"\r\nreduced_motion = false\r\ndensity = \"normal\"\r\nroundness = \"current\"\r\n"
        );
        assert!(!text.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn a_multi_line_array_is_not_a_header() {
        let existing = "paths = [\n  [1, 2],\n  \"x\",\n]\n[other]\nx = 1\n";
        let text = rewrite(existing, &Appearance::default());
        assert_eq!(
            text,
            "paths = [\n  [1, 2],\n  \"x\",\n]\nreduced_motion = false\ntext_scale = \"normal\"\ndensity = \"normal\"\nroundness = \"current\"\n[other]\nx = 1\n"
        );
        let after = "list = [\n  [3],\n]\ntext_scale = \"larger\"\n";
        assert_eq!(parse(after).expect("valid").text_scale, TextScale::Larger);
    }

    #[test]
    fn a_multi_line_string_hides_what_looks_like_a_key() {
        let text = "note = \"\"\"\ntext_scale = \"huge\"\n[x]\n\"\"\"\ntext_scale = \"large\"\n";
        assert_eq!(parse(text).expect("valid").text_scale, TextScale::Large);
    }

    #[test]
    fn an_array_of_tables_header_ends_the_root() {
        let value = parse("[[things]]\ntext_scale = \"large\"\n").expect("valid");
        assert_eq!(value, Appearance::default());
    }

    #[test]
    fn no_spaces_around_the_equals_sign() {
        let value = parse("text_scale=\"large\"\nreduced_motion=true\n").expect("valid");
        assert_eq!(
            value,
            Appearance {
                reduced_motion: true,
                text_scale: TextScale::Large,
                ..Appearance::default()
            }
        );
    }

    #[test]
    fn an_unknown_string_with_signs_beside_a_valid_key() {
        let value =
            parse("accent = \"a = b # [c]\"\ntext_scale = \"larger\" # big\n").expect("valid");
        assert_eq!(value.text_scale, TextScale::Larger);
    }

    #[test]
    fn an_old_wallpaper_tint_key_is_ignored_and_kept() {
        assert_eq!(
            parse("wallpaper_tint = \"no\"\n").expect("ignored"),
            Appearance::default()
        );
        let text = rewrite("wallpaper_tint = false\n", &Appearance::default());
        assert_eq!(
            text,
            "wallpaper_tint = false\nreduced_motion = false\ntext_scale = \"normal\"\ndensity = \"normal\"\nroundness = \"current\"\n"
        );
    }
}
