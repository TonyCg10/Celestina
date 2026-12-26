//! The page bridge's closed message set (threat model 6.1): what a page may
//! tell Berilo, parsed from untyped arguments. Anything else is dropped.
//! No message grants anything; the receiver checks gestures and URLs.

pub const MAX_TEXT: usize = 8 * 1024 * 1024;
pub const MAX_PNG: usize = 32 * 1024 * 1024;
pub const MAX_FIELDS: u32 = 64;
pub const MAX_CREDENTIAL: usize = 4096;
pub const MAX_PKG_ID: usize = 64;
pub const MAX_PKG_KEY: usize = 256;
pub const MAX_PKG_VALUE: usize = 64 * 1024;
pub const MAX_NOTIFY_TITLE: usize = 1024;
pub const MAX_NOTIFY_BODY: usize = 4096;
pub const MAX_NOTIFY_TAG: usize = 64;
/// A frame sending more than this per second is ignored until it navigates.
pub const MAX_PER_SECOND: u32 = 100;
/// Bytes a frame may send per second: one `copy` at its largest (text, HTML
/// and PNG) fits once.
pub const MAX_BYTES_PER_SECOND: usize = 2 * MAX_TEXT + MAX_PNG;

/// One argument as the renderer forwards it.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Str(String),
    Num(f64),
    Bool(bool),
    Bytes(Vec<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Login,
    Signup,
    Change,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkgOp {
    Get,
    Set,
    Remove,
}

/// Page to Berilo.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeMessage {
    Form {
        kind: FormKind,
        fields: u32,
    },
    Dirty(bool),
    Scroll(f64),
    /// Whether the page paints dark by itself, as its own script measured.
    Theme {
        dark: bool,
    },
    Copy {
        text: String,
        html: String,
        png: Vec<u8>,
    },
    DisplayMedia {
        audio: bool,
    },
    DisplayStop,
    FormValues {
        user: String,
        password: String,
    },
    PkgStorage {
        package: String,
        op: PkgOp,
        key: String,
        value: String,
    },
    /// `navigator.clipboard.readText` or, with `images`, `read`: answered
    /// with `clipboard-answer`.
    ClipboardRead {
        images: bool,
    },
    /// `Notification.requestPermission` (Berilo's own bridge for
    /// notifications, the author's choice): answered with `notify-answer`.
    NotifyAsk,
    Notify {
        title: String,
        body: String,
        tag: String,
    },
}

/// The frame a message came from, as CEF attributes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameRef {
    pub id: String,
    /// The frame's committed URL in the browser process.
    pub url: String,
    pub main: bool,
}

fn text(arg: Option<Arg>, max: usize) -> Option<String> {
    match arg {
        Some(Arg::Str(s)) if s.len() <= max => Some(s),
        _ => None,
    }
}

fn number(arg: Option<Arg>) -> Option<f64> {
    match arg {
        Some(Arg::Num(n)) if n.is_finite() => Some(n),
        _ => None,
    }
}

/// The message `kind` with `args`, if it is one of the closed set with the
/// right arity, types and sizes.
pub fn parse(kind: &str, args: Vec<Arg>) -> Option<BridgeMessage> {
    let arity = args.len();
    let mut it = args.into_iter();
    let exact = |n: usize| (arity == n).then_some(());
    let message = match kind {
        "form" => {
            exact(2)?;
            let kind = match text(it.next(), 16)?.as_str() {
                "login" => FormKind::Login,
                "signup" => FormKind::Signup,
                "change" => FormKind::Change,
                _ => return None,
            };
            let fields = number(it.next())?;
            if fields < 0.0 || fields > f64::from(MAX_FIELDS) || fields.fract() != 0.0 {
                return None;
            }
            BridgeMessage::Form {
                kind,
                fields: fields as u32,
            }
        }
        "dirty" => {
            exact(1)?;
            match it.next() {
                Some(Arg::Bool(b)) => BridgeMessage::Dirty(b),
                _ => return None,
            }
        }
        "scroll" => {
            exact(1)?;
            let y = number(it.next())?;
            if y < 0.0 {
                return None;
            }
            BridgeMessage::Scroll(y)
        }
        "theme" => {
            exact(1)?;
            match it.next() {
                Some(Arg::Bool(dark)) => BridgeMessage::Theme { dark },
                _ => return None,
            }
        }
        "copy" => {
            exact(3)?;
            let text = text(it.next(), MAX_TEXT)?;
            let html = self::text(it.next(), MAX_TEXT)?;
            let png = match it.next() {
                Some(Arg::Bytes(b)) if b.len() <= MAX_PNG => b,
                Some(Arg::Bool(false)) => Vec::new(),
                _ => return None,
            };
            BridgeMessage::Copy { text, html, png }
        }
        "display-media" => {
            exact(1)?;
            match it.next() {
                Some(Arg::Bool(audio)) => BridgeMessage::DisplayMedia { audio },
                _ => return None,
            }
        }
        "clipboard-read" => {
            exact(1)?;
            match it.next() {
                Some(Arg::Bool(images)) => BridgeMessage::ClipboardRead { images },
                _ => return None,
            }
        }
        "display-stop" => {
            exact(0)?;
            BridgeMessage::DisplayStop
        }
        "form-values" => {
            exact(2)?;
            BridgeMessage::FormValues {
                user: text(it.next(), MAX_CREDENTIAL)?,
                password: text(it.next(), MAX_CREDENTIAL)?,
            }
        }
        "pkg-storage" => {
            exact(4)?;
            let package = text(it.next(), MAX_PKG_ID)?;
            let op = match text(it.next(), 8)?.as_str() {
                "get" => PkgOp::Get,
                "set" => PkgOp::Set,
                "remove" => PkgOp::Remove,
                _ => return None,
            };
            BridgeMessage::PkgStorage {
                package,
                op,
                key: text(it.next(), MAX_PKG_KEY)?,
                value: text(it.next(), MAX_PKG_VALUE)?,
            }
        }
        "notify-ask" => {
            exact(0)?;
            BridgeMessage::NotifyAsk
        }
        "notify" => {
            exact(3)?;
            BridgeMessage::Notify {
                title: text(it.next(), MAX_NOTIFY_TITLE)?,
                body: text(it.next(), MAX_NOTIFY_BODY)?,
                tag: text(it.next(), MAX_NOTIFY_TAG)?,
            }
        }
        _ => return None,
    };
    Some(message)
}

/// Per-frame flood guard: over `MAX_PER_SECOND` messages or
/// `MAX_BYTES_PER_SECOND` bytes in one second, the frame is ignored until it
/// commits a new document ([`Flood::document`]); a same-document URL change
/// (`pushState`) does not lift it.
#[derive(Debug, Default)]
pub struct Flood {
    frames: std::collections::HashMap<(i32, String), FrameCount>,
}

#[derive(Debug)]
struct FrameCount {
    window: std::time::Instant,
    count: u32,
    bytes: usize,
    muted: bool,
}

impl Flood {
    /// Whether the frame is ignored now; checked before a message is read.
    pub fn muted(&self, browser: i32, frame: &str) -> bool {
        self.frames
            .get(&(browser, frame.to_owned()))
            .is_some_and(|f| f.muted)
    }

    /// Whether a message of `bytes` from this frame is taken.
    pub fn admit(
        &mut self,
        browser: i32,
        frame: &FrameRef,
        bytes: usize,
        now: std::time::Instant,
    ) -> bool {
        let entry = self
            .frames
            .entry((browser, frame.id.clone()))
            .or_insert(FrameCount {
                window: now,
                count: 0,
                bytes: 0,
                muted: false,
            });
        if entry.muted {
            return false;
        }
        if now.saturating_duration_since(entry.window) >= std::time::Duration::from_secs(1) {
            entry.window = now;
            entry.count = 0;
            entry.bytes = 0;
        }
        entry.count += 1;
        entry.bytes = entry.bytes.saturating_add(bytes);
        if entry.count > MAX_PER_SECOND || entry.bytes > MAX_BYTES_PER_SECOND {
            entry.muted = true;
            return false;
        }
        true
    }

    /// The frame started loading a new document, or is gone: its count and
    /// mute end.
    pub fn document(&mut self, browser: i32, frame: &str) {
        self.frames.remove(&(browser, frame.to_owned()));
    }

    pub fn forget(&mut self, browser: i32) {
        self.frames.retain(|(b, _), _| *b != browser);
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Arg {
        Arg::Str(v.to_owned())
    }

    #[test]
    fn unknown_bridge_message_dropped() {
        assert_eq!(parse("vault-items", vec![]), None);
        assert_eq!(parse("form", vec![s("login")]), None, "arity");
        assert_eq!(
            parse("form", vec![s("login"), Arg::Num(3.5)]),
            None,
            "fraction"
        );
        assert_eq!(parse("form", vec![s("admin"), Arg::Num(3.0)]), None);
        assert_eq!(parse("scroll", vec![Arg::Num(f64::NAN)]), None);
        assert_eq!(parse("dirty", vec![s("true")]), None, "type");
        assert_eq!(parse("clipboard-read", vec![]), None, "arity");
        assert_eq!(parse("clipboard-read", vec![s("text")]), None, "type");
        assert_eq!(
            parse("form", vec![s("login"), Arg::Num(2.0)]),
            Some(BridgeMessage::Form {
                kind: FormKind::Login,
                fields: 2
            })
        );
    }

    #[test]
    fn sizes_are_capped() {
        let big = "a".repeat(MAX_TEXT + 1);
        assert_eq!(
            parse("copy", vec![Arg::Str(big), s(""), Arg::Bool(false)]),
            None
        );
        assert_eq!(
            parse(
                "copy",
                vec![s("t"), s(""), Arg::Bytes(vec![0; MAX_PNG + 1])]
            ),
            None
        );
        assert_eq!(
            parse(
                "pkg-storage",
                vec![
                    s("p"),
                    s("set"),
                    Arg::Str("k".repeat(MAX_PKG_KEY + 1)),
                    s("v")
                ]
            ),
            None
        );
        assert!(parse("copy", vec![s("t"), s("<b>t</b>"), Arg::Bool(false)]).is_some());
    }

    #[test]
    fn bridge_flood_ignored() {
        let mut flood = Flood::default();
        let now = std::time::Instant::now();
        let frame = FrameRef {
            id: "f".to_owned(),
            url: "https://a.example/".to_owned(),
            main: true,
        };
        for _ in 0..MAX_PER_SECOND {
            assert!(flood.admit(1, &frame, 1, now));
        }
        assert!(!flood.admit(1, &frame, 1, now));
        assert!(flood.muted(1, "f"));
        let later = now + std::time::Duration::from_secs(5);
        assert!(
            !flood.admit(1, &frame, 1, later),
            "muted until it navigates"
        );
        let pushed = FrameRef {
            url: "https://a.example/next".to_owned(),
            ..frame.clone()
        };
        assert!(
            !flood.admit(1, &pushed, 1, later),
            "a same-document URL change keeps the mute"
        );
        flood.document(1, "f");
        assert!(flood.admit(1, &pushed, 1, later));
    }

    #[test]
    fn bridge_byte_budget_mutes() {
        let mut flood = Flood::default();
        let now = std::time::Instant::now();
        let frame = FrameRef {
            id: "f".to_owned(),
            url: "https://a.example/".to_owned(),
            main: false,
        };
        assert!(flood.admit(1, &frame, MAX_BYTES_PER_SECOND, now));
        assert!(!flood.admit(1, &frame, 1, now), "over the byte budget");
        assert!(!flood.admit(1, &frame, 1, now + std::time::Duration::from_secs(2)));
    }

    #[test]
    fn bridge_flood_forgets_gone_frames() {
        let mut flood = Flood::default();
        let now = std::time::Instant::now();
        for id in ["a", "b"] {
            let frame = FrameRef {
                id: id.to_owned(),
                url: String::new(),
                main: false,
            };
            assert!(flood.admit(1, &frame, 1, now));
        }
        flood.document(1, "a");
        assert_eq!(flood.len(), 1);
        flood.forget(1);
        assert!(flood.is_empty());
    }
}
