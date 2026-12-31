//! The window's side of the vault list under a focused field (BER-22, threat model 7.5–7.7): when it opens, the keys and clicks it takes from the page, and every way it closes. The model is `vault::focus`, the card `web::focus_list`.

use std::time::Instant;

use berilo_engine::{
    bridge::{FieldRect, FrameRef},
    EngineEvent, ViewId,
};
use celestina_app::{AppCx, AreaInput, Key, Modifiers, TickCx, UiEvent, ViewCx, WindowId};
use celestina_ui::View;

use super::{page_key, Browser, Host};
use crate::{
    guard::Guard,
    vault::{
        fill::{self, Target},
        focus::{FieldRequest, FocusKey, FocusPage, FocusShown},
    },
    web::focus_list,
};

const UP: u32 = 0xff52;
const DOWN: u32 = 0xff54;
const RETURN: u32 = 0xff0d;
const KP_ENTER: u32 = 0xff8d;
const ESCAPE: u32 = 0xff1b;

/// The field the list hangs under, as the page reported it. The menu that the
/// list opened keeps it too.
#[derive(Clone)]
pub(super) struct Field {
    view: ViewId,
    frame: FrameRef,
    rect: FieldRect,
    target: Target,
}

/// The keys the list took, until they are released: the page gets neither
/// their release nor their repeats. A new press starts with `release`: the
/// window may not have heard the last one (the pinentry had the keyboard).
#[derive(Default)]
pub(super) struct Taken {
    keys: Vec<u32>,
}

impl Taken {
    pub(super) fn press(&mut self, key: u32) {
        if !self.holds(key) {
            self.keys.push(key);
        }
    }

    pub(super) fn holds(&self, key: u32) -> bool {
        self.keys.contains(&key)
    }

    pub(super) fn release(&mut self, key: u32) -> bool {
        let before = self.keys.len();
        self.keys.retain(|k| *k != key);
        self.keys.len() != before
    }
}

/// Whether the key types or edits: text, a dead key, Backspace or Delete.
fn types(keysym: u32) -> bool {
    matches!(
        keysym,
        0x20..=0xfdff
            | 0xfe50..=0xfe93
            | 0xff08
            | 0xffff
            | 0xff9f
            | 0xff80
            | 0xffaa..=0xffb9
            | 0xffbd
            | 0x0100_0000..=0x0110_ffff
    )
}

/// The same with what is held: a shortcut of the page types nothing.
pub(super) fn typing(keysym: u32, held: Modifiers) -> bool {
    types(keysym) && !(held.ctrl || held.alt || held.logo)
}

impl<E: Host> Browser<E> {
    /// The guard let a report of a focused field through.
    pub(super) fn open_focus_list(
        &mut self,
        request: FieldRequest,
        frame: FrameRef,
        rect: FieldRect,
    ) {
        let (view, target) = (request.view, request.target.clone());
        let free = self.settings.vault_on_focus
            && !self.stopped
            && !self.inactive.contains(&self.window)
            && self.active_view() == Some(view)
            && !self.covered();
        let now = self.guard.field_target(view, &frame, false);
        if !free || fill::recheck(&target, now.as_ref()).is_err() {
            return;
        }
        self.vault.set_sharing(self.screen_is_shared());
        let outs = self.vault.field(request, Instant::now());
        self.field = Some(Field {
            view,
            frame,
            rect,
            target,
        });
        self.vault_outs(outs);
    }

    /// The field of the list went away. While the person's own choice waits
    /// on the pinentry, the page lost the keyboard and not its field.
    pub(super) fn focus_field_gone(&mut self, view: ViewId, frame: &FrameRef) {
        let own = self
            .vault
            .focus
            .as_ref()
            .is_some_and(|list| list.view() == view && list.frame_id() == frame.id);
        if own && !self.vault.focus_waits() {
            self.close_focus_list();
        }
    }

    /// The list goes; `true` when there was one.
    pub(super) fn close_focus_list(&mut self) -> bool {
        self.field = None;
        let had = self.vault.focus.is_some();
        self.vault.close_focus();
        had
    }

    /// The same for a list of the window handled now; another window keeps
    /// its own.
    pub(super) fn close_focus_list_here(&mut self, cx: &mut AppCx<'_>) {
        if self.drop_focus_list_here() {
            self.redraw_here(cx);
        }
    }

    pub(super) fn drop_focus_list_here(&mut self) -> bool {
        self.focus_list_in(self.window) && self.close_focus_list()
    }

    fn focus_list_in(&self, window: Option<WindowId>) -> bool {
        self.vault
            .focus
            .as_ref()
            .is_some_and(|list| self.owner_of(list.view()) == Some(window))
    }

    /// Whether the list still stands where it opened: the setting, its tab in
    /// front with nothing over the page, and the frame's same document.
    fn focus_list_stands(&self) -> bool {
        let (Some(list), Some(field)) = (&self.vault.focus, &self.field) else {
            return false;
        };
        let view = list.view();
        let Some(drawn) = self.owner_of(view).and_then(|w| self.drawn(w)) else {
            return false;
        };
        let now = drawn.guard.field_target(view, &field.frame, false);
        self.settings.vault_on_focus
            && !self.stopped
            && field.view == view
            && drawn.active.and_then(|tab| drawn.tabs.view_of(tab)) == Some(view)
            && drawn.tabs.glance().is_none()
            && !drawn.ui.covers_undimmed(drawn.profile)
            && fill::recheck(&field.target, now.as_ref()).is_ok()
    }

    /// Closes a list that a change of tab, a sheet, a panel, a commit or the
    /// setting left behind; `true` when it did.
    pub(super) fn settle_focus_list(&mut self) -> bool {
        !self.focus_list_stands() && self.close_focus_list()
    }

    /// The page of the list goes somewhere else, or is gone.
    pub(super) fn focus_list_heard(&mut self, event: &EngineEvent) {
        let (EngineEvent::Url { view, .. }
        | EngineEvent::Closed { view, .. }
        | EngineEvent::Crashed { view, .. }) = event
        else {
            return;
        };
        if self.field.as_ref().is_some_and(|f| f.view == *view) {
            self.close_focus_list();
        }
    }

    /// Whether `window` has a list, one still being read included.
    pub(super) fn focus_list_up(&self, window: Option<WindowId>) -> bool {
        self.focus_list_in(window) && self.focus_list_stands()
    }

    /// The window's own list as it would be drawn now.
    fn focus_shown_here(&self) -> Option<FocusShown> {
        let here = self.focus_list_in(self.window) && self.focus_list_stands();
        let list = self.vault.focus.as_ref().filter(|_| here)?;
        Some(list.shown(Instant::now()))
    }

    /// Tells the window's card whether it is up; `true` when it must be drawn
    /// again.
    pub(super) fn flush_focus_list(&mut self) -> bool {
        let shown = self.focus_shown_here();
        let up = shown.is_some_and(|s| s.page != FocusPage::Loading);
        let was = std::mem::replace(&mut self.ui.web.vault.listed, up);
        up || was
    }

    /// A code on the list counts its seconds down.
    pub(super) fn focus_list_counts(&self) -> bool {
        let list = self.vault.focus.as_ref();
        list.is_some_and(|list| list.next_deadline().is_some())
    }

    /// The list's frame as it is now, for the model's checks.
    fn field_now(&self) -> Option<Target> {
        let field = self.field.as_ref()?;
        self.guard.field_target(field.view, &field.frame, false)
    }

    /// After a key or a click on the list: its jobs, and the vault menu when
    /// it asked for it.
    fn focus_list_done(&mut self, outs: Vec<crate::vault::control::Out>, cx: &mut AppCx<'_>) {
        self.vault_outs(outs);
        if self.vault.is_open() {
            self.menu_field = self.field.take();
            self.ui.open_vault();
        }
        self.flush_vault(cx);
    }

    /// Forgets the field of a menu that is no longer up.
    pub(super) fn settle_menu_field(&mut self) {
        let menu = self.vault.panel_view();
        self.menu_field.take_if(|field| menu != Some(field.view));
    }

    /// A key before the page sees it; `true`: it was the list's.
    pub(super) fn focus_list_key(
        &mut self,
        keysym: u32,
        held: Modifiers,
        cx: &mut AppCx<'_>,
    ) -> bool {
        if cx.focused() != Some(page_key()) {
            self.taken = Taken::default();
            return false;
        }
        self.taken.release(keysym);
        if self.focus_shown_here().is_none() {
            return false;
        }
        let bare = !(held.ctrl || held.alt || held.logo || held.shift);
        let key = match keysym {
            UP if bare => FocusKey::Up,
            DOWN if bare => FocusKey::Down,
            RETURN | KP_ENTER if bare => FocusKey::Enter,
            ESCAPE if bare => FocusKey::Escape,
            _ if typing(keysym, held) => FocusKey::Other,
            _ => return false,
        };
        let (ours, outs) = self.vault.focus_key(key, self.field_now(), Instant::now());
        if ours {
            self.taken.press(keysym);
        }
        self.focus_list_done(outs, cx);
        ours
    }

    /// A held key again, which the host brings to the page's area and never
    /// to `focus_list_key`; `true`: it is one the list took. Held on, only
    /// the arrows say anything more.
    pub(super) fn focus_list_repeat(&mut self, ev: &AreaInput, cx: &mut AppCx<'_>) -> bool {
        let AreaInput::Key {
            keysym,
            mods,
            pressed: true,
            repeat: true,
            ..
        } = ev
        else {
            return false;
        };
        if !self.taken.holds(*keysym) {
            // Held since before the list came up, it types all the same.
            if typing(*keysym, *mods) {
                self.close_focus_list_here(cx);
            }
            return false;
        }
        let arrow = match *keysym {
            UP => FocusKey::Up,
            DOWN => FocusKey::Down,
            _ => return true,
        };
        if self.focus_shown_here().is_some() {
            let (_, outs) = self
                .vault
                .focus_key(arrow, self.field_now(), Instant::now());
            self.focus_list_done(outs, cx);
        }
        true
    }

    /// The release of a key the list took is not the page's either.
    pub(super) fn focus_list_release(&mut self, ev: &AreaInput) -> bool {
        matches!(ev, AreaInput::Key { keysym, pressed: false, .. } if self.taken.release(*keysym))
    }

    /// Input that reaches the page itself: a press, the wheel or composed
    /// text closes the list and goes on.
    pub(super) fn focus_list_page_input(&mut self, ev: &AreaInput, cx: &mut AppCx<'_>) {
        if matches!(
            ev,
            AreaInput::Button { pressed: true, .. }
                | AreaInput::Wheel { .. }
                | AreaInput::Text { .. }
        ) {
            self.close_focus_list_here(cx);
        }
    }

    /// A click or a scroll on the card; `true` when `ev` was the card's.
    pub(super) fn focus_list_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let Some(shown) = self.focus_shown_here() else {
            return false;
        };
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let Some(click) = focus_list::clicked(*key, &shown) else {
                    return false;
                };
                let outs = self
                    .vault
                    .focus_click(click, self.field_now(), Instant::now());
                self.focus_list_done(outs, cx);
                true
            }
            UiEvent::Scroll(key, _, dy) => {
                let ours = self.ui.web.focus_list.wheel(*key, &shown, *dy);
                if ours {
                    cx.redraw();
                }
                ours
            }
            _ => false,
        }
    }

    /// The card, for the page area of `window`.
    pub(super) fn focus_card(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        if !self.focus_list_in(window) || !self.focus_list_stands() {
            return None;
        }
        let shown = self.vault.focus.as_ref()?.shown(Instant::now());
        let drawn = self.drawn(window)?;
        let tab = drawn.active.and_then(|id| {
            Some(focus_list::TabSite {
                url: &drawn.profile.tab(id)?.url,
                icon: drawn.ui.favicons.of(id)?,
            })
        });
        let web = &drawn.ui.web;
        web.focus_list
            .view(&shown, self.field.as_ref()?.rect, &web.vault, tab, cx)
    }

    /// Whether some window has a list to close by a press outside it.
    pub(super) fn focus_card_key(&self) -> Option<Key> {
        self.vault.focus.as_ref().map(|_| focus_list::k_card())
    }

    /// Reads the last layout: a change of the page's size closes the list,
    /// and a card that appeared or moved arms again.
    pub(super) fn focus_list_tick(&mut self, cx: &mut TickCx<'_>) {
        let page = cx.rect_of(page_key()).map(|rect| (rect.w, rect.h));
        let resized = page.is_some_and(|page| self.ui.web.focus_list.set_page(page));
        if self.focus_list_in(self.window) && (resized || !self.focus_list_stands()) {
            self.close_focus_list();
            cx.redraw();
        }
        match self.focus_shown_here() {
            Some(shown) => {
                if self.ui.web.focus_list.tick(&shown, cx) {
                    self.vault.focus_moved(cx.now());
                }
            }
            None => self.ui.web.focus_list.clear(),
        }
    }

    /// The window lost or got the keyboard. The pinentry's dialog takes it
    /// too, for the person's own choice on the list.
    pub(super) fn focus_list_activated(
        &mut self,
        window: Option<WindowId>,
        active: bool,
        cx: &mut AppCx<'_>,
    ) {
        if active {
            self.inactive.remove(&window);
            return;
        }
        self.inactive.insert(window);
        self.taken = Taken::default();
        self.viewer_taken = Taken::default();
        if !self.vault.focus_waits() && self.enter(window) {
            self.close_focus_list_here(cx);
        }
    }

    /// The guard of the profile whose window owns `view`.
    pub(super) fn guard_of(&mut self, view: ViewId) -> Option<&mut Guard> {
        if self.tabs.owns(view) {
            return Some(&mut self.guard);
        }
        let pane = self.parked.iter().find(|p| p.tabs.owns(view))?;
        if pane.profile == self.profile.id {
            return Some(&mut self.guard);
        }
        self.shelved
            .iter_mut()
            .find(|s| s.profile.id == pane.profile)
            .map(|s| &mut s.guard)
    }

    /// The field that vault answers are for: the list's while it is up, else
    /// that of the menu the list opened.
    pub(super) fn answer_field(&self) -> Option<Field> {
        if self.vault.focus.is_some() {
            return self.field.clone();
        }
        let menu = self.vault.panel_view()?;
        let field = self.menu_field.as_ref()?;
        (field.view == menu).then(|| field.clone())
    }

    /// The frame a vault answer for `view` would fill: that field's own, else
    /// the one that lit the key.
    pub(super) fn answer_target(
        guard: &Guard,
        field: Option<&Field>,
        view: ViewId,
    ) -> Option<Target> {
        match field {
            Some(field) if field.view == view => guard.field_target(view, &field.frame, false),
            _ => guard.fill_target(view, false),
        }
    }
}
