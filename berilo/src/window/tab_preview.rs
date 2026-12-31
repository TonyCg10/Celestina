//! The tab preview's wiring: a page is pictured as its tab leaves the front, what drops a picture,
//! and the hover card with its one texture. Nothing of a picture is logged or written.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use berilo_core::{site, Profile, ProfileId, TabState};
use berilo_engine::{
    bridge::{BridgeMessage, FieldKind},
    EngineEvent, ViewId,
};
use celestina_app::{
    controls::ImageHandle, AppCx, ImageCx, TickCx, UiEvent, View, ViewCx, WindowId,
};
use celestina_ui::PointerPhase;
use zeroize::Zeroizing;

use super::{Adopted, Browser, Host, Message};
use crate::{
    tabs::Lifecycle,
    ui,
    web::tab_preview::{self, Frames, TabRef},
};

#[derive(Default)]
pub(super) struct Previews {
    pub(super) frames: Frames,
    /// Views that left the front this frame.
    leaving: Vec<Leaving>,
    /// Views that committed a document and have not painted since: their
    /// picture is the last one's.
    pub(super) unpainted: HashSet<ViewId>,
    /// Each window's card picture on the GPU, and the frame's serial.
    pub(super) on_card: HashMap<Option<WindowId>, (u64, ImageHandle)>,
}

impl Previews {
    #[cfg(test)]
    pub(super) fn leaving(&self) -> usize {
        self.leaving.len()
    }
}

struct Leaving {
    tab: TabRef,
    view: ViewId,
    picture: Adopted,
    /// Something dropped it before it was drawn.
    refused: bool,
}

/// What "another site" compares: the registrable domain, else the whole
/// address.
fn site_key(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| site::site_of(&u))
        .unwrap_or_else(|| url.to_owned())
}

/// Whether the page says it has a password or code field.
fn reports_secret(message: &BridgeMessage) -> bool {
    matches!(
        message,
        BridgeMessage::Form { .. }
            | BridgeMessage::Field {
                kind: FieldKind::Login | FieldKind::Code,
                ..
            }
    )
}

impl<E: Host> Browser<E> {
    /// Every window's tabs, with the profile they are of.
    fn lifecycles(&self) -> impl Iterator<Item = (&ProfileId, &Lifecycle)> {
        std::iter::once((&self.profile.id, &self.tabs))
            .chain(self.parked.iter().map(|p| (&p.profile, &p.tabs)))
    }

    fn shown_anywhere(&self, (profile, tab): &TabRef) -> bool {
        self.lifecycles()
            .any(|(id, tabs)| id == profile && tabs.shown().contains(tab))
    }

    fn full_screen_anywhere(&self, view: ViewId) -> bool {
        std::iter::once(&self.ui)
            .chain(self.parked.iter().map(|p| &p.ui))
            .any(|ui| ui.web.fullscreen.view() == Some(view))
    }

    /// Takes the picture of a view no window shows any more. It gives back
    /// the one to release: an open list's, or one nothing will be taken from.
    pub(super) fn keep_leaving(
        &mut self,
        (view, list): (ViewId, bool),
        picture: Adopted,
    ) -> Option<Adopted> {
        match picture.of.clone() {
            Some(tab) if !list && self.settings.tab_preview => {
                self.previews.leaving.push(Leaving {
                    tab,
                    view,
                    picture,
                    refused: false,
                });
                None
            }
            _ => Some(picture),
        }
    }

    /// Before a tab sleeps: one that just left the front stays open until its
    /// page is pictured.
    pub(super) fn owe_pictures(&mut self) {
        if !self.settings.tab_preview {
            return;
        }
        let anywhere = self.all_visible_views();
        let owed = self
            .pictures
            .keys()
            .filter(|(view, list)| !list && !anywhere.contains(view))
            .map(|(view, _)| *view)
            .collect();
        self.tabs.picture_first(owed);
    }

    /// The site to keep the picture under; `None`: none may be taken.
    fn may_picture(&self, tab: &TabRef, view: ViewId, generation: u64) -> Option<String> {
        if !self.settings.tab_preview || self.stopped {
            return None;
        }
        let (profile, guard) = self.drawn_profile_guard(&tab.0)?;
        let record = profile.tab(tab.1)?;
        let clear = !self.shown_anywhere(tab)
            && !guard.private_page(view)
            && !self.previews.unpainted.contains(&view)
            && !self.full_screen_anywhere(view)
            // A texture the engine replaced or freed is never drawn.
            && self
                .engine
                .picture(view, false)
                .is_some_and(|(_, _, now)| now == generation);
        clear.then(|| site_key(&record.url))
    }

    fn picture_leaving(&mut self, cx: &mut ImageCx<'_>) {
        for leaving in std::mem::take(&mut self.previews.leaving) {
            let generation = leaving.picture.generation;
            let site = (!leaving.refused)
                .then(|| self.may_picture(&leaving.tab, leaving.view, generation))
                .flatten();
            let image = leaving.picture.image;
            if let Some(site) = site {
                let to = tab_preview::cover(image.size);
                match cx.render_offscreen(tab_preview::SIZE, |p| p.image(image.id, to, 1.0)) {
                    Ok(shot) => self.previews.frames.put(
                        leaving.tab,
                        leaving.view,
                        site,
                        Zeroizing::new(shot.rgba),
                    ),
                    Err(error) => tracing::warn!(%error, "cannot picture a tab"),
                }
            }
            cx.release(image);
        }
        let pictures = &self.pictures;
        let owed = |view| pictures.contains_key(&(view, false));
        self.tabs.close_pictured(&mut self.engine, owed);
        for pane in &mut self.parked {
            pane.tabs.close_pictured(&mut self.engine, owed);
        }
    }

    /// Whether a kept picture may stay: its tab is still there, off screen,
    /// on the same site and with no private page.
    fn frame_stands(&self, tab: &TabRef, view: ViewId, site: &str) -> bool {
        let Some((profile, guard)) = self.drawn_profile_guard(&tab.0) else {
            return false;
        };
        let current = self
            .lifecycles()
            .filter(|(id, _)| **id == tab.0)
            .find_map(|(_, tabs)| tabs.view_of(tab.1));
        profile.tab(tab.1).is_some_and(|t| site_key(&t.url) == site)
            && !self.shown_anywhere(tab)
            && !guard.private_page(view)
            && !current.is_some_and(|v| guard.private_page(v))
    }

    /// Drops the pictures of closed tabs and profiles, of tabs in front and of
    /// tabs that went to another site.
    pub(super) fn prune_previews(&mut self) {
        if self.previews.frames.is_empty() {
            return;
        }
        let mut frames = std::mem::take(&mut self.previews.frames);
        frames.retain(|tab, view, site| self.frame_stands(tab, view, site));
        self.previews.frames = frames;
    }

    /// Drops everything taken from `view`, or from its tab earlier.
    pub(super) fn forget_pictures_of(&mut self, view: ViewId) {
        let tabs: Vec<TabRef> = self
            .lifecycles()
            .filter_map(|(profile, tabs)| Some((profile.clone(), tabs.tab_of(view)?)))
            .collect();
        let frames = &mut self.previews.frames;
        frames.drop_view(view);
        for tab in &tabs {
            frames.drop_tab(tab);
        }
        for leaving in &mut self.previews.leaving {
            leaving.refused |= leaving.view == view;
        }
        self.disown_left(Some(view));
    }

    /// A view that left the front and no frame has moved yet is not pictured;
    /// `None`: every such view.
    fn disown_left(&mut self, only: Option<ViewId>) {
        let anywhere = self.all_visible_views();
        for ((view, _), picture) in &mut self.pictures {
            if only.is_none_or(|v| v == *view) && !anywhere.contains(view) {
                picture.of = None;
            }
        }
    }

    pub(super) fn clear_previews(&mut self) {
        self.previews.frames.clear();
        for leaving in &mut self.previews.leaving {
            leaving.refused = true;
        }
        self.disown_left(None);
    }

    /// Each engine event, once the handled window's guard has heard it.
    pub(super) fn preview_heard(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::Frame { view, popup: false } => {
                self.previews.unpainted.remove(view);
            }
            EngineEvent::CertState { view, .. } => {
                self.previews.unpainted.insert(*view);
                if self.guard.private_page(*view) {
                    self.forget_pictures_of(*view);
                }
            }
            EngineEvent::Bridge { view, message, .. }
                if reports_secret(message) || self.guard.private_page(*view) =>
            {
                self.forget_pictures_of(*view);
            }
            EngineEvent::Fullscreen { view, on: true } => self.forget_pictures_of(*view),
            EngineEvent::Closed { view } => {
                self.previews.unpainted.remove(view);
            }
            _ => {}
        }
    }

    /// A press, a drag or the wheel takes the card away.
    pub(super) fn preview_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) {
        let hides = match ev {
            UiEvent::Pointer(_, pointer) => matches!(
                pointer.phase,
                PointerPhase::Press | PointerPhase::Drag | PointerPhase::Wheel { .. }
            ),
            UiEvent::Scroll(..) => true,
            _ => false,
        };
        if !hides {
            return;
        }
        let hovered = self.ui.hovered_tab(&self.profile);
        let now = Instant::now();
        let card = &mut self.ui.web.preview;
        let was = card.open();
        card.follow(hovered, now);
        card.hide(now);
        if was.is_some() {
            cx.redraw();
        }
    }

    /// Reads the pointer and the last layout: when the delay is over the card
    /// shows beside the row.
    pub(super) fn preview_tick(&mut self, cx: &mut TickCx<'_>) {
        let hovered = self
            .ui
            .hovered_tab(&self.profile)
            .filter(|_| self.settings.tab_preview);
        let off = self.ui.preview_off();
        let right = self.ui.right();
        let now = cx.now();
        let card = &mut self.ui.web.preview;
        let was = card.open();
        let followed = card.follow(hovered, now);
        if off {
            card.hide(now);
        }
        let mut moved = false;
        if let Some((_, key)) = hovered.filter(|(tab, _)| card.open() == Some(*tab)) {
            match cx.rect_of(key) {
                Some(row) => {
                    let x = if right {
                        row.x - tab_preview::GAP - tab_preview::WIDTH
                    } else {
                        row.x + row.w + tab_preview::GAP
                    };
                    moved = card.place_at((x, row.y));
                }
                None => card.hide(now),
            }
        }
        if followed.redraw || moved || was != card.open() {
            cx.redraw();
        }
        if let Some(wait) = followed.wake.filter(|_| !off) {
            self.wake_for_preview(wait);
        }
    }

    fn wake_for_preview(&self, wait: Duration) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-preview-delay",
            sender,
            move || std::thread::sleep(wait),
            |()| Message::PreviewDue,
        );
    }

    /// Draws every window again: the loop's redraw reaches the main one only.
    pub(super) fn redraw_previews(&self, cx: &mut AppCx<'_>) {
        cx.redraw();
        for wake in self.wakers.values() {
            wake();
        }
    }

    /// Takes the pictures owed, drops what no longer stands and keeps one
    /// texture for each card on show.
    pub(super) fn preview_images(&mut self, cx: &mut ImageCx<'_>) {
        self.picture_leaving(cx);
        self.prune_previews();
        let shared = self.screen_is_shared();
        let mut wanted: HashMap<Option<WindowId>, (u64, TabRef)> = HashMap::new();
        for window in self.windows() {
            let Some(drawn) = self.drawn(window).filter(|_| !shared) else {
                continue;
            };
            let Some(tab) = drawn.ui.web.preview.open() else {
                continue;
            };
            let tab = (drawn.profile.id.clone(), tab);
            if let Some((serial, _)) = self.previews.frames.get(&tab) {
                wanted.insert(window, (serial, tab));
            }
        }
        self.previews.on_card.retain(|window, (serial, image)| {
            let keep = wanted.get(window).is_some_and(|w| w.0 == *serial);
            if !keep {
                cx.release(*image);
            }
            keep
        });
        for (window, (serial, tab)) in wanted {
            if self.previews.on_card.contains_key(&window) {
                continue;
            }
            let Some((_, rgba)) = self.previews.frames.get(&tab) else {
                continue;
            };
            match cx.upload(rgba, tab_preview::SIZE) {
                Some(image) => {
                    self.previews.on_card.insert(window, (serial, image));
                }
                None => self.previews.frames.drop_tab(&tab),
            }
        }
    }

    /// The card over `window`, once its picture (when it has one) is up.
    pub(super) fn preview_card(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        let drawn = self.drawn(window)?;
        if drawn.ui.web.fullscreen.view().is_some() || drawn.ui.preview_off() {
            return None;
        }
        let id = drawn.ui.web.preview.open()?;
        let profile: &Profile = drawn.profile;
        let tab = profile.tab(id)?;
        let picture = match self.previews.frames.get(&(profile.id.clone(), id)) {
            Some((serial, _)) if !self.screen_is_shared() => Some(
                self.previews
                    .on_card
                    .get(&window)
                    .filter(|card| card.0 == serial)?
                    .1,
            ),
            _ => None,
        };
        Some(tab_preview::view(
            &ui::tabs::title_of(tab),
            &ui::display_host(&tab.url),
            tab.state == TabState::Sleeping,
            picture,
            drawn.ui.web.preview.at(),
            cx,
        ))
    }
}
