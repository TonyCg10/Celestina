//! Glue for the tray icon and the hidden window: the tray's events, the watch
//! on live games, the title button, and what `Visibility` asks of the window.

use std::{
    collections::BTreeMap,
    collections::BTreeSet,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use celestina_app::{
    controls::{tool_button, Label},
    AppCx, ViewCx,
};
use celestina_ui::{Key, View};
use pirita_core::{
    activity::{ActivitySource, Failure},
    ProgramId,
};
use pirita_io::{
    preferences::{self, Preferences},
    tray::{
        self,
        visibility::{Move, Visibility},
        Tray, TrayEvent, TrayMenu,
    },
    watch::output,
};

use super::{state::Live, Message, Pirita};
use crate::{console, copy};

/// How often the running games are looked at while the window is open or
/// hidden: a game can start or end without a word to it.
const LIVE_PERIOD: Duration = Duration::from_secs(1);

type Seen = Arc<Mutex<BTreeMap<ProgramId, Live>>>;

#[derive(Default)]
pub(super) struct TrayState {
    pub(super) visibility: Visibility,
    handle: Option<Tray>,
    /// The menu last sent.
    shown: Option<TrayMenu>,
    /// The live games the window knows, for the watch to compare with.
    seen: Seen,
}

pub fn hide_key() -> Key {
    Key::named("pirita-hide")
}

impl Pirita {
    /// The title band's button; off without a tray to hide into.
    pub(super) fn hide_button(&self, cx: &ViewCx<'_>) -> View {
        tool_button(
            hide_key(),
            "system-tray",
            Label::new(copy::HIDE_TO_BAR),
            true,
            self.tray.visibility.has_host(),
            cx,
        )
    }

    /// Publishes the tray and starts watching the games. Only the running
    /// loop calls it: it talks to the session bus.
    pub(super) fn start_tray(&mut self) {
        if let Some(delivery) = self.posts.delivery() {
            // The tray calls from two threads.
            let delivery = Mutex::new(delivery);
            let published = tray::publish(move |event| {
                let delivery = delivery.lock().unwrap_or_else(PoisonError::into_inner);
                // A loop that is gone has no window to tell.
                let _ = delivery(Message::Tray(event));
            });
            match published {
                Ok(handle) => self.tray.handle = Some(handle),
                Err(error) => eprintln!("pirita: cannot start the tray: {error}"),
            }
        }
        if let Some(dirs) = &self.dirs {
            let file = preferences::path(&dirs.data());
            self.spawn("pirita-preferences", move |post| {
                post(Message::Preferences(preferences::load(&file)));
            });
        }
        let source = Arc::clone(&self.source);
        let seen = Arc::clone(&self.tray.seen);
        self.spawn("pirita-live", move |post| {
            let mut failed = BTreeMap::new();
            loop {
                thread::sleep(LIVE_PERIOD);
                let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
                if unseen(source.as_ref(), &seen, &mut failed)
                    && !post(Message::Activity(source.read()))
                {
                    return;
                }
            }
        });
    }

    pub(super) fn preferences_read(&mut self, preferences: Preferences) {
        self.tray
            .visibility
            .set_hide_on_launch(preferences.hide_on_launch);
    }

    /// The activity changed: a game that opens hides the window, the last one
    /// to end brings it back.
    pub(super) fn games_changed(&mut self, cx: &mut AppCx<'_>) {
        let live = self.activity.live();
        self.tray
            .seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone_from(live);
        // A game still opening shows that here, and can be cancelled: only
        // its window on screen hides this one, and nothing moves meanwhile.
        let Some(shown) = shown_games(live) else {
            return;
        };
        // An installer runs as a game does; its dialog stays in front.
        let may_hide = self.add.is_none();
        let asked = self.tray.visibility.games(shown, may_hide);
        let hides_console = asked == Move::Hide && self.in_console();
        self.apply_move(asked, cx);
        if hides_console {
            self.tray.visibility.hid_console();
        } else if asked == Move::Show {
            self.restore_console(cx);
        }
    }

    fn restore_console(&mut self, cx: &mut AppCx<'_>) {
        if self.tray.visibility.take_console() {
            self.show_console(cx);
        }
    }

    /// Takes the focus for something the person just asked to see; only
    /// niri's own request does, on a worker that waits for the window.
    pub(super) fn summon(&self, cx: &mut AppCx<'_>) {
        cx.activate();
        self.spawn("pirita-focus", |_| output::focus_own());
    }

    pub(super) fn apply_move(&mut self, asked: Move, cx: &mut AppCx<'_>) {
        match asked {
            Move::Stay => {}
            Move::Hide => {
                if self.in_console() {
                    self.close_console(cx);
                }
                cx.hide_window();
            }
            Move::Show => self.open_window(cx),
        }
    }

    /// Creates the window again; what needs it waits for [`Message::Shown`].
    fn open_window(&mut self, cx: &mut AppCx<'_>) {
        cx.show_window();
        self.post_shown(false);
    }

    /// The host creates the window after the handler that asked returns, and
    /// a message posted from that handler arrives before it does: the second
    /// hop finds the window.
    fn post_shown(&self, ready: bool) {
        if let Some(delivery) = self.posts.delivery() {
            let _ = delivery(Message::Shown(ready));
        }
    }

    pub(super) fn window_shown(&mut self, ready: bool, cx: &mut AppCx<'_>) {
        if !ready {
            self.post_shown(true);
            return;
        }
        if self.tray.visibility.hidden() {
            return;
        }
        if self.in_console() {
            cx.set_fullscreen(true);
            cx.focus(console::root_key());
        }
        cx.activate();
        cx.redraw();
    }

    /// The person opened Pirita: by the icon or by a second launch.
    pub(super) fn raise(&mut self, cx: &mut AppCx<'_>) {
        if self.tray.visibility.show() == Move::Show {
            self.open_window(cx);
            self.restore_console(cx);
        }
        self.summon(cx);
    }

    pub(super) fn hide_by_person(&mut self, cx: &mut AppCx<'_>) {
        let asked = self.tray.visibility.hide();
        self.apply_move(asked, cx);
    }

    pub(super) fn tray_event(&mut self, event: TrayEvent, cx: &mut AppCx<'_>) {
        match event {
            TrayEvent::Host(host) => {
                let asked = self.tray.visibility.set_host(host);
                self.apply_move(asked, cx);
            }
            TrayEvent::Toggle if self.tray.visibility.hidden() => self.raise(cx),
            TrayEvent::Toggle | TrayEvent::Hide => self.hide_by_person(cx),
            TrayEvent::Open => self.raise(cx),
            TrayEvent::HideOnLaunch(on) => {
                self.tray.visibility.set_hide_on_launch(on);
                if let Some(dirs) = &self.dirs {
                    let file = preferences::path(&dirs.data());
                    self.spawn("pirita-preferences", move |post| {
                        let preferences = Preferences { hide_on_launch: on };
                        let saved = preferences::save(&file, preferences);
                        post(Message::Saved(saved.map_err(|error| error.to_string())));
                    });
                }
            }
            TrayEvent::Quit => cx.quit(),
        }
    }

    /// The icon as it should be now, `None` for no icon.
    pub fn tray_menu(&self) -> Option<TrayMenu> {
        let visibility = &self.tray.visibility;
        if !visibility.needs_icon() {
            return None;
        }
        let games = self
            .activity
            .live()
            .iter()
            .map(|(id, live)| {
                let name = self
                    .library
                    .program(id)
                    .map_or(id.0.as_str(), |found| found.program.name.as_str());
                copy::tray_game(name, *live == Live::Paused)
            })
            .collect();
        Some(TrayMenu {
            title: copy::APP_NAME.to_owned(),
            icon: super::APP_ID.to_owned(),
            games,
            open: copy::TRAY_OPEN.to_owned(),
            hide: copy::TRAY_HIDE.to_owned(),
            window_shown: !visibility.hidden(),
            hide_on_launch: copy::TRAY_HIDE_ON_LAUNCH.to_owned(),
            hide_on_launch_on: visibility.hide_on_launch(),
            quit: copy::TRAY_QUIT.to_owned(),
        })
    }

    /// Sends the icon what changed, after whatever the window handled.
    pub(super) fn sync_tray(&mut self) {
        if self.tray.handle.is_none() {
            return;
        }
        let menu = self.tray_menu();
        if menu != self.tray.shown {
            self.tray.shown.clone_from(&menu);
            if let Some(handle) = &self.tray.handle {
                handle.set(menu);
            }
        }
    }
}

/// Whether the window has something to read: the games are not those it
/// `seen`, or a failure appeared or went. An after script's is written once
/// its game is no longer live.
pub(super) fn unseen(
    source: &dyn ActivitySource,
    seen: &BTreeMap<ProgramId, Live>,
    failed: &mut BTreeMap<ProgramId, Failure>,
) -> bool {
    let failures = source.failures();
    let news = *failed != failures;
    *failed = failures;
    news || source.live() != *seen
}

/// The games the window's visibility goes by: those past their start. `None`
/// while all there is are games still opening.
pub(super) fn shown_games(live: &BTreeMap<ProgramId, Live>) -> Option<BTreeSet<ProgramId>> {
    let shown: BTreeSet<ProgramId> = live
        .iter()
        .filter(|(_, state)| **state != Live::Starting)
        .map(|(id, _)| id.clone())
        .collect();
    (!shown.is_empty() || live.is_empty()).then_some(shown)
}
