//! The gallery of `celestina-app`: one window, a scroll area and one labelled
//! section per control of the suite's app base, each with its states side by
//! side. It is a development tool, not a product: its strings are English
//! and nothing in it is translated.
//!
//! ```text
//! gallery [--exit-after SECONDS] [--page NAME] [--focus NAME] [--flip MILLISECONDS]
//! ```
//!
//! `--exit-after SECONDS` closes the window after that long (the smoke phase
//! `appwindow` uses it); `--page NAME` opens the window scrolled to the
//! section NAME (a section that fits in the first view moves nothing);
//! `--focus NAME` gives the keyboard focus to the live control of the section
//! NAME, so a capture shows its focus ring; `--flip MILLISECONDS` turns every
//! toggle, check and mute on and off at that pace, so a capture shows their
//! motion.
//!
//! In each section the first control of a row is live: it takes the pointer
//! and the keyboard. The ones after it are posed in the state their caption
//! names and take nothing.
#![forbid(unsafe_code)]

use std::{process::ExitCode, time::Duration};

use celestina_app::{
    controls::{
        button, card, check_capsule, icon_button, icon_toggle, row, secret_text_field,
        section_label, segment_key, segmented, select, slider, slider_mute_key, spinner,
        text_field, ButtonKind, SliderGlyph, SliderSpec, ToggleGlyph,
    },
    run, scroll_area, App, AppCx, FieldId, Key, Pose, ScrollState, SecretInput, TickCx, UiEvent,
    View, ViewCx, WindowOptions,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{size::WINDOW_MARGIN, spacing};
use celestina_ui::view;
use taffy::AlignItems;

/// The application id the compositor matches window rules and the smoke
/// phase's check with.
const APP_ID: &str = "org.celestina.Gallery";

/// The logical size the window opens at until the compositor configures
/// another: the size `celestina-wayland`'s `window` example opens at. No token
/// names a window size.
const OPEN_SIZE: (u32, u32) = (880, 640);

/// The sections: the name `--page` and `--focus` take and the label shown,
/// one per control of the identity direction's section 5.5.
const SECTIONS: [(&str, &str); 12] = [
    ("button", "Capsule button"),
    ("icon-button", "Icon button"),
    ("icon-toggle", "Icon toggle"),
    ("check-capsule", "Check capsule"),
    ("slider", "Slider"),
    ("field", "Field"),
    ("select", "Select"),
    ("segmented", "Segmented control"),
    ("section-label", "Section label"),
    ("card", "Card"),
    ("row", "Row"),
    ("spinner", "Spinner"),
];

/// The segment chosen as the gallery opens.
const SIZE_AT_START: usize = 1;

/// The width the gallery gives a control that takes the width it is given
/// (a slider, a field), so its boards line up. No token names it.
const BOARD_WIDTH: f32 = 260.0;

/// The options of the segmented control.
const SIZES: [&str; 3] = ["Small", "Normal", "Large"];

/// The text field of the field section.
const NAME_FIELD: FieldId = FieldId(1);

/// The levels of the sliders: a volume that goes past its mark, as the
/// mixer's does.
const VOLUME_MAX: u8 = 150;
const VOLUME_MARK: u8 = 100;

fn scroll_key() -> Key {
    Key::named("gallery-scroll")
}

fn content_key() -> Key {
    Key::named("gallery-content")
}

fn section_key(index: usize) -> Key {
    Key::indexed("gallery-section", index as u64)
}

/// The key of the `n`-th control of the section `name`; 0 is the live one.
fn control_key(name: &str, n: u64) -> Key {
    Key::indexed(name, n)
}

/// The key of a node the gallery lays its boards out with.
fn board_key(name: &str, n: u64) -> Key {
    Key::indexed(&format!("gallery-board/{name}"), n)
}

/// What a worker asks of the gallery.
enum Ask {
    /// Give the focus to this control.
    Focus(Key),
    /// Turn every toggle, check and mute over.
    Flip,
}

struct Gallery {
    scroll: ScrollState,
    /// The section `--page` named, until the first layout lets the window
    /// scroll to it.
    page: Option<usize>,
    wifi: bool,
    bluetooth: bool,
    checked: bool,
    volume: u8,
    volume_muted: bool,
    microphone: u8,
    microphone_muted: bool,
    plain: u8,
    size: usize,
    password: SecretInput,
}

/// A small caption under or beside a posed control.
fn caption(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    view::text(
        key,
        text,
        TextStyle {
            size: cx.theme.type_scale.mini,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        },
    )
}

/// `children` in a row, centred across it.
fn line(key: Key, children: Vec<View>) -> View {
    let mut line = view::row(key).gap(spacing::LG).children(children);
    line.style.align_items = AlignItems::CENTER;
    line
}

/// One control over its caption.
fn shown(name: &str, n: u64, text: &str, control: View, cx: &ViewCx<'_>) -> View {
    let mut cell = view::col(board_key(name, n))
        .gap(spacing::XS)
        .child(control)
        .child(caption(board_key(&format!("{name}/caption"), n), text, cx));
    cell.style.align_items = AlignItems::START;
    cell
}

/// The board of a control with the four states of a pressable one: the live
/// control, then one posed under the pointer, one posed held down and one
/// disabled. `build` makes the control keyed as it is told, enabled or not.
fn states(name: &str, first: u64, cx: &ViewCx<'_>, build: impl Fn(Key, bool) -> View) -> View {
    let key = |n: u64| control_key(name, first + n);
    cx.pose(key(1), Pose::Hovered);
    cx.pose(key(2), Pose::Pressed);
    line(
        board_key(name, first),
        vec![
            shown(name, first, "live", build(key(0), true), cx),
            shown(name, first + 1, "hover", build(key(1), true), cx),
            shown(name, first + 2, "pressed", build(key(2), true), cx),
            shown(name, first + 3, "disabled", build(key(3), false), cx),
        ],
    )
}

impl Gallery {
    fn section(&self, name: &str, cx: &ViewCx<'_>) -> Vec<View> {
        match name {
            "button" => [
                ("Normal", ButtonKind::Normal),
                ("Main", ButtonKind::Main),
                ("Cancel", ButtonKind::Cancel),
                ("Delete", ButtonKind::Destructive),
            ]
            .into_iter()
            .zip((0u64..).step_by(4))
            .map(|((label, kind), first)| {
                states(name, first, cx, |key, enabled| {
                    button(key, label, kind, enabled, cx)
                })
            })
            .collect(),
            "icon-button" => vec![states(name, 0, cx, |key, enabled| {
                icon_button(key, "settings", enabled, cx)
            })],
            "icon-toggle" => {
                let board = |first: u64, glyph: fn() -> ToggleGlyph, live: bool| {
                    let key = |n: u64| control_key(name, first + n);
                    cx.pose(key(3), Pose::Hovered);
                    cx.pose(key(4), Pose::Pressed);
                    let cell = |n: u64, text: &str, on: bool, enabled: bool| {
                        shown(
                            name,
                            first + n,
                            text,
                            icon_toggle(key(n), glyph(), on, enabled, cx),
                            cx,
                        )
                    };
                    line(
                        board_key(name, first),
                        vec![
                            cell(0, "live", live, true),
                            cell(1, "off", false, true),
                            cell(2, "on", true, true),
                            cell(3, "hover", true, true),
                            cell(4, "pressed", true, true),
                            cell(5, "disabled off", false, false),
                            cell(6, "disabled on", true, false),
                        ],
                    )
                };
                vec![
                    board(0, || ToggleGlyph::Wifi, self.wifi),
                    board(8, || ToggleGlyph::Bluetooth, self.bluetooth),
                ]
            }
            "check-capsule" => {
                let key = |n: u64| control_key(name, n);
                cx.pose(key(3), Pose::Hovered);
                cx.pose(key(4), Pose::Pressed);
                cx.pose(key(5), Pose::Hovered);
                cx.pose(key(6), Pose::Pressed);
                let cell = |n: u64, text: &str, on: bool, enabled: bool| {
                    shown(name, n, text, check_capsule(key(n), on, enabled, cx), cx)
                };
                vec![line(
                    board_key(name, 0),
                    vec![
                        cell(0, "live", self.checked, true),
                        cell(1, "off", false, true),
                        cell(2, "on", true, true),
                        cell(3, "off hover", false, true),
                        cell(4, "off pressed", false, true),
                        cell(5, "on hover", true, true),
                        cell(6, "on pressed", true, true),
                        cell(7, "disabled off", false, false),
                        cell(8, "disabled on", true, false),
                    ],
                )]
            }
            "slider" => {
                let key = |n: u64| control_key(name, n);
                cx.pose(key(4), Pose::Hovered);
                cx.pose(key(5), Pose::Pressed);
                cx.pose(key(8), Pose::Hovered);
                let wide = |n: u64, text: &str, spec: SliderSpec, enabled: bool| {
                    let control = slider(key(n), &spec, enabled, cx).width(BOARD_WIDTH);
                    shown(name, n, text, control, cx)
                };
                let volume = |level: u8, muted: bool| SliderSpec {
                    level,
                    max: VOLUME_MAX,
                    mark: Some(VOLUME_MARK),
                    glyph: Some(SliderGlyph::Volume),
                    muted: Some(muted),
                };
                let microphone = SliderSpec {
                    level: self.microphone,
                    max: 100,
                    mark: None,
                    glyph: Some(SliderGlyph::Microphone),
                    muted: Some(self.microphone_muted),
                };
                let plain = SliderSpec {
                    level: self.plain,
                    max: 100,
                    mark: None,
                    glyph: None,
                    muted: None,
                };
                vec![
                    line(
                        board_key(name, 0),
                        vec![
                            wide(
                                0,
                                "live: volume",
                                volume(self.volume, self.volume_muted),
                                true,
                            ),
                            wide(1, "live: microphone", microphone, true),
                            wide(2, "live: no glyph", plain, true),
                        ],
                    ),
                    line(
                        board_key(name, 1),
                        vec![
                            wide(3, "empty: the narrowest fill", volume(0, false), true),
                            wide(4, "hover", volume(90, false), true),
                            wide(5, "pressed", volume(90, false), true),
                        ],
                    ),
                    line(
                        board_key(name, 2),
                        vec![
                            wide(6, "muted", volume(90, true), true),
                            wide(7, "disabled", volume(90, false), false),
                            wide(8, "empty, hover", volume(0, false), true),
                        ],
                    ),
                ]
            }
            "field" => {
                let key = |n: u64| control_key(name, n);
                let wide = |n: u64, text: &str, control: View| {
                    shown(name, n, text, control.width(BOARD_WIDTH), cx)
                };
                vec![
                    line(
                        board_key(name, 0),
                        vec![
                            wide(
                                0,
                                "live",
                                text_field(key(0), NAME_FIELD, "Device name", None, cx),
                            ),
                            wide(
                                1,
                                "error",
                                text_field(
                                    key(1),
                                    FieldId(2),
                                    "Device name",
                                    Some("A name cannot be empty"),
                                    cx,
                                ),
                            ),
                        ],
                    ),
                    line(
                        board_key(name, 1),
                        vec![wide(
                            2,
                            "live: password",
                            secret_text_field(&self.password, "Password", None, cx),
                        )],
                    ),
                ]
            }
            "select" => vec![states(name, 0, cx, |key, enabled| {
                select(key, "Automatic", enabled, cx)
            })],
            "segmented" => vec![line(
                board_key(name, 0),
                vec![shown(
                    name,
                    0,
                    "live",
                    segmented(control_key(name, 0), &SIZES, self.size, cx),
                    cx,
                )],
            )],
            "section-label" => vec![section_label("Networks", cx)],
            "card" => vec![card(
                control_key(name, 0),
                vec![caption(
                    board_key(name, 0),
                    "A level 1 surface with its hairline",
                    cx,
                )],
                cx,
            )],
            "row" => {
                let text = |n: u64, s: &str| {
                    view::text(
                        board_key(name, n),
                        s,
                        TextStyle {
                            size: cx.theme.type_scale.row_title,
                            weight: Weight::Regular,
                            tabular: false,
                            role: Role::TextHi,
                        },
                    )
                };
                cx.pose(control_key(name, 1), Pose::Hovered);
                cx.pose(control_key(name, 2), Pose::Pressed);
                vec![card(
                    control_key(name, 9),
                    vec![
                        row(control_key(name, 0), vec![text(0, "Live row")], true, cx),
                        row(control_key(name, 1), vec![text(1, "Hover")], true, cx),
                        row(control_key(name, 2), vec![text(2, "Pressed")], true, cx),
                        row(control_key(name, 3), vec![text(3, "Disabled")], false, cx),
                    ],
                    cx,
                )]
            }
            "spinner" => vec![spinner(control_key(name, 0), cx)],
            _ => Vec::new(),
        }
    }

    /// A click or an activation of the control keyed `key`: the live
    /// toggles turn over, the mutes too, a segment is chosen.
    fn pressed(&mut self, key: Key) -> bool {
        let live = |name: &str| control_key(name, 0);
        if key == live("icon-toggle") {
            self.wifi = !self.wifi;
        } else if key == control_key("icon-toggle", 8) {
            self.bluetooth = !self.bluetooth;
        } else if key == live("check-capsule") {
            self.checked = !self.checked;
        } else if key == slider_mute_key(&live("slider")) {
            self.volume_muted = !self.volume_muted;
        } else if key == slider_mute_key(&control_key("slider", 1)) {
            self.microphone_muted = !self.microphone_muted;
        } else if let Some(index) =
            (0..SIZES.len()).find(|&i| key == segment_key(&live("segmented"), i))
        {
            self.size = index;
        } else {
            return false;
        }
        true
    }
}

impl App for Gallery {
    type Message = Ask;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let label = TextStyle {
            size: cx.theme.type_scale.row_title,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextHi,
        };
        let sections = SECTIONS.iter().enumerate().map(|(index, (name, text))| {
            view::col(section_key(index))
                .gap(spacing::MD)
                .child(view::text(
                    Key::indexed("gallery-label", index as u64),
                    text,
                    label,
                ))
                .children(self.section(name, cx))
        });
        let content = view::col(content_key())
            .padding(WINDOW_MARGIN)
            .gap(spacing::XXXL)
            .children(sections);
        view::col(Key::named("gallery-root"))
            .size(cx.size.0, cx.size.1)
            .child(scroll_area(scroll_key(), &self.scroll, cx.size.1, content))
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let changed = match ev {
            UiEvent::Scroll(_, _, dy) => self.scroll.wheel(dy),
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(key),
            UiEvent::SliderChanged(key, level) => {
                let slot = [&mut self.volume, &mut self.microphone, &mut self.plain]
                    .into_iter()
                    .zip(0u64..)
                    .find(|(_, n)| key == control_key("slider", *n));
                slot.is_some_and(|(value, _)| {
                    *value = level;
                    true
                })
            }
            _ => false,
        };
        if changed {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Ask, cx: &mut AppCx<'_>) {
        match msg {
            Ask::Focus(key) => cx.focus(key),
            Ask::Flip => {
                self.wifi = !self.wifi;
                self.bluetooth = !self.bluetooth;
                self.checked = !self.checked;
                self.volume_muted = !self.volume_muted;
                self.microphone_muted = !self.microphone_muted;
            }
        }
        cx.redraw();
    }

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == self.password.key()).then_some(&mut self.password)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
        let Some(index) = self.page else {
            return;
        };
        // The extent is unknown before the first layout: wait until the area,
        // the content and the section all have a rectangle, then ask once.
        let (Some(area), Some(content), Some(section)) = (
            cx.rect_of(scroll_key()),
            cx.rect_of(content_key()),
            cx.rect_of(section_key(index)),
        ) else {
            return;
        };
        self.page = None;
        let top = section.y - content.y;
        // A span as tall as the viewport brings the section's top to the
        // viewport's top; the state stops at the end of the content.
        self.scroll.scroll_to_show(top, top + section.h.max(area.h));
        cx.redraw();
    }
}

/// What the command line asked for.
struct Args {
    exit_after: Option<Duration>,
    page: Option<usize>,
    focus: Option<usize>,
    flip: Option<Duration>,
}

fn usage() -> String {
    let names: Vec<&str> = SECTIONS.iter().map(|(name, _)| *name).collect();
    format!(
        "usage: gallery [--exit-after SECONDS] [--page NAME] [--focus NAME] [--flip MILLISECONDS]\n  NAME is one of: {}",
        names.join(", ")
    )
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args {
        exit_after: None,
        page: None,
        focus: None,
        flip: None,
    };
    let section = |flag: &str, name: Option<String>| {
        let name = name.ok_or(format!("{flag} wants a section name"))?;
        SECTIONS
            .iter()
            .position(|(section, _)| *section == name)
            .ok_or_else(|| format!("{flag} '{name}' is not a section"))
    };
    let whole = |flag: &str, unit: &str, value: Option<String>| {
        let value = value.ok_or(format!("{flag} wants a number of {unit}"))?;
        value
            .parse::<u64>()
            .map_err(|_| format!("{flag} '{value}' is not a whole number of {unit}"))
    };
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--exit-after" => {
                let seconds = whole("--exit-after", "seconds", args.next())?;
                parsed.exit_after = Some(Duration::from_secs(seconds));
            }
            "--page" => parsed.page = Some(section("--page", args.next())?),
            "--focus" => parsed.focus = Some(section("--focus", args.next())?),
            "--flip" => {
                let pace = whole("--flip", "milliseconds", args.next())?;
                if pace == 0 {
                    return Err("--flip wants more than 0 milliseconds".to_owned());
                }
                parsed.flip = Some(Duration::from_millis(pace));
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    Ok(parsed)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(problem) => {
            eprintln!("gallery: {problem}\n{}", usage());
            return ExitCode::from(2);
        }
    };
    let options = WindowOptions {
        app_id: APP_ID,
        title: "Celestina gallery".to_owned(),
        size: OPEN_SIZE,
        min_size: None,
        shortcuts: Vec::new(),
        exit_after: args.exit_after,
    };
    let gallery = Gallery {
        scroll: ScrollState::new(),
        page: args.page,
        wifi: true,
        bluetooth: false,
        checked: true,
        volume: 90,
        volume_muted: false,
        microphone: 60,
        microphone_muted: false,
        plain: 40,
        size: SIZE_AT_START,
        password: SecretInput::new(control_key("field", 2)),
    };
    let focus = args.focus.map(|index| {
        let name = SECTIONS[index].0;
        let key = control_key(name, 0);
        // The segments take the focus, not the control that holds them.
        if name == "segmented" {
            segment_key(&key, SIZE_AT_START)
        } else {
            key
        }
    });
    let flip = args.flip;
    let outcome = run(gallery, options, move |sender| {
        if let Some(key) = focus {
            // A loop that is gone has nobody to focus.
            let _ = sender.send(Ask::Focus(key));
        }
        if let Some(pace) = flip {
            // The thread ends with the loop: its next send fails.
            std::thread::spawn(move || loop {
                std::thread::sleep(pace);
                if sender.send(Ask::Flip).is_err() {
                    break;
                }
            });
        }
    });
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("gallery: {error}");
            ExitCode::FAILURE
        }
    }
}
