//! Clipboard between pages and the system (threat model 6.3). Copy: the
//! page's own copy, through the bridge, published only after real input.
//! Paste: only on a native Ctrl+V; the system offer goes to the page as a
//! synthetic `paste` event. Content never reaches a log or an error.

use berilo_engine::bridge::{MAX_PNG, MAX_TEXT};

/// Types asked of the system on a paste, best first.
pub const PASTE_TYPES: &[&str] = &[
    "image/png",
    "text/html",
    "text/plain;charset=utf-8",
    "text/plain",
];

/// Whether a key press is a native paste (Ctrl+V or Ctrl+Shift+V).
pub fn is_paste(keysym: u32, ctrl: bool, alt: bool) -> bool {
    ctrl && !alt && matches!(keysym, 0x76 | 0x56)
}

/// The offers for a page's copy, as the system clipboard takes them.
pub fn copy_offers(text: String, html: String, png: Vec<u8>) -> Vec<(String, Vec<u8>)> {
    let mut offers = Vec::new();
    if !png.is_empty() && png.len() <= MAX_PNG {
        offers.push(("image/png".to_owned(), png));
    }
    if !html.is_empty() && html.len() <= MAX_TEXT {
        offers.push(("text/html".to_owned(), html.into_bytes()));
    }
    if !text.is_empty() && text.len() <= MAX_TEXT {
        offers.push((
            "text/plain;charset=utf-8".to_owned(),
            text.clone().into_bytes(),
        ));
        offers.push(("text/plain".to_owned(), text.into_bytes()));
    }
    offers
}

/// The bridge payload of a paste, or `None` when the offer is over its cap
/// or not text where text is expected.
pub fn paste_payload(mime: &str, bytes: Vec<u8>) -> Option<String> {
    let json = match mime {
        "image/png" => {
            if bytes.len() > MAX_PNG || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return None;
            }
            serde_json::json!({ "png": base64(&bytes) })
        }
        "text/html" => {
            if bytes.len() > MAX_TEXT {
                return None;
            }
            serde_json::json!({ "html": String::from_utf8(bytes).ok()? })
        }
        _ => {
            if bytes.len() > MAX_TEXT {
                return None;
            }
            serde_json::json!({ "text": String::from_utf8(bytes).ok()? })
        }
    };
    Some(json.to_string())
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ABC[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_only_on_user_gesture() {
        // A paste starts only from the native key; the page has no way to
        // ask for one (no bridge message reads the clipboard).
        assert!(is_paste(0x76, true, false));
        assert!(is_paste(0x56, true, false), "Ctrl+Shift+V");
        assert!(!is_paste(0x76, false, false));
        assert!(!is_paste(0x76, true, true));
        assert!(berilo_engine::bridge::parse("paste", vec![]).is_none());
        assert!(berilo_engine::bridge::parse("clipboard-read", vec![]).is_none());
    }

    #[test]
    fn oversized_image_refused() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(MAX_PNG + 1, 0);
        assert_eq!(paste_payload("image/png", png), None);
        assert_eq!(
            paste_payload("image/png", b"GIF89a".to_vec()),
            None,
            "not a PNG"
        );
        assert_eq!(paste_payload("text/plain", vec![0xff]), None, "not UTF-8");
        assert!(copy_offers(String::new(), String::new(), vec![0; MAX_PNG + 1]).is_empty());
    }

    #[test]
    fn copy_from_page_reaches_system_selection() {
        let offers = copy_offers("hola".to_owned(), "<b>hola</b>".to_owned(), Vec::new());
        let types: Vec<&str> = offers.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(
            types,
            vec!["text/html", "text/plain;charset=utf-8", "text/plain"]
        );
        assert_eq!(
            paste_payload("text/plain", b"hi".to_vec()).as_deref(),
            Some(r#"{"text":"hi"}"#)
        );
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
