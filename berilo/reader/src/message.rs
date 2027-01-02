//! What passes between Berilo and the reading script: the commands it is sent and the closed set of words it reports.

use serde_json::{json, Value};

use crate::appearance::Appearance;

/// What Berilo asks of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Say again whether there is an article (the address changed in place).
    Check,
    /// Draw the article.
    Enter(Appearance),
    /// Change how it looks, when it is drawn.
    Look(Appearance),
    /// Back to the page.
    Leave,
}

/// The text to send the script, as JSON. Nothing of a page goes into it.
pub fn text(command: Command) -> String {
    let body = match command {
        Command::Check => json!({"op": "check"}),
        Command::Leave => json!({"op": "leave"}),
        Command::Enter(look) => json!({"op": "enter", "look": words(look)}),
        Command::Look(look) => json!({"op": "look", "look": words(look)}),
    };
    body.to_string()
}

fn words(look: Appearance) -> Value {
    let (face, width, background) = look.words();
    json!({"face": face, "size": look.size(), "width": width, "background": background})
}

/// What the script reports. A hint: a compromised renderer can say any of
/// them, and none of them does more than move the book button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message {
    /// The page has an article: the button shows.
    Readable,
    Unreadable,
    /// The article is drawn.
    Reading,
    /// The page is back.
    Left,
    /// No article could be read out of the page.
    Failed,
}

impl Message {
    /// The message of exactly this word; anything else, whatever its size, is
    /// nothing.
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "readable" => Self::Readable,
            "unreadable" => Self::Unreadable,
            "reading" => Self::Reading,
            "left" => Self::Left,
            "failed" => Self::Failed,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_closed_words_are_messages() {
        assert_eq!(Message::parse("readable"), Some(Message::Readable));
        assert_eq!(Message::parse("left"), Some(Message::Left));
        for other in ["", "readable ", "Readable", "{\"type\":\"readable\"}"] {
            assert_eq!(Message::parse(other), None, "{other}");
        }
        assert_eq!(Message::parse(&"a".repeat(1 << 20)), None);
    }

    #[test]
    fn a_command_is_one_json_object() -> Result<(), serde_json::Error> {
        let body: Value = serde_json::from_str(&text(Command::Enter(Appearance::default())))?;
        assert_eq!(body["op"], "enter");
        assert_eq!(
            body["look"],
            json!({"face": "serif", "size": 19, "width": "medium", "background": "dark"})
        );
        Ok(())
    }
}
