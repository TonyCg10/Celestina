//! The app: the `celestina_wayland::Shell` of the product. It keeps one
//! Island per output on a `celestina-panel` layer surface, the one painter
//! of the process (created on the first frame of any surface, when the GL
//! context exists), the last niri model and the appearance, and routes the
//! workers' messages: the model to every Island, the appearance to the
//! painter and the trees, a verb to the Island of the focused output. It
//! also opens the launcher on its own surface on the output with the keyboard, keeps the
//! desktop index it searches, starts what it launches, records the launch,
//! and runs the switches chosen in it. A change to `shell.json` applies live:
//! the bar's layout is laid out again on the surfaces the Islands have.

mod drop_area;
mod files;
mod kept;

use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use celestina_core::desktop_entry::{DesktopEntry, Locale};
use celestina_lock_proto::StatusLine;
use celestina_paint::{Painter, PixmapId, Rect, TextSystem, Theme};
use celestina_settings::look::Look;
use celestina_settings::shell_file::{BarLayout, Duties, Duty, Location, Settings};
use celestina_settings::{Appearance, Material};
use celestina_shell::live;
use celestina_shell::notifications::{NoticeSource, Notification};
use celestina_shell::phone::PhoneState;
use celestina_shell::session::PowerAction;
use celestina_wayland::{
    Anchoring, FrameCx, InputEvent, KeyboardInteractivity, Layer, LayerSpec, OutputEvent, OutputId,
    OutputInfo, RuntimeCtl, RuntimeError, Sender, Shell, SurfaceCtl, SurfaceId,
};

use crate::notifications::{
    banners::{self, BannerAction, NoticePainter},
    handover::{Answer, Handover, Post},
    island_notice::Level,
};
use crate::{
    access::{
        duty::{AccessDuty, Change as AccessChange, LauncherSlot as AccessLauncherSlot},
        AccessHost, AccessNotice, AccessState,
    },
    bar,
    bubbles::{self, Bubbles, BubblesHandle, BubblesNews},
    capture::{
        ink::{InkLink, InkReply, InkRequest},
        windows::{link::ShotsLink, ShotReply},
    },
    catcher::{self, Catchers},
    clipboard::{
        verbs::ClipboardVerb, worker::ClipboardEvent, ClipboardDuty, ClipboardMessage,
        ClipboardState,
    },
    command::{Presence, Verb},
    connectivity::{self, state::ConnectivityState, ConnectivityHandle, Forwarded},
    energy::{self, EnergyHandle},
    error_chain,
    glance::{self, GlanceHandle},
    island::{
        self,
        live::{
            commands::{Commands, Procfs},
            sources::{self, Ask, Jobs, Privacy, PrivacyAct, Sources},
            LiveInput,
        },
        mission_shots::{ShotOrder, ShotSettle},
        pages::{tray::TrayList, NameOwner},
        Island, IslandAction, Shared,
    },
    keymap::{self, describe::AppNames, Keymaps},
    keyring::{
        duty::{Change as KeyringChange, KeyringDuty, LauncherSlot as KeyringLauncherSlot},
        KeyringState,
    },
    launcher::{self, usage::Usage, Launcher, LauncherAction, Switch},
    lock::{look::LookStore, LockHandle, LockMessage},
    media::{
        control::{route, MediaControl, Routed, Snapshot as MediaSnapshot},
        MediaCommand,
    },
    message::Message,
    nm_secrets::{
        duty::{Change as NmSecretChange, LauncherSlot as NmSecretLauncherSlot, NmSecretDuty},
        NmSecretHost, NmSecretNotice, NmSecretState,
    },
    notifications::pictures::NoticePictures,
    notifications::NotificationsState,
    osd::{
        control::{self, Controls, Opened, Opening},
        surface::{Order, Placement},
        verbs::{self as level_verbs, NoWorkers},
        Suppression,
    },
    overview::{
        self,
        flow::{capture_request, Step},
        slot::{NotAsked, Slot as OverviewSlot},
        Mode as OverviewMode, Overview, OverviewAction,
    },
    peripherals::PeripheralsAction,
    phone::{self, PhoneHandle, PhoneNews},
    pieces::PageId,
    polkit::{
        self,
        duty::{Change, LauncherSlot, PolkitDuty},
        state::Ctx,
        Notice, PolkitState, PromptHost,
    },
    popup_input::SharedPainter,
    providers::{
        audio::AudioCommand,
        calisto::CalistoHandle,
        file_look::Errand,
        magnetita::{CallWord, MagnetitaEvent, MediaKind, PhoneRequest},
        melibea::{BubbleAction, MelibeaEvent},
        niri::{NiriModel, NiriProvider, NiriRequest},
        notifications::{
            NotificationsCommand, NotificationsEvent, NotificationsProvider, ShellNoticeEvent,
        },
        places::{Answer as PlacesAnswer, PlacesProvider},
        restart::{Offer as RestartOffer, RestartEvent, RestartProvider},
        session_restore::SessionRestoreHandle,
        settings::ShellSettings,
        sysmon::SysReading,
        tile_sizes::TileSizes,
        tray::TrayProvider,
        updates::{UpdatesEvent, UpdatesProvider},
        weather::WeatherReading,
    },
    screenshot::{self, CaptureAction, Detached},
    shelf::Kept,
    storage::{StorageHandle, StorageNews},
    tray::{
        arrivals::Arrivals, menu::ShellEntry, ItemId, MenuTree, TrayCommand, TrayEvent, TrayItem,
    },
};

/// The Island's layer-shell namespace.
pub const NAMESPACE: &str = "celestina-panel";
/// The Island's surface as it is created, logical px: the largest page plus
/// its margin. Its regions follow the Island (design §9); it grows only
/// while the workspaces list (CEL-D-027) or a tray window (CEL-D-032) needs
/// the room, and its exclusive zone never changes. It is as wide as the output and as tall as this; the
/// width here stands in until the output says its own.
pub const SURFACE_SIZE: (u32, u32) = (
    island::state::STRIP_W as u32,
    island::state::BASE_SURFACE_H as u32,
);

/// The shape of an Island's surface on an output `logical_w` px wide (0
/// when the output has not said) under `settings`: its anchoring (the whole
/// top edge, the one shape since the cutover), its logical size, and the
/// bar's layout in force.
fn island_shape(settings: &Settings, logical_w: u32) -> (Anchoring, (u32, u32), BarLayout) {
    let width = match logical_w {
        0 => SURFACE_SIZE.0,
        w => w,
    };
    (
        bar::layout::anchoring(),
        (width, SURFACE_SIZE.1),
        settings.bar_layout(),
    )
}

/// What an Island's surface asks the compositor for when it last asked for
/// `asked_h` and wants `wanted_h` (logical px), `width` wide: nothing when
/// they agree or nothing is wanted.
fn island_size_request(asked_h: u32, wanted_h: u32, width: u32) -> Option<(u32, u32)> {
    (wanted_h > 0 && wanted_h != asked_h).then_some((width, wanted_h))
}

/// The Island's layer surface on `output`, of the shape [`island_shape`]
/// gave. Its namespace is the shell's own, and no bus name is involved: the
/// bar has no observable owner, so nothing probes for another bar.
fn island_layer(
    output: OutputId,
    anchor: Anchoring,
    size: (u32, u32),
    exclusive_zone: i32,
) -> LayerSpec {
    LayerSpec {
        output: Some(output),
        namespace: NAMESPACE,
        layer: Layer::Top,
        anchor,
        size,
        exclusive_zone,
        keyboard: KeyboardInteractivity::None,
    }
}

/// What a new `shell.json` asks of the Islands' surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarChange {
    Nothing,
    /// The bar has another layout: each Island lays it out again on the
    /// surface it has.
    Relayout,
}

/// The wall clock, in Unix milliseconds.
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Whether `verb` ends the session (a confirmed log out, reboot or power
/// off), so the session snapshot is written before it is asked for.
fn freezes_session(verb: &Verb) -> bool {
    matches!(
        verb,
        Verb::Session(PowerAction::LogOut | PowerAction::Reboot | PowerAction::PowerOff)
    )
}

fn bar_change(before: &Settings, after: &Settings) -> BarChange {
    if before.bar_layout() == after.bar_layout() {
        BarChange::Nothing
    } else {
        BarChange::Relayout
    }
}

/// Gives `island` the media state in `snapshot`; whether a frame is worth
/// drawing.
fn media_island(island: &mut Island, painter: &mut Painter, snapshot: &MediaSnapshot) -> bool {
    let mut draw = island.set_media(
        painter,
        snapshot.on,
        &snapshot.players,
        snapshot.active.as_deref(),
    );
    draw |= island.set_media_unavailable(snapshot.unavailable);
    // An Island that already holds a cover for the same art ignores it: only
    // a changed `art_url` (or a new Island) uploads.
    for (bus_name, art_url, cover) in &snapshot.covers {
        draw |= island.set_media_cover(painter, bus_name, art_url, Some(cover));
    }
    draw
}

/// The ones among the apps that `arrived` in the tray's `items` that the bar
/// hides (`hidden`, `bar.tray_hidden`): the ones its chevron peeks.
fn hidden_arrivals(arrived: Vec<ItemId>, items: &[TrayItem], hidden: &[String]) -> Vec<ItemId> {
    arrived
        .into_iter()
        .filter(|id| {
            items
                .iter()
                .any(|i| i.id == *id && hidden.contains(&i.sni_id))
        })
        .collect()
}

/// One output's Island and its surface.
#[derive(Debug)]
struct Slot {
    output: OutputId,
    surface: SurfaceId,
    island: Island,
    /// The height last asked of the compositor for the surface, logical
    /// px; its catcher starts under it.
    asked_h: u32,
}

impl Slot {
    /// Asks the compositor for the height the Island wants at `now`, when
    /// it is not the one last asked. Whether a new height was asked.
    fn ask_height(&mut self, now: Instant, ctl: &mut SurfaceCtl<'_>) -> bool {
        let wanted = self.island.surface_height(now);
        let Some(size) = island_size_request(self.asked_h, wanted, self.island.width()) else {
            return false;
        };
        tracing::debug!(
            surface = self.surface.0,
            height = size.1,
            "island: surface height asked"
        );
        ctl.set_layer_size(size);
        self.asked_h = size.1;
        true
    }
}

/// The Islands by output and surface.
#[derive(Debug, Default)]
pub struct Islands {
    slots: Vec<Slot>,
}

impl Islands {
    pub fn add(&mut self, output: OutputId, surface: SurfaceId, island: Island) {
        self.slots.push(Slot {
            output,
            surface,
            island,
            asked_h: SURFACE_SIZE.1,
        });
    }

    /// Gives every Island `layout`; their surfaces stay as they are.
    fn set_bar(&mut self, layout: &BarLayout) {
        for slot in &mut self.slots {
            slot.island.set_bar(layout);
        }
    }

    /// Drops the Islands of `output` (its surfaces are already gone);
    /// returns their surfaces.
    pub fn remove_output(&mut self, output: OutputId) -> Vec<SurfaceId> {
        let gone: Vec<SurfaceId> = self
            .slots
            .iter()
            .filter(|s| s.output == output)
            .map(|s| s.surface)
            .collect();
        self.slots.retain(|s| s.output != output);
        gone
    }

    /// `output`'s Islands are going: each leaves the step it shows, and a
    /// pairing question it held is left for [`Islands::take_openings`] to
    /// cancel. Call it before [`Islands::remove_output`].
    pub fn leave_for_removal(&mut self, output: OutputId) {
        for slot in self.slots.iter_mut().filter(|s| s.output == output) {
            slot.island.leave_for_removal();
        }
    }

    /// `output`'s Islands are going: whether one of them held the server's
    /// clock for its card, which must then let go. Call it before
    /// [`Islands::remove_output`]; told once.
    pub fn release_card_holds(&mut self, output: OutputId) -> bool {
        let mut held = false;
        for slot in self.slots.iter_mut().filter(|s| s.output == output) {
            held |= slot.island.release_card_hold();
        }
        held
    }

    /// Closes the level sheets of `output`'s Islands, flushing what their
    /// throttles hold. Their surfaces may be gone already: no surface is
    /// touched.
    pub fn close_level_sheets(&mut self, output: OutputId) {
        for slot in self.slots.iter_mut().filter(|s| s.output == output) {
            slot.island.close_level_sheet_now();
        }
    }

    /// Gives the tray icons of `output`'s Islands back to `painter`.
    pub fn release_icons(&mut self, output: OutputId, painter: &mut Painter) {
        for slot in self.slots.iter_mut().filter(|s| s.output == output) {
            slot.island.release_icons(painter);
        }
    }

    /// The capture actions whose menu is off the screen now, in Island order.
    pub fn take_captures(&mut self, now: Instant) -> Vec<CaptureAction> {
        self.slots
            .iter_mut()
            .filter_map(|slot| slot.island.take_capture(now))
            .collect()
    }

    /// Gives up every capture that still waits for its menu to leave.
    pub fn drop_captures(&mut self) {
        for slot in &mut self.slots {
            slot.island.drop_capture();
        }
    }

    /// The window-shot orders every Island has queued, in Island order.
    pub fn take_shot_orders(&mut self) -> Vec<ShotOrder> {
        self.slots
            .iter_mut()
            .flat_map(|slot| slot.island.take_shot_orders())
            .collect()
    }

    /// Hands `reply` to the Island that waits for its opening; the surface
    /// to redraw, or `None` when no Island does and the reply is dropped.
    pub fn window_shot(&mut self, reply: ShotReply) -> Option<SurfaceId> {
        let slot = self
            .slots
            .iter_mut()
            .find(|s| s.island.wants_shot(reply.opening))?;
        slot.island.window_shot(reply).then_some(slot.surface)
    }

    /// The captures the menus that just opened need for their ink.
    pub fn take_ink_requests(&mut self) -> Vec<InkRequest> {
        self.slots
            .iter_mut()
            .filter_map(|slot| slot.island.take_ink_request())
            .collect()
    }

    /// Hands `reply` to the Island whose opening awaits it; the surface to
    /// redraw, or `None` when none does and the reply is dropped.
    pub fn menu_ink(&mut self, reply: &InkReply, shadow: f32) -> Option<SurfaceId> {
        self.slots
            .iter_mut()
            .find_map(|slot| slot.island.menu_ink(reply, shadow).then_some(slot.surface))
    }

    /// Every Island's part of the pictures that needs no frame
    /// ([`Island::settle_window_shots`]): the textures to free, and the
    /// earliest time to settle again.
    pub fn settle_window_shots(&mut self, now: Instant) -> ShotSettle {
        let mut all = ShotSettle::default();
        for slot in &mut self.slots {
            let settled = slot.island.settle_window_shots(now);
            all.freed.extend(settled.freed);
            all.due = match (all.due, settled.due) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        all
    }

    /// A lock: every Island forgets its window pictures; the textures are
    /// the caller's to free.
    pub fn drop_window_shots(&mut self, now: Instant) -> Vec<PixmapId> {
        self.slots
            .iter_mut()
            .flat_map(|slot| slot.island.drop_window_shots(now))
            .collect()
    }

    /// `output` is going: its Islands forget their window pictures; the
    /// textures are the caller's to free. Call it before
    /// [`Islands::remove_output`].
    pub fn drop_output_window_shots(&mut self, output: OutputId, now: Instant) -> Vec<PixmapId> {
        self.slots
            .iter_mut()
            .filter(|s| s.output == output)
            .flat_map(|slot| slot.island.drop_window_shots(now))
            .collect()
    }

    /// Asks for the height the Island on `surface` wants at `now`
    /// ([`Slot::ask_height`]); whether a new height was asked.
    fn ask_height(&mut self, surface: SurfaceId, now: Instant, ctl: &mut SurfaceCtl<'_>) -> bool {
        self.slots
            .iter_mut()
            .find(|s| s.surface == surface)
            .is_some_and(|s| s.ask_height(now, ctl))
    }

    /// The height last asked for the surface of the Island on `surface`;
    /// the created height for an unknown one.
    #[must_use]
    pub fn asked_h(&self, surface: SurfaceId) -> u32 {
        self.slots
            .iter()
            .find(|s| s.surface == surface)
            .map_or(SURFACE_SIZE.1, |s| s.asked_h)
    }

    /// `output`'s logical height changed: its Islands grow into it.
    fn set_output_height(&mut self, output: OutputId, logical_h: u32) {
        for slot in self.slots.iter_mut().filter(|s| s.output == output) {
            slot.island.set_output_height(logical_h);
        }
    }

    pub fn get_mut(&mut self, surface: SurfaceId) -> Option<&mut Island> {
        self.slots
            .iter_mut()
            .find(|s| s.surface == surface)
            .map(|s| &mut s.island)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The surface a verb goes to: the Island holding the keyboard, else
    /// the Island of the output niri has focused, else the first.
    #[must_use]
    pub fn target(
        &self,
        keyboard: Option<SurfaceId>,
        focused_output: Option<&str>,
    ) -> Option<SurfaceId> {
        keyboard
            .filter(|k| self.slots.iter().any(|s| s.surface == *k))
            .or_else(|| {
                let name = focused_output?;
                self.slots
                    .iter()
                    .find(|s| s.island.output() == name)
                    .map(|s| s.surface)
            })
            .or_else(|| self.slots.first().map(|s| s.surface))
    }

    /// The output of the Island on `surface`.
    #[must_use]
    pub fn output_of(&self, surface: SurfaceId) -> Option<OutputId> {
        self.slots
            .iter()
            .find(|s| s.surface == surface)
            .map(|s| s.output)
    }

    /// The Island's exclusive zone on `output`: where the bar ends. 0 with no
    /// Island.
    #[must_use]
    pub fn bar_top(&self, output: OutputId) -> f32 {
        self.island_of(output)
            .map_or(0.0, |island| island.exclusive_zone() as f32)
    }

    /// The surface of `output`'s Island.
    #[must_use]
    pub fn surface_on(&self, output: OutputId) -> Option<SurfaceId> {
        self.slots
            .iter()
            .find(|s| s.output == output)
            .map(|s| s.surface)
    }

    fn iter(&self) -> impl Iterator<Item = &Slot> {
        self.slots.iter()
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut Slot> {
        self.slots.iter_mut()
    }

    /// The output the banners go to: niri's focused output when an Island
    /// is on it, else the first Island's.
    #[must_use]
    pub fn banner_output(&self, focused_output: Option<&str>) -> Option<OutputId> {
        focused_output
            .and_then(|name| self.slots.iter().find(|s| s.island.output() == name))
            .or_else(|| self.slots.first())
            .map(|s| s.output)
    }

    /// The surfaces to redraw when what every Island shows changed: all but
    /// the one on `covered`, the output whose capsule a notices surface is
    /// about to lend or return, and whose redraw then carries the change.
    fn redraw_targets(&self, covered: Option<OutputId>) -> Vec<SurfaceId> {
        self.slots
            .iter()
            .filter(|s| Some(s.output) != covered)
            .map(|s| s.surface)
            .collect()
    }

    /// `output`'s Island.
    fn island_of(&self, output: OutputId) -> Option<&Island> {
        self.slots
            .iter()
            .find(|s| s.output == output)
            .map(|s| &s.island)
    }

    fn island_of_mut(&mut self, output: OutputId) -> Option<&mut Island> {
        self.slots
            .iter_mut()
            .find(|s| s.output == output)
            .map(|s| &mut s.island)
    }

    /// The Island that shows the minimized windows, or will once what it
    /// shows has closed.
    fn kept_open(&self) -> Option<SurfaceId> {
        let open = self.slots.iter().find(|slot| slot.island.kept_open());
        open.map(|slot| slot.surface)
    }

    /// Lends `output`'s capsule to the notices surface, or takes it back;
    /// whether an Island is there.
    fn lend(&mut self, output: OutputId, lent: bool) -> bool {
        match self.slots.iter_mut().find(|s| s.output == output) {
            Some(slot) => {
                slot.island.lend_capsule(lent);
                true
            }
            None => false,
        }
    }

    /// Does what the hand-over answered on `output`. Returns whether its
    /// panel is to be redrawn and whether the release is to be posted for
    /// the next loop turn.
    fn answer(&mut self, answer: Answer, output: OutputId) -> (bool, bool) {
        match answer {
            Answer::Lend => (self.lend(output, true), false),
            Answer::Return => (self.lend(output, false), true),
            Answer::Nothing => (false, false),
        }
    }

    /// A notices surface on `output` goes for another reason (the focus
    /// moved): the panel takes the capsule back if it was lent. Whether the
    /// panel is to be redrawn.
    fn retire(&mut self, handover: &mut Handover, output: OutputId) -> bool {
        handover.retire() && self.lend(output, false)
    }

    /// Where the notices and the pages are at `now`, for the display's choice
    /// of output and position: a page is there while it is open or still
    /// shrinking back to the capsule.
    fn placement(&self, notices: Option<OutputId>, now: std::time::Instant) -> Placement {
        Placement {
            notices,
            pages: self.pages_out(now),
        }
    }

    /// Whether `output`'s Island has its page open.
    fn page_open_on(&self, output: OutputId) -> bool {
        self.island_of(output).is_some_and(Island::page_open)
    }

    /// Whether `output`'s Island page is open or still closing at `now`.
    fn page_out_on(&self, output: OutputId, now: std::time::Instant) -> bool {
        self.island_of(output).is_some_and(|i| i.page_out(now))
    }

    /// What the Islands ask of the app with no input to return it with
    /// ([`Island::take_pending`]): the scan a page opened for, and the
    /// answers that cancel the pairing steps left. In Island order.
    fn take_openings(&mut self) -> Vec<IslandAction> {
        self.slots
            .iter_mut()
            .flat_map(|slot| slot.island.take_pending())
            .collect()
    }

    /// The outputs whose Island page is open or still closing at `now`.
    fn pages_out(&self, now: std::time::Instant) -> Vec<OutputId> {
        self.slots
            .iter()
            .filter(|s| s.island.page_out(now))
            .map(|s| s.output)
            .collect()
    }

    /// Routes the newest toast (§5.5): when the page of `wanted`'s Island is
    /// open, that Island takes it as a card and the others hold none;
    /// otherwise no Island holds one and the notices surface shows it.
    fn route_notice(
        &mut self,
        wanted: Option<OutputId>,
        toast: Option<&Notification>,
        now: std::time::Instant,
    ) -> NoticeRoute {
        let carded = toast.is_some() && wanted.is_some_and(|o| self.page_open_on(o));
        let mut redraw = Vec::new();
        for slot in &mut self.slots {
            let mine = if carded && Some(slot.output) == wanted {
                toast.cloned()
            } else {
                None
            };
            if slot.island.set_notice(mine, now) {
                redraw.push(slot.surface);
            }
        }
        NoticeRoute { carded, redraw }
    }

    /// Whether an Island holds a notice as a card.
    fn any_notice(&self) -> bool {
        self.slots.iter().any(|s| s.island.has_notice())
    }

    /// What each Island wants the server's clock to do for its card now
    /// (`true` holds it, `false` lets it go).
    fn take_card_holds(&mut self) -> Vec<bool> {
        self.slots
            .iter_mut()
            .filter_map(|slot| slot.island.take_card_hold())
            .collect()
    }

    /// The surface of `output`'s Island.
    fn surface_of(&self, output: OutputId) -> Option<SurfaceId> {
        self.slots
            .iter()
            .find(|s| s.output == output)
            .map(|s| s.surface)
    }
}

/// Where the newest toast went.
#[derive(Debug)]
struct NoticeRoute {
    /// The banner output's Island took it as a card: no surface.
    carded: bool,
    /// The panels whose notice changed.
    redraw: Vec<SurfaceId>,
}

/// The notices' surface, the output it is on, what it paints and where the
/// Island's capsule is.
#[derive(Debug)]
struct BannerSurface {
    output: OutputId,
    surface: SurfaceId,
    notice: NoticePainter,
    handover: Handover,
}

/// The output niri's focused workspace is on.
fn focused_output(model: Option<&NiriModel>) -> Option<&str> {
    model?
        .workspaces
        .iter()
        .find(|w| w.is_focused)
        .and_then(|w| w.output.as_deref())
}

/// The captive portal's login page, as the app's own connectivity state
/// holds it: only while NetworkManager says a portal stands in the way and
/// names a page.
fn portal_page(state: &ConnectivityState) -> Option<&str> {
    let section = state.network().ready().copied()?;
    let behind = section.connectivity() == celestina_shell::connectivity::Connectivity::Portal;
    section.portal_uri().filter(|uri| behind && !uri.is_empty())
}

/// `owners` with the notifications holder replaced by `holder`; the tray's
/// is kept.
fn with_notifications_owner(owners: &NameOwner, holder: Option<&str>) -> NameOwner {
    NameOwner {
        notifications: holder.map(str::to_owned),
        tray: owners.tray.clone(),
    }
}

/// A tray menu asked for and not yet delivered: the Island whose window
/// waits for it once the host answers.
#[derive(Debug)]
struct PendingMenu {
    surface: SurfaceId,
    item: ItemId,
    /// When an empty menu stops waiting for its late layout; set by the
    /// first empty one.
    until: Option<Instant>,
}

/// Magnetita's program, its window app id and its desktop id, which the
/// application index keeps with the `.desktop` suffix (PHONE-BAR-1).
const MAGNETITA: &str = "magnetita";
const MAGNETITA_ID: &str = "org.celestina.Magnetita";
const MAGNETITA_DESKTOP: &str = "org.celestina.Magnetita.desktop";

/// Turmalina's window app id and its desktop id (TUR-1).
const TURMALINA_ID: &str = "org.celestina.Turmalina";
const TURMALINA_DESKTOP: &str = "org.celestina.Turmalina.desktop";

/// How long an empty menu root waits for the `LayoutUpdated` that fills it.
const MENU_LATE_LAYOUT: Duration = Duration::from_millis(500);

/// What a menu from the host means for the request waiting for it.
#[derive(Debug)]
enum Pending {
    /// Nobody asked for it, or the item is not the one asked for.
    Unasked,
    /// The request, to open the menu now.
    Open(PendingMenu),
    /// The root is empty: the request stays, for this much longer.
    Wait(Duration),
    /// The root stayed empty past its wait: the request is dropped.
    GiveUp(PendingMenu),
}

impl Pending {
    /// What a menu of `item` that is `empty` or not does to `pending`,
    /// at `now`. An empty root keeps the request for [`MENU_LATE_LAYOUT`]
    /// from the first empty one, so one `LayoutUpdated` can fill it.
    fn of(pending: &mut Option<PendingMenu>, item: &ItemId, empty: bool, now: Instant) -> Pending {
        if pending.as_ref().is_none_or(|p| p.item != *item) {
            return Pending::Unasked;
        }
        if !empty {
            return pending.take().map_or(Pending::Unasked, Pending::Open);
        }
        let Some(request) = pending.as_mut() else {
            return Pending::Unasked;
        };
        let until = *request.until.get_or_insert(now + MENU_LATE_LAYOUT);
        match until.checked_duration_since(now).filter(|d| !d.is_zero()) {
            Some(left) => Pending::Wait(left),
            None => pending.take().map_or(Pending::Unasked, Pending::GiveUp),
        }
    }

    /// Puts `request` in `pending`. The request it replaces whose own window
    /// still waits on its item (`held` is every window that holds a tray
    /// menu: another output's Island) is handed back, for the caller to
    /// answer with the shell's entry or a failure, as nothing else will. One
    /// whose window let go of its item needs no answer: [`App::sync_tray_menus`]
    /// closes the item.
    fn replace(
        pending: &mut Option<PendingMenu>,
        request: PendingMenu,
        held: &[(SurfaceId, ItemId)],
    ) -> Option<PendingMenu> {
        let same = pending
            .as_ref()
            .is_some_and(|old| old.surface == request.surface && old.item == request.item);
        let old = pending.replace(request)?;
        let waits = Pending::still_waits(held, old.surface, &old.item);
        (!same && waits).then_some(old)
    }

    /// Whether the window `surface` still holds `item`'s menu (`held` is
    /// every window that holds a tray menu): a window of another surface
    /// holding the same item does not wait for this request.
    fn still_waits(held: &[(SurfaceId, ItemId)], surface: SurfaceId, item: &ItemId) -> bool {
        held.iter().any(|(s, i)| *s == surface && i == item)
    }

    /// The item of the request that waited past its time, left in `pending`
    /// until the host's `NoMenu` message takes it.
    fn due(pending: &Option<PendingMenu>, now: Instant) -> Option<ItemId> {
        pending
            .as_ref()
            .filter(|p| p.until.is_some_and(|until| until <= now))
            .map(|p| p.item.clone())
    }

    /// Forgets the request when its own window no longer holds its item
    /// (`held` is every window that holds a tray menu; another window holding
    /// the same item does not answer for it): its menu, if it still comes, is
    /// nobody's. Whether it was dropped.
    fn forget_unheld(pending: &mut Option<PendingMenu>, held: &[(SurfaceId, ItemId)]) -> bool {
        pending
            .take_if(|p| !Pending::still_waits(held, p.surface, &p.item))
            .is_some()
    }
}

/// The items of `before` that no surface of `after` holds any more: the tray
/// menus whose window is gone, in `before`'s order and each once. The app
/// tells the host to stop following each of them.
fn closed_tray_menus(before: &[(SurfaceId, ItemId)], after: &[(SurfaceId, ItemId)]) -> Vec<ItemId> {
    let mut closed: Vec<ItemId> = Vec::new();
    for (_, item) in before {
        let held = after.iter().any(|(_, kept)| kept == item);
        if !held && !closed.contains(item) {
            closed.push(item.clone());
        }
    }
    closed
}

/// Writes `bar.tray_hidden` for the shell's `entry` on the item whose `Id`
/// is `sni_id`: hiding appends it once, showing removes it. Whether the
/// list changed.
fn apply_shell_entry(
    settings: &mut ShellSettings,
    sni_id: &str,
    entry: ShellEntry,
) -> Result<bool, crate::providers::settings::ShellSettingsError> {
    settings.set_tray_hidden(sni_id, entry == ShellEntry::Hide)
}

/// The product's `Shell`.
pub struct App {
    islands: Islands,
    /// The fonts, until the painter takes them on the first frame.
    fonts: Option<TextSystem>,
    /// The one painter, shared with the popups.
    painter: Option<SharedPainter>,
    appearance: Appearance,
    /// The liquid material the theme is built from, followed live.
    material: Material,
    /// The shell's own settings (do-not-disturb, the bar's layout and the
    /// duties), kept in step with the file by its follower.
    settings: ShellSettings,
    model: Option<NiriModel>,
    /// The active binding mode of the author's niri; `None` when there is
    /// none (CEL-D-033).
    binding_mode: Option<String>,
    /// The keymap dot of each output while a binding mode is active
    /// (CEL-D-033).
    keymaps: Keymaps,
    /// The reader of the keymap's binds started last, kept until the next.
    keymap_reader: Option<crate::providers::Worker>,
    /// Who holds the bus names the Notifications and Tray pages depend on;
    /// nobody until the owner detection of CEL-1-F / CEL-1-G fills it.
    owners: NameOwner,
    /// The Island surface holding the keyboard.
    keyboard: Option<SurfaceId>,
    /// The compositor's request queue, set once the provider runs.
    niri: Rc<OnceCell<NiriProvider>>,
    /// The open launcher, if any.
    launcher: Option<Launcher>,
    /// Where a dropped launcher leaves its thumbnail textures; they are
    /// freed with the other dead textures.
    launcher_textures: launcher::TextureBin,
    /// The session's applications, from the desktop index's worker.
    index: Vec<DesktopEntry>,
    /// Their names as a binding's row calls them, made once per index.
    app_names: AppNames,
    /// The notifications' pictures, as textures.
    notice_pictures: NoticePictures,
    /// The applications launched last, which the ranking lifts.
    usage: Usage,
    /// The loop's own sender, set once the loop runs: the launcher's close
    /// is posted through it (see [`Message::LauncherClosed`]), and so is a
    /// banner's click asking for the page (see
    /// [`Message::OpenNotificationsPage`]), because an input handler
    /// controls only its own surface.
    sender: Rc<OnceCell<Sender<Message>>>,
    /// The notification server's latest snapshot, holder and queue.
    notifications: NotificationsState,
    /// The notices' surface, while the Island shows a notice (or is still
    /// shrinking back from one).
    banners: Option<BannerSurface>,
    /// The level the display last ordered on the Island, until it leaves:
    /// a notices surface made later (or on another output) starts with it.
    island_level: Option<Level>,
    /// Surfaces of notices that left an output whose focus moved: their
    /// capsule is back on the panel and they go on the next loop turn.
    banners_retiring: Vec<SurfaceId>,
    /// The outputs whose Island page was open when the notices last looked.
    pages_seen: Vec<OutputId>,
    /// The catchers under the Islands that show something (CEL-D-003).
    catchers: Catchers,
    /// The windows kept minimized, and their thumbnails while open
    /// (CEL-D-049).
    kept: Kept,
    /// The last tile size niri had for each window, which gives a minimized
    /// one its proportion.
    tile_sizes: TileSizes,
    /// Why the run stopped on a failure, for the binary to report.
    fatal: Rc<OnceCell<String>>,
    refusal_logged: bool,
    /// When to tell Melibea the bar is up (CEL-D-040).
    veil_in: VeilInGate,
    metrics: bool,
    /// The tray host's command queue, set once the host runs.
    tray: Rc<OnceCell<TrayProvider>>,
    /// The tray's items, shared by every Island.
    tray_items: TrayList,
    /// Which apps arrived in the tray's list (CEL-D-034).
    tray_arrivals: Arrivals,
    /// The menu the last gesture asked for, until the host answers.
    pending_menu: Option<PendingMenu>,
    /// The tray menus held by an Island's window as of the last
    /// [`App::sync_tray_menus`]: what it compares with to find the ones that
    /// closed.
    tray_menus_held: Vec<(SurfaceId, ItemId)>,
    tray_refusal_logged: bool,
    /// The wallpaper duty: its surfaces, textures and requests.
    wallpapers: crate::wallpaper::surface::Wallpapers,
    /// The energy duties' workers, set once the loop runs.
    energy: Rc<OnceCell<EnergyHandle>>,
    /// The `polkit` duty (CEL-2-I): nothing while off, the agent and the
    /// prompt state while on.
    polkit: PolkitDuty,
    /// The `keyring` duty (CEL-I-047): nothing while off, the prompter's
    /// worker and the card's state while on.
    keyring: KeyringDuty,
    /// The `access` duty (CEL-I-071): nothing while off, the portal
    /// backend's worker and the card's state while on.
    access: AccessDuty,
    /// The `nm_secrets` duty (CEL-I-072): nothing while off, the secret
    /// agent's worker and the card's state while on.
    nm_secrets: NmSecretDuty,
    /// The notices of windows that stopped answering (CEL-I-045).
    unresponsive: crate::unresponsive::UnresponsiveNotices,
    /// The session lock's side of the shell, set once the loop runs.
    lock: Rc<OnceCell<LockHandle>>,
    /// The look the lock worker starts the next lock with.
    lock_look: LookStore,
    /// The glance workers (system monitor, weather), set once the loop runs.
    glance: Rc<OnceCell<GlanceHandle>>,
    /// The place search worker, set once the loop runs.
    places: Rc<OnceCell<PlacesProvider>>,
    /// The system monitor's newest reading, while its worker runs.
    sysmon: Option<SysReading>,
    /// The weather's reading, while its worker runs.
    weather: Option<WeatherReading>,
    /// The live activities every Island shows (CEL-D-049).
    live: Vec<celestina_shell::live::Activity>,
    /// Since when each live notification runs, and when the next one has run
    /// long enough to be shown.
    live_jobs: Jobs,
    /// The long terminal commands the zsh hook tells of.
    live_commands: Commands,
    live_due: Option<std::time::Instant>,
    /// The restart a new kernel asks for, as its worker last said
    /// (CEL-D-050); the worker's handle is set once the loop runs.
    restart_offer: Option<RestartOffer>,
    restart_provider: Rc<OnceCell<RestartProvider>>,
    /// Calisto's scan and camera (CEL-D-050), set once the loop runs.
    calisto: Rc<OnceCell<CalistoHandle>>,
    /// The applications recording an input device, while the audio worker
    /// runs.
    captures: Vec<celestina_shell::audio::Capture>,
    /// The microphone and screen share dots.
    privacy: Privacy,
    /// Whether this shell's lock covers the session: the Islands then draw no
    /// live activity.
    session_locked: bool,
    /// Where each Island takes a dropped window, as niri was told (CEL-D-050).
    drop_areas: drop_area::DropAreas,
    /// The urgent windows whose attention was put away.
    dismissed: sources::Dismissed,
    /// The files kept on the Island.
    file_tray: files::Tray,
    /// The updates worker (CEL-I-043), set once the loop runs.
    updates_provider: Rc<OnceCell<UpdatesProvider>>,
    /// The updates worker found no `paru`; until it says so, `paru` is assumed.
    paru_missing: bool,
    /// Whether the updates worker is running a check, as it last said
    /// ([`UpdatesEvent::Checking`]); the updates step shows it as busy.
    updates_checking: bool,
    /// The pending updates as the worker last published them; empty while
    /// none was published or `checkupdates` is not there.
    updates: celestina_shell::updates::Snapshot,
    /// Turmalina's peripherals as the worker last read them; empty while
    /// its daemon is absent (TUR-1).
    peripherals: Vec<crate::peripherals::Peripheral>,
    /// The clipboard duty's worker, set once the loop runs.
    clipboard: Rc<OnceCell<ClipboardDuty>>,
    /// The latest rows the clipboard worker published: previews only, empty
    /// while the duty is off.
    clipboard_state: ClipboardState,
    /// What the connectivity workers last said, and the requests in flight;
    /// every Island gets a copy when it changes.
    connectivity: ConnectivityState,
    /// The connectivity workers, put in once the loop runs and taken out by
    /// the binary at exit to be joined.
    connectivity_handle: Rc<RefCell<Option<ConnectivityHandle>>>,
    /// The Bluetooth ask an agent waits on, and what a locked session
    /// refused.
    asks: connectivity::asks::Asks,
    /// The files whose "received" notice is up.
    received: connectivity::received::Received,
    /// The on-screen display duty: its surface and its readings.
    osds: crate::osd::surface::Osds,
    /// The audio and brightness readings the bar's pieces show, and the
    /// level sheet that is open.
    controls: Controls,
    /// The phone duty's worker, set once the loop runs (CEL-2-J).
    phone: Rc<OnceCell<PhoneHandle>>,
    /// The phone as the last accepted news shows it.
    phone_state: PhoneState,
    /// The removable storage duty's worker, set once the loop runs
    /// (CEL-I-044).
    storage: Rc<OnceCell<StorageHandle>>,
    /// The devices, their usage and their notices.
    storage_flow: crate::storage::Flow,
    /// The bubbles duty's worker, set once the loop runs (CEL-2-J).
    bubbles: Rc<OnceCell<BubblesHandle>>,
    /// The minimised windows as the last accepted news shows them.
    bubbles_state: Bubbles,
    /// The close requests Melibea took and has not settled (no second Delete
    /// for the same window meanwhile).
    bubble_closes: bubbles::PendingCloses,
    /// The media duty's worker and the state it published, set once the loop runs.
    media: Rc<OnceCell<MediaControl>>,
    /// The recording watcher's command queue, once the loop runs.
    recording: Rc<OnceCell<crate::recording::RecordingHandle>>,
    /// What Selenita last published of its recording.
    recording_state: crate::recording::Published,
    /// The session restore's worker, set once the loop runs (CEL-I-046).
    session_restore: Rc<OnceCell<SessionRestoreHandle>>,
    /// The media state in force was not given to the Islands (the painter
    /// was in use): the next event or frame gives it.
    media_dirty: bool,
    /// The overview: its state machine, panel and short-lived workers.
    overview: OverviewSlot,
    /// The outputs as the compositor last described them, for the capture
    /// request and the overview's output name.
    outputs: Vec<OutputInfo>,
    /// The window-shot worker of the mini mission control, started at the
    /// first order for it (CEL-D-023).
    shots: ShotsLink,
    /// The capture an opening menu's ink waits for.
    ink: InkLink,
    /// Window-picture textures that wait for the painter to be free.
    dead_textures: Vec<PixmapId>,
    /// The timer that settles the window pictures again, and when it is due:
    /// a menu holding some has left the screen, or a kept window's thumbnail has
    /// faded. A surface that gets no frame would keep them otherwise.
    shot_timer: Option<(Instant, crate::providers::Worker)>,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("islands", &self.islands.len())
            .field("painter", &self.painter.is_some())
            .field("appearance", &self.appearance)
            .finish_non_exhaustive()
    }
}

impl App {
    /// The app before any output: `fonts` for the painter, the appearance
    /// and the shell's settings read at start, the slots the niri provider
    /// and the notification worker's handle are put in once they run,
    /// the slot the app writes why it stopped the run into, and whether
    /// `--metrics` asked for the atlas's occupancy at exit.
    #[must_use]
    pub fn new(
        fonts: TextSystem,
        appearance: Appearance,
        settings: ShellSettings,
        niri: Rc<OnceCell<NiriProvider>>,
        notifications: Rc<OnceCell<NotificationsProvider>>,
        fatal: Rc<OnceCell<String>>,
        metrics: bool,
    ) -> App {
        App {
            islands: Islands::default(),
            fonts: Some(fonts),
            painter: None,
            appearance,
            material: celestina_settings::load_material(),
            settings,
            model: None,
            binding_mode: None,
            keymaps: Keymaps::default(),
            keymap_reader: None,
            owners: NameOwner::default(),
            keyboard: None,
            niri,
            launcher: None,
            launcher_textures: launcher::TextureBin::default(),
            index: Vec::new(),
            app_names: AppNames::default(),
            notice_pictures: NoticePictures::default(),
            usage: Usage::default(),
            sender: Rc::new(OnceCell::new()),
            notifications: NotificationsState::new(notifications),
            banners: None,
            island_level: None,
            banners_retiring: Vec::new(),
            pages_seen: Vec::new(),
            catchers: Catchers::default(),
            kept: Kept::default(),
            tile_sizes: TileSizes::default(),
            fatal,
            refusal_logged: false,
            veil_in: VeilInGate::default(),
            metrics,
            tray: Rc::new(OnceCell::new()),
            tray_items: TrayList::default(),
            tray_arrivals: Arrivals::default(),
            pending_menu: None,
            tray_menus_held: Vec::new(),
            tray_refusal_logged: false,
            wallpapers: crate::wallpaper::surface::Wallpapers::default(),
            energy: Rc::new(OnceCell::new()),
            polkit: PolkitDuty::new(Rc::new(OnceCell::new())),
            keyring: KeyringDuty::new(Rc::new(OnceCell::new())),
            access: AccessDuty::new(Rc::new(OnceCell::new())),
            nm_secrets: NmSecretDuty::new(Rc::new(OnceCell::new())),
            unresponsive: crate::unresponsive::UnresponsiveNotices::new(Rc::new(OnceCell::new())),
            lock: Rc::new(OnceCell::new()),
            lock_look: LookStore::default(),
            glance: Rc::new(OnceCell::new()),
            places: Rc::new(OnceCell::new()),
            sysmon: None,
            weather: None,
            live: Vec::new(),
            live_jobs: Jobs::default(),
            live_commands: Commands::default(),
            live_due: None,
            restart_offer: None,
            restart_provider: Rc::new(OnceCell::new()),
            calisto: Rc::new(OnceCell::new()),
            captures: Vec::new(),
            privacy: Privacy::default(),
            session_locked: false,
            drop_areas: drop_area::DropAreas::default(),
            dismissed: sources::Dismissed::default(),
            file_tray: files::Tray::default(),
            updates_provider: Rc::new(OnceCell::new()),
            paru_missing: false,
            updates_checking: false,
            updates: celestina_shell::updates::Snapshot::default(),
            peripherals: Vec::new(),
            clipboard: Rc::new(OnceCell::new()),
            clipboard_state: ClipboardState::default(),
            connectivity: ConnectivityState::default(),
            connectivity_handle: Rc::new(RefCell::new(None)),
            asks: connectivity::asks::Asks::default(),
            received: connectivity::received::Received::default(),
            // A quiet placeholder (every duty off) until `with_osd` brings
            // the runtime and the settings in force: nothing is shown on a
            // duty the settings have not confirmed.
            osds: crate::osd::surface::Osds::new(
                Rc::new(OnceCell::new()),
                &Settings {
                    duties: Duties::all_off(),
                    ..Settings::default()
                },
                &Theme::dark(),
            ),
            controls: Controls::new(),
            phone: Rc::new(OnceCell::new()),
            phone_state: PhoneState::Absent,
            storage: Rc::new(OnceCell::new()),
            storage_flow: crate::storage::Flow::default(),
            bubbles: Rc::new(OnceCell::new()),
            bubbles_state: Bubbles::default(),
            bubble_closes: bubbles::PendingCloses::default(),
            media: Rc::new(OnceCell::new()),
            recording: Rc::new(OnceCell::new()),
            recording_state: crate::recording::Published::default(),
            session_restore: Rc::new(OnceCell::new()),
            media_dirty: false,
            overview: OverviewSlot::default(),
            outputs: Vec::new(),
            shots: ShotsLink::default(),
            ink: InkLink::default(),
            dead_textures: Vec::new(),
            shot_timer: None,
        }
    }

    /// Takes the slot the polkit launcher is put in once the loop runs. The
    /// `polkit` duty starts the agent through it, at start when the duty is on
    /// and live whenever `shell.json` flips it.
    #[must_use]
    pub fn with_polkit(mut self, launcher: LauncherSlot) -> App {
        self.polkit = PolkitDuty::new(launcher);
        self
    }

    /// Takes the slot the keyring launcher is put in once the loop runs. The
    /// `keyring` duty starts the prompter's worker through it, at start when
    /// the duty is on and live whenever `shell.json` flips it.
    #[must_use]
    pub fn with_keyring(mut self, launcher: KeyringLauncherSlot) -> App {
        self.keyring = KeyringDuty::new(launcher);
        self
    }

    /// Takes the slot the access launcher is put in once the loop runs. The
    /// `access` duty starts the portal backend's worker through it, at start
    /// when the duty is on and live whenever `shell.json` flips it.
    #[must_use]
    pub fn with_access(mut self, launcher: AccessLauncherSlot) -> App {
        self.access = AccessDuty::new(launcher);
        self
    }

    /// Takes the slot the secret agent's launcher is put in once the loop
    /// runs. The `nm_secrets` duty starts its worker through it, at start
    /// when the duty is on and live whenever `shell.json` flips it.
    #[must_use]
    pub fn with_nm_secrets(mut self, launcher: NmSecretLauncherSlot) -> App {
        self.nm_secrets = NmSecretDuty::new(launcher);
        self
    }

    /// Takes the slot the force-close worker's request function is put in
    /// once the loop runs.
    #[must_use]
    pub fn with_force_closer(mut self, closer: crate::unresponsive::CloserSlot) -> App {
        self.unresponsive = crate::unresponsive::UnresponsiveNotices::new(closer);
        self
    }

    /// Takes the slot the glance handle is put in once the loop runs.
    #[must_use]
    pub fn with_glance(mut self, glance: Rc<OnceCell<GlanceHandle>>) -> App {
        self.glance = glance;
        self
    }

    /// Takes the slot the place search worker is put in once the loop runs.
    #[must_use]
    pub fn with_places(mut self, places: Rc<OnceCell<PlacesProvider>>) -> App {
        self.places = places;
        self
    }

    /// Takes the slot the restart worker is put in once the loop runs.
    #[must_use]
    pub fn with_restart(mut self, restart: Rc<OnceCell<RestartProvider>>) -> App {
        self.restart_provider = restart;
        self
    }

    /// Takes the slot the Calisto handle is put in once the loop runs.
    #[must_use]
    pub fn with_calisto(mut self, calisto: Rc<OnceCell<CalistoHandle>>) -> App {
        self.calisto = calisto;
        self
    }

    /// Takes the slot the updates worker is put in once the loop runs.
    #[must_use]
    pub fn with_updates(mut self, updates: Rc<OnceCell<UpdatesProvider>>) -> App {
        self.updates_provider = updates;
        self
    }

    fn restart_event(&mut self, event: RestartEvent, ctl: &mut RuntimeCtl<'_>) {
        match event {
            RestartEvent::Offer(offer) => {
                self.restart_offer = offer;
                self.refresh_live(ctl);
            }
            // The session menu's own path: the session snapshot, then logind.
            RestartEvent::Confirmed => self.command(Verb::Session(PowerAction::Reboot), ctl),
        }
    }

    /// The updates worker published: everything is redrawn when the snapshot
    /// differs from the one held, so an open step takes a changed list (3 to
    /// 5 packages) or a retry that failed again (a later `failed_at`) too.
    fn updates_event(&mut self, event: UpdatesEvent, ctl: &mut RuntimeCtl<'_>) {
        let snapshot = match event {
            UpdatesEvent::Snapshot(snapshot) => snapshot,
            // Nothing is ever counted: no dot, no row.
            UpdatesEvent::Unavailable => celestina_shell::updates::Snapshot::default(),
            // Only the terminal command follows it; nothing is redrawn.
            UpdatesEvent::ParuMissing(missing) => {
                self.paru_missing = missing;
                return;
            }
            // Only the busy flag changes; the step shows it (CEL-I-053).
            UpdatesEvent::Checking(checking) => {
                if self.updates_checking != checking {
                    self.updates_checking = checking;
                    self.redraw_all(ctl);
                }
                return;
            }
        };
        if updates_differ(&self.updates, &snapshot) {
            self.updates = snapshot;
            self.redraw_all(ctl);
        }
    }

    /// The place search found places, or failed: the Islands that asked
    /// show it.
    fn places_found(&mut self, answer: &PlacesAnswer, ctl: &mut RuntimeCtl<'_>) {
        for slot in self.islands.iter_mut() {
            slot.island.places_answer(answer);
        }
        self.redraw_all(ctl);
    }

    /// A place was picked on the Island, or the place was removed: it is
    /// written to `shell.json` and the weather worker follows it at once (the
    /// shell's own writes come back from the file equal and change nothing,
    /// so the follower would not say it).
    fn place_chosen(&mut self, place: Option<Location>, ctl: &mut RuntimeCtl<'_>) {
        let placed = place.is_some();
        match self.settings.set_weather(place) {
            Ok(changed) => tracing::info!(placed, changed, "the weather's place set"),
            Err(err) => {
                tracing::warn!(
                    placed,
                    "the weather's place not changed: {}",
                    error_chain(&err)
                );
                return;
            }
        }
        let now = self.settings.current().clone();
        self.apply_glance(&now, ctl);
        self.redraw_all(ctl);
    }

    /// A button of live activity `id`: a move to another place is written to
    /// `shell.json`, anything else is its source's.
    fn live_action(&mut self, id: u64, kind: live::Kind, action: live::Action) {
        if kind == live::Kind::Attention
            && matches!(action, live::Action::Go | live::Action::Dismiss)
        {
            return self.attention_action(id, action);
        }
        if kind == live::Kind::Command && action == live::Action::Go {
            return self.command_go(id);
        }
        let notices = &self.notifications.snapshot().live;
        match sources::order(id, kind, action, notices) {
            Some(Ask::Media(command)) => return self.media_command(command),
            Some(Ask::Recording(command)) => return self.recording_command(command),
            Some(Ask::CancelTransfer) => return self.cancel_transfer(),
            Some(Ask::Call(word)) => return self.phone_call(word),
            Some(Ask::Restart) => {
                if let Some(provider) = self.restart_provider.get() {
                    provider.confirm();
                }
                return;
            }
            Some(Ask::ToPhone) => return self.files_to_phone(),
            Some(Ask::Analyze) => return self.look_at_files(Some(Errand::Analyze)),
            Some(Ask::Empty) => return self.empty_files(),
            Some(Ask::StopScan) => {
                self.file_tray.scans.stop();
                if let Some(calisto) = self.calisto.get() {
                    calisto.stop_scan();
                }
                return;
            }
            Some(Ask::Invoke(id, key)) => {
                self.notifications
                    .send(NotificationsCommand::Invoke(id, key));
                return;
            }
            None => {}
        }
        let place = match action {
            live::Action::Hide => live::Place::Hidden,
            live::Action::ToBar => live::Place::Bar,
            live::Action::ToIsland => live::Place::Island,
            _ => {
                tracing::debug!(id, ?kind, ?action, "live: no source takes this action");
                return;
            }
        };
        self.post(Message::LivePlace(kind, place));
    }

    /// Goes to the window that asks for attention, or puts it away.
    fn attention_action(&mut self, id: u64, action: live::Action) {
        let windows = self.model.as_ref().map_or(&[][..], |model| &model.windows);
        if action == live::Action::Dismiss {
            self.dismissed.dismiss(id, windows);
            self.post(Message::LiveDue);
            return;
        }
        let Some(window) = sources::attended(id, windows) else {
            tracing::debug!(id, "attention: the window no longer asks");
            return;
        };
        self.go_to_window(window);
    }

    /// Goes to the window the long command of activity `id` runs in.
    fn command_go(&mut self, id: u64) {
        let Some(window) = sources::command_window(id, &self.live_commands, unix_ms()) else {
            tracing::debug!(id, "command: it has no window to go to");
            return;
        };
        self.go_to_window(window);
    }

    fn go_to_window(&mut self, window: u64) {
        // A minimized one comes back the way a kept window does.
        if self.bubbles_state.windows.iter().any(|w| w.id == window) {
            self.restore_window(window, "", None);
        } else {
            self.request(NiriRequest::FocusWindow(window));
        }
    }

    /// What a call's button asked of the phone that has it.
    fn phone_call(&self, word: CallWord) {
        let (PhoneState::Present(phone), Some(handle)) = (&self.phone_state, self.phone.get())
        else {
            tracing::info!("phone call: no phone is connected; nothing was done");
            return;
        };
        let request = PhoneRequest::Call {
            device_id: phone.id.clone(),
            word,
        };
        match handle.request(request) {
            Ok(()) => tracing::info!("phone call {}: asked Magnetita", word.as_str()),
            Err(why) => tracing::info!("phone call: nothing was done: {why}"),
        }
    }

    /// A button on the card of the microphone or screen share dot.
    fn privacy_action(&mut self, act: PrivacyAct) {
        match act {
            PrivacyAct::MuteMic(mute) => {
                let audio = self
                    .osds
                    .runtime()
                    .get()
                    .and_then(crate::osd::OsdRuntime::audio);
                match audio.map(|audio| audio.request(AudioCommand::MuteCaptures(mute))) {
                    Some(Ok(())) => {}
                    Some(Err(why)) => tracing::warn!("microphone: not muted: {why:?}"),
                    None => tracing::info!("microphone: no audio worker; nothing was done"),
                }
            }
            PrivacyAct::StopShare => {
                let sessions = self.privacy.screen.iter().flat_map(|s| s.sessions.clone());
                for session_id in sessions.collect::<Vec<_>>() {
                    let request = NiriRequest::StopCast { session_id };
                    let Some(niri) = self.niri.get() else {
                        return;
                    };
                    if let Err(Message::NiriRequestRefused(refused)) = niri.request(request) {
                        self.refused(refused);
                    }
                }
            }
        }
    }

    fn media_command(&self, command: MediaCommand) {
        match self.media.get() {
            Some(media) => media.command(command),
            None => tracing::debug!(?command, "no media control: the command is dropped"),
        }
    }

    fn recording_command(&self, command: crate::recording::Command) {
        match self.recording.get() {
            Some(watch) => {
                watch.command(command);
            }
            None => tracing::debug!(?command, "no recording watcher: the command is dropped"),
        }
    }

    /// Reads the sources of the live activities again; the Islands draw again
    /// when what runs changed.
    fn refresh_live(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if self.read_live() {
            self.redraw_all(ctl);
        }
    }

    /// Reads the sources of the live activities; whether what runs changed.
    fn read_live(&mut self) -> bool {
        let media = self.media.get().map(MediaControl::snapshot);
        let player = media
            .as_ref()
            .filter(|media| media.on && !media.unavailable)
            .and_then(|media| {
                let active = media.active.as_deref()?;
                media.players.iter().find(|p| p.bus_name == active)
            });
        let now_ms = unix_ms();
        let island = self.settings.current().island;
        if island.command_enabled {
            self.live_commands
                .follow(now_ms, island.command_after_ms.into(), &Procfs);
        } else {
            self.live_commands = Commands::default();
        }
        let notices = &self.notifications.snapshot().live;
        let after_ms = self.settings.current().island.progress_after_ms;
        self.live_jobs.follow(notices, after_ms, now_ms);
        let next_job = self.live_jobs.next_in(now_ms);
        self.live_due = [next_job, self.live_commands.next_in(now_ms)]
            .into_iter()
            .flatten()
            .min()
            .map(|left| std::time::Instant::now() + Duration::from_millis(left));
        let calisto = self.calisto.get();
        let scan = calisto
            .filter(|_| island.scan_enabled)
            .and_then(|calisto| calisto.scan(self.file_tray.scans.launched()));
        // Asked only for a tray with something on it: it copies the area.
        let scans =
            !self.file_tray.files.is_empty() && calisto.is_some_and(CalistoHandle::takes_scans);
        let cameras = calisto
            .filter(|_| island.camera_dot)
            .map_or_else(Vec::new, CalistoHandle::cameras);
        let windows = self.model.as_ref().map_or(&[][..], |model| &model.windows);
        self.dismissed.follow(windows);
        let mut next = sources::activities(
            &Sources {
                player,
                recording: self.recording_state,
                transfer: self.connectivity.transfer(),
                storage: self.storage_flow.state(),
                phone: &self.phone_state,
                restart: self
                    .restart_offer
                    .filter(|_| self.settings.current().island.restart_enabled),
                scan: scan.as_ref(),
                files: self.file_tray.files.held(scans),
                commands: &self.live_commands,
                notices,
                jobs: &self.live_jobs,
                player_piece: self
                    .settings
                    .current()
                    .bar_layout()
                    .holds(crate::bar::view::MEDIA_PIECE),
                // The count is the duty's: none while it is off.
                kept: if self.kept.count() > 0 {
                    &self.bubbles_state.windows
                } else {
                    &[]
                },
                kept_max: self.settings.current().island.kept_max as usize,
                windows: if island.attention_enabled {
                    windows
                } else {
                    &[]
                },
                dismissed: &self.dismissed,
            },
            &self.live,
            now_ms,
        );
        sources::make_room(&mut next, &island);
        let casts = self.model.as_ref().map_or(&[][..], |model| &model.casts);
        let new_niri = self.drop_areas.accepted();
        let privacy = sources::privacy(&self.captures, casts, cameras, new_niri);
        let changed = next != self.live || privacy != self.privacy;
        self.privacy = privacy;
        self.live = next;
        changed
    }

    /// Reads the live activities after the hook spoke, and draws again even
    /// when nothing shows yet: a frame is what arms the next deadline.
    fn follow_commands(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.read_live();
        self.redraw_all(ctl);
    }

    /// Takes in the notification worker's `event`; whether the notices changed,
    /// and whether the live activities did (those with progress).
    fn take_notifications(&mut self, mut event: NotificationsEvent) -> (bool, bool) {
        if let NotificationsEvent::Snapshot(snapshot) = &mut event {
            self.notice_pictures.keep(snapshot);
            let painter = self.painter.as_ref().map(|p| p.try_borrow_mut());
            if let Some(Ok(mut painter)) = painter {
                self.notice_pictures
                    .dress(snapshot, &self.index, &mut *painter);
            }
        }
        let applied = self.notifications.apply(event);
        // `set_owners` keeps the tray's holder.
        let owners = with_notifications_owner(&self.owners, self.notifications.owner());
        let owner_changed = self.set_owners(owners);
        (applied.is_changed() || owner_changed, self.read_live())
    }

    fn live_place(&mut self, kind: live::Kind, place: live::Place, ctl: &mut RuntimeCtl<'_>) {
        match self.settings.set_place(kind, place) {
            Ok(changed) => tracing::info!(?kind, ?place, changed, "live: place set"),
            Err(err) => {
                tracing::warn!(?kind, "live: place not changed: {}", error_chain(&err));
                return;
            }
        }
        // The bar has room for some only.
        self.read_live();
        self.redraw_all(ctl);
    }

    /// The system monitor's reading arrived (or was withdrawn). Each Island
    /// is woken only as far as it shows the change ([`Island::sysmon_wake`]):
    /// a sample every two seconds must not redraw a bar at rest. A reading
    /// from a worker no longer running is dropped.
    fn sysmon_read(&mut self, reading: Option<SysReading>, ctl: &mut RuntimeCtl<'_>) {
        let running = self.glance.get().is_some_and(|g| g.running().sysmon);
        self.sysmon = glance::admit(running, reading);
        let now = std::time::Instant::now();
        for slot in self.islands.iter() {
            let wake = slot.island.sysmon_wake(self.sysmon.as_ref(), now);
            if let Some(mut surface) = ctl.surface(slot.surface) {
                wake.apply(&mut surface);
            }
        }
    }

    /// The weather's reading arrived (or was withdrawn); a reading from a
    /// worker no longer running is dropped.
    fn weather_read(&mut self, reading: Option<WeatherReading>, ctl: &mut RuntimeCtl<'_>) {
        let running = self.glance.get().is_some_and(|g| g.running().weather);
        let reading = glance::admit(running, reading);
        if reading != self.weather {
            self.weather = reading;
            self.redraw_all(ctl);
        }
    }

    /// The glance workers follow `settings`; a reading whose worker stopped
    /// is withdrawn.
    fn apply_glance(&mut self, settings: &Settings, ctl: &mut RuntimeCtl<'_>) {
        let Some(handle) = self.glance.get() else {
            return;
        };
        let running = handle.apply(settings);
        if !running.sysmon && self.sysmon.is_some() {
            self.sysmon_read(None, ctl);
        }
        if !running.weather {
            self.weather_read(None, ctl);
        }
    }

    /// Takes the slot the clipboard duty is put in once the loop runs.
    #[must_use]
    pub fn with_clipboard(mut self, clipboard: Rc<OnceCell<ClipboardDuty>>) -> App {
        self.clipboard = clipboard;
        self
    }

    /// The clipboard history as the worker last published it, previews only.
    #[must_use]
    pub fn clipboard_state(&self) -> &ClipboardState {
        &self.clipboard_state
    }

    /// Takes the slot the connectivity workers' handle is put in once the
    /// loop runs.
    #[must_use]
    pub fn with_connectivity(mut self, handle: Rc<RefCell<Option<ConnectivityHandle>>>) -> App {
        self.connectivity_handle = handle;
        self
    }

    /// Takes the slot the on-screen display's workers and timer are put in
    /// once the loop runs, under the settings read at start.
    #[must_use]
    pub fn with_osd(mut self, runtime: Rc<OnceCell<crate::osd::OsdRuntime>>) -> App {
        self.osds = crate::osd::surface::Osds::new(runtime, self.settings.current(), &self.theme());
        self
    }

    /// Takes the slots the phone and bubbles handles are put in once the loop
    /// runs.
    #[must_use]
    pub fn with_phone_and_bubbles(
        mut self,
        phone: Rc<OnceCell<PhoneHandle>>,
        bubbles: Rc<OnceCell<BubblesHandle>>,
    ) -> App {
        self.phone = phone;
        self.bubbles = bubbles;
        self
    }

    /// Takes the slot the removable storage handle is put in once the loop
    /// runs.
    #[must_use]
    pub fn with_storage(mut self, storage: Rc<OnceCell<StorageHandle>>) -> App {
        self.storage = storage;
        self
    }

    /// Takes the slot the recording watcher's handle is put in once the loop
    /// runs.
    #[must_use]
    pub fn with_recording(
        mut self,
        recording: Rc<OnceCell<crate::recording::RecordingHandle>>,
    ) -> App {
        self.recording = recording;
        self
    }

    /// Takes the slot the media control is put in once the loop runs.
    #[must_use]
    pub fn with_media(mut self, media: Rc<OnceCell<MediaControl>>) -> App {
        self.media = media;
        self
    }

    /// Takes the slot the session restore's handle is put in once the loop
    /// runs.
    #[must_use]
    pub fn with_session_restore(
        mut self,
        session_restore: Rc<OnceCell<SessionRestoreHandle>>,
    ) -> App {
        self.session_restore = session_restore;
        self
    }

    /// Takes the slot the energy handle is put in once the loop runs.
    #[must_use]
    pub fn with_energy(mut self, energy: Rc<OnceCell<EnergyHandle>>) -> App {
        self.energy = energy;
        self
    }

    /// Takes the slot the session lock's handle is put in once the loop runs,
    /// and the store its worker reads the look from, filled from now on.
    #[must_use]
    pub fn with_lock(mut self, lock: Rc<OnceCell<LockHandle>>, look: LookStore) -> App {
        look.set(&self.appearance, &self.material);
        self.lock = lock;
        self.lock_look = look;
        self
    }

    /// The launcher's parts: the `usage` record read at start and the
    /// slot the loop's own sender is put in once the loop runs.
    #[must_use]
    pub fn with_launcher(mut self, usage: Usage, sender: Rc<OnceCell<Sender<Message>>>) -> App {
        self.usage = usage;
        self.sender = sender;
        self
    }

    /// Takes the slot the tray host's command queue is put in once it runs.
    #[must_use]
    pub fn with_tray(mut self, tray: Rc<OnceCell<TrayProvider>>) -> App {
        self.tray = tray;
        self
    }

    /// Takes the slot the wallpaper worker's queue is put in once it runs, and
    /// the store the session lock reads the wallpaper thumbnails from.
    #[must_use]
    pub fn with_wallpaper(
        mut self,
        provider: Rc<OnceCell<crate::providers::wallpaper::WallpaperProvider>>,
        thumbnails: crate::wallpaper::thumbnail::ThumbnailStore,
    ) -> App {
        self.wallpapers = crate::wallpaper::surface::Wallpapers::new(provider, thumbnails);
        self
    }

    /// `shell.json` changed on disk ([`Message::ShellSettings`]): its value
    /// is the one in force, and what changed is applied live, never by a
    /// restart: the bar's layout, the duties (wallpaper,
    /// energy and media), the energy switches and do-not-disturb. The media
    /// duty is applied on every adopted read, not only when its switch
    /// changed, so a worker that failed to start is tried again by the next
    /// write that changes the file while the duty stays on. The shell's own
    /// writes arrive as the value in force and do nothing. A new output reads
    /// the settings in force when it comes.
    fn shell_settings_read(
        &mut self,
        read: crate::providers::settings::ShellRead,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        let before = self.settings.current().clone();
        let adopted = self.settings.adopt_read(read);
        // A clean read ends the protection even when it equals the defaults
        // in force (and so changes nothing): a clipboard deletion deferred
        // at start on the protected defaults' word is done now.
        if let Some(duty) = self.clipboard.get() {
            if duty.deletion_deferred() && !self.settings.is_protected() {
                duty.apply(self.settings.current(), false);
            }
        }
        // The session restore gets the value in force on every read, not
        // only when the switch changed: a protected start spawned it off, and
        // the clean read that ends the protection may change nothing. The
        // worker ignores a value it already has.
        if let Some(handle) = self.session_restore.get() {
            handle.set_enabled(crate::providers::session_restore::enabled_by(
                &self.settings,
            ));
        }
        if !adopted {
            return;
        }
        let after = self.settings.current().clone();
        let bar = bar_change(&before, &after);
        tracing::info!(?bar, "shell settings changed on disk");
        match bar {
            BarChange::Relayout => self.relayout_bar(ctl),
            BarChange::Nothing => {}
        }
        self.wallpapers
            .settings_changed(&before, &after, ctl, self.painter.as_ref());
        if before.do_not_disturb != after.do_not_disturb {
            self.notifications
                .send(NotificationsCommand::SetQuiet(after.do_not_disturb));
            self.redraw_all(ctl);
        }
        if before.island.progress_idle_ms != after.island.progress_idle_ms {
            let idle = after.island.progress_idle_ms;
            self.notifications
                .send(NotificationsCommand::SetProgressIdle(idle));
        }
        if let Some(calisto) = self.calisto.get() {
            calisto.apply(&after.island);
        }
        if before.island.progress_after_ms != after.island.progress_after_ms
            || before.island.places != after.island.places
            || before.island.bar_live_max != after.island.bar_live_max
            || before.island.kept_max != after.island.kept_max
            || before.island.scan_enabled != after.island.scan_enabled
            || before.island.camera_dot != after.island.camera_dot
            || before.island.attention_enabled != after.island.attention_enabled
            || before.island.command_enabled != after.island.command_enabled
            || before.island.command_after_ms != after.island.command_after_ms
        {
            self.refresh_live(ctl);
        }
        if before.island.drop_enabled != after.island.drop_enabled {
            self.tell_drop_types(ctl);
        }
        if let Some(outcome) = self.kept_resettled(&before, &after) {
            self.apply_kept(outcome, ctl);
            self.redraw_all(ctl);
        }
        if before.duties != after.duties || before.energy != after.energy {
            if let Some(handle) = self.energy.get() {
                handle.apply(&after);
            }
        }
        if before.duties.polkit != after.duties.polkit {
            self.polkit_apply(ctl);
        }
        if before.duties.keyring != after.duties.keyring {
            self.keyring_apply(ctl);
        }
        if before.duties.access != after.duties.access {
            self.access_apply(ctl);
        }
        if before.duties.nm_secrets != after.duties.nm_secrets {
            self.nm_secrets_apply(ctl);
        }
        if before.duties.lock != after.duties.lock {
            if let Some(handle) = self.lock.get() {
                handle.apply(&after);
            }
        }
        // Every change: the workers follow the layout and the location, and
        // an apply that changes nothing is free; it is also
        // what starts again a weather worker found gone.
        self.apply_glance(&after, ctl);
        if before.duties.clipboard != after.duties.clipboard {
            if let Some(duty) = self.clipboard.get() {
                duty.apply(&after, self.settings.is_protected());
                if !duty.running() {
                    self.clipboard_state.reset();
                }
            }
            // The bar's clipboard piece appears or goes with the duty, even
            // over an empty history: every Island redraws.
            self.redraw_all(ctl);
            self.refresh_launcher(ctl);
        }
        let theme = self.theme();
        // The level sheet closes (and sends what its throttle holds) before
        // the duty's workers are torn down.
        if before.duties.osd == Duty::On && after.duties.osd == Duty::Off {
            self.close_open_level_control(ctl);
        }
        self.osds.settings_changed(&before, &after, ctl, &theme);
        self.level_orders(ctl);
        self.levels_settings_changed(&before, &after, ctl);
        if before.duties != after.duties {
            self.apply_phone_and_bubbles(&after, ctl);
            self.apply_storage(&after, ctl);
        }
        if self.media.get().is_some_and(|media| media.apply(&after)) {
            let draw = self.media_sync();
            Self::redraw_surfaces(ctl, &draw);
            self.refresh_live(ctl);
        }
    }

    /// Brings the phone and bubbles workers to `settings`; a duty that went
    /// off takes its state with it. Only the phone's shows on the bars, which
    /// are then drawn again; the bubbles' shows on the Islands and in the
    /// selector.
    fn apply_phone_and_bubbles(&mut self, settings: &Settings, ctl: &mut RuntimeCtl<'_>) {
        let mut changed = false;
        if let Some(handle) = self.phone.get() {
            if handle.apply(settings) && !handle.running() {
                changed |= phone::reduce(&mut self.phone_state, MagnetitaEvent::Absent);
                self.refresh_live(ctl);
            }
        }
        if let Some(handle) = self.bubbles.get() {
            if handle.apply(settings) && !handle.running() {
                self.bubble_closes.clear();
                if bubbles::reduce(&mut self.bubbles_state, &MelibeaEvent::Absent) {
                    self.refresh_selector(ctl);
                }
            }
        }
        if changed {
            self.redraw_all(ctl);
        }
        self.kept_follow(ctl);
    }

    /// Brings the storage worker to `settings`; a duty that went off takes the
    /// devices and their notices with it.
    fn apply_storage(&mut self, settings: &Settings, ctl: &mut RuntimeCtl<'_>) {
        let Some(handle) = self.storage.get() else {
            return;
        };
        if handle.apply(settings) && !handle.running() {
            let effects = self.storage_flow.reset();
            self.storage_effects(effects, Some(ctl));
        }
    }

    /// News from the storage worker: only the running worker's is taken.
    fn storage_news(&mut self, news: StorageNews, ctl: &mut RuntimeCtl<'_>) {
        if !self
            .storage
            .get()
            .is_some_and(|handle| handle.accepts(news.run))
        {
            return;
        }
        let effects = self.storage_flow.news(news.event);
        self.storage_effects(effects, Some(ctl));
    }

    /// Does what the storage flow decided: notices, folders, and the state
    /// given to every Island.
    fn storage_effects(
        &mut self,
        effects: crate::storage::Effects,
        ctl: Option<&mut RuntimeCtl<'_>>,
    ) {
        for incoming in effects.raise {
            if !self.raise_notice(incoming) {
                tracing::info!("storage: no notification server; the notice is not shown");
            }
        }
        for origin in effects.withdraw {
            self.notifications
                .send(NotificationsCommand::CloseOwn(origin));
        }
        for path in effects.open {
            if let Err(err) = launcher::spawn::open(path.as_os_str()) {
                tracing::info!(kind = ?std::mem::discriminant(&err), "storage: the folder was not opened");
            }
        }
        if effects.shown {
            let shown = self.share_storage();
            match ctl {
                Some(ctl) => {
                    Self::redraw_surfaces(ctl, &shown);
                    self.refresh_live(ctl);
                }
                // A sheet's action runs in its surface's input call, which
                // reaches only that surface: the loop asks for the other
                // frames on its next turn.
                None => self.post_shelf_redraw(shown),
            }
        }
    }

    /// Gives every Island the storage state and usage in force; the surfaces
    /// that show any of it.
    fn share_storage(&mut self) -> Vec<SurfaceId> {
        let now = Instant::now();
        let flow = &self.storage_flow;
        self.islands
            .slots
            .iter_mut()
            .filter_map(|slot| {
                slot.island
                    .set_storage(flow.state(), flow.usage(), now)
                    .then_some(slot.surface)
            })
            .collect()
    }

    /// The storage sheet's choice: eject through the worker, or open a folder.
    fn storage_action(&mut self, action: &crate::storage::view::StorageAction) {
        let effects = self
            .storage_flow
            .sheet_action(action, &mut storage_request(self.storage.get()));
        self.storage_effects(effects, None);
    }

    /// What became of a storage notice.
    fn storage_notice(&mut self, event: ShellNoticeEvent, ctl: &mut RuntimeCtl<'_>) {
        match event {
            ShellNoticeEvent::Invoked { origin, key } => {
                let effects = self.storage_flow.invoked(
                    origin.slot,
                    &key,
                    &mut storage_request(self.storage.get()),
                );
                self.storage_effects(effects, Some(ctl));
            }
            ShellNoticeEvent::Closed { origin, .. } => self.storage_flow.closed(origin.slot),
        }
    }

    /// Asks for frames where no [`RuntimeCtl`] is at hand to reach every
    /// surface (a frame, an input: the kept windows', the storage sheet's): the
    /// loop does on its next turn.
    fn post_shelf_redraw(&self, surfaces: Vec<SurfaceId>) {
        if !surfaces.is_empty() {
            self.post(Message::ShelfRedraw(surfaces));
        }
    }

    /// The keymap dots follow niri's binding mode.
    fn keymaps_follow(&mut self, ctl: &mut RuntimeCtl<'_>) {
        // A surface the compositor closed is made again.
        self.keymaps.prune(|surface| ctl.surface(surface).is_some());
        let mode = self.binding_mode.clone();
        let outcome = self.keymaps.set_mode(mode, Instant::now());
        self.apply_keymap(outcome, ctl);
    }

    /// Carries out what the keymap asked for.
    fn apply_keymap(&mut self, outcome: keymap::Outcome, ctl: &mut RuntimeCtl<'_>) {
        // Every field is named: a new one cannot be left out unnoticed.
        let keymap::Outcome {
            create,
            destroy,
            load,
            redraw,
        } = outcome;
        for surface in destroy {
            ctl.destroy_surface(surface);
        }
        if create {
            for info in self.outputs.clone() {
                if !self.keymaps.has_output(info.id) {
                    self.create_keymap(&info, ctl);
                }
            }
        }
        if let Some(generation) = load {
            self.load_keymap(generation, ctl);
        }
        Self::redraw_surfaces(ctl, &redraw);
    }

    /// The keymap surface of `info`'s output.
    fn create_keymap(&mut self, info: &celestina_wayland::OutputInfo, ctl: &mut RuntimeCtl<'_>) {
        let spec = keymap::surface::spec(info.id, info.logical_size.1 as f32);
        match ctl.create_layer_surface(spec) {
            Ok(surface) => self.keymaps.add(info.id, surface),
            Err(err) => tracing::warn!(output = %info.name, %err, "no keymap on this output"),
        }
    }

    /// Reads the niri config's bindings off the loop's thread for the keymap's
    /// `generation`. A reader still at work is cancelled and joined off the
    /// loop's thread too. When none can start, the card says the configuration
    /// cannot be read.
    fn load_keymap(&mut self, generation: u64, ctl: &mut RuntimeCtl<'_>) {
        let started = match self.sender.get() {
            Some(sender) => {
                crate::providers::keybinds::spawn_load_with(None, sender.clone(), move |keybinds| {
                    Message::KeymapLoaded {
                        generation,
                        keybinds,
                    }
                })
            }
            None => Err(std::io::Error::other("the loop cannot be reached")),
        };
        match started {
            Ok(worker) => {
                if let Some(old) = self.keymap_reader.replace(worker) {
                    drop(crate::providers::Reaper::spawn("keymap", move || drop(old)));
                }
            }
            Err(err) => {
                tracing::warn!(%err, "keymap: the bindings could not be read");
                let unreadable = crate::providers::keybinds::Keybinds::Unavailable(
                    crate::providers::keybinds::KeybindsUnavailable::Unreadable,
                );
                let outcome = self.keymaps.loaded(generation, unreadable, &self.app_names);
                Self::redraw_surfaces(ctl, &outcome.redraw);
            }
        }
    }

    /// Passes a clipboard verb (from the command socket or the Island's
    /// page) to the duty; the outcome is logged and carries no content.
    fn clipboard_verb(&self, verb: &Verb) {
        let Some(duty) = self.clipboard.get() else {
            tracing::warn!(?verb, "no clipboard duty: the verb does nothing");
            return;
        };
        if let Some(outcome) = crate::clipboard::verbs::run(verb, duty) {
            outcome.log();
        }
    }

    /// One report of the clipboard worker: kept as the latest rows when it
    /// comes from the worker that runs now, dropped when it is a stopped
    /// worker's late event.
    fn clipboard_event(&mut self, message: ClipboardMessage, ctl: &mut RuntimeCtl<'_>) {
        let current = self
            .clipboard
            .get()
            .is_some_and(|duty| duty.accepts(message.generation));
        if !current {
            return;
        }
        message.event.log();
        if matches!(message.event, ClipboardEvent::Refused(_)) {
            // The worker refused a verb. Only while the launcher waits on
            // a selection of its own is the refusal its own (the history
            // moved under the row chosen): it takes the copied mark back and
            // shows the rows as they are now.
            if let Some(open) = self.launcher.as_mut().filter(|l| l.awaits_selection()) {
                let cx = launcher_context(
                    self.model.as_ref(),
                    &self.bubbles_state,
                    &self.clipboard_state,
                    self.settings.current(),
                );
                if open.selection_refused(&self.index, &cx) {
                    if let Some(mut surface) = ctl.surface(open.surface()) {
                        surface.request_redraw();
                    }
                }
            }
        }
        let paused = self.clipboard_state.paused();
        if self.clipboard_state.apply(message.event) {
            self.refresh_launcher(ctl);
            // The bar reads only whether the duty is on and paused; the rows
            // are the page's. Nothing else on screen changed with them.
            if self.clipboard_state.paused() != paused {
                self.redraw_all(ctl);
            } else {
                self.redraw_clipboard_pages(ctl);
            }
        }
    }

    /// Redraws the Islands that show the Clipboard page, and only those.
    fn redraw_clipboard_pages(&self, ctl: &mut RuntimeCtl<'_>) {
        for slot in self
            .islands
            .iter()
            .filter(|slot| slot.island.shows_clipboard_page())
        {
            if let Some(mut surface) = ctl.surface(slot.surface) {
                surface.request_redraw();
            }
        }
    }

    /// Closes the level sheet that is open, on its Island.
    fn close_open_level_control(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(surface) = self.controls.open_surface() else {
            return;
        };
        if let (Some(island), Some(mut surface_ctl)) =
            (self.islands.get_mut(surface), ctl.surface(surface))
        {
            island.close_level_sheet(&mut surface_ctl);
        }
    }

    /// Opens the level sheet of `kind` from `piece` on `surface`'s Island and
    /// tells the display: what was released first, then what is quiet now.
    fn open_level(
        &mut self,
        kind: crate::osd::popup::Kind,
        piece: celestina_ui::Key,
        surface: SurfaceId,
        shared: &SharedPainter,
        ctl: &mut SurfaceCtl<'_>,
    ) {
        let opening = Opening {
            surface,
            painter: shared,
            runtime: self.osds.runtime(),
            reduced: self.appearance.reduced_motion,
        };
        let Some(island) = self.islands.get_mut(surface) else {
            return;
        };
        let Opened { opened, released } = self.controls.open(kind, piece, island, ctl, &opening);
        if let Some(released) = released {
            self.post(Message::OsdSuppressed(released.suppression));
            if let Some(elsewhere) = released.elsewhere {
                self.post(Message::CloseLevelSheet(elsewhere));
            }
        }
        if opened {
            self.post(Message::OsdSuppressed(Suppression::Open(
                control::kinds_of(kind),
            )));
        }
    }

    /// The Island of `surface` says whether its level sheet is still open: a
    /// sheet that closed (by any way) lets the display show again, once.
    fn settle_level_sheet(&mut self, surface: SurfaceId) {
        let Some(open) = self
            .islands
            .get_mut(surface)
            .map(|island| island.level_sheet_open())
        else {
            return;
        };
        if let Some(released) = self.controls.settle(surface, open) {
            self.post(Message::OsdSuppressed(released));
        }
    }

    /// The `osd` duty or the bar's layout changed: with the duty off the
    /// readings are forgotten (so the pieces vanish) and an open level sheet
    /// closes. Whether a layout holds the brightness piece is the runtime's
    /// to read, in `OsdRuntime::apply`.
    fn levels_settings_changed(
        &mut self,
        before: &Settings,
        after: &Settings,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        if before.duties.osd == Duty::On && after.duties.osd == Duty::Off {
            if let Some(released) = self.controls.closed() {
                let theme = self.theme();
                self.osds.set_suppressed(released, ctl, &theme);
                self.level_orders(ctl);
            }
            if self.controls.readings.clear() {
                self.levels_changed(ctl);
            }
            // The worker that watched the microphone is gone.
            self.captures.clear();
            self.refresh_live(ctl);
        }
    }

    /// Whether the workers' readings are taken in: not after the duty went
    /// off, so a reading still queued then cannot bring the pieces back.
    fn levels_live(&self) -> bool {
        let running = self
            .osds
            .runtime()
            .get()
            .is_some_and(crate::osd::OsdRuntime::running);
        control::readings_accepted(self.settings.current(), running)
    }

    /// The readings changed: the Islands draw the pieces again and an open
    /// sheet shows the new levels.
    fn levels_changed(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.redraw_all(ctl);
        self.popup_refreshed(ctl);
    }

    /// An open level sheet shows what the readings and the audio graph hold
    /// now.
    fn popup_refreshed(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if let Some(mut surface) = self.controls.refresh().and_then(|s| ctl.surface(s)) {
            surface.request_redraw();
        }
    }

    /// Posts `message` to the loop itself.
    fn post(&self, message: Message) {
        match self.sender.get() {
            Some(sender) => {
                if sender.send(message).is_err() {
                    tracing::debug!("the loop is gone: the message is dropped");
                }
            }
            None => tracing::debug!("no loop sender: the message is dropped"),
        }
    }

    /// A Volume or Brightness piece's action on the Island of `surface`.
    fn level_action(&mut self, action: IslandAction, surface: SurfaceId) {
        let Some(runtime) = self.osds.runtime().get() else {
            return;
        };
        match action {
            IslandAction::Audio(action) => self.controls.audio(action, runtime),
            IslandAction::Brightness(action) => {
                if let Some(island) = self.islands.get_mut(surface) {
                    self.controls.brightness(action, island.output(), runtime);
                }
            }
            _ => {}
        }
    }

    /// The open selector, if any, shows the minimised windows as they are
    /// now; its selection follows its window.
    fn refresh_selector(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(open) = self.launcher.as_mut().filter(|l| l.is_selector()) else {
            return;
        };
        if open.set_bubbles(&self.bubbles_state) {
            if let Some(mut surface) = ctl.surface(open.surface()) {
                surface.request_redraw();
            }
        }
    }

    /// News from the Magnetita worker: only the running worker's is taken.
    fn phone_news(&mut self, news: PhoneNews, ctl: &mut RuntimeCtl<'_>) {
        if !self
            .phone
            .get()
            .is_some_and(|handle| handle.accepts(news.run))
        {
            return;
        }
        if phone::reduce(&mut self.phone_state, news.event) {
            self.redraw_all(ctl);
            self.refresh_live(ctl);
        }
    }

    /// News from the Melibea worker: only the running worker's is taken. How
    /// an action ended goes to the journal and nowhere else for now.
    fn bubbles_news(&mut self, news: BubblesNews, ctl: &mut RuntimeCtl<'_>) {
        if !self
            .bubbles
            .get()
            .is_some_and(|handle| handle.accepts(news.run))
        {
            return;
        }
        bubbles::log(&news.event);
        self.bubble_closes.observe(&news.event);
        let before: Vec<u64> = self.bubbles_state.windows.iter().map(|w| w.id).collect();
        if bubbles::reduce(&mut self.bubbles_state, &news.event) {
            forget_departed(
                &mut self.tile_sizes,
                &before,
                &self.bubbles_state,
                self.model.as_ref(),
            );
            self.refresh_selector(ctl);
            self.refresh_launcher(ctl);
            self.kept_follow(ctl);
        }
    }

    /// `bubbles minimize` and `phone media` (`bubbles select` opens a
    /// surface: [`App::select_bubbles`]).
    fn bubbles_and_phone_verb(&mut self, verb: &Verb) {
        match verb {
            Verb::BubblesMinimize => {
                let bubbles = Rc::clone(&self.bubbles);
                let Some(handle) = bubbles.get() else {
                    tracing::info!("bubbles minimize: no bubbles handle; nothing was done");
                    return;
                };
                let anchor = self.minimize_anchor();
                let action = bubbles::minimize_action(self.appearance.reduced_motion, anchor);
                match handle.request(action) {
                    Ok(id) => tracing::info!(id = id.0, "bubbles minimize: asked Melibea"),
                    Err(why) => tracing::info!("bubbles minimize: nothing was done: {why}"),
                }
            }
            Verb::PhoneMedia(kind) => self.phone_media(*kind),
            _ => {}
        }
    }

    /// Asks Magnetita for the media action `kind` on the connected phone:
    /// what `phone media` and the Phone page's buttons both do.
    fn phone_media(&self, kind: MediaKind) {
        let Some(request) = phone::media_request(&self.phone_state, kind) else {
            tracing::info!("phone media: no phone is connected; nothing was done");
            return;
        };
        let Some(handle) = self.phone.get() else {
            tracing::info!("phone media: no phone handle; nothing was done");
            return;
        };
        match handle.request(request) {
            Ok(()) => tracing::info!("phone media {}: asked Magnetita", kind.as_str()),
            Err(why) => tracing::info!("phone media: nothing was done: {why}"),
        }
    }

    /// What the phone capsule or its `"Una app"` menu asked (PHONE-BAR-1).
    fn phone_action(&mut self, action: phone::PhoneAction) {
        use phone::PhoneAction;
        let request = match action {
            PhoneAction::PlayPause => return self.phone_media(MediaKind::PlayPause),
            PhoneAction::OpenMagnetita => return self.open_magnetita(),
            PhoneAction::PickOnPc => {
                match launcher::spawn::spawn_command(&[MAGNETITA, "--pick-app"]) {
                    Ok(()) => tracing::info!("phone: Magnetita opens on the app list"),
                    Err(err) => tracing::warn!("phone: {}", error_chain(&err)),
                }
                return;
            }
            PhoneAction::Mirror => phone::mirror_request(&self.phone_state),
            PhoneAction::MirrorFromPhone => phone::mirror_request(&self.phone_state)
                .map(|_| crate::providers::magnetita::PhoneRequest::MirrorFromPhone),
        };
        let Some(request) = request else {
            tracing::info!("phone mirror: no phone is connected; nothing was done");
            return;
        };
        let Some(handle) = self.phone.get() else {
            tracing::info!("phone mirror: no phone handle; nothing was done");
            return;
        };
        let asked = format!("{request:?}");
        match handle.request(request) {
            Ok(()) => tracing::info!(request = %asked, "phone mirror: asked Magnetita"),
            Err(why) => tracing::info!("phone mirror: nothing was done: {why}"),
        }
    }

    /// Focuses Magnetita's window when niri lists one, else starts it.
    fn open_magnetita(&mut self) {
        let window = self.model.as_ref().and_then(|model| {
            model
                .windows
                .iter()
                .find(|w| w.app_id.as_deref() == Some(MAGNETITA_ID))
                .map(|w| w.id)
        });
        match window {
            Some(id) => self.request(NiriRequest::FocusWindow(id)),
            None => self.open_app(MAGNETITA_DESKTOP),
        }
    }

    /// Focuses Turmalina's window when niri lists one, else starts it.
    fn open_turmalina(&mut self) {
        let window = self.model.as_ref().and_then(|model| {
            model
                .windows
                .iter()
                .find(|w| w.app_id.as_deref() == Some(TURMALINA_ID))
                .map(|w| w.id)
        });
        match window {
            Some(id) => self.request(NiriRequest::FocusWindow(id)),
            None => self.open_app(TURMALINA_DESKTOP),
        }
    }

    /// Asks Melibea to bring the minimised window `window_id` back, with
    /// the transition `bubbles::restore_action` chooses.
    fn restore_window(&self, window_id: u64, output: &str, bubble: Option<Rect>) {
        let Some(handle) = self.bubbles.get() else {
            tracing::info!("bubbles restore: no bubbles handle; nothing was done");
            return;
        };
        // The bubble's rectangle is on its own output: it only travels with
        // the restore when the window is not known to be on another one.
        let known = self
            .model
            .as_ref()
            .and_then(|model| bubbles::window_output(model, window_id));
        let bubble = bubble.filter(|_| bubbles::anchor_allowed(known, output));
        let action = bubbles::restore_action(
            window_id,
            output,
            bubble.map(|r| (r.x, r.y, r.w, r.h)),
            self.appearance.reduced_motion,
        );
        match handle.request(action) {
            Ok(id) => tracing::info!(id = id.0, window_id, "bubbles restore: asked Melibea"),
            Err(why) => tracing::info!("bubbles restore: nothing was done: {why}"),
        }
    }

    /// Gives every Island the media state in force; returns the surfaces
    /// worth a frame. Without the painter nothing is given: the first frame
    /// gives it all.
    fn media_sync(&mut self) -> Vec<SurfaceId> {
        let (Some(media), Some(shared)) = (self.media.get(), self.painter.as_ref()) else {
            return Vec::new();
        };
        let snapshot = media.snapshot();
        let Ok(mut painter) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; the media state is given on the next frame");
            self.media_dirty = true;
            return Vec::new();
        };
        self.media_dirty = false;
        let mut draw = Vec::new();
        for slot in &mut self.islands.slots {
            if media_island(&mut slot.island, &mut painter, &snapshot) {
                draw.push(slot.surface);
            }
        }
        draw
    }

    /// The media worker's news ([`Message::Media`]).
    fn media_event(&mut self, event: crate::media::MediaEvent, ctl: &mut RuntimeCtl<'_>) {
        let Some(media) = self.media.get() else {
            return;
        };
        let draw = match route(media, event) {
            Routed::Nothing => return,
            Routed::Sync => self.media_sync(),
            Routed::Cover {
                bus_name,
                art_url,
                cover,
            } => {
                let Some(shared) = self.painter.as_ref() else {
                    // Kept by the control; the first frame gives it.
                    return;
                };
                let Ok(mut painter) = shared.try_borrow_mut() else {
                    // The whole snapshot carries the cover: one re-sync.
                    tracing::warn!("the painter is in use; a cover is given on the next frame");
                    self.media_dirty = true;
                    return;
                };
                let mut draw = Vec::new();
                for slot in &mut self.islands.slots {
                    if slot.island.set_media_cover(
                        &mut *painter,
                        &bus_name,
                        &art_url,
                        cover.as_deref(),
                    ) {
                        draw.push(slot.surface);
                    }
                }
                draw
            }
        };
        Self::redraw_surfaces(ctl, &draw);
        self.refresh_live(ctl);
    }

    fn redraw_surfaces(ctl: &mut RuntimeCtl<'_>, surfaces: &[SurfaceId]) {
        for surface in surfaces {
            if let Some(mut surface) = ctl.surface(*surface) {
                surface.request_redraw();
            }
        }
    }

    /// Records who holds the bus names the pages depend on; the Islands
    /// pick it up on their next frame. Detecting the owners on the bus is
    /// the job of the notification server and the tray host (CEL-1-F,
    /// CEL-1-G). Returns whether anything changed, so the caller knows to
    /// ask for a redraw.
    pub fn set_owners(&mut self, owners: NameOwner) -> bool {
        self.owners.replace(owners)
    }

    fn theme(&self) -> Theme {
        celestina_app::theme_of(&Look {
            appearance: self.appearance,
            material: self.material.clone(),
        })
    }

    /// The notification state changed: every Island draws it again. The
    /// banners and the Notifications page extend this.
    fn notifications_changed(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.mark_read_if_viewed();
        // Sync first: the output whose capsule the notices surface holds is
        // redrawn by the lend and the return, which paint the latest state.
        self.sync_banners(ctl);
        // Only while a lend or a return is on its way: the steady lent panel
        // still draws its bar, bell and unread mark included.
        let covered = self
            .banners
            .as_ref()
            .filter(|b| b.handover.answer_pending())
            .map(|b| b.output);
        for surface in self.islands.redraw_targets(covered) {
            if let Some(mut s) = ctl.surface(surface) {
                s.request_redraw();
            }
        }
    }

    /// The notices follow the snapshot's toasts: the surface is created on
    /// the focused output when the first one shows, moves with the focus,
    /// gets the changes and stays until the Island is back at rest (the
    /// release comes from [`App::notice_release`]).
    fn sync_banners(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        let toasts = self.notifications.snapshot().toasts.clone();
        let showing = !toasts.is_empty();
        let wanted = self
            .islands
            .banner_output(focused_output(self.model.as_ref()));
        // A page that opened on the surface's output is the Island's now:
        // the surface yields at once, without its shrink, and a level it
        // showed is not shown again at the bottom.
        if self
            .banners
            .as_ref()
            .is_some_and(|b| self.islands.page_open_on(b.output))
        {
            self.banners_yield(ctl);
            self.island_level = None;
        }
        if showing
            && self
                .banners
                .as_ref()
                .is_some_and(|b| Some(b.output) != wanted)
        {
            self.banners_follow_focus(ctl);
        }
        // The page of the banner output is open: the newest toast is a card
        // at its top and there is no surface for it.
        let route = self.islands.route_notice(wanted, toasts.first(), now);
        for surface in route.redraw {
            if let Some(mut s) = ctl.surface(surface) {
                s.request_redraw();
            }
        }
        self.send_card_holds();
        if route.carded {
            return;
        }
        // The page is still shrinking: the toast waits for the Island to be
        // back at the capsule, or the surface would grow over the page.
        if self.banners.is_none() && wanted.is_some_and(|o| self.islands.page_out_on(o, now)) {
            return;
        }
        if self.banners.is_none() {
            if !showing {
                return;
            }
            self.banners = self.create_banners(ctl);
            // The smoke reads this line from stderr.
            tracing::info!(
                created = self.banners.is_some(),
                toasts = toasts.len(),
                "banners surface requested"
            );
        }
        let Some(banners) = self.banners.as_mut() else {
            return;
        };
        // The toasts first: a new surface flies from what its Island shows,
        // and an empty one would jump to where that is growing to.
        let changed = banners.notice.set_toasts(&toasts, now);
        if let Some(island) = self.islands.island_of(banners.output) {
            banners.notice.set_rest(island.rest_for_notices(), now);
        }
        let hold = banners.notice.take_hold();
        let surface = banners.surface;
        if let Some(command) = hold {
            self.notifications.send(command);
        }
        if banners.notice.needs_frame(changed, now) {
            if let Some(mut s) = ctl.surface(surface) {
                s.request_redraw();
            }
        }
    }

    /// The notices surface on the output niri has focused (else the
    /// first): the Island's rest rect there is what it grows from.
    fn create_banners(&self, ctl: &mut RuntimeCtl<'_>) -> Option<BannerSurface> {
        let output = self
            .islands
            .banner_output(focused_output(self.model.as_ref()))?;
        self.create_banners_on(output, ctl)
    }

    /// The notices surface on `output`, which starts with the level the
    /// display last ordered.
    fn create_banners_on(
        &self,
        output: OutputId,
        ctl: &mut RuntimeCtl<'_>,
    ) -> Option<BannerSurface> {
        let island = self.islands.island_of(output)?;
        let rest = island.shown_for_notices(std::time::Instant::now());
        let height = island.output_height();
        match ctl.create_layer_surface(banners::layer_spec(output, height)) {
            Ok(surface) => Some(BannerSurface {
                output,
                surface,
                notice: {
                    let mut notice =
                        NoticePainter::new(&self.theme(), rest, self.appearance.reduced_motion);
                    notice.set_level(self.island_level, std::time::Instant::now());
                    notice
                },
                handover: Handover::new(),
            }),
            Err(err) => {
                tracing::error!(output = output.0, %err, "no banners on this output");
                None
            }
        }
    }

    /// Where the notices and the pages are, for the display's choice of
    /// output and of position.
    fn osd_placement(&self) -> Placement {
        self.islands.placement(
            self.banners.as_ref().map(|b| b.output),
            std::time::Instant::now(),
        )
    }

    /// Carries out what the display asked of the Island's level: the level
    /// goes to the notices surface (made, for a level alone, on the output
    /// the display chose) and the server's clock is held or released with
    /// it.
    fn level_orders(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        for order in self.osds.take_orders() {
            match order {
                Order::Show(output, level) => {
                    // The page of this output is still out: the Island is
                    // its, and a surface now would grow over it. The display
                    // places a level away from a page that is out, so this
                    // only guards a page that opened since.
                    if self.banners.is_none() && self.islands.page_out_on(output, now) {
                        self.island_level = None;
                        continue;
                    }
                    self.island_level = Some(level);
                    if self.banners.is_none() {
                        self.banners = self.create_banners_on(output, ctl);
                        // The smoke's `notify` phase greps the toasts' line;
                        // a level alone has its own.
                        tracing::info!(
                            created = self.banners.is_some(),
                            "notices surface requested for a level"
                        );
                    }
                }
                Order::Clear => self.island_level = None,
            }
            let level = self.island_level;
            let Some(banners) = self.banners.as_mut() else {
                continue;
            };
            if let Some(island) = self.islands.island_of(banners.output) {
                banners.notice.set_rest(island.rest_for_notices(), now);
            }
            banners.notice.set_level(level, now);
            let hold = banners.notice.take_hold();
            let surface = banners.surface;
            if let Some(command) = hold {
                self.notifications.send(command);
            }
            if let Some(mut s) = ctl.surface(surface) {
                s.request_redraw();
            }
        }
    }

    /// The notices' surface is gone: a hold it kept ends with it, so the
    /// server's expiry runs again.
    fn banners_gone(&mut self, mut gone: BannerSurface) {
        if let Some(command) = gone.notice.release_hover() {
            self.notifications.send(command);
        }
    }

    /// Redraws the panel of `output`.
    fn redraw_output(&self, output: OutputId, ctl: &mut RuntimeCtl<'_>) {
        if let Some(surface) = self.islands.surface_of(output) {
            if let Some(mut s) = ctl.surface(surface) {
                s.request_redraw();
            }
        }
    }

    /// The focus moved to another output while a notice shows: the old
    /// output's panel takes its capsule back, its surface goes on the next
    /// turn, and the new output gets its own (its Island lends the capsule
    /// after the new surface's first frame).
    /// A surface that showed only a level goes the same way, without a
    /// shrink (a known limit: the focus must move within the level's second
    /// and a half, and a notification arrive in it).
    fn banners_follow_focus(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if let Some(output) = self.banners_yield(ctl) {
            tracing::info!(output = output.0, "banners follow the focus");
        }
    }

    /// The notices surface goes without a shrink: its output's panel takes
    /// the capsule back at once (when it was lent), the surface is destroyed
    /// on the next turn and the hold it kept ends. The output it was on.
    fn banners_yield(&mut self, ctl: &mut RuntimeCtl<'_>) -> Option<OutputId> {
        let mut old = self.banners.take()?;
        if self.islands.retire(&mut old.handover, old.output) {
            self.redraw_output(old.output, ctl);
        }
        self.banners_retiring.push(old.surface);
        self.post(Message::NoticeRelease(old.surface));
        if let Some(command) = old.notice.release_hover() {
            self.notifications.send(command);
        }
        Some(old.output)
    }

    /// Tells the server's clock what the cards of the open pages want.
    fn send_card_holds(&mut self) {
        for hold in self.islands.take_card_holds() {
            self.notifications.send(NotificationsCommand::Hover(hold));
        }
    }

    /// A page opened or closed somewhere: the notices follow (a surface
    /// yields to a page that opened, a card goes back to the surface when
    /// its page closes).
    fn pages_changed(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.pages_seen = self.islands.pages_out(std::time::Instant::now());
        self.sync_banners(ctl);
    }

    /// Posts [`Message::PagesChanged`] when the set of open pages is not the
    /// one the notices last saw. Cheap: called after input and frames.
    fn watch_pages(&mut self) {
        self.carry_out_openings();
        let out = self.islands.pages_out(std::time::Instant::now());
        if out != self.pages_seen {
            self.pages_seen = out;
            self.post(Message::PagesChanged);
        }
    }

    /// The first frame of the notices surface is out: its output's panel
    /// lends the capsule, unless nothing is left to show.
    fn notice_lend(&mut self, surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        let Some(banners) = self.banners.as_mut().filter(|b| b.surface == surface) else {
            return;
        };
        let wants = banners.notice.wants_surface(now);
        let output = banners.output;
        let answer = banners.handover.lend(wants);
        self.notice_answer(answer, surface, output, ctl);
    }

    /// The Island is back at rest: the panel takes the capsule back and
    /// redraws it first; the surface goes on the next turn.
    fn notice_rest(&mut self, surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        let Some(banners) = self.banners.as_mut().filter(|b| b.surface == surface) else {
            return;
        };
        let wants = banners.notice.wants_surface(now);
        let output = banners.output;
        let answer = banners.handover.rest(wants);
        self.notice_answer(answer, surface, output, ctl);
    }

    /// Does what the hand-over answered: lend the capsule, or take it back,
    /// redraw the panel and post the release for the next turn.
    fn notice_answer(
        &mut self,
        answer: Answer,
        surface: SurfaceId,
        output: OutputId,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        let (redraw, release) = self.islands.answer(answer, output);
        if redraw {
            self.redraw_output(output, ctl);
        }
        if release {
            self.post(Message::NoticeRelease(surface));
        }
    }

    /// The turn after the capsule came back: the surface goes unless a
    /// notice arrived meanwhile, in which case it is reused.
    fn notice_release(&mut self, surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        if let Some(at) = self.banners_retiring.iter().position(|s| *s == surface) {
            self.banners_retiring.remove(at);
            ctl.destroy_surface(surface);
            return;
        }
        let now = std::time::Instant::now();
        let goes = self.banners.as_ref().is_some_and(|b| {
            b.surface == surface && b.handover.release(b.notice.wants_surface(now))
        });
        if !goes {
            return;
        }
        if let Some(gone) = self.banners.take() {
            ctl.destroy_surface(gone.surface);
            self.banners_gone(gone);
            tracing::info!("banners surface released: no toast left");
        }
    }

    /// What a gesture on the banners asks for.
    fn banners_act(&mut self, actions: Vec<BannerAction>, output: OutputId) {
        for action in actions {
            match action {
                BannerAction::Send(command) => {
                    self.notifications.send(command);
                }
                BannerAction::OpenPage => self.post(Message::OpenNotificationsPage(output)),
            }
        }
    }

    /// The panel on `surface` drew: a notices surface that holds its Island
    /// owes a frame when the line or the card of it changed.
    fn follow_lent_row(&mut self, surface: SurfaceId) {
        let Some(slot) = self.islands.iter_mut().find(|s| s.surface == surface) else {
            return;
        };
        let (rebuilt, output) = (slot.island.take_rebuilt(), slot.output);
        let holder = self
            .banners
            .as_ref()
            .filter(|b| rebuilt && b.output == output && b.handover.holds())
            .map(|b| b.surface);
        if let Some(notices) = holder {
            self.post(Message::NoticeRow(notices));
        }
    }

    /// The Island the notices surface paints changed: it draws again, unless
    /// it is back at rest and about to go.
    fn notice_row(&self, surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        let holds = self
            .banners
            .as_ref()
            .is_some_and(|b| b.surface == surface && b.notice.wants_surface(now));
        if let Some(mut s) = ctl.surface(surface).filter(|_| holds) {
            s.request_redraw();
        }
    }

    /// One frame of the notices surface: the Island growing the notice under
    /// its line, painted over the panel's. When it is out, the
    /// hand-over of the capsule is posted (the panel lends it on the next
    /// loop turn, not in this frame).
    fn notice_frame(&mut self, cx: &mut FrameCx<'_>) {
        let (Some(shared), Some(banners)) = (self.painter.as_ref(), self.banners.as_mut()) else {
            return;
        };
        let Some(island) = self.islands.island_of_mut(banners.output) else {
            return;
        };
        let Ok(mut painter) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; the banners' frame is skipped");
            cx.ctl.request_redraw();
            return;
        };
        let rest = island.rest_for_notices();
        let wants = banners
            .notice
            .frame(cx, &mut painter, rest, island.capsule_tree());
        drop(painter);
        let post = banners.handover.frame(wants).map(|post| match post {
            Post::Lend => Message::NoticeLend(banners.surface),
            Post::Rest => Message::NoticeRest(banners.surface),
        });
        if let Some(message) = post {
            self.post(message);
        }
    }

    /// Opens `page` on `output`'s Island.
    fn open_page_on(&mut self, output: OutputId, page: PageId, ctl: &mut RuntimeCtl<'_>) {
        if self.prompt_claims_keyboard() {
            tracing::info!("island: page not opened while a prompt holds the keyboard");
            return;
        }
        let Some(surface) = self.islands.surface_of(output) else {
            tracing::debug!(output = output.0, "the output is gone: no page to open");
            return;
        };
        let claimed = self.prompt_claims_keyboard();
        if let (Some(island), Some(mut ctl)) = (self.islands.get_mut(surface), ctl.surface(surface))
        {
            // The Island hears the claim before the verb: its own flag is
            // only refreshed on frame and input.
            island.set_keyboard_claimed(claimed);
            island.command(&Verb::IslandOpen(page), &mut ctl);
        }
    }

    fn redraw_all(&self, ctl: &mut RuntimeCtl<'_>) {
        for slot in self.islands.iter() {
            if let Some(mut surface) = ctl.surface(slot.surface) {
                surface.request_redraw();
            }
        }
    }

    fn output_added(&mut self, info: &celestina_wayland::OutputInfo, ctl: &mut RuntimeCtl<'_>) {
        let (anchor, size, bar) = island_shape(self.settings.current(), info.logical_size.0);
        let mut island = Island::new(&info.name, (size.0 as f32, size.1 as f32));
        island.set_bar(&bar);
        island.set_output_height(info.logical_size.1);
        // The shape asked for, logged at creation.
        tracing::info!(output = %info.name, ?anchor, ?size, "island surface requested");
        let spec = island_layer(info.id, anchor, size, island.exclusive_zone());
        match ctl.create_layer_surface(spec) {
            Ok(surface) => self.islands.add(info.id, surface, island),
            Err(err) => tracing::error!(output = %info.name, %err, "no Island on this output"),
        }
        // The new Island knows the devices in force.
        self.share_storage();
        // The new Island draws the media state in force.
        let draw = self.media_sync();
        Self::redraw_surfaces(ctl, &draw);
        // A toast that arrived before any Island existed has no banner yet.
        self.sync_banners(ctl);
    }

    /// The bar's layout changed: every Island lays it out again on its next
    /// frame, on the surface it has; an open page stays as it is.
    fn relayout_bar(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.islands.set_bar(&self.settings.current().bar_layout());
        // The player goes to the bar only while the layout has its piece.
        self.read_live();
        self.redraw_all(ctl);
    }

    fn command(&mut self, verb: Verb, ctl: &mut RuntimeCtl<'_>) {
        match verb {
            Verb::Quit => {
                tracing::info!("quit requested over the bus");
                ctl.stop();
            }
            Verb::IslandToggle | Verb::IslandOpen(_) if self.prompt_claims_keyboard() => {
                tracing::info!(
                    ?verb,
                    "island: not opened while a prompt holds the keyboard"
                );
            }
            Verb::IslandToggle | Verb::IslandOpen(_) | Verb::IslandClose => {
                let target = self
                    .islands
                    .target(self.keyboard, focused_output(self.model.as_ref()));
                let Some(surface) = target else {
                    tracing::info!(?verb, "no output: the verb has no Island");
                    return;
                };
                let claimed = self.prompt_claims_keyboard();
                if let (Some(island), Some(mut ctl)) =
                    (self.islands.get_mut(surface), ctl.surface(surface))
                {
                    // The Island hears the claim before the verb.
                    island.set_keyboard_claimed(claimed);
                    island.command(&verb, &mut ctl);
                }
            }
            Verb::Caffeine(_) | Verb::NightLight(_) | Verb::Session(_) => {
                let Some(handle) = self.energy.get() else {
                    tracing::warn!(?verb, "no energy handle: the verb does nothing");
                    return;
                };
                // The snapshot is written before the session ends.
                if freezes_session(&verb) {
                    if let Some(restore) = self.session_restore.get() {
                        restore.freeze();
                    }
                }
                if let Some(outcome) = energy::verbs::run(verb, &mut self.settings, handle) {
                    outcome.log();
                }
            }
            Verb::Lock | Verb::LockAndSuspend => match self.lock.get() {
                Some(handle) => {
                    handle.verb(&verb);
                }
                None => tracing::warn!(?verb, "no lock handle: the verb does nothing"),
            },
            Verb::Clipboard(_) => self.clipboard_verb(&verb),
            Verb::Volume(_) | Verb::Microphone(_) | Verb::Brightness { .. } => {
                let focused = focused_output(self.model.as_ref());
                let outcome = match self.osds.runtime().get() {
                    Some(runtime) => {
                        level_verbs::run(&verb, runtime, &self.controls.readings, focused)
                    }
                    None => level_verbs::run(&verb, &NoWorkers, &self.controls.readings, focused),
                };
                if let Some(outcome) = outcome {
                    outcome.log();
                }
            }
            Verb::LiveCommandStart { token, pid, label } => {
                if self.settings.current().island.command_enabled {
                    let windows = self.model.as_ref().map_or(&[][..], |model| &model.windows);
                    self.live_commands
                        .start(token, pid, label, unix_ms(), &Procfs, windows);
                    self.follow_commands(ctl);
                }
            }
            Verb::LiveCommandEnd { token, status } => {
                let done_ms = self.settings.current().island.command_done_ms;
                self.live_commands
                    .end(token, status, unix_ms(), done_ms.into());
                self.follow_commands(ctl);
            }
            Verb::BubblesSelect => self.select_bubbles(ctl),
            Verb::BubblesMinimize | Verb::PhoneMedia(_) => {
                self.bubbles_and_phone_verb(&verb);
            }
            Verb::LauncherToggle => {
                self.close_overview(ctl);
                self.toggle_launcher(ctl);
            }
            Verb::Overview(presence) => self.overview_verb(OverviewMode::Desktop, presence, ctl),
            Verb::Shortcuts(presence) => self.overview_verb(OverviewMode::Shortcuts, presence, ctl),
            Verb::WallpaperSet { .. }
            | Verb::WallpaperNext(_)
            | Verb::WallpaperPrev(_)
            | Verb::WallpaperMode(_)
            | Verb::WallpaperRetry => {
                self.wallpapers
                    .command(&verb, &mut self.settings, ctl, self.painter.as_ref());
            }
            Verb::NotificationsDismissAll => {
                self.notifications.send(NotificationsCommand::DismissAll);
            }
            Verb::NotificationsClear => {
                self.notifications.send(NotificationsCommand::Clear);
            }
            Verb::NotificationsToggle if self.prompt_claims_keyboard() => {
                tracing::info!("notifications: not toggled while a prompt holds the keyboard");
            }
            Verb::NotificationsToggle => {
                let target = self
                    .islands
                    .target(self.keyboard, focused_output(self.model.as_ref()));
                let Some(surface) = target else {
                    tracing::info!(?verb, "no output: the verb has no Island");
                    return;
                };
                let claimed = self.prompt_claims_keyboard();
                if let (Some(island), Some(mut ctl)) =
                    (self.islands.get_mut(surface), ctl.surface(surface))
                {
                    // The Island hears the claim before the verb.
                    island.set_keyboard_claimed(claimed);
                    let toggle = island.notifications_toggle_verb();
                    island.command(&toggle, &mut ctl);
                }
            }
        }
    }

    /// Closes the open launcher (or the open selector: one overlay at a
    /// time), or opens one on the output with the keyboard: the Island
    /// holding it, else niri's focused output, else the first. The surface
    /// is created now and destroyed on close.
    fn toggle_launcher(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if let Some(open) = self.launcher.take() {
            tracing::info!("launcher: closed by the command");
            close_surface(open.surface(), ctl);
            drop(open);
            self.free_launcher_textures();
            return;
        }
        if self.prompt_claims_keyboard() {
            tracing::info!("launcher: not opened while a prompt holds the keyboard");
            return;
        }
        let Some((surface, output)) = self.overlay_surface(ctl) else {
            return;
        };
        let mut open = Launcher::new(
            surface,
            output,
            &self.theme(),
            self.appearance.reduced_motion,
            self.usage.scores(launcher::usage::unix_now()),
            Locale::from_env(),
            self.settings.current().launcher.view,
            &self.index,
            &launcher_context(
                self.model.as_ref(),
                &self.bubbles_state,
                &self.clipboard_state,
                self.settings.current(),
            ),
        );
        // Textures a launcher closed elsewhere left behind go first.
        self.free_launcher_textures();
        open.set_can_copy(self.clipboard.get().is_some_and(ClipboardDuty::running));
        open.set_files_source(
            launcher::lookup::home(),
            launcher::lookup::post_to(self.sender.get().cloned()),
        );
        open.set_texture_bin(Rc::clone(&self.launcher_textures));
        if let Some(mut s) = ctl.surface(surface) {
            open.opened(&mut s);
        }
        tracing::info!(
            output = output.0,
            entries = self.index.len(),
            "launcher: opened"
        );
        self.launcher = Some(open);
    }

    /// Starts the application with desktop id `id` the way the launcher does
    /// (never recorded as a launch). An id the session's applications lack is
    /// logged and nothing starts.
    fn open_app(&self, id: &str) {
        let Some(entry) = self.index.iter().find(|entry| entry.id == id) else {
            tracing::warn!(%id, "an Island row names an application the session lacks");
            return;
        };
        match launcher::spawn::spawn(entry) {
            Ok(()) => tracing::info!(%id, "island: application started"),
            Err(err) => tracing::warn!("island: {}", error_chain(&err)),
        }
    }

    /// `bubbles select` (`Mod+K`): closes the open
    /// selector (a toggle), or opens one where the launcher opens. The
    /// launcher of applications, if open, is replaced by it: one overlay at
    /// a time. With the bubbles duty off nothing happens but a journal line.
    fn select_bubbles(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if let Some(open) = self.launcher.take_if(|l| l.is_selector()) {
            tracing::info!("bubbles select: closed by the command");
            close_surface(open.surface(), ctl);
            return;
        }
        if self.settings.current().duties.bubbles != Duty::On {
            tracing::info!("bubbles select: the bubbles duty is off; nothing was done");
            return;
        }
        if self.prompt_claims_keyboard() {
            tracing::info!("bubbles select: not opened while a prompt holds the keyboard");
            return;
        }
        // One overlay at a time: an open overview goes, as it does for the
        // launcher's toggle.
        self.close_overview(ctl);
        if let Some(open) = self.launcher.take() {
            tracing::info!("launcher: replaced by the bubbles selector");
            close_surface(open.surface(), ctl);
            drop(open);
            self.free_launcher_textures();
        }
        let Some((surface, output)) = self.overlay_surface(ctl) else {
            return;
        };
        let open = Launcher::selector(
            surface,
            output,
            &self.theme(),
            self.appearance.reduced_motion,
            &self.bubbles_state,
        );
        if let Some(mut s) = ctl.surface(surface) {
            open.opened(&mut s);
        }
        tracing::info!(
            output = output.0,
            windows = self.bubbles_state.windows.len(),
            link = ?self.bubbles_state.link,
            "bubbles select: opened"
        );
        self.launcher = Some(open);
    }

    /// A new overlay surface for the launcher or the selector, on the
    /// output with the keyboard: the Island holding it, else niri's focused
    /// output, else the first.
    fn overlay_surface(&self, ctl: &mut RuntimeCtl<'_>) -> Option<(SurfaceId, OutputId)> {
        let output = self
            .islands
            .target(self.keyboard, focused_output(self.model.as_ref()))
            .and_then(|surface| self.islands.output_of(surface));
        let Some(output) = output else {
            tracing::info!("launcher: no output to open on");
            return None;
        };
        // The whole output, the Island's band included: -1 ignores every
        // exclusive zone and pushes no window; the card is centred inside.
        let spec = LayerSpec {
            output: Some(output),
            namespace: launcher::NAMESPACE,
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        };
        match ctl.create_layer_surface(spec) {
            Ok(surface) => Some((surface, output)),
            Err(err) => {
                tracing::error!(%err, "launcher: no surface");
                None
            }
        }
    }

    /// The launcher asked for `action` during an input call: it is closed
    /// now (its text input off, the keyboard released) and its surface is
    /// destroyed when the posted [`Message::LauncherClosed`] arrives, which
    /// also runs a chosen switch.
    fn launcher_acted(&mut self, action: LauncherAction, ctl: &mut SurfaceCtl<'_>) {
        let Some(open) = self.launcher.take() else {
            return;
        };
        Launcher::closing(ctl);
        ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
        let switch = match action {
            LauncherAction::Launch(entry) => {
                match launcher::spawn::spawn(&entry) {
                    Ok(()) => {
                        tracing::info!(id = %entry.id, "launcher: launched");
                        self.usage.record(&entry.id, launcher::usage::unix_now());
                    }
                    Err(err) => tracing::warn!("launcher: {}", error_chain(&err)),
                }
                None
            }
            LauncherAction::Switch(switch) => Some(switch),
            LauncherAction::Focus(window_id) => {
                self.request(NiriRequest::FocusWindow(window_id));
                None
            }
            LauncherAction::OpenUrl(url) => {
                // The URL holds what was typed: it stays out of the log.
                match launcher::spawn::open(std::ffi::OsStr::new(&url)) {
                    Ok(()) => tracing::info!("launcher: web search opened"),
                    Err(err) => tracing::warn!("launcher: {}", error_chain(&err)),
                }
                None
            }
            // No bubble to travel from: no anchor (D3).
            LauncherAction::OpenPath(path) => {
                // The path stays out of the log. A found path is absolute,
                // so it can never read as an option of the opener.
                if path.is_absolute() {
                    match launcher::spawn::open(path.as_os_str()) {
                        Ok(()) => tracing::info!("launcher: file opened"),
                        Err(err) => tracing::warn!("launcher: {}", error_chain(&err)),
                    }
                } else {
                    tracing::warn!("launcher: a relative path was not opened");
                }
                None
            }
            LauncherAction::Restore(window_id) => {
                self.restore_window(window_id, "", None);
                None
            }
            LauncherAction::RequestClose(window_id) => {
                // Not a closing action; `launcher_input` keeps it out.
                self.close_window(window_id);
                None
            }
            // Not a closing action; `launcher_input` keeps it out.
            LauncherAction::Copy(_)
            | LauncherAction::ClipSelect { .. }
            | LauncherAction::SetView(_)
            | LauncherAction::Close => None,
        };
        let closed = Message::LauncherClosed {
            surface: open.surface(),
            output: open.output(),
            switch,
        };
        match self.sender.get().map(|sender| sender.send(closed)) {
            Some(Ok(())) => {}
            _ => {
                tracing::warn!("launcher: the loop cannot be reached; its surface stays until exit")
            }
        }
    }

    /// Runs `switch` chosen in the launcher on `output`: opens the page on
    /// that output's Island, or turns do-not-disturb over as the
    /// Notifications page's switch does.
    fn run_switch(&mut self, switch: Switch, output: OutputId, ctl: &mut RuntimeCtl<'_>) {
        tracing::info!(?switch, "launcher: switch chosen");
        let Some(page) = switch.page() else {
            if self.owners.notifications.is_some() {
                tracing::info!("do-not-disturb is held by another program; not changed");
                return;
            }
            let on = !self.settings.current().do_not_disturb;
            if self.set_do_not_disturb(on) {
                self.redraw_all(ctl);
            }
            return;
        };
        if self.prompt_claims_keyboard() {
            tracing::info!("launcher: switch dropped while a prompt holds the keyboard");
            return;
        }
        let Some(surface) = self.islands.surface_on(output).or_else(|| {
            self.islands
                .target(None, focused_output(self.model.as_ref()))
        }) else {
            return;
        };
        let claimed = self.prompt_claims_keyboard();
        if let (Some(island), Some(mut ctl)) = (self.islands.get_mut(surface), ctl.surface(surface))
        {
            // The Island hears the claim before the verb: its own flag is
            // only refreshed on frame and input.
            island.set_keyboard_claimed(claimed);
            island.command(&Verb::IslandOpen(page), &mut ctl);
        }
    }

    /// Sets do-not-disturb durably and tells the notification server, which
    /// holds the banners back while it is on (it also reads the setting once
    /// at its start); whether it is now `on` and changed. The one owner of
    /// the flag: the menu, the Notifications page and the launcher's switch
    /// all come here, and each redraws with the control it holds.
    fn set_do_not_disturb(&mut self, on: bool) -> bool {
        match self.settings.set_do_not_disturb(on) {
            Ok(changed) => {
                tracing::info!(on, changed, "do-not-disturb set");
                self.notifications.send(NotificationsCommand::SetQuiet(on));
                changed
            }
            Err(err) => {
                tracing::warn!(on, "do-not-disturb not changed: {}", error_chain(&err));
                false
            }
        }
    }

    /// A search the Island asked for: the worker asks the service. A worker
    /// that is not there, busy or gone answers the failure at once, so the
    /// Island never waits for an answer that cannot come.
    fn search_place(&mut self, id: u64, typed: String) {
        let sent = self
            .places
            .get()
            .map_or(Err(()), |places| places.search(id, typed).map_err(|_| ()));
        if sent.is_err() {
            tracing::warn!("the place search was not taken; it fails at once");
            self.post(Message::Places(PlacesAnswer { id, places: None }));
        }
    }

    /// The Island's actions after its input: compositor requests.
    fn act(
        &mut self,
        actions: Vec<IslandAction>,
        surface: SurfaceId,
        shared: &SharedPainter,
        ctl: &mut SurfaceCtl<'_>,
    ) {
        for action in actions {
            match action {
                IslandAction::FocusWorkspace(id) => self.request(NiriRequest::FocusWorkspace(id)),
                IslandAction::FocusWindow(id) => self.request(NiriRequest::FocusWindow(id)),
                IslandAction::Notification(command) => {
                    self.notifications.send(command);
                }
                IslandAction::ClearNotifications => {
                    self.notifications.send(NotificationsCommand::Clear);
                }
                IslandAction::ToggleDoNotDisturb => {
                    // The page disables its switch while another program
                    // holds the flag; this keeps the rule if one slips by.
                    if self.owners.notifications.is_some() {
                        tracing::info!("do-not-disturb is held by another program; not changed");
                        continue;
                    }
                    let on = !self.settings.current().do_not_disturb;
                    if self.set_do_not_disturb(on) {
                        // The open page shows the switch: draw it again.
                        // Other outputs' Islands pick it up on their next
                        // frame.
                        ctl.request_redraw();
                    }
                }
                IslandAction::SearchPlace { id, typed } => self.search_place(id, typed),
                IslandAction::ChoosePlace(place) => self.post(Message::PlaceChosen(place)),
                IslandAction::Live { id, kind, action } => self.live_action(id, kind, action),
                IslandAction::Drag { what, serial } => self.drag_out(what, serial, ctl),
                IslandAction::Privacy(act) => self.privacy_action(act),
                IslandAction::KeptWindows => self.post(Message::KeptOpen(surface)),
                IslandAction::Kept(act) => self.kept_act(act, surface),
                IslandAction::Clipboard(verb) => self.clipboard_verb(&Verb::Clipboard(verb)),
                IslandAction::PhoneMedia(kind) => self.phone_media(kind),
                IslandAction::Phone(action) => self.phone_action(action),
                IslandAction::Media(command) => self.media_command(command),
                IslandAction::Recording(command) => self.recording_command(command),
                IslandAction::Tray(command) => self.tray_command(command),
                IslandAction::OpenApp(id) => self.open_app(id),
                IslandAction::Connectivity(action) => {
                    if self.connectivity_request(action) {
                        // The Island that asked shows the pending row now;
                        // the others pick it up with the worker's news.
                        ctl.request_redraw();
                    }
                }
                IslandAction::Pairing { device, answer } => {
                    if self.answer_pairing(&device, answer).is_some() {
                        ctl.request_redraw();
                    }
                }
                IslandAction::PairingDropped { device } => self.drop_pairing(&device),
                IslandAction::Push {
                    device,
                    push,
                    accept,
                } => self.answer_push(&device, push, accept),
                IslandAction::CancelTransfer => self.cancel_transfer(),
                IslandAction::SecretJoin(join) => {
                    if self.secret_join_request(join.into_join()) {
                        // As for an action: the row shows pending now.
                        ctl.request_redraw();
                    }
                }
                IslandAction::OpenPortal => self.open_portal(),
                IslandAction::AskTrayMenu { item, at } => {
                    // Only a window that holds the menu has a use for it: a
                    // row of the hidden-apps window or of the Tray page has
                    // none until its card exists.
                    let held = self
                        .islands
                        .get_mut(surface)
                        .is_some_and(|island| island.tray_menus_held().contains(&item));
                    if !held {
                        tracing::debug!("a tray menu asked for with no window to hold it");
                        continue;
                    }
                    // The old request needs no give-up when its window is not
                    // held any more (the sync closes its item); one whose
                    // window still waits on it, on another output, would wait
                    // for ever: it gets the shell's entry or its failure.
                    let request = PendingMenu {
                        surface,
                        item: item.clone(),
                        until: None,
                    };
                    let held = self.held_tray_menus();
                    if let Some(stranded) = Pending::replace(&mut self.pending_menu, request, &held)
                    {
                        self.post(Message::TrayMenuStranded(stranded.surface, stranded.item));
                    }
                    self.tray_command(TrayCommand::OpenMenu(item, at.0, at.1));
                }
                IslandAction::TrayShellEntry(item, entry) => {
                    // The shell's own entry is not the app's: the loop
                    // writes the list and every bar follows.
                    self.post(Message::TrayShellEntry(item, entry));
                }
                IslandAction::Audio(_) | IslandAction::Brightness(_) => {
                    self.level_action(action, surface);
                }
                IslandAction::OpenLevelSheet { kind, piece } => {
                    self.open_level(kind, piece, surface, shared, ctl);
                }
                // No popup grab is held, so the verb goes out at once; the
                // lock maps over the closing sheet.
                IslandAction::Session(action) => self.post(Message::Command(action.verb())),
                IslandAction::CheckUpdates(trigger) => {
                    if let Some(provider) = self.updates_provider.get() {
                        provider.request(trigger);
                    }
                }
                IslandAction::UpdateInTerminal => {
                    let argv = launcher::spawn::update_command(
                        self.paru_missing,
                        launcher::spawn::on_search_path("malaquita").as_deref(),
                    );
                    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                    if let Err(err) = launcher::spawn::spawn_command(&argv) {
                        tracing::warn!(%err, "updates: the update did not start");
                    }
                }
                IslandAction::UpdateFlatpakInTerminal => {
                    let argv = launcher::spawn::flatpak_update_command(
                        launcher::spawn::on_search_path("malaquita").as_deref(),
                    );
                    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
                    if let Err(err) = launcher::spawn::spawn_command(&argv) {
                        tracing::warn!(%err, "updates: the update did not start");
                    }
                }
                IslandAction::Storage(action) => self.storage_action(&action),
                IslandAction::Peripherals(PeripheralsAction::OpenTurmalina) => {
                    self.open_turmalina();
                }
            }
        }
    }

    /// A connectivity page's row or piece asked for `action`: checked by the
    /// app's state, queued on its worker only if the state accepts it, or
    /// the editing UI started. Every Island gets the new state; returns
    /// whether it changed (the row shows pending, a refusal, a failure or the
    /// editor's note).
    fn connectivity_request(&mut self, action: celestina_shell::connectivity::Action) -> bool {
        self.forward_connectivity(action).is_some()
    }

    /// [`App::connectivity_request`], answering the surfaces whose Island
    /// shows the change, `None` when nothing changed.
    fn forward_connectivity(
        &mut self,
        action: celestina_shell::connectivity::Action,
    ) -> Option<Vec<SurfaceId>> {
        let forwarded = match self.connectivity_handle.try_borrow() {
            Ok(handle) => connectivity::forward(&mut self.connectivity, handle.as_ref(), action),
            Err(_) => connectivity::forward(&mut self.connectivity, None, action),
        };
        if let Forwarded::Editor(editor) = forwarded {
            connectivity::editor::launch(&mut self.connectivity, editor);
        }
        self.share_connectivity()
    }

    /// [`App::connectivity_request`] for a join with a payload (a typed
    /// password, a hidden network's name): the state checks the action that
    /// permits it and marks its row, and only a permitted join reaches the
    /// network lane. The join is moved all the way; one that is not queued
    /// is dropped unread.
    fn secret_join_request(&mut self, join: connectivity::SecretJoin) -> bool {
        match self.connectivity_handle.try_borrow() {
            Ok(handle) => {
                connectivity::forward_secret(&mut self.connectivity, handle.as_ref(), join)
            }
            Err(_) => connectivity::forward_secret(&mut self.connectivity, None, join),
        };
        self.share_connectivity().is_some()
    }

    /// The person's answer to a pairing question (or the cancel of one):
    /// the agent gets it, and a cancel is remembered so the failure it ends
    /// in shows no note. The surfaces that show the change, or `None`.
    fn answer_pairing(
        &mut self,
        device: &celestina_shell::connectivity::BtAddress,
        answer: connectivity::PairingAnswer,
    ) -> Option<Vec<SurfaceId>> {
        let request = self.asks.pairing_request(device)?;
        let cancelled = answer == connectivity::PairingAnswer::Cancel
            && self.connectivity.mark_pairing_cancelled(device);
        self.asks.answered(connectivity::AskAgent::Pairing, device);
        self.send_pairing_answer(device, request, answer);
        if cancelled {
            self.share_connectivity()
        } else {
            None
        }
    }

    /// The Island gave a pairing question up (it could not be shown, or its
    /// output went): the agent gets a cancel, and the failure it ends in
    /// still shows its note, since no person cancelled.
    fn drop_pairing(&mut self, device: &celestina_shell::connectivity::BtAddress) {
        let Some(request) = self.asks.pairing_request(device) else {
            return;
        };
        self.asks.answered(connectivity::AskAgent::Pairing, device);
        self.send_pairing_answer(device, request, connectivity::PairingAnswer::Cancel);
    }

    /// The person's answer to an incoming file's ask (or the Island's refusal
    /// of one it could not show): the obex agent gets it.
    fn answer_push(
        &mut self,
        device: &celestina_shell::connectivity::BtAddress,
        push: u64,
        accept: bool,
    ) {
        self.asks.answered(connectivity::AskAgent::Files, device);
        match self.connectivity_handle.try_borrow() {
            Ok(handle) => match handle.as_ref() {
                Some(handle) => handle.answer_push(device, push, accept),
                None => tracing::debug!("connectivity: no workers; the push answer is dropped"),
            },
            Err(_) => tracing::warn!("the connectivity slot is in use; the push answer is lost"),
        }
    }

    /// The person pressed "Cancelar" on the file that arrives: its end comes
    /// back as [`connectivity::ConnectivityEvent::TransferFailed`].
    fn cancel_transfer(&mut self) {
        match self.connectivity_handle.try_borrow() {
            Ok(handle) => match handle.as_ref() {
                Some(handle) => handle.cancel_transfer(),
                None => tracing::debug!("connectivity: no workers; the transfer cancel is dropped"),
            },
            Err(_) => {
                tracing::warn!("the connectivity slot is in use; the transfer cancel is lost")
            }
        }
    }

    /// Carries out what [`connectivity::asks::Asks`] decided for the ask an
    /// agent waits on.
    fn apply_ask_reply(&mut self, reply: connectivity::asks::Reply) {
        use connectivity::asks::Reply;
        match reply {
            Reply::Pairing {
                device,
                request,
                answer,
            } => self.send_pairing_answer(&device, request, answer),
            Reply::Push { device, push } => self.answer_push(&device, push, false),
            Reply::CancelPair(device) => {
                self.connectivity_request(celestina_shell::connectivity::Action::CancelPair(
                    device,
                ));
            }
        }
    }

    /// The session locked or unlocked: a Bluetooth ask open at lock time is
    /// refused and its step closes; at unlock one notice per refusal made
    /// meanwhile is posted.
    fn bluetooth_lock(&mut self, locked: bool, ctl: &mut RuntimeCtl<'_>) {
        if !locked {
            for notice in self.asks.session_open() {
                if !self.raise_notice(notice) {
                    tracing::info!("bluetooth: a notice of a refusal while locked was not posted");
                }
            }
            return;
        }
        let state = &self.connectivity;
        if let Some(reply) = self.asks.lock(|device| bluetooth_alias(state, device)) {
            self.apply_ask_reply(reply);
        }
        let surfaces: Vec<SurfaceId> = self.islands.iter().map(|slot| slot.surface).collect();
        for surface in surfaces {
            let passkey = match (self.islands.get_mut(surface), ctl.surface(surface)) {
                (Some(island), Some(mut surface)) => island.pairing_close(&mut surface),
                _ => None,
            };
            // Locked by now, so arriving refuses and records it.
            let state = &self.connectivity;
            let refused = passkey.and_then(|ask| {
                self.asks
                    .arrive(&ask, |device| bluetooth_alias(state, device))
            });
            if let Some(reply) = refused {
                self.apply_ask_reply(reply);
            }
        }
    }

    /// Hands `answer` to the pairing agent.
    fn send_pairing_answer(
        &self,
        device: &celestina_shell::connectivity::BtAddress,
        request: u64,
        answer: connectivity::PairingAnswer,
    ) {
        match self.connectivity_handle.try_borrow() {
            Ok(handle) => match handle.as_ref() {
                Some(handle) => handle.answer_pairing(device, request, answer),
                None => tracing::debug!("connectivity: no workers; the pairing answer is dropped"),
            },
            Err(_) => tracing::warn!("the connectivity slot is in use; the pairing answer is lost"),
        }
    }

    /// The captive-portal notice's control: opens the login page with the
    /// session's default application. The page is the one the app's own
    /// state holds, never one a view named, and the journal says only that
    /// it could not be opened.
    fn open_portal(&self) {
        let Some(page) = portal_page(&self.connectivity) else {
            tracing::info!("connectivity: no portal page to open; nothing was done");
            return;
        };
        if launcher::spawn::open(std::ffi::OsStr::new(page)).is_err() {
            tracing::warn!("connectivity: the portal page could not be opened");
        }
    }

    /// Asks for what the pages that opened since the last look ask of the
    /// app at their opening (the Network page's scan), when no input handed
    /// it over: a command or a frame opened the page.
    fn carry_out_openings(&mut self) {
        for action in self.islands.take_openings() {
            // No input is at hand to draw the change (the scan's word).
            let surfaces = match action {
                IslandAction::Connectivity(action) => self.forward_connectivity(action),
                IslandAction::Pairing { device, answer } => self.answer_pairing(&device, answer),
                IslandAction::PairingDropped { device } => {
                    self.drop_pairing(&device);
                    None
                }
                IslandAction::Push {
                    device,
                    push,
                    accept,
                } => {
                    self.answer_push(&device, push, accept);
                    None
                }
                IslandAction::CancelTransfer => {
                    self.cancel_transfer();
                    None
                }
                _ => None,
            };
            if let Some(surfaces) = surfaces {
                self.post_shelf_redraw(surfaces);
            }
        }
    }

    /// Gives every Island the app's connectivity state; the surfaces whose
    /// Island shows it, or `None` when nothing changed for any.
    fn share_connectivity(&mut self) -> Option<Vec<SurfaceId>> {
        let shown: Vec<SurfaceId> = self
            .islands
            .slots
            .iter_mut()
            .filter_map(|slot| {
                slot.island
                    .set_connectivity(&self.connectivity)
                    .then_some(slot.surface)
            })
            .collect();
        (!shown.is_empty()).then_some(shown)
    }

    /// A connectivity worker's news: applied to the state, and only a change
    /// reaches the Islands that show it, so unchanged news costs no frame.
    fn connectivity_event(
        &mut self,
        event: &connectivity::ConnectivityEvent,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        if let connectivity::ConnectivityEvent::Pairing(ask) = event {
            self.pairing_event(ask, ctl);
            return;
        }
        self.transfer_ended(event);
        if !self.connectivity.apply(event) {
            return;
        }
        self.refresh_live(ctl);
        for surface in self.share_connectivity().unwrap_or_default() {
            if let Some(mut surface) = ctl.surface(surface) {
                surface.request_redraw();
            }
        }
    }

    /// A file's end (arrived, or not) is a notice of the shell's.
    fn transfer_ended(&mut self, event: &connectivity::ConnectivityEvent) {
        use connectivity::ConnectivityEvent as Event;
        let notice = match event {
            Event::TransferDone { name, size, path } => Some(self.received.done(name, *size, path)),
            Event::TransferFailed { name, alias, end } => self.received.failed(name, alias, *end),
            Event::ObexUnavailable => {
                tracing::info!("bluetooth: no file can be received");
                None
            }
            _ => None,
        };
        if let Some(notice) = notice {
            if !self.raise_notice(notice) {
                tracing::info!("bluetooth: the notice of a file was not posted");
            }
        }
    }

    /// What became of a Bluetooth notice: "Abrir" and "Mostrar en la
    /// carpeta" of a received file open what the notice named, and close it.
    fn bluetooth_notice(&mut self, event: ShellNoticeEvent) {
        match event {
            ShellNoticeEvent::Invoked { origin, key } => {
                let Some(open) = self.received.invoked(origin.slot, &key) else {
                    return;
                };
                if let Err(err) = launcher::spawn::open(open.target.as_os_str()) {
                    tracing::info!(kind = ?std::mem::discriminant(&err), "bluetooth: the file was not opened");
                }
                self.notifications
                    .send(NotificationsCommand::CloseOwn(open.origin));
            }
            ShellNoticeEvent::Closed { origin, .. } => self.received.closed(origin.slot),
        }
    }

    /// BlueZ's pairing question (or the withdrawal of one). The state keeps
    /// no question, so an Island must take it:
    ///
    /// - A withdrawal goes to every Island, which closes the step it shows
    ///   with no answer.
    /// - A question goes to the Island that already shows the Bluetooth
    ///   page, else to the one a verb would reach (the keyboard's, then the
    ///   focused output's, then the first); that Island opens the Bluetooth
    ///   page by itself when it is not shown ([`Island::pairing_ask`]), as
    ///   the shell has no notification of its own with an action to ask
    ///   with. With no Island, the question is cancelled.
    fn pairing_event(&mut self, ask: &connectivity::PairingAsk, ctl: &mut RuntimeCtl<'_>) {
        // A locked session shows nothing: the ask is refused and recorded.
        let state = &self.connectivity;
        if let Some(reply) = self
            .asks
            .arrive(ask, |device| bluetooth_alias(state, device))
        {
            self.apply_ask_reply(reply);
            return;
        }
        let claimed = self.prompt_claims_keyboard();
        let surfaces: Vec<SurfaceId> = match ask {
            connectivity::PairingAsk::Withdrawn(_) => {
                self.islands.iter().map(|slot| slot.surface).collect()
            }
            _ => {
                let shown = self
                    .islands
                    .iter()
                    .find(|slot| slot.island.shows_bluetooth())
                    .map(|slot| slot.surface);
                let target = shown.or_else(|| {
                    self.islands
                        .target(self.keyboard, focused_output(self.model.as_ref()))
                });
                target.into_iter().collect()
            }
        };
        let mut asked = false;
        for surface in &surfaces {
            if let (Some(island), Some(mut surface)) =
                (self.islands.get_mut(*surface), ctl.surface(*surface))
            {
                // The Island hears the claim before it opens a page.
                island.set_keyboard_claimed(claimed);
                island.pairing_ask(ask, &mut surface);
                asked = true;
            }
        }
        if !asked {
            tracing::info!("connectivity: a pairing question nothing can show; it is cancelled");
            match ask {
                // A file's ask waits on the obex agent, not the pairing one.
                connectivity::PairingAsk::Push(push) => {
                    self.answer_push(&push.device, push.push, false);
                }
                _ => {
                    if let Some(device) = ask.device() {
                        self.drop_pairing(device);
                    }
                }
            }
        }
        self.carry_out_openings();
    }

    /// Posts a [`Message::SyncCatchers`] when an Island shows (or stopped
    /// showing) something its catcher does not match. Every change of what is shown comes with a frame or an input
    /// call on its surface, which is where this runs.
    fn catchers_due(&self) {
        let now = std::time::Instant::now();
        let due = self
            .islands
            .iter()
            .any(|slot| slot.island.wants_catcher(now) != self.catchers.has(slot.surface));
        if due {
            self.post(Message::SyncCatchers);
        }
    }

    /// Maps a catcher under every Island that shows something and destroys
    /// the ones whose Island shows nothing.
    fn sync_catchers(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let now = std::time::Instant::now();
        for slot in self.islands.iter() {
            let wants = slot.island.wants_catcher(now);
            match (wants, self.catchers.has(slot.surface)) {
                (true, false) => match ctl.create_layer_surface(catcher::spec(slot.output)) {
                    Ok(surface) => self.catchers.add(slot.surface, slot.output, surface),
                    Err(err) => {
                        tracing::error!(output = slot.output.0, %err, "no catcher on this output");
                    }
                },
                (false, true) => {
                    if let Some(surface) = self.catchers.take(slot.surface) {
                        ctl.destroy_surface(surface);
                    }
                }
                _ => {}
            }
            // A catcher follows its Island's asked height (CEL-D-027).
            if let Some(mut catcher) = self.catchers.of(slot.surface).and_then(|c| ctl.surface(c)) {
                catcher.request_redraw();
            }
        }
    }

    /// A press on the catcher `pressed`: its Island closes whatever it shows
    /// (the page, the sheet, what waits), as a press outside the sheet does.
    fn catcher_pressed(&mut self, pressed: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
        let Some(island) = self.catchers.island_of(pressed) else {
            return;
        };
        let (Some(mut surface), Some(slot)) = (
            ctl.surface(island),
            self.islands.slots.iter_mut().find(|s| s.surface == island),
        ) else {
            return;
        };
        slot.island.command(&Verb::IslandClose, &mut surface);
    }

    /// What is on the Notifications page counts as seen: while an Island
    /// shows it, unread notifications are marked read.
    fn mark_read_if_viewed(&mut self) {
        if self.notifications.snapshot().unread > 0
            && self.islands.iter().any(|s| s.island.shows_notifications())
        {
            // Seen here and now: the next frame draws it read, before the
            // worker's own snapshot says so.
            self.notifications.mark_viewed();
        }
    }

    /// Queues `command` for the tray host; a refusal (queue full, host
    /// stopped because another program holds the watcher) is logged once.
    fn tray_command(&mut self, command: TrayCommand) {
        let Some(tray) = self.tray.get() else {
            tracing::debug!(?command, "no tray host: the command is dropped");
            return;
        };
        if let Err(refused) = tray.command(command) {
            if !self.tray_refusal_logged {
                self.tray_refusal_logged = true;
                tracing::warn!(
                    ?refused,
                    "the tray host refused a command (its queue is full or it stopped); later refusals are not logged"
                );
            }
        }
    }

    /// The tray host's news: the owner of the watcher name, the items, or a
    /// menu the last right click asked for.
    fn tray_event(&mut self, event: TrayEvent, ctl: &mut RuntimeCtl<'_>) {
        match event {
            TrayEvent::Owner(tray) => {
                let owners = NameOwner {
                    notifications: self.owners.notifications.clone(),
                    tray,
                };
                if self.set_owners(owners) {
                    self.redraw_all(ctl);
                }
            }
            TrayEvent::Items(items) => {
                let arrived = self.tray_arrivals.take(&items, Instant::now());
                if self.tray_items.replace(items) {
                    let layout = self.settings.current().bar_layout();
                    for item in
                        hidden_arrivals(arrived, &self.tray_items.items, &layout.tray_hidden)
                    {
                        for slot in self.islands.iter_mut() {
                            slot.island.tray_arrived(&item);
                        }
                    }
                    self.redraw_all(ctl);
                }
            }
            TrayEvent::Menu(item, menu) => self.tray_menu_event(&item, menu, ctl),
            TrayEvent::NoMenu(item) => {
                // The host already asked the app for its own menu; the shell
                // shows its window with the one entry, or closes it when
                // there is none (an app that shows its own menu takes the
                // pointer anyway).
                if let Some(pending) = self.pending_menu.take_if(|p| p.item == item) {
                    self.shell_entry_alone(&pending, ctl);
                }
            }
        }
    }

    /// A menu of `item` from the host: a window that shows it already
    /// refreshes in place (a republished menu, or the submenu an
    /// `AboutToShow` filled); else the window waiting for it opens to its
    /// size, if one asked.
    fn tray_menu_event(&mut self, item: &ItemId, menu: MenuTree, ctl: &mut RuntimeCtl<'_>) {
        let now = Instant::now();
        let shown = self
            .islands
            .iter()
            .find(|slot| slot.island.tray_menu_shown(item))
            .map(|slot| slot.surface);
        if let Some(surface) = shown {
            let shell = self.tray_shell_entry_for(item);
            self.deliver_tray_menu(surface, item, menu, shell, ctl);
            return;
        }
        let pending = match Pending::of(&mut self.pending_menu, item, menu.entries.is_empty(), now)
        {
            Pending::Unasked => {
                tracing::debug!("a menu nobody asked for is dropped");
                return;
            }
            Pending::Wait(left) => {
                tracing::debug!("the item's menu is empty; waiting for its layout");
                let surface = self.pending_menu.as_ref().map(|p| p.surface);
                if let Some(mut surface) = surface.and_then(|id| ctl.surface(id)) {
                    surface.redraw_after(left);
                }
                return;
            }
            Pending::GiveUp(gone) => {
                self.shell_entry_alone(&gone, ctl);
                return;
            }
            Pending::Open(pending) => pending,
        };
        let shell = self.tray_shell_entry_for(&pending.item);
        self.deliver_tray_menu(pending.surface, &pending.item, menu, shell, ctl);
    }

    /// Gives `menu` to the window of `item` on `surface` and asks for its
    /// frame. A window that is gone leaves the item to [`App::sync_tray_menus`],
    /// which closes it once nothing holds it.
    fn deliver_tray_menu(
        &mut self,
        surface: SurfaceId,
        item: &ItemId,
        menu: MenuTree,
        shell: Option<ShellEntry>,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        let arrived = self
            .islands
            .get_mut(surface)
            .is_some_and(|island| island.tray_menu_arrived(item, menu, shell, Instant::now()));
        if arrived {
            if let Some(mut surface) = ctl.surface(surface) {
                surface.request_redraw();
            }
        } else {
            // No window to give it to: the one `CloseMenu` is the sync's, once
            // nothing holds the item any more.
            tracing::debug!("no window holds the menu that arrived; it is dropped");
        }
    }

    /// The menu of `gone`'s item did not come (the app has none, its layout
    /// failed or it stayed empty past [`MENU_LATE_LAYOUT`]): the window
    /// shows the shell's entry alone, or closes when the app cannot be
    /// listed. The item stays followed, so a late layout refreshes the
    /// window in place.
    fn shell_entry_alone(&mut self, gone: &PendingMenu, ctl: &mut RuntimeCtl<'_>) {
        match self.tray_shell_entry_for(&gone.item) {
            Some(entry) => {
                tracing::debug!("the item has no menu to show; the shell's entry alone");
                self.deliver_tray_menu(
                    gone.surface,
                    &gone.item,
                    MenuTree::default(),
                    Some(entry),
                    ctl,
                );
            }
            None => {
                tracing::debug!("the item has no menu and cannot be hidden; the window closes");
                if let Some(island) = self.islands.get_mut(gone.surface) {
                    island.tray_menu_failed(&gone.item, Instant::now());
                }
                if let Some(mut surface) = ctl.surface(gone.surface) {
                    surface.request_redraw();
                }
            }
        }
    }

    /// The shell's entry for `item`'s menu: hide it while it is in the bar,
    /// show it while it is hidden; `None` for an item without an `Id`, which
    /// `bar.tray_hidden` cannot list (and today's filter never hides).
    fn tray_shell_entry_for(&self, item: &ItemId) -> Option<ShellEntry> {
        let row = self.tray_items.items.iter().find(|i| i.id == *item)?;
        if row.sni_id.is_empty() {
            return None;
        }
        let layout = self.settings.current().bar_layout();
        if layout.tray_hidden.contains(&row.sni_id) {
            Some(ShellEntry::Show)
        } else {
            // Hide only an id the list can take, so the entry never does
            // nothing.
            layout.can_hide(&row.sni_id).then_some(ShellEntry::Hide)
        }
    }

    /// An empty menu that waited for its layout past [`MENU_LATE_LAYOUT`]
    /// stops waiting: its window gets the shell's entry alone, or closes,
    /// as the host's `NoMenu` does. Posted as that message so the frame
    /// needs no runtime context.
    fn expire_pending_menu(&mut self, now: Instant) {
        let Some(item) = Pending::due(&self.pending_menu, now) else {
            return;
        };
        if let Some(waiting) = self.pending_menu.as_mut() {
            // Handled once: the message takes the request.
            waiting.until = None;
        }
        self.post(Message::Tray(TrayEvent::NoMenu(item)));
    }

    /// The shell's entry chosen in `item`'s menu: writes `bar.tray_hidden`
    /// and lays every bar out again, so the icon leaves or enters its slot
    /// on every output.
    fn tray_shell_entry(&mut self, item: &ItemId, entry: ShellEntry, ctl: &mut RuntimeCtl<'_>) {
        let Some(sni_id) = self
            .tray_items
            .items
            .iter()
            .find(|i| i.id == *item)
            .map(|i| i.sni_id.clone())
        else {
            tracing::debug!("the item went before its shell entry was made");
            return;
        };
        match apply_shell_entry(&mut self.settings, &sni_id, entry) {
            Ok(true) => {
                tracing::info!(?entry, id = %sni_id, "tray_hidden written");
                self.relayout_bar(ctl);
            }
            Ok(false) => {
                tracing::info!(?entry, id = %sni_id, "tray_hidden: nothing to write");
            }
            Err(err) => tracing::warn!(?entry, "tray_hidden not changed: {}", error_chain(&err)),
        }
    }

    /// Tells the host to stop following every tray menu whose window is
    /// gone, and forgets the request of one nobody holds. The one place in
    /// the app that sends `CloseMenu`: whatever closed a window (a choice,
    /// Escape, a press outside, another capsule's menu, the icon leaving, the
    /// output going), the item hears it once, after the `MenuEvent` of a
    /// choice, which the Island's action carried first.
    /// Every tray menu an Island holds, with the surface it is on.
    fn held_tray_menus(&self) -> Vec<(SurfaceId, ItemId)> {
        self.islands
            .iter()
            .flat_map(|slot| {
                slot.island
                    .tray_menus_held()
                    .into_iter()
                    .map(|item| (slot.surface, item))
            })
            .collect()
    }

    fn sync_tray_menus(&mut self) {
        let after = self.held_tray_menus();
        for item in closed_tray_menus(&self.tray_menus_held, &after) {
            self.tray_command(TrayCommand::CloseMenu(item));
        }
        if Pending::forget_unheld(&mut self.pending_menu, &after) {
            tracing::debug!("the window of a tray menu asked for is gone; the request is dropped");
        }
        self.tray_menus_held = after;
    }

    /// The bar drew on the output of `surface`: once it has on every output,
    /// Melibea is told (`VeilIn`); a refused request is tried again on a
    /// later frame, a bounded number of times.
    fn bar_drawn(&mut self, surface: SurfaceId) {
        let Some(output) = self.islands.output_of(surface) else {
            return;
        };
        let outputs: Vec<OutputId> = self.outputs.iter().map(|info| info.id).collect();
        if !self.veil_in.island_drawn(output, &outputs) {
            return;
        }
        let queued = self
            .niri
            .get()
            .is_some_and(|niri| niri.request(NiriRequest::VeilIn).is_ok());
        if queued {
            tracing::info!("the bar is on every output: Melibea's veil may lift");
        } else {
            tracing::debug!("VeilIn was not queued; a later frame tries again");
            self.veil_in.refused();
        }
    }

    fn request(&mut self, request: NiriRequest) {
        let Some(niri) = self.niri.get() else {
            tracing::debug!(?request, "no niri provider: the request is dropped");
            return;
        };
        if let Err(Message::NiriRequestRefused(refused)) = niri.request(request) {
            self.refused(refused);
        }
    }

    /// A refused compositor request is logged once per run: the next ones
    /// fail for the same reason.
    fn refused(&mut self, request: NiriRequest) {
        if !self.refusal_logged {
            self.refusal_logged = true;
            tracing::warn!(
                ?request,
                "niri refused a request (its queue is full or its worker stopped); later refusals are not logged"
            );
        }
    }
}

impl App {
    /// Input on the launcher's surface.
    fn launcher_input(&mut self, ev: &InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let (Some(shared), Some(open)) = (self.painter.clone(), self.launcher.as_mut()) else {
            return;
        };
        let action = match shared.try_borrow_mut() {
            Ok(mut painter) => {
                let cx = launcher_context(
                    self.model.as_ref(),
                    &self.bubbles_state,
                    &self.clipboard_state,
                    self.settings.current(),
                );
                open.input(ev, ctl, &mut painter, &self.index, &cx)
            }
            Err(_) => {
                tracing::warn!("the painter is in use; the launcher's input is dropped");
                return;
            }
        };
        match action {
            Some(LauncherAction::RequestClose(window_id)) => self.close_window(window_id),
            Some(LauncherAction::SetView(view)) => {
                // The open launcher already shows the view; a refused write
                // (a protected file) only means it is not kept.
                if let Err(err) = self.settings.set_launcher_view(view) {
                    tracing::warn!("launcher view not kept: {}", error_chain(&err));
                }
            }
            Some(LauncherAction::ClipSelect { index, snapshot }) => {
                if !self.select_clip(index, snapshot) {
                    // The rows a waiting copy held back are answered again.
                    if let Some(open) = self.launcher.as_mut() {
                        let cx = launcher_context(
                            self.model.as_ref(),
                            &self.bubbles_state,
                            &self.clipboard_state,
                            self.settings.current(),
                        );
                        open.selection_refused(&self.index, &cx);
                    }
                    ctl.request_redraw();
                }
            }
            Some(LauncherAction::Copy(text)) => {
                if !self.copy_to_clipboard(text) {
                    // The worker took nothing: the row must not say copied
                    // nor close the launcher.
                    if let Some(open) = self.launcher.as_mut() {
                        open.copy_refused();
                    }
                    ctl.request_redraw();
                }
            }
            Some(action) => self.launcher_acted(action, ctl),
            None => {}
        }
    }

    /// Puts the calculator's `text` on the clipboard through the duty's
    /// worker; a refusal is logged (the text stays out of the log). The
    /// launcher stays open for its short "Copied" and closes itself.
    fn copy_to_clipboard(&self, text: String) -> bool {
        let Some(duty) = self.clipboard.get() else {
            tracing::warn!("launcher: no clipboard duty; the result was not copied");
            return false;
        };
        match duty.offer_text(text) {
            Ok(()) => {
                tracing::info!("launcher: result copied");
                true
            }
            Err(refused) => {
                tracing::warn!(?refused, "launcher: the result was not copied");
                false
            }
        }
    }

    /// Asks Melibea to close the minimised window `window_id` (Delete in
    /// the selector); the row leaves when the projection drops the window.
    fn close_window(&mut self, window_id: u64) {
        let Some(handle) = self.bubbles.get() else {
            tracing::info!("bubbles close: no bubbles handle; nothing was done");
            return;
        };
        if self.bubble_closes.pending(window_id) {
            tracing::info!(
                window_id,
                "bubbles close: already asked; waiting for Melibea"
            );
            return;
        }
        match handle.request(BubbleAction::Close { window_id }) {
            Ok(id) => {
                self.bubble_closes.asked(window_id, id);
                tracing::info!(id = id.0, window_id, "bubbles close: asked Melibea");
            }
            Err(why) => tracing::info!("bubbles close: nothing was done: {why}"),
        }
    }
}

impl App {
    /// A verb of the overview (`wanted` Desktop) or of the shortcuts
    /// (`wanted` Shortcuts).
    fn overview_verb(
        &mut self,
        wanted: OverviewMode,
        presence: Presence,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        if !matches!(presence, Presence::Close) && self.prompt_claims_keyboard() {
            tracing::info!("overview: not opened while a prompt holds the keyboard");
            return;
        }
        let steps = self.overview.flow.verb(wanted, presence);
        self.overview_steps(steps, ctl);
    }

    /// Runs what the overview's state machine asked for.
    fn overview_steps(&mut self, steps: Vec<Step>, ctl: &mut RuntimeCtl<'_>) {
        let mut queue = std::collections::VecDeque::from(steps);
        while let Some(step) = queue.pop_front() {
            match step {
                Step::RequestCapture => {
                    // Nothing of the shell's own overlays may be in the
                    // picture: the launcher goes before the capture.
                    if let Some(launcher) = self.launcher.take() {
                        close_surface(launcher.surface(), ctl);
                    }
                    let Some((output, info)) = self.overview_target() else {
                        tracing::info!("overview: no output to open on");
                        self.overview.flow.closed();
                        self.overview.clear_pending();
                        queue.clear();
                        continue;
                    };
                    self.overview.target = Some(output);
                    if let Err(why) = self.overview_request_capture(&info) {
                        tracing::info!(?why, "overview: opening with geometry only");
                        queue.extend(self.overview.flow.capture_failed());
                    }
                }
                Step::CancelCapture => {
                    tracing::info!("overview: the capture is given up");
                    self.overview.cancel_capture();
                }
                Step::OpenSurface(mode) => {
                    self.overview.stop_timer();
                    self.open_overview_surface(mode, ctl);
                    if !self.overview.flow.is_active() {
                        // No surface could be made and the flow closed:
                        // nothing after it (bindings, previews) may run.
                        queue.clear();
                    }
                }
                Step::SetMode(mode) => {
                    if let Some(open) = self.overview.panel.as_mut() {
                        if open.set_mode(mode) {
                            if let Some(mut surface) = ctl.surface(open.surface()) {
                                surface.request_redraw();
                            }
                        }
                    }
                }
                Step::LoadKeybinds => {
                    if let Some(unavailable) = self.overview_load_keybinds() {
                        self.overview.keybinds = Some(unavailable);
                        queue.push_back(Step::ApplyKeybinds);
                    }
                }
                Step::ApplyPreviews => {
                    let previews = std::mem::take(&mut self.overview.previews);
                    if let Some(open) = self.overview.panel.as_mut() {
                        let mut due = false;
                        for (id, preview) in previews {
                            due |= open.set_preview(id, preview);
                        }
                        if due {
                            if let Some(mut surface) = ctl.surface(open.surface()) {
                                surface.request_redraw();
                            }
                        }
                    }
                }
                Step::ApplyKeybinds => {
                    if let (Some(open), Some(keybinds)) =
                        (self.overview.panel.as_mut(), self.overview.keybinds.take())
                    {
                        if open.set_keybinds(keybinds) {
                            if let Some(mut surface) = ctl.surface(open.surface()) {
                                surface.request_redraw();
                            }
                        }
                    }
                }
                Step::Close => self.destroy_overview(ctl),
            }
        }
    }

    /// The output the overview opens on (the one with the keyboard, as the
    /// launcher picks it) and its description.
    fn overview_target(&self) -> Option<(OutputId, OutputInfo)> {
        let output = self
            .islands
            .target(self.keyboard, focused_output(self.model.as_ref()))
            .and_then(|surface| self.islands.output_of(surface))?;
        let info = self.outputs.iter().find(|o| o.id == output)?.clone();
        Some((output, info))
    }

    /// Runs the capture actions whose menu has left the screen (CEL-I-032).
    fn carry_out_captures(&mut self) {
        for action in self.islands.take_captures(Instant::now()) {
            screenshot::run(action, &mut Detached);
        }
    }

    /// Carries out the window-shot orders the Islands queued: starts the
    /// worker at the first one. Whether there were any.
    fn carry_out_shot_orders(&mut self) -> bool {
        let orders = self.islands.take_shot_orders();
        if orders.is_empty() {
            return false;
        }
        if let Some(sender) = self.sender.get() {
            self.shots
                .carry_out(orders, &crate::capture::windows::Live::new(sender.clone()));
        } else {
            tracing::debug!(
                orders = orders.len(),
                "window shots: the loop cannot be reached; the orders are dropped"
            );
        }
        true
    }

    /// Asks for the captures the menus that just opened need for their ink.
    /// One that cannot be asked, or under a locked session, is answered as
    /// failed at once.
    fn carry_out_ink(&mut self) {
        for request in self.islands.take_ink_requests() {
            let opening = request.opening;
            let sender = self.sender.get().filter(|_| !self.session_locked);
            let asked = sender.is_some_and(|sender| {
                let live = crate::capture::ink::Live(sender.clone());
                self.ink
                    .ask(request, &live)
                    .inspect_err(|err| tracing::warn!(%err, "menu ink: no worker"))
                    .is_ok()
            });
            if !asked {
                // The Island draws the next frame while it waits.
                let reply = InkReply {
                    opening,
                    grid: None,
                };
                self.islands.menu_ink(&reply, self.material.halo.shadow);
            }
        }
    }

    /// The window pictures' part after an input, a message or a frame, which
    /// needs no frame of the Islands' or the thumbnails': an opening a menu left
    /// ends now, the textures of menus and thumbnails that have gone are
    /// freed, a kept window that waits is asked, and what is still leaving
    /// with textures arms the timer for when it has gone.
    fn settle_window_shots(&mut self) {
        let settled = self.islands.settle_window_shots(Instant::now());
        self.dead_textures.extend(settled.freed);
        self.carry_out_shot_orders();
        self.free_dead_textures();
        if let Some(due) = settled.due {
            self.arm_shot_timer(due);
        }
        let outcome = self.ask_kept(|kept, cx| kept.settle(cx));
        let redraw = self.carry_out_kept(outcome);
        self.post_shelf_redraw(redraw.into_iter().collect());
    }

    /// Posts [`Message::WindowShotsDue`] at `due`, unless a timer already
    /// fires by then (its settle arms the next one if one is still needed).
    fn arm_shot_timer(&mut self, due: Instant) {
        if self.shot_timer.as_ref().is_some_and(|(at, _)| *at <= due) {
            return;
        }
        let Some(sender) = self.sender.get().cloned() else {
            tracing::debug!("window shots: the loop cannot be reached; no timer");
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        let fire = move || {
            let _ = sender.send(Message::WindowShotsDue);
        };
        match crate::overview::slot::spawn_timer("shots-timer", wait, fire) {
            Ok(worker) => {
                if let Some((_, old)) = self.shot_timer.replace((due, worker)) {
                    reap_shot_timer(old);
                }
            }
            Err(err) => tracing::warn!(
                %err,
                "window shots: no timer; the pictures that are leaving wait for a frame"
            ),
        }
    }

    /// Moves the thumbnail textures a dropped launcher left to the dead
    /// ones and frees them if the painter is free.
    fn free_launcher_textures(&mut self) {
        match self.launcher_textures.try_borrow_mut() {
            Ok(mut bin) => self.dead_textures.append(&mut bin),
            Err(_) => return,
        }
        self.free_dead_textures();
    }

    /// The open launcher answers its query again from the windows, the
    /// minimised windows and the clipboard's rows as they are now.
    fn refresh_launcher(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(open) = self.launcher.as_mut() else {
            return;
        };
        let cx = launcher_context(
            self.model.as_ref(),
            &self.bubbles_state,
            &self.clipboard_state,
            self.settings.current(),
        );
        if open.set_context(&self.index, &cx) {
            if let Some(mut surface) = ctl.surface(open.surface()) {
                surface.request_redraw();
            }
        }
    }

    /// Makes the clipboard entry the launcher showed at `index` of the rows
    /// of `snapshot` the selection again, as the Island's Clipboard page
    /// does; whether the worker took the request. A snapshot it no longer
    /// holds is refused later, as a [`ClipboardEvent::Refused`].
    fn select_clip(&self, index: usize, snapshot: u64) -> bool {
        let Some(duty) = self.clipboard.get() else {
            tracing::warn!("launcher: no clipboard duty; the entry was not selected");
            return false;
        };
        let verb = Verb::Clipboard(ClipboardVerb::SelectShown { index, snapshot });
        match crate::clipboard::verbs::run(&verb, duty) {
            Some(outcome) => {
                outcome.log();
                matches!(outcome, crate::clipboard::verbs::Outcome::Requested(_))
            }
            None => false,
        }
    }

    /// Frees the window-picture textures that wait, if the painter is free;
    /// else they wait for the next frame.
    fn free_dead_textures(&mut self) {
        if self.dead_textures.is_empty() {
            return;
        }
        let Some(Ok(mut painter)) = self.painter.as_ref().map(|p| p.try_borrow_mut()) else {
            return;
        };
        for id in self.dead_textures.drain(..) {
            painter.release_pixmap(id);
        }
    }

    /// The session locks: the kept windows' generation ends, they and every
    /// Island forget their window pictures, the textures are freed now (a
    /// locked surface may get no frame), the openings end, the Islands redraw
    /// and the thumbnails close.
    fn drop_window_shots(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.ink.cancel();
        let freed = drop_all_shots(&mut self.islands, &mut self.shots, Instant::now());
        let changed = !freed.is_empty();
        self.dead_textures.extend(freed);
        self.free_dead_textures();
        // After the generation was dropped above.
        let outcome = self.kept.locked();
        self.apply_kept(outcome, ctl);
        let ended = self.carry_out_shot_orders();
        if changed || ended {
            let targets = self.islands.redraw_targets(None);
            Self::redraw_surfaces(ctl, &targets);
        }
    }

    /// Asks the capture worker for one frame of `output`, the one the panel
    /// opens on, and starts the timer that bounds the wait.
    fn overview_request_capture(&mut self, output: &OutputInfo) -> Result<(), NotAsked> {
        let (Some(model), Some(sender)) = (self.model.as_ref(), self.sender.get()) else {
            return Err(NotAsked::NothingToCapture);
        };
        let generation = self.overview.flow.generation();
        let request = capture_request(model, output, generation);
        let spawner = crate::capture::Live::new(sender.clone());
        self.overview.request_capture(&spawner, request)?;
        let timer_sender = sender.clone();
        self.overview.start_timer(move || {
            let _ = timer_sender.send(Message::OverviewCaptureTimeout(generation));
        });
        Ok(())
    }

    /// Reads the niri config's bindings off the loop's thread, for an open
    /// panel only. When the reader thread cannot start, the question is not
    /// counted as asked and the answer to hand the panel is "unreadable".
    fn overview_load_keybinds(&mut self) -> Option<crate::providers::keybinds::Keybinds> {
        if !self.overview.flow.is_active() || self.overview.panel.is_none() {
            return None;
        }
        let sender = self.sender.get()?;
        let generation = self.overview.flow.generation();
        match crate::providers::keybinds::spawn_load(sender.clone(), generation) {
            Ok(worker) => {
                self.overview.hold_reader(generation, worker);
                None
            }
            Err(err) => {
                tracing::warn!(%err, "overview: the bindings could not be read");
                self.overview.flow.reader_failed();
                Some(crate::providers::keybinds::Keybinds::Unavailable(
                    crate::providers::keybinds::KeybindsUnavailable::Unreadable,
                ))
            }
        }
    }

    /// Creates the overview's surface in `mode` on the output chosen before
    /// the capture (or, for an opening without one, the output with the
    /// keyboard). The flow is closed again when it cannot, also when the
    /// chosen output is gone: the panel never moves to another one.
    fn open_overview_surface(&mut self, mode: OverviewMode, ctl: &mut RuntimeCtl<'_>) {
        // A prompt may have appeared while the capture was awaited: the
        // panel's exclusive keyboard would starve its proof.
        if self.prompt_claims_keyboard() {
            tracing::info!("overview: not opened while a prompt holds the keyboard");
            self.overview.flow.closed();
            self.overview.clear_pending();
            return;
        }
        let chosen = match self.overview.target {
            Some(id) => self
                .outputs
                .iter()
                .find(|o| o.id == id)
                .map(|o| (id, o.clone())),
            None => self.overview_target(),
        };
        let Some((output, info)) = chosen else {
            tracing::info!("overview: no output to open on");
            self.overview.flow.closed();
            self.overview.clear_pending();
            return;
        };
        if let Some(launcher) = self.launcher.take() {
            close_surface(launcher.surface(), ctl);
        }
        let theme = self.theme();
        let spec = LayerSpec {
            output: Some(output),
            namespace: overview::NAMESPACE,
            layer: Layer::Overlay,
            anchor: Anchoring::Fill,
            size: (0, 0),
            exclusive_zone: -1,
            keyboard: KeyboardInteractivity::Exclusive,
        };
        let surface = match ctl.create_layer_surface(spec) {
            Ok(surface) => surface,
            Err(err) => {
                tracing::error!(%err, "overview: no surface");
                self.overview.flow.closed();
                self.overview.clear_pending();
                return;
            }
        };
        let empty = NiriModel::default();
        let mut open = Overview::new(
            surface,
            output,
            &info.name,
            &theme,
            self.appearance.reduced_motion,
            self.model.as_ref().unwrap_or(&empty),
        );
        open.set_mode(mode);
        open.set_app_names(self.app_names.clone());
        if let Some(mut s) = ctl.surface(surface) {
            open.opened(&mut s);
        }
        tracing::info!(
            output = output.0,
            shortcuts = mode == OverviewMode::Shortcuts,
            "overview: opened"
        );
        self.overview.panel = Some(open);
    }

    /// Frees the textures of a panel that is going away. If the painter is
    /// busy (it should not be outside a frame or an input call), the panel is
    /// kept in the slot's `dying` list and freed at the next frame or close.
    fn release_overview(&mut self, open: Overview) {
        release_overview_panel(&mut self.overview, self.painter.as_ref(), open);
    }

    /// Frees the textures of panels whose release had to wait.
    fn release_dying_overviews(&mut self) {
        if self.overview.dying.is_empty() {
            return;
        }
        if let Some(Ok(mut painter)) = self.painter.as_ref().map(|p| p.try_borrow_mut()) {
            for mut open in self.overview.dying.drain(..) {
                open.release(&mut painter);
            }
        }
    }

    /// Closes whatever there is of the overview from the loop: gives up a
    /// wait, or releases and destroys the panel.
    fn close_overview(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if self.overview.flow.is_active() {
            let steps = self
                .overview
                .flow
                .verb(OverviewMode::Desktop, Presence::Close);
            self.overview_steps(steps, ctl);
        }
    }

    fn destroy_overview(&mut self, ctl: &mut RuntimeCtl<'_>) {
        self.overview.clear_pending();
        self.release_dying_overviews();
        if let Some(open) = self.overview.panel.take() {
            tracing::info!("overview: closed");
            let surface = open.surface();
            self.release_overview(open);
            if let Some(mut s) = ctl.surface(surface) {
                Overview::closing(&mut s);
            }
            ctl.destroy_surface(surface);
        }
    }

    /// Input on the overview's surface.
    fn overview_input(&mut self, ev: &InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let (Some(shared), Some(open)) = (self.painter.clone(), self.overview.panel.as_mut())
        else {
            return;
        };
        let action = match shared.try_borrow_mut() {
            Ok(mut painter) => open.input(ev, ctl, &mut painter),
            Err(_) => {
                tracing::warn!("the painter is in use; the overview's input is dropped");
                return;
            }
        };
        let Some(action) = action else {
            return;
        };
        if action == OverviewAction::SwitchMode {
            let mode = open.state().mode;
            for step in self.overview.flow.mode_switched(mode) {
                if step != Step::LoadKeybinds {
                    continue;
                }
                if let Some(unavailable) = self.overview_load_keybinds() {
                    if let Some(open) = self.overview.panel.as_mut() {
                        if open.set_keybinds(unavailable) {
                            ctl.request_redraw();
                        }
                    }
                }
            }
            return;
        }
        self.overview_acted(action, ctl);
    }

    /// The overview asked to close during an input call: it is closed now and
    /// its surface is destroyed when the posted [`Message::OverviewClosed`]
    /// arrives; a chosen window or workspace is focused first.
    fn overview_acted(&mut self, action: OverviewAction, ctl: &mut SurfaceCtl<'_>) {
        let Some(open) = self.overview.panel.take() else {
            return;
        };
        let surface = open.surface();
        self.overview.flow.closed();
        self.overview.clear_pending();
        self.release_overview(open);
        Overview::closing(ctl);
        ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
        match action {
            OverviewAction::Focus(id) => self.request(NiriRequest::FocusWindow(id)),
            OverviewAction::FocusWorkspace(id) => self.request(NiriRequest::FocusWorkspace(id)),
            OverviewAction::SwitchMode | OverviewAction::Close => {}
        }
        tracing::info!(?action, "overview: closed by the person");
        let closed = Message::OverviewClosed { surface };
        if !self
            .sender
            .get()
            .is_some_and(|sender| sender.send(closed).is_ok())
        {
            tracing::warn!("overview: the loop cannot be reached; its surface stays until exit");
        }
    }

    /// The capture's reply. Only the wait of its own opening uses it: the
    /// pictures wait for the panel, which opens now. A reply of another
    /// opening, or one that comes after the timeout or a close, is dropped
    /// with its pixels.
    fn overview_captured(&mut self, reply: crate::capture::CaptureReply, ctl: &mut RuntimeCtl<'_>) {
        self.overview.capture_replied(reply.generation);
        let steps = self.overview.flow.captured(reply.generation);
        if steps.is_empty() {
            tracing::debug!(
                generation = reply.generation,
                "overview: a capture reply nobody waits for is dropped"
            );
            return;
        }
        self.overview.stop_timer();
        match reply.result {
            crate::capture::CaptureResult::Done { previews } => self.overview.previews = previews,
            crate::capture::CaptureResult::Unavailable(reason) => {
                tracing::info!(%reason, "overview: no previews");
            }
        }
        self.overview_steps(steps, ctl);
        // A reply nobody can use is dropped with its pixels.
        if self.overview.panel.is_none() {
            self.overview.previews.clear();
        }
    }

    /// The bindings of opening `generation`: shown if that opening's panel is
    /// still up, dropped otherwise.
    fn overview_keybinds_loaded(
        &mut self,
        generation: u64,
        keybinds: crate::providers::keybinds::Keybinds,
        ctl: &mut RuntimeCtl<'_>,
    ) {
        self.overview.reader_replied(generation);
        let steps = self.overview.flow.keybinds_loaded(generation);
        if steps.is_empty() {
            tracing::debug!(
                generation,
                "overview: bindings nobody waits for are dropped"
            );
            return;
        }
        match &keybinds {
            crate::providers::keybinds::Keybinds::Groups(groups) => {
                tracing::info!("overview: shortcuts loaded: {} group(s)", groups.len());
            }
            crate::providers::keybinds::Keybinds::Unavailable(why) => {
                tracing::info!(?why, "overview: shortcuts unavailable");
            }
        }
        self.overview.keybinds = Some(keybinds);
        self.overview_steps(steps, ctl);
        self.overview.keybinds = None;
    }
}

/// What the launcher's search reads besides the desktop index: the niri
/// model, the minimised windows, the clipboard's rows and whether its duty
/// is on. A free function over the fields, so an open launcher can be
/// borrowed beside them.
fn launcher_context<'a>(
    model: Option<&'a NiriModel>,
    bubbles: &'a Bubbles,
    clipboard: &'a ClipboardState,
    settings: &Settings,
) -> launcher::Context<'a> {
    launcher::Context {
        model,
        bubbles,
        clipboard,
        clipboard_on: settings.duties.clipboard == Duty::On,
    }
}

/// Destroys the launcher's `surface`, its text input off first.
fn close_surface(surface: SurfaceId, ctl: &mut RuntimeCtl<'_>) {
    if let Some(mut s) = ctl.surface(surface) {
        Launcher::closing(&mut s);
    }
    ctl.destroy_surface(surface);
}

/// What the polkit prompt may do through the app: make and destroy its
/// surfaces, close the surfaces that hold the keyboard, and raise its notices
/// through the shell's own notification server (CEL-2-I).
/// Frees the textures of a closed overview panel. If the painter is busy the
/// panel waits in the slot's `dying` list for the next frame or close.
fn release_overview_panel(
    slot: &mut OverviewSlot,
    painter: Option<&SharedPainter>,
    mut open: Overview,
) {
    match painter.map(|p| p.try_borrow_mut()) {
        Some(Ok(mut painter)) => open.release(&mut painter),
        Some(Err(_)) => {
            tracing::warn!(
                "overview: the painter is in use; the panel's textures are freed at the next frame"
            );
            slot.dying.push(open);
        }
        None => {}
    }
}

struct PolkitHost<'a, 'b> {
    ctl: &'a mut RuntimeCtl<'b>,
    launcher: &'a mut Option<Launcher>,
    islands: &'a mut Islands,
    notifications: &'a mut NotificationsState,
    overview: &'a mut OverviewSlot,
    painter: Option<&'a SharedPainter>,
    /// Another of the shell's prompts holds the keyboard.
    prompt_elsewhere: bool,
}

impl PromptHost for PolkitHost<'_, '_> {
    fn create_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        self.ctl.create_layer_surface(spec)
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        self.ctl.destroy_surface(id);
    }

    fn request_redraw(&mut self, id: SurfaceId) {
        if let Some(mut surface) = self.ctl.surface(id) {
            surface.request_redraw();
        }
    }

    /// The launcher, every open Island page and every menu of the bar go: two
    /// exclusive overlays (or a popup grab) would leave the choice to the
    /// compositor and starve the proof.
    fn close_keyboard_surfaces(&mut self) {
        if let Some(open) = self.launcher.take() {
            tracing::info!("launcher: closed by a prompt");
            close_surface(open.surface(), self.ctl);
        }
        for slot in &mut self.islands.slots {
            let Some(mut surface) = self.ctl.surface(slot.surface) else {
                continue;
            };
            // The Island yields the keyboard from now on and what it shows
            // (its page, a sheet, what waits) closes.
            slot.island.set_keyboard_claimed(true);
            if slot.island.anything_open() {
                slot.island.command(&Verb::IslandClose, &mut surface);
            }
        }
        // The overview's panel holds the keyboard exclusively too: the wait
        // for its capture is given up and an open panel is destroyed.
        if self.overview.flow.is_active() || self.overview.panel.is_some() {
            self.overview.flow.closed();
            self.overview.clear_pending();
            if let Some(open) = self.overview.panel.take() {
                tracing::info!("overview: closed by a prompt");
                let surface = open.surface();
                release_overview_panel(self.overview, self.painter, open);
                if let Some(mut s) = self.ctl.surface(surface) {
                    Overview::closing(&mut s);
                }
                self.ctl.destroy_surface(surface);
            }
        }
    }

    fn prompt_elsewhere(&self) -> bool {
        self.prompt_elsewhere
    }

    fn notice(&mut self, notice: Notice) {
        let incoming = polkit::notice_incoming(notice);
        if self
            .notifications
            .send(NotificationsCommand::Post(Box::new(incoming)))
        {
            return;
        }
        // Another program holds the notification name (or the worker is gone):
        // the banner cannot be shown, so the journal carries the notice.
        polkit::notice_unraised(notice);
    }
}

impl AccessHost for PolkitHost<'_, '_> {
    fn access_notice(&mut self, notice: AccessNotice) {
        let incoming = crate::access::notice_incoming(notice);
        if self
            .notifications
            .send(NotificationsCommand::Post(Box::new(incoming)))
        {
            return;
        }
        crate::access::notice_unraised(notice);
    }
}

impl NmSecretHost for PolkitHost<'_, '_> {
    fn nm_secret_notice(&mut self, notice: NmSecretNotice) {
        let incoming = crate::nm_secrets::notice_incoming(&notice);
        if self
            .notifications
            .send(NotificationsCommand::Post(Box::new(incoming)))
        {
            return;
        }
        crate::nm_secrets::notice_unraised(&notice);
    }
}

impl App {
    /// Posts a notice of the shell's own. `false` means this shell serves no
    /// notifications (another program holds the name, or the worker is
    /// gone, or its queue is full): the producer logs and falls back. What
    /// becomes of the notice comes back as a [`ShellNoticeEvent`].
    pub fn raise_notice(&mut self, incoming: celestina_shell::notifications::Incoming) -> bool {
        self.notifications
            .send(NotificationsCommand::Post(Box::new(incoming)))
    }

    /// What became of a notice of the shell's own: its producer answers, by
    /// `source`.
    fn shell_notice(&mut self, event: ShellNoticeEvent, ctl: &mut RuntimeCtl<'_>) {
        let source = match &event {
            ShellNoticeEvent::Invoked { origin, .. } | ShellNoticeEvent::Closed { origin, .. } => {
                origin.source
            }
        };
        match source {
            celestina_shell::notifications::NoticeSource::Storage => {
                self.storage_notice(event, ctl);
            }
            NoticeSource::Unresponsive => {
                let out = self.unresponsive.chosen(&event);
                self.apply_unresponsive(out);
            }
            NoticeSource::Bluetooth => self.bluetooth_notice(event),
            celestina_shell::notifications::NoticeSource::Polkit => {
                tracing::debug!(?event, "a shell notice event");
            }
        }
    }

    /// Gives the held notices their pictures again; whether any changed.
    fn redress_notices(&mut self) -> bool {
        let Some(Ok(mut painter)) = self.painter.as_ref().map(|p| p.try_borrow_mut()) else {
            return false;
        };
        let Some(snapshot) = self.notice_pictures.redress(&self.index, &mut *painter) else {
            return false;
        };
        drop(painter);
        self.notifications
            .apply(NotificationsEvent::Snapshot(snapshot))
            .is_changed()
    }

    /// Posts and withdraws the unresponsive-window notices; a post the shell
    /// cannot serve (another program holds the notification name) is logged.
    fn apply_unresponsive(&mut self, out: Vec<crate::unresponsive::Outgoing>) {
        for outgoing in out {
            match outgoing {
                crate::unresponsive::Outgoing::Raise(incoming) => {
                    if !self.raise_notice(*incoming) {
                        tracing::warn!("an unresponsive window could not be announced");
                    }
                }
                crate::unresponsive::Outgoing::Close(origin) => {
                    self.notifications
                        .send(NotificationsCommand::CloseOwn(origin));
                }
                crate::unresponsive::Outgoing::CloseWindow(id) => {
                    self.request(NiriRequest::CloseWindow(id));
                }
            }
        }
    }

    /// Whether a prompt holds the keyboard (or has surfaces left to
    /// destroy that do): nothing else that takes it opens meanwhile.
    fn polkit_claims_keyboard(&self) -> bool {
        self.polkit
            .state()
            .is_some_and(PolkitState::keyboard_claimed)
    }

    /// Runs `f` on the polkit state with a host over the rest of the app;
    /// `None` when the duty has started no agent.
    fn polkit_run<R>(
        &mut self,
        ctl: &mut RuntimeCtl<'_>,
        f: impl FnOnce(&mut PolkitState, &Ctx<'_>, &mut dyn PromptHost) -> R,
    ) -> Option<R> {
        let focused = focused_output(self.model.as_ref()).map(str::to_owned);
        let elsewhere = self.claimed_elsewhere(Prompt::Polkit);
        let polkit = self.polkit.state_mut()?;
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let ctx = Ctx {
            now: std::time::Instant::now(),
            focused_output: focused.as_deref(),
        };
        Some(f(polkit, &ctx, &mut host))
    }

    /// Brings the `polkit` duty to what `shell.json` says: starts the agent
    /// and the prompt state, or tears them down (every request cancelled, the
    /// helper conversation closed, the text wiped, the surfaces destroyed,
    /// the agent unregistered). A duty that is on and whose registration was
    /// refused is left as it is: off and on again is the retry.
    fn polkit_apply(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let want = self.settings.current().duties.polkit;
        let theme = self.theme();
        let reduced = self.appearance.reduced_motion;
        let elsewhere = self.claimed_elsewhere(Prompt::Polkit);
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let change = self
            .polkit
            .apply(want, &theme, reduced, std::time::Instant::now(), &mut host);
        if change == Change::Started {
            // An agent born under a running lock admits nothing until the
            // unlock (N-26).
            if let Some(true) = self.lock.get().and_then(LockHandle::covers) {
                if let Some(polkit) = self.polkit.state_mut() {
                    polkit.set_locked(true, std::time::Instant::now());
                }
            }
        }
        if change != Change::Unchanged {
            tracing::info!(?change, "polkit: the duty was applied");
            self.arm_polkit_timer(ctl);
        }
    }

    /// Wakes the loop at the prompt's next deadline through the first Island's
    /// surface, which always exists while a prompt can: a card the compositor
    /// never configures has no frames of its own to be woken by.
    fn arm_polkit_timer(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(wait) = self
            .polkit
            .state()
            .and_then(|p| p.next_wake(std::time::Instant::now()))
        else {
            return;
        };
        let carrier = self.islands.iter().next().map(|slot| slot.surface);
        if let Some(mut surface) = carrier.and_then(|id| ctl.surface(id)) {
            surface.redraw_after(wait);
        }
    }

    /// Posts [`Message::PolkitSettle`] to the loop: a prompt ended during an
    /// input or frame call, which cannot destroy a surface or map the next.
    fn post_polkit_settle(&self) {
        match self
            .sender
            .get()
            .map(|sender| sender.send(Message::PolkitSettle))
        {
            Some(Ok(())) => {}
            _ => tracing::warn!("polkit: the loop cannot be reached; the prompt's surfaces stay"),
        }
    }

    /// Input on one of the prompt's surfaces.
    fn polkit_input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let now = std::time::Instant::now();
        let surface = ctl.id();
        let Some(polkit) = self.polkit.state_mut() else {
            return;
        };
        let outcome = polkit.input(surface, ev, now);
        if outcome.redraw {
            ctl.request_redraw();
        }
        if outcome.paste {
            ctl.request_paste();
        }
        if outcome.settle {
            // The keyboard and the pointer are released now; the surface
            // goes when the posted message arrives.
            ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
            ctl.set_input_region(&[]);
        }
        if let Some(wait) = polkit.next_wake(now) {
            ctl.redraw_after(wait);
        }
        if outcome.settle {
            self.post_polkit_settle();
        }
    }
}

/// The shell's four prompts, each of which takes the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prompt {
    Polkit,
    Keyring,
    Access,
    NmSecret,
}

/// Whether any of the shell's four prompts holds the keyboard: nothing else
/// that takes it opens meanwhile.
fn any_claims_keyboard(polkit: bool, keyring: bool, access: bool, nm_secret: bool) -> bool {
    polkit || keyring || access || nm_secret
}

/// What a status line of the lock child says about the session's lock, for
/// the keyring's card: it is locked from the request on and open again at the
/// unlock. Other lines say nothing.
fn lock_line_locks(line: &StatusLine) -> Option<bool> {
    match line {
        StatusLine::Requested | StatusLine::Locked => Some(true),
        StatusLine::Unlocked => Some(false),
        _ => None,
    }
}

/// Whether the keyring's card is locked away after a lock message: the
/// child's `line` says it first, and otherwise the policy's cover after the
/// message (`None` where the policy cannot say, which changes nothing).
fn keyring_lock_verdict(line: Option<&StatusLine>, covers: Option<bool>) -> Option<bool> {
    match line.and_then(lock_line_locks) {
        Some(locked) => Some(locked),
        None => covers,
    }
}

/// The alias the Bluetooth section lists for `device`, else its address.
fn bluetooth_alias(
    state: &ConnectivityState,
    device: &celestina_shell::connectivity::BtAddress,
) -> String {
    state
        .bluetooth()
        .ready()
        .and_then(|section| section.rows().iter().find(|row| row.address() == device))
        .map_or_else(|| device.as_str().to_owned(), |row| row.alias().to_owned())
}

impl App {
    /// Whether one of the shell's prompts holds the keyboard (or has
    /// surfaces left to destroy that do): nothing else that takes it opens
    /// meanwhile.
    fn prompt_claims_keyboard(&self) -> bool {
        any_claims_keyboard(
            self.polkit_claims_keyboard(),
            self.keyring_claims_keyboard(),
            self.access_claims_keyboard(),
            self.nm_secrets_claims_keyboard(),
        )
    }

    /// Whether a prompt other than `own` holds the keyboard: `own` waits
    /// meanwhile.
    fn claimed_elsewhere(&self, own: Prompt) -> bool {
        any_claims_keyboard(
            own != Prompt::Polkit && self.polkit_claims_keyboard(),
            own != Prompt::Keyring && self.keyring_claims_keyboard(),
            own != Prompt::Access && self.access_claims_keyboard(),
            own != Prompt::NmSecret && self.nm_secrets_claims_keyboard(),
        )
    }

    /// Whether the keyring's card holds the keyboard (or has surfaces left to
    /// destroy that do).
    fn keyring_claims_keyboard(&self) -> bool {
        self.keyring
            .state()
            .is_some_and(KeyringState::keyboard_claimed)
    }

    /// Runs `f` on the keyring state with a host over the rest of the app;
    /// `None` when the duty has started no worker.
    fn keyring_run<R>(
        &mut self,
        ctl: &mut RuntimeCtl<'_>,
        f: impl FnOnce(&mut KeyringState, &Ctx<'_>, &mut dyn PromptHost) -> R,
    ) -> Option<R> {
        let focused = focused_output(self.model.as_ref()).map(str::to_owned);
        let elsewhere = self.claimed_elsewhere(Prompt::Keyring);
        let keyring = self.keyring.state_mut()?;
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let ctx = Ctx {
            now: std::time::Instant::now(),
            focused_output: focused.as_deref(),
        };
        Some(f(keyring, &ctx, &mut host))
    }

    /// Brings the `keyring` duty to what `shell.json` says: starts the
    /// worker and the card's state, or tears them down (a card up answered
    /// `Dismiss`, the text wiped, the surfaces destroyed, the name released).
    fn keyring_apply(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let want = self.settings.current().duties.keyring;
        let theme = self.theme();
        let reduced = self.appearance.reduced_motion;
        let elsewhere = self.claimed_elsewhere(Prompt::Keyring);
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let change =
            self.keyring
                .apply(want, &theme, reduced, std::time::Instant::now(), &mut host);
        if change == KeyringChange::Started {
            // A card state born under a running lock starts locked away.
            if let Some(true) = self.lock.get().and_then(LockHandle::covers) {
                self.keyring_run(ctl, |keyring, cx, host| keyring.set_locked(true, cx, host));
            }
        }
        if change != KeyringChange::Unchanged {
            tracing::info!(?change, "keyring: the duty was applied");
            self.arm_keyring_timer(ctl);
        }
    }

    /// Wakes the loop at the card's next deadline through the first Island's
    /// surface, which always exists while a card can.
    fn arm_keyring_timer(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(wait) = self
            .keyring
            .state()
            .and_then(|k| k.next_wake(std::time::Instant::now()))
        else {
            return;
        };
        let carrier = self.islands.iter().next().map(|slot| slot.surface);
        if let Some(mut surface) = carrier.and_then(|id| ctl.surface(id)) {
            surface.redraw_after(wait);
        }
    }

    /// Posts [`Message::KeyringSettle`] to the loop: a card ended during an
    /// input or frame call, which cannot destroy a surface or map the next.
    fn post_keyring_settle(&self) {
        match self
            .sender
            .get()
            .map(|sender| sender.send(Message::KeyringSettle))
        {
            Some(Ok(())) => {}
            _ => tracing::warn!("keyring: the loop cannot be reached; the card's surfaces stay"),
        }
    }

    /// Input on one of the keyring card's surfaces.
    fn keyring_input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let now = std::time::Instant::now();
        let surface = ctl.id();
        let Some(keyring) = self.keyring.state_mut() else {
            return;
        };
        let outcome = keyring.input(surface, ev, now);
        if outcome.redraw {
            ctl.request_redraw();
        }
        if outcome.paste {
            ctl.request_paste();
        }
        if outcome.settle {
            // The keyboard and the pointer are released now; the surface
            // goes when the posted message arrives.
            ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
            ctl.set_input_region(&[]);
        }
        if let Some(wait) = keyring.next_wake(now) {
            ctl.redraw_after(wait);
        }
        if outcome.settle {
            self.post_keyring_settle();
        }
    }

    /// Whether the access card holds the keyboard (or has surfaces left to
    /// destroy that do).
    fn access_claims_keyboard(&self) -> bool {
        self.access
            .state()
            .is_some_and(AccessState::keyboard_claimed)
    }

    /// Runs `f` on the access state with a host over the rest of the app;
    /// `None` when the duty has started no worker.
    fn access_run<R>(
        &mut self,
        ctl: &mut RuntimeCtl<'_>,
        f: impl FnOnce(&mut AccessState, &Ctx<'_>, &mut dyn AccessHost) -> R,
    ) -> Option<R> {
        let focused = focused_output(self.model.as_ref()).map(str::to_owned);
        let elsewhere = self.claimed_elsewhere(Prompt::Access);
        let access = self.access.state_mut()?;
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let ctx = Ctx {
            now: std::time::Instant::now(),
            focused_output: focused.as_deref(),
        };
        Some(f(access, &ctx, &mut host))
    }

    /// Brings the `access` duty to what `shell.json` says: starts the
    /// worker and the card's state, or tears them down (a card up answered
    /// with an error, the surfaces destroyed, the name released).
    fn access_apply(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let want = self.settings.current().duties.access;
        let theme = self.theme();
        let reduced = self.appearance.reduced_motion;
        let elsewhere = self.claimed_elsewhere(Prompt::Access);
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let change = self
            .access
            .apply(want, &theme, reduced, std::time::Instant::now(), &mut host);
        if change == AccessChange::Started {
            // A card state born under a running lock starts locked away.
            if let Some(true) = self.lock.get().and_then(LockHandle::covers) {
                self.access_run(ctl, |access, cx, host| access.set_locked(true, cx, host));
            }
        }
        if change != AccessChange::Unchanged {
            tracing::info!(?change, "access: the duty was applied");
            self.arm_access_timer(ctl);
        }
    }

    /// Wakes the loop at the card's next deadline through the first Island's
    /// surface, which always exists while a card can.
    fn arm_access_timer(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(wait) = self
            .access
            .state()
            .and_then(|k| k.next_wake(std::time::Instant::now()))
        else {
            return;
        };
        let carrier = self.islands.iter().next().map(|slot| slot.surface);
        if let Some(mut surface) = carrier.and_then(|id| ctl.surface(id)) {
            surface.redraw_after(wait);
        }
    }

    /// Posts [`Message::AccessSettle`] to the loop: a card ended during an
    /// input or frame call, which cannot destroy a surface or map the next.
    fn post_access_settle(&self) {
        match self
            .sender
            .get()
            .map(|sender| sender.send(Message::AccessSettle))
        {
            Some(Ok(())) => {}
            _ => tracing::warn!("access: the loop cannot be reached; the card's surfaces stay"),
        }
    }

    /// Input on one of the access card's surfaces.
    fn access_input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let now = std::time::Instant::now();
        let surface = ctl.id();
        let Some(access) = self.access.state_mut() else {
            return;
        };
        let outcome = access.input(surface, ev, now);
        if outcome.redraw {
            ctl.request_redraw();
        }
        if outcome.settle {
            // The keyboard and the pointer are released now; the surface
            // goes when the posted message arrives.
            ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
            ctl.set_input_region(&[]);
        }
        if let Some(wait) = access.next_wake(now) {
            ctl.redraw_after(wait);
        }
        if outcome.settle {
            self.post_access_settle();
        }
    }

    /// Whether the secret card holds the keyboard (or has surfaces left to
    /// destroy that do).
    fn nm_secrets_claims_keyboard(&self) -> bool {
        self.nm_secrets
            .state()
            .is_some_and(NmSecretState::keyboard_claimed)
    }

    /// Runs `f` on the secret card's state with a host over the rest of the app;
    /// `None` when the duty has started no worker.
    fn nm_secrets_run<R>(
        &mut self,
        ctl: &mut RuntimeCtl<'_>,
        f: impl FnOnce(&mut NmSecretState, &Ctx<'_>, &mut dyn NmSecretHost) -> R,
    ) -> Option<R> {
        let focused = focused_output(self.model.as_ref()).map(str::to_owned);
        let elsewhere = self.claimed_elsewhere(Prompt::NmSecret);
        let card = self.nm_secrets.state_mut()?;
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let ctx = Ctx {
            now: std::time::Instant::now(),
            focused_output: focused.as_deref(),
        };
        Some(f(card, &ctx, &mut host))
    }

    /// Brings the `nm_secrets` duty to what `shell.json` says: starts the
    /// worker and the card's state, or tears them down (every request
    /// refused, the surfaces destroyed, the agent withdrawn).
    fn nm_secrets_apply(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let want = self.settings.current().duties.nm_secrets;
        let theme = self.theme();
        let reduced = self.appearance.reduced_motion;
        let elsewhere = self.claimed_elsewhere(Prompt::NmSecret);
        let mut host = PolkitHost {
            ctl,
            launcher: &mut self.launcher,
            islands: &mut self.islands,
            notifications: &mut self.notifications,
            overview: &mut self.overview,
            painter: self.painter.as_ref(),
            prompt_elsewhere: elsewhere,
        };
        let change =
            self.nm_secrets
                .apply(want, &theme, reduced, std::time::Instant::now(), &mut host);
        if change == NmSecretChange::Started {
            // A card state born under a running lock starts locked away.
            if let Some(true) = self.lock.get().and_then(LockHandle::covers) {
                self.nm_secrets_run(ctl, |card, cx, host| card.set_locked(true, cx, host));
            }
        }
        if change != NmSecretChange::Unchanged {
            tracing::info!(?change, "nm-secrets: the duty was applied");
            self.arm_nm_secrets_timer(ctl);
        }
        self.share_secret_agent(ctl);
    }

    /// Tells the Islands whether NetworkManager asks through the shell's
    /// agent, which decides what a failed saved network offers.
    fn share_secret_agent(&mut self, ctl: &mut RuntimeCtl<'_>) {
        if !self
            .connectivity
            .set_agent_asks(self.nm_secrets.registered())
        {
            return;
        }
        for surface in self.share_connectivity().unwrap_or_default() {
            if let Some(mut surface) = ctl.surface(surface) {
                surface.request_redraw();
            }
        }
    }

    /// Wakes the loop at the card's next deadline through the first Island's
    /// surface, which always exists while a card can.
    fn arm_nm_secrets_timer(&mut self, ctl: &mut RuntimeCtl<'_>) {
        let Some(wait) = self
            .nm_secrets
            .state()
            .and_then(|card| card.next_wake(std::time::Instant::now()))
        else {
            return;
        };
        let carrier = self.islands.iter().next().map(|slot| slot.surface);
        if let Some(mut surface) = carrier.and_then(|id| ctl.surface(id)) {
            surface.redraw_after(wait);
        }
    }

    /// Posts [`Message::NmAgentSettle`] to the loop: a card ended during an
    /// input or frame call, which cannot destroy a surface or map the next.
    fn post_nm_secrets_settle(&self) {
        match self
            .sender
            .get()
            .map(|sender| sender.send(Message::NmAgentSettle))
        {
            Some(Ok(())) => {}
            _ => tracing::warn!("nm-secrets: the loop cannot be reached; the card's surfaces stay"),
        }
    }

    /// Input on one of the secret card's surfaces.
    fn nm_secrets_input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let now = std::time::Instant::now();
        let surface = ctl.id();
        let Some(card) = self.nm_secrets.state_mut() else {
            return;
        };
        let outcome = card.input(surface, ev, now);
        if outcome.redraw {
            ctl.request_redraw();
        }
        if outcome.paste {
            ctl.request_paste();
        }
        if outcome.settle {
            // The keyboard and the pointer are released now; the surface
            // goes when the posted message arrives.
            ctl.set_keyboard_interactivity(KeyboardInteractivity::None);
            ctl.set_input_region(&[]);
        }
        if let Some(wait) = card.next_wake(now) {
            ctl.redraw_after(wait);
        }
        if outcome.settle {
            self.post_nm_secrets_settle();
        }
    }
}

/// Queues a storage command on `handle`; whether the worker took it (a
/// refusal is logged).
fn storage_request(
    handle: Option<&StorageHandle>,
) -> impl FnMut(crate::storage::StorageCommand) -> bool + '_ {
    move |command| {
        handle.is_some_and(|handle| match handle.request(command) {
            Ok(()) => true,
            Err(why) => {
                tracing::info!("storage: nothing was done: {why}");
                false
            }
        })
    }
}

impl Shell for App {
    type Message = Message;

    fn output(&mut self, ev: OutputEvent, ctl: &mut RuntimeCtl<'_>) {
        match ev {
            OutputEvent::Added(info) => {
                self.polkit.note_output(&info);
                self.polkit_run(ctl, |polkit, _, host| polkit.output_added(&info, host));
                self.keyring.note_output(&info);
                self.keyring_run(ctl, |keyring, _, host| keyring.output_added(&info, host));
                self.access.note_output(&info);
                self.access_run(ctl, |access, _, host| access.output_added(&info, host));
                self.nm_secrets.note_output(&info);
                self.nm_secrets_run(ctl, |card, _, host| card.output_added(&info, host));
                self.outputs.retain(|o| o.id != info.id);
                self.outputs.push(info.clone());
                self.osds.output_added(&info);
                let named = self.controls.readings.output_added(info.id, &info.name);
                self.controls
                    .readings
                    .set_model(info.id, ctl.output_model(info.id).as_deref());
                if named {
                    self.levels_changed(ctl);
                }
                self.output_added(&info, ctl);
                // niri dropped an output's area with the output.
                self.drop_areas.forget_output(&info.name);
                self.kept_follow(ctl);
                // A binding mode may be active already.
                if self.keymaps.output_added(info.id) {
                    self.create_keymap(&info, ctl);
                }
                self.wallpapers.output_added(
                    &info,
                    self.settings.current(),
                    ctl,
                    self.painter.as_ref(),
                );
            }
            OutputEvent::Changed(info) => {
                self.polkit.note_output(&info);
                self.keyring.note_output(&info);
                self.access.note_output(&info);
                if let Some(access) = self.access.state_mut() {
                    access.outputs_changed();
                }
                self.nm_secrets.note_output(&info);
                if let Some(known) = self.outputs.iter_mut().find(|o| o.id == info.id) {
                    *known = info.clone();
                }
                let named = self.controls.readings.output_added(info.id, &info.name);
                self.controls
                    .readings
                    .set_model(info.id, ctl.output_model(info.id).as_deref());
                if named {
                    self.levels_changed(ctl);
                }
                tracing::debug!(output = %info.name, "output changed; the Island keeps its surface");
                // The room the surface may grow into follows the output; the
                // next frame asks for it.
                self.islands.set_output_height(info.id, info.logical_size.1);
                if let Some(surface) = self.islands.surface_on(info.id) {
                    Self::redraw_surfaces(ctl, &[surface]);
                }
                // The keymap surface is as tall as its output allows.
                if let Some(surface) = self.keymaps.surface_on(info.id) {
                    if let Some(mut surface) = ctl.surface(surface) {
                        let height = info.logical_size.1 as f32;
                        surface.set_layer_size(keymap::surface::spec(info.id, height).size);
                        surface.request_redraw();
                    }
                }
                self.osds.output_changed(&info);
                self.wallpapers.output_changed(
                    &info,
                    self.settings.current(),
                    ctl,
                    self.painter.as_ref(),
                );
            }
            OutputEvent::Removed(output) => {
                self.polkit.forget_output(output);
                self.polkit_run(ctl, |polkit, cx, host| {
                    polkit.output_removed(output, cx.now);
                    if polkit.needs_settle(cx.now) {
                        polkit.settle(cx, host);
                    }
                });
                self.arm_polkit_timer(ctl);
                self.keyring.forget_output(output);
                self.keyring_run(ctl, |keyring, cx, host| {
                    keyring.output_removed(output, cx.now);
                    if keyring.needs_settle(cx.now) {
                        keyring.settle(cx, host);
                    }
                });
                self.arm_keyring_timer(ctl);
                self.access.forget_output(output);
                self.access_run(ctl, |access, cx, host| {
                    access.output_removed(output, cx.now);
                    if access.needs_settle(cx.now) {
                        access.settle(cx, host);
                    }
                });
                self.arm_access_timer(ctl);
                self.nm_secrets.forget_output(output);
                self.nm_secrets_run(ctl, |card, cx, host| {
                    card.output_removed(output, cx.now);
                    if card.needs_settle(cx.now) {
                        card.settle(cx, host);
                    }
                });
                self.arm_nm_secrets_timer(ctl);
                self.osds.output_removed(output);
                if self.controls.readings.output_removed(output) {
                    self.levels_changed(ctl);
                }
                self.outputs.retain(|o| o.id != output);
                if self.overview.output_removed(output) {
                    tracing::info!("overview: the opening is given up with its output");
                }
                if self
                    .overview
                    .panel
                    .as_ref()
                    .is_some_and(|o| o.output() == output)
                {
                    // Its surface went with the output.
                    if let Some(open) = self.overview.panel.take() {
                        self.release_overview(open);
                    }
                    self.overview.flow.closed();
                    self.overview.clear_pending();
                    tracing::info!("overview: closed with its output");
                }
                self.wallpapers
                    .output_removed(output, ctl, self.painter.as_ref());
                if self.launcher.as_ref().is_some_and(|l| l.output() == output) {
                    // Its surface went with the output.
                    self.launcher = None;
                    self.free_launcher_textures();
                    tracing::info!("launcher: closed with its output");
                }
                // A card held the server's clock under the pointer: its
                // Island goes with the output, so the hold ends here.
                if self.islands.release_card_holds(output) {
                    self.notifications.send(NotificationsCommand::Hover(false));
                }
                // The banners' surface went with the output: no frame for
                // it; they come back on another output if any remain.
                if let Some(banners) = self.banners.take_if(|b| b.output == output) {
                    self.banners_gone(banners);
                }
                if let Some(shared) = self.painter.clone() {
                    if let Ok(mut painter) = shared.try_borrow_mut() {
                        self.islands.release_icons(output, &mut painter);
                    }
                }
                // Its window pictures go with it: the opening ends and the
                // textures are freed now or at the next frame.
                let freed = self
                    .islands
                    .drop_output_window_shots(output, Instant::now());
                self.dead_textures.extend(freed);
                self.carry_out_shot_orders();
                self.free_dead_textures();
                // A level sheet closes (and sends what its throttle holds)
                // while its Island still exists: `Sheets` has no Drop flush.
                self.islands.close_level_sheets(output);
                self.catchers.remove_output(output);
                // A pairing question its Island holds is cancelled while the
                // Island still exists to say so.
                self.islands.leave_for_removal(output);
                self.carry_out_openings();
                // Its keymap surface went with the output.
                self.keymaps.remove_output(output);
                let gone = self.islands.remove_output(output);
                for surface in &gone {
                    self.file_tray.own.ended(*surface);
                }
                if self.keyboard.is_some_and(|k| gone.contains(&k)) {
                    self.keyboard = None;
                }
                // The slider popup went with its Island: the display must
                // not stay suppressed for good.
                if let Some(released) = self.controls.surfaces_gone(&gone) {
                    self.post(Message::OsdSuppressed(released));
                }
                self.sync_tray_menus();
                tracing::info!(
                    output = output.0,
                    islands = self.islands.len(),
                    "output gone with its Island"
                );
                self.sync_banners(ctl);
            }
        }
    }

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if self.painter.is_none() {
            let Some(fonts) = self.fonts.take() else {
                // The painter failed once and the loop is stopping: no
                // second attempt.
                return;
            };
            match Painter::new(cx.proc_address, self.theme(), fonts) {
                Ok(painter) => {
                    self.painter = Some(Rc::new(RefCell::new(painter)));
                    // Media published before the painter existed.
                    self.media_sync();
                    // So are notices: the surfaces that show them take the
                    // pictures with their next frame.
                    if self.redress_notices() {
                        let toasts = self.notifications.snapshot().toasts.clone();
                        if let Some(banners) = self.banners.as_mut() {
                            banners
                                .notice
                                .set_toasts(&toasts, std::time::Instant::now());
                        }
                        cx.ctl.request_redraw();
                    }
                }
                Err(err) => {
                    // Blank Islands holding their exclusive zones help
                    // nobody: the run ends and the binary reports why.
                    let why = format!("cannot create the painter: {}", error_chain(&err));
                    tracing::error!("{why}; stopping");
                    let _ = self.fatal.set(why);
                    cx.stop();
                    return;
                }
            }
        }
        self.expire_pending_menu(cx.now);
        let (mut prompt_surface, mut settle) = (false, false);
        if let Some(polkit) = self.polkit.state_mut() {
            polkit.tick(cx.now);
            prompt_surface = polkit.owns(cx.surface);
            if prompt_surface {
                match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                    Some(Ok(mut painter)) => {
                        polkit.frame(cx, &mut painter);
                    }
                    _ => {
                        tracing::warn!("the painter is in use; the prompt's frame is skipped");
                        cx.ctl.request_redraw();
                    }
                }
            } else if polkit.keyboard_claimed() {
                // Every frame keeps the prompt's timer armed.
                if let Some(wait) = polkit.next_wake(cx.now) {
                    cx.ctl.redraw_after(wait);
                }
            }
            settle = polkit.needs_settle(cx.now);
        }
        if settle {
            self.post_polkit_settle();
        }
        let mut keyring_surface = false;
        let mut keyring_settle = false;
        if let Some(keyring) = self.keyring.state_mut() {
            keyring.tick(cx.now);
            keyring_surface = keyring.owns(cx.surface);
            if keyring_surface {
                match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                    Some(Ok(mut painter)) => {
                        keyring.frame(cx, &mut painter);
                    }
                    _ => {
                        tracing::warn!(
                            "the painter is in use; the keyring card's frame is skipped"
                        );
                        cx.ctl.request_redraw();
                    }
                }
            } else if keyring.keyboard_claimed() {
                // Every frame keeps the card's timer armed.
                if let Some(wait) = keyring.next_wake(cx.now) {
                    cx.ctl.redraw_after(wait);
                }
            }
            keyring_settle = keyring.needs_settle(cx.now);
        }
        if keyring_settle {
            self.post_keyring_settle();
        }
        let mut access_surface = false;
        let mut access_settle = false;
        if let Some(access) = self.access.state_mut() {
            access.tick(cx.now);
            access_surface = access.owns(cx.surface);
            if access_surface {
                match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                    Some(Ok(mut painter)) => {
                        access.frame(cx, &mut painter);
                    }
                    _ => {
                        tracing::warn!("the painter is in use; the access card's frame is skipped");
                        cx.ctl.request_redraw();
                    }
                }
            } else if let Some(wait) = access.next_wake(cx.now) {
                // Every frame keeps the timer armed, a waiting request's
                // without a card included.
                cx.ctl.redraw_after(wait);
            }
            access_settle = access.needs_settle(cx.now);
        }
        if access_settle {
            self.post_access_settle();
        }
        let mut nm_surface = false;
        let mut nm_settle = false;
        if let Some(card) = self.nm_secrets.state_mut() {
            card.tick(cx.now);
            nm_surface = card.owns(cx.surface);
            if nm_surface {
                match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                    Some(Ok(mut painter)) => {
                        card.frame(cx, &mut painter);
                    }
                    _ => {
                        tracing::warn!("the painter is in use; the secret card's frame is skipped");
                        cx.ctl.request_redraw();
                    }
                }
            } else if let Some(wait) = card.next_wake(cx.now) {
                // Every frame keeps the timer armed, a waiting request's
                // without a card included.
                cx.ctl.redraw_after(wait);
            }
            nm_settle = card.needs_settle(cx.now);
        }
        if nm_settle {
            self.post_nm_secrets_settle();
        }
        if prompt_surface || keyring_surface || access_surface || nm_surface {
            return;
        }
        if self.media_dirty {
            // The Island drawn now is among those given; the others get it
            // on their next frame.
            self.media_sync();
        }
        // A closed overview whose textures had to wait is freed now.
        self.release_dying_overviews();
        // So are the thumbnails of a launcher dropped where no painter was
        // at hand (the overview, a polkit prompt, a lost output).
        self.free_launcher_textures();
        if self.wallpapers.owns(cx.surface) {
            if let Some(shared) = self.painter.as_ref() {
                if let Some(failed) = self.wallpapers.frame(cx, shared, self.settings.current()) {
                    // The surface goes when the posted failure arrives.
                    if !self
                        .sender
                        .get()
                        .is_some_and(|sender| sender.send(Message::Wallpaper(failed)).is_ok())
                    {
                        tracing::warn!(
                            "wallpaper: the loop cannot be reached; the failed surface stays"
                        );
                    }
                }
            }
            return;
        }
        if self.osds.owns(cx.surface) {
            if let Some(shared) = self.painter.as_ref() {
                self.osds.frame(cx, shared, self.appearance.reduced_motion);
            }
            return;
        }
        self.wallpapers
            .scale_seen(cx.output, cx.scale, self.settings.current());
        if let (Some(shared), Some(open)) = (self.painter.as_ref(), self.launcher.as_mut()) {
            if open.surface() == cx.surface {
                match shared.try_borrow_mut() {
                    Ok(mut painter) => open.frame(cx, &mut painter, self.appearance.reduced_motion),
                    Err(_) => {
                        tracing::warn!("the painter is in use; the launcher's frame is skipped");
                        cx.ctl.request_redraw();
                    }
                }
                if open.take_finished() {
                    // The copy said "Copied": close as a Close does.
                    self.launcher_acted(LauncherAction::Close, &mut cx.ctl);
                }
                return;
            }
        }
        if let (Some(shared), Some(open)) = (self.painter.as_ref(), self.overview.panel.as_mut()) {
            if open.surface() == cx.surface {
                match shared.try_borrow_mut() {
                    Ok(mut painter) => open.frame(cx, &mut painter, self.appearance.reduced_motion),
                    Err(_) => {
                        tracing::warn!("the painter is in use; the overview's frame is skipped");
                        cx.ctl.request_redraw();
                    }
                }
                return;
            }
        }
        if self.catchers.owns(cx.surface) {
            match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                Some(Ok(mut painter)) => {
                    // Nothing is painted: a transparent buffer maps it.
                    painter.begin(cx.size, cx.scale as f32, false);
                    painter.end();
                    cx.ctl.set_blur_region(&[]);
                    let band = self
                        .catchers
                        .island_of(cx.surface)
                        .map_or(SURFACE_SIZE.1, |island| self.islands.asked_h(island));
                    cx.ctl
                        .set_input_region(&catcher::region_for(cx.size, band as f32));
                }
                _ => {
                    tracing::warn!("the painter is in use; the catcher's frame is skipped");
                    cx.ctl.request_redraw();
                }
            }
            return;
        }
        if self.keymaps.owns(cx.surface) {
            match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                Some(Ok(mut painter)) => {
                    let reduced = self.appearance.reduced_motion;
                    // A frame cannot destroy its own surface.
                    for surface in self.keymaps.frame(cx, &mut painter, reduced).destroy {
                        self.post(Message::KeymapGone(surface));
                    }
                }
                _ => {
                    tracing::warn!("the painter is in use; the keymap's frame is skipped");
                    cx.ctl.request_redraw();
                }
            }
            return;
        }
        if self
            .banners
            .as_ref()
            .is_some_and(|b| b.surface == cx.surface)
        {
            self.notice_frame(cx);
            return;
        }
        if self.live_due.is_some_and(|at| at <= cx.now) {
            self.post(Message::LiveDue);
        }
        self.fill_kept(cx.surface);
        let claimed = self.prompt_claims_keyboard();
        let (Some(shared), Some(island)) =
            (self.painter.as_ref(), self.islands.get_mut(cx.surface))
        else {
            return;
        };
        let Ok(mut painter) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; the Island's frame is skipped");
            cx.ctl.request_redraw();
            return;
        };
        let state = Shared {
            owners: &self.owners,
            do_not_disturb: self.settings.current().do_not_disturb,
            history: self.notifications.rows(),
            tray: &self.tray_items,
            sysmon: self.sysmon.as_ref(),
            weather: self.weather.as_ref(),
            clipboard_on: self.settings.current().duties.clipboard == Duty::On,
            clipboard: &self.clipboard_state,
            audio: self.controls.readings.audio(),
            brightness: self.controls.readings.by_output(),
            phone: &self.phone_state,
            phone_duty: self.settings.current().duties.phone == Duty::On,
            updates: &self.updates,
            updates_checking: self.updates_checking,
            peripherals: &self.peripherals,
            recording: self.recording_state,
            live: LiveInput {
                activities: &self.live,
                files: self.file_tray.files.list(),
                privacy: &self.privacy,
                settings: &self.settings.current().island,
                locked: self.session_locked,
                due: self.live_due,
            },
        };
        island.set_keyboard_claimed(claimed);
        for id in self.dead_textures.drain(..) {
            painter.release_pixmap(id);
        }
        island.frame(
            cx,
            &mut painter,
            self.model.as_ref(),
            &state,
            self.appearance.reduced_motion,
        );
        drop(painter);
        cx.ctl.set_drop_mime(self.drop_type());
        self.watch_files_card();
        if self.veil_in.waiting() {
            self.bar_drawn(cx.surface);
        }
        if self.islands.ask_height(cx.surface, cx.now, &mut cx.ctl) {
            // The catcher starts under the new height.
            self.post(Message::SyncCatchers);
        }
        // After the Island's frame, which let the keyboard go once the menu
        // had left: the command finds the window that had the focus.
        self.carry_out_captures();
        self.carry_out_ink();
        self.settle_window_shots();
        self.follow_lent_row(cx.surface);
        // The Island may have another shape at rest, or a page.
        self.follow_drop_areas();
        self.watch_pages();
        self.settle_level_sheet(cx.surface);
        // A sheet that opened from the queue in this frame is seen too.
        self.mark_read_if_viewed();
        self.catchers_due();
        // A window the frame closed (its icon left the bar, a page opened)
        // tells the host.
        self.sync_tray_menus();
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        let surface = ctl.id();
        if self.polkit.state().is_some_and(|p| p.owns(surface)) {
            self.polkit_input(ev, ctl);
            return;
        }
        if self.keyring.state().is_some_and(|k| k.owns(surface)) {
            self.keyring_input(ev, ctl);
            return;
        }
        if self.access.state().is_some_and(|a| a.owns(surface)) {
            self.access_input(ev, ctl);
            return;
        }
        if self.nm_secrets.state().is_some_and(|s| s.owns(surface)) {
            self.nm_secrets_input(ev, ctl);
            return;
        }
        if let Some(banners) = self.banners.as_mut().filter(|b| b.surface == surface) {
            let Some(Ok(mut painter)) = self.painter.as_ref().map(|p| p.try_borrow_mut()) else {
                tracing::warn!("no painter at hand; the banners' input is dropped");
                return;
            };
            let now = std::time::Instant::now();
            banners.notice.prepare(&mut painter, now);
            drop(painter);
            let input = banners.notice.pointer(&ev, now);
            if input.redraw {
                ctl.request_redraw();
            }
            let output = banners.output;
            self.banners_act(input.actions, output);
            return;
        }
        if self.catchers.owns(surface) {
            // The press is spent here: it closes what the Island shows and
            // never reaches the window under it.
            if catcher::closes(&ev) {
                self.post(Message::CatcherPress(surface));
            }
            return;
        }
        if self.keymaps.owns(surface) {
            // The keymap's pointer never reaches the Island.
            let outcome = self.keymaps.input(surface, &ev, Instant::now());
            if outcome.redraw.contains(&surface) {
                ctl.request_redraw();
            }
            return;
        }
        if self.drop_input(&ev, ctl) {
            return;
        }
        match ev {
            InputEvent::FocusEnter { .. } => self.keyboard = Some(surface),
            InputEvent::FocusLost if self.keyboard == Some(surface) => self.keyboard = None,
            _ => {}
        }
        if self
            .launcher
            .as_ref()
            .is_some_and(|l| l.surface() == surface)
        {
            self.launcher_input(&ev, ctl);
            return;
        }
        if self
            .overview
            .panel
            .as_ref()
            .is_some_and(|o| o.surface() == surface)
        {
            self.overview_input(&ev, ctl);
            return;
        }
        let claimed = self.prompt_claims_keyboard();
        let (Some(shared), Some(island)) = (self.painter.clone(), self.islands.get_mut(surface))
        else {
            return;
        };
        let actions = match shared.try_borrow_mut() {
            Ok(mut painter) => {
                island.set_keyboard_claimed(claimed);
                island.input(ev, ctl, &mut painter)
            }
            Err(_) => {
                tracing::warn!("the painter is in use; the input is dropped");
                return;
            }
        };
        self.act(actions, surface, &shared, ctl);
        if self.islands.ask_height(surface, Instant::now(), ctl) {
            self.post(Message::SyncCatchers);
        }
        // A window closed by this input (a choice, Escape, a press outside)
        // tells the host after what the input sent.
        self.sync_tray_menus();
        // The pointer over the card holds the server's clock; the page may
        // have opened or closed.
        self.send_card_holds();
        self.watch_pages();
        self.settle_level_sheet(surface);
        self.mark_read_if_viewed();
        self.catchers_due();
        // The input may have closed the menu or sent it to the list.
        self.settle_window_shots();
    }

    fn message(&mut self, msg: Message, ctl: &mut RuntimeCtl<'_>) {
        if self.media_dirty {
            // The last give was skipped (the painter was in use).
            let draw = self.media_sync();
            Self::redraw_surfaces(ctl, &draw);
        }
        match msg {
            Message::Niri(model) => {
                let casts_changed =
                    self.model.as_ref().map_or(&[][..], |before| &before.casts) != model.casts;
                let before = self
                    .model
                    .as_ref()
                    .map_or(&[][..], |before| &before.windows);
                let asking_changed = !sources::asking(before).eq(sources::asking(&model.windows));
                let now = Instant::now();
                for slot in self.islands.iter_mut() {
                    let shows = slot.island.shows_a_change(Some(&model));
                    slot.island.note_model(Some(&model));
                    let Some(mut surface) = ctl.surface(slot.surface) else {
                        continue;
                    };
                    if shows {
                        surface.request_redraw();
                    }
                    let asked = slot.ask_height(now, &mut surface);
                    if asked {
                        if let Some(mut catcher) =
                            self.catchers.of(slot.surface).and_then(|c| ctl.surface(c))
                        {
                            catcher.request_redraw();
                        }
                    }
                }
                if let Some(open) = self.overview.panel.as_mut() {
                    if open.set_model(&model) {
                        if let Some(mut surface) = ctl.surface(open.surface()) {
                            surface.request_redraw();
                        }
                    }
                }
                self.tile_sizes.record(&model);
                if let Some(restore) = self.session_restore.get() {
                    restore.model(&model);
                }
                self.model = Some(model);
                // An empty model is a lost connection: its output list tells
                // the areas again when niri is back.
                if self.model.as_ref().is_some_and(|m| m.outputs.is_empty()) {
                    self.drop_areas.lost();
                }
                self.follow_drop_areas();
                if casts_changed || asking_changed {
                    self.refresh_live(ctl);
                }
                if let Some(model) = &self.model {
                    let out = self.unresponsive.follow(model);
                    self.apply_unresponsive(out);
                }
                self.refresh_launcher(ctl);
                // The notices follow the focus to another output, a card
                // as much as the surface.
                if self.banners.is_some() || self.islands.any_notice() {
                    self.sync_banners(ctl);
                }
            }
            Message::Look(look) => {
                let Look {
                    appearance,
                    material,
                } = *look;
                if appearance == self.appearance && material == self.material {
                    return;
                }
                self.appearance = appearance;
                self.material = material;
                self.lock_look.set(&self.appearance, &self.material);
                let theme = self.theme();
                let reduced = self.appearance.reduced_motion;
                if let Some(polkit) = self.polkit.state_mut() {
                    polkit.set_appearance(theme.clone(), reduced);
                }
                if let Some(keyring) = self.keyring.state_mut() {
                    keyring.set_appearance(theme.clone(), reduced);
                }
                if let Some(access) = self.access.state_mut() {
                    access.set_appearance(theme.clone(), reduced);
                }
                if let Some(card) = self.nm_secrets.state_mut() {
                    card.set_appearance(theme.clone(), reduced);
                }
                match self.painter.as_ref().map(|p| p.try_borrow_mut()) {
                    Some(Ok(mut painter)) => painter.set_theme(theme),
                    Some(Err(_)) => tracing::warn!("the painter is in use; the theme waits"),
                    None => {}
                }
                self.redraw_all(ctl);
                // The thumbnails take the new theme and text size.
                self.kept_follow(ctl);
                Self::redraw_surfaces(ctl, &self.keymaps.surfaces());
            }
            Message::NiriRequestRefused(request) => self.refused(request),
            Message::Command(verb) => {
                self.command(verb, ctl);
                self.mark_read_if_viewed();
                // A verb that opened or closed a page: the notices follow.
                self.watch_pages();
            }
            Message::OpenNotificationsPage(output) => {
                self.open_page_on(output, PageId::NOTIFICATIONS, ctl);
                self.mark_read_if_viewed();
                self.watch_pages();
            }
            Message::NoticeRow(surface) => self.notice_row(surface, ctl),
            Message::PagesChanged => self.pages_changed(ctl),
            Message::NoticeLend(surface) => self.notice_lend(surface, ctl),
            Message::NoticeRest(surface) => self.notice_rest(surface, ctl),
            Message::NoticeRelease(surface) => self.notice_release(surface, ctl),
            Message::DesktopIndex(entries) => {
                tracing::info!(entries = entries.len(), "desktop index received");
                self.index = entries;
                self.app_names = AppNames::from_entries(&self.index);
                self.notice_pictures.forget_names();
                if self.redress_notices() {
                    self.notifications_changed(ctl);
                    self.refresh_live(ctl);
                }
                // A binding mode may be showing its card already.
                let outcome = self.keymaps.set_app_names(&self.app_names);
                self.apply_keymap(outcome, ctl);
                if let Some(open) = self.launcher.as_mut() {
                    let cx = launcher_context(
                        self.model.as_ref(),
                        &self.bubbles_state,
                        &self.clipboard_state,
                        self.settings.current(),
                    );
                    if open.set_index(&self.index, &cx) {
                        if let Some(mut surface) = ctl.surface(open.surface()) {
                            surface.request_redraw();
                        }
                    }
                }
                if let Some(open) = self.overview.panel.as_mut() {
                    if open.set_app_names(self.app_names.clone()) {
                        if let Some(mut surface) = ctl.surface(open.surface()) {
                            surface.request_redraw();
                        }
                    }
                }
            }
            Message::LauncherFiles { search, news } => {
                if let Some(open) = self.launcher.as_mut() {
                    if open.files_news(search, news) {
                        if let Some(mut surface) = ctl.surface(open.surface()) {
                            surface.request_redraw();
                        }
                    }
                }
            }
            Message::LauncherClosed {
                surface,
                output,
                switch,
            } => {
                close_surface(surface, ctl);
                // The launcher that closed left its thumbnail textures.
                self.free_launcher_textures();
                if let Some(switch) = switch {
                    self.run_switch(switch, output, ctl);
                    // `/notificaciones` may have opened the page.
                    self.mark_read_if_viewed();
                }
            }
            Message::Notifications(NotificationsEvent::Shell(event)) => {
                self.shell_notice(event, ctl);
            }
            Message::Notifications(NotificationsEvent::ViewApp(key)) => {
                // `barita` hands the key to a running window, or opens one.
                if let Err(err) = launcher::spawn::spawn_program_args(
                    celestina_core::activation::BARITA.0,
                    "barita",
                    &["--app", &key],
                ) {
                    tracing::warn!(%err, "notifications: Barita did not start");
                }
            }
            Message::Notifications(NotificationsEvent::ViewQuarantine) => {
                if let Err(err) = launcher::spawn::spawn_program_args(
                    celestina_core::activation::BARITA.0,
                    "barita",
                    &crate::providers::notifications::QUARANTINE_ARGS,
                ) {
                    tracing::warn!(%err, "notifications: Barita did not start");
                }
            }
            Message::Notifications(event) => {
                let (notices, live) = self.take_notifications(event);
                if notices {
                    self.notifications_changed(ctl);
                }
                if live {
                    self.redraw_all(ctl);
                }
            }
            Message::Tray(event) => self.tray_event(event, ctl),
            Message::TrayShellEntry(item, entry) => self.tray_shell_entry(&item, entry, ctl),
            Message::TrayMenuStranded(surface, item) => {
                // The window may have let go of the item since the post.
                if Pending::still_waits(&self.held_tray_menus(), surface, &item) {
                    let gone = PendingMenu {
                        surface,
                        item,
                        until: None,
                    };
                    self.shell_entry_alone(&gone, ctl);
                }
            }
            Message::Wallpaper(event) => {
                self.wallpapers
                    .message(event, &mut self.settings, ctl, self.painter.as_ref());
            }
            Message::ShellSettings(read) => {
                self.shell_settings_read(*read, ctl);
            }
            Message::Energy(event) => {
                event.log();
                if let energy::EnergyEvent::Logind(energy::logind::LogindEvent::Power(
                    action,
                    outcome,
                )) = &event
                {
                    if let Some(handle) = self.energy.get() {
                        handle.power_outcome(*action, outcome);
                    }
                }
            }
            Message::VeilAnswered(handled) => {
                // One veil for the session: whoever waits for it hears it.
                if let Some(lock) = self.lock.get() {
                    lock.veil_answered(handled);
                }
                if let Some(energy) = self.energy.get() {
                    energy.veil_answered(handled, Instant::now());
                }
            }
            Message::PowerDue => {
                if let Some(energy) = self.energy.get() {
                    energy.power_due(Instant::now());
                }
            }
            Message::PolkitApply => self.polkit_apply(ctl),
            Message::Polkit(event) => {
                event.log();
                if let crate::providers::polkit::PolkitEvent::Registration(state) = &event {
                    self.polkit.registration_reported(state.clone());
                }
                self.polkit_run(ctl, |polkit, cx, host| polkit.on_event(event, cx, host));
                self.arm_polkit_timer(ctl);
            }
            Message::PolkitHelper { id, event } => {
                self.polkit_run(ctl, |polkit, cx, host| {
                    polkit.on_helper(id, event, cx, host)
                });
                self.arm_polkit_timer(ctl);
            }
            Message::PolkitSettle => {
                self.polkit_run(ctl, |polkit, cx, host| polkit.settle(cx, host));
                self.arm_polkit_timer(ctl);
                // A polkit card that ended frees the keyboard the keyring's
                // waiting card looks for.
                self.keyring_run(ctl, |keyring, cx, host| keyring.settle(cx, host));
                self.arm_keyring_timer(ctl);
                self.access_run(ctl, |access, cx, host| access.settle(cx, host));
                self.arm_access_timer(ctl);
                self.nm_secrets_run(ctl, |card, cx, host| card.settle(cx, host));
                self.arm_nm_secrets_timer(ctl);
            }
            Message::KeyringApply => self.keyring_apply(ctl),
            Message::Keyring { generation, event } => {
                if !self.keyring.takes(generation) {
                    tracing::debug!(generation, "keyring: news of a stopped worker was dropped");
                    return;
                }
                event.log();
                if let crate::providers::keyring::KeyringEvent::Status(status) = &*event {
                    self.keyring.status_reported(status.clone());
                }
                if let crate::providers::keyring::KeyringEvent::Prompt(prompt) = *event {
                    self.keyring_run(ctl, |keyring, cx, host| keyring.on_event(prompt, cx, host));
                }
                self.arm_keyring_timer(ctl);
            }
            Message::KeyringSettle => {
                self.keyring_run(ctl, |keyring, cx, host| keyring.settle(cx, host));
                self.arm_keyring_timer(ctl);
                // A keyring card that ended frees the keyboard polkit's
                // waiting prompt looks for.
                self.polkit_run(ctl, |polkit, cx, host| polkit.settle(cx, host));
                self.arm_polkit_timer(ctl);
                self.access_run(ctl, |access, cx, host| access.settle(cx, host));
                self.arm_access_timer(ctl);
                self.nm_secrets_run(ctl, |card, cx, host| card.settle(cx, host));
                self.arm_nm_secrets_timer(ctl);
            }
            Message::AccessApply => self.access_apply(ctl),
            Message::Access { generation, event } => {
                if !self.access.takes(generation) {
                    tracing::debug!(generation, "access: news of a stopped worker was dropped");
                    return;
                }
                event.log();
                if let crate::providers::access::AccessEvent::Status(status) = &*event {
                    self.access.status_reported(status.clone());
                }
                self.access_run(ctl, |access, cx, host| access.on_event(*event, cx, host));
                self.arm_access_timer(ctl);
            }
            Message::AccessSettle => {
                self.access_run(ctl, |access, cx, host| access.settle(cx, host));
                self.arm_access_timer(ctl);
                // An access card that ended frees the keyboard the other
                // prompts' waiting cards look for.
                self.polkit_run(ctl, |polkit, cx, host| polkit.settle(cx, host));
                self.arm_polkit_timer(ctl);
                self.keyring_run(ctl, |keyring, cx, host| keyring.settle(cx, host));
                self.arm_keyring_timer(ctl);
                self.nm_secrets_run(ctl, |card, cx, host| card.settle(cx, host));
                self.arm_nm_secrets_timer(ctl);
            }
            Message::NmAgentApply => self.nm_secrets_apply(ctl),
            Message::NmAgent { generation, event } => {
                if !self.nm_secrets.takes(generation) {
                    tracing::debug!(
                        generation,
                        "nm-secrets: news of a stopped worker was dropped"
                    );
                    return;
                }
                event.log();
                if let crate::providers::nm_agent::NmAgentEvent::Status(status) = &*event {
                    self.nm_secrets.status_reported(status.clone());
                    self.share_secret_agent(ctl);
                }
                self.nm_secrets_run(ctl, |card, cx, host| card.on_event(*event, cx, host));
                self.arm_nm_secrets_timer(ctl);
            }
            Message::NmAgentSettle => {
                self.nm_secrets_run(ctl, |card, cx, host| card.settle(cx, host));
                self.arm_nm_secrets_timer(ctl);
                // A secret card that ended frees the keyboard the other
                // prompts' waiting cards look for.
                self.polkit_run(ctl, |polkit, cx, host| polkit.settle(cx, host));
                self.arm_polkit_timer(ctl);
                self.keyring_run(ctl, |keyring, cx, host| keyring.settle(cx, host));
                self.arm_keyring_timer(ctl);
                self.access_run(ctl, |access, cx, host| access.settle(cx, host));
                self.arm_access_timer(ctl);
            }
            Message::Lock(message) => {
                let line = match &message {
                    LockMessage::Worker {
                        event: celestina_shell::lock::Event::Line(line),
                        ..
                    } => Some(line.clone()),
                    _ => None,
                };
                if let Some(line) = &line {
                    // Any status line of our lock child: no window picture
                    // stays under a locked session.
                    self.drop_window_shots(ctl);
                    // Nothing is mounted under a locked session: from
                    // `locked` to `unlocked` the storage worker holds its
                    // mounts and notices, and at the release mounts what came
                    // meanwhile. Not from `requested`: a lock the compositor
                    // refuses never says `unlocked`, and the hold would stay.
                    // Only this shell's lock child is seen; a session locked
                    // by another locker does not hold them.
                    if let Some(storage) = self.storage.get() {
                        match line {
                            StatusLine::Locked => storage.hold_mounts(true),
                            StatusLine::Unlocked => storage.hold_mounts(false),
                            _ => {}
                        }
                    }
                }
                let covers = match self.lock.get() {
                    Some(handle) => {
                        handle.message(message);
                        handle.covers()
                    }
                    None => {
                        tracing::warn!("no lock handle: a lock message was dropped");
                        None
                    }
                };
                // After the policy took the message in: a child that ended
                // without `unlocked` leaves it idle, and the card comes back.
                if let Some(locked) = keyring_lock_verdict(line.as_ref(), covers) {
                    // Polkit admits nothing while the session is locked and
                    // ends a prompt that is up when it locks (N-26).
                    if let Some(polkit) = self.polkit.state_mut() {
                        polkit.set_locked(locked, std::time::Instant::now());
                    }
                    self.arm_polkit_timer(ctl);
                    self.keyring_run(ctl, |keyring, cx, host| {
                        keyring.set_locked(locked, cx, host);
                    });
                    self.arm_keyring_timer(ctl);
                    self.access_run(ctl, |access, cx, host| {
                        access.set_locked(locked, cx, host);
                    });
                    self.arm_access_timer(ctl);
                    self.bluetooth_lock(locked, ctl);
                    self.session_locked = locked;
                    self.tell_drop_types(ctl);
                    // niri ignores them while it is locked.
                    self.retell_drop_areas();
                    // At the release the pictures are asked again.
                    self.kept_follow(ctl);
                    self.redraw_all(ctl);
                    self.nm_secrets_run(ctl, |card, cx, host| {
                        card.set_locked(locked, cx, host);
                    });
                    self.arm_nm_secrets_timer(ctl);
                }
            }
            Message::Sysmon(reading) => self.sysmon_read(reading, ctl),
            Message::Weather(reading) => self.weather_read(reading, ctl),
            Message::Places(answer) => self.places_found(&answer, ctl),
            Message::Updates(event) => self.updates_event(event, ctl),
            Message::Peripherals(list) => {
                if self.peripherals != list {
                    self.peripherals = list;
                    self.redraw_all(ctl);
                }
            }
            Message::PlaceChosen(place) => self.place_chosen(place, ctl),
            Message::LivePlace(kind, place) => self.live_place(kind, place, ctl),
            // Drawn even when nothing changed: the frame arms the next one.
            Message::LiveDue => self.follow_commands(ctl),
            Message::Restart(event) => self.restart_event(event, ctl),
            Message::Calisto => {
                self.next_scan();
                self.refresh_live(ctl);
            }
            Message::ScanAsked(path, asked) => self.scan_asked(path, asked, ctl),
            Message::Files(event) => self.files_event(event, ctl),
            Message::Clipboard(message) => self.clipboard_event(message, ctl),
            Message::Connectivity(event) => self.connectivity_event(&event, ctl),
            Message::Audio(event) => {
                if !self.levels_live() {
                    return;
                }
                if self.controls.readings.audio_event(event) {
                    self.levels_changed(ctl);
                }
                let theme = self.theme();
                let place = self.osd_placement();
                self.osds.audio(
                    event,
                    focused_output(self.model.as_ref()),
                    place,
                    ctl,
                    &theme,
                );
                self.level_orders(ctl);
            }
            Message::AudioCaptures(captures) => {
                if self.levels_live() {
                    self.captures = captures;
                    self.refresh_live(ctl);
                }
            }
            // The volume popup's rows; no piece draws it, and the display
            // never hears of it.
            Message::AudioGraph(graph) => {
                if self.controls.audio_graph(graph, self.levels_live()) {
                    self.popup_refreshed(ctl);
                }
            }
            // A monitor's reading; the first one of each monitor is its
            // baseline.
            Message::Brightness(event) => {
                if !self.levels_live() {
                    return;
                }
                if self.controls.readings.brightness_event(&event) {
                    self.levels_changed(ctl);
                }
                let theme = self.theme();
                let place = self.osd_placement();
                self.osds.brightness(
                    event,
                    focused_output(self.model.as_ref()),
                    place,
                    ctl,
                    &theme,
                );
                self.level_orders(ctl);
            }
            Message::CloseLevelSheet(surface) => {
                if let (Some(island), Some(mut surface_ctl)) =
                    (self.islands.get_mut(surface), ctl.surface(surface))
                {
                    island.close_level_sheet(&mut surface_ctl);
                }
            }
            Message::OsdSuppressed(suppression) => {
                let theme = self.theme();
                self.osds.set_suppressed(suppression, ctl, &theme);
                self.level_orders(ctl);
            }
            Message::Osd(tick) => {
                let theme = self.theme();
                self.osds.tick(tick, ctl, &theme);
                self.level_orders(ctl);
            }
            Message::Melibea(news) => self.bubbles_news(*news, ctl),
            Message::Phone(news) => self.phone_news(*news, ctl),
            Message::Storage(news) => self.storage_news(*news, ctl),
            Message::Media(event) => self.media_event(event, ctl),
            Message::Recording(published) => {
                if published != self.recording_state {
                    self.recording_state = published;
                    self.redraw_all(ctl);
                    self.refresh_live(ctl);
                }
            }
            Message::Captured(reply) => self.overview_captured(reply, ctl),
            // A reply for an opening that ended is dropped.
            Message::MenuInk(reply) => {
                self.ink.replied(reply.opening);
                let shadow = self.material.halo.shadow;
                if let Some(surface) = self.islands.menu_ink(&reply, shadow) {
                    Self::redraw_surfaces(ctl, &[surface]);
                }
            }
            // A reply for an opening no Island waits for is dropped.
            Message::WindowShot(reply) => {
                if let Some(surface) = self.islands.window_shot(reply) {
                    Self::redraw_surfaces(ctl, &[surface]);
                }
            }
            // A reply of a dropped generation (a lock, the duty going
            // away) is not read.
            Message::ShelfShot(reply) => {
                if self.shots.takes_shelf(&reply) {
                    let outcome = self.kept.shot(reply, Instant::now());
                    self.apply_kept(outcome, ctl);
                }
            }
            Message::ShelfRedraw(surfaces) => Self::redraw_surfaces(ctl, &surfaces),
            Message::KeybindsLoaded {
                generation,
                keybinds,
            } => self.overview_keybinds_loaded(generation, keybinds, ctl),
            Message::KeymapLoaded {
                generation,
                keybinds,
            } => {
                let outcome = self.keymaps.loaded(generation, keybinds, &self.app_names);
                self.apply_keymap(outcome, ctl);
            }
            Message::KeymapGone(surface) => {
                let outcome = self.keymaps.gone(surface);
                self.apply_keymap(outcome, ctl);
            }
            Message::OverviewClosed { surface } => ctl.destroy_surface(surface),
            Message::SyncCatchers => self.sync_catchers(ctl),
            Message::CatcherPress(surface) => self.catcher_pressed(surface, ctl),
            Message::ForceClosed { key, outcome } => {
                tracing::debug!(?key, ?outcome, "the force-close worker answered");
                let out = self.unresponsive.finished(key, outcome);
                self.apply_unresponsive(out);
            }
            Message::KeptOpen(island) => self.open_kept(island, ctl),
            Message::NiriMode(mode) => {
                if mode != self.binding_mode {
                    tracing::debug!(?mode, "niri: the binding mode changed");
                    self.binding_mode = mode;
                    self.keymaps_follow(ctl);
                }
            }
            Message::NiriMove(event) => self.window_dragged(&event, ctl),
            Message::NiriDropAreas(accepted) => self.drop_areas_answered(accepted, ctl),
            Message::OverviewCaptureTimeout(generation) => {
                let steps = self.overview.flow.timeout(generation);
                if !steps.is_empty() {
                    tracing::info!("overview: the capture did not reply in time");
                }
                self.overview_steps(steps, ctl);
            }
            Message::WindowShotsDue => {
                if let Some((_, timer)) = self.shot_timer.take() {
                    reap_shot_timer(timer);
                }
            }
        }
        // The message may have closed a menu (a verb, a press outside, a
        // window gone) or be the timer of one that has left. The arms that
        // return early above touch no menu.
        self.settle_window_shots();
    }
}

/// Forgets the tile size of each window of `before` that left Melibea's list
/// and that niri's model does not hold. Only a live list says that a window
/// left it: a lost link empties the list while the windows stay minimized.
fn forget_departed(
    sizes: &mut TileSizes,
    before: &[u64],
    now: &Bubbles,
    model: Option<&NiriModel>,
) {
    if now.link != bubbles::Link::Live {
        return;
    }
    for &id in before {
        let stays = now.windows.iter().any(|window| window.id == id);
        let in_niri = model.is_some_and(|model| model.windows.iter().any(|w| w.id == id));
        if !stays && !in_niri {
            sizes.forget(id);
        }
    }
}

/// A lock: the kept windows' generation ends and every Island forgets its window
/// pictures; the textures to free.
pub(crate) fn drop_all_shots(
    islands: &mut Islands,
    shots: &mut ShotsLink,
    now: Instant,
) -> Vec<PixmapId> {
    shots.drop_shelf();
    // No capture starts under the lock.
    islands.drop_captures();
    islands.drop_window_shots(now)
}

/// When the shell tells Melibea it is ready (CEL-D-040): once per shell
/// start, the first time the bar has drawn a frame on every output known
/// then. Melibea holds its start-up veil until it hears `VeilIn`, or for at
/// most 3 s after its outputs are ready; a niri without the veil ignores it.
#[derive(Debug, Default)]
struct VeilInGate {
    sent: bool,
    /// Requests the queue refused so far.
    refusals: u8,
    drawn: BTreeSet<OutputId>,
}

/// How many times a refused `VeilIn` is tried, on the next bar frames.
const VEIL_IN_TRIES: u8 = 3;

impl VeilInGate {
    /// Whether frames still count: nothing sent yet (cheap, every frame).
    fn waiting(&self) -> bool {
        !self.sent
    }

    /// The bar drew a frame on `output`, with `outputs` the outputs known
    /// now; whether to send `VeilIn` now.
    fn island_drawn(&mut self, output: OutputId, outputs: &[OutputId]) -> bool {
        if self.sent {
            return false;
        }
        self.drawn.insert(output);
        let everywhere =
            !outputs.is_empty() && outputs.iter().all(|output| self.drawn.contains(output));
        if everywhere {
            self.sent = true;
        }
        everywhere
    }

    /// The request was not queued: the next frame tries again, up to
    /// [`VEIL_IN_TRIES`] in all; after that Melibea's own 3 s cap lifts it.
    fn refused(&mut self) {
        self.refusals = self.refusals.saturating_add(1);
        if self.refusals < VEIL_IN_TRIES {
            self.sent = false;
        }
    }
}

/// Lets a window-shot timer go off the loop's thread (its join is bounded,
/// but the loop never waits on one).
fn reap_shot_timer(timer: crate::providers::Worker) {
    drop(crate::providers::Reaper::spawn("window-shots", move || {
        drop(timer)
    }));
}

impl Drop for App {
    fn drop(&mut self) {
        // The loop has stopped (the runtime drops the app on its way out,
        // before the workers are told to stop): no tone outlives the shell.
        self.wallpapers.exit();
        self.clear_drop_areas();
        if !self.metrics {
            return;
        }
        if let Some(Ok(painter)) = self.painter.as_ref().map(|p| p.try_borrow()) {
            let usage = painter.atlas_usage();
            tracing::info!(
                glyphs = usage.glyphs,
                texels = usage.texels,
                page_texels = usage.page_texels,
                occupancy = format!("{:.4}", usage.fraction()),
                "metrics: glyph atlas at exit"
            );
        }
    }
}

/// Whether a published snapshot changes anything a bar or an open menu shows.
fn updates_differ(
    held: &celestina_shell::updates::Snapshot,
    published: &celestina_shell::updates::Snapshot,
) -> bool {
    held != published
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_out_reboot_and_power_off_freeze_the_session_snapshot() {
        for action in [
            PowerAction::LogOut,
            PowerAction::Reboot,
            PowerAction::PowerOff,
        ] {
            assert!(freezes_session(&Verb::Session(action)), "{action:?}");
        }
        assert!(!freezes_session(&Verb::Session(PowerAction::Suspend)));
        assert!(!freezes_session(&Verb::LockAndSuspend));
        assert!(!freezes_session(&Verb::Lock));
    }

    /// An app over the default settings, with no output and no worker.
    fn bare_app() -> App {
        App::new(
            TextSystem::new(&celestina_paint::default_font_dirs()).expect("the checkout's fonts"),
            Appearance::default(),
            ShellSettings::load_from(None),
            Rc::default(),
            Rc::default(),
            Rc::default(),
            false,
        )
    }

    #[test]
    fn a_notification_with_progress_comes_moves_on_and_leaves_the_island() {
        let mut app = bare_app();
        let mut settings = Settings::default();
        settings.island.progress_after_ms = 0;
        app.settings.adopt(settings);
        let mut news = |progress: Option<u8>| {
            let live = progress.map(|percent| celestina_shell::notifications::Notification {
                progress: Some(percent),
                ..toast(7)
            });
            let event = NotificationsEvent::Snapshot(
                crate::providers::notifications::NotificationsSnapshot {
                    live: live.into_iter().collect(),
                    ..Default::default()
                },
            );
            let (_, changed) = app.take_notifications(event);
            (changed, app.live.first().map(|a| (a.kind, a.progress)))
        };
        let at = |percent| Some((live::Kind::Progress, Some(percent)));
        assert_eq!(news(Some(10)), (true, at(10)));
        assert_eq!(news(Some(60)), (true, at(60)));
        assert_eq!(news(Some(60)), (false, at(60)));
        assert_eq!(news(None), (true, None));
    }

    #[test]
    fn a_change_of_the_island_section_reaches_the_kept_windows() {
        let mut app = bare_app();
        app.bubbles_state = Bubbles {
            windows: vec![celestina_shell::melibea::Window {
                id: 4,
                app_id: None,
                title: None,
                icon_name: None,
            }],
            link: bubbles::Link::Live,
        };
        let mut before = Settings::default();
        before.duties.bubbles = Duty::On;
        app.settings.adopt(before.clone());
        app.sync_kept();
        assert!(app.kept_resettled(&before, &before).is_none());
        let mut after = before.clone();
        after.island.windows_thumb_w += 20;
        app.settings.adopt(after.clone());
        let outcome = app.kept_resettled(&before, &after).expect("it changed");
        assert_eq!(outcome.wishes.len(), 1, "a picture of the new size");
    }

    #[test]
    fn the_drop_area_is_cleared_when_locked_or_not_wanted() {
        let mut app = bare_app();
        let mut settings = Settings::default();
        settings.duties.bubbles = Duty::On;
        app.settings.adopt(settings.clone());
        app.bubbles_state.link = bubbles::Link::Live;
        app.model = Some(NiriModel {
            outputs: vec!["DP-1".to_owned()],
            ..NiriModel::default()
        });
        let mut island = Island::new("DP-1", (1920.0, 560.0));
        island.set_line(200.0);
        app.islands.add(OutputId(1), SurfaceId(1), island);
        let (requests, queue) = std::sync::mpsc::sync_channel(32);
        app.niri
            .set(NiriProvider { requests })
            .expect("no provider yet");
        let sent = || {
            let names = queue.try_iter().map(|r| r.fork_name().unwrap_or("typed"));
            names.collect::<Vec<_>>()
        };
        const SET: &str = "SetMinimizeDropArea";
        const CLEAR: &str = "ClearMinimizeDropArea";

        app.follow_drop_areas();
        app.follow_drop_areas();
        assert_eq!(sent(), [SET]);
        app.session_locked = true;
        app.retell_drop_areas();
        assert_eq!(sent(), [CLEAR]);
        app.session_locked = false;
        app.retell_drop_areas();
        assert_eq!(sent(), [SET]);
        app.bubbles_state.link = bubbles::Link::Absent;
        app.follow_drop_areas();
        assert_eq!(sent(), [CLEAR]);
        app.bubbles_state.link = bubbles::Link::Live;
        app.follow_drop_areas();
        assert_eq!(sent(), [SET]);
        settings.island.drop_enabled = false;
        app.settings.adopt(settings.clone());
        app.follow_drop_areas();
        assert_eq!(sent(), [CLEAR]);
        settings.island.drop_enabled = true;
        app.settings.adopt(settings);
        app.follow_drop_areas();
        // niri gone, and back.
        let model = app.model.replace(NiriModel::default());
        app.follow_drop_areas();
        app.model = model;
        app.follow_drop_areas();
        assert_eq!(sent(), [SET, SET]);
        drop(app);
        assert_eq!(sent(), [CLEAR], "as the shell leaves");
    }

    #[test]
    fn prompt_claims_keyboard_covers_four_prompts() {
        assert!(!any_claims_keyboard(false, false, false, false));
        assert!(
            any_claims_keyboard(true, false, false, false),
            "polkit's card"
        );
        assert!(
            any_claims_keyboard(false, true, false, false),
            "the keyring's card"
        );
        assert!(
            any_claims_keyboard(false, false, true, false),
            "the access card"
        );
        assert!(
            any_claims_keyboard(false, false, false, true),
            "the secret card"
        );
        assert!(any_claims_keyboard(true, true, true, true));
    }

    #[test]
    fn a_lock_line_reaches_the_nm_secret_state() {
        // The secret card follows the keyring's verdict: locked from the
        // request on, free at the unlock, other lines say nothing.
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Locked), Some(false)),
            Some(true)
        );
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Unlocked), Some(true)),
            Some(false)
        );
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Hello(1)), None),
            None
        );
    }

    #[test]
    fn a_lock_line_reaches_the_access_state() {
        // The access card follows the same verdict as the keyring's: the
        // request locks it away, the unlock frees it, other lines say nothing.
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Requested), Some(false)),
            Some(true)
        );
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Unlocked), Some(true)),
            Some(false)
        );
        assert_eq!(
            keyring_lock_verdict(Some(&StatusLine::Hello(1)), None),
            None
        );
    }

    #[test]
    fn a_lock_line_reaches_the_keyring_state() {
        // The request locks the card away at once; the unlock lets it come
        // back; every other line says nothing.
        assert_eq!(lock_line_locks(&StatusLine::Requested), Some(true));
        assert_eq!(lock_line_locks(&StatusLine::Locked), Some(true));
        assert_eq!(lock_line_locks(&StatusLine::Unlocked), Some(false));
        assert_eq!(lock_line_locks(&StatusLine::Hello(1)), None);
    }

    #[test]
    fn the_keyring_follows_the_lock_past_a_child_that_never_unlocks() {
        // A line says it first; without one the policy's cover does, so a
        // child that ends without `unlocked` frees the card.
        let requested = StatusLine::Requested;
        let unlocked = StatusLine::Unlocked;
        let hello = StatusLine::Hello(1);
        assert_eq!(
            keyring_lock_verdict(Some(&requested), Some(false)),
            Some(true)
        );
        assert_eq!(
            keyring_lock_verdict(Some(&unlocked), Some(true)),
            Some(false)
        );
        assert_eq!(keyring_lock_verdict(Some(&hello), Some(true)), Some(true));
        assert_eq!(keyring_lock_verdict(None, Some(false)), Some(false));
        assert_eq!(keyring_lock_verdict(None, Some(true)), Some(true));
        // The policy cannot say: the card stays as it is.
        assert_eq!(keyring_lock_verdict(None, None), None);
        assert_eq!(keyring_lock_verdict(Some(&hello), None), None);
    }

    #[test]
    fn a_changed_snapshot_redraws_even_when_the_dot_and_the_row_stay() {
        use celestina_shell::updates::{Origin, Package, Snapshot};
        let waiting = |n: usize| Snapshot {
            packages: (0..n)
                .map(|i| Package {
                    name: format!("p{i}"),
                    from: "1".into(),
                    to: "2".into(),
                    origin: Origin::Repo,
                })
                .collect(),
            checked_at_unix: Some(100),
            failed_at_unix: None,
        };
        assert!(!updates_differ(&waiting(3), &waiting(3)));
        // An open step 3 -> 5: the count stays above zero.
        assert!(updates_differ(&waiting(3), &waiting(5)));
        // A retry that fails again: only `failed_at` moves.
        let failed = |at| Snapshot {
            failed_at_unix: Some(at),
            ..waiting(3)
        };
        assert!(updates_differ(&failed(200), &failed(260)));
    }

    #[test]
    fn veil_in_once_after_bar_presented() {
        let (a, b) = (OutputId(1), OutputId(2));
        let mut gate = VeilInGate::default();
        // No output known yet: nothing to wait for, nothing said.
        assert!(!gate.island_drawn(a, &[]));
        assert!(!gate.island_drawn(a, &[a, b]), "the bar is not on b yet");
        assert!(!gate.island_drawn(a, &[a, b]));
        assert!(gate.island_drawn(b, &[a, b]), "on every output: say it");
        // Once per shell start: later frames and outputs say nothing.
        assert!(!gate.island_drawn(b, &[a, b]));
        assert!(!gate.island_drawn(OutputId(3), &[a, b, OutputId(3)]));
    }

    #[test]
    fn a_refused_veil_in_is_tried_again_a_bounded_number_of_times() {
        let a = OutputId(1);
        let mut gate = VeilInGate::default();
        assert!(gate.waiting());
        assert!(gate.island_drawn(a, &[a]));
        assert!(!gate.waiting());
        for _ in 0..2 {
            gate.refused();
            assert!(gate.waiting());
            assert!(gate.island_drawn(a, &[a]), "the next frame tries again");
        }
        gate.refused();
        assert!(
            !gate.waiting(),
            "three tries; Melibea's own cap does the rest"
        );
        assert!(!gate.island_drawn(a, &[a]));
    }

    #[test]
    fn veil_in_counts_only_the_outputs_still_there() {
        let (a, b) = (OutputId(1), OutputId(2));
        let mut gate = VeilInGate::default();
        assert!(!gate.island_drawn(a, &[a, b]));
        // b went away before its bar was drawn.
        assert!(gate.island_drawn(a, &[a]));
    }

    #[test]
    fn only_hidden_apps_among_the_arrivals_peek() {
        let item = |n: u32, sni: &str| TrayItem {
            id: ItemId {
                bus_name: format!(":1.{n}"),
                path: "/StatusNotifierItem".to_owned(),
            },
            sni_id: sni.to_owned(),
            ..TrayItem::default()
        };
        let items = [item(1, "steam"), item(2, "discord"), item(3, "ZapZap")];
        let arrived: Vec<ItemId> = items.iter().map(|i| i.id.clone()).collect();
        let hidden = vec!["ZapZap".to_owned(), "steam".to_owned()];
        assert_eq!(
            hidden_arrivals(arrived, &items, &hidden),
            [items[0].id.clone(), items[2].id.clone()]
        );
        assert!(hidden_arrivals(Vec::new(), &items, &hidden).is_empty());
    }
    use crate::providers::niri::Workspace;

    #[test]
    fn the_portal_page_is_read_from_the_state_and_only_behind_a_portal() {
        use celestina_shell::connectivity::{Connectivity, Service};
        use connectivity::{state::sample, ConnectivityEvent};
        let state = |connectivity, uri: &str| {
            let section = sample::network()
                .with_connectivity(connectivity)
                .with_portal_uri(uri);
            let mut state = ConnectivityState::default();
            state.apply(&ConnectivityEvent::Network(Service::Ready(section)));
            state
        };
        assert_eq!(
            portal_page(&state(Connectivity::Portal, "http://portal.test/")),
            Some("http://portal.test/")
        );
        assert_eq!(portal_page(&state(Connectivity::Portal, "")), None);
        assert_eq!(
            portal_page(&state(Connectivity::Full, "http://portal.test/")),
            None
        );
        assert_eq!(portal_page(&ConnectivityState::default()), None);
    }

    #[test]
    fn a_network_page_opened_by_a_command_asks_for_its_scan_once() {
        use celestina_shell::connectivity::{Action, Section};
        let mut islands = islands();
        for slot in &mut islands.slots {
            slot.island
                .set_connectivity(&connectivity::state::sample::ready());
        }
        assert!(islands.take_openings().is_empty());
        if let Some(slot) = islands.slots.first_mut() {
            slot.island.open_for_test(PageId::NETWORK, Instant::now());
        }
        assert_eq!(
            islands.take_openings(),
            [IslandAction::Connectivity(Action::Scan(Section::Network))]
        );
        assert!(islands.take_openings().is_empty());
    }

    #[test]
    fn a_pairing_question_left_by_a_command_is_cancelled_through_the_openings() {
        use celestina_shell::connectivity::BtAddress;
        let mut islands = islands();
        for slot in &mut islands.slots {
            slot.island
                .set_connectivity(&connectivity::state::sample::ready());
        }
        let device = BtAddress::parse("AA:BB:CC:DD:EE:03").expect("address");
        let now = Instant::now();
        let Some(slot) = islands.slots.first_mut() else {
            panic!("no island");
        };
        slot.island.open_for_test(PageId::BLUETOOTH, now);
        // The question opens its step; closing the page by a command leaves
        // it unanswered, and the app is told to cancel it.
        let ask = connectivity::PairingAsk::Confirm {
            device: device.clone(),
            passkey: 123_456,
            request: 1,
        };
        slot.island.pairing_ask_at(&ask, now);
        slot.island.open_for_test(PageId::NETWORK, now);
        let pending = islands.take_openings();
        assert!(
            pending.contains(&IslandAction::Pairing {
                device,
                answer: connectivity::PairingAnswer::Cancel
            }),
            "{pending:?}"
        );
    }

    #[test]
    fn a_pairing_question_of_a_removed_output_is_cancelled_as_the_shells_doing() {
        use celestina_shell::connectivity::BtAddress;
        let mut islands = islands();
        for slot in &mut islands.slots {
            slot.island
                .set_connectivity(&connectivity::state::sample::ready());
        }
        let device = BtAddress::parse("AA:BB:CC:DD:EE:03").expect("address");
        let now = Instant::now();
        let Some(slot) = islands.slots.first_mut() else {
            panic!("no island");
        };
        slot.island.open_for_test(PageId::BLUETOOTH, now);
        slot.island.pairing_ask_at(
            &connectivity::PairingAsk::Confirm {
                device: device.clone(),
                passkey: 123_456,
                request: 1,
            },
            now,
        );
        let output = slot_output(&islands);
        islands.leave_for_removal(output);
        let pending = islands.take_openings();
        assert!(
            pending.contains(&IslandAction::PairingDropped {
                device: device.clone()
            }),
            "{pending:?}"
        );
        assert!(
            !pending
                .iter()
                .any(|action| matches!(action, IslandAction::Pairing { .. })),
            "a removed output is not the person's cancel: {pending:?}"
        );
        islands.remove_output(output);
        assert!(islands.take_openings().is_empty(), "told once");
    }

    fn slot_output(islands: &Islands) -> OutputId {
        islands
            .slots
            .first()
            .map_or(OutputId(0), |slot| slot.output)
    }

    fn islands() -> Islands {
        let mut islands = Islands::default();
        islands.add(
            OutputId(1),
            SurfaceId(10),
            Island::new("DP-1", (1920.0, 560.0)),
        );
        islands.add(
            OutputId(2),
            SurfaceId(20),
            Island::new("HDMI-A-1", (2560.0, 560.0)),
        );
        islands
    }

    #[test]
    fn focus_moving_to_another_output_hands_the_capsule_back() {
        let mut islands = islands();
        let (dp, hdmi) = (OutputId(1), OutputId(2));
        // The notices surface on DP-1 drew its first frame: DP-1 lends.
        let mut first = Handover::new();
        assert_eq!(first.frame(true), Some(Post::Lend));
        assert_eq!(islands.answer(first.lend(true), dp), (true, false));
        assert!(islands.island_of(dp).is_some_and(Island::capsule_lent));
        // The focus moves while the notice is out: DP-1 gets its capsule
        // back at once and its surface is released on the next turn.
        assert!(islands.retire(&mut first, dp), "DP-1's panel is redrawn");
        assert!(!islands.island_of(dp).is_some_and(Island::capsule_lent));
        // HDMI-A-1's own surface lends only after its first frame.
        let mut second = Handover::new();
        assert!(!islands.island_of(hdmi).is_some_and(Island::capsule_lent));
        assert_eq!(second.frame(true), Some(Post::Lend));
        assert_eq!(islands.answer(second.lend(true), hdmi), (true, false));
        assert!(islands.island_of(hdmi).is_some_and(Island::capsule_lent));
        // At no point was a capsule missing on an output with no surface
        // lending it: the old one is back.
        assert!(!islands.island_of(dp).is_some_and(Island::capsule_lent));
        // The end on HDMI-A-1: the capsule comes back, then the release.
        assert_eq!(second.frame(false), Some(Post::Rest));
        assert_eq!(islands.answer(second.rest(false), hdmi), (true, true));
        assert!(!islands.island_of(hdmi).is_some_and(Island::capsule_lent));
        // A retired surface that never lent has nothing to give back.
        let mut never = Handover::new();
        assert!(!islands.retire(&mut never, dp));
    }

    #[test]
    fn the_bar_ends_at_the_islands_exclusive_zone() {
        let islands = islands();
        assert_eq!(islands.bar_top(OutputId(1)), 48.0);
        assert_eq!(islands.bar_top(OutputId(2)), 48.0);
        assert_eq!(islands.bar_top(OutputId(9)), 0.0, "no Island, no bar");
    }

    #[test]
    fn a_size_is_forgotten_only_for_a_window_that_left_the_list_and_niri_lacks() {
        let tiled = |ids: &[u64]| NiriModel {
            windows: ids
                .iter()
                .map(|&id| crate::providers::niri::Window {
                    id,
                    tile_size: (640, 360),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let listed = Bubbles {
            windows: vec![celestina_shell::melibea::Window {
                id: 3,
                app_id: None,
                title: None,
                icon_name: None,
            }],
            link: bubbles::Link::Live,
        };
        let mut sizes = TileSizes::default();
        sizes.record(&tiled(&[1, 2, 3, 4]));
        // 1 is gone, 2 is a window again, 3 stays minimized and 4 was never
        // in the list.
        forget_departed(&mut sizes, &[1, 2, 3], &listed, Some(&tiled(&[2])));
        let known = |sizes: &TileSizes| [1, 2, 3, 4].map(|id| sizes.get(id).is_some());
        assert_eq!(known(&sizes), [false, true, true, true]);
        // With no model, nothing says the window is still there.
        forget_departed(&mut sizes, &[2, 3], &listed, None);
        assert_eq!(known(&sizes), [false, false, true, true]);
        // A link that is not live empties the list and says nothing about the
        // windows: they are still minimized.
        for link in [
            bubbles::Link::Absent,
            bubbles::Link::Refused,
            bubbles::Link::Unavailable,
        ] {
            let lost = Bubbles {
                windows: Vec::new(),
                link,
            };
            forget_departed(&mut sizes, &[3, 4], &lost, None);
            assert_eq!(known(&sizes), [false, false, true, true], "{link:?}");
        }
        // A live list with no window in it: both really left.
        let empty = Bubbles {
            windows: Vec::new(),
            link: bubbles::Link::Live,
        };
        forget_departed(&mut sizes, &[3, 4], &empty, None);
        assert_eq!(known(&sizes), [false; 4]);
    }

    fn toast(id: u32) -> celestina_shell::notifications::Notification {
        celestina_shell::notifications::Notification {
            id,
            app_name: "app".to_owned(),
            summary: format!("n{id}"),
            body: String::new(),
            image: None,
            app_icon: None,
            last_picture: None,
            desktop_entry: None,
            actions: Vec::new(),
            urgency: celestina_shell::notifications::Urgency::Normal,
            progress: None,
            transient: false,
            live: false,
            resident: false,
            synchronous: false,
            sender: None,
            posted_ms: 0,
            updated_ms: 0,
            expires_at_ms: None,
            read: false,
            origin: celestina_shell::notifications::Origin::Bus,
            busy: false,
            icon_role: None,
        }
    }

    #[test]
    fn a_toast_goes_to_the_open_page_of_the_banner_output_only() {
        let mut islands = islands();
        let (dp, hdmi) = (OutputId(1), OutputId(2));
        let now = Instant::now();
        // No page open: the notices surface takes it, no Island gets a card.
        let route = islands.route_notice(Some(dp), Some(&toast(1)), now);
        assert!(!route.carded);
        assert!(route.redraw.is_empty());
        // The page opens on the banner output: that Island takes the newest.
        if let Some(island) = islands.slots.iter_mut().find(|s| s.output == dp) {
            island.island.open_for_test(PageId::CLOCK, now);
        }
        let route = islands.route_notice(Some(dp), Some(&toast(2)), now);
        assert!(route.carded);
        assert_eq!(route.redraw, vec![SurfaceId(10)]);
        assert_eq!(islands.island_of(dp).map(Island::notice_id), Some(Some(2)));
        assert_eq!(islands.island_of(hdmi).map(Island::notice_id), Some(None));
        assert!(
            islands.any_notice(),
            "a card is a notice the focus must move"
        );
        // The same toast again changes nothing (no redraw).
        let route = islands.route_notice(Some(dp), Some(&toast(2)), now);
        assert!(route.carded && route.redraw.is_empty());
        // A page open on another output than the banner's is not the card's.
        let route = islands.route_notice(Some(hdmi), Some(&toast(2)), now);
        assert!(!route.carded);
        assert_eq!(islands.island_of(dp).map(Island::notice_id), Some(None));
        // The notice goes: the card goes.
        let route = islands.route_notice(Some(dp), None, now);
        assert!(!route.carded);
        assert_eq!(islands.island_of(dp).map(Island::notice_id), Some(None));
        assert!(!islands.any_notice());
    }

    #[test]
    fn a_closing_page_is_still_out_until_the_island_is_back_at_the_capsule() {
        let mut islands = islands();
        let dp = OutputId(1);
        let t = Instant::now();
        if let Some(slot) = islands.slots.iter_mut().find(|s| s.output == dp) {
            slot.island.open_for_test(PageId::CLOCK, t);
            slot.island
                .close_for_test(t + std::time::Duration::from_secs(1));
        }
        let closing = t + std::time::Duration::from_millis(1050);
        assert!(!islands.page_open_on(dp), "closed as far as the verb goes");
        assert!(islands.page_out_on(dp, closing), "but still shrinking");
        assert_eq!(islands.pages_out(closing), vec![dp]);
        let done = t + std::time::Duration::from_secs(3);
        assert!(!islands.page_out_on(dp, done));
        assert!(islands.pages_out(done).is_empty());
    }

    #[test]
    fn a_closing_page_is_a_page_for_the_levels_placement() {
        let mut islands = islands();
        let (dp, hdmi) = (OutputId(1), OutputId(2));
        let t = Instant::now();
        if let Some(slot) = islands.slots.iter_mut().find(|s| s.output == dp) {
            slot.island.open_for_test(PageId::CLOCK, t);
            slot.island
                .close_for_test(t + std::time::Duration::from_secs(1));
        }
        let closing = t + std::time::Duration::from_millis(1050);
        let place = islands.placement(Some(hdmi), closing);
        assert_eq!(place.pages, vec![dp], "still shrinking: still a page");
        assert_eq!(place.notices, Some(hdmi));
        let done = t + std::time::Duration::from_secs(3);
        assert!(islands.placement(None, done).pages.is_empty());
    }

    #[test]
    fn removing_an_output_releases_the_hold_of_its_card_once() {
        let mut islands = islands();
        let (dp, hdmi) = (OutputId(1), OutputId(2));
        let now = Instant::now();
        for slot in islands.slots.iter_mut() {
            slot.island.open_for_test(PageId::CLOCK, now);
            slot.island.set_notice(Some(toast(1)), now);
            slot.island.hover_card_for_test();
        }
        assert_eq!(islands.take_card_holds(), vec![true, true]);
        // Nothing to say about an output that held nothing.
        assert!(!islands.release_card_holds(OutputId(9)));
        // DP-1 goes with its pointer on the card: its hold must end.
        assert!(islands.release_card_holds(dp));
        assert!(!islands.release_card_holds(dp), "once");
        assert_eq!(islands.remove_output(dp), vec![SurfaceId(10)]);
        // The other Island still holds its own, and is not asked twice.
        assert!(islands.take_card_holds().is_empty());
        assert!(islands.release_card_holds(hdmi));
        assert!(!islands.release_card_holds(hdmi), "once");
    }

    #[test]
    fn the_page_opening_takes_the_capsule_back_and_the_surface_goes_without_a_shrink() {
        let mut islands = islands();
        let dp = OutputId(1);
        let now = Instant::now();
        let mut handover = Handover::new();
        assert_eq!(handover.frame(true), Some(Post::Lend));
        assert_eq!(islands.answer(handover.lend(true), dp), (true, false));
        assert!(islands.island_of(dp).is_some_and(Island::capsule_lent));
        assert!(!islands.page_open_on(dp));
        // The page opens on the lent Island: the capsule is the panel's in
        // the same turn.
        if let Some(slot) = islands.slots.iter_mut().find(|s| s.output == dp) {
            slot.island.open_for_test(PageId::CLOCK, now);
        }
        assert!(islands.page_open_on(dp));
        assert!(!islands.island_of(dp).is_some_and(Island::capsule_lent));
        // The surface retires: nothing is left to give back, and it is
        // released on the next turn whatever it still wants to show.
        assert!(islands.retire(&mut handover, dp), "its panel is redrawn");
        assert!(handover.release(false));
        // The panel has to be able to lend again for the next notice.
        let mut next = Handover::new();
        assert_eq!(next.frame(true), Some(Post::Lend));
        assert_eq!(islands.answer(next.lend(true), dp), (true, false));
        assert!(
            !islands.island_of(dp).is_some_and(Island::capsule_lent),
            "an open page is never lent out"
        );
    }

    #[test]
    fn the_lent_outputs_panel_skips_the_redraw_a_snapshot_change_would_ask() {
        let islands = islands();
        assert_eq!(
            islands.redraw_targets(None),
            vec![SurfaceId(10), SurfaceId(20)]
        );
        // The panel the lend and the return redraw anyway is left out;
        // another output's panel redraws as before.
        assert_eq!(
            islands.redraw_targets(Some(OutputId(1))),
            vec![SurfaceId(20)]
        );
        assert_eq!(
            islands.redraw_targets(Some(OutputId(2))),
            vec![SurfaceId(10)]
        );
    }

    fn pending(item: u32) -> Option<PendingMenu> {
        Some(PendingMenu {
            surface: SurfaceId(10),
            item: self::item(item),
            until: None,
        })
    }

    fn item(n: u32) -> ItemId {
        ItemId {
            bus_name: format!(":1.{n}"),
            path: "/StatusNotifierItem".to_owned(),
        }
    }

    #[test]
    fn empty_root_waits_for_one_layout_update() {
        let t0 = Instant::now();
        let mut request = pending(1);
        // The empty root keeps the request, with the whole wait left...
        assert!(matches!(
            Pending::of(&mut request, &item(1), true, t0),
            Pending::Wait(left) if left == MENU_LATE_LAYOUT
        ));
        // ...a second empty one does not restart the wait...
        let t1 = t0 + Duration::from_millis(200);
        assert!(matches!(
            Pending::of(&mut request, &item(1), true, t1),
            Pending::Wait(left) if left == Duration::from_millis(300)
        ));
        // ...and the layout that brings entries opens it.
        let t2 = t0 + Duration::from_millis(250);
        assert!(matches!(
            Pending::of(&mut request, &item(1), false, t2),
            Pending::Open(_)
        ));
        assert!(request.is_none());
    }

    #[test]
    fn a_due_request_stays_for_its_card_until_the_message_takes_it() {
        let t0 = Instant::now();
        let mut request = pending(1);
        assert_eq!(Pending::due(&request, t0), None, "not waiting yet");
        assert!(matches!(
            Pending::of(&mut request, &item(1), true, t0),
            Pending::Wait(_)
        ));
        assert_eq!(
            Pending::due(&request, t0 + Duration::from_millis(499)),
            None
        );
        let at = t0 + MENU_LATE_LAYOUT;
        assert_eq!(Pending::due(&request, at), Some(item(1)));
        assert!(request.is_some(), "the request is kept for the card");
        // The host's `NoMenu` handling takes it.
        assert!(request.take_if(|p| p.item == item(1)).is_some());
    }

    #[test]
    fn empty_root_gives_up_after_500_ms() {
        let t0 = Instant::now();
        let mut request = pending(1);
        assert!(matches!(
            Pending::of(&mut request, &item(1), true, t0),
            Pending::Wait(_)
        ));
        assert_eq!(
            Pending::due(&request, t0 + Duration::from_millis(499)),
            None
        );
        // The frame at the deadline is due (the message takes the request
        // and the window gets the shell's entry alone, or closes)...
        let at = t0 + MENU_LATE_LAYOUT;
        assert_eq!(Pending::due(&request, at), Some(item(1)));
        // ...and so does an empty root that comes in late.
        let mut late = pending(1);
        assert!(matches!(
            Pending::of(&mut late, &item(1), true, t0),
            Pending::Wait(_)
        ));
        assert!(matches!(
            Pending::of(&mut late, &item(1), true, at),
            Pending::GiveUp(_)
        ));
        assert!(late.is_none());
    }

    #[test]
    fn a_request_for_another_item_replaces_the_old_without_giving_it_up() {
        let mut slot = None;
        let none: [(SurfaceId, ItemId); 0] = [];
        assert!(Pending::replace(&mut slot, pending(1).expect("a request"), &none).is_none());
        assert_eq!(slot.as_ref().map(|p| &p.item), Some(&item(1)));
        // The same item again (two quick clicks) keeps the one request.
        let open = [(SurfaceId(10), item(1))];
        assert!(Pending::replace(&mut slot, pending(1).expect("a request"), &open).is_none());
        assert_eq!(slot.as_ref().map(|p| &p.item), Some(&item(1)));
        // Another item takes its place: the old one is not closed here (its
        // window is not held any more, and the sync closes it once).
        let after = [(SurfaceId(10), item(2))];
        assert!(Pending::replace(&mut slot, pending(2).expect("a request"), &after).is_none());
        assert_eq!(slot.as_ref().map(|p| &p.item), Some(&item(2)));
        let before = [(SurfaceId(10), item(1))];
        assert_eq!(closed_tray_menus(&before, &after), [item(1)]);
    }

    #[test]
    fn a_request_replaced_while_its_own_window_still_waits_is_handed_back() {
        // Surface 10 waits on item 1; surface 20 asks for item 2 before the
        // app answers. Nobody else will answer surface 10's window.
        let mut slot = pending(1);
        let held = [held(10, 1), held(20, 2)];
        let second = PendingMenu {
            surface: SurfaceId(20),
            item: item(2),
            until: None,
        };
        let stranded = Pending::replace(&mut slot, second, &held);
        assert_eq!(
            stranded.map(|p| (p.surface, p.item)),
            Some((SurfaceId(10), item(1)))
        );
        assert_eq!(slot.as_ref().map(|p| p.surface), Some(SurfaceId(20)));
        // The same item asked again from another output: still the old
        // window's to be answered.
        let mut slot = pending(1);
        let again = PendingMenu {
            surface: SurfaceId(20),
            item: item(1),
            until: None,
        };
        let held = [self::held(10, 1), self::held(20, 1)];
        assert!(Pending::replace(&mut slot, again, &held).is_some());
        // The same request again hands nothing back.
        let mut slot = pending(1);
        assert!(Pending::replace(&mut slot, pending(1).expect("a request"), &held).is_none());
    }

    #[test]
    fn a_request_is_kept_only_while_its_own_window_holds_its_item() {
        // Surface 20 asked for item 1; surface 10 holds item 1 too, but
        // surface 20's window is gone: the request is nobody's.
        let mut request = Some(PendingMenu {
            surface: SurfaceId(20),
            item: item(1),
            until: None,
        });
        assert!(Pending::forget_unheld(&mut request, &[held(10, 1)]));
        assert!(request.is_none());
        // Held by its own surface (and another): it stays.
        let mut request = Some(PendingMenu {
            surface: SurfaceId(20),
            item: item(1),
            until: None,
        });
        assert!(!Pending::forget_unheld(
            &mut request,
            &[held(10, 1), held(20, 1)]
        ));
        assert!(request.is_some());
    }

    #[test]
    fn a_stranded_request_is_answered_only_while_its_own_window_holds_its_item() {
        let held = [held(10, 1), held(20, 2)];
        assert!(Pending::still_waits(&held, SurfaceId(10), &item(1)));
        // Another window holds the item, or the window holds another item.
        assert!(!Pending::still_waits(&held, SurfaceId(20), &item(1)));
        assert!(!Pending::still_waits(&held, SurfaceId(10), &item(2)));
        assert!(!Pending::still_waits(&[], SurfaceId(10), &item(1)));
    }

    fn held(surface: u32, n: u32) -> (SurfaceId, ItemId) {
        (SurfaceId(surface), item(n))
    }

    #[test]
    fn closed_tray_menus_names_each_item_once() {
        let (s1, s2) = (10, 20);
        // Two windows of one Island, one gone: that item once.
        assert_eq!(
            closed_tray_menus(&[held(s1, 1), held(s1, 2)], &[held(s1, 2)]),
            [item(1)]
        );
        // The same item held on another surface is still held.
        assert_eq!(
            closed_tray_menus(&[held(s1, 1)], &[held(s2, 1)]),
            Vec::<ItemId>::new()
        );
        // The same item held twice before and gone from both: named once.
        assert_eq!(
            closed_tray_menus(&[held(s1, 1), held(s2, 1)], &[]),
            [item(1)]
        );
        // Nothing before, nothing closed; what opens is not named.
        assert!(closed_tray_menus(&[], &[held(s1, 1)]).is_empty());
        assert!(closed_tray_menus(&[held(s1, 1)], &[held(s1, 1)]).is_empty());
    }

    #[test]
    fn a_late_layout_after_the_drop_closed_opens_nothing_and_closes_the_menu_once() {
        let t0 = Instant::now();
        // The drop of item 1 is held and its layout is asked for.
        let mut request = pending(1);
        let open = [held(10, 1)];
        assert!(!Pending::forget_unheld(&mut request, &open));
        assert!(request.is_some(), "a held window keeps its request");
        // Escape closes the window before the app answers: the sync names
        // the item once and forgets the request.
        let after: [(SurfaceId, ItemId); 0] = [];
        assert_eq!(closed_tray_menus(&open, &after), [item(1)]);
        assert!(Pending::forget_unheld(&mut request, &after));
        assert!(request.is_none());
        // The layout that comes late is nobody's: nothing opens, and the
        // sync after it has nothing more to close.
        assert!(matches!(
            Pending::of(&mut request, &item(1), false, t0),
            Pending::Unasked
        ));
        assert!(closed_tray_menus(&after, &after).is_empty());
        // Opening another icon's menu before the answer is the same: the
        // first item is no longer held anywhere.
        let mut request = pending(1);
        let (first, second) = ([held(10, 1)], [held(10, 2)]);
        assert_eq!(closed_tray_menus(&first, &second), [item(1)]);
        assert!(Pending::forget_unheld(&mut request, &second));
        assert!(matches!(
            Pending::of(&mut request, &item(1), false, t0),
            Pending::Unasked
        ));
    }

    #[test]
    fn an_empty_root_past_500_ms_gets_the_shell_entry_alone() {
        let t0 = Instant::now();
        let mut request = pending(1);
        // The empty root waits for its layout...
        assert!(matches!(
            Pending::of(&mut request, &item(1), true, t0),
            Pending::Wait(left) if left == MENU_LATE_LAYOUT
        ));
        // ...and at the deadline the request is due: the message that takes
        // it hands the window the empty menu and the shell's entry.
        let at = t0 + MENU_LATE_LAYOUT;
        assert_eq!(Pending::due(&request, at), Some(item(1)));
        let item = item(1);
        assert!(request.take_if(|p| p.item == item).is_some());
        // The item stays followed: a layout that comes later reaches the
        // window as a refresh, not as a request, so nothing is pending.
        assert!(matches!(
            Pending::of(&mut request, &item, false, at),
            Pending::Unasked
        ));
    }

    #[test]
    fn a_menu_nobody_asked_for_is_unasked() {
        let t0 = Instant::now();
        let mut request = pending(1);
        assert!(matches!(
            Pending::of(&mut request, &item(2), false, t0),
            Pending::Unasked
        ));
        assert!(request.is_some(), "another item's menu leaves it waiting");
        assert!(matches!(
            Pending::of(&mut None, &item(1), false, t0),
            Pending::Unasked
        ));
    }

    #[test]
    fn only_a_changed_layout_relays_the_bar_out() {
        let settings = Settings::default();
        assert_eq!(bar_change(&settings, &settings), BarChange::Nothing);
        let mut edited = settings.clone();
        edited.bar.end = Some(Vec::new());
        assert_eq!(bar_change(&settings, &edited), BarChange::Relayout);
        assert_eq!(bar_change(&edited, &settings), BarChange::Relayout);
        // A zone chosen equal to the default is the same layout.
        let mut chosen_end = settings.clone();
        chosen_end.bar.end = Some(vec![
            "tray".to_owned(),
            "network".to_owned(),
            "bluetooth".to_owned(),
            "volume".to_owned(),
            "brightness".to_owned(),
            "clipboard".to_owned(),
            "storage".to_owned(),
            "session".to_owned(),
        ]);
        assert_eq!(bar_change(&settings, &chosen_end), BarChange::Nothing);
        // Do-not-disturb and the duties are not the surfaces' business.
        let mut quiet = settings.clone();
        quiet.do_not_disturb = true;
        quiet.duties.osd = Duty::Off;
        assert_eq!(bar_change(&settings, &quiet), BarChange::Nothing);
    }

    #[test]
    fn a_layout_change_lays_the_bar_out_on_the_surfaces_the_islands_have() {
        let mut islands = islands();
        let mut only_tray = BarLayout::default();
        only_tray.start.clear();
        islands.set_bar(&only_tray);
        // Nothing is made or destroyed: the same two surfaces, on the same
        // outputs.
        assert_eq!(islands.len(), 2);
        assert_eq!(islands.surface_on(OutputId(1)), Some(SurfaceId(10)));
        assert_eq!(islands.surface_on(OutputId(2)), Some(SurfaceId(20)));
        assert_eq!(islands.output_of(SurfaceId(20)), Some(OutputId(2)));
        // Every Island received the layout.
        for surface in [SurfaceId(10), SurfaceId(20)] {
            let island = islands.get_mut(surface).expect("the Island");
            assert_eq!(island.bar_layout(), Some(&only_tray), "{surface:?}");
        }
        // The same layout again changes nothing; a new one reaches both.
        islands.set_bar(&only_tray);
        islands.set_bar(&BarLayout::default());
        for surface in [SurfaceId(10), SurfaceId(20)] {
            let island = islands.get_mut(surface).expect("the Island");
            assert_eq!(island.bar_layout(), Some(&BarLayout::default()));
        }
    }

    #[test]
    fn the_surface_is_the_whole_top_edge_with_the_layout_in_force() {
        let mut settings = Settings::default();
        let (anchor, size, layout) = island_shape(&settings, 1920);
        assert_eq!((anchor, size), (Anchoring::TopWide, (1920, 560)));
        assert_eq!(layout, BarLayout::default());
        // Narrow outputs get their own width too; none, the stand-in.
        assert_eq!(island_shape(&settings, 640).1, (640, 560));
        assert_eq!(
            island_shape(&settings, 0).1,
            SURFACE_SIZE,
            "until the configure says"
        );
        // The layout handed over is the one in force.
        settings.bar.end = Some(Vec::new());
        assert_eq!(island_shape(&settings, 1920).2, settings.bar_layout());
        assert_eq!(island_shape(&settings, 1920).0, Anchoring::TopWide);
    }

    #[test]
    fn a_new_height_is_asked_once() {
        assert_eq!(island_size_request(560, 752, 2560), Some((2560, 752)));
        assert_eq!(island_size_request(752, 752, 2560), None);
        assert_eq!(island_size_request(752, 0, 2560), None);
    }

    #[test]
    fn a_removed_output_drops_its_island_and_keeps_the_others() {
        let mut islands = islands();
        assert_eq!(islands.remove_output(OutputId(1)), vec![SurfaceId(10)]);
        assert_eq!(islands.len(), 1);
        assert!(islands.get_mut(SurfaceId(10)).is_none());
        assert_eq!(
            islands
                .get_mut(SurfaceId(20))
                .map(|i| i.output().to_owned()),
            Some("HDMI-A-1".to_owned())
        );
        assert!(islands.remove_output(OutputId(9)).is_empty());
        assert_eq!(islands.remove_output(OutputId(2)), vec![SurfaceId(20)]);
        assert!(islands.is_empty());
        assert_eq!(islands.target(None, None), None);
    }

    #[test]
    fn a_verb_goes_to_the_keyboards_island_then_niris_focused_output_then_the_first() {
        let islands = islands();
        assert_eq!(
            islands.target(Some(SurfaceId(20)), Some("DP-1")),
            Some(SurfaceId(20))
        );
        assert_eq!(islands.target(None, Some("HDMI-A-1")), Some(SurfaceId(20)));
        assert_eq!(islands.target(None, Some("DP-9")), Some(SurfaceId(10)));
        assert_eq!(islands.target(None, None), Some(SurfaceId(10)));
        // A keyboard surface that is not an Island's is ignored.
        assert_eq!(
            islands.target(Some(SurfaceId(99)), None),
            Some(SurfaceId(10))
        );
    }

    #[test]
    fn the_notifications_holder_replaces_its_name_and_keeps_the_trays() {
        let tray = crate::tray::NameHolder {
            unique: ":1.7".into(),
            comm: None,
        };
        let current = NameOwner {
            notifications: None,
            tray: Some(tray.clone()),
        };
        let held = with_notifications_owner(&current, Some(":1.42 (noctalia)"));
        assert_eq!(held.notifications.as_deref(), Some(":1.42 (noctalia)"));
        assert_eq!(held.tray.as_ref(), Some(&tray));
        let mut owners = current.clone();
        assert!(owners.replace(held.clone()));
        assert!(!owners.replace(held));
        let freed = with_notifications_owner(&owners, None);
        assert_eq!(freed.notifications, None);
        assert_eq!(freed.tray, Some(tray));
    }

    #[test]
    fn niris_focused_output_is_the_focused_workspaces() {
        let ws = |id: u64, output: &str, focused: bool| Workspace {
            id,
            idx: 1,
            name: None,
            output: Some(output.to_owned()),
            is_active: true,
            is_focused: focused,
            columns: 0,
        };
        let model = NiriModel {
            workspaces: vec![ws(1, "DP-1", false), ws(2, "HDMI-A-1", true)],
            ..NiriModel::default()
        };
        assert_eq!(focused_output(Some(&model)), Some("HDMI-A-1"));
        assert_eq!(focused_output(Some(&NiriModel::default())), None);
        assert_eq!(focused_output(None), None);
    }

    #[test]
    fn hide_entry_moves_the_id_into_tray_hidden() {
        let dir = std::env::temp_dir().join(format!("cel-i-012-hide-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let file = dir.join("shell.json");
        let mut settings = ShellSettings::load_from(Some(file.clone()));
        let before = settings.current().bar_layout().tray_hidden;
        assert!(!before.contains(&"steam".to_owned()));

        assert!(apply_shell_entry(&mut settings, "steam", ShellEntry::Hide).expect("written"));
        let mut want = before.clone();
        want.push("steam".to_owned());
        assert_eq!(settings.current().bar_layout().tray_hidden, want);
        // Hiding again changes nothing; showing removes it, the rest stays.
        assert!(!apply_shell_entry(&mut settings, "steam", ShellEntry::Hide).expect("same"));
        let on_disk = std::fs::read_to_string(&file).expect("the file");
        assert!(on_disk.contains("steam"));
        assert!(apply_shell_entry(&mut settings, "steam", ShellEntry::Show).expect("written"));
        assert_eq!(settings.current().bar_layout().tray_hidden, before);
        std::fs::remove_dir_all(&dir).ok();
    }
}
