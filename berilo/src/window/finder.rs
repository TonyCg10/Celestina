//! The finder in the window: who gets the keys once it closes.

use super::{page_key, Browser};
use crate::{host::Host, ui, web::finder};
use celestina_app::AppCx;

impl<E: Host> Browser<E> {
    /// The finder closed: the page takes the keys back, unless something
    /// else took the field or the focus.
    pub(super) fn leave_finder(&mut self, cx: &mut AppCx<'_>) {
        let left = self.ui.take_finder_left();
        let busy = self.ui.address().editing() || self.tabs.glance().is_some();
        if !left || busy || self.active_view().is_none() || self.window != cx.window() {
            return;
        }
        let its = [ui::address::k_address_field(), finder::k_card()];
        if cx.focused().is_none_or(|key| its.contains(&key)) {
            cx.focus(page_key());
        }
    }
}
