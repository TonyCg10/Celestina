//! The suite's look: the appearance choices and the liquid glass material, followed together.
//!
//! [`follow_look`] watches `appearance.toml` (root keys and `[material]`) through the one
//! debouncer path of [`crate::follow`] and delivers a fresh [`Look`] when either changes.

use std::path::Path;

use crate::appearance::{load_from, located};
use crate::material::{self, Material};
use crate::watch::{follow_with, watch_files};
use crate::{Appearance, Follower, SettingsError};

/// What an application paints with.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub appearance: Appearance,
    pub material: Material,
}

fn read(file: &Path) -> Look {
    Look {
        appearance: load_from(file),
        material: material::load_from(file),
    }
}

/// Follows the appearance file for a window, on a thread of its own.
///
/// As [`crate::follow`]: the watch starts first, then the current [`Look`] is delivered, then
/// `deliver` runs on the watcher's thread whenever the look changes. The directory is created
/// if it is missing; a watch that cannot start is logged and the first delivery still happens.
pub fn follow_look(deliver: impl Fn(Look) + Clone + Send + 'static) -> Follower {
    let file = located();
    follow_with(
        "look",
        "the look (the appearance file)",
        deliver,
        {
            let file = file.clone();
            move |on_change| match file {
                Some(file) => {
                    let again = file.clone();
                    watch_files(&[file], move || read(&again), on_change)
                }
                None => Err(SettingsError::NoConfigHome),
            }
        },
        move || match file {
            Some(file) => read(&file),
            None => Look {
                appearance: Appearance::default(),
                material: Material::default(),
            },
        },
    )
}
