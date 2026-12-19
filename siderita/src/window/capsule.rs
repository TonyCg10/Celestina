//! The bottom capsule (hidden toggle, view menu, size card) and what its
//! two popups hold (`siderita-qt-main-window.md` §7). Under 820, where no
//! info panel shows, the ring of the running jobs joins it (spec P2).

use celestina_app::{
    controls::{section_label, slider, Label, SliderSpec},
    Key, MenuIcon, MenuItem, MenuItemKind, Rect, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::view;

use super::{
    info::{self, JobRow, RingCentre},
    layout::CAPSULE_SIZE,
    views::{Sort, SortField, ViewMode},
    Frame,
};
use crate::copy;

/// Slider step; 0.05 so that 100 % is on the grid whatever the minimum.
const STEP: f32 = 0.05;
/// Size card inner measures (token candidates).
const CARD_PAD: f32 = spacing::LG;
const CARD_ROW: f32 = 30.0;
const CARD_ROW_WIDTH: f32 = 252.0;
const CARD_LABEL: f32 = 94.0;
const CARD_VALUE: f32 = 38.0;
const CARD_GAP: f32 = 6.0;
const CARD_SECTION: f32 = 14.0;
const CARD_RADIUS: f32 = radius::LG;
/// Room between the capsule and the card.
const CARD_LIFT: f32 = 10.0;

pub fn capsule_key() -> Key {
    Key::named("siderita-capsule")
}

pub fn hidden_key() -> Key {
    Key::named("siderita-capsule-hidden")
}

pub fn view_key() -> Key {
    Key::named("siderita-capsule-view")
}

pub fn zoom_key() -> Key {
    Key::named("siderita-capsule-zoom")
}

/// The jobs' ring in the capsule; its click opens the callout.
pub fn job_key() -> Key {
    Key::named("siderita-capsule-job")
}

/// The jobs' ring (token candidate: 26 in a 30 button).
const JOB_RING: f32 = 26.0;
const JOB_BUTTON: f32 = 30.0;
const GAP: f32 = 2.0;

/// The capsule's width with or without the jobs' ring.
pub fn width(jobs: bool) -> f32 {
    if jobs {
        CAPSULE_SIZE.0 + JOB_BUTTON + GAP
    } else {
        CAPSULE_SIZE.0
    }
}

pub fn card_key() -> Key {
    Key::named("siderita-size-card")
}

/// The capsule in `rect`; `jobs` (under 820) puts their ring first.
pub fn capsule(
    frame: &Frame<'_, '_>,
    mode: ViewMode,
    show_hidden: bool,
    rect: Rect,
    jobs: &[JobRow],
) -> View {
    let hidden_label = if show_hidden {
        Label::new(copy::TIP_HIDE_HIDDEN)
    } else {
        Label::new(copy::TIP_SHOW_HIDDEN)
    }
    .key("Ctrl+H");
    let mode_icon = match mode {
        ViewMode::List => "view-list",
        ViewMode::Details => "view-details",
        ViewMode::Grid => "view-grid",
    };
    let mut node = frame
        .middle(view::row(capsule_key()))
        .size(width(!jobs.is_empty()), CAPSULE_SIZE.1)
        .haze(CAPSULE_SIZE.1 / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(4.0, 0.0)
        .gap(GAP)
        .absolute(rect.x, rect.y);
    if !jobs.is_empty() {
        let centre = match jobs {
            [one] => RingCentre::Icon(one.icon),
            many => RingCentre::Count(many.len()),
        };
        node = node.child(
            frame
                .centre(view::row(job_key()))
                .size(JOB_BUTTON, JOB_BUTTON)
                .radius(JOB_BUTTON / 2.0)
                .plate(celestina_ui::Plate::Row)
                .label(info::summary(jobs))
                .interactive()
                .focusable()
                .child(info::ring(
                    frame,
                    Key::named("ring"),
                    JOB_RING,
                    info::mean_share(jobs),
                    jobs.iter().all(|j| j.paused),
                    centre,
                )),
        );
    }
    node.child(frame.ghost_button(
        hidden_key(),
        if show_hidden { "eye" } else { "eye-off" },
        hidden_label.text(true),
        30.0,
        show_hidden,
    ))
    .child(frame.ghost_button(
        view_key(),
        mode_icon,
        copy::TIP_VIEW_SORT.to_owned(),
        30.0,
        false,
    ))
    .child(frame.ghost_button(
        zoom_key(),
        "zoom-in",
        copy::TIP_SIZES.to_owned(),
        30.0,
        false,
    ))
}

/// What a pick of the view menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPick {
    Mode(ViewMode),
    Field(SortField),
    Direction,
}

const MODES: [(ViewMode, &str, &str); 3] = [
    (ViewMode::Grid, copy::VIEW_GRID, "view-grid"),
    (ViewMode::List, copy::VIEW_LIST, "view-list"),
    (ViewMode::Details, copy::VIEW_DETAILS, "view-details"),
];
const FIELD_ICONS: [&str; 4] = ["type", "hard-drive", "clock-arrow-up", "files"];

fn choice(label: &str, icon: &'static str, current: bool) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        kind: MenuItemKind::Choice { current },
        icon: Some(MenuIcon::Semantic(icon)),
        ..MenuItem::default()
    }
}

/// The view and sort menu: view, sort field, direction.
pub fn view_menu(mode: ViewMode, sort: Sort) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::section(&copy::MENU_VIEW.to_uppercase())];
    items.extend(
        MODES
            .iter()
            .map(|(m, label, icon)| choice(label, icon, *m == mode)),
    );
    items.push(MenuItem::section(&copy::MENU_SORT.to_uppercase()));
    for (field, icon) in SortField::ALL.into_iter().zip(FIELD_ICONS) {
        let label = if field == SortField::Date {
            copy::SORT_MODIFIED
        } else {
            field.label()
        };
        items.push(choice(label, icon, field == sort.field));
    }
    items.push(MenuItem::section(&copy::MENU_DIRECTION.to_uppercase()));
    items.push(MenuItem {
        label: if sort.ascending {
            copy::SORT_ASCENDING
        } else {
            copy::SORT_DESCENDING
        }
        .to_owned(),
        icon: Some(MenuIcon::Semantic(if sort.ascending {
            "view-sort-ascending"
        } else {
            "view-sort-descending"
        })),
        ..MenuItem::default()
    });
    items
}

/// What the item `index` of [`view_menu`] does.
pub fn pick(index: usize) -> Option<MenuPick> {
    match index {
        1..=3 => MODES.get(index - 1).map(|(m, ..)| MenuPick::Mode(*m)),
        5..=8 => SortField::ALL.get(index - 5).map(|f| MenuPick::Field(*f)),
        10 => Some(MenuPick::Direction),
        _ => None,
    }
}

/// The six size settings, each from 0.20 to 2.00 of the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    IconContent,
    IconInterface,
    IconSidebar,
    TextContent,
    TextInterface,
    TextSidebar,
}

impl Scale {
    pub const ALL: [Scale; 6] = [
        Scale::IconContent,
        Scale::IconInterface,
        Scale::IconSidebar,
        Scale::TextContent,
        Scale::TextInterface,
        Scale::TextSidebar,
    ];

    pub fn range(self) -> (f32, f32) {
        match self {
            Scale::IconContent => (0.75, 1.5),
            Scale::IconInterface | Scale::IconSidebar => (0.75, 1.25),
            Scale::TextContent | Scale::TextInterface | Scale::TextSidebar => (0.2, 2.0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Scale::IconContent | Scale::TextContent => copy::SIZES_CONTENT,
            Scale::IconInterface | Scale::TextInterface => copy::SIZES_INTERFACE,
            Scale::IconSidebar | Scale::TextSidebar => copy::SIZES_SIDEBAR,
        }
    }

    pub fn key(self) -> Key {
        Key::indexed("siderita-size-slider", self as u64)
    }

    /// The slider's top level.
    pub fn max_level(self) -> u8 {
        let (lo, hi) = self.range();
        ((hi - lo) / STEP).round() as u8
    }
}

/// The scales, all 1.0 until the person moves one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeScales([f32; 6]);

impl Default for SizeScales {
    fn default() -> SizeScales {
        SizeScales([1.0; 6])
    }
}

impl SizeScales {
    pub fn value(&self, scale: Scale) -> f32 {
        self.0[scale as usize]
    }

    pub fn level(&self, scale: Scale) -> u8 {
        let (lo, _) = scale.range();
        (((self.value(scale) - lo) / STEP).round().max(0.0) as u8).min(scale.max_level())
    }

    /// Moves `scale` to slider `level`; false when it is the scale already.
    pub fn set_level(&mut self, scale: Scale, level: u8) -> bool {
        let (lo, hi) = scale.range();
        let value = (lo + f32::from(level.min(scale.max_level())) * STEP).clamp(lo, hi);
        let value = (value * 100.0).round() / 100.0;
        let moved = (value - self.value(scale)).abs() > f32::EPSILON;
        self.0[scale as usize] = value;
        moved
    }

    /// `100%`.
    pub fn percent(&self, scale: Scale) -> String {
        format!("{}%", (self.value(scale) * 100.0).round() as i32)
    }
}

/// The size card's height.
pub fn card_height() -> f32 {
    let block = CARD_SECTION + CARD_GAP + 3.0 * CARD_ROW + 2.0 * CARD_GAP;
    2.0 * CARD_PAD + 2.0 * block + CARD_GAP
}

/// The card above the capsule at `capsule`.
pub fn size_card(frame: &Frame<'_, '_>, scales: &SizeScales, capsule: Rect) -> View {
    let cx: &ViewCx<'_> = frame.cx;
    let small = cx.theme.type_scale.row_secondary;
    let value_style = TextStyle {
        size: cx.theme.type_scale.caption,
        weight: Weight::Regular,
        tabular: true,
        role: Role::TextLo,
    };
    let mut card = frame
        .relative(view::col(card_key()))
        .size(CARD_ROW_WIDTH + 2.0 * CARD_PAD, card_height())
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .radius(CARD_RADIUS)
        .frosted()
        .padding_xy(CARD_PAD, CARD_PAD)
        .gap(CARD_GAP)
        .absolute(capsule.x, capsule.y - CARD_LIFT - card_height());
    for (i, scale) in Scale::ALL.into_iter().enumerate() {
        if i == 0 || i == 3 {
            let title = if i == 0 {
                copy::SIZES_ICONS
            } else {
                copy::SIZES_TEXT
            };
            card = card.child(section_label(
                Key::indexed("siderita-size-section", i as u64),
                title,
                cx,
            ));
        }
        let row = frame
            .middle(view::row(Key::indexed("siderita-size-row", i as u64)))
            .size(CARD_ROW_WIDTH, CARD_ROW)
            .child(
                view::col(Key::indexed("siderita-size-label-box", i as u64))
                    .width(CARD_LABEL)
                    .child(view::text(
                        Key::indexed("siderita-size-label", i as u64),
                        scale.label(),
                        TextStyle {
                            size: small,
                            weight: Weight::Regular,
                            tabular: false,
                            role: Role::TextHi,
                        },
                    )),
            )
            .child(
                slider(
                    scale.key(),
                    &SliderSpec {
                        level: scales.level(scale),
                        max: scale.max_level(),
                        mark: None,
                        glyph: None,
                        muted: None,
                    },
                    true,
                    cx,
                )
                .grow(),
            )
            .child(
                view::row(Key::indexed("siderita-size-value-box", i as u64))
                    .width(CARD_VALUE)
                    .child(view::col(Key::indexed("siderita-size-value-gap", i as u64)).grow())
                    .child(view::text(
                        Key::indexed("siderita-size-value", i as u64),
                        &scales.percent(scale),
                        value_style,
                    )),
            );
        card = card.child(row);
    }
    card
}
