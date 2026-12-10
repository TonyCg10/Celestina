//! `follow_look` on a temporary configuration home and a temporary state home.
//! The environment is process-wide, so the tests take one lock while they
//! point `XDG_CONFIG_HOME` and `XDG_STATE_HOME` at their own directories; the
//! author's real configuration and palette are never touched.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use celestina_settings::look::{follow_look, Look};
use celestina_settings::palette::{self, Palette};
use celestina_settings::{save, Appearance};

static ENVIRONMENT: Mutex<()> = Mutex::new(());

const TONE: [u8; 3] = [0xc9, 0xba, 0xa6];
const OTHER: [u8; 3] = [0x10, 0x20, 0x30];

struct Home {
    root: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl Home {
    /// `with_state` creates the state directory before the test starts; without
    /// it the directory is missing when the follower starts.
    fn new(tag: &str, with_state: bool) -> Self {
        let lock = ENVIRONMENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = std::env::temp_dir().join(format!(
            "celestina-settings-look-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("config")).expect("a scratch config home");
        if with_state {
            std::fs::create_dir_all(root.join("state").join("celestina"))
                .expect("a scratch state home");
        }
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_STATE_HOME", root.join("state"));
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        Self { root, _lock: lock }
    }

    fn palette_file(&self) -> PathBuf {
        self.root
            .join("state")
            .join("celestina")
            .join("palette.toml")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn publish(tone: [u8; 3]) {
    let outputs: BTreeMap<String, [u8; 3]> = [("DP-1".to_owned(), tone)].into();
    palette::save(&Palette::with_default(outputs)).expect("palette saved");
}

fn channel() -> (impl Fn(Look) + Clone + Send + 'static, Receiver<Look>) {
    let (sender, received) = mpsc::channel();
    let deliver = move |value| {
        let _ = sender.send(value);
    };
    (deliver, received)
}

/// The next delivery that satisfies `wanted`, within a few seconds.
fn until(received: &Receiver<Look>, wanted: impl Fn(&Look) -> bool) -> Option<Look> {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        match received.recv_timeout(left) {
            Ok(look) if wanted(&look) => return Some(look),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

#[test]
fn with_no_palette_the_first_look_has_no_tone() {
    let _home = Home::new("none", true);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    let first = received
        .recv_timeout(Duration::from_secs(2))
        .expect("a first look");
    assert_eq!(first.tone, None);
    assert_eq!(first.appearance, Appearance::default());
}

#[test]
fn a_palette_write_delivers_the_new_tone() {
    let _home = Home::new("write", true);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.tone.is_none()).is_some());

    publish(TONE);
    let look = until(&received, |look| look.tone == Some(TONE)).expect("the tone arrives");
    assert!(look.appearance.wallpaper_tint);

    publish(OTHER);
    assert!(until(&received, |look| look.tone == Some(OTHER)).is_some());
}

#[test]
fn a_palette_directory_that_appears_later_is_still_followed() {
    let home = Home::new("later", false);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.tone.is_none()).is_some());

    publish(TONE);
    assert!(home.palette_file().is_file());
    assert!(until(&received, |look| look.tone == Some(TONE)).is_some());
}

#[test]
fn a_palette_present_at_the_start_is_in_the_first_look() {
    let _home = Home::new("present", true);
    publish(TONE);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert_eq!(
        received
            .recv_timeout(Duration::from_secs(2))
            .expect("a first look")
            .tone,
        Some(TONE)
    );
}

#[test]
fn turning_the_tint_off_delivers_no_tone_and_back_on_restores_it() {
    let _home = Home::new("switch", true);
    publish(TONE);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.tone == Some(TONE)).is_some());

    save(&Appearance {
        wallpaper_tint: false,
        ..Appearance::default()
    })
    .expect("saved");
    let off = until(&received, |look| look.tone.is_none()).expect("the tint goes off");
    assert!(!off.appearance.wallpaper_tint);

    save(&Appearance::default()).expect("saved");
    assert!(until(&received, |look| look.tone == Some(TONE)).is_some());
}

#[test]
fn removing_the_palette_delivers_no_tone() {
    let home = Home::new("remove", true);
    publish(TONE);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.tone == Some(TONE)).is_some());

    palette::save(&Palette::default()).expect("removed");
    assert!(!home.palette_file().exists());
    assert!(until(&received, |look| look.tone.is_none()).is_some());
}

#[test]
fn a_malformed_palette_delivers_no_tone() {
    let home = Home::new("garbage", true);
    publish(TONE);
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.tone == Some(TONE)).is_some());

    std::fs::write(home.palette_file(), "not a palette").expect("overwritten");
    assert!(until(&received, |look| look.tone.is_none()).is_some());
}
