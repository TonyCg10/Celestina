//! What a document of Berilo's isolated world says through the binding: two kinds, strict JSON, bounded (threat model 6.7). A hostile renderer writes it.

use serde::Deserialize;

use crate::Feature;

/// The most bytes of a message from the world, and of a text to it.
pub const TEXT_MAX: usize = 256 * 1024;
const URL_MAX: usize = 4096;
const TOKEN: usize = 32;

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Raw {
    Hello {
        document: String,
        top: bool,
        url: String,
    },
    Say {
        from: String,
        text: String,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Message {
    Hello {
        document: String,
        top: bool,
        url: String,
    },
    Say {
        from: Feature,
        text: String,
    },
}

pub(crate) fn parse(payload: &str) -> Option<Message> {
    if payload.len() > TEXT_MAX {
        return None;
    }
    match serde_json::from_str(payload).ok()? {
        Raw::Hello { document, top, url } => {
            // The script cuts at 4096 UTF-16 units, each at most 3 bytes.
            let fits = url.len() <= URL_MAX * 3;
            let token = document.len() == TOKEN && document.bytes().all(|b| b.is_ascii_hexdigit());
            (fits && token).then_some(Message::Hello { document, top, url })
        }
        Raw::Say { from, text } => Some(Message::Say {
            from: Feature::named(&from)?,
            text,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "00112233445566778899aabbccddeeff";

    #[test]
    fn only_the_closed_set_is_a_message() {
        assert!(parse(&format!(
            r#"{{"kind":"hello","document":"{TOKEN}","top":true,"url":"https://a.example/"}}"#
        ))
        .is_some());
        assert_eq!(
            parse(r#"{"kind":"say","from":"reader","text":"readable"}"#),
            Some(Message::Say {
                from: Feature::Reader,
                text: "readable".into()
            })
        );
        for other in [
            "",
            "readable",
            r#"{"kind":"say","from":"vault","text":"x"}"#,
            r#"{"kind":"say","from":"reader"}"#,
            r#"{"kind":"say","from":"reader","text":1}"#,
            r#"{"kind":"say","from":"reader","text":"a","text":"b"}"#,
            r#"{"kind":"say","from":"reader","text":"a","more":1}"#,
            r#"{"kind":"say","from":"reader","text":"a"} {}"#,
            r#"{"kind":"run","from":"reader","text":"a"}"#,
            r#"{"kind":"hello","document":"short","top":true,"url":""}"#,
        ] {
            assert_eq!(parse(other), None, "{other}");
        }
    }

    #[test]
    fn an_oversized_message_is_dropped() {
        let say = |n: usize| {
            parse(&format!(
                r#"{{"kind":"say","from":"reader","text":"{}"}}"#,
                "a".repeat(n)
            ))
        };
        assert!(say(TEXT_MAX - 100).is_some());
        assert!(say(TEXT_MAX).is_none());
        let long = "a".repeat(URL_MAX * 3 + 1);
        assert!(parse(&format!(
            r#"{{"kind":"hello","document":"{TOKEN}","top":true,"url":"{long}"}}"#
        ))
        .is_none());
    }
}
