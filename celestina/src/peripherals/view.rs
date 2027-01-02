//! The peripherals' sheet (TUR-1): the body of the Peripherals piece's
//! capsule. A subtitle, one tall row per connected peripheral (glyph, name,
//! charge track, detail line, percent) and a foot naming the ones that are
//! off beside the button that opens Turmalina. It shows what the provider
//! read; a choice comes out as a [`PeripheralsAction`].

use std::time::Instant;

use celestina_app::{
    controls::{button, ButtonKind},
    ControlSurface, SurfaceLook, ViewCx,
};
use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Interaction, Key, Tree, UiEvent, View};
use celestina_wayland::InputEvent;
use taffy::{Dimension, JustifyContent};

use super::{connected, offline, Peripheral, PeripheralsAction, LOW};
use crate::{
    copy,
    island::{
        text_scale_of,
        view::{centred, text_style},
    },
    pieces::peripherals::sheet_face,
    popup_input::menu_events,
    sheet::subtitle::{subtitle, SUBTITLE_H},
};

/// The sheet's width, logical px (the preview's `.win.page`, 420).
pub const SHEET_W: f32 = crate::widths::SHEET_WIDE;
/// A row's glyph box, and its icon, three quarters of it.
const GLYPH: f32 = 24.0;
const GLYPH_ICON: f32 = GLYPH * 0.75;
/// The gap under a track, logical px (preview `.track` margin 4px 0 3px; the
/// 4 above it is `spacing.xs`).
const TRACK_BELOW: f32 = 3.0;
/// The percent's column, so the figures line up down the list. Token candidate.
const PERCENT_W: f32 = 56.0;

/// The button that opens Turmalina.
#[must_use]
pub fn open_key() -> Key {
    Key::named("peripherals-open")
}

/// Row `n`.
#[must_use]
pub fn row_key(n: usize) -> Key {
    Key::indexed("peripherals-row", n as u64)
}

/// Row `n`'s charge track.
#[must_use]
pub fn track_key(n: usize) -> Key {
    Key::indexed("peripherals-track", n as u64)
}

/// The filled part of row `n`'s track.
#[must_use]
pub fn fill_key(n: usize) -> Key {
    Key::indexed("peripherals-fill", n as u64)
}

/// Row `n`'s percent.
#[must_use]
pub fn percent_key(n: usize) -> Key {
    Key::indexed("peripherals-percent-text", n as u64)
}

/// Row `n`'s name.
#[must_use]
pub fn name_key(n: usize) -> Key {
    Key::indexed("peripherals-name", n as u64)
}

/// Row `n`'s detail line.
#[must_use]
pub fn detail_key(n: usize) -> Key {
    Key::indexed("peripherals-detail", n as u64)
}

/// The foot's line naming the peripherals that are off.
#[must_use]
pub fn offline_key() -> Key {
    Key::named("peripherals-offline")
}

fn sheet_key() -> Key {
    Key::named("peripherals-sheet")
}

/// The sheet's size for `devices` rows: the body's padding (`xs` on top,
/// `lg` at the sides and below), the subtitle, the gap under it and over the
/// foot (`sm`), the tall rows and the foot.
#[must_use]
pub fn list_size(theme: &Theme, devices: usize) -> (f32, f32) {
    (
        SHEET_W,
        theme.spacing.xs
            + SUBTITLE_H
            + theme.spacing.sm
            + devices as f32 * theme.metrics.large_row
            + theme.spacing.sm
            + theme.row_height
            + theme.spacing.lg,
    )
}

fn tone(percent: Option<u8>) -> Role {
    if percent.is_some_and(|n| n <= LOW) {
        Role::Warning
    } else {
        Role::Accent
    }
}

fn device_row(theme: &Theme, n: usize, p: &Peripheral) -> View {
    let body = |tint| text_style(theme.type_scale.body, Weight::Regular, false, tint);
    let caption = |tint| text_style(theme.type_scale.caption, Weight::Regular, false, tint);
    let low = p.percent.is_some_and(|n| n <= LOW);
    let mut texts = view::col(Key::indexed("peripherals-texts", n as u64))
        .grow()
        .child(view::text(name_key(n), &p.name, body(Role::TextHi)));
    texts.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    if let Some(percent) = p.percent {
        let radius = theme.linear_track_height / 2.0;
        let mut inner = view::row(fill_key(n)).radius(radius).fill(tone(p.percent));
        inner.style.size.width = Dimension::percent(f32::from(percent.min(100)) / 100.0);
        inner.style.size.height = Dimension::percent(1.0);
        let track = view::row(track_key(n))
            .height(theme.linear_track_height)
            .radius(radius)
            .fill(Role::ControlFill)
            .clip()
            .child(inner);
        texts = texts.child(
            view::col(Key::indexed("peripherals-track-box", n as u64))
                .padding_sides(theme.spacing.xs, 0.0, TRACK_BELOW)
                .child(track),
        );
    }
    texts = texts.child(view::text(detail_key(n), &p.detail, caption(Role::TextLo)));
    let mut glyph =
        centred(view::row(Key::indexed("peripherals-glyph", n as u64))).size(GLYPH, GLYPH);
    glyph.style.justify_content = JustifyContent::CENTER;
    glyph.style.flex_shrink = 0.0;
    let glyph = glyph.child(
        view::icon(
            Key::indexed("peripherals-glyph-icon", n as u64),
            p.glyph,
            GLYPH_ICON,
        )
        .tint(if low {
            Role::Warning
        } else {
            Role::GlyphDevice
        }),
    );
    let mut row = centred(view::row(row_key(n)))
        .height(theme.metrics.large_row)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .radius(theme.radius_md)
        .child(glyph)
        .child(texts);
    if let Some(percent) = p.percent {
        let mut figure = view::text(
            percent_key(n),
            &copy::charge_percent(percent),
            text_style(
                theme.type_scale.body,
                Weight::Regular,
                true,
                if low { Role::Warning } else { Role::TextLo },
            ),
        );
        figure.style.size.width = Dimension::length(PERCENT_W);
        figure.style.flex_shrink = 0.0;
        row = row.child(figure);
    }
    row
}

fn foot(theme: &Theme, list: &[Peripheral], cx: &ViewCx<'_>) -> View {
    let names: Vec<&str> = offline(list).map(|p| p.name.as_str()).collect();
    let note = if names.is_empty() {
        view::row(offline_key()).grow()
    } else {
        view::col(offline_key()).grow().child(view::text(
            Key::named("peripherals-offline-text"),
            &copy::peripherals_offline(&names),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                false,
                Role::TextLo,
            ),
        ))
    };
    let mut note = note;
    note.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    centred(view::row(Key::named("peripherals-foot")))
        .height(theme.row_height)
        .padding_xy(theme.spacing.md, 0.0)
        .gap(theme.spacing.md)
        .child(note)
        .child(button(
            open_key(),
            copy::PERIPHERALS_OPEN,
            ButtonKind::Normal,
            true,
            cx,
        ))
}

fn view(theme: &Theme, list: &[Peripheral], cx: &ViewCx<'_>) -> View {
    let rows = connected(list).count();
    let (w, h) = list_size(theme, rows);
    let mut body = view::col(Key::named("peripherals-list"));
    for (n, p) in connected(list).enumerate() {
        body = body.child(device_row(theme, n, p));
    }
    view::col(sheet_key())
        .size(w, h)
        .padding_sides(theme.spacing.xs, theme.spacing.lg, theme.spacing.lg)
        .gap(theme.spacing.sm)
        .child(subtitle(
            theme,
            &sheet_face(),
            copy::PIECE_PERIPHERALS,
            None,
        ))
        .child(body)
        .child(foot(theme, list, cx))
}

/// What the sheet does with an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Stays open; `changed` when its look did.
    Keep { changed: bool },
    /// Closes without a choice.
    Close,
    /// A choice, which the Island hands on.
    Action(PeripheralsAction),
}

/// The sheet without its painter.
pub struct PeripheralsCore {
    theme: Theme,
    reduced: bool,
    list: Vec<Peripheral>,
    tree: Tree,
    input: Interaction,
    /// The button's gliding values, beside the tree.
    controls: ControlSurface,
    /// The view is built once more after the button lands.
    settling: bool,
}

impl std::fmt::Debug for PeripheralsCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeripheralsCore")
            .field("devices", &self.list.len())
            .finish_non_exhaustive()
    }
}

impl PeripheralsCore {
    /// The sheet in `theme` for `list`.
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool, list: &[Peripheral], now: Instant) -> PeripheralsCore {
        let mut core = PeripheralsCore {
            theme: theme.clone(),
            reduced,
            list: list.to_vec(),
            tree: Tree::new(reduced, theme),
            input: Interaction::new(),
            controls: ControlSurface::new(),
            settling: false,
        };
        core.rebuild(now);
        core
    }

    /// How many connected peripherals the sheet lists.
    #[must_use]
    pub fn devices(&self) -> usize {
        connected(&self.list).count()
    }

    /// The size the sheet has now, logical px.
    #[must_use]
    pub fn size(&self) -> (f32, f32) {
        list_size(&self.theme, self.devices())
    }

    /// The sheet's view at `now`, its button built over the tree's highlight.
    fn built(&self, now: Instant) -> View {
        let look = SurfaceLook {
            theme: &self.theme,
            size: self.size(),
            text_scale: text_scale_of(&self.theme),
            reduced_motion: self.reduced,
        };
        self.controls.build(&look, &self.tree, now, |cx| {
            view(&self.theme, &self.list, cx)
        })
    }

    fn rebuild(&mut self, now: Instant) {
        let view = self.built(now);
        self.tree.apply(view, now);
    }

    /// Takes in the newest list; whether the look changed.
    pub fn set_state(&mut self, list: &[Peripheral], now: Instant) -> bool {
        if self.list == list {
            return false;
        }
        self.list = list.to_vec();
        self.rebuild(now);
        true
    }

    /// Rebuilds the view when the theme changed and while the button glides;
    /// whether the look changed.
    pub fn sync(&mut self, theme: &Theme, now: Instant) -> bool {
        let themed = if *theme == self.theme {
            false
        } else {
            self.theme = theme.clone();
            self.tree.set_theme(theme);
            true
        };
        let moving = self.controls.is_animating(now);
        let gliding = moving || self.settling;
        self.settling = moving;
        if themed || gliding {
            self.rebuild(now);
        }
        themed || gliding
    }

    /// Handles one event.
    pub fn input(&mut self, ev: &InputEvent, now: Instant) -> Outcome {
        let before = self.tree.highlight();
        let events = menu_events(&mut self.input, &mut self.tree, ev, now);
        let changed = events.iter().any(|e| !matches!(e, UiEvent::Key(..)));
        // The button reads the highlight: one under the pointer lifts its plate.
        let lit = self.tree.highlight() != before;
        if lit {
            self.rebuild(now);
            self.settling = self.controls.is_animating(now);
        }
        for event in &events {
            match event {
                UiEvent::Escape => return Outcome::Close,
                UiEvent::Click(key) | UiEvent::Activate(key) if *key == open_key() => {
                    return Outcome::Action(PeripheralsAction::OpenTurmalina);
                }
                _ => {}
            }
        }
        Outcome::Keep {
            changed: changed || lit,
        }
    }

    /// Lays the body out in its own size with `lay`.
    pub fn layout_in(&mut self, lay: &mut dyn FnMut(&mut Tree, (f32, f32))) {
        let size = self.size();
        lay(&mut self.tree, size);
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "peripherals body: layout fault");
        }
    }

    /// Paints the body at its own coordinates.
    pub fn paint(&mut self, painter: &mut celestina_paint::Painter, now: Instant) {
        self.tree.paint(painter, now);
    }

    /// The sheet's tree (the sheet reads its subtitle's place from it).
    #[must_use]
    pub fn tree(&self) -> &Tree {
        &self.tree
    }

    /// The tree, for the sheet to paint its tiles one by one.
    pub fn tree_mut(&mut self) -> &mut Tree {
        &mut self.tree
    }

    /// Whether the body's own animations (hover, focus, the button) still run.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.controls.is_animating(now)
    }

    /// The rect of the body's node `key` (tests).
    #[cfg(test)]
    #[must_use]
    pub fn node_rect(&self, key: Key) -> Option<celestina_paint::Rect> {
        self.tree.node_by_key(key).map(|id| self.tree.rect(id))
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::TextStyle;
    use celestina_ui::ViewKind;
    use celestina_wayland::InputEvent;

    use super::*;

    const BTN_LEFT: u32 = 0x110;

    /// 7 px per char, 16 px a line.
    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (7.0 * s.chars().count() as f32, 16.0)
    }

    fn device(name: &str, percent: Option<u8>, connected: bool) -> Peripheral {
        Peripheral {
            glyph: "keyboard",
            name: name.to_owned(),
            detail: "Receptor Bolt".to_owned(),
            percent,
            charging: false,
            connected,
        }
    }

    fn core(list: &[Peripheral]) -> PeripheralsCore {
        let mut core = PeripheralsCore::new(&Theme::dark(), true, list, Instant::now());
        lay(&mut core);
        core
    }

    fn lay(core: &mut PeripheralsCore) {
        let size = core.size();
        core.tree.layout_measured(size, fake_measure);
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    fn text_of(core: &PeripheralsCore, key: Key) -> Option<String> {
        let built = core.built(Instant::now());
        match &find(&built, key)?.kind {
            ViewKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        }
    }

    #[test]
    fn sheet_lists_connected_devices() {
        let list = [
            device("MX Master 3S", Some(70), true),
            device("MX Keys S", Some(20), true),
            device("DualSense", Some(60), false),
        ];
        let sheet = core(&list);
        assert_eq!(sheet.devices(), 2);
        assert_eq!(sheet.size().0, 420.0);
        let rect = |key| sheet.node_rect(key);
        assert_eq!(rect(row_key(0)).map(|r| r.h), Some(52.0));
        assert_eq!(
            rect(track_key(1)).map(|r| r.h),
            Some(Theme::dark().linear_track_height)
        );
        assert!(rect(row_key(2)).is_none(), "an off device has no row");
        assert_eq!(text_of(&sheet, name_key(1)).as_deref(), Some("MX Keys S"));
        assert_eq!(
            text_of(&sheet, percent_key(1)),
            Some(copy::charge_percent(20))
        );
        assert_eq!(
            text_of(&sheet, Key::named("peripherals-offline-text")),
            Some(copy::peripherals_offline(&["DualSense"]))
        );
        assert!(rect(open_key()).is_some());
    }

    #[test]
    fn a_click_on_the_button_asks_to_open_turmalina() {
        let mut sheet = core(&[device("MX Keys S", Some(20), true)]);
        let r = sheet.node_rect(open_key()).expect("button");
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let now = Instant::now();
        sheet.input(
            &InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial: 2,
            },
            now,
        );
        let out = sheet.input(
            &InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                serial: 3,
            },
            now,
        );
        assert_eq!(out, Outcome::Action(PeripheralsAction::OpenTurmalina));
    }
}
