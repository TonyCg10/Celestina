//! Bluetooth asks and incoming files, pure: a received file's name made safe,
//! clash names, sizes, the service and kind of an ask, and what a locked
//! session refused (BT-1, sanitise name, clash name, lock records).
//!
//! Nothing here speaks D-Bus or touches a file. The words a person reads for
//! these values live in the product's `copy.rs`.

use crate::bounded::bounded;
use crate::connectivity::is_unshowable;

/// The most bytes a file name may have on Linux.
pub const MAX_NAME_BYTES: usize = 255;
/// The name of a file whose own name leaves nothing usable.
pub const FALLBACK_NAME: &str = "archivo";
/// The longest extension kept when a name is cut to [`MAX_NAME_BYTES`].
const MAX_EXTENSION_BYTES: usize = 32;
/// The refusals a locked session keeps one by one; the rest are counted.
pub const MAX_RECORDS: usize = 5;
/// The longest alias or file name a record keeps, in UTF-16 units.
const MAX_RECORD_UNITS: usize = 255;

/// A file name from the sender, made safe to write under a folder of ours:
/// only what follows the last `/` or `\`, no control or direction
/// characters, runs of spaces as one (so an extension cannot be pushed out of
/// sight), no leading dot or space, at most [`MAX_NAME_BYTES`] bytes cut
/// on a character boundary (keeping a short extension), and
/// [`FALLBACK_NAME`] when nothing is left. Never a path.
#[must_use]
pub fn sanitise_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut kept = String::new();
    for c in last.chars().filter(|c| !is_unshowable(*c)) {
        if !c.is_whitespace() {
            kept.push(c);
        } else if !kept.ends_with(' ') {
            kept.push(' ');
        }
    }
    let name = kept
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end();
    if name.is_empty() {
        return FALLBACK_NAME.to_owned();
    }
    cut_name(name)
}

fn cut_name(name: &str) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name.to_owned();
    }
    let extension = name
        .rfind('.')
        .map(|at| &name[at..])
        .filter(|ext| ext.len() > 1 && ext.len() <= MAX_EXTENSION_BYTES);
    let room = MAX_NAME_BYTES - extension.map_or(0, str::len);
    let mut end = room.min(name.len());
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let mut cut = name[..end].trim_end().to_owned();
    if cut.is_empty() {
        return FALLBACK_NAME.to_owned();
    }
    cut.push_str(extension.unwrap_or_default());
    cut
}

/// `name` with ` (n)` before its extension, for the `n`th try after a clash;
/// `n` of 0 is `name` itself. The result is cut to [`MAX_NAME_BYTES`].
#[must_use]
pub fn clash_name(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_owned();
    }
    let numbered = match name.rsplit_once('.') {
        Some((base, extension)) if !base.is_empty() => format!("{base} ({n}).{extension}"),
        _ => format!("{name} ({n})"),
    };
    cut_name(&numbered)
}

/// The SI units a size is told in.
const SI_UNITS: [&str; 6] = ["B", "kB", "MB", "GB", "TB", "PB"];

/// `bytes` in SI units with a comma decimal: a whole number from `whole_from`
/// (in the chosen unit) up and below that one decimal, with ",0" dropped. A
/// count of bytes is always whole. A value that rounds up to 1000 is told in
/// the next unit.
#[must_use]
pub fn si_size(bytes: u64, whole_from: f64) -> String {
    let rounded = |value: f64, unit: usize| {
        if unit == 0 || value >= whole_from {
            value.round()
        } else {
            (value * 10.0).round() / 10.0
        }
    };
    let (mut unit, mut value) = (0, bytes as f64);
    while value >= 1000.0 && unit + 1 < SI_UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    let mut shown = rounded(value, unit);
    if shown >= 1000.0 && unit + 1 < SI_UNITS.len() {
        unit += 1;
        shown = rounded(shown / 1000.0, unit);
    }
    let number = if shown.fract() == 0.0 {
        format!("{shown:.0}")
    } else {
        format!("{shown:.1}").replace('.', ",")
    };
    format!("{number} {}", SI_UNITS[unit])
}

/// A file's size ("3,2 MB", "12 MB"): decimal units, one decimal below 10 of
/// a unit and whole from there.
#[must_use]
pub fn format_size(bytes: u64) -> String {
    si_size(bytes, 10.0)
}

/// What an unpaired device asks to use, by its profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceName {
    /// A2DP (110a, 110b, 110d).
    Audio,
    /// HFP (111e, 111f) and HSP (1108, 1112).
    Calls,
    /// OPP (1105).
    Files,
    /// HID (1124) and HOGP (1812).
    Input,
    /// PAN (1115, 1116).
    Network,
    /// Any other profile.
    Other,
}

/// The tail every 16-bit service UUID shares in its 128-bit form.
const BASE_UUID_TAIL: &str = "-0000-1000-8000-00805f9b34fb";

impl ServiceName {
    /// The service a UUID names: its 128-bit form over Bluetooth's base UUID
    /// (`0000xxxx-0000-1000-8000-00805f9b34fb`, either case) or its bare
    /// 16-bit form. Anything else is [`ServiceName::Other`].
    #[must_use]
    pub fn from_uuid(uuid: &str) -> Self {
        let lower = uuid.trim().to_ascii_lowercase();
        let short = match lower.len() {
            4 => Some(lower.as_str()),
            36 => lower
                .strip_prefix("0000")
                .and_then(|rest| rest.strip_suffix(BASE_UUID_TAIL))
                .filter(|short| short.len() == 4),
            _ => None,
        };
        match short {
            Some("110a" | "110b" | "110d") => Self::Audio,
            Some("111e" | "111f" | "1108" | "1112") => Self::Calls,
            Some("1105") => Self::Files,
            Some("1124" | "1812") => Self::Input,
            Some("1115" | "1116") => Self::Network,
            _ => Self::Other,
        }
    }
}

/// What kind of file a push announces, by its MIME type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Video,
    Audio,
    Pdf,
    Text,
    Other,
}

impl FileKind {
    /// The kind of `mime` (parameters and case ignored).
    #[must_use]
    pub fn from_mime(mime: &str) -> Self {
        let essence = mime
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match essence.split_once('/') {
            Some(("image", _)) => Self::Image,
            Some(("video", _)) => Self::Video,
            Some(("audio", _)) => Self::Audio,
            Some(("text", _)) => Self::Text,
            Some(("application", "pdf")) => Self::Pdf,
            _ => Self::Other,
        }
    }
}

/// What a locked session refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A file, by its cleaned name.
    File(String),
    /// A pairing or an authorization.
    Pairing,
    /// A service of an unpaired device.
    Service,
}

/// One refusal: who asked and what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockRecord {
    pub alias: String,
    pub what: Refused,
}

/// One notice to post when the session unlocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockNotice {
    Record(LockRecord),
    /// This many refusals more than [`MAX_RECORDS`], told as one.
    More(usize),
}

/// The refusals made while the session was locked, bounded: [`MAX_RECORDS`]
/// kept, the rest only counted.
#[derive(Debug, Default)]
pub struct LockRecords {
    kept: Vec<LockRecord>,
    more: usize,
}

impl LockRecords {
    /// Records a refusal; the texts are bounded here.
    pub fn push(&mut self, alias: &str, what: Refused) {
        if self.kept.len() >= MAX_RECORDS {
            self.more = self.more.saturating_add(1);
            return;
        }
        let what = match what {
            Refused::File(name) => Refused::File(bounded(&name, MAX_RECORD_UNITS)),
            other => other,
        };
        self.kept.push(LockRecord {
            alias: bounded(alias, MAX_RECORD_UNITS),
            what,
        });
    }

    /// Takes every record, oldest first, and the count past the cap as a
    /// last [`LockNotice::More`]; the records are empty afterwards.
    pub fn drain(&mut self) -> Vec<LockNotice> {
        let mut notices: Vec<LockNotice> = self.kept.drain(..).map(LockNotice::Record).collect();
        let more = std::mem::take(&mut self.more);
        if more > 0 {
            notices.push(LockNotice::More(more));
        }
        notices
    }

    /// Whether nothing was refused.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty() && self.more == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitise_name_drops_paths_and_controls() {
        assert_eq!(sanitise_name("../../.bashrc"), "bashrc");
        assert_eq!(sanitise_name("a/b"), "b");
        assert_eq!(sanitise_name("C:\\dir\\foto.jpg"), "foto.jpg");
        assert_eq!(sanitise_name(""), "archivo");
        assert_eq!(sanitise_name(".."), "archivo");
        assert_eq!(sanitise_name("dir/"), "archivo");
        assert_eq!(sanitise_name("fo\u{0}to\n.jpg\u{202e}"), "foto.jpg");
        assert_eq!(sanitise_name("  .hidden "), "hidden");
        assert_eq!(sanitise_name("foto.jpg"), "foto.jpg");
        assert_eq!(sanitise_name("a.pdf \t   .desktop"), "a.pdf .desktop");
    }

    #[test]
    fn sanitise_name_cuts_on_a_character_boundary_and_keeps_the_extension() {
        let long = format!("{}.jpg", "\u{e9}".repeat(400));
        let cut = sanitise_name(&long);
        assert!(cut.len() <= MAX_NAME_BYTES, "{}", cut.len());
        assert!(cut.ends_with(".jpg"));
        assert!(cut.starts_with('\u{e9}'));
        let megabyte = "x".repeat(1_000_000);
        assert_eq!(sanitise_name(&megabyte).len(), MAX_NAME_BYTES);
    }

    #[test]
    fn clash_name_numbers_before_the_extension() {
        assert_eq!(clash_name("foto.jpg", 0), "foto.jpg");
        assert_eq!(clash_name("foto.jpg", 1), "foto (1).jpg");
        assert_eq!(clash_name("foto.tar.gz", 2), "foto.tar (2).gz");
        assert_eq!(clash_name("notas", 3), "notas (3)");
        assert!(clash_name(&"x".repeat(255), 7).len() <= MAX_NAME_BYTES);
    }

    #[test]
    fn sizes_use_decimal_units_with_a_comma() {
        assert_eq!(format_size(3_200_000), "3,2 MB");
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(999), "999 B");
        assert_eq!(format_size(12_400_000), "12 MB");
        assert_eq!(format_size(31_914_983_424), "32 GB");
    }

    #[test]
    fn services_are_named_by_their_uuid() {
        let full = |short: &str| format!("0000{short}-0000-1000-8000-00805f9b34fb");
        assert_eq!(ServiceName::from_uuid(&full("110d")), ServiceName::Audio);
        assert_eq!(ServiceName::from_uuid(&full("110D")), ServiceName::Audio);
        for short in ["110a", "110b"] {
            assert_eq!(ServiceName::from_uuid(&full(short)), ServiceName::Audio);
        }
        for short in ["111e", "111f", "1108", "1112"] {
            assert_eq!(ServiceName::from_uuid(&full(short)), ServiceName::Calls);
        }
        assert_eq!(ServiceName::from_uuid(&full("1105")), ServiceName::Files);
        assert_eq!(ServiceName::from_uuid(&full("1124")), ServiceName::Input);
        assert_eq!(ServiceName::from_uuid(&full("1812")), ServiceName::Input);
        assert_eq!(ServiceName::from_uuid(&full("1115")), ServiceName::Network);
        assert_eq!(ServiceName::from_uuid(&full("1116")), ServiceName::Network);
        assert_eq!(ServiceName::from_uuid("1124"), ServiceName::Input);
        assert_eq!(ServiceName::from_uuid(&full("1200")), ServiceName::Other);
        // Another base UUID is not Bluetooth's.
        assert_eq!(
            ServiceName::from_uuid("0000110d-1111-1000-8000-00805f9b34fb"),
            ServiceName::Other
        );
        assert_eq!(ServiceName::from_uuid(""), ServiceName::Other);
    }

    #[test]
    fn kinds_come_from_the_mime_type() {
        assert_eq!(FileKind::from_mime("image/jpeg"), FileKind::Image);
        assert_eq!(FileKind::from_mime("Video/MP4"), FileKind::Video);
        assert_eq!(FileKind::from_mime("audio/mpeg"), FileKind::Audio);
        assert_eq!(FileKind::from_mime("application/pdf"), FileKind::Pdf);
        assert_eq!(
            FileKind::from_mime("text/plain; charset=utf-8"),
            FileKind::Text
        );
        assert_eq!(FileKind::from_mime("application/zip"), FileKind::Other);
        assert_eq!(FileKind::from_mime("image"), FileKind::Other);
        assert_eq!(FileKind::from_mime(""), FileKind::Other);
    }

    #[test]
    fn lock_records_keep_five_and_count_the_rest() {
        let mut records = LockRecords::default();
        assert!(records.is_empty());
        for n in 0..8 {
            records.push(&format!("Phone {n}"), Refused::Pairing);
        }
        let notices = records.drain();
        assert_eq!(notices.len(), MAX_RECORDS + 1);
        assert_eq!(notices.last(), Some(&LockNotice::More(3)));
        assert!(matches!(
            notices.first(),
            Some(LockNotice::Record(LockRecord { alias, what: Refused::Pairing })) if alias == "Phone 0"
        ));
        assert!(records.is_empty());
        assert!(records.drain().is_empty());
    }

    #[test]
    fn lock_records_bound_their_texts() {
        let mut records = LockRecords::default();
        records.push(&"a".repeat(10_000), Refused::File("b".repeat(10_000)));
        let Some(LockNotice::Record(record)) = records.drain().pop() else {
            panic!("one record");
        };
        assert_eq!(record.alias.len(), MAX_RECORD_UNITS);
        assert!(matches!(record.what, Refused::File(name) if name.len() == MAX_RECORD_UNITS));
    }
}
