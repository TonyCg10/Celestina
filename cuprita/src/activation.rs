//! The single-instance hand-off: a second launch asks the running window to
//! raise itself and exits (`celestina_app::activation`, over
//! `celestina_core::activation`).

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{ActivationName, Owner};

use crate::app::Message;

/// The bus name, which is also the window's app id: the suite's one constant.
pub const NAME: ActivationName = celestina_core::activation::CUPRITA;

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch and the process exits 0 here; `None` means the bus could not settle
/// it (said on stderr) and the launch goes on alone. Cuprita opens no files:
/// a request with paths only raises the window.
pub fn claim(raise: &Handoff<Message>) -> Option<Owner> {
    activation::serve(
        NAME,
        raise,
        &[],
        || Message::Activate,
        |_paths| Message::Activate,
    )
}
