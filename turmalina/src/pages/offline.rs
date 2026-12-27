//! Board 8A: a device without a connection keeps its plates, dimmed, and
//! says when it was seen.

use celestina_app::ViewCx;
use celestina_paint::Role;
use celestina_ui::View;
use turmalina_core::Device;

use crate::{copy, look, page};

/// The head's lines: the state and what the device was last seen through.
pub fn lines(device: &Device) -> (String, Vec<(String, Role)>) {
    (
        copy::STATE_OFFLINE.to_owned(),
        vec![(copy::last_seen(&page::via(device)), Role::TextLo)],
    )
}

/// The device's plates, all at the disabled opacity.
pub fn body(device: &Device, cx: &ViewCx<'_>) -> Vec<(View, usize)> {
    page::plates(device, cx, |_| true)
        .into_iter()
        .map(|(plate, weight)| (look::dimmed(plate), weight))
        .collect()
}
