//! The scrcpy server's wire as `magnetitad` speaks it over adb (scrcpy 5.1):
//! the server's command line, the video socket's stream meta and packets,
//! the control messages, and the app list `list_apps=true` prints.
//!
//! Formats from scrcpy's `doc/develop.md` and the v5.1 server sources
//! (`Options`, `DesktopConnection`, `Streamer`, `ControlMessageReader`,
//! `LogUtils`); the tests pin them as byte literals. Everything is big endian.

/// Where the server jar is pushed on the phone.
pub(crate) const DEVICE_JAR: &str = "/data/local/tmp/magnetita-scrcpy-server.jar";

/// The video socket's first byte in forward-tunnel mode: it proves the server
/// accepted, since adb's forward accepts a TCP connection even with nothing
/// listening on the phone.
pub(crate) const DUMMY_BYTE: u8 = 0;

/// The server's codec id for H.264 (`"h264"` in ASCII).
pub(crate) const CODEC_H264: u32 = 0x6832_3634;

/// A packet larger than this ends the stream: no encoder output of a phone
/// screen comes near it, and a broken stream must not make the daemon
/// allocate without bound.
pub(crate) const MAX_PACKET: usize = 16 * 1024 * 1024;

/// What the server mirrors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// The phone's main display.
    Full,
    /// A new virtual display; the app is started on it by a control message
    /// once the control socket is up (scrcpy 5.1 has no server option for
    /// it).
    App(String),
}

/// The server's options for one mirror.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ServerOptions {
    /// 31 bits: the server parses it as hex into a signed int.
    pub(crate) scid: u32,
    pub(crate) target: Target,
    /// Longest edge; 0 for native.
    pub(crate) max_size: u16,
    pub(crate) max_fps: u8,
    pub(crate) bit_rate: u32,
}

/// The abstract socket the server listens on.
pub(crate) fn socket_name(scid: u32) -> String {
    format!("scrcpy_{:08x}", scid & 0x7fff_ffff)
}

/// The command `adb shell` runs, as its words. Frame meta stays on: its
/// session packets carry the picture size, which touches must name exactly
/// or the server drops them.
pub(crate) fn server_command(version: &str, options: &ServerOptions) -> Vec<String> {
    let mut words = vec![
        format!("CLASSPATH={DEVICE_JAR}"),
        "app_process".into(),
        "/".into(),
        "com.genymobile.scrcpy.Server".into(),
        version.into(),
        format!("scid={:08x}", options.scid & 0x7fff_ffff),
        "log_level=info".into(),
        "video=true".into(),
        "audio=false".into(),
        "control=true".into(),
        "tunnel_forward=true".into(),
        "send_device_meta=false".into(),
        "send_frame_meta=true".into(),
        "send_dummy_byte=true".into(),
        "send_stream_meta=true".into(),
        "video_codec=h264".into(),
        "clipboard_autosync=false".into(),
        format!("video_bit_rate={}", options.bit_rate),
    ];
    if options.max_size > 0 {
        words.push(format!("max_size={}", options.max_size));
    }
    if options.max_fps > 0 {
        words.push(format!("max_fps={}", options.max_fps));
    }
    if matches!(options.target, Target::App(_)) {
        words.push("new_display=".into());
    }
    words
}

/// The command that prints the phone's apps and exits.
pub(crate) fn list_apps_command(version: &str) -> Vec<String> {
    vec![
        format!("CLASSPATH={DEVICE_JAR}"),
        "app_process".into(),
        "/".into(),
        "com.genymobile.scrcpy.Server".into(),
        version.into(),
        "log_level=info".into(),
        "video=false".into(),
        "audio=false".into(),
        "control=false".into(),
        "cleanup=false".into(),
        "list_apps=true".into(),
    ]
}

/// The version `scrcpy --version` names on its first line
/// (`scrcpy 5.1 <https://…>`): the server refuses any other.
pub(crate) fn parse_version(output: &str) -> Option<String> {
    let mut words = output.lines().next()?.split_whitespace();
    (words.next()? == "scrcpy")
        .then(|| words.next())
        .flatten()
        .filter(|v| {
            v.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        })
        .map(str::to_owned)
}

/// Whether the server's output says its version is not the one asked for.
pub(crate) fn is_version_mismatch(output: &str) -> bool {
    output.contains("does not match the client")
}

/// `(label, package)` from `list_apps=true`'s output: one ` * Name  pkg`
/// (system) or ` - Name  pkg` (user) line per app; a name of 30 characters
/// or more puts the package alone on the next line.
pub(crate) fn parse_app_list(output: &str) -> Vec<(String, String)> {
    let mut apps = Vec::new();
    let mut pending: Option<String> = None;
    for line in output.lines() {
        let trimmed = line.trim_start();
        let entry = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "));
        match entry {
            Some(rest) => {
                pending = None;
                let rest = rest.trim_end();
                match rest.rsplit_once(char::is_whitespace) {
                    Some((name, package)) if is_package(package) && !name.trim().is_empty() => {
                        apps.push((name.trim().to_owned(), package.to_owned()));
                    }
                    _ => pending = Some(rest.trim().to_owned()),
                }
            }
            None => {
                let word = trimmed.trim();
                if let Some(name) = pending.take() {
                    if is_package(word) && !name.is_empty() {
                        apps.push((name, word.to_owned()));
                    }
                }
            }
        }
    }
    apps.sort_by_key(|(name, _)| name.to_lowercase());
    apps
}

/// An Android package name: dotted words of letters, digits and `_`.
pub(crate) fn is_package(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 255
        && word.contains('.')
        && word.split('.').all(|part| {
            part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Android's `MotionEvent` actions the mirror sends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TouchPhase {
    Down,
    Up,
    Move,
}

/// One control message, client to server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Control {
    /// `INJECT_KEYCODE`: an Android key code down or up.
    Key { keycode: u32, pressed: bool },
    /// `INJECT_TOUCH_EVENT`, in the pixels of the picture of `size`.
    Touch {
        phase: TouchPhase,
        pointer: u64,
        x: u32,
        y: u32,
        size: (u16, u16),
    },
    /// `BACK_OR_SCREEN_ON`: Back, or wake a dark screen.
    BackOrScreenOn { pressed: bool },
    /// `START_APP`: by package name.
    StartApp(String),
    /// `RESET_VIDEO`: restart the encoder, so a key frame follows.
    ResetVideo,
    /// `SET_DISPLAY_POWER`: the phone's panel on or off; the picture keeps
    /// streaming while it is dark.
    SetDisplayPower { on: bool },
}

const TYPE_INJECT_KEYCODE: u8 = 0;
const TYPE_INJECT_TOUCH_EVENT: u8 = 2;
const TYPE_BACK_OR_SCREEN_ON: u8 = 4;
const TYPE_SET_DISPLAY_POWER: u8 = 10;
const TYPE_START_APP: u8 = 16;
const TYPE_RESET_VIDEO: u8 = 17;

/// `KeyEvent.ACTION_DOWN` / `ACTION_UP`.
fn key_action(pressed: bool) -> u8 {
    if pressed {
        0
    } else {
        1
    }
}

impl Control {
    /// Whether a full queue may drop it: only moves; a release dropped
    /// would leave a finger or a key held on the phone.
    pub(crate) fn droppable(&self) -> bool {
        matches!(
            self,
            Control::Touch {
                phase: TouchPhase::Move,
                ..
            }
        )
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        match self {
            Control::Key { keycode, pressed } => {
                out.push(TYPE_INJECT_KEYCODE);
                out.push(key_action(*pressed));
                out.extend_from_slice(&keycode.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes()); // repeat
                out.extend_from_slice(&0u32.to_be_bytes()); // meta state
            }
            Control::Touch {
                phase,
                pointer,
                x,
                y,
                size,
            } => {
                out.push(TYPE_INJECT_TOUCH_EVENT);
                out.push(match phase {
                    TouchPhase::Down => 0,
                    TouchPhase::Up => 1,
                    TouchPhase::Move => 2,
                });
                out.extend_from_slice(&pointer.to_be_bytes());
                out.extend_from_slice(&x.to_be_bytes());
                out.extend_from_slice(&y.to_be_bytes());
                out.extend_from_slice(&size.0.to_be_bytes());
                out.extend_from_slice(&size.1.to_be_bytes());
                // Pressure as 16-bit fixed point: 0xffff is 1.0.
                let pressure: u16 = if *phase == TouchPhase::Up { 0 } else { 0xffff };
                out.extend_from_slice(&pressure.to_be_bytes());
                out.extend_from_slice(&0u32.to_be_bytes()); // action button
                out.extend_from_slice(&0u32.to_be_bytes()); // buttons
            }
            Control::BackOrScreenOn { pressed } => {
                out.push(TYPE_BACK_OR_SCREEN_ON);
                out.push(key_action(*pressed));
            }
            Control::StartApp(package) => {
                out.push(TYPE_START_APP);
                let bytes = package.as_bytes();
                let len = bytes.len().min(255);
                out.push(len as u8);
                out.extend_from_slice(&bytes[..len]);
            }
            Control::ResetVideo => out.push(TYPE_RESET_VIDEO),
            Control::SetDisplayPower { on } => {
                out.push(TYPE_SET_DISPLAY_POWER);
                out.push(u8::from(*on));
            }
        }
        out
    }
}

/// What the video socket carries after its dummy byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VideoEvent {
    /// The codec id, once; `0` disabled, `1` a configuration error.
    Codec(u32),
    /// A capture session began (start, rotation, reset): its picture size.
    Session { width: u32, height: u32 },
    /// An encoded packet; `config` carries the parameter sets.
    Packet {
        config: bool,
        key: bool,
        bytes: Vec<u8>,
    },
}

/// Why the video stream cannot be read further.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VideoError {
    PacketTooLarge(usize),
}

impl std::fmt::Display for VideoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VideoError::PacketTooLarge(size) => write!(f, "a video packet of {size} bytes"),
        }
    }
}

/// Cuts the video socket's bytes (after the dummy byte) into events,
/// whatever sizes the reads come in.
#[derive(Default)]
pub(crate) struct VideoParser {
    buffer: Vec<u8>,
    codec_read: bool,
}

const SESSION_FLAG: u64 = 1 << 63;
const CONFIG_FLAG: u64 = 1 << 62;
const KEY_FLAG: u64 = 1 << 61;

impl VideoParser {
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<VideoEvent>, VideoError> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        let mut at = 0;
        loop {
            let rest = &self.buffer[at..];
            if !self.codec_read {
                let Some(id) = rest.get(..4) else { break };
                events.push(VideoEvent::Codec(u32::from_be_bytes([
                    id[0], id[1], id[2], id[3],
                ])));
                self.codec_read = true;
                at += 4;
                continue;
            }
            let Some(header) = rest.get(..12) else { break };
            let mut first = [0u8; 8];
            first.copy_from_slice(&header[..8]);
            let flags = u64::from_be_bytes(first);
            let second = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
            if flags & SESSION_FLAG != 0 {
                events.push(VideoEvent::Session {
                    width: (flags & 0xffff_ffff) as u32,
                    height: second,
                });
                at += 12;
                continue;
            }
            let size = second as usize;
            if size > MAX_PACKET {
                return Err(VideoError::PacketTooLarge(size));
            }
            let Some(payload) = rest.get(12..12 + size) else {
                break;
            };
            let config = flags & CONFIG_FLAG != 0;
            events.push(VideoEvent::Packet {
                config,
                key: !config && flags & KEY_FLAG != 0,
                bytes: payload.to_vec(),
            });
            at += 12 + size;
        }
        self.buffer.drain(..at);
        Ok(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(target: Target) -> ServerOptions {
        ServerOptions {
            scid: 0x1234_abcd,
            target,
            max_size: 1440,
            max_fps: 60,
            bit_rate: 6_000_000,
        }
    }

    #[test]
    fn the_socket_name_is_the_scid_in_eight_hex_digits() {
        assert_eq!(socket_name(0x1234_abcd), "scrcpy_1234abcd");
        assert_eq!(socket_name(0xffff_ffff), "scrcpy_7fffffff");
        assert_eq!(socket_name(5), "scrcpy_00000005");
    }

    #[test]
    fn the_full_phone_command_names_the_version_and_the_forward_tunnel() {
        let words = server_command("5.1", &options(Target::Full));
        assert_eq!(
            &words[..6],
            &[
                "CLASSPATH=/data/local/tmp/magnetita-scrcpy-server.jar",
                "app_process",
                "/",
                "com.genymobile.scrcpy.Server",
                "5.1",
                "scid=1234abcd"
            ]
        );
        for word in [
            "video=true",
            "audio=false",
            "control=true",
            "tunnel_forward=true",
            "send_dummy_byte=true",
            "send_frame_meta=true",
            "send_device_meta=false",
            "video_codec=h264",
            "max_size=1440",
            "max_fps=60",
            "video_bit_rate=6000000",
        ] {
            assert!(words.iter().any(|w| w == word), "{word}");
        }
        assert!(!words.iter().any(|w| w.starts_with("new_display")));
    }

    #[test]
    fn an_app_mirror_asks_for_a_new_display() {
        let words = server_command("5.1", &options(Target::App("org.example".into())));
        assert!(words.iter().any(|w| w == "new_display="));
        assert!(!words.iter().any(|w| w.contains("org.example")));
    }

    #[test]
    fn the_version_is_read_from_scrcpy_s_first_line() {
        assert_eq!(
            parse_version("scrcpy 5.1 <https://github.com/Genymobile/scrcpy>\n\nDependencies"),
            Some("5.1".into())
        );
        assert_eq!(parse_version("adb 1.0\n"), None);
        assert_eq!(parse_version("scrcpy 5.1;rm\n"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn a_version_mismatch_is_recognised_in_the_server_s_output() {
        assert!(is_version_mismatch(
            "[server] ERROR: The server version (5.1) does not match the client (5.0)"
        ));
        assert!(!is_version_mismatch("[server] INFO: Device: Pixel"));
    }

    #[test]
    fn the_app_list_keeps_names_and_packages_sorted() {
        let output = "[server] INFO: List of apps:\n \
             * Ajustes                        com.android.settings\n \
             - WhatsApp                       com.whatsapp\n \
             - A name that is thirty characters or longer\n                                \
             org.example.long_name\n \
             - Broken line without package\n";
        assert_eq!(
            parse_app_list(output),
            vec![
                (
                    "A name that is thirty characters or longer".into(),
                    "org.example.long_name".into()
                ),
                ("Ajustes".into(), "com.android.settings".into()),
                ("WhatsApp".into(), "com.whatsapp".into()),
            ]
        );
    }

    #[test]
    fn a_package_name_is_dotted_words() {
        assert!(is_package("com.whatsapp"));
        assert!(is_package("org.example.long_name2"));
        assert!(!is_package("whatsapp"));
        assert!(!is_package("com..x"));
        assert!(!is_package("com.1x"));
        assert!(!is_package("com.x;rm"));
    }

    #[test]
    fn a_key_is_fourteen_bytes() {
        assert_eq!(
            Control::Key {
                keycode: 3,
                pressed: true
            }
            .encode(),
            [0, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            Control::Key {
                keycode: 187,
                pressed: false
            }
            .encode()[..6],
            [0, 1, 0, 0, 0, 187]
        );
    }

    #[test]
    fn a_touch_is_thirty_two_bytes() {
        let down = Control::Touch {
            phase: TouchPhase::Down,
            pointer: 1,
            x: 0x0102,
            y: 0x0304,
            size: (1080, 2400),
        }
        .encode();
        assert_eq!(
            down,
            [
                2, 0, // type, ACTION_DOWN
                0, 0, 0, 0, 0, 0, 0, 1, // pointer id
                0, 0, 1, 2, 0, 0, 3, 4, // x, y
                0x04, 0x38, 0x09, 0x60, // 1080, 2400
                0xff, 0xff, // pressure 1.0
                0, 0, 0, 0, 0, 0, 0, 0, // action button, buttons
            ]
        );
        let up = Control::Touch {
            phase: TouchPhase::Up,
            pointer: 0,
            x: 0,
            y: 0,
            size: (1, 1),
        }
        .encode();
        assert_eq!((up[1], &up[22..24]), (1, &[0u8, 0][..]));
    }

    #[test]
    fn back_start_app_and_reset_video() {
        assert_eq!(Control::BackOrScreenOn { pressed: true }.encode(), [4, 0]);
        assert_eq!(Control::BackOrScreenOn { pressed: false }.encode(), [4, 1]);
        assert_eq!(
            Control::StartApp("a.b".into()).encode(),
            [16, 3, b'a', b'.', b'b']
        );
        assert_eq!(Control::ResetVideo.encode(), [17]);
    }

    #[test]
    fn the_display_power_is_type_ten_with_one_byte() {
        assert_eq!(Control::SetDisplayPower { on: false }.encode(), [10, 0]);
        assert_eq!(Control::SetDisplayPower { on: true }.encode(), [10, 1]);
        assert!(!Control::SetDisplayPower { on: false }.droppable());
    }

    #[test]
    fn only_moves_may_be_dropped() {
        let touch = |phase| Control::Touch {
            phase,
            pointer: 0,
            x: 0,
            y: 0,
            size: (1, 1),
        };
        assert!(touch(TouchPhase::Move).droppable());
        assert!(!touch(TouchPhase::Up).droppable());
        assert!(!touch(TouchPhase::Down).droppable());
        assert!(!Control::Key {
            keycode: 4,
            pressed: false
        }
        .droppable());
    }

    #[test]
    fn the_video_stream_parses_across_any_read_boundary() {
        let mut stream = vec![0x68, 0x32, 0x36, 0x34];
        // Session 1080x2400.
        stream.extend_from_slice(&[0x80, 0, 0, 0, 0, 0, 0x04, 0x38, 0, 0, 0x09, 0x60]);
        // Config packet of 3 bytes.
        stream.extend_from_slice(&[0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 7, 8, 9]);
        // Key frame of 2 bytes, pts 5.
        stream.extend_from_slice(&[0x20, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 2, 1, 2]);
        // Plain frame of 1 byte.
        stream.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 1, 3]);
        let expected = vec![
            VideoEvent::Codec(CODEC_H264),
            VideoEvent::Session {
                width: 1080,
                height: 2400,
            },
            VideoEvent::Packet {
                config: true,
                key: false,
                bytes: vec![7, 8, 9],
            },
            VideoEvent::Packet {
                config: false,
                key: true,
                bytes: vec![1, 2],
            },
            VideoEvent::Packet {
                config: false,
                key: false,
                bytes: vec![3],
            },
        ];
        for chunk in [1, 2, 5, 13, stream.len()] {
            let mut parser = VideoParser::default();
            let mut events = Vec::new();
            for piece in stream.chunks(chunk) {
                events.extend(parser.push(piece).unwrap_or_default());
            }
            assert_eq!(events, expected, "reads of {chunk}");
        }
    }

    #[test]
    fn an_oversized_packet_ends_the_stream() {
        let mut parser = VideoParser::default();
        let mut stream = vec![0x68, 0x32, 0x36, 0x34, 0, 0, 0, 0, 0, 0, 0, 0];
        stream.extend_from_slice(&u32::MAX.to_be_bytes());
        assert!(matches!(
            parser.push(&stream),
            Err(VideoError::PacketTooLarge(_))
        ));
    }
}
