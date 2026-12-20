//! The corner preview against its own events and its built view: the
//! height, the five seconds and their pause, the hand-off to Fluorita, the
//! drag and a newer capture, with no window and no worker.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use celestina_app::{controls::ThumbState, UiEvent};
use selenita_core::EntryKind;
use selenita_engine::{capture::Report, preview::Preview as Published};

use super::{
    card_key, close_key, height_for, view, Ask, Preview, DRAG_MIME, HIGHEST_HEIGHT, HOLD,
    LOWEST_HEIGHT,
};
use crate::{
    copy,
    testing::{find, surface_view, texts_of},
};

fn picture(path: &str, aspect: f64) -> Published {
    Published {
        path: PathBuf::from(path),
        kind: EntryKind::Screenshot,
        poster: None,
        aspect: Some(aspect),
        length: None,
    }
}

fn recording(path: &str, length: Duration) -> Published {
    Published {
        path: PathBuf::from(path),
        kind: EntryKind::Recording,
        poster: None,
        aspect: None,
        length: Some(length),
    }
}

/// A preview showing `published` from `t0`, reduced motion.
fn shown(published: Published, t0: Instant) -> Preview {
    let mut preview = Preview::default();
    preview.show(published, t0);
    preview.tick(t0, true);
    preview
}

fn closes(asks: &[Ask]) -> bool {
    asks.iter().any(|ask| matches!(ask, Ask::Close(_)))
}

fn at(t0: Instant, millis: u64) -> Instant {
    t0 + Duration::from_millis(millis)
}

#[test]
fn the_preview_height_follows_the_aspect_within_140_and_240() {
    // Width times the aspect, rounded.
    assert_eq!(height_for(Some(0.75)), 180);
    assert_eq!(height_for(Some(1.0)), 240);
    // Wide pictures keep the floor, tall ones the ceiling.
    assert_eq!(height_for(Some(0.1)), LOWEST_HEIGHT as u32);
    assert_eq!(height_for(Some(3.0)), HIGHEST_HEIGHT as u32);
    // Unknown (a recording without a poster) is the screen's usual shape.
    assert_eq!(height_for(None), LOWEST_HEIGHT as u32);
    assert_eq!(height_for(Some(f64::NAN)), LOWEST_HEIGHT as u32);

    // The layer opens as the spec says: bottom right, margin 24, 240 wide.
    let mut preview = Preview::default();
    let asks = preview.show(picture("/a/b.png", 0.75), Instant::now());
    let spec = asks.iter().find_map(|ask| match ask {
        Ask::Open(spec) => Some(spec),
        _ => None,
    });
    assert!(spec.is_some(), "no layer asked: {asks:?}");
    let spec = spec.cloned();
    assert_eq!(spec.as_ref().map(|s| s.size), Some((240, 180)));
    assert_eq!(spec.as_ref().map(|s| s.margins.right), Some(24));
    assert_eq!(spec.as_ref().map(|s| s.margins.bottom), Some(24));
    assert_eq!(spec.as_ref().map(|s| s.blur), Some(true));
    assert_eq!(preview.height(), Some(180));
}

#[test]
fn the_hold_pauses_under_the_pointer() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/a/b.png", 0.75), t0);

    // Three seconds in, a fifth of the line is gone and it is not yet time.
    assert!(!closes(&preview.tick(at(t0, 3_000), true)));
    let left = preview.hold_left();
    assert!(
        left.is_some_and(|left| (left - 0.4).abs() < 0.01),
        "{left:?}"
    );

    // The pointer on the card holds it: far past five seconds it stays.
    preview.event(&UiEvent::HoverChanged(card_key(), true), at(t0, 3_000));
    assert!(preview.hold_left().is_none(), "no line while held");
    assert!(!closes(&preview.tick(at(t0, 20_000), true)));
    assert!(preview.is_open());

    // So does the × under the pointer, when the pointer moves from the card.
    preview.event(&UiEvent::HoverChanged(close_key(), true), at(t0, 20_000));
    preview.event(&UiEvent::HoverChanged(card_key(), false), at(t0, 20_000));
    assert!(!closes(&preview.tick(at(t0, 30_000), true)));

    // It leaves: the five seconds start over, not where they stopped.
    preview.event(&UiEvent::HoverChanged(close_key(), false), at(t0, 30_000));
    assert!(!closes(&preview.tick(at(t0, 34_900), true)));
    assert!(preview.is_open());
    assert!(closes(
        &preview.tick(at(t0, 30_000 + HOLD.as_millis() as u64 + 100), true)
    ));
    assert!(!preview.is_open());
}

#[test]
fn the_hold_pauses_during_a_drag() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/a/b.png", 0.75), t0);
    preview.event(&UiEvent::DragStart(card_key()), at(t0, 100));
    assert!(!closes(&preview.tick(at(t0, 12_000), true)));
    preview.event(
        &UiEvent::DragEnded {
            key: card_key(),
            dropped: true,
        },
        at(t0, 12_000),
    );
    assert!(!closes(&preview.tick(at(t0, 16_000), true)));
    assert!(closes(&preview.tick(at(t0, 17_100), true)));
}

#[test]
fn a_click_edits_in_fluorita_and_closes() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/home/u/Captura 1.png", 0.75), t0);
    let asks = preview.event(&UiEvent::Click(card_key()), at(t0, 500));
    let key = asks.iter().find_map(|ask| match ask {
        Ask::Edit(key) => Some(key.clone()),
        _ => None,
    });
    assert_eq!(
        key.as_deref().map(celestina_core::pathkey::decode),
        Some(Ok(PathBuf::from("/home/u/Captura 1.png")))
    );
    // Until the worker answers it stays, even past five seconds.
    assert!(!closes(&preview.tick(at(t0, 9_000), true)));
    // A second click while the hand-off runs asks nothing more.
    assert!(preview
        .event(&UiEvent::Click(card_key()), at(t0, 9_000))
        .is_empty());

    // Fluorita took the file: the preview goes.
    preview.report(&Report::Edited, at(t0, 9_100));
    assert!(closes(&preview.tick(at(t0, 9_200), true)));
    assert!(!preview.is_open());
}

#[test]
fn the_frame_fades_in_by_the_tree_and_out_over_150_ms_unless_motion_is_reduced() {
    let t0 = Instant::now();
    let mut preview = Preview::default();
    preview.show(picture("/a/b.png", 0.75), t0);
    // In: the frame is whole from the start; the tree's swap does the fade.
    preview.tick(t0, false);
    assert!((preview.progress() - 1.0).abs() < f32::EPSILON);
    preview.tick(at(t0, 250), false);
    assert!((preview.progress() - 1.0).abs() < f32::EPSILON);

    // The ×: the exit runs 150 ms linearly, then the layer closes.
    preview.event(&UiEvent::Click(close_key()), at(t0, 300));
    assert!(!closes(&preview.tick(at(t0, 300), false)));
    assert!(!closes(&preview.tick(at(t0, 375), false)));
    assert!(
        (preview.progress() - 0.5).abs() < 0.02,
        "{}",
        preview.progress()
    );
    assert!(closes(&preview.tick(at(t0, 460), false)));

    // The five seconds' own exit runs its 150 ms too, not restarting.
    let mut timed = Preview::default();
    timed.show(picture("/a/b.png", 0.75), t0);
    timed.tick(at(t0, 5_100), false);
    assert!(!closes(&timed.tick(at(t0, 5_200), false)));
    assert!(closes(&timed.tick(at(t0, 5_300), false)));

    // Reduced: in place at once, gone on the next tick.
    let mut preview = Preview::default();
    preview.show(picture("/a/b.png", 0.75), t0);
    preview.tick(t0, true);
    assert!((preview.progress() - 1.0).abs() < f32::EPSILON);
    preview.event(&UiEvent::Click(close_key()), t0);
    assert!(closes(&preview.tick(t0, true)));
}

#[test]
fn a_drag_offers_the_files_uri() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/home/u/Captura 1.png", 0.75), t0);
    let asks = preview.event(&UiEvent::DragStart(card_key()), at(t0, 50));
    assert_eq!(
        asks,
        vec![Ask::Drag {
            key: card_key(),
            mime: DRAG_MIME,
            bytes: b"file:///home/u/Captura%201.png\r\n".to_vec(),
        }]
    );
    assert_eq!(DRAG_MIME, "text/uri-list");
    // A drag from anywhere else is not the file's.
    assert!(preview
        .event(&UiEvent::DragStart(close_key()), at(t0, 60))
        .is_empty());
}

#[test]
fn a_failed_hand_off_shows_the_error() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/home/u/a.png", 0.75), t0);
    let key = celestina_core::pathkey::encode(&PathBuf::from("/home/u/a.png"));
    preview.event(&UiEvent::Click(card_key()), at(t0, 100));

    // An answer about another file is not ours.
    let other = celestina_core::pathkey::encode(&PathBuf::from("/home/u/other.png"));
    preview.report(
        &Report::EditFailed {
            key: other,
            message: copy::PREVIEW.to_owned(),
        },
        at(t0, 200),
    );
    assert!(preview.error().is_none());

    preview.report(
        &Report::EditFailed {
            key,
            message: copy::EDIT_FAILED.to_owned(),
        },
        at(t0, 300),
    );
    assert_eq!(preview.error(), Some(copy::EDIT_FAILED));
    let texts = texts_of(&surface_view(|cx| {
        view::layer(&preview, cx).unwrap_or_else(|| celestina_ui::view::col(close_key()))
    }));
    assert!(
        texts.iter().any(|text| text == copy::EDIT_FAILED),
        "{texts:?}"
    );

    // The line stays: past five seconds the preview is still there.
    assert!(!closes(&preview.tick(at(t0, 60_000), true)));
    assert!(preview.is_open());
    // A second click tries again and clears the line.
    let again = preview.event(&UiEvent::Click(card_key()), at(t0, 60_100));
    assert!(again.iter().any(|ask| matches!(ask, Ask::Edit(_))));
    assert!(preview.error().is_none());
    // The × closes it.
    preview.report(
        &Report::EditFailed {
            key: celestina_core::pathkey::encode(&PathBuf::from("/home/u/a.png")),
            message: copy::EDIT_FAILED.to_owned(),
        },
        at(t0, 60_200),
    );
    preview.event(&UiEvent::Click(close_key()), at(t0, 60_300));
    assert!(closes(&preview.tick(at(t0, 60_400), true)));
}

#[test]
fn a_new_capture_replaces_the_preview() {
    let t0 = Instant::now();
    let mut preview = shown(picture("/a/one.png", 0.75), t0);
    preview.event(&UiEvent::Click(card_key()), at(t0, 100));
    preview.report(
        &Report::EditFailed {
            key: celestina_core::pathkey::encode(&PathBuf::from("/a/one.png")),
            message: copy::EDIT_FAILED.to_owned(),
        },
        at(t0, 150),
    );
    assert!(preview.error().is_some());
    preview.tick(at(t0, 4_000), true);

    // Same height: the layer stays, the content and the clock start over.
    let asks = preview.report(&Report::Preview(picture("/a/two.png", 0.75)), at(t0, 4_100));
    assert!(
        !asks
            .iter()
            .any(|ask| matches!(ask, Ask::Open(_) | Ask::Close(_))),
        "{asks:?}"
    );
    assert!(asks
        .iter()
        .any(|ask| matches!(ask, Ask::Load { path, .. } if path == &PathBuf::from("/a/two.png"))));
    assert_eq!(preview.path(), Some(PathBuf::from("/a/two.png").as_path()));
    assert!(preview.error().is_none());
    assert!(matches!(preview.picture(), ThumbState::Loading));
    preview.tick(at(t0, 4_100), true);
    assert_eq!(preview.hold_left(), Some(1.0));
    assert!(!closes(&preview.tick(at(t0, 8_900), true)));
    assert!(closes(&preview.tick(at(t0, 9_200), true)));

    // Another shape needs another layer: the old one closes, a new one opens.
    let mut preview = shown(picture("/a/one.png", 0.75), t0);
    let asks = preview.show(picture("/a/tall.png", 1.2), at(t0, 100));
    assert!(closes(&asks));
    assert!(asks
        .iter()
        .any(|ask| matches!(ask, Ask::Open(spec) if spec.size == (240, 240))));

    // A picture decoded for the old one is not the new one's.
    let stale = 1;
    preview.picture_loaded(stale, ThumbState::Failed);
    assert!(matches!(preview.picture(), ThumbState::Loading));
}

#[test]
fn a_recording_shows_its_length_and_a_poster_less_one_the_film_glyph() {
    let t0 = Instant::now();
    let preview = shown(recording("/v/a.mp4", Duration::from_secs(102)), t0);
    assert!(matches!(preview.picture(), ThumbState::Failed));
    let tree = surface_view(|cx| {
        view::layer(&preview, cx).unwrap_or_else(|| celestina_ui::view::col(close_key()))
    });
    assert_eq!(texts_of(&tree), vec!["1:42".to_owned()]);
    assert!(find(&tree, celestina_ui::Key::named("selenita-preview-glyph")).is_some());
    assert!(find(&tree, close_key()).is_some());

    // A picture has no pill.
    let picture = shown(picture("/a/b.png", 0.75), t0);
    let tree = surface_view(|cx| {
        view::layer(&picture, cx).unwrap_or_else(|| celestina_ui::view::col(close_key()))
    });
    assert!(texts_of(&tree).is_empty());
    assert!(find(&tree, celestina_ui::Key::named("selenita-preview-pill")).is_none());
}

#[test]
fn the_engines_preview_report_opens_the_layer_and_asks_for_the_picture() {
    use crate::app::{Effect, Message};
    let mut app = crate::testing::app();
    let effects = app.react(Message::Capture(Report::Preview(picture(
        "/a/shot.png",
        0.5,
    ))));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Preview(Ask::Open(spec)) if spec.size.0 == 240)));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::Preview(Ask::Load { .. }))));
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::ShowWindow)));
    assert!(app.preview().is_open());
}

#[test]
fn the_frame_fades_in_and_the_countdown_is_drawn_at_its_fractional_width() {
    use celestina_ui::{DrawShape, Key, ViewKind};
    let t0 = Instant::now();
    let mut preview = shown(picture("/a/b.png", 0.75), t0);
    preview.tick(at(t0, 1_234), true);
    let view = surface_view(|cx| {
        view::layer(&preview, cx).unwrap_or_else(|| celestina_ui::view::col(close_key()))
    });
    assert!(find(&view, card_key()).is_some());
    let frame = view.children.first();
    assert!(frame.is_some_and(|frame| frame.fades_in && !frame.at_once));
    let line = find(&view, Key::named("selenita-preview-line"));
    let width = line.and_then(|line| match &line.kind {
        ViewKind::Draw { parts, .. } => match parts.first().map(|part| &part.shape) {
            Some(DrawShape::Fill { rect, .. }) => Some(rect.w),
            _ => None,
        },
        _ => None,
    });
    // Reduced motion steps by the second: 1.2 s in leaves four fifths.
    let full = super::view::frame_size(180).0;
    assert!(
        width.is_some_and(|w| (w - full * 0.8).abs() < 0.01),
        "{width:?}"
    );
}

#[test]
fn the_frame_leaves_fading_and_blurring_at_once_with_its_clock() {
    let t0 = Instant::now();
    let mut preview = Preview::default();
    preview.show(picture("/a/b.png", 0.75), t0);
    preview.tick(at(t0, 300), false);
    let frame_of = |preview: &Preview| {
        let root = surface_view(|cx| {
            view::layer(preview, cx).unwrap_or_else(|| celestina_ui::view::col(close_key()))
        });
        root.children[0].clone()
    };
    let shown = frame_of(&preview);
    assert_eq!((shown.opacity, shown.blur_now), (1.0, None));
    assert!(!shown.opacity_now, "the entry is the tree's");
    preview.event(&UiEvent::Click(close_key()), at(t0, 400));
    preview.tick(at(t0, 475), false);
    let leaving = frame_of(&preview);
    assert!(leaving.opacity_now);
    assert!((leaving.opacity - 0.5).abs() < 0.02, "{}", leaving.opacity);
    let Some(blur) = leaving.blur_now else {
        unreachable!("a held blur");
    };
    assert!((blur - 4.0).abs() < 0.2, "{blur}");
}
