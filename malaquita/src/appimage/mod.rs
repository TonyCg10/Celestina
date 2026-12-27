//! `AppImage` programs in the window: where Calisto is read from, the install sheet and the job
//! that follows one. Calisto does the file work; nothing here opens an image.

pub mod ficha;
pub mod run;
pub mod sheet;
#[cfg(test)]
mod tests;

use std::{
    sync::{Arc, Mutex, PoisonError, Weak},
    time::Duration,
};

use calisto_client::appimages::AppimageItem;
use calisto_client::{
    Area, AreaState, CalistoConfig, Client, FakeSource, Link, Source, NEEDS_NEWER,
};
use celestina_app::{mode::Mode, Sender};
use malaquita_core::appimage::is_installed;

use crate::{app::Message, copy::updates as copy};

/// The areas the window reads.
const AREAS: [Area; 3] = [Area::Appimages, Area::Overview, Area::Profiles];

/// The programs Calisto has installed, without first installs that run or failed.
pub fn installed(calisto: &dyn Source) -> Vec<AppimageItem> {
    let mut apps = calisto.appimages();
    apps.retain(is_installed);
    apps
}

/// Whether what Calisto says about `AppImage` can be trusted now: connected and the area read.
pub fn ready(calisto: &dyn Source) -> bool {
    matches!(calisto.link(), Link::Ready | Link::ReadOnly)
        && calisto.area(Area::Appimages).state == AreaState::Ready
}

/// Why Calisto cannot say what is installed, when it cannot.
pub fn unavailable(calisto: &dyn Source) -> Option<&'static str> {
    let area = calisto.area(Area::Appimages);
    match calisto.link() {
        Link::Absent | Link::Stopped => Some(copy::CALISTO_DOWN),
        Link::Disabled => Some(copy::CALISTO_OFF),
        Link::Incompatible => Some(copy::CALISTO_OLD),
        _ if !area.items.is_empty() => None,
        _ => area.reason.map(|reason| {
            if reason == NEEDS_NEWER {
                copy::CALISTO_OLD
            } else {
                copy::CALISTO_DOWN
            }
        }),
    }
}

/// The path the preview's fake answers `appimage_inspect` for.
const SCRIPTED_PATH: &str = "/home/user/Descargas/Obsidian-1.17.0.AppImage";

/// The way from Calisto's client into the loop, which only exists once it runs.
#[derive(Clone, Default)]
pub struct Wake {
    sender: Arc<Mutex<Option<Sender<Message>>>>,
}

impl Wake {
    pub fn connect(&self, sender: Sender<Message>) {
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    }

    fn fire(&self) {
        if let Some(sender) = self
            .sender
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            // A loop that is gone has nobody to wake.
            let _ = sender.send(Message::CalistoChanged);
        }
    }
}

/// Calisto for `mode`: its socket, or a scripted one.
pub fn calisto_of(mode: Mode, wake: &Wake) -> Arc<dyn Source> {
    match mode {
        Mode::Real => {
            let wake = wake.clone();
            Arc::new(Client::spawn(
                CalistoConfig::from_env(),
                &AREAS,
                move || wake.fire(),
            ))
        }
        Mode::Fake => scripted(wake),
    }
}

fn scripted(wake: &Wake) -> Arc<FakeSource> {
    let fake = Arc::new(FakeSource::preview());
    fake.set_footprint(Some(crate::fake::scripted_footprint()));
    if let Ok(inspected) = serde_json::from_str(SCRIPTED_INSPECTED) {
        fake.set_inspected(SCRIPTED_PATH, Ok(inspected));
    }
    // The fake's jobs only move when told to.
    let weak: Weak<FakeSource> = Arc::downgrade(&fake);
    let wake = wake.clone();
    let spawned = std::thread::Builder::new()
        .name("malaquita-fake".to_owned())
        .spawn(move || {
            while let Some(fake) = weak.upgrade() {
                std::thread::sleep(Duration::from_millis(600));
                fake.advance_job();
                wake.fire();
            }
        });
    if let Err(error) = spawned {
        eprintln!("malaquita: no thread for the scripted jobs: {error}");
    }
    fake
}

const SCRIPTED_INSPECTED: &str = r#"{"name":"obsidian","display":"Obsidian","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","version":"1.17.0","file_bytes":134831776,"tree_bytes_estimate":313205982,"signature":{"state":"unsigned","fingerprint":null,"uid":null,"pin":"none"},"update":{"kind":"none","line":null,"where":null},"electron":true,"x11":null,"proposals":[{"key":"network","why":"Electron"},{"key":"dri","why":"Electron"}],"exists":{"version":"1.16.2","relation":"newer"}}"#;
