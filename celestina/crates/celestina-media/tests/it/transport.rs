//! The transport's width, seek bar, pending seek, volume and buttons.

use std::time::Duration;

use celestina_app::{controls::testing, Key, UiEvent, View};
use celestina_media::transport::{
    play_key, seek_hover, seek_key, transport, transport_event, transport_width, volume_key,
    TransportEvent, TransportLabels, TransportModel, HEIGHT,
};
use celestina_paint::Role;
use celestina_ui::{DrawShape, KeyMods, PointerButton, PointerEvent, PointerPhase, ViewKind};

const LABELS: TransportLabels<'static> = TransportLabels {
    play: "Play",
    pause: "Pause",
    mute: "Mute",
    unmute: "Unmute",
    frame: "Frame",
    streams: "Streams",
};

fn key() -> Key {
    Key::named("transport")
}

fn model() -> TransportModel {
    TransportModel {
        position: Duration::from_secs(10),
        duration: Duration::from_secs(100),
        buffered: None,
        pending_seek: None,
        playing: false,
        volume: 0.5,
        muted: false,
        frame_button: false,
        streams_open: false,
        hover: None,
    }
}

fn at(phase: PointerPhase, k: Key, x: f32) -> UiEvent {
    UiEvent::Pointer(
        k,
        PointerEvent {
            phase,
            pos: (x, 6.0),
            button: Some(PointerButton::Left),
            mods: KeyMods::default(),
            clicks: 1,
        },
    )
}

fn find(view: &View, k: Key) -> Option<&View> {
    if view.key == k {
        return Some(view);
    }
    view.children.iter().find_map(|c| find(c, k))
}

/// The widths of the fills of `role` drawn in the node keyed `k`.
fn fills(view: &View, k: Key, role: Role) -> Vec<f32> {
    fn walk(view: &View, role: Role, out: &mut Vec<f32>) {
        if let ViewKind::Draw { parts, .. } = &view.kind {
            for p in parts {
                if let (DrawShape::Fill { rect, .. }, true) = (&p.shape, p.ink.role == role) {
                    out.push(rect.w);
                }
            }
        }
        for c in &view.children {
            walk(c, role, out);
        }
    }
    let mut out = Vec::new();
    if let Some(node) = find(view, k) {
        walk(node, role, &mut out);
    }
    out
}

fn seek_width(view: View) -> f32 {
    let tree = testing::laid_out(view, (900.0, 200.0));
    testing::rect_of(&tree, seek_key(key())).w
}

#[test]
fn transport_width_caps_at_680() {
    assert_eq!(transport_width(1200.0), 680.0);
    assert_eq!(transport_width(500.0), 468.0);
    assert_eq!(transport_width(10.0), 0.0);
    let tree = testing::laid_out(transport(key(), &model(), 1200.0, &LABELS), (1200.0, 200.0));
    let rect = testing::rect_of(&tree, key());
    assert_eq!((rect.w, rect.h), (680.0, HEIGHT));
    let tree = testing::laid_out(transport(key(), &model(), 500.0, &LABELS), (500.0, 200.0));
    assert_eq!(testing::rect_of(&tree, key()).w, 468.0);
}

#[test]
fn seek_bar_click_reports_time() {
    let m = model();
    let width = seek_width(transport(key(), &m, 900.0, &LABELS));
    assert!(width > 100.0, "{width}");
    let release = at(PointerPhase::Release, seek_key(key()), width / 4.0);
    assert_eq!(
        transport_event(key(), &release, &m, 900.0),
        Some(TransportEvent::Seek(Duration::from_secs(25)))
    );
    let past = at(PointerPhase::Release, seek_key(key()), width * 3.0);
    assert_eq!(
        transport_event(key(), &past, &m, 900.0),
        Some(TransportEvent::Seek(Duration::from_secs(100)))
    );
    let press = at(PointerPhase::Press, seek_key(key()), 10.0);
    assert_eq!(transport_event(key(), &press, &m, 900.0), None);
    let live = TransportModel {
        duration: Duration::ZERO,
        ..m
    };
    assert_eq!(transport_event(key(), &release, &live, 900.0), None);
}

#[test]
fn pending_seek_holds_until_confirmed() {
    let m = model();
    let width = seek_width(transport(key(), &m, 900.0, &LABELS));
    let played = |m: &TransportModel| {
        fills(
            &transport(key(), m, 900.0, &LABELS),
            seek_key(key()),
            Role::MediaProgress,
        )
    };
    assert_eq!(played(&m), [width * 0.1]);
    let held = TransportModel {
        pending_seek: Some(Duration::from_secs(50)),
        ..m
    };
    assert_eq!(
        played(&held),
        [width * 0.5],
        "the bar stays at the asked time"
    );
    let mark = fills(
        &transport(key(), &held, 900.0, &LABELS),
        seek_key(key()),
        Role::AccentLink,
    );
    assert_eq!(mark, [2.0], "the pending mark");
    assert!(fills(
        &transport(key(), &m, 900.0, &LABELS),
        seek_key(key()),
        Role::AccentLink
    )
    .is_empty());
    // The app clears it once the engine confirms: the bar follows the position.
    let confirmed = TransportModel {
        position: Duration::from_secs(50),
        ..m
    };
    assert_eq!(played(&confirmed), [width * 0.5]);
}

#[test]
fn volume_reports_on_press_and_drag_and_a_muted_bar_is_empty() {
    let m = model();
    let vol = volume_key(key());
    assert_eq!(
        transport_event(key(), &at(PointerPhase::Press, vol, 36.0), &m, 900.0),
        Some(TransportEvent::Volume(0.5))
    );
    assert_eq!(
        transport_event(key(), &at(PointerPhase::Drag, vol, 500.0), &m, 900.0),
        Some(TransportEvent::Volume(1.0))
    );
    assert_eq!(
        transport_event(key(), &at(PointerPhase::Release, vol, 5.0), &m, 900.0),
        None
    );
    let level = |m: &TransportModel| {
        fills(
            &transport(key(), m, 900.0, &LABELS),
            vol,
            Role::MediaScrimInk,
        )
    };
    assert_eq!(level(&m), [36.0]);
    assert_eq!(level(&TransportModel { muted: true, ..m }), [0.0]);
}

#[test]
fn buttons_report_and_the_frame_button_is_for_films() {
    let m = model();
    let click = |name: &str| {
        UiEvent::Click(match name {
            "play" => play_key(key()),
            "mute" => celestina_media::transport::mute_key(key()),
            "frame" => celestina_media::transport::frame_key(key()),
            _ => celestina_media::transport::streams_key(key()),
        })
    };
    let ask = |name, m: &TransportModel| transport_event(key(), &click(name), m, 900.0);
    assert_eq!(ask("play", &m), Some(TransportEvent::PlayPause));
    assert_eq!(ask("mute", &m), Some(TransportEvent::Mute));
    assert_eq!(ask("streams", &m), Some(TransportEvent::Streams));
    assert_eq!(ask("frame", &m), None);
    let film = TransportModel {
        frame_button: true,
        ..m
    };
    assert_eq!(ask("frame", &film), Some(TransportEvent::Frame));
    let shown = |m: &TransportModel| {
        find(
            &transport(key(), m, 900.0, &LABELS),
            celestina_media::transport::frame_key(key()),
        )
        .is_some()
    };
    assert!(!shown(&m) && shown(&film));
}

#[test]
fn hover_shows_the_bubble_and_follows_the_pointer() {
    let k = seek_key(key());
    assert_eq!(
        seek_hover(key(), &at(PointerPhase::Move, k, 30.0)),
        Some(Some(30.0))
    );
    assert_eq!(
        seek_hover(key(), &at(PointerPhase::Leave, k, 0.0)),
        Some(None)
    );
    assert_eq!(seek_hover(key(), &at(PointerPhase::Press, k, 0.0)), None);
    let rest = transport(key(), &model(), 900.0, &LABELS);
    let hot = transport(
        key(),
        &TransportModel {
            hover: Some(40.0),
            ..model()
        },
        900.0,
        &LABELS,
    );
    let mut a = Vec::new();
    let mut b = Vec::new();
    testing::texts(&rest, &mut a);
    testing::texts(&hot, &mut b);
    assert_eq!(b.len(), a.len() + 1, "{b:?}");
}
