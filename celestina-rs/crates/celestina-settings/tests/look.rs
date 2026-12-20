//! `follow_look` on a temporary configuration home: the appearance and the material arrive
//! together. The environment is process-wide, so the tests take one lock.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use celestina_settings::look::{follow_look, Look};
use celestina_settings::{load_material, save, save_material, Appearance, Material};

static ENVIRONMENT: Mutex<()> = Mutex::new(());

struct Home {
    root: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl Home {
    fn new(tag: &str) -> Self {
        let lock = ENVIRONMENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = std::env::temp_dir().join(format!(
            "celestina-settings-look-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("config")).expect("a scratch config home");
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        Self { root, _lock: lock }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn channel() -> (impl Fn(Look) + Clone + Send + 'static, Receiver<Look>) {
    let (sender, received) = mpsc::channel();
    let deliver = move |value| {
        let _ = sender.send(value);
    };
    (deliver, received)
}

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
fn the_first_look_is_the_defaults_without_a_file() {
    let _home = Home::new("none");
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    let first = received
        .recv_timeout(Duration::from_secs(2))
        .expect("a first look");
    assert_eq!(first.appearance, Appearance::default());
    assert_eq!(first.material, Material::default());
}

#[test]
fn a_material_save_is_delivered_and_the_root_keys_are_untouched() {
    let _home = Home::new("material");
    save(&Appearance::default()).expect("saved");
    let (deliver, received) = channel();
    let _follower = follow_look(deliver);
    assert!(until(&received, |look| look.material == Material::default()).is_some());

    let mut changed = Material::default();
    changed.glass.brightness = 0.6;
    save_material(&changed).expect("saved");
    let look = until(&received, |look| look.material == changed).expect("the change arrives");
    assert_eq!(look.appearance, Appearance::default());
    assert_eq!(load_material(), changed);

    save(&Appearance {
        reduced_motion: true,
        ..Appearance::default()
    })
    .expect("saved");
    let look = until(&received, |look| look.appearance.reduced_motion).expect("arrives");
    assert_eq!(look.material, changed);
}
