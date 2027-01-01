//! The window's side of the vault menu: the model's jobs and timers, what the
//! menu shows, the fields typed back into it, and every way it closes.

use std::time::{Duration, Instant};

use berilo_vault_io::menu::CloseAnswer;
use celestina_app::{AppCx, Key, Sender, TickCx};
use celestina_ui::UiEvent;

use super::{Browser, Host, Message};
use crate::ui::{
    safety::Panel,
    vault::{MenuClick, VaultClick},
};

impl<E: Host> Browser<E> {
    /// Whether any window's page shares the screen.
    pub(super) fn screen_is_shared(&self) -> bool {
        std::iter::once(&self.guard)
            .chain(self.shelved.iter().map(|s| &s.guard))
            .any(|guard| !guard.sharing().is_empty())
    }

    /// Makes the window of the menu, or of the list under a field, the one
    /// handled.
    pub(super) fn enter_vault_window(&mut self) {
        let list = self.vault.focus.as_ref().map(|list| list.view());
        let view = self.vault.panel_view().or(list);
        if let Some(window) = view.and_then(|v| self.owner_of(v)) {
            self.enter(window);
        }
    }

    /// The vault's clipboard, and in every window its key, menu, dimming and
    /// settings rows, as the model has them now. The menu may be in another
    /// window than the one handled, and a share or a lock may start in any.
    pub(super) fn flush_vault(&mut self, cx: &mut AppCx<'_>) {
        if let Some(secret) = self.vault_copy.take() {
            let bytes = secret.as_bytes().to_vec();
            cx.copy_typed(vec![
                ("text/plain;charset=utf-8".to_owned(), bytes.clone()),
                ("text/plain".to_owned(), bytes),
                (
                    crate::vault::control::SECRET_HINT.to_owned(),
                    b"secret".to_vec(),
                ),
            ]);
        }
        if std::mem::take(&mut self.vault_clear)
            && cx
                .clipboard_types()
                .iter()
                .any(|t| t == crate::vault::control::SECRET_HINT)
        {
            cx.copy_typed(vec![("text/plain".to_owned(), Vec::new())]);
        }
        self.vault.set_sharing(self.screen_is_shared());
        self.settle_focus_list();
        self.settle_menu_field();
        self.settle_offers();
        let never = self.vault.never().len();
        let settings = self.vault_settings();
        let back = self.live_window();
        for window in self.windows() {
            if !self.enter(window) {
                continue;
            }
            let mut changed = self.ui.set_vault_settings(Some(settings.clone()));
            if !self.vault.is_open() && self.ui.panel() == Some(Panel::Vault) {
                self.ui.close_panel();
                changed = true;
            }
            changed |= self.draw_vault();
            changed |= self.flush_focus_list();
            changed |= self.flush_offer();
            changed |= self.ui.set_vault_never(never);
            if changed {
                self.redraw_here(cx);
            }
            // `cx` holds one window's fields; the others' are filled by
            // their next tick.
            if cx.window() == window {
                self.ui.web.vault.fill_fields(cx);
            }
            self.count_second();
        }
        self.enter(back);
        self.arm_vault_idle();
    }

    /// One wake waits for the agent's own lock; as calls put that off, the
    /// wake finds it not due yet and the next one is armed.
    fn arm_vault_idle(&mut self) {
        let Some(at) = self.vault.idle_deadline() else {
            return;
        };
        if self.vault_idle.is_none_or(|armed| at < armed) {
            self.vault_idle = Some(at);
            self.wake_after(at.saturating_duration_since(Instant::now()));
        }
    }

    /// Gives the interface what the model shows; `true` when it changed.
    fn draw_vault(&mut self) -> bool {
        let here = self.vault.panel_view().is_some_and(|v| self.tabs.owns(v));
        let shown = here
            .then(|| self.vault.menu_shown(Instant::now()))
            .flatten();
        self.ui.set_vault(shown, self.vault.dim())
    }

    /// While a code is on show the menu or the list is drawn again every second.
    fn count_second(&mut self) {
        if self.vault_counting || !(self.ui.vault_counts() || self.focus_list_counts()) {
            return;
        }
        let Some(sender) = &self.sender else { return };
        self.vault_counting = celestina_app::worker::spawn_worker(
            "berilo-vault-second",
            sender,
            || std::thread::sleep(Duration::from_secs(1)),
            |()| Message::VaultSecond,
        )
        .is_ok();
    }

    pub(super) fn vault_click(&mut self, click: VaultClick, cx: &mut AppCx<'_>) {
        match click {
            VaultClick::Toggle => self.toggle_vault(),
            VaultClick::Close => self.close_vault_panel(),
            VaultClick::Menu(click) => self.vault_menu_click(click),
            // The interface opens its drop-downs itself.
            VaultClick::Choose(_) => {}
        }
        self.flush_vault(cx);
    }

    fn vault_menu_click(&mut self, click: MenuClick) {
        let guard = &self.guard;
        let field = self.menu_field.as_ref();
        let target = |view| Self::answer_target(guard, field, view);
        let outs = self.vault.menu_click(click, target, Instant::now());
        self.vault_outs(outs);
    }

    fn toggle_vault(&mut self) {
        let Some(view) = self.active_view() else {
            return;
        };
        if self.ui.panel() == Some(Panel::Vault) && self.vault.panel_view() == Some(view) {
            self.close_vault_panel();
            return;
        }
        self.vault.set_sharing(self.screen_is_shared());
        // A new menu over the same page is not the one the list opened.
        self.settle_menu_field();
        let target = self.guard.fill_target(view, false);
        let outs = self.vault.toggle(Some((view, target)));
        self.vault_outs(outs);
        if self.vault.is_open() {
            self.ui.open_vault();
        }
    }

    /// Asks the menu to close: a changed form stays and asks first.
    pub(super) fn close_vault_panel(&mut self) {
        match self.vault.close() {
            CloseAnswer::Closed => {
                if self.ui.panel() == Some(Panel::Vault) {
                    self.ui.close_panel();
                }
            }
            CloseAnswer::AskSave => self.ui.open_vault(),
        }
        self.draw_vault();
    }

    /// The menu goes whatever its form holds: its view is gone.
    pub(super) fn drop_vault_panel(&mut self) {
        if self.ui.panel() == Some(Panel::Vault) {
            self.ui.close_panel();
        }
        self.vault.drop_menu();
        self.draw_vault();
    }

    /// Another panel or another tab came in front of the menu: it closes,
    /// unless its form asks first.
    pub(super) fn sync_vault_panel(&mut self) {
        let Some(view) = self.vault.panel_view() else {
            self.vault_front = None;
            return;
        };
        if !self.tabs.owns(view) {
            if self.owner_of(view).is_none() {
                self.drop_vault_panel();
            }
            return;
        }
        if self.tabs.tab_of(view).is_none() {
            self.drop_vault_panel();
            return;
        }
        // Only a change of tab closes: "Cancelar" over another one keeps
        // the form.
        let front = self.active_view();
        let moved = front != Some(view) && front != self.vault_front;
        self.vault_front = front;
        if self.ui.panel() != Some(Panel::Vault) || moved {
            self.close_vault_panel();
        }
    }

    /// Whether a page shares the screen, for the menu: what it shows hides in
    /// this window's frame, and a message redraws the window that has it.
    pub(super) fn sync_vault_sharing(&mut self) -> bool {
        if !self.vault.set_sharing(self.screen_is_shared()) {
            return false;
        }
        if let Some(sender) = &self.sender {
            let _ = sender.send(Message::Wake);
        }
        self.draw_vault()
    }

    /// What the menu's fields say, before the interface sees the event and
    /// before anything writes into them, and the wheel over the card.
    pub(super) fn vault_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        if let UiEvent::Scroll(key, _, dy) = ev {
            let ours = self.ui.web.vault.wheel(*key, *dy);
            if ours {
                cx.redraw();
            }
            return ours;
        }
        let menu = &self.ui.web.vault;
        let click = match ev {
            UiEvent::SliderChanged(key, level) => menu.slid(*key, *level),
            UiEvent::FieldChanged(id) => cx.field_text(*id).and_then(|text| menu.typed(*id, text)),
            UiEvent::EditorChanged(id) => cx.editor(*id).and_then(|e| menu.notes_typed(e)),
            _ => None,
        };
        let Some(click) = click else {
            return false;
        };
        self.vault_menu_click(click);
        self.flush_vault(cx);
        true
    }

    pub(super) fn vault_secret_typed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        if let Some(click) = self.ui.web.vault.secret_typed(key) {
            self.vault_menu_click(click);
            self.flush_vault(cx);
        }
    }

    /// Escape or a press outside on the menu's question keeps editing.
    pub(super) fn vault_dismissed(&mut self, cx: &mut AppCx<'_>) -> bool {
        if !self.ui.vault_asking() {
            return false;
        }
        self.vault_menu_click(MenuClick::KeepEditing);
        self.flush_vault(cx);
        cx.redraw();
        true
    }

    pub(super) fn vault_tick(&mut self, cx: &mut TickCx<'_>) {
        let changed = self.ui.web.vault.tick(cx);
        let hosts = self.ui.web.vault.on_screen(|key| cx.rect_of(key));
        let outs = self.vault.icons_wanted(&hosts);
        self.vault_outs(outs);
        if changed {
            cx.redraw();
        }
    }

    pub(super) fn vault_outs(&mut self, outs: Vec<crate::vault::control::Out>) {
        use crate::vault::control::Out;
        for out in outs {
            match out {
                Out::Run(job) => {
                    if let Some(jobs) = &self.vault_jobs {
                        let _ = jobs.send(job);
                    }
                }
                Out::Send {
                    view,
                    frame,
                    kind,
                    payload,
                } => {
                    if let Some(guard) = self.guard_of(view) {
                        guard.filled(view);
                    }
                    self.forget_pictures_of(view);
                    self.engine.bridge_send(view, Some(&frame), kind, &payload);
                }
                Out::Copy(secret) => {
                    self.copy_wait = None;
                    self.vault_copy = Some(secret);
                    if let Some(after) = self.vault.clear_after() {
                        self.wake_after(after);
                    }
                }
                Out::ClearCopy => self.vault_clear = true,
                Out::Icon { host, url } => {
                    let id = self.engine.fetch_icon(&url);
                    self.vault.icons.sent(&host, id);
                }
                Out::Wake(after) => self.wake_after(after),
            }
        }
    }

    /// A `Wake` after `delay`, for a timer of the vault.
    pub(super) fn wake_after(&self, delay: Duration) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-vault-timer",
            sender,
            move || std::thread::sleep(delay),
            |()| Message::Wake,
        );
    }

    /// The vault's worker, the logind watch and a first lock (a vault left
    /// open by a crash), once the loop's sender exists.
    pub(super) fn start_vault(&mut self, sender: &Sender<Message>) {
        self.vault_jobs = crate::vault::worker::start(
            self.data.clone(),
            self.nonces.clone(),
            sender.clone(),
            Message::Vault,
            Message::VaultSeen,
        );
        let post = sender.clone();
        crate::vault::lock::watch(move |signal| post.send(Message::VaultLock(signal)).is_ok());
        let outs = self.vault.start();
        self.vault_outs(outs);
    }
}
