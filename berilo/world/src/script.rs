//! The scripts that share Berilo's isolated world: which function each is of, which frames it goes to, and the channel placed before its source.

use std::sync::Arc;

use serde_json::{json, Value};

const CHANNEL: &str = include_str!("../script/channel.js");

macro_rules! features {
    ($($variant:ident = $name:literal),+ $(,)?) => {
        /// A browser function with a script in the world.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Feature {
            $($variant),+
        }

        impl Feature {
            pub(crate) fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }

            pub(crate) fn named(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }

            /// The JavaScript expression of a function that takes one text
            /// and says it to Berilo as this feature's.
            pub const fn report(self) -> &'static str {
                match self {
                    $(Self::$variant => {
                        concat!("(text) => beriloChannel.say(\"", $name, "\", text)")
                    }),+
                }
            }

            /// The JavaScript expression of a function that takes the
            /// function to call with each text Berilo sends this feature.
            pub const fn hear(self) -> &'static str {
                match self {
                    $(Self::$variant => {
                        concat!("(take) => beriloChannel.hear(\"", $name, "\", take)")
                    }),+
                }
            }
        }
    };
}

features! {
    Cookies = "cookies",
    Reader = "reader",
    Sponsor = "sponsor",
    Translate = "translate",
    Float = "float",
    Pager = "pager",
}

/// Where a script goes.
#[derive(Clone, Copy, Debug)]
pub enum Frames {
    /// The tab's own page alone.
    Top,
    /// Also the inner frames whose address passes. One of another site gets
    /// the script just after it committed such an address. Frames of the
    /// page's own site share its process and run the script whatever their
    /// address: the source checks for itself.
    Inner(fn(&str) -> bool),
}

/// A script compiled into Berilo. Cheap to clone; make it once.
#[derive(Clone, Debug)]
pub struct Script {
    pub(crate) feature: Feature,
    pub(crate) frames: Frames,
    source: Arc<str>,
}

impl Script {
    /// `source` is Berilo's own code, never text of a page. It runs once in a
    /// document, at its start or when the script is turned on, and only in
    /// `http(s)` ones.
    pub fn new(feature: Feature, frames: Frames, source: impl Into<Arc<str>>) -> Self {
        Self {
            feature,
            frames,
            source: source.into(),
        }
    }

    pub fn feature(&self) -> Feature {
        self.feature
    }

    pub(crate) fn inner(&self, url: &str) -> bool {
        match self.frames {
            Frames::Top => false,
            Frames::Inner(passes) => passes(url),
        }
    }

    /// The source to register, the channel before it.
    pub(crate) fn text(&self, receiver: &Receiver) -> String {
        let top = match self.frames {
            Frames::Top => "if (window !== window.top) return;\n",
            Frames::Inner(_) => "",
        };
        format!(
            "(() => {{\nif (!/^https?:$/.test(location.protocol)) return;\n{top}\
             const RECEIVER = {};\n{CHANNEL}\
             if (!beriloChannel.begin({})) return;\n{}\n}})();\n",
            Value::from(receiver.0.as_str()),
            Value::from(self.feature.name()),
            self.source
        )
    }
}

/// The name of the world's one receiver, random in each run so that a page
/// cannot define it beforehand.
#[derive(Clone, Debug)]
pub struct Receiver(String);

impl Receiver {
    /// From 16 bytes of the kernel's random source.
    pub fn new(random: [u8; 16]) -> Self {
        let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(format!("berilo{hex}"))
    }

    /// The one expression Berilo evaluates.
    pub(crate) fn call(&self, to: Feature, text: &str) -> String {
        let envelope = json!({"to": to.name(), "text": text}).to_string();
        format!("{}({})", self.0, Value::from(envelope))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_never_code() -> Result<(), serde_json::Error> {
        let receiver = Receiver::new([0xab; 16]);
        let name = format!("berilo{}", "ab".repeat(16));
        for text in ["\");alert(1);(\"", "\\", "\u{2028}</script>", "${x}`\n"] {
            let call = receiver.call(Feature::Reader, text);
            let argument = call
                .strip_prefix(&format!("{name}("))
                .and_then(|rest| rest.strip_suffix(')'))
                .unwrap_or_default();
            let envelope: String = serde_json::from_str(argument)?;
            let envelope: Value = serde_json::from_str(&envelope)?;
            assert_eq!(envelope, json!({"to": "reader", "text": text}));
        }
        Ok(())
    }
}
