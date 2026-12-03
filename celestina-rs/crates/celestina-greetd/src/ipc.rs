//! greetd's IPC wire format (`man 7 greetd-ipc`): a native-endian `u32` length, then UTF-8 JSON.

use std::fmt;
use std::io::{ErrorKind, Read};

use serde_json::{json, Value};

use crate::text::sanitize;

/// Largest response payload accepted, in bytes.
pub const MAX_FRAME: usize = 64 * 1024;
pub use crate::text::MAX_TEXT_CHARS;
/// Worst-case size of a password frame; the caller reserves this once.
pub const SECRET_FRAME_CAPACITY: usize = 4 + 64 + 6 * 510;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    CreateSession { username: String },
    PostAuthMessageResponse,
    StartSession { cmd: Vec<String>, env: Vec<String> },
    CancelSession,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthMessageType {
    Visible,
    Secret,
    Info,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorType {
    AuthError,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    Success,
    Error {
        error_type: ErrorType,
        description: String,
    },
    AuthMessage {
        kind: AuthMessageType,
        text: String,
    },
}

#[derive(Debug)]
pub enum IpcError {
    Io(std::io::Error),
    FrameTooLarge(usize),
    Truncated,
    Json(serde_json::Error),
    UnknownType(String),
    Malformed(&'static str),
    SecretTooLong(usize),
    SecretNotUtf8,
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "greetd socket: {e}"),
            Self::FrameTooLarge(n) => write!(f, "greetd frame of {n} bytes exceeds {MAX_FRAME}"),
            Self::Truncated => f.write_str("greetd closed the socket inside a frame"),
            Self::Json(e) => write!(f, "greetd sent bad JSON: {e}"),
            Self::UnknownType(t) => write!(f, "greetd sent an unknown type: {t}"),
            Self::Malformed(what) => {
                write!(f, "greetd frame is missing or has a bad field: {what}")
            }
            Self::SecretTooLong(n) => write!(f, "secret of {n} bytes exceeds {MAX_SECRET} bytes"),
            Self::SecretNotUtf8 => f.write_str("secret is not valid UTF-8"),
        }
    }
}

impl std::error::Error for IpcError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

/// Longest password `encode_secret_response` takes, in bytes.
const MAX_SECRET: usize = 510;
const SECRET_PREFIX: &[u8] = b"{\"type\":\"post_auth_message_response\",\"response\":\"";
const SECRET_SUFFIX: &[u8] = b"\"}";
const HEX: &[u8; 16] = b"0123456789abcdef";

fn request_value(req: &Request) -> Value {
    match req {
        Request::CreateSession { username } => {
            json!({"type": "create_session", "username": username})
        }
        Request::PostAuthMessageResponse => json!({"type": "post_auth_message_response"}),
        Request::StartSession { cmd, env } => {
            json!({"type": "start_session", "cmd": cmd, "env": env})
        }
        Request::CancelSession => json!({"type": "cancel_session"}),
    }
}

/// Append one request frame (length header and JSON) to `out`.
pub fn encode(req: &Request, out: &mut Vec<u8>) {
    // A Value of strings always serialises; the empty fallback is unreachable.
    let payload = serde_json::to_vec(&request_value(req)).unwrap_or_default();
    out.extend_from_slice(&(payload.len() as u32).to_ne_bytes());
    out.extend_from_slice(&payload);
}

/// Append the password frame to `out`, written by hand so the secret never enters a
/// `serde_json::Value`. With `SECRET_FRAME_CAPACITY` reserved, `out` does not reallocate.
/// Nothing is written when the secret is refused.
pub fn encode_secret_response(secret: &[u8], out: &mut Vec<u8>) -> Result<(), IpcError> {
    if secret.len() > MAX_SECRET {
        return Err(IpcError::SecretTooLong(secret.len()));
    }
    let secret = std::str::from_utf8(secret).map_err(|_| IpcError::SecretNotUtf8)?;
    let header_at = out.len();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(SECRET_PREFIX);
    for &b in secret.as_bytes() {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            0..=0x1f => out.extend_from_slice(&[
                b'\\',
                b'u',
                b'0',
                b'0',
                HEX[usize::from(b >> 4)],
                HEX[usize::from(b & 0xf)],
            ]),
            // Plain ASCII and the bytes of multibyte sequences go through unchanged.
            _ => out.push(b),
        }
    }
    out.extend_from_slice(SECRET_SUFFIX);
    let len = (out.len() - header_at - 4) as u32;
    out[header_at..header_at + 4].copy_from_slice(&len.to_ne_bytes());
    Ok(())
}

fn read_full(r: &mut impl Read, buf: &mut [u8]) -> Result<(), IpcError> {
    r.read_exact(buf).map_err(|e| match e.kind() {
        ErrorKind::UnexpectedEof => IpcError::Truncated,
        _ => IpcError::Io(e),
    })
}

fn str_field<'a>(v: &'a Value, key: &'static str) -> Result<&'a str, IpcError> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or(IpcError::Malformed(key))
}

/// Read one response frame. A payload over [`MAX_FRAME`] is refused before any
/// allocation for it; greetd's text is sanitized.
pub fn read_response(r: &mut impl Read) -> Result<Response, IpcError> {
    let mut header = [0u8; 4];
    read_full(r, &mut header)?;
    let len = u32::from_ne_bytes(header) as usize;
    if len > MAX_FRAME {
        return Err(IpcError::FrameTooLarge(len));
    }
    let mut payload = vec![0u8; len];
    read_full(r, &mut payload)?;
    let value: Value = serde_json::from_slice(&payload).map_err(IpcError::Json)?;
    match str_field(&value, "type")? {
        "success" => Ok(Response::Success),
        "error" => {
            let error_type = match str_field(&value, "error_type")? {
                "auth_error" => ErrorType::AuthError,
                "error" => ErrorType::Error,
                other => return Err(IpcError::UnknownType(sanitize(other))),
            };
            let description = sanitize(str_field(&value, "description")?);
            Ok(Response::Error {
                error_type,
                description,
            })
        }
        "auth_message" => {
            let kind = match str_field(&value, "auth_message_type")? {
                "visible" => AuthMessageType::Visible,
                "secret" => AuthMessageType::Secret,
                "info" => AuthMessageType::Info,
                "error" => AuthMessageType::Error,
                other => return Err(IpcError::UnknownType(sanitize(other))),
            };
            let text = sanitize(str_field(&value, "auth_message")?);
            Ok(Response::AuthMessage { kind, text })
        }
        other => Err(IpcError::UnknownType(sanitize(other))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::Cursor;

    fn payload_of(frame: &[u8]) -> Value {
        let len = u32::from_ne_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
        assert_eq!(len, frame.len() - 4);
        serde_json::from_slice(&frame[4..]).unwrap()
    }

    fn frame(json: &str) -> Vec<u8> {
        let mut v = (json.len() as u32).to_ne_bytes().to_vec();
        v.extend_from_slice(json.as_bytes());
        v
    }

    #[test]
    fn encode_matches_the_manual_example() {
        let mut out = Vec::new();
        encode(
            &Request::CreateSession {
                username: "me".into(),
            },
            &mut out,
        );
        assert_eq!(
            payload_of(&out),
            json!({"type": "create_session", "username": "me"})
        );
        assert_eq!(out[..4], ((out.len() - 4) as u32).to_ne_bytes());
    }

    #[test]
    fn secret_frame_escapes_quote_backslash_and_controls() {
        let secret = "a\"b\\c\u{1}\u{f1}\u{20ac}";
        let mut out = Vec::with_capacity(SECRET_FRAME_CAPACITY);
        encode_secret_response(secret.as_bytes(), &mut out).unwrap();
        assert_eq!(
            payload_of(&out),
            json!({"type": "post_auth_message_response", "response": secret})
        );
    }

    #[test]
    fn secret_frame_never_grows_its_buffer() {
        let mut out = Vec::with_capacity(SECRET_FRAME_CAPACITY);
        let before = out.capacity();
        encode_secret_response(&[1u8; 510], &mut out).unwrap();
        assert_eq!(out.capacity(), before);
        assert_eq!(
            out.len(),
            4 + SECRET_PREFIX.len() + 6 * 510 + SECRET_SUFFIX.len()
        );
        assert!(out.len() <= SECRET_FRAME_CAPACITY);
    }

    #[test]
    fn secret_frame_refuses_invalid_utf8() {
        let mut out = Vec::with_capacity(SECRET_FRAME_CAPACITY);
        assert!(encode_secret_response(&[0xff, 0xfe], &mut out).is_err());
        assert!(out.is_empty());
    }

    #[test]
    fn secret_frame_refuses_a_long_secret_without_writing() {
        let mut out = Vec::with_capacity(SECRET_FRAME_CAPACITY);
        assert!(encode_secret_response(&[b'a'; 511], &mut out).is_err());
        assert!(out.is_empty());
    }

    #[test]
    fn info_response_has_no_response_field() {
        let mut out = Vec::new();
        encode(&Request::PostAuthMessageResponse, &mut out);
        assert_eq!(
            payload_of(&out),
            json!({"type": "post_auth_message_response"})
        );
    }

    struct PanicsOnSecondRead {
        header: Option<[u8; 4]>,
    }
    impl Read for PanicsOnSecondRead {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let header = self.header.take().expect("second read");
            buf[..4].copy_from_slice(&header);
            Ok(4)
        }
    }

    #[test]
    fn oversized_frame_is_refused_before_reading_it() {
        let mut r = PanicsOnSecondRead {
            header: Some(((MAX_FRAME + 1) as u32).to_ne_bytes()),
        };
        assert!(
            matches!(read_response(&mut r), Err(IpcError::FrameTooLarge(n)) if n == MAX_FRAME + 1)
        );
    }

    #[test]
    fn truncated_frame_is_an_error() {
        let mut bytes = frame("{\"type\":\"success\"}");
        bytes.truncate(bytes.len() - 3);
        assert!(matches!(
            read_response(&mut Cursor::new(bytes)),
            Err(IpcError::Truncated)
        ));
        assert!(matches!(
            read_response(&mut Cursor::new(vec![1u8, 0])),
            Err(IpcError::Truncated)
        ));
    }

    #[test]
    fn unknown_type_is_an_error() {
        let r = read_response(&mut Cursor::new(frame("{\"type\":\"surprise\"}")));
        assert!(matches!(r, Err(IpcError::UnknownType(_))));
        let r = read_response(&mut Cursor::new(frame(
            "{\"type\":\"error\",\"error_type\":\"weird\",\"description\":\"x\"}",
        )));
        assert!(matches!(r, Err(IpcError::UnknownType(_))));
        let r = read_response(&mut Cursor::new(frame(
            "{\"type\":\"auth_message\",\"auth_message_type\":\"weird\",\"auth_message\":\"x\"}",
        )));
        assert!(matches!(r, Err(IpcError::UnknownType(_))));
    }

    #[test]
    fn start_session_env_is_key_equals_value_strings() {
        let mut out = Vec::new();
        encode(
            &Request::StartSession {
                cmd: vec!["niri".into(), "--session".into()],
                env: vec!["XDG_SESSION_TYPE=wayland".into()],
            },
            &mut out,
        );
        assert_eq!(
            payload_of(&out),
            json!({"type": "start_session", "cmd": ["niri", "--session"], "env": ["XDG_SESSION_TYPE=wayland"]})
        );
    }

    #[test]
    fn responses_decode_and_are_sanitized() {
        let r = read_response(&mut Cursor::new(frame("{\"type\":\"success\"}"))).unwrap();
        assert_eq!(r, Response::Success);
        let r = read_response(&mut Cursor::new(frame(
            "{\"type\":\"error\",\"error_type\":\"auth_error\",\"description\":\"no\\nway\\u001b\"}",
        )))
        .unwrap();
        assert_eq!(
            r,
            Response::Error {
                error_type: ErrorType::AuthError,
                description: "noway".into()
            }
        );
        let r = read_response(&mut Cursor::new(frame(
            "{\"type\":\"auth_message\",\"auth_message_type\":\"secret\",\"auth_message\":\"Password:\\t\"}",
        )))
        .unwrap();
        assert_eq!(
            r,
            Response::AuthMessage {
                kind: AuthMessageType::Secret,
                text: "Password:".into()
            }
        );
    }
}
