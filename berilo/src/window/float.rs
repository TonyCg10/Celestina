//! The floating video window: a page's `documentPictureInPicture` as a layer of Berilo's own, one at a time, whose tab stays awake and gets its video back (6.13).

use berilo_core::{site, TabId};
use berilo_engine::{bridge::FloatState, Answer, EngineEvent, ViewId, ViewSize};
use celestina_app::{
    AppCx, LayerDrawn, LayerId, LayerPlace, UiEvent, VideoCx, View, ViewCx, WindowId,
};

use super::{Browser, Effect, Host};
use crate::{
    bridge::{float_do, FloatAct},
    web::float::{Act, Float},
};

/// The only address a floating window has.
const BLANK: &str = "about:blank";

/// Why it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    /// Its page went somewhere else: the person is told.
    PageChanged,
    Gone,
}

impl<E: Host> Browser<E> {
    /// The guard let `opener`'s page float a window. Without a tab of its
    /// own to keep awake (a glance) it does not, and the engine closes what
    /// nobody took.
    pub(super) fn float_open(&mut self, opener: ViewId, cx: &mut AppCx<'_>) {
        let Some(tab) = self.tabs.tab_of(opener) else {
            return;
        };
        let Some(view) = self.engine.take_float(opener) else {
            return;
        };
        if !self.just_closed.contains(&view) {
            self.float_show(tab, view, opener, cx);
        }
    }

    /// Opens the window on `view`, with the video of `opener`, the page of
    /// `tab`: a window that page opened, or its own view.
    pub(super) fn float_show(
        &mut self,
        tab: TabId,
        view: ViewId,
        opener: ViewId,
        cx: &mut AppCx<'_>,
    ) {
        self.float_end(cx);
        let url = self.profile.tab(tab).map(|t| t.url.as_str());
        let site = url
            .and_then(|url| url::Url::parse(url).ok())
            .and_then(|url| site::domain_of(&url))
            .unwrap_or_default();
        let skips = (
            self.settings.video_back_seconds.number(),
            self.settings.video_forward_seconds.number(),
        );
        let spec = Float::layer();
        let size = ViewSize {
            width: spec.size.0,
            height: spec.size.1,
            scale: self.tabs.scale(),
        };
        self.engine.resize(view, size);
        let layer = cx.open_overlay(self.window, spec);
        self.floating = Some(Float::new((view, opener), layer, site, skips));
        self.float_sync();
        self.engine.set_hidden(opener, false);
        self.float_ask(FloatAct::Watch);
        self.redraw_previews(cx);
    }

    fn float_ask(&mut self, act: FloatAct) {
        if let Some(float) = &self.floating {
            self.engine
                .bridge_send(float.opener, None, "float-do", &float_do(act));
        }
    }

    /// Closes it; the page then takes its video back by itself.
    pub(super) fn float_end(&mut self, cx: &mut AppCx<'_>) {
        let Some(float) = self.floating.take() else {
            return;
        };
        if float.fills() {
            self.engine.exit_fullscreen(float.view);
        } else {
            self.engine.close(float.view);
        }
        cx.close_layer(float.layer);
        self.float_sync();
        if !self.all_visible_views().contains(&float.opener) {
            self.engine.set_hidden(float.opener, true);
        }
        self.redraw_previews(cx);
    }

    /// Every window knows which tab floats, also one that just took it.
    fn float_sync(&mut self) {
        let opener = self.floating.as_ref().map(|f| f.opener);
        let filling = opener.filter(|_| self.floating.as_ref().is_some_and(Float::fills));
        self.tabs.set_floating(opener);
        self.tabs.set_filling(&mut self.engine, filling);
        self.ui.web.floating = opener.and_then(|v| self.tabs.tab_of(v));
        for pane in &mut self.parked {
            pane.tabs.set_floating(opener);
            pane.tabs.set_filling(&mut self.engine, filling);
            pane.ui.web.floating = opener.and_then(|v| pane.tabs.tab_of(v));
        }
    }

    /// Takes the events of the floating page out of `events`, before any
    /// window or the guard hears them: it asks for nothing and goes nowhere.
    /// It ends with its tab's document.
    pub(super) fn float_heard(
        &mut self,
        events: &mut Vec<(Option<WindowId>, EngineEvent)>,
        cx: &mut AppCx<'_>,
    ) {
        let Some(float) = &self.floating else { return };
        let (view, opener, layer) = (float.view, float.opener, float.layer);
        let fills = float.fills();
        let (mut end, mut drawn, mut refused) = (None, false, Vec::new());
        events.retain(|(_, event)| {
            let of = berilo_tabs::event_view(event);
            if of == Some(opener) {
                match event {
                    EngineEvent::CertState { .. } => end = Some(End::PageChanged),
                    EngineEvent::Closed { .. } | EngineEvent::Crashed { .. } => {
                        end = end.or(Some(End::Gone));
                    }
                    EngineEvent::Fullscreen { on: false, .. } if fills => {
                        end = end.or(Some(End::Gone));
                    }
                    EngineEvent::Frame { .. } if fills => drawn = true,
                    _ => {}
                }
            }
            // The tab's own view is still the tab's.
            if fills || of != Some(view) {
                return true;
            }
            match event {
                EngineEvent::Request { id, .. } => refused.push(*id),
                EngineEvent::Frame { .. } => drawn = true,
                EngineEvent::Closed { .. } | EngineEvent::Crashed { .. } => {
                    end = end.or(Some(End::Gone));
                }
                EngineEvent::Url { url, .. } if url != BLANK => end = end.or(Some(End::Gone)),
                _ => {}
            }
            false
        });
        for id in refused {
            self.engine.answer(id, Answer::Deny);
        }
        match end {
            Some(end) => {
                self.float_end(cx);
                if end == End::PageChanged {
                    self.float_says(opener, cx);
                }
            }
            None => {
                // A tab may have moved to another window.
                self.float_sync();
                if drawn {
                    cx.redraw_layer(layer);
                }
            }
        }
    }

    /// Says in the tab's window that its page closed the floating one.
    fn float_says(&mut self, opener: ViewId, cx: &mut AppCx<'_>) {
        let back = self.live_window();
        if let Some(window) = self.owner_of(opener) {
            self.enter(window);
        }
        let words = crate::copy::FLOAT_PAGE_CHANGED.to_owned();
        self.ui.post("info", words, None);
        self.flush_notice(cx);
        self.enter(back);
    }

    /// The page at `view` says what its floating video does.
    pub(super) fn float_told(&mut self, view: ViewId, state: FloatState) {
        if let Some(float) = self.floating.as_mut().filter(|f| f.opener == view) {
            self.float_due |= float.told(state);
        }
    }

    /// The guard's tasks are done: a window to open, or controls to draw.
    pub(super) fn reconcile_float(&mut self, cx: &mut AppCx<'_>) {
        if let Some(opener) = self.float_wanted.take() {
            self.float_open(opener, cx);
        }
        if std::mem::take(&mut self.float_due) {
            if let Some(float) = &self.floating {
                cx.redraw_layer(float.layer);
            }
        }
    }

    /// Whether `ev` was the floating window's.
    pub(super) fn float_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let Some(float) = &mut self.floating else {
            return false;
        };
        let layer = float.layer;
        match float.event(ev) {
            Some(Act::Return) => self.float_return(cx),
            Some(Act::Close) => self.float_end(cx),
            Some(Act::Video(act)) => self.float_ask(act),
            Some(Act::Draw) => cx.redraw_layer(layer),
            None => return false,
        }
        true
    }

    /// Back to the tab, in its window.
    fn float_return(&mut self, cx: &mut AppCx<'_>) {
        let Some(opener) = self.floating.as_ref().map(|f| f.opener) else {
            return;
        };
        self.float_end(cx);
        let back = self.live_window();
        let Some(window) = self.owner_of(opener) else {
            return;
        };
        self.enter(window);
        if let Some(tab) = self.tabs.tab_of(opener) {
            self.apply(vec![Effect::Show(Some(tab))], cx);
        }
        match window {
            Some(id) => cx.raise_window(id),
            None => cx.activate(),
        }
        self.enter(back);
        self.redraw_previews(cx);
    }

    pub(super) fn float_view(&self, id: LayerId, cx: &ViewCx<'_>) -> Option<View> {
        let float = self.floating.as_ref().filter(|f| f.layer == id)?;
        let picture = self.pictures.get(&(float.view, false)).map(|a| &a.image);
        Some(float.view(picture, cx))
    }
}

impl<E: Host + 'static> Browser<E> {
    /// A frame of the layer `id`: the page follows its size, and its last
    /// picture is taken.
    pub(super) fn float_frame(
        &mut self,
        id: LayerId,
        drawn: LayerDrawn,
        cx: &mut VideoCx<'_>,
    ) -> Option<LayerPlace> {
        let float = self.floating.as_mut().filter(|f| f.layer == id)?;
        let (view, page, place) = (float.view, float.page(drawn), float.frame(drawn));
        if let Some(size) = page {
            self.engine.resize(view, size);
        }
        self.adopt_picture(view, false, cx);
        place
    }
}
