//! The tab list as the pointer handles it: dragging a row or a space chip, the wheel stepping through tabs, and the list's scroll.

use celestina_app_kit::scroll::Follow;
use celestina_ui::scrolling::reveal_clear;
use std::time::Duration;

use berilo_core::{Profile, SidebarMode, TabId};
use celestina_app::{Glide, Key, TickCx, ViewCx};
use celestina_app_kit::scroll::WHEEL_STEP;
use celestina_ui::{view, ButtonMask, Motion, PointerEvent, PointerSpec, View};

use super::{
    spread, tabs::row_spec, Effect, Held, Press, Ui, CHIP_GAP, DRAG_SLOP, SPACE_CHIP, TAB_GAP,
};

const CHIP_PITCH: f32 = SPACE_CHIP + CHIP_GAP;

pub fn k_tab_list() -> Key {
    Key::named("tab-list")
}

pub fn k_tab_wheel() -> Key {
    Key::named("tab-wheel")
}

/// A tab row or rail tile: the wheel is its own, with the raw notches.
pub fn list_row_spec() -> PointerSpec {
    PointerSpec {
        wheel: true,
        ..row_spec()
    }
}

/// The list's scroll, and what it was last brought into view for.
#[derive(Debug, Default)]
pub struct ListScroll {
    pub(crate) offset: f32,
    /// The viewport's height of the last layout.
    height: f32,
    /// The height of the rows at the last layout.
    content: f32,
    /// The scroll edge's reach at the last follow.
    reach: f32,
    followed: Option<(Option<TabId>, usize, u32)>,
    /// Wheel travel short of a whole step, in notches.
    wheel: f32,
}

impl ListScroll {
    /// The least move that shows the row at `top` clear of the scroll edge.
    fn reveal(&mut self, top: f32, row: f32) {
        self.offset = reveal_clear(self.offset, top, row, self.height, self.reach);
    }
}

/// How far, in pitches, the row at `i` moves to open the gap of one dragged
/// from `from` to `over`.
fn shift(i: usize, from: usize, over: usize) -> f32 {
    if from < i && i <= over {
        -1.0
    } else if over <= i && i < from {
        1.0
    } else {
        0.0
    }
}

fn normal(cx: &ViewCx<'_>) -> Duration {
    Motion::Normal.duration(&cx.theme.motion)
}

fn id_of(held: Held) -> u64 {
    match held {
        Held::Tab(id) | Held::Pin(id) => id.0,
        Held::Chip(id) => id.0,
    }
}

/// How far the row in slot `i` is drawn from it, along its axis, while
/// another of its kind is dragged.
pub(super) fn gap_shift(ui: &Ui, held: Held, i: usize, cx: &ViewCx<'_>) -> f32 {
    let (pitch, name) = match held {
        Held::Chip(_) => (CHIP_PITCH, "chip-shift"),
        _ => (ui.tab_pitch(), "tab-shift"),
    };
    let Some(press) = ui
        .press
        .filter(|p| p.active && std::mem::discriminant(&p.held) == std::mem::discriminant(&held))
    else {
        return 0.0;
    };
    cx.glide(
        Key::indexed(name, id_of(held)),
        0,
        shift(i, press.from, press.over) * pitch,
        Glide::standard(normal(cx)),
    )
}

/// The place, from the first slot, of a row drawn out of its slot `home`:
/// the dragged one under the pointer, or the dropped one on its way there.
pub(super) fn lifted(ui: &Ui, held: Held, home: usize, cx: &ViewCx<'_>) -> Option<f32> {
    let pressed = ui.press.filter(|p| p.active && p.held == held);
    if pressed.is_none() && ui.settle != Some(held) {
        return None;
    }
    let (pitch, name) = match held {
        Held::Chip(_) => (CHIP_PITCH, "chip-lift"),
        _ => (ui.tab_pitch(), "tab-lift"),
    };
    let rest = home as f32 * pitch;
    let (to, time) = match pressed {
        Some(press) => (press.at, Duration::ZERO),
        None => (rest, normal(cx)),
    };
    let at = cx.glide(
        Key::indexed(name, id_of(held)),
        0,
        to,
        Glide::standard(time),
    );
    (pressed.is_some() || (at - rest).abs() > 0.5).then_some(at)
}

/// `area` (a slot's pointer area) with its content drawn `by` px from its
/// place, or not at all while it is drawn lifted elsewhere. The area itself
/// stays put: a captured pointer's position is read from it.
pub(super) fn displaced(mut area: View, by: (f32, f32), gone: bool) -> View {
    let Some(mut content) = area.children.pop() else {
        return area;
    };
    if gone {
        content = content.hidden(true);
    } else if by != (0.0, 0.0) {
        content = content.absolute(by.0, by.1);
        content.style.size.width = taffy::Dimension::percent(1.0);
        content.style.size.height = taffy::Dimension::percent(1.0);
    }
    area.child(content)
}

/// `content` over the list, above every slot and out of the pointer's way;
/// a `width` of `None` is the list's.
pub(super) fn floating(
    held: Held,
    at: (f32, f32),
    (width, height): (Option<f32>, f32),
    content: View,
) -> View {
    let mut node = view::row(Key::indexed("drag-float", id_of(held)))
        .at_once()
        .absolute(at.0, at.1)
        .height(height)
        .child(content);
    node.style.size.width =
        width.map_or_else(|| taffy::Dimension::percent(1.0), taffy::Dimension::length);
    node.style.justify_content = taffy::JustifyContent::CENTER;
    node
}

/// What lies under the list: it takes the wheel on the empty space, and a
/// double click there opens the finder.
pub(super) fn catcher() -> View {
    spread(view::pointer_area(
        k_tab_wheel(),
        PointerSpec {
            buttons: ButtonMask::LEFT,
            wheel: true,
            ..PointerSpec::default()
        },
    ))
}

/// The list's viewport: `content` at the list's scroll, over a catcher for
/// the wheel on the empty space.
pub(super) fn viewport(ui: &Ui, content: View, cx: &ViewCx<'_>) -> View {
    let time = if ui.press.is_some() {
        Duration::ZERO
    } else {
        normal(cx)
    };
    let offset = cx.glide(k_tab_list(), 0, ui.list.offset, Glide::standard(time));
    let below = ui.list.content - ui.list.height - offset;
    let mut content = content.absolute(0.0, -offset).scroll_edges(offset, below);
    content.style.inset.right = taffy::LengthPercentageAuto::length(0.0);
    let mut area = view::col(k_tab_list())
        .grow()
        .clip()
        .child(catcher())
        .child(content);
    area.style.position = taffy::Position::Relative;
    area.style.size.width = taffy::Dimension::percent(1.0);
    area.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    area.style.align_self = Some(taffy::AlignItems::STRETCH);
    area
}

impl Ui {
    /// From one tab row to the next.
    fn tab_pitch(&self) -> f32 {
        self.tab_row_height() + TAB_GAP
    }

    pub(super) fn drag_to(&mut self, ev: &PointerEvent, profile: &Profile) {
        let (Some(press), Some(origin)) = (self.press, self.press_origin) else {
            return;
        };
        let (dx, dy) = (ev.pos.0 - origin.0, ev.pos.1 - origin.1);
        if !press.active && dx.abs().max(dy.abs()) < DRAG_SLOP {
            return;
        }
        let (pitch, delta, count) = match press.held {
            Held::Tab(_) => (self.tab_pitch(), dy, self.shown_tabs(profile).len()),
            Held::Chip(_) => (CHIP_PITCH, dx, self.shown_chips(profile).len()),
            Held::Pin(_) => return,
        };
        let last = count.saturating_sub(1) as f32 * pitch;
        let at = (press.from as f32 * pitch + delta).clamp(0.0, last);
        self.press = Some(Press {
            active: true,
            at,
            over: (at / pitch).round() as usize,
            ..press
        });
        if matches!(press.held, Held::Tab(_)) && self.list.height > 0.0 {
            self.list.reveal(at, self.tab_row_height());
        }
    }

    /// The wheel over the tab list: one tab per notch (or per `WHEEL_STEP` of
    /// a touchpad), stopping at the ends.
    pub(super) fn tab_wheel(&mut self, notches: f32, dy: f32, profile: &Profile) -> Vec<Effect> {
        if self.press.is_some() {
            return Vec::new();
        }
        if !self.settings.values.wheel_tabs {
            // The wheel scrolls the list; `follow_height` keeps it in range.
            let by = if notches != 0.0 {
                notches * WHEEL_STEP
            } else {
                dy
            };
            self.list.offset = (self.list.offset + by).max(0.0);
            return Vec::new();
        }
        let turn = if notches != 0.0 {
            notches
        } else {
            dy / WHEEL_STEP
        };
        if turn * self.list.wheel < 0.0 {
            self.list.wheel = 0.0;
        }
        self.list.wheel += turn;
        let steps = self.list.wheel.trunc();
        self.list.wheel -= steps;
        let tabs = self.shown_tabs(profile);
        if steps == 0.0 || tabs.is_empty() {
            return Vec::new();
        }
        let at = tabs.iter().position(|t| Some(*t) == self.active);
        let before_first = if steps > 0.0 { -1 } else { tabs.len() as isize };
        let from = at.map_or(before_first, |i| i as isize);
        let to = (from + steps as isize).clamp(0, tabs.len() as isize - 1) as usize;
        if at == Some(to) {
            return Vec::new();
        }
        // `note_active` follows; a second step before it counts from here.
        self.active = Some(tabs[to]);
        vec![Effect::Show(Some(tabs[to]))]
    }

    /// Keeps the shown tab in view when it, the list or the viewport changed;
    /// true when the scroll moved.
    pub fn follow_list(&mut self, profile: &Profile, cx: &TickCx<'_>) -> bool {
        self.list.reach = Follow::edge_reach(cx);
        cx.rect_of(k_tab_list())
            .is_some_and(|rect| self.follow_height(profile, rect.h))
    }

    pub fn follow_height(&mut self, profile: &Profile, height: f32) -> bool {
        let tabs = self.shown_tabs(profile);
        // The full sidebar ends its list with the "new tab" row.
        let rows = tabs.len() + usize::from(self.mode != SidebarMode::Rail);
        let content = (rows as f32 * self.tab_pitch() - TAB_GAP).max(0.0);
        let before = self.list.offset;
        self.list.height = height;
        self.list.content = content;
        let now = (self.active, rows, height.round() as u32);
        if self.list.followed != Some(now) && self.press.is_none() {
            self.list.followed = Some(now);
            if let Some(i) = tabs.iter().position(|t| Some(*t) == self.active) {
                self.list
                    .reveal(i as f32 * self.tab_pitch(), self.tab_row_height());
            }
        }
        self.list.offset = self.list.offset.clamp(0.0, (content - height).max(0.0));
        before != self.list.offset
    }
}
