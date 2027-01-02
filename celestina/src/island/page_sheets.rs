//! Page-backed capsule sheets (CEL-D-003): a bar piece that opened an Island
//! page opens the page's content under the piece's subtitle (its icon and
//! text) in a sheet that grows from its capsule; the media page of a shown player is its own window instead, with no
//! subtitle (CEL-D-036). The Island keeps its pages for `island open`, its tabs
//! and the notification paths; a page sheet does not share a container with
//! them. Both read one [`PageCx`], and what a node of either does is
//! [`Island::page_action`]: the page's, whichever container shows it.

use std::time::{Duration, Instant};

use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_shell::connectivity::{validate, Action, Failure, Section};
use celestina_ui::{Interaction, Key, Tree, View};
use celestina_wayland::{InputEvent, SurfaceCtl};

use super::{
    clock,
    pages::{
        steps::{self, SheetStep, StepAsk},
        tabs,
    },
    step_state::{CarriedJoin, StepKey, StepState},
    view, Island, IslandAction, Measure, PageCx, XKB_KEY_DELETE, XKB_KEY_KP_DELETE,
};
use crate::{
    connectivity::{state::RowStatus, AskAgent, PairingAnswer, PairingAsk},
    island::pages::{
        activity, bluetooth as bluetooth_page, clock as clock_page, live::LivePanel,
        media as media_page, network as network_page, notifications, page_view,
        phone as phone_page, place as place_page, power as power_page, sysmon as sysmon_page,
        HistoryRow,
    },
    pieces::{Face, PageId, SheetKind},
    providers::notifications::NotificationsCommand,
    sheet::subtitle,
    sheet::PageBody,
};

/// How long the line of a withdrawn step stays before the list returns.
const WITHDRAWN_FOR: Duration = Duration::from_millis(1500);
/// Half a period of the Bluetooth piece's pulse while a question is parked.
pub(super) const PULSE_HALF: Duration = Duration::from_millis(700);

/// The Up and Down arrows, which move the place picker's choice.
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;

impl Island {
    /// What the pages read, from what the Island knows, with `controls` for
    /// the suite's controls. The Island's page and a page sheet are built
    /// from the same one, so the `action_for` helpers find the same keys in
    /// both.
    pub(super) fn page_cx<'a>(&'a self, controls: &'a ViewCx<'a>) -> PageCx<'a> {
        PageCx {
            controls,
            content_w: None,
            clipboard: &self.clip_panel,
            theme: &self.theme,
            max_size: self.state.max_page_size(),
            model: self.model.as_ref(),
            output: &self.output,
            owners: &self.owners,
            do_not_disturb: self.do_not_disturb,
            history: &self.presented,
            items: &self.tray_rows,
            tray_card: self.tray_card_shown,
            sysmon: self.page_sysmon.as_ref(),
            weather: self.weather.as_ref(),
            today: self.today,
            month_offset: self.month_offset,
            places: self.places.as_ref(),
            utc_offset: clock::utc_offset(),
            clock: &self.clock,
            connectivity: &self.connectivity,
            phone: &self.phone,
            media: &self.media,
            live: self.live.panel(),
            step: self.shown_step().map(|open| open.model(&self.connectivity)),
        }
    }

    /// What the controls of the Island's trees are built with: the Island's
    /// theme, surface and motion setting.
    pub(super) fn control_look(&self) -> SurfaceLook<'_> {
        SurfaceLook {
            theme: &self.theme,
            size: self.size,
            text_scale: self.text_scale,
            reduced_motion: self.reduced,
        }
    }

    /// `f` of what the Island's page reads, over the page's tree as its view
    /// is built at `now`. The values the page's controls glide with and do
    /// not ask for in `f` are forgotten: it builds the page's view, once a
    /// frame.
    pub(super) fn with_page_cx<R>(&self, now: Instant, f: impl FnOnce(&PageCx<'_>) -> R) -> R {
        let look = self.control_look();
        let build = |controls: &ViewCx<'_>| f(&self.page_cx(controls));
        match self.step_focus_key() {
            Some(field) => {
                self.page_controls
                    .build_focused(&look, &self.page, now, Some(field), build)
            }
            None => self.page_controls.build(&look, &self.page, now, build),
        }
    }

    /// The node of the shown step that has the keyboard, if a step is shown:
    /// the tree's focus is taken off every node while a field has it
    /// ([`Island::take_pending_focus`]) and put on a button only after the
    /// view is built, so the controls are lit from the step's focus, not the
    /// tree's: a field's line lights and leaves in the frame the keyboard
    /// does.
    fn step_focus_key(&self) -> Option<Key> {
        Some(steps::focus_key(self.shown_step()?.focus()))
    }

    /// `f` with the controls at rest, for what measures or counts a page and
    /// draws nothing: over a surface of its own, so the gliding values of
    /// the Island's trees are left alone. Nothing it builds is drawn, so its
    /// clock is never seen.
    pub(super) fn at_rest<R>(&self, f: impl FnOnce(&ViewCx<'_>) -> R) -> R {
        ControlSurface::new().build(&self.control_look(), &self.page, Instant::now(), f)
    }

    /// [`Island::at_rest`] for what the Island's page reads.
    pub(super) fn page_cx_at_rest<R>(&self, f: impl FnOnce(&PageCx<'_>) -> R) -> R {
        self.at_rest(|controls| f(&self.page_cx(controls)))
    }

    /// The open step, while the page it belongs to is the one shown.
    fn shown_step(&self) -> Option<&StepState> {
        let shown = self.page_shown();
        self.step.as_ref().filter(|open| shown == Some(open.page()))
    }

    /// The title of the step `page` shows instead of its list, if it shows
    /// one: what the sheet's subtitle and the Island's title row say then.
    pub(super) fn step_title(&self, page: PageId) -> Option<String> {
        let open = self.shown_step().filter(|open| open.page() == page)?;
        steps::title(&self.connectivity, open.step())
    }

    /// The page on screen (or growing): the Island's, else the open page
    /// sheet's.
    pub(super) fn page_shown(&self) -> Option<PageId> {
        if self.state.is_open() {
            Some(self.state.shown_page())
        } else {
            self.sheets.page()
        }
    }

    /// The verb the notifications toggle asks of the Island: close whatever
    /// shows the Notifications page (the Island's page or a sheet), else open it.
    #[must_use]
    pub fn notifications_toggle_verb(&self) -> crate::command::Verb {
        crate::notifications::toggle_verb(self.page_shown())
    }

    /// The tree and the input state of the page shown.
    pub(super) fn shown_page_input(&mut self) -> Option<(&mut Tree, &mut Interaction)> {
        if self.state.is_open() {
            Some((&mut self.page, &mut self.page_input))
        } else {
            self.sheets.page_body_mut().map(PageBody::parts)
        }
    }

    fn sheet_face_of(&self, page: PageId) -> Face {
        Face::of_page(page, None).unwrap_or(Face {
            icon: "app-window",
            text: None,
        })
    }

    /// The face of `piece`, the bar node that opened the sheet of `page`:
    /// what the piece shows, else the page's icon alone (a piece that left
    /// the bar, or one that gives none).
    fn sheet_face(&self, piece: Key, page: PageId) -> Face {
        self.bar
            .as_ref()
            .and_then(|bar| bar.piece_id_of(piece))
            .and_then(crate::pieces::piece)
            .and_then(|p| p.face(&self.bar_cx()))
            .or_else(|| Face::of_page(page, None))
            .unwrap_or(Face {
                icon: "app-window",
                text: None,
            })
    }

    /// The media page's own window (CEL-D-036), which has no subtitle row:
    /// the view and size while `page` is the media page and a player is
    /// shown; `None` for every other page and state.
    fn own_sheet(&self, page: PageId, controls: &ViewCx<'_>) -> Option<(View, (f32, f32))> {
        if page != PageId::MEDIA {
            return None;
        }
        media_page::sheet(&self.theme, &self.sheet_cx(page, controls))
    }

    /// The width the subtitle of `page`'s sheet takes at its natural size.
    fn header_width(&self, page: PageId, now: Instant, measure: &mut Measure<'_>) -> f32 {
        let shown = page_view(page);
        let row = self.at_rest(|controls| {
            let buttons = shown.header(&self.sheet_cx(page, controls))?;
            let face = self.sheet_face_of(page);
            Some(subtitle::subtitle(
                &self.theme,
                &face,
                shown.title(),
                Some(buttons),
            ))
        });
        let Some(row) = row else { return 0.0 };
        let key = row.key;
        let mut tree = Tree::new(true, &self.theme);
        tree.apply(row, now);
        tree.layout_measured((view::PAGE_SHEET_W, 1.0e5), |text, style, width| {
            measure(text, style, width)
        });
        tree.node_by_key(key).map_or(0.0, |id| tree.rect(id).w)
    }

    /// The natural size of the content of `page` as a sheet: its view laid
    /// out on its own (every text measured with the frame's `measure`), as
    /// wide as its widest row and as tall as its rows, whatever size the
    /// Island's page asks for. A page with its own window gives that
    /// window's size, with nothing to measure.
    pub(super) fn page_content_size(
        &self,
        page: PageId,
        now: Instant,
        measure: &mut Measure<'_>,
    ) -> (f32, f32) {
        let content = self.at_rest(|controls| match self.own_sheet(page, controls) {
            Some((_, size)) => Err(size),
            None => Ok(page_view(page).view(&self.sheet_cx(page, controls))),
        });
        let content = match content {
            Ok(content) => content,
            Err(size) => return size,
        };
        let key = content.key;
        let mut tree = Tree::new(true, &self.theme);
        tree.apply(content, now);
        // Room enough for any page: the root takes its content's size.
        tree.layout_measured((view::PAGE_SHEET_W, 1.0e5), |text, style, width| {
            measure(text, style, width)
        });
        let (w, h) = tree.node_by_key(key).map_or((0.0, 0.0), |id| {
            let r = tree.rect(id);
            (r.w, r.h)
        });
        // The header's name and buttons widen a sheet whose rows are narrow.
        let w = w.max(self.header_width(page, now, measure));
        // A page with a declared width is that wide whatever its rows are.
        (self.declared_content_w(page).unwrap_or(w), h)
    }

    /// What the pages read as a sheet: the Island's, with the content width
    /// of the sheet a page declares ([`PageView::sheet_width`]).
    pub(super) fn sheet_cx<'a>(&'a self, page: PageId, controls: &'a ViewCx<'a>) -> PageCx<'a> {
        let cx = self.page_cx(controls);
        let max_size = if page_view(page).sheet_scrolls() {
            (cx.max_size.0, f32::INFINITY)
        } else {
            cx.max_size
        };
        PageCx {
            max_size,
            content_w: self.declared_content_w(page),
            // The card is the Island page's own.
            tray_card: None,
            live: LivePanel {
                only: self.live_only.filter(|_| page == PageId::LIVE),
                ..cx.live
            },
            ..cx
        }
    }

    /// The content width of the sheet `page` declares: its width less the
    /// side padding.
    fn declared_content_w(&self, page: PageId) -> Option<f32> {
        page_view(page)
            .sheet_width()
            .map(|w| (w - 2.0 * self.theme.spacing.lg).max(0.0))
    }

    /// The title of `page`'s sheet: the kind of the one activity an "En vivo"
    /// sheet opened from a capsule lists, else the page's own.
    pub(super) fn sheet_title<'a>(&self, page: PageId, title: &'a str) -> &'a str {
        let kind = (page == PageId::LIVE)
            .then_some(self.live_only)
            .flatten()
            .and_then(|id| self.live.panel().activities.iter().find(|a| a.id == id))
            .map(|a| a.kind);
        match kind {
            Some(kind) => crate::copy::live_kind_title(kind),
            None => title,
        }
    }

    /// The body view and size of `page` as a sheet of `piece`: the page's
    /// own window if it has one now, else, for a page content of natural size
    /// `content`, the piece's subtitle over the content in a box as big as the
    /// content; built with `controls`, the sheet's.
    pub(super) fn page_sheet_view(
        &self,
        piece: Key,
        page: PageId,
        content: (f32, f32),
        controls: &ViewCx<'_>,
    ) -> (View, (f32, f32)) {
        if let Some(own) = self.own_sheet(page, controls) {
            return own;
        }
        let shown = page_view(page);
        let content_view = shown.view(&self.sheet_cx(page, controls));
        let buttons = shown.header(&self.sheet_cx(page, controls));
        let body = match self.step_title(page) {
            // A step: the back control and the step's title, as the
            // approved preview draws it (no face).
            Some(title) => view::page_sheet_step(&self.theme, &title, content_view, content),
            None => {
                let face = self.sheet_face(piece, page);
                view::page_sheet(
                    &self.theme,
                    &face,
                    self.sheet_title(page, shown.title()),
                    content_view,
                    content,
                    buttons,
                )
            }
        };
        (body, view::page_sheet_size(&self.theme, content))
    }

    /// Opens `page` as the sheet of `piece`, as big as its content measures
    /// with `measure`. `false` when the bar has no such piece.
    pub(super) fn open_page_sheet(
        &mut self,
        piece: Key,
        page: PageId,
        now: Instant,
        measure: &mut Measure<'_>,
    ) -> bool {
        self.live_only = self
            .live
            .capsules()
            .iter()
            .find(|a| crate::pieces::live::key(a.id) == piece)
            .map(|a| a.id)
            .filter(|_| page == PageId::LIVE);
        let content = self.page_content_size(page, now, measure);
        self.open_page_sheet_sized(piece, page, content, now)
    }

    /// [`Island::open_page_sheet`] for a content of size `content` already
    /// measured.
    fn open_page_sheet_sized(
        &mut self,
        piece: Key,
        page: PageId,
        content: (f32, f32),
        now: Instant,
    ) -> bool {
        // A page that opens starts fresh, as a page opened on the Island.
        self.forget_page_state();
        let mut body = PageBody::new(page, &self.theme, self.reduced);
        let focused = self.step_focus_key();
        let (view, size) = body.build(&self.control_look(), now, focused, |controls| {
            self.page_sheet_view(piece, page, content, controls)
        });
        body.apply(view, size, content, now);
        self.open_sheet_at(
            piece,
            SheetKind::Page(page),
            crate::sheet::SheetBody::Page(Box::new(body)),
            now,
        )
    }

    /// The views were built again: the open page sheet is measured and built
    /// again at the frame's next step ([`Island::refit_page_sheet`]).
    pub(super) fn apply_page_sheet(&mut self) {
        self.page_sheet_stale = true;
    }

    /// Builds the open page sheet's body again when what the page reads
    /// changed: the focus and hover stay, and the sheet follows the size the
    /// new content measures (a device appearing makes it taller). While a
    /// control on it moves, it is built again each frame.
    pub(super) fn refit_page_sheet(&mut self, now: Instant, measure: &mut Measure<'_>) {
        let needs_build = self
            .sheets
            .page_body_mut()
            .is_some_and(|body| body.needs_build(now));
        let stale = std::mem::take(&mut self.page_sheet_stale);
        if !stale && !needs_build {
            return;
        }
        let (Some(page), Some((_, piece))) = (self.sheets.page(), self.sheets.anchor_ids()) else {
            return;
        };
        // What a control's motion changes is not the content's size.
        let content = match self.sheets.page_body() {
            Some(open) if !stale => open.content(),
            _ => self.page_content_size(page, now, measure),
        };
        let focused = self.step_focus_key();
        let built = self.sheets.page_body().map(|open| {
            open.build(&self.control_look(), now, focused, |controls| {
                self.page_sheet_view(piece, page, content, controls)
            })
        });
        if let (Some((body, size)), Some(open)) = (built, self.sheets.page_body_mut()) {
            open.apply(body, size, content, now);
        }
        self.take_pending_focus();
    }

    /// What a page keeps while it is shown, given up when it is not: the
    /// month the Clock page moved to, a clear awaiting its confirmation, the
    /// Delete key held, an open step and what was typed into it.
    pub(super) fn forget_page_state(&mut self) {
        self.forget_step();
        if self.month_offset != 0 {
            self.month_offset = 0;
            self.stale = true;
        }
        if self.places.take().is_some() {
            self.stale = true;
        }
        self.forget_confirmation();
        self.delete_held = false;
    }

    /// The page sheet is going away (closing, replaced or gone): its state
    /// goes with it.
    pub(super) fn page_sheet_ends(&mut self) {
        if self.sheets.page().is_some() {
            self.forget_page_state();
            self.live_only = None;
        }
    }

    /// The phone duty went off: a page that no longer exists is not left
    /// open, on the Island or as a sheet.
    pub(super) fn phone_duty_off(&mut self, now: Instant) {
        if self.state.is_open() && self.state.shown_page() == PageId::PHONE {
            self.state.switch(PageId::ACTIVITY, now, self.reduced);
        }
        if self.sheets.page() == Some(PageId::PHONE) {
            self.sheets.drop_queue();
            self.close_sheet(now);
        } else if self.sheets.queued_page_sheet() == Some(PageId::PHONE) {
            self.sheets.drop_queue();
        }
    }

    /// What a click or Enter on the Clock page's place nodes does: `None`
    /// for any other node, else the action it asks of the app (itself
    /// `None` when the Island handles it alone).
    fn place_activate(&mut self, key: Key) -> Option<Option<IslandAction>> {
        if key == place_page::open_key() {
            self.places = Some(place_page::PlacePicker::new());
            self.pending_focus = Some(place_page::field_key());
            self.stale = true;
            return Some(None);
        }
        // Everything else is the picker's own, and only while it shows.
        self.places.as_ref()?;
        if key == place_page::back_key() {
            self.close_picker();
            Some(None)
        } else if key == place_page::remove_key() {
            self.close_picker();
            Some(Some(IslandAction::ChoosePlace(None)))
        } else if key == place_page::field_key() {
            Some(self.place_enter())
        } else if let Some(index) = place_page::row_index(key) {
            let place = self
                .places
                .as_ref()
                .and_then(|picker| picker.place(index))?;
            self.close_picker();
            Some(Some(IslandAction::ChoosePlace(Some(place))))
        } else {
            None
        }
    }

    /// Back to the calendar, with the keyboard on the button that opened the
    /// picker.
    fn close_picker(&mut self) {
        self.places = None;
        self.pending_focus = Some(place_page::open_key());
        self.stale = true;
    }

    /// Enter on the field: a search is asked for, or the place the arrows
    /// chose is kept.
    fn place_enter(&mut self) -> Option<IslandAction> {
        let typed = self
            .shown_page_input()
            .and_then(|(tree, _)| tree.field(place_page::FIELD).map(|f| f.text().to_owned()))?;
        let enter = self
            .places
            .as_mut()?
            .enter(&typed, place_page::next_search_id())?;
        self.stale = true;
        match enter {
            place_page::Enter::Search { id, typed } => {
                Some(IslandAction::SearchPlace { id, typed })
            }
            place_page::Enter::Choose(place) => {
                self.close_picker();
                Some(IslandAction::ChoosePlace(Some(place)))
            }
        }
    }

    /// A search answered: the picker shows it when it is the one asked for.
    pub fn places_answer(&mut self, answer: &crate::providers::places::Answer) {
        if self
            .places
            .as_mut()
            .is_some_and(|picker| picker.answer(answer))
        {
            self.stale = true;
        }
    }

    /// Whether the picker takes `ev` (Escape goes back to the calendar; the
    /// arrows move the choice among the places found) while the Clock page
    /// shows it. `true` when it did.
    pub(super) fn place_key(&mut self, ev: &celestina_wayland::InputEvent) -> bool {
        let Some(picker) = self.places.as_mut() else {
            return false;
        };
        let celestina_wayland::InputEvent::Key {
            keysym,
            pressed: true,
            ..
        } = *ev
        else {
            return false;
        };
        let taken = match keysym {
            super::sheets::XKB_KEY_ESCAPE => {
                self.close_picker();
                true
            }
            XKB_KEY_UP => picker.step(false),
            XKB_KEY_DOWN => picker.step(true),
            _ => false,
        };
        if taken {
            self.stale = true;
        }
        taken
    }

    /// Whether `keysym` is a Delete key (the keypad's too).
    pub(super) fn is_delete(keysym: u32) -> bool {
        keysym == XKB_KEY_DELETE || keysym == XKB_KEY_KP_DELETE
    }

    /// What a click or Enter on the node `key` does on the Island.
    pub(super) fn activate(&mut self, key: Key, now: Instant) -> Option<IslandAction> {
        match self.activate_chrome(key, now) {
            Some(handled) => handled,
            None => self.page_action(self.state.shown_page(), key, now),
        }
    }

    /// The Island's own nodes: the live activities, the capsule and the tabs. `None` for any other node.
    fn activate_chrome(&mut self, key: Key, now: Instant) -> Option<Option<IslandAction>> {
        if let Some(handled) = self.live_activate(key, now) {
            return Some(handled);
        }
        if key == view::capsule_key() {
            self.open(self.home_page(PageId::CLOCK), now);
            Some(None)
        } else {
            let page = tabs::page_of(key)?;
            self.open(page, now);
            Some(None)
        }
    }

    /// What a click or Enter on the node `key` of `page`'s content does,
    /// whether the Island or a sheet shows it.
    pub(super) fn page_action(
        &mut self,
        page: PageId,
        key: Key,
        now: Instant,
    ) -> Option<IslandAction> {
        if page == PageId::CLIPBOARD {
            if let Some(handled) = self.clipboard_activate(key) {
                return handled;
            }
        }
        if page == PageId::CLOCK {
            if let Some(handled) = self.place_activate(key) {
                return handled;
            }
        }
        // Before any connectivity action: a node that opens a step, or a
        // node of the open one, never sends the row's own action.
        if let Some(handled) = self.step_activate(page, key) {
            return handled;
        }
        if page == PageId::BLUETOOTH
            && key == bluetooth_page::cancel_key()
            && self.connectivity.transfer().is_some()
        {
            return Some(IslandAction::CancelTransfer);
        }
        if let Some(step) = clock_page::month_step(key) {
            let offset = step.apply(self.month_offset);
            if offset != self.month_offset {
                self.month_offset = offset;
                self.stale = true;
            }
            None
        } else if key == sysmon_page::open_key() {
            Some(IslandAction::OpenApp(sysmon_page::MONITOR_DESKTOP_ID))
        } else if let Some(action) = self.connectivity_action(page, key) {
            Some(IslandAction::Connectivity(action))
        } else if let Some(action) =
            media_page::action_for(&self.media, &self.theme, self.state.max_page_size(), key)
        {
            Some(action)
        } else if let Some(action) = notifications::action_for(&self.presented, &self.owners, key) {
            self.notification_pressed(&action, key, now);
            Some(action)
        } else if let Some(action) = phone_page::action_for(&self.phone, key) {
            Some(action)
        } else {
            // No optimistic state: the compositor's event closes the loop.
            activity::action_for(
                self.model.as_ref()?,
                &self.output,
                &self.theme,
                self.state.max_page_size(),
                key,
            )
        }
    }

    /// What the page does besides the action of a press on its node `key`:
    /// a clear-all folds the rows shown one after another (the worker
    /// forgets them all at once), and a keyboard removal moves the focus to
    /// a row that stays.
    fn notification_pressed(&mut self, action: &IslandAction, key: Key, now: Instant) {
        let shown = self.presented.clone();
        let keyboard = self.shown_page_input().is_some_and(|(tree, _)| {
            tree.highlight()
                .focused
                .is_some_and(|node| tree.key_of(node) == key)
        });
        match action {
            IslandAction::ClearNotifications => {
                let folding: Vec<HistoryRow> = shown
                    .into_iter()
                    .map(|row| HistoryRow {
                        folding: true,
                        ..row
                    })
                    .collect();
                self.cleared = self.presented.iter().map(|r| r.id).collect();
                self.clearing = (!self.reduced).then_some((now, folding));
                if keyboard {
                    self.pending_focus = Some(notifications::switch_key());
                }
            }
            IslandAction::Notification(NotificationsCommand::Remove(id)) if keyboard => {
                self.pending_focus = Some(notifications::focus_after_removal(&shown, *id));
            }
            _ => {}
        }
        self.stale = true;
    }

    /// What the row `key` of the connectivity `page` offers: only the page
    /// shown answers, and only for a row it drew with an action.
    pub(super) fn connectivity_action(&self, page: PageId, key: Key) -> Option<Action> {
        if self.page_shown() != Some(page) {
            return None;
        }
        let action_for = match page {
            PageId::NETWORK => network_page::action_for,
            PageId::BLUETOOTH => bluetooth_page::action_for,
            PageId::POWER => power_page::action_for,
            _ => return None,
        };
        action_for(
            &self.connectivity,
            &self.theme,
            self.state.max_page_size(),
            key,
        )
    }

    // ---- steps (CEL-I-025) ----------------------------------------------------

    /// Shows `step` on `page` instead of its list, with nothing typed and
    /// the keyboard on its first part.
    fn open_step(&mut self, page: PageId, step: SheetStep) {
        // A question of the same device that replaces an open one: the agent
        // already holds the new request, so a cancel of the old would end it.
        if let Some(old) = self.step.as_mut() {
            if old.pairing_device().is_some() && old.device() == step.device() {
                old.settle();
            }
        }
        self.forget_step();
        self.step = Some(StepState::opened(page, step, &self.connectivity));
        self.stale = true;
    }

    /// Leaves the open step, by whatever path: the secret is wiped and the
    /// typed value emptied before the step is dropped. Whether one was open.
    pub(super) fn leave_step(&mut self) -> bool {
        self.leave_step_by(true)
    }

    /// [`Island::leave_step`], `by_person` or by the shell (its output is
    /// going): the cancel of a pairing question says which.
    fn leave_step_by(&mut self, by_person: bool) -> bool {
        let Some(mut open) = self.step.take() else {
            return false;
        };
        self.withdrawn_until = None;
        // A pairing question left with no answer is cancelled, once: the
        // answer waits in the outbox for the app.
        if !open.is_settled() {
            self.outbox.extend(cancel_of(open.step(), by_person));
        }
        open.wipe();
        self.stale = true;
        true
    }

    /// The page the step belongs to is going, or another step takes its
    /// place: the step is left and the join it may have sent is no longer
    /// followed.
    pub(super) fn forget_step(&mut self) {
        self.leave_step();
        self.join_sent = None;
    }

    /// Back to the list, with the keyboard on the row that opened the step.
    fn step_back(&mut self) {
        let opener = self
            .step
            .as_ref()
            .map(|open| match (open.row(), open.device()) {
                (Some(row), _) => network_page::row_key(row.as_str()),
                (None, Some(device)) => bluetooth_page::row_key(device.as_str()),
                (None, None) => network_page::hidden_key(),
            });
        if self.leave_step() {
            self.pending_focus = opener;
        }
    }

    /// One input event while a step may be open. `Ok` when the step took it
    /// (with what it asked of the app); `Err` hands the event back, for the
    /// page or the sheet to route as ever.
    ///
    /// The step takes every event that can carry typed text (keys, their
    /// repeats, the input method's text and a paste) and nothing else: the
    /// pointer goes on to the trees, whose clicks come back through
    /// [`Island::step_activate`]. The keyboard leaving wipes the step here
    /// and then closes what shows it, as it always did. Both key paths (the
    /// Island's page and a page sheet) pass here first.
    pub(super) fn step_input(&mut self, ev: InputEvent) -> Result<Vec<IslandAction>, InputEvent> {
        let Some(open) = self.step.as_ref() else {
            return Err(ev);
        };
        // A step never outlives its page, whatever path forgot it.
        if self.page_shown() != Some(open.page()) {
            self.forget_step();
            return Err(ev);
        }
        match ev {
            InputEvent::FocusLost => {
                self.forget_step();
                Err(InputEvent::FocusLost)
            }
            ev @ (InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_)) => {
                let outcome = match self.step.as_mut() {
                    Some(open) => open.key(ev, &self.connectivity),
                    None => StepKey::Nothing,
                };
                Ok(match outcome {
                    StepKey::Nothing => Vec::new(),
                    StepKey::Paste => {
                        self.paste_wanted = true;
                        Vec::new()
                    }
                    StepKey::Redraw => {
                        self.stale = true;
                        Vec::new()
                    }
                    StepKey::Ask(ask) => self.run_ask(ask).into_iter().collect(),
                })
            }
            other => Err(other),
        }
    }

    /// What a click or Enter on the node `key` of `page` does about steps:
    /// `None` for a node that is no step's business, else the action it asks
    /// of the app (itself `None` when the Island handles it alone).
    ///
    /// While a step is open every node of the page is the step's: a field
    /// takes the keyboard, a button asks what [`steps::ask_for`] answers.
    /// On the list, a node [`steps::opens`] answers for opens that step, and
    /// the captive-portal notice's control asks for its page.
    fn step_activate(&mut self, page: PageId, key: Key) -> Option<Option<IslandAction>> {
        if self.page_shown() != Some(page) {
            return None;
        }
        if self.step.as_ref().is_some_and(|open| open.page() == page) {
            let field = [0, 1].into_iter().find(|&n| steps::field_key(n) == key);
            let ask = match (self.step.as_mut(), field) {
                (Some(open), Some(n)) => {
                    self.stale |= open.focus_field(n);
                    None
                }
                (Some(open), None) => steps::ask_for(&open.model(&self.connectivity), key),
                (None, _) => None,
            };
            return Some(ask.and_then(|ask| self.run_ask(ask)));
        }
        if page != PageId::NETWORK && page != PageId::BLUETOOTH {
            return None;
        }
        // Each page opens the steps of its own rows.
        let step = steps::opens(&self.connectivity, key)
            .filter(|step| step.is_bluetooth() == (page == PageId::BLUETOOTH));
        if let Some(step) = step {
            self.open_step(page, step);
            return Some(None);
        }
        if page != PageId::NETWORK {
            return None;
        }
        let portal = network_page::opens_portal(
            &self.connectivity,
            &self.theme,
            self.state.max_page_size(),
            key,
        );
        portal.then_some(Some(IslandAction::OpenPortal))
    }

    /// Does what the open step asked: goes back, sends the join with the
    /// secret moved into it, or sends a card's action. Every one of them
    /// returns to the list.
    fn run_ask(&mut self, ask: StepAsk) -> Option<IslandAction> {
        let action = match ask {
            StepAsk::Back => {
                // The line of a withdrawn step has no row to go back to.
                if matches!(
                    self.step.as_ref().map(StepState::step),
                    Some(SheetStep::Withdrawn { .. })
                ) {
                    self.leave_step();
                } else {
                    self.step_back();
                }
                return None;
            }
            StepAsk::Submit => {
                if let Some(pin) = self.step.as_mut().and_then(StepState::take_pin) {
                    return self.answer_pairing(PairingAnswer::Pin(pin));
                }
                let (target, secret) = self.step.as_mut()?.take_join()?;
                let row = self.step.as_ref().and_then(StepState::row).cloned();
                self.step_back();
                self.join_sent = row;
                return Some(IslandAction::SecretJoin(CarriedJoin::new(target, secret)));
            }
            StepAsk::Join(row) => {
                self.step_back();
                self.join_sent = Some(row.clone());
                return Some(IslandAction::Connectivity(Action::Join(row)));
            }
            StepAsk::Leave(row) => Action::Leave(row),
            StepAsk::Forget(row) => Action::Forget(row),
            StepAsk::SetVpn(row, on) => Action::SetVpn(row, on),
            StepAsk::Connect(device) => Action::ConnectDevice(device),
            StepAsk::Disconnect(device) => Action::DisconnectDevice(device),
            StepAsk::Pair(device) => Action::Pair(device),
            StepAsk::ForgetDevice(device) => Action::ForgetDevice(device),
            StepAsk::Yes => return self.answer_pairing(PairingAnswer::Yes),
            StepAsk::No => return self.answer_pairing(PairingAnswer::No),
            StepAsk::Accept => return self.answer_push(true),
            StepAsk::Reject => return self.answer_push(false),
        };
        self.step_back();
        Some(IslandAction::Connectivity(action))
    }

    /// Answers the pairing question that is open: the step is settled (a
    /// later exit cancels nothing) and the list is shown again.
    fn answer_pairing(&mut self, answer: PairingAnswer) -> Option<IslandAction> {
        let open = self.step.as_mut()?;
        let device = open.pairing_device()?.clone();
        open.settle();
        self.step_back();
        Some(IslandAction::Pairing { device, answer })
    }

    /// Answers the incoming file that is open: the step is settled and the
    /// list is shown again.
    fn answer_push(&mut self, accept: bool) -> Option<IslandAction> {
        let open = self.step.as_mut()?;
        let SheetStep::Push(push) = open.step() else {
            return None;
        };
        let (device, push) = (push.device.clone(), push.push);
        open.settle();
        self.step_back();
        Some(IslandAction::Push {
            device,
            push,
            accept,
        })
    }

    /// BlueZ asked a pairing question (`ask`): its step is shown on the
    /// Bluetooth page, which opens first when it is not shown. A
    /// withdrawal closes the question on show. See
    /// [`Island::pairing_ask_at`].
    pub fn pairing_ask(&mut self, ask: &PairingAsk, ctl: &mut SurfaceCtl<'_>) {
        let now = Instant::now();
        self.pairing_ask_at(ask, now);
        self.sync_ctl(ctl, now);
        ctl.request_redraw();
    }

    /// [`Island::pairing_ask`] at `now`, without the surface.
    ///
    /// A question opens the Bluetooth page as the Island's own page when
    /// that page is not shown (the shell posts no notification of its own
    /// with an action, so this is the way it asks). One that cannot be
    /// shown now (a polkit prompt holds the keyboard, another sheet is in
    /// the way, a step of another page is open) is parked: the Bluetooth
    /// piece pulses and the step opens when the way clears
    /// ([`Island::tick_asks`]). One parked ask at a time: another device's
    /// question meanwhile is refused at once; the same device's replaces it,
    /// since the agent holds only the newest. A question about a device the
    /// list does not hold is refused at once, through the outbox, before
    /// anything on screen changes. A question of another device replaces the
    /// open one, which is cancelled first.
    pub(crate) fn pairing_ask_at(&mut self, ask: &PairingAsk, now: Instant) {
        let Some(step) = step_of_ask(ask) else {
            self.pairing_withdrawn(ask.agent(), now);
            return;
        };
        if steps::title(&self.connectivity, &step).is_none() {
            self.outbox.extend(cancel_of(&step, false));
            return;
        }
        if let Some((parked, _)) = &self.parked {
            if parked.agent() == ask.agent() && parked.device() == ask.device() {
                let since = self.parked.take().map_or(now, |(_, since)| since);
                self.parked = Some((ask.clone(), since));
            } else {
                self.outbox.extend(cancel_of(&step, false));
            }
            return;
        }
        // The other agent waits on the step on show: one question at a time.
        // The app refuses this for the asks it tracks; a displayed passkey is
        // known only here.
        if self.step.as_ref().is_some_and(|open| {
            !open.is_settled()
                && open.pairing_device().is_some()
                && open.step().agent() != step.agent()
        }) {
            self.outbox.extend(cancel_of(&step, false));
            return;
        }
        if self.pairing_can_show(now) {
            self.show_ask(step, now);
        } else {
            self.parked = Some((ask.clone(), now));
            self.invalidate_bar();
        }
    }

    /// Shows `step` on the Bluetooth page, opening the page first when it
    /// is not shown.
    fn show_ask(&mut self, step: SheetStep, now: Instant) {
        if self.page_shown() != Some(PageId::BLUETOOTH) {
            self.open(PageId::BLUETOOTH, now);
            // A page opened for a pairing starts no discovery: some
            // controllers pair worse while they scan.
            self.opening_seen = Some(PageId::BLUETOOTH);
        }
        if self.page_shown() == Some(PageId::BLUETOOTH) {
            self.open_step(PageId::BLUETOOTH, step);
        } else {
            self.outbox.extend(cancel_of(&step, false));
        }
    }

    /// Whether a question can be shown at `now` without taking anything from
    /// the person: no polkit prompt holds the keyboard, no other sheet is in
    /// the way, and no step of another page is open (a half-typed password
    /// stays).
    fn pairing_can_show(&self, now: Instant) -> bool {
        let sheet_in_the_way = !self.state.is_open()
            && self.sheets.is_shown(now)
            && self.sheets.page() != Some(PageId::BLUETOOTH);
        let other_step = self
            .step
            .as_ref()
            .is_some_and(|open| open.page() != PageId::BLUETOOTH);
        !self.keyboard_claimed && !sheet_in_the_way && !other_step
    }

    /// What the Island does on its own with the questions it holds, once per
    /// frame: the line of a withdrawn step goes after [`WITHDRAWN_FOR`], a
    /// parked ask opens once nothing is in its way, and the Bluetooth piece
    /// pulses while one is parked (steady under reduced motion). When it
    /// next wants a frame; a parked ask polls, since the way clears by
    /// events this Island does not hear.
    pub(super) fn tick_asks(&mut self, now: Instant) -> Option<Duration> {
        let mut wait = None;
        if let Some(until) = self.withdrawn_until {
            if now >= until {
                self.leave_step();
            } else {
                wait = Some(until - now);
            }
        }
        self.unpark(now);
        let asking = self.parked.as_ref().map(|(_, since)| {
            let elapsed = now.saturating_duration_since(*since);
            let bright =
                self.reduced || (elapsed.as_millis() / PULSE_HALF.as_millis()).is_multiple_of(2);
            let next = if self.reduced {
                PULSE_HALF
            } else {
                let into = elapsed.as_millis() % PULSE_HALF.as_millis();
                PULSE_HALF.saturating_sub(Duration::from_millis(into as u64))
            };
            (bright, next)
        });
        if asking.map(|(bright, _)| bright) != self.asking {
            self.asking = asking.map(|(bright, _)| bright);
            self.invalidate_bar();
        }
        [wait, asking.map(|(_, next)| next)]
            .into_iter()
            .flatten()
            .min()
    }

    /// Opens the parked ask when nothing is in its way; refuses it when its
    /// device left the list meanwhile.
    fn unpark(&mut self, now: Instant) {
        let Some((ask, _)) = self.parked.as_ref() else {
            return;
        };
        let Some(step) = step_of_ask(ask) else {
            self.parked = None;
            return;
        };
        if steps::title(&self.connectivity, &step).is_none() {
            self.outbox.extend(cancel_of(&step, false));
            self.parked = None;
        } else if self.pairing_can_show(now) {
            self.parked = None;
            self.show_ask(step, now);
        }
    }

    /// `agent`'s service withdrew what it asked. A parked ask goes with
    /// no word, since nobody saw it. The step on show turns into the line
    /// that says the device cancelled, for [`WITHDRAWN_FOR`], with no answer
    /// sent. Whether anything was open or parked.
    pub(super) fn pairing_withdrawn(&mut self, agent: AskAgent, now: Instant) -> bool {
        let parked = self
            .parked
            .take_if(|(ask, _)| ask.agent() == agent)
            .is_some();
        if parked {
            self.invalidate_bar();
        }
        let Some(open) = self.step.as_mut() else {
            return parked;
        };
        if open.pairing_device().is_none() || open.step().agent() != agent {
            return parked;
        }
        open.settle();
        let page = open.page();
        match steps::withdrawn_of(&self.connectivity, open.step()) {
            Some(line) => {
                self.forget_step();
                let mut shown = StepState::opened(page, line, &self.connectivity);
                shown.settle();
                self.step = Some(shown);
                self.withdrawn_until = Some(now + WITHDRAWN_FOR);
                self.stale = true;
            }
            None => self.step_back(),
        }
        true
    }

    /// The session locks: the question on show and the parked one go with no
    /// line and no answer, which the app gives. Returns the passkey that was on
    /// display, which the app does not track.
    pub fn pairing_close(&mut self, ctl: &mut SurfaceCtl<'_>) -> Option<PairingAsk> {
        let (closed, passkey) = self.pairing_close_at();
        if closed {
            self.sync_ctl(ctl, Instant::now());
            ctl.request_redraw();
        }
        passkey
    }

    /// [`Island::pairing_close`] without the surface: whether a question
    /// closed, and the passkey that did.
    pub(crate) fn pairing_close_at(&mut self) -> (bool, Option<PairingAsk>) {
        // An answer not yet handed over names what the lock has now answered;
        // handed over later it would reach the ask that came after.
        self.outbox.retain(|action| {
            !matches!(
                action,
                IslandAction::Pairing { .. }
                    | IslandAction::PairingDropped { .. }
                    | IslandAction::Push { .. }
            )
        });
        let mut closed = false;
        let mut passkey = None;
        if let Some((ask, _)) = self.parked.take() {
            closed = true;
            passkey = matches!(ask, PairingAsk::Passkey { .. }).then_some(ask);
            self.invalidate_bar();
        }
        if let Some(open) = self.step.as_mut() {
            if open.pairing_device().is_some() {
                if let SheetStep::Passkey {
                    device,
                    passkey: code,
                } = open.step()
                {
                    passkey = Some(PairingAsk::Passkey {
                        device: device.clone(),
                        passkey: *code,
                    });
                }
                open.settle();
                self.step_back();
                closed = true;
            }
        }
        (closed, passkey)
    }

    /// The Island is going (its output was removed): the step it shows is
    /// left, and a pairing question it holds is cancelled as the shell's own
    /// doing, not the person's. The cancel waits in the outbox.
    pub fn leave_for_removal(&mut self) {
        if let Some((ask, _)) = self.parked.take() {
            self.outbox
                .extend(step_of_ask(&ask).and_then(|step| cancel_of(&step, false)));
        }
        self.leave_step_by(false);
    }

    /// What the Island owes the app and no input handed over: the answers
    /// that cancel the pairing steps left. Each is handed out once.
    pub(super) fn take_outbox(&mut self) -> Vec<IslandAction> {
        std::mem::take(&mut self.outbox)
    }

    /// The opening's scan ([`Island::take_opening`]) and what the Island
    /// owes ([`Island::take_outbox`]), for the paths that have no input to
    /// return them with.
    pub fn take_pending(&mut self) -> Vec<IslandAction> {
        let mut out: Vec<IslandAction> = self.take_opening().into_iter().collect();
        out.extend(self.take_outbox());
        out
    }

    /// The connectivity state changed under the step: a step whose row
    /// vanished goes back to the list, and a row whose join this Island sent
    /// and whose password was refused opens its password step again, with
    /// the reason, while its page is still shown. A saved row has no such
    /// step while the shell's secret agent asks for it.
    pub(super) fn follow_connectivity(&mut self) {
        // A passkey step waits for nothing: the pairing it shows is done
        // once its device turns up paired, not while it is listed as paired
        // (a device that pairs again was paired all along).
        let connectivity = &self.connectivity;
        let paired = self
            .step
            .as_mut()
            .is_some_and(|open| open.paired_now(connectivity));
        if paired {
            if let Some(open) = self.step.as_mut() {
                open.settle();
            }
            self.leave_step();
        }
        let gone = self.step.as_ref().is_some_and(|open| {
            let model = open.model(&self.connectivity);
            steps::title(&self.connectivity, open.step()).is_none()
                || steps::view(&self.theme, &self.connectivity, &model).is_none()
        });
        if gone {
            self.leave_step();
        }
        let Some(row) = self.join_sent.clone() else {
            return;
        };
        let RowStatus::Failed(failure) = self.connectivity.net_status(&row) else {
            return;
        };
        // Settled: whatever the failure, the join is followed no longer.
        self.join_sent = None;
        let shown = self.page_shown() == Some(PageId::NETWORK);
        if failure != Failure::WrongSecret || !shown || self.step.is_some() {
            return;
        }
        let key = network_page::row_key(row.as_str());
        if let Some(step @ SheetStep::Password { wrong: true, .. }) =
            steps::opens(&self.connectivity, key)
        {
            self.open_step(PageId::NETWORK, step);
        }
    }

    /// What opening the Network or the Bluetooth page asks of the app, once
    /// per opening: a scan of that page's section, when the domain would
    /// take one now. The Island's input hands it out with its other
    /// actions; the app asks after a command or a frame opened the page,
    /// which have no other way to say it.
    pub fn take_opening(&mut self) -> Option<IslandAction> {
        let shown = self
            .page_shown()
            .filter(|page| *page == PageId::NETWORK || *page == PageId::BLUETOOTH);
        let Some(page) = shown else {
            self.opening_seen = None;
            return None;
        };
        if self.opening_seen == shown {
            return None;
        }
        let section = if page == PageId::NETWORK {
            Section::Network
        } else {
            Section::Bluetooth
        };
        let scan = Action::Scan(section);
        // The opening is seen once its scan was asked: a page opened while
        // the domain refuses it (the adapter is off) asks at the first
        // update that accepts it. A refusal forgets the page seen before, so
        // going back to it is a new opening.
        if validate(&scan, &self.connectivity.inventory()).is_err() {
            self.opening_seen = None;
            return None;
        }
        self.opening_seen = shown;
        Some(IslandAction::Connectivity(scan))
    }
}

/// What cancels the pairing question `step` shows: an answer for a question
/// the agent waits on, the pairing's own cancel for a passkey the person
/// types on the device. Nothing for any other step. `by_person`: the person
/// left the step; otherwise the shell gave the question up, and its failure
/// is not hidden.
fn cancel_of(step: &SheetStep, by_person: bool) -> Option<IslandAction> {
    match step {
        SheetStep::Confirm { device, .. } | SheetStep::Pin(device) => Some(if by_person {
            IslandAction::Pairing {
                device: device.clone(),
                answer: PairingAnswer::Cancel,
            }
        } else {
            IslandAction::PairingDropped {
                device: device.clone(),
            }
        }),
        SheetStep::Passkey { device, .. } => Some(IslandAction::Connectivity(Action::CancelPair(
            device.clone(),
        ))),
        SheetStep::Authorize(device) | SheetStep::Service { device, .. } => Some(if by_person {
            IslandAction::Pairing {
                device: device.clone(),
                answer: PairingAnswer::No,
            }
        } else {
            IslandAction::PairingDropped {
                device: device.clone(),
            }
        }),
        // Not taking a file is a no, whoever left.
        SheetStep::Push(push) => Some(IslandAction::Push {
            push: push.push,
            device: push.device.clone(),
            accept: false,
        }),
        _ => None,
    }
}

/// The step that shows `ask`; `None` for a withdrawal.
fn step_of_ask(ask: &PairingAsk) -> Option<SheetStep> {
    Some(match ask {
        PairingAsk::Confirm {
            device, passkey, ..
        } => SheetStep::Confirm {
            device: device.clone(),
            passkey: *passkey,
        },
        PairingAsk::Passkey { device, passkey } => SheetStep::Passkey {
            device: device.clone(),
            passkey: *passkey,
        },
        PairingAsk::Pin { device, .. } => SheetStep::Pin(device.clone()),
        PairingAsk::Authorize { device, .. } => SheetStep::Authorize(device.clone()),
        PairingAsk::Service {
            device,
            service,
            uuid,
            ..
        } => SheetStep::Service {
            device: device.clone(),
            service: *service,
            uuid: uuid.clone(),
        },
        PairingAsk::Push(push) => SheetStep::Push(push.clone()),
        PairingAsk::Withdrawn(_) => return None,
    })
}
