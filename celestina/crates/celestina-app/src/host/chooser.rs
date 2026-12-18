//! The host's side of the file dialog: opens it from the window and posts
//! its answer into the loop.

use super::*;
use crate::portal::Ask;

impl<A: App> Host<A> {
    /// Opens the dialog `ask` for `tag` over the window. Refused (and
    /// logged) while another is open; an answer comes as
    /// [`HostMessage::Chosen`].
    pub(super) fn open_chooser(&mut self, tag: u32, ask: Ask, fx: &mut dyn Effects) {
        let Some(wake) = self.wake.clone() else {
            tracing::warn!("file chooser: the loop is not running; request dropped");
            return;
        };
        let handle = fx.export_handle();
        self.chooser.start(
            ask,
            handle.as_deref(),
            || async_io::block_on(zbus::Connection::session()),
            move |paths| {
                // A loop that is gone has nobody to tell.
                let _ = wake.send(HostMessage::Chosen(tag, paths));
            },
        );
    }
}
