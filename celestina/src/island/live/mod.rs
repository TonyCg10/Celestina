//! The live activities on one Island at rest (CEL-D-049): which card is open
//! and for how long, the pointer over them, and the shape they give the
//! Island. The app hands the list over with every frame ([`LiveInput`]).

mod carry;
pub mod commands;
pub mod drag;
pub mod files;
pub mod geometry;
mod lent;
pub mod slot;
pub mod sources;
pub mod view;

use std::time::{Duration, Instant};

#[cfg(test)]
use celestina_app::ControlSurface;
use celestina_paint::Rect;
use celestina_settings::island::IslandSettings;
use celestina_shell::live::{layout, Action, Activity, Kind, Layout, Place};
use celestina_ui::{Key, Tree, View};
use celestina_wayland::InputEvent;

use self::{
    carry::{Carry, Grip},
    drag::{Dragged, Press},
    files::TrayFile,
    geometry::RestShape,
    slot::Slot,
    sources::{Privacy, PrivacyAct},
};
use super::{
    page_sheets::PULSE_HALF,
    state::{BASE_SURFACE_H, CAPSULE_H, PAGE_MARGIN, TOP_GAP},
    view as island_view, Island, IslandAction,
};
use crate::{
    copy,
    island::{
        bar_tree::BarTree,
        pages::live::{self as page, LivePanel},
    },
    pieces::{self, PageId, SheetKind},
    recording,
    sheet::geometry as sheet_geometry,
};

/// What the app tells every Island of the live activities.
#[derive(Clone, Copy, Debug)]
pub struct LiveInput<'a> {
    /// Everything running, wherever it shows.
    pub activities: &'a [Activity],
    /// What the card of the file tray shows.
    pub files: &'a [TrayFile],
    pub settings: &'a IslandSettings,
    pub privacy: &'a Privacy,
    /// The session is locked: nothing of an activity is drawn.
    pub locked: bool,
    /// When a job that runs now has run long enough to be shown: the app reads
    /// its sources again in the frame drawn then.
    pub due: Option<Instant>,
}

/// What `hovered` holds while the dots' card is open: no activity has this id.
const PRIVACY: u64 = u64::MAX;

/// What the pointer is over on the resting Island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    Segment(u64),
    /// A button of a segment, which opens nothing: it is there to be pressed.
    Button,
    Clock,
    /// The card, or glass with nothing on it.
    Glass,
    Outside,
}

/// The live activities as one Island shows them.
#[derive(Debug)]
pub struct Live {
    activities: Vec<Activity>,
    files: Vec<TrayFile>,
    pub(super) settings: IslandSettings,
    privacy: Privacy,
    locked: bool,
    /// The card under the line is the dots'.
    privacy_open: bool,
    /// The activity that has just come, and when its card closes.
    announced: Option<(u64, Instant)>,
    /// The activity the pointer holds open.
    hovered: Option<u64>,
    /// What `hovered` turns into, and when.
    pending: Option<(Option<u64>, Instant)>,
    layout: Layout,
    /// When the pulse counts from, and its half at the last frame.
    born: Instant,
    bright: bool,
    /// The clock's and the card's width the view was last built with.
    clock_w: f32,
    card_w: f32,
    /// The Island held activities at the last layout.
    grown: bool,
    /// Since when a notice or a level hides the card: its times stand still.
    covered: Option<Instant>,
    /// The view was built since the notices surface last asked.
    rebuilt: bool,
    /// The drop slot asked for ([`Live::slot`] is the one shown).
    slot: Slot,
    /// The line alone, as last laid out.
    line: Option<RestShape>,
    /// The press that may become a drag, and the drag it became.
    press: Press<Dragged>,
    dragged: Option<(Dragged, u32)>,
    /// The press on an activity that may take it to the bar or back, and the
    /// activity it took.
    grip: Press<Grip>,
    carry: Option<Carry>,
    /// What the bar's live piece shows.
    capsules: Vec<Activity>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            activities: Vec::new(),
            files: Vec::new(),
            settings: IslandSettings::default(),
            privacy: Privacy::default(),
            locked: false,
            privacy_open: false,
            announced: None,
            hovered: None,
            pending: None,
            layout: Layout::default(),
            born: Instant::now(),
            bright: true,
            clock_w: 0.0,
            card_w: 0.0,
            grown: false,
            covered: None,
            rebuilt: false,
            slot: Slot::Closed,
            line: None,
            press: Press::default(),
            dragged: None,
            grip: Press::default(),
            carry: None,
            capsules: Vec::new(),
        }
    }
}

impl Live {
    /// Takes `input` in at `now`; whether anything shown changed. What comes
    /// is announced, the one that matters most when several do; what goes
    /// takes its card and its hover with it.
    fn take(&mut self, input: &LiveInput<'_>, now: Instant) -> bool {
        if input.activities == self.activities
            && input.files == self.files
            && *input.settings == self.settings
            && *input.privacy == self.privacy
            && input.locked == self.locked
        {
            return false;
        }
        self.settings = *input.settings;
        self.privacy = input.privacy.clone();
        self.locked = input.locked;
        if self.locked {
            // What was dragged or pressed when it locked ends there.
            self.slot = Slot::Closed;
            self.press = Press::default();
            self.drop_carry();
        }
        if input.files != self.files {
            self.files = input.files.to_vec();
        }
        if input.activities != self.activities {
            let known = std::mem::take(&mut self.activities);
            self.activities = input.activities.to_vec();
            let came = self
                .activities
                .iter()
                .filter(|a| {
                    !a.quiet
                        && a.has_card()
                        && self.on_island(a)
                        && known.iter().all(|k| k.id != a.id)
                })
                .min_by_key(|a| (a.kind, a.started_ms, a.id));
            if let Some(came) = came {
                let stays = Duration::from_millis(self.settings.announce_ms.into());
                self.announced = Some((came.id, now + stays));
            }
        }
        let here = |id: u64| {
            (id == PRIVACY && self.privacy.any())
                || self
                    .activities
                    .iter()
                    .any(|a| a.id == id && self.on_island(a))
        };
        let gone = |id: Option<u64>| id.is_some_and(|id| !here(id));
        let (announced, hovered, pending) = (
            gone(self.announced.map(|(id, _)| id)),
            gone(self.hovered),
            gone(self.pending.and_then(|(id, _)| id)),
        );
        if announced {
            self.announced = None;
        }
        if hovered {
            self.hovered = None;
        }
        if pending {
            self.pending = None;
        }
        let runs = |id: u64| self.activities.iter().any(|a| a.id == id);
        if self.carry.as_ref().is_some_and(|c| !runs(c.id())) {
            self.carry = None;
        }
        self.arrange();
        true
    }

    /// What the bar's live piece shows, in order; nothing while locked.
    fn barred(&self) -> Vec<Activity> {
        let places = &self.settings.places;
        let mut list: Vec<Activity> = self
            .activities
            .iter()
            .filter(|a| !self.locked && pieces::live::draws(a.kind))
            .filter(|a| a.shown_at(places) == Place::Bar)
            .cloned()
            .collect();
        list.sort_by_key(|a| (a.kind, a.started_ms, a.id));
        list
    }

    /// The activities the bar's live piece shows.
    pub(super) fn capsules(&self) -> &[Activity] {
        &self.capsules
    }

    /// What the "En vivo" page lists: nothing while locked.
    pub(super) fn panel(&self) -> LivePanel<'_> {
        LivePanel {
            activities: if self.locked { &[] } else { &self.activities },
            places: self.settings.places,
            only: None,
        }
    }

    fn on_island(&self, activity: &Activity) -> bool {
        activity.on_island(&self.settings.places)
    }

    fn ringing(&self) -> bool {
        self.activities.iter().any(|a| a.ringing)
    }

    /// Lays the activities out again; whether that changed where they go. A
    /// ringing call takes the card's place for as long as it rings, and the
    /// drop slot while it shows.
    fn arrange(&mut self) -> bool {
        let slot = self.slot() != Slot::Closed;
        let privacy_open = !self.locked
            && !slot
            && !self.ringing()
            && self.hovered == Some(PRIVACY)
            && self.privacy.any();
        let next = if self.locked {
            Layout::default()
        } else {
            layout(
                &self.activities,
                &self.settings.places,
                self.announced
                    .map(|(id, _)| id)
                    .filter(|_| !privacy_open && !slot),
                self.hovered.filter(|_| !slot),
            )
        };
        let changed = next != self.layout || privacy_open != self.privacy_open;
        self.layout = next;
        self.privacy_open = privacy_open;
        changed
    }

    /// Whether anything but the capsule is on the Island.
    fn is_shown(&self) -> bool {
        self.layout != Layout::default()
            || (!self.locked && self.privacy.any())
            || self.slot() != Slot::Closed
    }

    /// Whether a card is under the line.
    fn card_open(&self) -> bool {
        self.layout.below.is_some() || self.privacy_open
    }

    /// What holds the open card: its activity, or the dots.
    fn open_card(&self) -> Option<u64> {
        if self.privacy_open {
            Some(PRIVACY)
        } else {
            self.layout.below
        }
    }

    /// Moves the announcement, the hover and the pulse on to `now`; whether
    /// anything shown changed.
    fn tick(&mut self, now: Instant, reduced: bool) -> bool {
        if self.covered.is_none() {
            if self.announced.is_some_and(|(_, until)| now >= until) {
                self.announced = None;
            }
            if let Some((to, _)) = self.pending.filter(|(_, at)| now >= *at) {
                self.hovered = to;
                self.pending = None;
            }
        }
        let halves = now.saturating_duration_since(self.born).as_millis() / PULSE_HALF.as_millis();
        let bright = reduced || !self.pulses() || halves.is_multiple_of(2);
        let turned = std::mem::replace(&mut self.bright, bright) != bright;
        self.arrange() || turned
    }

    /// Whether something on a side pulses: what is recording, or what gives no
    /// percentage.
    fn pulses(&self) -> bool {
        [self.layout.left, self.layout.right]
            .into_iter()
            .flatten()
            .filter_map(|id| self.activities.iter().find(|a| a.id == id))
            .any(|a| match a.kind {
                Kind::Recording => !a.paused,
                Kind::Scan => a.progress.is_none() && !a.paused,
                Kind::Transfer | Kind::Eject | Kind::Progress => a.progress.is_none(),
                Kind::Call
                | Kind::Attention
                | Kind::Command
                | Kind::Restart
                | Kind::Files
                | Kind::Music
                | Kind::Windows => false,
            })
    }

    /// How long until [`Live::tick`] has something to do.
    fn wait(&self, now: Instant, reduced: bool) -> Option<Duration> {
        let pulse = (!reduced && self.pulses()).then(|| {
            let into =
                now.saturating_duration_since(self.born).as_millis() % PULSE_HALF.as_millis();
            PULSE_HALF.saturating_sub(Duration::from_millis(into as u64))
        });
        [
            self.announced.map(|(_, until)| until),
            self.pending.map(|(_, at)| at),
        ]
        .into_iter()
        .flatten()
        .filter(|_| self.covered.is_none())
        .map(|at| at.saturating_duration_since(now))
        .chain(pulse)
        .min()
    }

    /// The pointer is over `over`: what it opens waits `hover_open_ms`, what
    /// it leaves `hover_close_ms`.
    fn point(&mut self, over: Over, now: Instant) {
        let want = match over {
            Over::Segment(id) => Some(id),
            Over::Button => self.hovered,
            Over::Clock => self.open_card().or(self.layout.waiting),
            Over::Glass => self.open_card(),
            Over::Outside => None,
        };
        if want == self.hovered {
            self.pending = None;
        } else if self.pending.map(|(to, _)| to) != Some(want) {
            let wait = if want.is_some() {
                self.settings.hover_open_ms
            } else {
                self.settings.hover_close_ms
            };
            self.pending = Some((want, now + Duration::from_millis(wait.into())));
        }
    }

    /// Opens the card of `id` at once.
    fn open(&mut self, id: u64) {
        self.pending = None;
        self.hovered = Some(id);
        self.arrange();
    }

    /// A page opens or closes over the resting Island: the pointer holds
    /// nothing open there any more, nor does a drag. Whether that closed a
    /// card or the slot, or ended the drag of an activity.
    pub(super) fn let_go(&mut self) -> bool {
        self.pending = None;
        self.hovered = None;
        self.press = Press::default();
        let slot = std::mem::take(&mut self.slot) != Slot::Closed;
        let carried = self.drop_carry();
        self.arrange() || slot || carried
    }

    fn shown(&self) -> view::Shown<'_> {
        view::Shown {
            settings: &self.settings,
            activities: &self.activities,
            files: &self.files,
            layout: self.layout,
            privacy: (!self.locked).then_some(&self.privacy),
            privacy_open: self.privacy_open,
            slot: self.slot(),
            bright: self.bright,
            clock_w: self.clock_w,
            card_w: self.card_w,
            carried: self.carried(),
        }
    }
}

/// The room the surface keeps under an open page or menu for the halo of its
/// glass pieces, logical px.
pub(super) const HALO_ROOM: u32 = 220;

/// `height` with the halo's room under it, never past the output; an output
/// of unknown height gives none.
fn halo_under(height: u32, output_h: u32) -> u32 {
    (height + HALO_ROOM).min(output_h.max(height))
}

impl Island {
    /// The resting Island's view: the clock, the date and the weather (and the
    /// workspaces when the bar shows none), with the live activities around
    /// them; its controls are at rest.
    #[cfg(test)]
    pub(super) fn capsule_view(&self) -> View {
        ControlSurface::new().build(
            &self.control_look(),
            &Tree::new(true, &self.theme),
            Instant::now(),
            |cx| self.rest_view(cx),
        )
    }

    fn rest_view(&self, cx: &celestina_app::ViewCx<'_>) -> View {
        let rows = island_view::capsule_shows_workspaces(self.bar.as_ref().map(BarTree::layout))
            .then_some(&self.rows[..]);
        let date = self
            .today
            .map(|today| copy::short_date(today.weekday, today.day));
        // A place without a reading shows nothing here; the Clock page says
        // why.
        let degrees = self
            .weather
            .as_ref()
            .and_then(|place| place.current)
            .map(|now| {
                (
                    pieces::weather::condition_icon(now.code, now.daylight),
                    copy::bar_weather(now.celsius),
                )
            });
        let glance = island_view::Glance {
            date: date.as_deref(),
            weather: degrees.as_ref().map(|(icon, text)| (*icon, text.as_str())),
        };
        let clock = island_view::capsule_body(&self.theme, &self.clock, glance, rows);
        if self.live.is_shown() {
            view::rest(clock, &self.live.shown(), self.size.0, cx)
        } else {
            island_view::capsule_root(self.size.0).child(clock)
        }
    }

    /// Builds the resting Island's view again.
    pub(super) fn build_capsule(&mut self, now: Instant) {
        let capsule = self
            .capsule_controls
            .build(&self.control_look(), &self.capsule, now, |cx| {
                self.rest_view(cx)
            });
        self.capsule.apply(capsule, now);
        self.live.rebuilt = true;
    }

    /// The Island's rect with no page open, where it is or is growing to: its
    /// top at y 8, the clock in the middle of the output.
    #[must_use]
    pub fn rest_rect(&self) -> Rect {
        self.state.rest_rect(self.size.0)
    }

    /// The page that opening the Island goes to: "En vivo" while something
    /// runs, else `otherwise` (never an empty "En vivo").
    pub(super) fn home_page(&self, otherwise: PageId) -> PageId {
        if !self.live.panel().activities.is_empty() {
            PageId::LIVE
        } else if otherwise == PageId::LIVE {
            PageId::ACTIVITY
        } else {
            otherwise
        }
    }

    /// Takes the live activities in and moves their clocks on; when the next
    /// frame is due for them.
    pub(super) fn tick_live(&mut self, input: &LiveInput<'_>, now: Instant) -> Option<Duration> {
        if let Some(bar) = self.bar.as_mut() {
            self.stale |= bar.set_places(input.settings.places);
        }
        // The first press on discard is this Island's, as on its bar.
        let armed: Vec<Activity>;
        let mut input = *input;
        if self.recording.armed(now) {
            armed = input
                .activities
                .iter()
                .cloned()
                .map(|mut activity| {
                    activity.armed = activity.kind == Kind::Recording;
                    activity
                })
                .collect();
            input.activities = &armed;
        }
        let took = self.live.take(&input, now);
        if took {
            let capsules = self.live.barred();
            if capsules != self.live.capsules {
                self.live.capsules = capsules;
                self.invalidate_bar();
            }
        }
        let moved = self.live.tick(now, self.reduced) | self.live.settle_carry(now);
        self.stale |= took || moved;
        let due = input.due.map(|at| at.saturating_duration_since(now));
        self.live_wait(now).into_iter().chain(due).min()
    }

    pub(super) fn live_wait(&self, now: Instant) -> Option<Duration> {
        self.live.wait(now, self.reduced)
    }

    /// Whether the card of the file tray is open.
    #[must_use]
    pub fn files_open(&self) -> bool {
        self.open_files().is_some()
    }

    /// The activity of the file tray, while its card is open. By the layout:
    /// what is fading out keeps its nodes.
    fn open_files(&self) -> Option<&Activity> {
        let below = self.live.layout.below?;
        let mut all = self.live.activities.iter();
        all.find(|a| a.id == below && a.kind == Kind::Files)
    }

    /// The drag that the last pointer event started, for the app to begin.
    pub(super) fn take_dragged(&mut self) -> Option<IslandAction> {
        let (what, serial) = self.live.dragged.take()?;
        Some(IslandAction::Drag { what, serial })
    }

    /// What a press at (`x`, `y`) of the resting Island can drag out.
    fn draggable(&self, x: f32, y: f32) -> Option<Dragged> {
        let tray = self.open_files()?;
        let holds = |key: Key| self.capsule_rect(key).is_some_and(|r| r.contains(x, y));
        if let Some(file) = self.live.files.iter().find(|f| holds(view::file_key(f.id))) {
            return (!file.gone).then_some(Dragged::File(file.id));
        }
        let mut buttons = tray.actions(Place::Island).into_iter();
        let head =
            holds(view::head_key()) && !buttons.any(|act| holds(view::action_key(tray.id, act)));
        head.then_some(Dragged::Files)
    }

    /// The pointer on the resting Island, after its tree took `ev`.
    pub(super) fn live_pointer(&mut self, ev: &InputEvent, now: Instant) {
        let start = self.live.settings.drag_start_px as f32;
        let mut press = std::mem::take(&mut self.live.press);
        if let Some(dragged) = press.pointer(ev, start, |x, y| self.draggable(x, y)) {
            self.live.dragged = Some(dragged);
        }
        self.live.press = press;
        let over = match *ev {
            InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. } => self.live_over(x, y, now),
            InputEvent::PointerLeave => Over::Outside,
            _ => return,
        };
        self.live.point(over, now);
    }

    fn live_over(&self, x: f32, y: f32, now: Instant) -> Over {
        let holds = |key: Key| {
            self.capsule
                .node_by_key(key)
                .is_some_and(|id| self.capsule.rect(id).contains(x, y))
        };
        let Layout { left, right, .. } = self.live.layout;
        for activity in &self.live.activities {
            if ![left, right].contains(&Some(activity.id)) || !holds(view::segment_key(activity.id))
            {
                continue;
            }
            let on_button = activity
                .actions(Place::Island)
                .into_iter()
                .any(|action| holds(view::action_key(activity.id, action)));
            // A segment without a card is a button whole.
            return if on_button || !activity.has_card() {
                Over::Button
            } else {
                Over::Segment(activity.id)
            };
        }
        if holds(view::mic_key()) || holds(view::camera_key()) || holds(view::screen_key()) {
            Over::Segment(PRIVACY)
        } else if holds(island_view::capsule_key()) {
            Over::Clock
        } else if self.state.rect(now, self.size.0).contains(x, y) {
            Over::Glass
        } else {
            Over::Outside
        }
    }

    /// What a click on the node `key` of a live activity does, on the resting
    /// Island or on a page: a segment opens its card (the Island's page while
    /// a notice has the card's place), the `+N` the Island's page, a button
    /// asks the app. `None` for any other node.
    pub(super) fn live_activate(&mut self, key: Key, now: Instant) -> Option<Option<IslandAction>> {
        if [view::mic_key(), view::camera_key(), view::screen_key()].contains(&key) {
            self.live.open(PRIVACY);
            self.stale = true;
            return Some(None);
        }
        if let Some(mic) = self.live.privacy.mic.as_ref() {
            if key == view::mute_key() {
                return Some(Some(IslandAction::Privacy(PrivacyAct::MuteMic(!mic.muted))));
            }
        }
        if key == view::stop_share_key() && self.live.privacy.screen.is_some() {
            return Some(Some(IslandAction::Privacy(PrivacyAct::StopShare)));
        }
        if key == view::more_key() {
            self.open(PageId::LIVE, now);
            return Some(None);
        }
        let row = self
            .live
            .activities
            .iter()
            .find(|a| page::opens(a.kind) && key == page::open_key(a.id))
            .map(|a| a.kind);
        if let Some(kind) = row {
            return Some(match kind {
                Kind::Music => {
                    self.open(PageId::MEDIA, now);
                    None
                }
                Kind::Transfer => {
                    self.open(PageId::BLUETOOTH, now);
                    None
                }
                Kind::Windows => Some(IslandAction::KeptWindows),
                _ => Some(IslandAction::Recording(recording::Command::Raise)),
            });
        }
        let places = self.live.settings.places;
        let (id, action) = self.live.activities.iter().find_map(|a| {
            if key == view::segment_key(a.id) {
                return Some((a.id, (!a.has_card()).then_some(IslandAction::KeptWindows)));
            }
            let action = view::action_of(a.id, key)
                .filter(|action| a.actions(places.get(a.kind)).contains(action))?;
            Some((
                a.id,
                Some(IslandAction::Live {
                    id: a.id,
                    kind: a.kind,
                    action,
                }),
            ))
        })?;
        if let Some(IslandAction::Live {
            action: Action::Discard,
            ..
        }) = action
        {
            // A first press only arms; with no recording there is nothing to
            // press.
            let command = self.recording.press(recording::Button::Discard, now);
            self.stale = true;
            if command.is_none() {
                return Some(None);
            }
        }
        match action {
            None if self.lent => self.open(PageId::LIVE, now),
            None => {
                self.live.open(id);
                self.stale = true;
            }
            Some(_) => {}
        }
        Some(action)
    }

    /// Gives the resting Island the shape its laid-out content asks for: the
    /// capsule's at once, that of the live activities growing. What the view
    /// needs measured (the card as wide as the Island, the ring around the
    /// clock) is built and laid out once more here when it changed.
    pub(super) fn settle_rest(&mut self, now: Instant, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let Some(clock) = self
            .capsule_rect(island_view::capsule_key())
            .filter(|r| r.w > 0.0)
        else {
            return;
        };
        let time = Duration::from_millis(self.live.settings.grow_ms.into());
        if !self.live.is_shown() {
            let rest = RestShape::centred(clock.w, CAPSULE_H);
            self.live.line = Some(rest);
            if std::mem::take(&mut self.live.grown) {
                self.state.grow_rest(rest, time, now, self.reduced);
            } else {
                self.state.set_capsule_size(clock.w, CAPSULE_H);
            }
            return;
        }
        self.live.grown = true;
        let Layout {
            left,
            right,
            overflow,
            ..
        } = self.live.layout;
        let below = self.live.card_open();
        let segment = |id: Option<u64>| id.and_then(|id| self.capsule_rect(view::segment_key(id)));
        let last = (overflow > 0)
            .then(|| self.capsule_rect(view::more_key()))
            .flatten();
        let mut rest = RestShape::line(clock, segment(left), last.or_else(|| segment(right)));
        self.live.line = Some(rest);
        if self.live.slot() != Slot::Closed {
            let settings = &self.live.settings;
            rest = rest.with_slot(settings.drop_slot_w as f32, settings.drop_slot_h as f32);
        } else if below {
            // While a card is open the Island only widens.
            let held = self.state.rest().reach();
            rest = rest.widened(self.live.settings.card_w as f32, held);
        }
        let card_w = rest.left + rest.right;
        if (self.live.clock_w, self.live.card_w) != (clock.w, card_w) {
            (self.live.clock_w, self.live.card_w) = (clock.w, card_w);
            self.build_capsule(now);
            lay(&mut self.capsule, self.size);
        }
        if below {
            let card_h = self.capsule_rect(view::card_key()).map_or(0.0, |r| r.h);
            let room = sheet_geometry::tray_surface(self.output_h as f32) - TOP_GAP - PAGE_MARGIN;
            rest = rest.deepened(card_h, room);
        }
        self.state.grow_rest(rest, time, now, self.reduced);
    }

    /// Where the minimized windows are on the resting Island, in its output's
    /// coordinates: their icons, the `+N` that counts them, or the clock while
    /// the Island shows neither. A minimize flies there.
    #[must_use]
    pub fn kept_rect(&self) -> Option<Rect> {
        // By the layout: what is fading out keeps its node.
        let Layout {
            left,
            right,
            overflow,
            ..
        } = self.live.layout;
        let stack = self
            .live
            .activities
            .iter()
            .find(|a| a.kind == Kind::Windows && [left, right].contains(&Some(a.id)));
        let key = match stack {
            Some(_) => view::pile_key(),
            None if overflow > 0 => view::more_key(),
            None => island_view::capsule_key(),
        };
        self.capsule_rect(key).filter(|r| r.w > 0.0 && r.h > 0.0)
    }

    fn capsule_rect(&self, key: Key) -> Option<Rect> {
        Some(self.capsule.rect(self.capsule.node_by_key(key)?))
    }

    /// The height the Island's surface wants at `now`, logical px: what the
    /// resting Island grows to, and while a window is on screen the largest
    /// one asked for since the first came (a workspaces list its target's,
    /// [`sheet_geometry::surface_for`]; the minimized windows all their rows; a
    /// tray window the output's, [`sheet_geometry::tray_surface`]), kept through
    /// a fold, a close and a switch, so nothing on it is cut. Never past the
    /// output, and
    /// [`BASE_SURFACE_H`] at least, plus [`HALO_ROOM`] under a page or a window;
    /// the kept height is forgotten once no
    /// window is on screen.
    pub fn surface_height(&mut self, now: Instant) -> u32 {
        let base = BASE_SURFACE_H as u32;
        let output = self.output_h as f32;
        // The whole output: what a tray window asks, and the most any asks.
        let ceiling = sheet_geometry::tray_surface(output) as u32;
        // A shrinking Island keeps its room until it is small.
        let rest_h = self.state.rest().h.max(self.state.shown_rest(now).h);
        let rest = (TOP_GAP + rest_h + PAGE_MARGIN).ceil() as u32;
        if !self.sheets.any_on_screen(now) {
            self.kept_h = None;
            let open = self.state.is_open() || self.state.progress(now) > 0.0;
            return if open {
                halo_under(rest.clamp(base, ceiling), self.output_h)
            } else {
                rest.clamp(base, ceiling)
            };
        }
        let list = self
            .sheets
            .workspaces_target_h()
            .map(|h| sheet_geometry::surface_for(h, output) as u32);
        let tray = matches!(
            self.sheets.kind(),
            Some(SheetKind::TrayMenu | SheetKind::TrayOverflow)
        )
        .then_some(ceiling);
        let windows = self.sheets.kept_target_h().map(|h| {
            let h = sheet_geometry::WINDOW_TOP + h + PAGE_MARGIN;
            h.ceil() as u32
        });
        let kept = self
            .kept_h
            .max(list)
            .max(windows)
            .max(tray)
            .unwrap_or(base)
            .clamp(base, ceiling);
        self.kept_h = Some(kept);
        halo_under(kept.max(rest.min(ceiling)), self.output_h)
    }
}
