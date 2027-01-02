//! Reading mode (design 2, row 6): the script of Berilo's isolated world, the commands it is sent, and the closed set of words it says back. Nothing here talks to CEF or to a window.

mod appearance;
mod message;
mod script;

pub use appearance::{Appearance, Background, Face, Width, SIZE_MAX, SIZE_MIN};
pub use message::{text, Command, Message};
pub use script::script;
