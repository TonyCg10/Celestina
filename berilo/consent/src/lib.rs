//! Cookie notices (design 3.3): which frames get the rejecting script, the script itself, what a site stored, and the state shown. Nothing here talks to CEF or to a window.

mod page;
mod platforms;
mod script;
mod state;
mod stored;

pub use page::{Page, GO, READY, STOP};
pub use platforms::{runs_in, Frame};
pub use script::{in_world, script};
pub use state::{Hint, Notice, Watch};
pub use stored::{is_known, read, Stored, COOKIES_MAX, VALUE_MAX};
