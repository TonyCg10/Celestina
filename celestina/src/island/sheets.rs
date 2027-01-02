//! The Island's side of the capsule menus (CEL-D-002, CEL-D-009): the
//! open-window owner [`Sheets`] wired to the bar, the page and the input. At
//! most one of three things is open: nothing, the Island's page, or one
//! capsule window. A menu of the same capsule switches in place (the window
//! travels to its shape, CEL-D-015); a menu of another capsule opens at once
//! while the old window closes towards its own piece. Only a menu and the
//! Island's page wait for each other: a request that comes while one is shown
//! closes it and waits for it to go (`Sheets::queue`).
//! The piece a window is open on stays in its slot in the bar (CEL-D-014):
//! its gestures are its own, through the bar's input, and the window's header
//! row is only a title.

use std::time::Instant;

use celestina_paint::{Painter, Rect};
use celestina_ui::Key;
use celestina_wayland::{InputEvent, KeyboardInteractivity, SurfaceCtl};

use super::{
    output_point,
    pages::tray::{display_title, index_of, row_key, TrayRow},
    state::BASE_SURFACE_H,
    workspaces::{mission_rows, rows_for, window_count, workspace_windows, MissionRow},
    Island, IslandAction, Measure, XKB_KEY_F10, XKB_KEY_MENU,
};
use crate::{
    bar::view::ZONE_COUNT,
    osd::popup::{Kind, LevelCore},
    peripherals::view::PeripheralsCore,
    phone::apps_menu::AppsCore,
    pieces::{tray as tray_piece, Gesture, PageId, PieceAction, SheetKind},
    screenshot::{CaptureAction, CaptureCore},
    session_menu::SessionCore,
    sheet::{
        geometry::{self, Edge, Hit},
        workspaces::{self, workspaces_view},
        Anchor, BodyOutcome, MissionBody, Next, Request, SheetBody, TrayMenuBody, TrayOverflowBody,
        WorkspacesBody,
    },
    shelf::body::{Act, KeptBody, Place},
    storage::view::{StorageAction, StorageCore, UsageMap},
    tray::{
        card::CardToggle,
        menu::ShellEntry,
        pane::{MenuOutcome, TrayHead},
        ItemId, MenuTree, TrayCommand,
    },
};

/// The zone of the minimized windows: past the bar's, for they come out of
/// the Island's own stack.
const KEPT_ZONE: usize = ZONE_COUNT;

/// What the minimized windows are open on.
fn kept_piece() -> Key {
    Key::named("kept-stack")
}

/// `size` cut to the surface at rest: the room every menu but the tall ones
/// lays out in, however tall the surface grew (CEL-D-027).
fn rest_surface(size: (f32, f32)) -> (f32, f32) {
    (size.0, size.1.min(BASE_SURFACE_H))
}

/// The Escape key.
pub(super) const XKB_KEY_ESCAPE: u32 = 0xff1b;

impl Island {
    /// Opens the level sheet of `piece` (a node of the bar, the one the
    /// [`IslandAction::OpenLevelSheet`] named) with `core` as its body: it
    /// grows from the piece's capsule, or switches the sheet already open on
    /// that capsule. Anything else shown closes first and the sheet opens once
    /// it is gone. `false` when the bar has no such piece.
    pub fn open_level_sheet(
        &mut self,
        piece: Key,
        core: LevelCore,
        ctl: &mut SurfaceCtl<'_>,
    ) -> bool {
        let now = Instant::now();
        let opened = self.open_level_sheet_at(piece, core, now);
        if opened {
            self.sync_ctl(ctl, now);
            ctl.request_redraw();
        }
        opened
    }

    pub(super) fn open_level_sheet_at(
        &mut self,
        piece: Key,
        core: LevelCore,
        now: Instant,
    ) -> bool {
        let kind = match core.kind() {
            Kind::Volume => SheetKind::Volume,
            Kind::Brightness => SheetKind::Brightness,
        };
        self.open_sheet_at(piece, kind, SheetBody::Level(Box::new(core)), now)
    }

    /// Opens `body` as the sheet of `kind` on `piece`'s capsule: it grows
    /// from it, takes the place of the sheet already open (the window travels
    /// to its shape when it is on the same capsule; another capsule's window
    /// closes meanwhile), or waits for the Island's page to close. `false`
    /// when the bar has no such piece.
    pub(super) fn open_sheet_at(
        &mut self,
        piece: Key,
        kind: SheetKind,
        body: SheetBody,
        now: Instant,
    ) -> bool {
        if self.keyboard_claimed {
            tracing::info!("island: a polkit prompt holds the keyboard; no sheet opens");
            return false;
        }
        // A capture chosen a moment ago would show this window, or run long
        // after it: it is given up.
        self.drop_capture();
        self.open_what_waited(now);
        let zone = match kind {
            SheetKind::Kept => Some(KEPT_ZONE),
            _ => self.bar.as_ref().and_then(|bar| bar.zone_of(piece)),
        };
        let Some(zone) = zone else {
            return false;
        };
        let Some(anchor) = self.opening_anchor(zone, piece, kind, now) else {
            return false;
        };
        let request = Request {
            zone,
            piece,
            kind,
            body,
        };
        let page_shown = self.state.is_open() || self.state.progress(now) > 0.0;
        if page_shown {
            // A sheet asked for while the page shows waits for the page to
            // close (the page itself never waits: `Island::open`).
            if self.state.is_open() {
                self.close(now);
            }
            self.close_sheet(now);
            self.sheets.queue(Next::Sheet(request));
        } else {
            // A page sheet switched away from takes its state with it. The
            // newer request wins: a page that waited behind a closing sheet
            // is given up, or it would open unasked when this one closes.
            self.page_sheet_ends();
            self.sheets.drop_queue();
            self.sheets
                .open(request, &anchor, &self.theme, now, self.reduced);
        }
        true
    }

    /// Whether a level sheet is open or waits to open.
    #[must_use]
    pub fn level_sheet_open(&self) -> bool {
        self.sheets.has_level()
    }

    /// Closes the level sheet from the Island's side (the duty went off, the
    /// person chose another output): what is open closes on its exit motion
    /// and what waited is given up.
    pub fn close_level_sheet(&mut self, ctl: &mut SurfaceCtl<'_>) {
        let now = Instant::now();
        if self.sheets.has_level() {
            self.close_level_sheet_at(now);
            self.sync_ctl(ctl, now);
            ctl.request_redraw();
        }
    }

    /// Closes the level sheet without a surface (the output is gone): the
    /// body is flushed by the close, so what the throttle held is sent
    /// before the Island is dropped.
    pub fn close_level_sheet_now(&mut self) {
        if self.sheets.has_level() {
            self.close_level_sheet_at(Instant::now());
        }
    }

    pub(super) fn close_level_sheet_at(&mut self, now: Instant) {
        if self.sheets.has_level() && self.sheets.is_open() {
            self.close_sheet(now);
        }
        self.sheets.drop_queue();
    }

    /// The keyboard the surface asks for at `now`: `Exclusive` while anything
    /// is shown or waits, `None` at rest.
    pub(super) fn keyboard_interactivity(&self, now: Instant) -> KeyboardInteractivity {
        // A polkit prompt holds the keyboard: nothing here takes it (N-25).
        if self.anything_shown(now) && !self.keyboard_claimed {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        }
    }

    /// Whether the app owes this Island a catcher (`crate::catcher`) at
    /// `now`: exactly while a page or a sheet is shown, closing ones and
    /// what waits included.
    #[must_use]
    pub fn wants_catcher(&self, now: Instant) -> bool {
        self.anything_shown(now) && !self.keyboard_claimed
    }

    /// Where the open page and each painted sheet end, on the Island's
    /// surface, whose top left is the output's: what of the screen a menu of
    /// the bar takes.
    #[must_use]
    pub fn shown_rects(&self, now: Instant) -> Vec<Rect> {
        let page = self
            .state
            .is_open()
            .then(|| self.state.open_rect(self.size.0));
        page.into_iter().chain(self.sheets.targets(now)).collect()
    }

    /// Whether a polkit prompt holds the keyboard. While it does nothing
    /// opens, the surface asks for no keyboard and the catcher goes.
    pub fn set_keyboard_claimed(&mut self, claimed: bool) {
        self.keyboard_claimed = claimed;
    }

    /// Whether anything of the Island is open: its page, a sheet, or what
    /// waits to open.
    #[must_use]
    pub fn anything_open(&self) -> bool {
        self.state.is_open() || self.sheets.is_open() || self.sheets.has_queued()
    }

    /// The rect of the bar's node `key`, for what is anchored to it.
    #[must_use]
    pub fn piece_rect(&self, key: Key) -> Option<Rect> {
        self.bar.as_ref().and_then(|bar| bar.node_rect(key))
    }

    /// The anchor of the window held: its capsule and the piece's pill as the
    /// bar has them, else the last it knew (a piece that vanished: the window
    /// closes towards the last pill it had).
    pub(super) fn sheet_anchor(&self, now: Instant) -> Option<Anchor> {
        let (zone, piece) = self.sheets.anchor_ids()?;
        self.live_anchor(zone, piece, now)
            .or_else(|| self.sheets.last_anchor())
    }

    /// Whether [`Island::open_level_sheet`] would find `piece` on the bar.
    #[must_use]
    pub fn can_open_level_sheet(&self, piece: Key) -> bool {
        let now = Instant::now();
        self.bar
            .as_ref()
            .and_then(|bar| bar.zone_of(piece))
            .and_then(|zone| self.live_anchor(zone, piece, now))
            .is_some()
    }

    /// The anchor the bar gives at `now` for `piece` in `zone`: the capsule
    /// as it is painted (the pieces beside the open one may be sliding), the
    /// end of it its zone opens towards and the pill, which is the piece's
    /// rect. `None` when either is gone.
    ///
    /// The surface is the live one for every kind, so nothing painted on a
    /// grown surface is cut; the room is the window's shown now, a closing
    /// one included.
    pub(super) fn live_anchor(&self, zone: usize, piece: Key, now: Instant) -> Option<Anchor> {
        self.anchor_for(zone, piece, self.sheets.shown_kind(), now)
    }

    /// [`Island::live_anchor`] for a sheet of `kind` about to open.
    fn opening_anchor(
        &self,
        zone: usize,
        piece: Key,
        kind: SheetKind,
        now: Instant,
    ) -> Option<Anchor> {
        self.anchor_for(zone, piece, Some(kind), now)
    }

    /// The tallest a window of `kind` gets on the surface as it is: a tray
    /// window all of it, the workspaces list its share of the output
    /// ([`geometry::list_room`]), every other what the surface at rest gives.
    fn room_of(&self, kind: Option<SheetKind>) -> f32 {
        match kind {
            Some(SheetKind::TrayMenu | SheetKind::TrayOverflow) => geometry::max_height(self.size),
            Some(SheetKind::Workspaces) => geometry::list_room(self.size, self.output_h as f32),
            _ => geometry::max_height(rest_surface(self.size)),
        }
    }

    /// The anchor at `now` for `piece` in `zone` of a window of `kind`, its
    /// room [`Island::room_of`] that kind.
    fn anchor_for(
        &self,
        zone: usize,
        piece: Key,
        kind: Option<SheetKind>,
        now: Instant,
    ) -> Option<Anchor> {
        if zone == KEPT_ZONE {
            return Some(self.kept_anchor());
        }
        let bar = self.bar.as_ref()?;
        let pill = bar.pill_of(piece, now)?;
        // The tray's window opens centred under its chevron (the author's
        // call of 2026-11-26, after seeing it live): lined up with the
        // capsule's edge it opened far from the icon.
        let (capsule, edge) = if piece == tray_piece::chevron_key() {
            (pill, Edge::Centre)
        } else {
            (bar.capsule_extent(zone, now)?, Edge::of_zone(zone))
        };
        Some(Anchor {
            capsule,
            edge,
            pill: geometry::pill(pill),
            surface: self.size,
            room: self.room_of(kind),
        })
    }

    /// The anchor of the minimized windows: centred on the output, out of the
    /// stack, with the whole output to fill. The surface grows to them, so
    /// what it is now cuts nothing.
    fn kept_anchor(&self) -> Anchor {
        let pill = self
            .kept_rect()
            .unwrap_or_else(|| self.state.rest_rect(self.size.0));
        let surface = (self.size.0, self.size.1.max(self.output_h as f32));
        Anchor {
            capsule: Rect::whole(surface),
            edge: Edge::Centre,
            pill: geometry::pill(pill),
            surface,
            room: geometry::max_height(surface),
        }
    }

    /// Whether the minimized windows are open here, or wait to open.
    #[must_use]
    pub fn kept_open(&self) -> bool {
        self.sheets.kind() == Some(SheetKind::Kept)
    }

    fn kept_place(&self) -> Place {
        let rest = self.state.rest_rect(self.size.0);
        let output = (self.size.0, self.kept_anchor().surface.1);
        Place::under(rest.y + rest.h, output, &self.live.settings)
    }

    /// Opens the minimized windows that `build` lays out at the place it is
    /// given; `false` when nothing may open now.
    pub fn open_kept(
        &mut self,
        build: impl FnOnce(&Place) -> KeptBody,
        ctl: &mut SurfaceCtl<'_>,
    ) -> bool {
        let now = Instant::now();
        let opened = self.open_kept_at(build, now);
        if opened {
            self.sync_ctl(ctl, now);
            ctl.request_redraw();
        }
        opened
    }

    pub(super) fn open_kept_at(
        &mut self,
        build: impl FnOnce(&Place) -> KeptBody,
        now: Instant,
    ) -> bool {
        let body = SheetBody::Kept(Box::new(build(&self.kept_place())));
        self.open_sheet_at(kept_piece(), SheetKind::Kept, body, now)
    }

    /// Closes the minimized windows, or gives them up while they wait.
    pub fn close_kept(&mut self, ctl: &mut SurfaceCtl<'_>) {
        if self.kept_open() {
            let now = Instant::now();
            self.sheets.drop_queue();
            self.close_sheet(now);
            self.sync_ctl(ctl, now);
            ctl.request_redraw();
        }
    }

    /// Hands `fill` the open thumbnails and their place now, before the frame
    /// that draws them.
    pub fn fill_kept(&mut self, fill: impl FnOnce(&mut KeptBody, &Place)) {
        let place = self.kept_place();
        if let Some(body) = self.sheets.kept_body_mut() {
            fill(body, &place);
        }
    }

    /// What a thumbnail asked: its window flies from where it is on the
    /// output, and its menu closes; closing a window keeps the menu.
    fn kept_act(&mut self, act: Act, now: Instant) -> Vec<IslandAction> {
        let Act::Restore { window, from } = act else {
            return vec![IslandAction::Kept(act)];
        };
        let from = self.sheets.from_body(from, &self.kept_anchor());
        self.sheets.drop_queue();
        self.close_sheet(now);
        let restore = |from| IslandAction::Kept(Act::Restore { window, from });
        from.map(restore).into_iter().collect()
    }

    /// The rect and corner of every piece of the menus painted at `now`:
    /// their glass, for the blur region. No menu has a box of its own.
    pub(super) fn piece_shapes(&self, now: Instant) -> Vec<(Rect, f32)> {
        self.sheets
            .piece_shapes(self.sheet_anchor(now).as_ref(), self.size, now)
    }

    /// The window's rect at `now`, when one is shown (tests).
    #[cfg(test)]
    pub(super) fn sheet_rect(&self, now: Instant) -> Option<Rect> {
        self.sheets.rect(&self.sheet_anchor(now)?, now)
    }

    /// The capture action chosen in the capture menu, once no menu window is
    /// on the screen any more; `None` until then, and after it was taken.
    pub fn take_capture(&mut self, now: Instant) -> Option<CaptureAction> {
        if self.sheets.any_on_screen(now) {
            return None;
        }
        self.capture_due.take()
    }

    /// Gives up the capture menu's choice that still waits, if any.
    pub fn drop_capture(&mut self) {
        if let Some(action) = self.capture_due.take() {
            tracing::debug!(?action, "island: a waiting capture is given up");
        }
    }

    /// The removable devices changed: the bar's Storage piece and its sheet
    /// read `state` and the drives' `usage` from now on. The sheet follows an
    /// open one and closes when the last device goes (its piece is gone with
    /// it). Returns whether this Island shows any of it, so the caller asks
    /// for a frame only then.
    pub fn set_storage(
        &mut self,
        state: &celestina_shell::storage::StorageState,
        usage: &UsageMap,
        now: Instant,
    ) -> bool {
        if *state == self.storage && *usage == self.storage_usage {
            return false;
        }
        self.storage.clone_from(state);
        self.storage_usage.clone_from(usage);
        self.invalidate_bar();
        let mut shown = self.bar.is_some();
        if self.sheets.kind() == Some(SheetKind::Storage) {
            if self.storage.mounted_devices().next().is_none() {
                self.sheets.drop_queue();
                self.close_sheet(now);
            } else if let Some(core) = self.sheets.storage_body_mut() {
                let changed = core.set_state(&self.storage, &self.storage_usage, now);
                self.stale |= changed;
            }
            shown = true;
        }
        shown
    }

    /// Turmalina's peripherals changed: the bar's piece and its sheet read
    /// `list` from now on. An open sheet follows, and closes when the last
    /// connected one goes. Returns whether this Island shows any of it.
    pub fn set_peripherals(
        &mut self,
        list: &[crate::peripherals::Peripheral],
        now: Instant,
    ) -> bool {
        if *list == self.peripherals {
            return false;
        }
        self.peripherals = list.to_vec();
        self.invalidate_bar();
        let mut shown = self.bar.is_some();
        if self.sheets.kind() == Some(SheetKind::Peripherals) {
            if crate::peripherals::connected(&self.peripherals)
                .next()
                .is_none()
            {
                self.sheets.drop_queue();
                self.close_sheet(now);
            } else if let Some(core) = self.sheets.peripherals_body_mut() {
                let changed = core.set_state(&self.peripherals, now);
                self.stale |= changed;
            }
            shown = true;
        }
        shown
    }

    /// Starts the sheet's close.
    pub(super) fn close_sheet(&mut self, now: Instant) {
        self.page_sheet_ends();
        if let Some(anchor) = self.sheet_anchor(now) {
            self.sheets.close(&anchor, now);
        }
    }

    /// Closes whatever is open, and gives up what waited.
    pub(super) fn close_everything(&mut self, now: Instant) {
        self.sheets.drop_queue();
        self.close_sheet(now);
        self.close(now);
    }

    /// What a piece's sheet request does: the open piece asking again for the
    /// kind it shows closes it, and asking for another kind opens that one in
    /// its place; the session menu is built here and a page is built and
    /// measured here with `measure`; a level sheet asks the app to build the body.
    pub(super) fn sheet_request(
        &mut self,
        key: Key,
        kind: SheetKind,
        now: Instant,
        measure: &mut Measure<'_>,
    ) -> Option<IslandAction> {
        if self.sheets.piece() == Some(key) && self.sheets.kind() == Some(kind) {
            self.close_sheet(now);
            return None;
        }
        let kind = match kind {
            SheetKind::Volume => Kind::Volume,
            SheetKind::Brightness => Kind::Brightness,
            SheetKind::Page(page) => {
                if page == PageId::PHONE && !self.phone_duty {
                    tracing::info!("a phone sheet: the phone duty is off; nothing was done");
                } else {
                    self.open_page_sheet(key, page, now, measure);
                }
                return None;
            }
            SheetKind::Workspaces => {
                self.open_workspaces_sheet(key, now);
                return None;
            }
            SheetKind::MissionControl => {
                self.open_mission_sheet(key, now);
                return None;
            }
            SheetKind::TrayOverflow => {
                self.open_tray_overflow_sheet(key, now);
                return None;
            }
            SheetKind::Kept => {
                // The app opens them: it holds the windows.
                return Some(IslandAction::KeptWindows);
            }
            SheetKind::TrayMenu => {
                // A tray menu opens from its icon's own action, which also
                // asks the app for the menu.
                tracing::debug!("island: a tray menu sheet was requested as a plain sheet");
                return None;
            }
            SheetKind::Screenshot => {
                // The stop row stands while Selenita says a recording is under way
                // (starting, running or paused), not once it is only stopping.
                let recording = self.recording.published().phase.is_under_way();
                let core = CaptureCore::new(&self.theme, self.reduced, recording, now);
                self.open_sheet_at(
                    key,
                    SheetKind::Screenshot,
                    SheetBody::Screenshot(Box::new(core)),
                    now,
                );
                return None;
            }
            SheetKind::PhoneApps => {
                let celestina_shell::phone::PhoneState::Present(phone) = &self.phone else {
                    return None;
                };
                let core = AppsCore::new(&self.theme, self.reduced, phone.mirror.adb_ready, now);
                self.open_sheet_at(
                    key,
                    SheetKind::PhoneApps,
                    SheetBody::PhoneApps(Box::new(core)),
                    now,
                );
                return None;
            }
            SheetKind::Storage => {
                let core = StorageCore::new(
                    &self.theme,
                    self.reduced,
                    &self.storage,
                    &self.storage_usage,
                    now,
                );
                if core.devices() > 0 {
                    self.open_sheet_at(
                        key,
                        SheetKind::Storage,
                        SheetBody::Storage(Box::new(core)),
                        now,
                    );
                }
                return None;
            }
            SheetKind::Peripherals => {
                let core = PeripheralsCore::new(&self.theme, self.reduced, &self.peripherals, now);
                if core.devices() > 0 {
                    self.open_sheet_at(
                        key,
                        SheetKind::Peripherals,
                        SheetBody::Peripherals(Box::new(core)),
                        now,
                    );
                }
                return None;
            }
            SheetKind::Session => {
                let mut core = SessionCore::new(&self.theme, self.reduced, now, &self.updates);
                core.set_checking(self.updates_checking, now);
                self.open_sheet_at(
                    key,
                    SheetKind::Session,
                    SheetBody::Session(Box::new(core)),
                    now,
                );
                return None;
            }
        };
        Some(IslandAction::OpenLevelSheet { kind, piece: key })
    }

    /// The tallest a tray window gets on this output.
    fn tray_window_room(&self) -> f32 {
        geometry::tray_room(self.size, self.output_h as f32)
    }

    /// What the menu action of a bar icon asks for: the window of its menu
    /// opens now as a held drop and the app is asked for the menu
    /// ([`IslandAction::AskTrayMenu`]); the icon of the menu already open
    /// closes it. `None` when the bar has no such icon or nothing may open.
    pub(super) fn tray_menu_request(
        &mut self,
        key: Key,
        item: ItemId,
        now: Instant,
    ) -> Option<IslandAction> {
        if self.sheets.piece() == Some(key) {
            self.sheets.drop_queue();
            self.close_sheet(now);
            return None;
        }
        let mut body = TrayMenuBody::waiting(item.clone(), false, self.tray_window_room());
        if let Some(head) = self.tray_head(&item) {
            body = body.headed_by(&self.theme, head, self.reduced);
        }
        let opened = self.open_sheet_at(
            key,
            SheetKind::TrayMenu,
            SheetBody::TrayMenu(Box::new(body)),
            now,
        );
        opened.then(|| IslandAction::AskTrayMenu {
            item,
            at: output_point(self.pointer),
        })
    }

    /// The subtitle of `item`'s menu: its icon and name as the bar has them.
    pub(super) fn tray_head(&self, item: &ItemId) -> Option<TrayHead> {
        let row = self.tray_rows.iter().find(|row| row.id == *item)?;
        Some(TrayHead {
            icon: row.icon.clone(),
            title: display_title(row).to_owned(),
        })
    }

    /// Takes the tray list's new names and icons into the open menu windows.
    pub(super) fn refresh_tray_heads(&mut self, now: Instant) {
        for item in self.sheets.tray_menus_held() {
            if let Some(head) = self.tray_head(&item) {
                self.sheets.set_tray_head(&item, &head, now);
            }
        }
    }

    /// Whether a primary press on `key` finds the window of a tray menu open
    /// on that icon: the press only closes it (the icon's own action would
    /// activate the app under the menu).
    pub(super) fn closes_its_tray_menu(&self, key: Key) -> bool {
        self.sheets.piece() == Some(key) && self.sheets.kind() == Some(SheetKind::TrayMenu)
    }

    /// The app answered with `tree` for `item`: the window that holds the
    /// menu opens to its size, or shows the republish. `false` when nothing
    /// on this Island holds `item`.
    pub fn tray_menu_arrived(
        &mut self,
        item: &ItemId,
        tree: MenuTree,
        shell: Option<ShellEntry>,
        now: Instant,
    ) -> bool {
        if self.tray_card_holds(item) {
            return self.arrive_tray_card(item, tree, shell, now);
        }
        self.sheets
            .arrive_tray_menu(item, &self.theme, tree, shell, self.reduced, now)
    }

    /// The app has no menu for `item` and the shell has no entry to show in
    /// its place: the waiting window closes.
    pub fn tray_menu_failed(&mut self, item: &ItemId, now: Instant) {
        if self.tray_card_holds(item) && !self.tray_card_shows(item) {
            // A card has nothing to show: it goes, the page stays.
            self.drop_tray_card();
            return;
        }
        if !self.sheets.tray_menu_waiting(item) {
            return;
        }
        if self.sheets.open_tray_menu_item().as_ref() == Some(item) {
            if let Some(body) = self.sheets.tray_overflow_body_mut() {
                // A card has nothing to show: it goes, the window stays.
                body.drop_card(now);
                return;
            }
            self.sheets.drop_queue();
            self.close_sheet(now);
        } else {
            // It was still waiting behind the page that is closing.
            self.sheets.drop_queued_tray_menu(item);
        }
    }

    /// The tray menus this Island holds, waiting or shown: the ones whose
    /// window is open or waits to open, not a closing one.
    #[must_use]
    pub fn tray_menus_held(&self) -> Vec<ItemId> {
        let mut held = self.sheets.tray_menus_held();
        held.extend(self.tray_card_item());
        held
    }

    /// Whether `item`'s menu is on screen here: its app answered and the
    /// window holds it. A republish then refreshes it in place.
    #[must_use]
    pub fn tray_menu_shown(&self, item: &ItemId) -> bool {
        self.sheets.tray_menu_shown(item) || self.tray_card_shows(item)
    }

    /// What the person did in the open tray menu: an entry chosen goes to
    /// its app and closes the window, and so does the shell's entry; a
    /// submenu asks the app about it; going back or staying asks nothing.
    fn tray_menu_outcome(&mut self, outcome: MenuOutcome, now: Instant) -> Vec<IslandAction> {
        let Some(item) = self.sheets.open_tray_menu_item() else {
            return Vec::new();
        };
        match outcome {
            MenuOutcome::Choose(id) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Tray(TrayCommand::MenuEvent(item, id))]
            }
            MenuOutcome::Shell(entry) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::TrayShellEntry(item, entry)]
            }
            MenuOutcome::Submenu(id) => {
                vec![IslandAction::Tray(TrayCommand::AboutToShow(item, id))]
            }
            MenuOutcome::Close => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                Vec::new()
            }
            MenuOutcome::Back | MenuOutcome::Keep { .. } => Vec::new(),
        }
    }

    /// The workspaces list and its body ids, from the model: one row per
    /// workspace of this output. `None` while there is none.
    fn workspaces_list(&self) -> Option<(celestina_ui::View, Vec<u64>)> {
        let model = self.model.as_ref()?;
        let rows = rows_for(model, &self.output);
        if rows.is_empty() {
            return None;
        }
        let view = workspaces_view(&self.theme, &rows, &model.windows, None);
        Some((view, rows.iter().map(|r| r.id).collect()))
    }

    /// Opens the workspaces list as the sheet of `piece`, through the same
    /// gates as any sheet. `false` when there is nothing to list or the bar
    /// has no such piece.
    fn open_workspaces_sheet(&mut self, piece: Key, now: Instant) -> bool {
        let Some((view, ids)) = self.workspaces_list() else {
            return false;
        };
        let body = WorkspacesBody::new(&self.theme, self.reduced, view, ids, now);
        self.open_sheet_at(
            piece,
            SheetKind::Workspaces,
            SheetBody::Workspaces(Box::new(body)),
            now,
        )
    }

    /// Builds the open workspaces list again (the model changed): the focus
    /// and hover stay, the sheet follows a new height on its resize motion.
    pub(super) fn apply_workspaces_sheet(&mut self, now: Instant) {
        if self.sheets.workspaces_body_mut().is_none() {
            return;
        }
        let Some((view, ids)) = self.workspaces_list() else {
            // The output has no workspace left: nothing to list.
            self.sheets.drop_queue();
            self.close_sheet(now);
            return;
        };
        let open = self
            .sheets
            .workspaces_body_mut()
            .and_then(|body| body.unfolded());
        let windows = open
            .zip(self.model.as_ref())
            .map(|(ws, model)| workspace_windows(model, ws));
        if let Some(body) = self.sheets.workspaces_body_mut() {
            body.apply(view, ids, now);
            // A row whose workspace left folded in `apply`; the others take
            // the model's windows in place.
            if let Some(windows) = windows.filter(|_| body.unfolded() == open) {
                body.apply_unfolded(windows, now);
            }
        }
    }

    /// The workspace whose list row header holds (`x`, `y`).
    fn workspace_row_at(&self, anchor: &Anchor, x: f32, y: f32) -> Option<u64> {
        let model = self.model.as_ref()?;
        rows_for(model, &self.output).into_iter().find_map(|row| {
            self.sheets
                .body_rect(workspaces::row_key(row.id), anchor)
                .filter(|r| r.contains(x, y))
                .map(|_| row.id)
        })
    }

    /// Unfolds the row of `workspace` with its windows, or folds it when it
    /// is the open one. A workspace with no window does nothing.
    fn toggle_workspace_row(&mut self, workspace: u64, now: Instant) {
        let windows = self
            .model
            .as_ref()
            .map(|model| workspace_windows(model, workspace))
            .unwrap_or_default();
        let reduced = self.reduced;
        let Some(body) = self.sheets.workspaces_body_mut() else {
            return;
        };
        let toggled = if body.unfolded() == Some(workspace) {
            body.fold(now)
        } else {
            body.unfold(workspace, windows, reduced, now)
        };
        // The body changed behind the sheets' revision and asks the app
        // nothing: the stale mark draws the unfold or the fold.
        self.stale |= toggled;
    }

    /// What the workspaces list does with a right click the body does not
    /// know: on a row's header it unfolds or folds that row. `None` for
    /// everything else, which is the body's.
    fn workspaces_pointer(
        &mut self,
        ev: &InputEvent,
        anchor: &Anchor,
        now: Instant,
    ) -> Option<Vec<IslandAction>> {
        if self.sheets.kind() != Some(SheetKind::Workspaces) {
            return None;
        }
        let InputEvent::PointerRelease { x, y, button, .. } = *ev else {
            return None;
        };
        if button != super::BTN_RIGHT {
            return None;
        }
        let workspace = self.workspace_row_at(anchor, x, y)?;
        self.toggle_workspace_row(workspace, now);
        Some(Vec::new())
    }

    /// The Menu key (or Shift+F10) on the focused row of the list: the same
    /// toggle as the right click. A focused picture does nothing.
    fn workspaces_menu_key(&mut self, now: Instant) -> Vec<IslandAction> {
        let Some(key) = self.sheets.body_focused_key() else {
            return Vec::new();
        };
        let workspace = self.model.as_ref().and_then(|model| {
            rows_for(model, &self.output)
                .into_iter()
                .find(|row| workspaces::row_key(row.id) == key)
                .map(|row| row.id)
        });
        if let Some(workspace) = workspace {
            self.toggle_workspace_row(workspace, now);
        }
        Vec::new()
    }

    /// The mission control's rows and its count of windows, from the model:
    /// the workspaces of this output that hold a window and every window on
    /// them. `None` while none does.
    fn mission_list(&self) -> Option<(Vec<MissionRow>, usize)> {
        let model = self.model.as_ref()?;
        let rows = mission_rows(model, &self.output);
        (!rows.is_empty()).then(|| (rows, window_count(model, &self.output)))
    }

    /// Opens the mini mission control as the sheet of `piece`, through the
    /// same gates as any sheet. `false` when no workspace of the output holds
    /// a window or the bar has no such piece.
    fn open_mission_sheet(&mut self, piece: Key, now: Instant) -> bool {
        let Some((rows, count)) = self.mission_list() else {
            return false;
        };
        let body = MissionBody::new(&self.theme, self.reduced, rows, count, now);
        self.open_sheet_at(
            piece,
            SheetKind::MissionControl,
            SheetBody::Mission(Box::new(body)),
            now,
        )
    }

    /// Takes the model's windows into the open mission control: the focus and
    /// hover stay and the sheet follows a new size; with no window left it
    /// closes.
    pub(super) fn apply_mission_sheet(&mut self, now: Instant) {
        if self.sheets.mission_body_mut().is_none() {
            return;
        }
        let Some((rows, count)) = self.mission_list() else {
            self.sheets.drop_queue();
            self.close_sheet(now);
            return;
        };
        if let Some(body) = self.sheets.mission_body_mut() {
            body.apply(rows, count, now);
        }
    }

    /// The apps the bar hides, with their place in the tray's list: what
    /// the overflow window lists.
    pub(super) fn overflow_rows(&self) -> Vec<(usize, &TrayRow)> {
        let hidden = self
            .bar
            .as_ref()
            .map_or(&[][..], |bar| bar.layout().tray_hidden.as_slice());
        tray_piece::hidden_rows(&self.tray_rows, hidden).collect()
    }

    /// The hidden apps the overflow list shows, with their place in the
    /// tray's list. `None` while none is hidden.
    fn overflow_list(&self) -> Option<Vec<(usize, TrayRow)>> {
        let rows: Vec<(usize, TrayRow)> = self
            .overflow_rows()
            .into_iter()
            .map(|(index, row)| (index, row.clone()))
            .collect();
        (!rows.is_empty()).then_some(rows)
    }

    /// Opens the hidden apps' list as the sheet of `piece` (the chevron),
    /// through the same gates as any sheet. `false` when no app is hidden or
    /// the bar has no such piece.
    fn open_tray_overflow_sheet(&mut self, piece: Key, now: Instant) -> bool {
        let Some(rows) = self.overflow_list() else {
            return false;
        };
        let body = TrayOverflowBody::new(
            &self.theme,
            self.reduced,
            rows,
            self.tray_window_room(),
            now,
        );
        self.open_sheet_at(
            piece,
            SheetKind::TrayOverflow,
            SheetBody::TrayOverflow(Box::new(body)),
            now,
        )
    }

    /// Builds the open overflow list again (the hidden list or the
    /// registered apps changed): the focus and hover stay and the sheet
    /// follows a new height; with no hidden app left it closes.
    pub(super) fn apply_tray_overflow_sheet(&mut self, now: Instant) {
        if self.sheets.tray_overflow_body_mut().is_none() {
            return;
        }
        let Some(rows) = self.overflow_list() else {
            // The last hidden app left (shown again, or it unregistered): the
            // chevron goes with it.
            self.sheets.drop_queue();
            self.close_sheet(now);
            return;
        };
        if let Some(body) = self.sheets.tray_overflow_body_mut() {
            body.apply(rows, now);
        }
    }

    /// The index in the tray's list of the hidden app whose window row is
    /// `key`.
    fn overflow_index(&self, key: Key) -> Option<usize> {
        let index = index_of(key, self.tray_rows.len())?;
        self.overflow_rows()
            .iter()
            .any(|&(i, _)| i == index)
            .then_some(index)
    }

    /// What `gesture` on the window row `key` asks, as on the app's bar
    /// icon: a click or Enter activates (the window closes on the choice), a
    /// middle click activates secondarily, the app's menu hangs from the row
    /// (the window stays under it) and `keyboard` places it at the row.
    fn overflow_row_gesture(
        &mut self,
        key: Key,
        gesture: Gesture,
        keyboard: bool,
        now: Instant,
    ) -> Vec<IslandAction> {
        let Some(index) = self.overflow_index(key) else {
            return Vec::new();
        };
        let Some(row) = self.tray_rows.get(index).cloned() else {
            return Vec::new();
        };
        let rect = self
            .sheet_anchor(now)
            .and_then(|anchor| self.sheets.body_rect(row_key(index), &anchor));
        let at = |rect: Option<Rect>, pointer: (f32, f32)| {
            output_point(match (keyboard, rect) {
                (true, Some(r)) => (r.x + r.w / 2.0, r.y + r.h / 2.0),
                _ => pointer,
            })
        };
        match tray_piece::row_action(&row, gesture) {
            PieceAction::Tray(command) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Tray(command)]
            }
            PieceAction::TrayMenu(item) => {
                // The card hangs from the row before the app is asked: the
                // app's sync only follows a menu some window holds.
                let reduced = self.reduced;
                let toggled = self
                    .sheets
                    .tray_overflow_body_mut()
                    .map(|body| body.toggle_card(index, item.clone(), keyboard, reduced, now));
                // The body changed behind the sheets' revision, and a fold
                // asks the app nothing: the stale mark draws it.
                self.stale |= toggled.is_some();
                match toggled {
                    Some(CardToggle::Asked) => vec![IslandAction::AskTrayMenu {
                        item,
                        at: at(rect, self.pointer),
                    }],
                    Some(CardToggle::Folded) | None => Vec::new(),
                }
            }
            PieceAction::TrayContext(item) => {
                let (x, y) = at(rect, self.pointer);
                vec![IslandAction::Tray(crate::tray::TrayCommand::ContextMenu(
                    item, x, y,
                ))]
            }
            _ => Vec::new(),
        }
    }

    /// The hidden app whose window row holds (`x`, `y`).
    fn overflow_row_at(&self, anchor: &Anchor, x: f32, y: f32) -> Option<Key> {
        self.overflow_rows().into_iter().find_map(|(index, _)| {
            let key = row_key(index);
            self.sheets
                .body_rect(key, anchor)
                .filter(|r| r.contains(x, y))
                .map(|_| key)
        })
    }

    /// What the tray window's rows do with the buttons and the wheel the body
    /// does not know: a middle click activates secondarily, a right click
    /// asks for the menu, the wheel scrolls the app (unless the list is taller
    /// than its window, which then scrolls). `None` for everything else,
    /// which is the body's.
    fn overflow_pointer(
        &mut self,
        ev: &InputEvent,
        anchor: &Anchor,
        now: Instant,
    ) -> Option<Vec<IslandAction>> {
        if self.sheets.kind() != Some(SheetKind::TrayOverflow) {
            return None;
        }
        match *ev {
            InputEvent::PointerRelease { x, y, button, .. }
                if button == super::BTN_MIDDLE || button == super::BTN_RIGHT =>
            {
                let key = self.overflow_row_at(anchor, x, y)?;
                let gesture = if button == super::BTN_MIDDLE {
                    Gesture::Middle
                } else {
                    Gesture::Context
                };
                Some(self.overflow_row_gesture(key, gesture, false, now))
            }
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                ..
            } if !self.sheets.body_overflows(anchor) => {
                let key = self.overflow_row_at(anchor, x, y)?;
                let id = self.tray_rows.get(self.overflow_index(key)?)?.id.clone();
                Some(self.scroll_item(key, id, horizontal, vertical))
            }
            _ => None,
        }
    }

    /// The Menu key (or Shift+F10) on the focused row of the tray window:
    /// the app's menu, placed at the row.
    fn overflow_menu_key(&mut self, now: Instant) -> Vec<IslandAction> {
        match self.sheets.body_focused_key() {
            Some(key) => self.overflow_row_gesture(key, Gesture::Context, true, now),
            None => Vec::new(),
        }
    }

    /// The frame's first part for the sheets: opens what was waiting for the
    /// close to end, and syncs the body (readings, a new theme, a resize) with
    /// the frame's own `measure`.
    pub(super) fn sheets_before_layout(&mut self, now: Instant, measure: &mut Measure<'_>) {
        self.open_what_waited(now);
        // The output may have changed since a tray window was built.
        self.sheets.set_tray_room(self.tray_window_room(), now);
        self.sheets.sync(&self.theme, now, measure);
        self.tray_card_sync(now, measure);
    }

    /// Opens what waited for the close to end, if that has ended.
    fn open_what_waited(&mut self, now: Instant) {
        let closed = self.state.progress(now) <= 0.0;
        if let Some(Next::Sheet(request)) = self.sheets.take_due(now, closed) {
            self.open_request(request, now);
        }
    }

    /// Opens a request that waited, if its piece is still on the bar.
    fn open_request(&mut self, request: Request, now: Instant) {
        if self.keyboard_claimed {
            return;
        }
        if request.kind == SheetKind::Page(PageId::PHONE) && !self.phone_duty {
            tracing::info!("island: a waiting phone sheet; the phone duty is off; not opened");
            return;
        }
        let Some(anchor) = self.opening_anchor(request.zone, request.piece, request.kind, now)
        else {
            tracing::debug!("island: a waiting sheet's piece is gone; not opened");
            return;
        };
        // What the page read while the request waited was not watched, and a
        // list built at the click may be out of date.
        if matches!(
            request.kind,
            SheetKind::Page(_)
                | SheetKind::Workspaces
                | SheetKind::MissionControl
                | SheetKind::TrayOverflow
        ) {
            self.stale = true;
        }
        self.sheets
            .open(request, &anchor, &self.theme, now, self.reduced);
    }

    /// The frame's part after the views were built again, with the caller's
    /// `measure`: the open page sheet is built again and the titles the open
    /// mission control or the workspaces list's unfolded row took from the
    /// model are cut, so the same frame lays them out as they will show.
    pub(super) fn refit_sheets(&mut self, now: Instant, measure: &mut Measure<'_>) {
        self.refit_page_sheet(now, measure);
        if let Some(body) = self.sheets.mission_body_mut() {
            body.fit(now, measure);
        }
        if let Some(body) = self.sheets.workspaces_body_mut() {
            body.fit(now, measure);
        }
    }

    /// The frame's part after the layout: the window follows its capsule and
    /// piece, and closes on its exit motion when either is gone; a window
    /// closing on another capsule goes towards its piece's pill as the bar
    /// has it.
    pub(super) fn sheets_after_layout(&mut self, now: Instant) {
        for piece in self.sheets.leaving_pieces(now) {
            if let Some(pill) = self.bar.as_ref().and_then(|bar| bar.pill_of(piece, now)) {
                self.sheets.follow_leaving(piece, geometry::pill(pill));
            }
        }
        let Some((zone, piece)) = self.sheets.anchor_ids() else {
            return;
        };
        match self.live_anchor(zone, piece, now) {
            Some(anchor) => {
                let sliding = self
                    .bar
                    .as_ref()
                    .is_some_and(|bar| bar.is_sliding(zone, now));
                self.sheets.follow(&anchor, sliding, now);
            }
            None if self.sheets.is_open() => {
                tracing::debug!(output = %self.output, "island: the sheet's piece left the bar; closing");
                self.page_sheet_ends();
                if let Some(anchor) = self.sheets.last_anchor() {
                    self.sheets.close(&anchor, now);
                }
            }
            None => {}
        }
    }

    /// Paints the windows' bodies over the bar, the Island's capsule and its
    /// page. Each piece paints its own glass.
    pub(super) fn paint_sheet(&mut self, painter: &mut Painter, now: Instant) {
        let Some(anchor) = self.sheet_anchor(now) else {
            return;
        };
        self.sheets.paint(painter, &anchor, now);
    }

    /// Escape and the keyboard leaving drop what waited behind a closing
    /// thing, even when nothing is open to receive them.
    pub(super) fn sheet_queue_input(&mut self, ev: &InputEvent, _now: Instant) {
        if !self.sheets.has_queued() {
            return;
        }
        let drops = match *ev {
            InputEvent::FocusLost => true,
            InputEvent::Key {
                keysym, pressed, ..
            } => keysym == XKB_KEY_ESCAPE && pressed,
            _ => false,
        };
        if drops {
            self.sheets.drop_queue();
        }
    }

    /// Input while a window is open. `Some` when the window took the event;
    /// `None` to let it reach what is outside it: the bar (its other pieces,
    /// another capsule, the glass) and the Island's capsule. The window is
    /// hit first, but it never covers the bar, so a press on the bar reaches
    /// it and its switch or close-then-open rules.
    pub(super) fn sheet_input(
        &mut self,
        ev: &InputEvent,
        now: Instant,
        measure: &mut Measure<'_>,
    ) -> Option<Vec<IslandAction>> {
        let anchor = self.sheet_anchor(now)?;
        let frame = self.sheets.frame(&anchor, now)?;
        let rect = frame.rect;
        match *ev {
            InputEvent::FocusLost => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                Some(Vec::new())
            }
            // The Clock page's place picker takes Escape (back to the
            // calendar) and the arrows before the sheet does.
            InputEvent::Key { .. }
                if self.sheets.page() == Some(PageId::CLOCK) && self.place_key(ev) =>
            {
                Some(Vec::new())
            }
            InputEvent::Key {
                keysym,
                pressed: true,
                ..
            } if keysym == XKB_KEY_ESCAPE && !self.sheets.body_takes_escape() => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                Some(Vec::new())
            }
            InputEvent::Key {
                keysym,
                modifiers,
                pressed: true,
                ..
            } if matches!(
                self.sheets.kind(),
                Some(SheetKind::TrayOverflow | SheetKind::Workspaces)
            ) && (keysym == XKB_KEY_MENU || (keysym == XKB_KEY_F10 && modifiers.shift)) =>
            {
                Some(if self.sheets.kind() == Some(SheetKind::Workspaces) {
                    self.workspaces_menu_key(now)
                } else {
                    self.overflow_menu_key(now)
                })
            }
            InputEvent::Key {
                keysym, pressed, ..
            } => {
                if Island::is_delete(keysym) {
                    if !pressed {
                        self.delete_held = false;
                    } else if self.sheets.page() == Some(PageId::CLIPBOARD) {
                        // One press removes one entry; a held key's repeat
                        // needs a release in between.
                        let held = std::mem::replace(&mut self.delete_held, true);
                        return Some(if held {
                            Vec::new()
                        } else {
                            self.delete_key().into_iter().collect()
                        });
                    }
                }
                let outcome = self.sheets.input(ev, &anchor, now, measure);
                Some(self.apply_outcome(outcome, now))
            }
            // A held key's repeat goes to the body, whose fields, sliders and
            // lists take it; Escape, the menu keys and the clipboard page's
            // Delete act on their press only.
            InputEvent::KeyRepeat { .. } => {
                let outcome = self.sheets.input(ev, &anchor, now, measure);
                Some(self.apply_outcome(outcome, now))
            }
            InputEvent::PointerLeave => {
                self.sheets.leave_body(now, measure);
                None
            }
            InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. }
            | InputEvent::Axis { x, y, .. } => {
                let press = matches!(ev, InputEvent::PointerPress { .. });
                // A drag that began on the body keeps the pointer, wherever
                // it goes.
                if !press && self.sheets.body_holds_pointer() {
                    let outcome = self.sheets.input(ev, &anchor, now, measure);
                    return Some(self.apply_outcome(outcome, now));
                }
                // The drop's liquid alone (the swell, the fall, the close's
                // rise) has no window yet: its bulb's box takes nothing.
                let hit = if frame.drawn {
                    geometry::hit(rect, x, y)
                } else {
                    Hit::Outside
                };
                match hit {
                    Hit::Body => {
                        self.pointer_is_the_sheets(now);
                        if let Some(actions) = self
                            .overflow_pointer(ev, &anchor, now)
                            .or_else(|| self.workspaces_pointer(ev, &anchor, now))
                        {
                            return Some(actions);
                        }
                        let outcome = self.sheets.input(ev, &anchor, now, measure);
                        Some(self.apply_outcome(outcome, now))
                    }
                    Hit::Outside => {
                        self.sheets.leave_body(now, measure);
                        // A window still painted as it closes on another
                        // capsule takes nothing and closes nothing.
                        if press && self.sheets.on_leaving(anchor.surface, now, x, y) {
                            return Some(Vec::new());
                        }
                        if press {
                            let on_bar = self.on_bar(x, y, now);
                            let on_island = self.state.rect(now, self.size.0).contains(x, y);
                            if !on_bar && !on_island {
                                self.sheets.drop_queue();
                                self.close_sheet(now);
                                return Some(Vec::new());
                            }
                        }
                        None
                    }
                }
            }
            _ => None,
        }
    }

    /// The pointer is the window's: the bar and the Island's capsule end
    /// their hover.
    fn pointer_is_the_sheets(&mut self, now: Instant) {
        if let Some(tree) = self.bar.as_mut() {
            tree.leave(now);
        }
        self.capsule_input
            .pointer(&mut self.capsule, &InputEvent::PointerLeave, now);
    }

    /// What a body asked after an event: Escape in it closes the sheet; a
    /// session choice closes it too and is the one action that comes out; a
    /// page's node is read as the page reads it.
    fn apply_outcome(&mut self, outcome: BodyOutcome, now: Instant) -> Vec<IslandAction> {
        match outcome {
            BodyOutcome::Keep { .. } => Vec::new(),
            BodyOutcome::Close => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                Vec::new()
            }
            BodyOutcome::Session(action) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Session(action)]
            }
            // The step opened or asks again: the worker checks, and the
            // sheet stays.
            BodyOutcome::UpdatesOpened => {
                vec![IslandAction::CheckUpdates(
                    celestina_shell::updates::Trigger::ListOpened,
                )]
            }
            BodyOutcome::UpdatesRetry => vec![IslandAction::CheckUpdates(
                celestina_shell::updates::Trigger::Retry,
            )],
            BodyOutcome::UpdateInTerminal => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::UpdateInTerminal]
            }
            BodyOutcome::UpdateFlatpakInTerminal => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::UpdateFlatpakInTerminal]
            }
            BodyOutcome::Phone(action) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Phone(action)]
            }
            // The command waits until the window is off the screen
            // (`take_capture`): a capture never shows its own menu.
            BodyOutcome::Capture(action) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                self.capture_due = Some(action);
                Vec::new()
            }
            // Ejecting keeps the sheet (the row shows it under way); opening a
            // folder hands the person over to Siderita and closes it.
            BodyOutcome::Storage(action @ StorageAction::Eject(_)) => {
                vec![IslandAction::Storage(action)]
            }
            BodyOutcome::Storage(action) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Storage(action)]
            }
            BodyOutcome::Peripherals(action) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::Peripherals(action)]
            }
            BodyOutcome::FocusWorkspace(id) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::FocusWorkspace(id)]
            }
            BodyOutcome::FocusWindow(id) => {
                self.sheets.drop_queue();
                self.close_sheet(now);
                vec![IslandAction::FocusWindow(id)]
            }
            BodyOutcome::Kept(act) => self.kept_act(act, now),
            BodyOutcome::Activate { key, keyboard }
                if self.sheets.kind() == Some(SheetKind::TrayOverflow) =>
            {
                self.overflow_row_gesture(key, Gesture::Primary, keyboard, now)
            }
            // A click into the place field puts the caret there; only Enter
            // searches, so the typed name never leaves for a click.
            BodyOutcome::Activate {
                key,
                keyboard: false,
            } if key == super::place_page::field_key() => Vec::new(),
            BodyOutcome::Activate { key, keyboard: _ } => {
                let Some(page) = self.sheets.page() else {
                    return Vec::new();
                };
                self.page_action(page, key, now).into_iter().collect()
            }
            BodyOutcome::TrayMenu(outcome) => self.tray_menu_outcome(outcome, now),
        }
    }
}
