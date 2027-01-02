//! Berilo's isolated world in pages (threat model 6.7): its scripts and their channel, the closed list of DevTools calls, and the frames a message may come from or go to. Nothing here talks to CEF.

mod call;
mod capture;
mod float;
mod message;
mod script;
mod world;

pub use call::Wire;
pub use capture::{CaptureError, Captured, Measured, BASE64_MAX, HEIGHT_MAX, PNG_MAX};
pub use float::{in_world as float_script, Float, Pressed, CHECK as FLOAT_CHECK};
pub use message::TEXT_MAX;
pub use script::{Feature, Frames, Receiver, Script};
pub use world::{FrameId, Heard, Said, Turn, World, WorldFrame};
