//! Berilo's own request to float a page's video (`documentPictureInPicture`): the script that tells of a playing video and moves it, and the one word it is pressed with (threat model 6.13).

use serde_json::Value;

use crate::script::{Feature, Frames, Script};

/// The only word the script takes; it does nothing without the gesture of
/// `World::float`.
pub(crate) const GO: &str = "go";
/// Has the script say again what it has: sent when the page's document
/// changed, which also tells the documents that are gone.
pub const CHECK: &str = "check";

/// What came of the person's press, for one document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// The gesture is on its way to it.
    Sent,
    /// It is navigating, or some frame of its page is: nothing was sent, and
    /// the document may stay.
    NotNow,
    /// There is no such document, or the feature is off.
    Gone,
}

/// What a document's script says of its videos: a hint that only shows or
/// hides Berilo's control, and after the person's press whether what comes
/// next is its video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Float {
    /// One plays, and this document could float it.
    Playing,
    /// None does.
    Idle,
    /// It was pressed with a video: the window or the full screen it asks for
    /// now is that video's.
    Floats,
    /// It could not after all, after [`Float::Floats`].
    Stays,
}

impl Float {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "playing" => Some(Self::Playing),
            "idle" => Some(Self::Idle),
            "floats" => Some(Self::Floats),
            "stays" => Some(Self::Stays),
            _ => None,
        }
    }
}

/// The script, for the page and its inner frames. `held` and `bring` are
/// Berilo's words where the video was: what happened, and the button that
/// brings it back.
pub fn in_world(held: &str, bring: &str) -> Script {
    let feature = Feature::Float;
    let source = include_str!("../script/float.js")
        .replace("REPORT", feature.report())
        .replace("HEAR", feature.hear())
        .replace("HELD", &Value::from(held).to_string())
        .replace("BRING", &Value::from(bring).to_string());
    Script::new(feature, Frames::Inner(|_| true), source)
}
