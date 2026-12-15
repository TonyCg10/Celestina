//! The loader's tests: the bound on decodes, the unreadable state, the stale
//! result and the workers' end. They decode with a stand-in (the real
//! decoder only for the unreadable file) and upload with a stand-in too,
//! since an `ImageCx` needs a window's painter.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_paint::PixmapId;

use super::{Decoded, Loader};
use crate::controls::{ImageHandle, ThumbState};

/// A stand-in upload: the handle's id is the picture's first byte.
fn upload(rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
    Some(ImageHandle {
        id: PixmapId(u32::from(*rgba.first()?)),
        size,
    })
}

fn picture(tag: u8) -> Option<Decoded> {
    Some(Decoded {
        rgba: vec![tag; 4],
        size: (1, 1),
    })
}

/// Polls until `count` answers came or two seconds went by.
fn collect(loader: &mut Loader, count: usize) -> Vec<(u64, ThumbState)> {
    let until = Instant::now() + Duration::from_secs(2);
    let mut all = Vec::new();
    while all.len() < count && Instant::now() < until {
        all.extend(loader.poll_with(upload));
        thread::sleep(Duration::from_millis(2));
    }
    all
}

#[test]
fn the_loader_runs_at_most_four_decodes() {
    let running = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (r, p) = (Arc::clone(&running), Arc::clone(&peak));
    let mut loader = Loader::with_decode(4, move |_: &Path, _| {
        let now = r.fetch_add(1, Ordering::SeqCst) + 1;
        p.fetch_max(now, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(30));
        r.fetch_sub(1, Ordering::SeqCst);
        picture(1)
    });
    for key in 0..16 {
        loader.request(key, PathBuf::from("a.png"), (8, 8));
    }
    let answers = collect(&mut loader, 16);
    assert_eq!(answers.len(), 16);
    let peak = peak.load(Ordering::SeqCst);
    assert!((2..=4).contains(&peak), "{peak}");
    assert_eq!(loader.decoders(), 4);
    assert_eq!(loader.pending(), 0);
}

#[test]
fn an_unreadable_file_gives_the_unreadable_state() {
    let folder = std::env::temp_dir().join(format!("celestina-pictures-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("a scratch folder");
    let garbage = folder.join("garbage.png");
    fs::write(&garbage, b"not a picture").expect("a scratch file");
    let mut loader = Loader::new(2);
    loader.request(1, garbage, (16, 9));
    loader.request(2, folder.join("missing.png"), (16, 9));
    let mut answers = collect(&mut loader, 2);
    answers.sort_by_key(|(key, _)| *key);
    drop(loader);
    let _ = fs::remove_dir_all(&folder);
    assert_eq!(
        answers,
        vec![(1, ThumbState::Failed), (2, ThumbState::Failed)]
    );
}

#[test]
fn a_new_request_for_a_key_drops_the_old_result() {
    let mut loader = Loader::with_decode(2, |path: &Path, _| {
        if path.ends_with("old.png") {
            thread::sleep(Duration::from_millis(120));
            picture(1)
        } else {
            picture(2)
        }
    });
    loader.request(7, PathBuf::from("old.png"), (8, 8));
    // The old decode is under way when the key is asked for again.
    thread::sleep(Duration::from_millis(30));
    loader.request(7, PathBuf::from("new.png"), (8, 8));
    let answers = collect(&mut loader, 1);
    let ThumbState::Ready(handle) = answers[0].1 else {
        panic!("not ready: {answers:?}");
    };
    assert_eq!((answers[0].0, handle.id), (7, PixmapId(2)));
    // The old one ends later and never comes out.
    thread::sleep(Duration::from_millis(200));
    assert!(loader.poll_with(upload).is_empty());
}

#[test]
fn a_cancelled_key_gives_nothing() {
    let mut loader = Loader::with_decode(1, |_: &Path, _| {
        thread::sleep(Duration::from_millis(20));
        picture(1)
    });
    loader.request(1, PathBuf::from("a.png"), (8, 8));
    loader.request(2, PathBuf::from("b.png"), (8, 8));
    loader.cancel_all();
    assert_eq!(loader.pending(), 0);
    thread::sleep(Duration::from_millis(100));
    assert!(loader.poll_with(upload).is_empty());
}

#[test]
fn dropping_the_loader_ends_its_workers() {
    let sentinel = Arc::new(());
    let held = Arc::clone(&sentinel);
    let mut loader = Loader::with_decode(3, move |_: &Path, _| {
        let _ = &held;
        thread::sleep(Duration::from_millis(10));
        picture(1)
    });
    for key in 0..6 {
        loader.request(key, PathBuf::from("a.png"), (8, 8));
    }
    assert!(Arc::strong_count(&sentinel) > 1);
    drop(loader);
    // The decoder lives in the workers' shared state: once it is dropped, no
    // worker thread holds it any more.
    assert_eq!(Arc::strong_count(&sentinel), 1);
}
