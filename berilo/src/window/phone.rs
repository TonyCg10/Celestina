//! Send to phone in the window: watching which phones are connected, and the workers that hand an
//! address or a cached image to Magnetita. The rules are `berilo-phone`'s.

use std::{path::PathBuf, time::Instant};

use berilo_core::download::Class;
use berilo_engine::ViewId;
use berilo_phone::{Device, Landed, KEEP, UNANSWERED};
use celestina_app::{AppCx, Sender, WindowId};
use magnetita_client::{devices, lifecycle::Guard};

use super::{Browser, Host, Message};
use crate::{copy, downloads};

fn cache_dir() -> Option<PathBuf> {
    let (xdg, home) = (std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"));
    berilo_phone::cache_dir(xdg.as_deref(), home.as_deref())
}

/// A new file in the cache for an image suggested as `name`. Blocking: workers
/// only.
pub(super) fn reserve(name: &str) -> Option<PathBuf> {
    let dir = cache_dir()?;
    berilo_phone::prepare(&dir).ok()?;
    downloads::reserve(&dir, name).ok()
}

/// Keeps the window told which phones are connected, for as long as the
/// process lives; also removes what an earlier run left in the cache.
pub fn watch_phones(sender: Sender<Message>) {
    let work = move || {
        if let Some(dir) = cache_dir() {
            berilo_phone::sweep(&dir, std::time::SystemTime::now());
        }
        let read = move || {
            // No Magnetita on the bus means no phones, not an error.
            let phones = devices::list_devices()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| d.connected && d.paired)
                .map(|d| Device::new(d.id, &d.name))
                .collect();
            let _ = sender.send(Message::Phones(phones));
        };
        read();
        // Never joined: a Magnetita that does not answer must not hold the exit.
        if let Err(error) = devices::watch_changes(Guard::default(), read) {
            eprintln!("berilo: the phones are not watched: {error}");
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("berilo-phones".to_owned())
        .spawn(work)
    {
        eprintln!("berilo: the phones are not watched: {error}");
    }
}

impl<E: Host> Browser<E> {
    fn phone_notice(&mut self, sent: bool, text: String) {
        let icon = if sent { "check" } else { "circle-alert" };
        self.ui.post(icon, text, None);
    }

    pub(super) fn phone_failed(&mut self, to: &Device) {
        self.phone_notice(false, copy::phone_failed(&to.name));
    }

    /// Runs a call to Magnetita on a worker; its answer is a notice here.
    fn phone_call(
        &self,
        to: Device,
        done: fn(&str) -> String,
        call: impl FnOnce(&str) -> Result<(), String> + Send + 'static,
    ) {
        let Some(sender) = &self.sender else { return };
        let window = self.window;
        let _ = celestina_app::worker::spawn_worker(
            "berilo-phone",
            sender,
            move || match call(&to.id) {
                Ok(()) => (window, true, done(&to.name)),
                Err(error) => {
                    eprintln!("berilo: send to phone: {error}");
                    (window, false, copy::phone_failed(&to.name))
                }
            },
            |(window, sent, text)| Message::PhoneSaid(window, sent, text),
        );
    }

    /// The menu's row for an address.
    pub(super) fn send_address(&mut self, url: String, to: Option<Device>) {
        let Some(to) = to else {
            return self.phone_notice(false, copy::PHONE_NONE.to_owned());
        };
        if berilo_phone::address(&url).is_none() {
            return;
        }
        self.phone_call(to, copy::phone_address_copied, move |id| {
            let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
            devices::send_text(&bus, id, &url)
        });
    }

    /// The menu's row for an image: its download starts, into the cache.
    pub(super) fn send_image(&mut self, view: ViewId, url: &str, to: Option<Device>) {
        let Some(to) = to else {
            return self.phone_notice(false, copy::PHONE_NONE.to_owned());
        };
        if berilo_phone::address(url).is_none() {
            return;
        }
        self.guard.phone.ask(view.0, url, to, Instant::now());
        self.engine.save(view, url);
        self.wake_after(UNANSWERED);
    }

    /// An image is whole in the cache: classed like any download, then sent.
    pub(super) fn phone_image(&mut self, image: Landed) {
        let Landed { to, path, mime } = image;
        self.phone_call(to, copy::phone_image_sent, move |id| {
            let finished = downloads::finish(&path, &mime).map_err(|e| e.to_string())?;
            if finished.class == Class::Executable {
                return Err("the answer is a program, not an image".to_owned());
            }
            let bus = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
            devices::send_file(&bus, id, &path)
        });
        self.wake_after(KEEP);
    }

    /// Time passed: downloads nobody answered, and files whose hour is over.
    pub(super) fn phone_tick(&mut self, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        for to in self.guard.phone.give_up(now) {
            self.phone_failed(&to);
        }
        for path in self.guard.phone.expire(now) {
            self.write_file(move || std::fs::remove_file(path));
        }
        self.flush_notice(cx);
    }

    /// A worker's answer, shown in the window that asked when it is still there.
    pub(super) fn phone_said(
        &mut self,
        window: Option<WindowId>,
        sent: bool,
        text: String,
        cx: &mut AppCx<'_>,
    ) {
        let back = self.live_window();
        self.enter(window);
        self.phone_notice(sent, text);
        self.flush_notice(cx);
        self.enter(back);
    }
}
