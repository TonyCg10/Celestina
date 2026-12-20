//! The overlay's surface and options, without a compositor.

use celestina_app_overlay::OverlaySpec;
use celestina_wayland::{Anchoring, KeyboardInteractivity, Layer};

fn spec() -> OverlaySpec {
    OverlaySpec {
        namespace: "pirita-centre",
        shortcuts: Vec::new(),
        exit_after: None,
        metrics: false,
    }
}

#[test]
fn the_overlay_covers_the_output_and_starts_hidden() {
    let layer = spec().layer_spec();
    assert_eq!(layer.layer, Layer::Overlay);
    assert_eq!(layer.anchor, Anchoring::Fill);
    assert_eq!(layer.keyboard, KeyboardInteractivity::Exclusive);
    assert_eq!(layer.exclusive_zone, -1);
    assert_eq!(layer.namespace, "pirita-centre");
    let options = spec().window_options();
    assert!(options.start_hidden);
    assert_eq!(options.app_id, "pirita-centre");
}
